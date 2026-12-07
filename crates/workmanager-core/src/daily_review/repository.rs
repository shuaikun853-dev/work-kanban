//! 每日复盘、到岗与提醒状态的参数化 SQL。
//!
//! 事务边界由 [`super::service::DailyReviewService`] 通过
//! [`crate::database::Database::write_transaction`] 建立；仓储层不执行任意 SQL 字符串。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::database::connection::map_sqlite_error;

use super::error::ReviewError;
use super::model::Attendance;

/// `daily_reviews` 行。
#[derive(Debug, Clone)]
pub(crate) struct ReviewRow {
    pub work_date: String,
    pub status: String,
    pub no_work_confirmed: bool,
}

/// `daily_review_items` 行。
#[derive(Debug, Clone)]
pub(crate) struct ReviewItemRow {
    pub id: String,
    pub work_date: String,
    pub plan_item_id: Option<String>,
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
    pub source: String,
    pub result: Option<String>,
    pub sort_order: i64,
}

/// 某工作日的真实计划项（供复盘创建快照）。
#[derive(Debug, Clone)]
pub(crate) struct PlanSourceRow {
    pub plan_item_id: String,
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
}

/// 读取复盘主记录。
pub(crate) fn find_review(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Option<ReviewRow>, ReviewError> {
    connection
        .query_row(
            "SELECT work_date, status, no_work_confirmed \
             FROM daily_reviews WHERE work_date = ?1",
            params![work_date],
            |row| {
                Ok(ReviewRow {
                    work_date: row.get(0)?,
                    status: row.get(1)?,
                    no_work_confirmed: row.get::<_, i64>(2)? != 0,
                })
            },
        )
        .optional()
        .map_err(|error| map_error("查询每日复盘", database_path, error))
}

/// 未完成（pending/in_progress）的复盘日期，按最早优先排序。
pub(crate) fn list_open_review_dates(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<String>, ReviewError> {
    let mut statement = connection
        .prepare(
            "SELECT work_date FROM daily_reviews \
             WHERE status IN ('pending', 'in_progress') \
             ORDER BY work_date ASC",
        )
        .map_err(|error| map_error("准备查询未完成复盘", database_path, error))?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| map_error("读取未完成复盘", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析未完成复盘", database_path, error))
}

/// 新建复盘主记录。
pub(crate) fn insert_review(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    status: &str,
    timestamp: &str,
) -> Result<(), ReviewError> {
    transaction
        .execute(
            "INSERT INTO daily_reviews (work_date, status, no_work_confirmed, updated_at) \
             VALUES (?1, ?2, 0, ?3)",
            params![work_date, status, timestamp],
        )
        .map(|_| ())
        .map_err(|error| map_error("新建每日复盘", database_path, error))
}

/// 把复盘标记为进行中（保留首次开始时间）。
pub(crate) fn mark_in_progress(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    timestamp: &str,
) -> Result<usize, ReviewError> {
    transaction
        .execute(
            "UPDATE daily_reviews \
             SET status = 'in_progress', started_at = COALESCE(started_at, ?2), updated_at = ?2 \
             WHERE work_date = ?1 AND status IN ('pending', 'in_progress')",
            params![work_date, timestamp],
        )
        .map_err(|error| map_error("更新复盘为进行中", database_path, error))
}

/// 把复盘标记为完成。
pub(crate) fn mark_completed(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    no_work_confirmed: bool,
    timestamp: &str,
) -> Result<usize, ReviewError> {
    transaction
        .execute(
            "UPDATE daily_reviews \
             SET status = 'completed', no_work_confirmed = ?2, \
                 completed_at = ?3, updated_at = ?3 \
             WHERE work_date = ?1 AND status IN ('pending', 'in_progress')",
            params![work_date, if no_work_confirmed { 1 } else { 0 }, timestamp],
        )
        .map_err(|error| map_error("完成每日复盘", database_path, error))
}

/// 把复盘标记为整日跳过。
pub(crate) fn mark_skipped(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    timestamp: &str,
) -> Result<usize, ReviewError> {
    transaction
        .execute(
            "UPDATE daily_reviews \
             SET status = 'skipped', skipped_at = ?2, updated_at = ?2 \
             WHERE work_date = ?1 AND status IN ('pending', 'in_progress')",
            params![work_date, timestamp],
        )
        .map_err(|error| map_error("跳过每日复盘", database_path, error))
}

/// 读取某次复盘的全部条目（按顺序）。
pub(crate) fn list_review_items(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Vec<ReviewItemRow>, ReviewError> {
    let mut statement = connection
        .prepare(
            "SELECT id, work_date, plan_item_id, work_item_id, title_snapshot, \
                    project_name_snapshot, source, result, sort_order \
             FROM daily_review_items WHERE work_date = ?1 \
             ORDER BY sort_order ASC, id ASC",
        )
        .map_err(|error| map_error("准备查询复盘条目", database_path, error))?;
    let rows = statement
        .query_map(params![work_date], map_review_item_row)
        .map_err(|error| map_error("读取复盘条目", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析复盘条目", database_path, error))
}

/// 按 ID 读取一条复盘条目。
pub(crate) fn find_review_item(
    connection: &Connection,
    database_path: &Path,
    item_id: &str,
) -> Result<Option<ReviewItemRow>, ReviewError> {
    connection
        .query_row(
            "SELECT id, work_date, plan_item_id, work_item_id, title_snapshot, \
                    project_name_snapshot, source, result, sort_order \
             FROM daily_review_items WHERE id = ?1",
            params![item_id],
            map_review_item_row,
        )
        .optional()
        .map_err(|error| map_error("查询复盘条目", database_path, error))
}

fn map_review_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReviewItemRow> {
    Ok(ReviewItemRow {
        id: row.get(0)?,
        work_date: row.get(1)?,
        plan_item_id: row.get(2)?,
        work_item_id: row.get(3)?,
        title: row.get(4)?,
        project_name: row.get(5)?,
        source: row.get(6)?,
        result: row.get(7)?,
        sort_order: row.get(8)?,
    })
}

/// 写入一条复盘条目（计划项与补录项共用；补录项 `plan_item_id` 为 `NULL`）。
pub(crate) fn insert_review_item(
    transaction: &Transaction<'_>,
    database_path: &Path,
    item: &ReviewItemRow,
    timestamp: &str,
) -> Result<(), ReviewError> {
    transaction
        .execute(
            "INSERT INTO daily_review_items (\
                 id, work_date, plan_item_id, work_item_id, title_snapshot, \
                 project_name_snapshot, source, result, sort_order, created_at, updated_at\
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![
                item.id,
                item.work_date,
                item.plan_item_id,
                item.work_item_id,
                item.title,
                item.project_name,
                item.source,
                item.result,
                item.sort_order,
                timestamp
            ],
        )
        .map(|_| ())
        .map_err(|error| map_error("写入复盘条目", database_path, error))
}

/// 更新一条复盘条目的结果。
pub(crate) fn update_review_item_result(
    transaction: &Transaction<'_>,
    database_path: &Path,
    item_id: &str,
    result: &str,
    timestamp: &str,
) -> Result<usize, ReviewError> {
    transaction
        .execute(
            "UPDATE daily_review_items SET result = ?2, updated_at = ?3 WHERE id = ?1",
            params![item_id, result, timestamp],
        )
        .map_err(|error| map_error("保存复盘条目结果", database_path, error))
}

/// 把某日全部计划项写成“没做”，保留未执行快照。
pub(crate) fn mark_planned_items_not_executed(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    timestamp: &str,
) -> Result<usize, ReviewError> {
    transaction
        .execute(
            "UPDATE daily_review_items SET result = 'not_executed', updated_at = ?2 \
             WHERE work_date = ?1 AND source = 'planned'",
            params![work_date, timestamp],
        )
        .map_err(|error| map_error("保存未执行结果快照", database_path, error))
}

/// 某工作日的真实计划条目数（含已完成/已放弃，排除恢复前遗留行）。
pub(crate) fn count_plan_sources(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<i64, ReviewError> {
    connection
        .query_row(
            "SELECT COUNT(*) \
             FROM daily_plans dp \
             JOIN daily_plan_items dpi ON dpi.daily_plan_id = dp.id \
             WHERE dp.work_date = ?1 \
               AND (dpi.work_item_id IS NULL OR dpi.restore_watermark = COALESCE((\
                   SELECT MAX(rh.write_order) FROM work_item_history rh \
                   WHERE rh.work_item_id = dpi.work_item_id AND rh.event_type = 'restored'), 0))",
            params![work_date],
            |row| row.get(0),
        )
        .map_err(|error| map_error("统计工作日计划", database_path, error))
}

/// 读取某工作日的真实计划项快照来源。
pub(crate) fn list_plan_sources(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Vec<PlanSourceRow>, ReviewError> {
    let mut statement = connection
        .prepare(
            "SELECT dpi.id, dpi.work_item_id, \
                    CASE WHEN w.id IS NULL THEN dpi.work_title_snapshot ELSE w.title END, \
                    CASE WHEN w.id IS NULL THEN dpi.project_name_snapshot ELSE p.name END \
             FROM daily_plans dp \
             JOIN daily_plan_items dpi ON dpi.daily_plan_id = dp.id \
             LEFT JOIN work_items w ON w.id = dpi.work_item_id \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE dp.work_date = ?1 \
               AND (dpi.work_item_id IS NULL OR dpi.restore_watermark = COALESCE((\
                   SELECT MAX(rh.write_order) FROM work_item_history rh \
                   WHERE rh.work_item_id = dpi.work_item_id AND rh.event_type = 'restored'), 0)) \
             ORDER BY dpi.sort_order ASC, dpi.id ASC",
        )
        .map_err(|error| map_error("准备读取工作日计划", database_path, error))?;
    let rows = statement
        .query_map(params![work_date], |row| {
            Ok(PlanSourceRow {
                plan_item_id: row.get(0)?,
                work_item_id: row.get(1)?,
                title: row.get(2)?,
                project_name: row.get(3)?,
            })
        })
        .map_err(|error| map_error("读取工作日计划", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析工作日计划", database_path, error))
}

/// 读取某日到岗记录。
pub(crate) fn find_attendance(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Option<Attendance>, ReviewError> {
    connection
        .query_row(
            "SELECT work_date, planned_start_at, actual_arrival_at \
             FROM attendance_records WHERE work_date = ?1",
            params![work_date],
            |row| {
                Ok(Attendance {
                    work_date: row.get(0)?,
                    planned_start_at: row.get(1)?,
                    actual_arrival_at: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(|error| map_error("查询到岗记录", database_path, error))
}

/// 写入到岗记录；同日已有记录时不覆盖。
pub(crate) fn insert_attendance(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    planned_start_at: Option<&str>,
    actual_arrival_at: &str,
    recorded_at: &str,
) -> Result<bool, ReviewError> {
    transaction
        .execute(
            "INSERT INTO attendance_records \
                 (work_date, planned_start_at, actual_arrival_at, recorded_at) \
             VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(work_date) DO NOTHING",
            params![work_date, planned_start_at, actual_arrival_at, recorded_at],
        )
        .map(|inserted| inserted > 0)
        .map_err(|error| map_error("保存到岗记录", database_path, error))
}

/// 读取提醒状态。
pub(crate) fn reminder_state(
    connection: &Connection,
    database_path: &Path,
) -> Result<(Option<String>, Option<String>), ReviewError> {
    connection
        .query_row(
            "SELECT last_sent_at, last_sent_for_work_date FROM reminder_state WHERE singleton_id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| map_error("查询提醒状态", database_path, error))
}

/// 保存最后一次提醒时间（固定单行）。
pub(crate) fn save_reminder_state(
    transaction: &Transaction<'_>,
    database_path: &Path,
    last_sent_at: &str,
    work_date: &str,
    updated_at: &str,
) -> Result<(), ReviewError> {
    transaction
        .execute(
            "UPDATE reminder_state \
             SET last_sent_at = ?1, last_sent_for_work_date = ?2, updated_at = ?3 \
             WHERE singleton_id = 1",
            params![last_sent_at, work_date, updated_at],
        )
        .map(|_| ())
        .map_err(|error| map_error("保存提醒状态", database_path, error))
}

/// 读取项目名称；项目不存在或未关联时返回 `None`。
pub(crate) fn project_name(
    connection: &Connection,
    database_path: &Path,
    project_id: Option<&str>,
) -> Result<Option<String>, ReviewError> {
    let Some(project_id) = project_id else {
        return Ok(None);
    };
    connection
        .query_row(
            "SELECT name FROM projects WHERE id = ?1",
            params![project_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| map_error("查询项目名称", database_path, error))
}

fn map_error(context: &'static str, database_path: &Path, error: rusqlite::Error) -> ReviewError {
    ReviewError::Database(map_sqlite_error(context, database_path, error))
}
