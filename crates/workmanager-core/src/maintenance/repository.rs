//! 数据保留清理的 SQL 访问（只允许由 Rust Core 调用）。
//!
//! 所有删除都只作用于数据库记录；本模块不包含任何文件系统删除或改名操作。
//! 事项 ID 集合统一以 JSON 数组参数传给 `json_each`，避免重复占位符与参数个数漂移。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params, params_from_iter};

use crate::database::connection::map_sqlite_error;

use super::error::MaintenanceError;
use super::model::CleanupCounts;

/// 处于已完成 / 已放弃状态的工作事项及其进入该状态的时刻。
#[derive(Debug, Clone)]
pub(crate) struct TerminalRow {
    pub id: String,
    pub title: String,
    pub project_name: Option<String>,
    pub lifecycle_status: String,
    pub entered_at: String,
    /// `entered_at` 是否来自状态历史（而不是 `updated_at` 回退）。
    pub entered_from_history: bool,
}

/// 读取所有已完成 / 已放弃事项，并取出“进入当前状态”的最近历史时刻。
///
/// 优先使用状态历史中 `new_status` 等于当前状态的最新事件；历史缺失（理论上的旧数据）
/// 时退回 `work_items.updated_at`，避免把没有历史的记录当成永远不到期。
pub(crate) fn terminal_items(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<TerminalRow>, MaintenanceError> {
    let mut statement = connection
        .prepare(
            "SELECT w.id, w.title, p.name, w.lifecycle_status, \
                    COALESCE((SELECT MAX(h.occurred_at) FROM work_item_history h \
                              WHERE h.work_item_id = w.id \
                                AND h.event_type = w.lifecycle_status \
                                AND h.new_status = w.lifecycle_status), \
                             w.updated_at) AS entered_at, \
                    (SELECT MAX(h.occurred_at) FROM work_item_history h \
                     WHERE h.work_item_id = w.id \
                       AND h.event_type = w.lifecycle_status \
                       AND h.new_status = w.lifecycle_status) AS history_entered_at \
             FROM work_items w \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE w.lifecycle_status IN ('completed', 'abandoned') \
             ORDER BY w.title, w.id",
        )
        .map_err(|error| map_error("准备到期工作查询", database_path, error))?;
    let rows = statement
        .query_map([], |row| {
            let history_entered: Option<String> = row.get(5)?;
            Ok(TerminalRow {
                id: row.get(0)?,
                title: row.get(1)?,
                project_name: row.get(2)?,
                lifecycle_status: row.get(3)?,
                entered_at: row.get(4)?,
                entered_from_history: history_entered.is_some(),
            })
        })
        .map_err(|error| map_error("查询到期工作", database_path, error))?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|error| map_error("读取到期工作行", database_path, error))?);
    }
    Ok(items)
}

/// 统计清理范围：工作档案关联记录 + 到期的每日数据。
pub(crate) fn counts(
    connection: &Connection,
    database_path: &Path,
    ids: &[String],
    daily_cutoff: &str,
    cutoff_utc: &str,
) -> Result<CleanupCounts, MaintenanceError> {
    let ids_json = ids_json(ids);
    let mut counts = CleanupCounts::default();

    counts.work_items = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM work_items \
         WHERE id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.work_logs = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM work_logs \
         WHERE work_item_id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.history_events = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM work_item_history \
         WHERE work_item_id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.attachments = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM attachments \
         WHERE work_item_id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.subtasks = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM subtasks \
         WHERE work_item_id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.creation_group_members = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM work_item_creation_group_members \
         WHERE work_item_id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.work_focus_events = count_in(
        connection,
        database_path,
        "SELECT count(DISTINCT write_order) FROM focus_switch_events \
         WHERE from_work_item_id IN (SELECT value FROM json_each(?1)) \
            OR to_work_item_id IN (SELECT value FROM json_each(?1))",
        &ids_json,
    )?;
    counts.empty_creation_groups = count_in(
        connection,
        database_path,
        "SELECT count(*) FROM work_item_creation_groups g \
         WHERE EXISTS (SELECT 1 FROM work_item_creation_group_members m WHERE m.group_id = g.id) \
           AND NOT EXISTS (SELECT 1 FROM work_item_creation_group_members m \
                           WHERE m.group_id = g.id \
                             AND m.work_item_id NOT IN (SELECT value FROM json_each(?1)))",
        &ids_json,
    )?;
    counts.daily_plans = count_with(
        connection,
        database_path,
        "SELECT count(*) FROM daily_plans WHERE work_date <= ?1",
        params![daily_cutoff],
    )?;
    counts.daily_review_items = count_with(
        connection,
        database_path,
        "SELECT count(*) FROM daily_review_items WHERE work_date <= ?1",
        params![daily_cutoff],
    )?;
    counts.report_snapshots = count_with(
        connection,
        database_path,
        "SELECT count(*) FROM daily_report_snapshots WHERE work_date <= ?1",
        params![daily_cutoff],
    )?;
    counts.expired_focus_events = count_with(
        connection,
        database_path,
        "SELECT count(*) FROM focus_switch_events WHERE occurred_at < ?1",
        params![cutoff_utc],
    )?;
    counts.recalculate_total();
    Ok(counts)
}

/// 受影响的工作日期与需要逐个核对的（事项, 日期）对。
pub(crate) struct SnapshotScope {
    pub dates: Vec<String>,
    pub pairs: Vec<(String, String)>,
}

pub(crate) fn snapshot_scope(
    connection: &Connection,
    database_path: &Path,
    ids: &[String],
    daily_cutoff: &str,
) -> Result<SnapshotScope, MaintenanceError> {
    let ids_json = ids_json(ids);
    let mut pairs = Vec::new();
    {
        let mut statement = connection
            .prepare(
                "SELECT dpi.work_item_id, dp.work_date \
                 FROM daily_plan_items dpi \
                 JOIN daily_plans dp ON dp.id = dpi.daily_plan_id \
                 WHERE dpi.work_item_id IN (SELECT value FROM json_each(?1)) \
                   AND dp.work_date > ?2 \
                 UNION \
                 SELECT work_item_id, work_date FROM daily_review_items \
                 WHERE work_item_id IN (SELECT value FROM json_each(?1)) AND work_date > ?2",
            )
            .map_err(|error| map_error("准备历史快照范围查询", database_path, error))?;
        let rows = statement
            .query_map(params![ids_json, daily_cutoff], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| map_error("查询历史快照范围", database_path, error))?;
        for row in rows {
            pairs.push(row.map_err(|error| map_error("读取历史快照范围", database_path, error))?);
        }
    }

    let mut dates: Vec<String> = pairs.iter().map(|(_, date)| date.clone()).collect();
    dates.sort();
    dates.dedup();
    Ok(SnapshotScope { dates, pairs })
}

pub(crate) fn snapshot_exists(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<bool, MaintenanceError> {
    connection
        .query_row(
            "SELECT 1 FROM daily_report_snapshots WHERE work_date = ?1",
            params![work_date],
            |_| Ok(()),
        )
        .optional()
        .map(|row| row.is_some())
        .map_err(|error| map_error("检查日报快照", database_path, error))
}

pub(crate) fn snapshot_contains(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
    work_item_id: &str,
) -> Result<bool, MaintenanceError> {
    connection
        .query_row(
            "SELECT 1 FROM daily_report_snapshots \
             WHERE work_date = ?1 AND instr(summary_json, ?2) > 0",
            params![work_date, work_item_id],
            |_| Ok(()),
        )
        .optional()
        .map(|row| row.is_some())
        .map_err(|error| map_error("核对日报快照事项标识", database_path, error))
}

/// 删除到期工作档案。外键 `ON DELETE CASCADE` 负责详细日志、状态历史、子任务、
/// 附件路径关联、创建组成员关系和相关当前工作事件；每日计划/复盘明细的行保留为快照。
pub(crate) fn delete_work_items(
    transaction: &Transaction<'_>,
    database_path: &Path,
    ids: &[String],
) -> Result<usize, MaintenanceError> {
    let mut deleted = 0;
    for chunk in ids.chunks(200) {
        let sql = format!(
            "DELETE FROM work_items WHERE id IN ({})",
            placeholders(chunk.len())
        );
        deleted += transaction
            .execute(&sql, params_from_iter(chunk.iter()))
            .map_err(|error| map_error("删除到期工作档案", database_path, error))?;
    }
    Ok(deleted)
}

/// 删除失去全部成员的创建组：组成员已按档案清理，`source_title` 属于关联档案内容。
pub(crate) fn delete_empty_creation_groups(
    transaction: &Transaction<'_>,
    database_path: &Path,
) -> Result<usize, MaintenanceError> {
    transaction
        .execute(
            "DELETE FROM work_item_creation_groups \
             WHERE NOT EXISTS (SELECT 1 FROM work_item_creation_group_members m \
                               WHERE m.group_id = work_item_creation_groups.id)",
            [],
        )
        .map_err(|error| map_error("删除空的创建组", database_path, error))
}

/// 删除超过一年保留期的每日数据；返回实际删除的记录数。
pub(crate) fn delete_expired_daily_data(
    transaction: &Transaction<'_>,
    database_path: &Path,
    daily_cutoff: &str,
    cutoff_utc: &str,
) -> Result<CleanupCounts, MaintenanceError> {
    let mut counts = CleanupCounts::default();
    counts.daily_review_items = count_with(
        transaction,
        database_path,
        "SELECT count(*) FROM daily_review_items WHERE work_date <= ?1",
        params![daily_cutoff],
    )?;
    counts.daily_plans = transaction
        .execute(
            "DELETE FROM daily_plans WHERE work_date <= ?1",
            params![daily_cutoff],
        )
        .map_err(|error| map_error("删除到期每日计划", database_path, error))?
        as i64;
    transaction
        .execute(
            "DELETE FROM daily_reviews WHERE work_date <= ?1",
            params![daily_cutoff],
        )
        .map_err(|error| map_error("删除到期复盘", database_path, error))?;
    counts.report_snapshots = transaction
        .execute(
            "DELETE FROM daily_report_snapshots WHERE work_date <= ?1",
            params![daily_cutoff],
        )
        .map_err(|error| map_error("删除到期日报快照", database_path, error))?
        as i64;
    counts.expired_focus_events = transaction
        .execute(
            "DELETE FROM focus_switch_events WHERE occurred_at < ?1",
            params![cutoff_utc],
        )
        .map_err(|error| map_error("删除到期执行日志", database_path, error))?
        as i64;
    counts.recalculate_total();
    Ok(counts)
}

/// 事务内外键违规数量；任何违规都说明清理留下了不一致状态。
pub(crate) fn foreign_key_violation_count(
    transaction: &Transaction<'_>,
    database_path: &Path,
) -> Result<i64, MaintenanceError> {
    let mut statement = transaction
        .prepare("PRAGMA foreign_key_check")
        .map_err(|error| map_error("准备外键检查", database_path, error))?;
    let mut rows = statement
        .query([])
        .map_err(|error| map_error("执行外键检查", database_path, error))?;
    let mut count = 0;
    while rows
        .next()
        .map_err(|error| map_error("读取外键检查结果", database_path, error))?
        .is_some()
    {
        count += 1;
    }
    Ok(count)
}

/// 检查内是否仍存在到期工作档案；用于提交前复核。
pub(crate) fn remaining_due_items(
    transaction: &Transaction<'_>,
    database_path: &Path,
    ids: &[String],
) -> Result<i64, MaintenanceError> {
    count_in(
        transaction,
        database_path,
        "SELECT count(*) FROM work_items \
         WHERE id IN (SELECT value FROM json_each(?1))",
        &ids_json(ids),
    )
}

fn count_in(
    connection: &Connection,
    database_path: &Path,
    sql: &str,
    ids_json: &str,
) -> Result<i64, MaintenanceError> {
    count_with(connection, database_path, sql, params![ids_json])
}

fn count_with(
    connection: &Connection,
    database_path: &Path,
    sql: &str,
    parameters: impl rusqlite::Params,
) -> Result<i64, MaintenanceError> {
    connection
        .query_row(sql, parameters, |row| row.get::<_, i64>(0))
        .map_err(|error| map_error("统计清理范围", database_path, error))
}

fn ids_json(ids: &[String]) -> String {
    serde_json::to_string(ids).expect("事项 ID 列表可序列化")
}

fn placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(",")
}

fn map_error(
    context: &'static str,
    database_path: &Path,
    error: rusqlite::Error,
) -> MaintenanceError {
    MaintenanceError::Database(map_sqlite_error(context, database_path, error))
}
