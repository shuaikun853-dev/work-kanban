//! M2 每日工作管理 SQL 访问（只允许由 Rust Core 调用）。
//!
//! 所有 SQL 使用参数绑定；仓储层不决定事务边界，写事务由
//! [`super::service::DailyWorkService`] 或 [`crate::work_items::WorkItemService`]
//! 通过 [`crate::database::Database::write_transaction`] 建立。
//!
//! 查询列顺序必须与对应 `map_*` 函数一致。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::database::connection::map_sqlite_error;

use super::error::DailyWorkError;
use super::model::{
    CompletedTodayItem, DailyPlanItem, FollowUpItem, GlobalPriorityItem, UpcomingDay, WorkLog,
    WorkspaceSnapshot,
};

/// 计划项查询列（含快照回退），必须与 [`map_plan_item_row`] 一致。
///
/// 活跃条件：事项存在时必须是未开始/进行中，且计划行的 `restore_watermark` 等于该事项
/// 当前最新一次 `restored` 历史事件的 `write_order`（0 表示从未恢复）。用 SQLite 持久化
/// 写入顺序而不是系统时钟判断“计划是否在最近一次恢复之后写入”；恢复与重新安排落在同一
/// 毫秒或系统时钟回拨时也不会把旧计划误判为活跃。
const PLAN_ITEM_SELECT: &str = "\
    SELECT dpi.id, dpi.work_item_id, \
           CASE WHEN w.id IS NULL THEN dpi.work_title_snapshot ELSE w.title END, \
           CASE WHEN w.id IS NULL THEN dpi.project_name_snapshot ELSE p.name END, \
           w.importance, w.urgency, w.due_date, w.lifecycle_status, \
           w.pinned_rank IS NOT NULL \
    FROM daily_plans dp \
    JOIN daily_plan_items dpi ON dpi.daily_plan_id = dp.id \
    LEFT JOIN work_items w ON w.id = dpi.work_item_id \
    LEFT JOIN projects p ON p.id = w.project_id \
    WHERE dp.work_date = ?1 \
      AND (w.id IS NULL \
           OR (w.lifecycle_status IN ('not_started', 'in_progress') \
               AND dpi.restore_watermark = COALESCE((\
                   SELECT MAX(rh.write_order) FROM work_item_history rh \
                   WHERE rh.work_item_id = w.id AND rh.event_type = 'restored'), 0))) \
    ORDER BY dpi.sort_order ASC, dpi.id ASC";

/// 按工作日期读取当天计划项（已按每日顺序排序）。
pub(crate) fn list_plan_items(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Vec<DailyPlanItem>, DailyWorkError> {
    let mut statement = connection
        .prepare(PLAN_ITEM_SELECT)
        .map_err(|error| map_error("查询每日计划项", database_path, error))?;
    let rows = statement
        .query_map(params![work_date], map_plan_item_row)
        .map_err(|error| map_error("读取每日计划项", database_path, error))?;

    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|error| map_error("解析每日计划项", database_path, error))?);
    }
    Ok(items)
}

/// 读取未来若干天的计划（包含没有计划的日期，`items` 为空）。
pub(crate) fn list_upcoming_days(
    connection: &Connection,
    database_path: &Path,
    dates: &[String],
) -> Result<Vec<UpcomingDay>, DailyWorkError> {
    let mut days = Vec::with_capacity(dates.len());
    for date in dates {
        days.push(UpcomingDay {
            date: date.clone(),
            items: list_plan_items(connection, database_path, date)?,
        });
    }
    Ok(days)
}

/// 按业务日期查找计划容器 ID；不存在返回 `None`。
pub(crate) fn find_plan_id(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Option<String>, DailyWorkError> {
    connection
        .query_row(
            "SELECT id FROM daily_plans WHERE work_date = ?1",
            params![work_date],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| map_error("查询每日计划", database_path, error))
}

/// 插入一个工作日期对应的计划容器。
pub(crate) fn insert_plan(
    transaction: &Transaction<'_>,
    database_path: &Path,
    id: &str,
    work_date: &str,
    timestamp: &str,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?3)",
            params![id, work_date, timestamp],
        )
        .map_err(|error| map_error("创建每日计划", database_path, error))?;
    Ok(())
}

/// 写事务内更新计划容器的更新时间。
pub(crate) fn touch_plan(
    transaction: &Transaction<'_>,
    database_path: &Path,
    plan_id: &str,
    timestamp: &str,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "UPDATE daily_plans SET updated_at = ?2 WHERE id = ?1",
            params![plan_id, timestamp],
        )
        .map_err(|error| map_error("更新每日计划", database_path, error))?;
    Ok(())
}

/// 同一事项在同一日期已存在的计划行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlanItemRow {
    pub id: String,
    /// 写入该计划行时该事项最近一次 `restored` 事件的 `write_order`；0 表示从未恢复。
    /// 与当前最新恢复事件的写入顺序不一致时，该行只是恢复前旧计划的历史快照。
    pub restore_watermark: i64,
}

/// 查找同一事项在该日期的计划项。
pub(crate) fn find_plan_item(
    transaction: &Transaction<'_>,
    database_path: &Path,
    plan_id: &str,
    work_item_id: &str,
) -> Result<Option<PlanItemRow>, DailyWorkError> {
    transaction
        .query_row(
            "SELECT id, restore_watermark FROM daily_plan_items \
             WHERE daily_plan_id = ?1 AND work_item_id = ?2",
            params![plan_id, work_item_id],
            |row| {
                Ok(PlanItemRow {
                    id: row.get(0)?,
                    restore_watermark: row.get(1)?,
                })
            },
        )
        .optional()
        .map_err(|error| map_error("检查每日计划项", database_path, error))
}

/// 重新安排一项已存在计划（恢复后重新安排的场景）：刷新快照与恢复水位、追加到当天末尾。
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_plan_item_snapshot(
    transaction: &Transaction<'_>,
    database_path: &Path,
    item_id: &str,
    project_id: Option<&str>,
    work_title_snapshot: &str,
    project_name_snapshot: Option<&str>,
    sort_order: i64,
    restore_watermark: i64,
    timestamp: &str,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "UPDATE daily_plan_items SET project_id = ?2, work_title_snapshot = ?3, \
                 project_name_snapshot = ?4, sort_order = ?5, restore_watermark = ?6, \
                 updated_at = ?7 \
             WHERE id = ?1",
            params![
                item_id,
                project_id,
                work_title_snapshot,
                project_name_snapshot,
                sort_order,
                restore_watermark,
                timestamp
            ],
        )
        .map_err(|error| map_error("更新每日计划项快照", database_path, error))?;
    Ok(())
}

/// 写事务内的计划排序号：当前最大值 + 1；没有计划项时从 1 开始。
pub(crate) fn next_plan_item_sort_order(
    transaction: &Transaction<'_>,
    database_path: &Path,
    plan_id: &str,
) -> Result<i64, DailyWorkError> {
    transaction
        .query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM daily_plan_items \
             WHERE daily_plan_id = ?1",
            params![plan_id],
            |row| row.get(0),
        )
        .map_err(|error| map_error("计算每日计划顺序", database_path, error))
}

/// 插入一项每日计划（标题/项目快照由调用方在写事务内读取后传入）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn insert_plan_item(
    transaction: &Transaction<'_>,
    database_path: &Path,
    id: &str,
    plan_id: &str,
    work_item_id: &str,
    project_id: Option<&str>,
    work_title_snapshot: &str,
    project_name_snapshot: Option<&str>,
    sort_order: i64,
    restore_watermark: i64,
    timestamp: &str,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "INSERT INTO daily_plan_items (\
                 id, daily_plan_id, work_item_id, project_id, work_title_snapshot, \
                 project_name_snapshot, sort_order, restore_watermark, created_at, updated_at\
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                id,
                plan_id,
                work_item_id,
                project_id,
                work_title_snapshot,
                project_name_snapshot,
                sort_order,
                restore_watermark,
                timestamp
            ],
        )
        .map_err(|error| map_error("写入每日计划项", database_path, error))?;
    Ok(())
}

/// 按每日顺序返回“可见”计划项 ID：未开始/进行中且恢复水位等于最新一次恢复，或工作事项已缺失的快照行。
///
/// 已完成/已放弃/恢复后遗留的待安排计划行只作为历史快照保留，不参与每日排序；
/// 该集合必须与 [`list_plan_items`] 返回的项完全一致。
pub(crate) fn list_visible_plan_item_ids(
    connection: &Connection,
    database_path: &Path,
    plan_id: &str,
) -> Result<Vec<String>, DailyWorkError> {
    let mut statement = connection
        .prepare(
            "SELECT dpi.id \
             FROM daily_plan_items dpi \
             LEFT JOIN work_items w ON w.id = dpi.work_item_id \
             WHERE dpi.daily_plan_id = ?1 \
               AND (w.id IS NULL \
                    OR (w.lifecycle_status IN ('not_started', 'in_progress') \
                        AND dpi.restore_watermark = COALESCE((\
                            SELECT MAX(rh.write_order) FROM work_item_history rh \
                            WHERE rh.work_item_id = w.id AND rh.event_type = 'restored'), 0))) \
             ORDER BY dpi.sort_order ASC, dpi.id ASC",
        )
        .map_err(|error| map_error("查询可见每日计划项顺序", database_path, error))?;
    let rows = statement
        .query_map(params![plan_id], |row| row.get::<_, String>(0))
        .map_err(|error| map_error("读取可见每日计划项顺序", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析可见每日计划项顺序", database_path, error))
}

/// 某工作事项最新一次恢复事件的实际写入顺序（`write_order`）；从未恢复时返回 0。
///
/// 计划行写入时把该值保存为 `restore_watermark`；读回时只有水位仍等于最新恢复写入顺序的
/// 计划行才活跃。使用 SQLite 持久化写入顺序而不是 `occurred_at`，不依赖系统时钟。
pub(crate) fn latest_restored_write_order(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<i64, DailyWorkError> {
    connection
        .query_row(
            "SELECT COALESCE(MAX(write_order), 0) FROM work_item_history \
             WHERE work_item_id = ?1 AND event_type = 'restored'",
            params![work_item_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|error| map_error("查询工作事项恢复写入顺序", database_path, error))
}

/// 更新一个计划项的排序号。
pub(crate) fn update_plan_item_sort_order(
    transaction: &Transaction<'_>,
    database_path: &Path,
    item_id: &str,
    sort_order: i64,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "UPDATE daily_plan_items SET sort_order = ?2 WHERE id = ?1",
            params![item_id, sort_order],
        )
        .map_err(|error| map_error("更新每日计划顺序", database_path, error))?;
    Ok(())
}

/// 读取当前工作指针（固定单行）。
///
/// 返回 `(current_work_item_id, changed_at)`；行不存在时返回 `None`。
pub(crate) fn load_focus_row(
    connection: &Connection,
    database_path: &Path,
) -> Result<Option<(Option<String>, String)>, DailyWorkError> {
    connection
        .query_row(
            "SELECT current_work_item_id, changed_at FROM focus_state WHERE singleton_id = 1",
            [],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|error| map_error("查询当前工作指针", database_path, error))
}

/// 写事务内更新当前工作指针（固定单行）。
pub(crate) fn set_focus_row(
    transaction: &Transaction<'_>,
    database_path: &Path,
    current_work_item_id: Option<&str>,
    changed_at: &str,
) -> Result<(), DailyWorkError> {
    let changed = transaction
        .execute(
            "UPDATE focus_state SET current_work_item_id = ?1, changed_at = ?2 \
             WHERE singleton_id = 1",
            params![current_work_item_id, changed_at],
        )
        .map_err(|error| map_error("更新当前工作指针", database_path, error))?;
    if changed != 1 {
        return Err(DailyWorkError::Database(
            crate::error::DatabaseError::Sqlite {
                context: "更新当前工作指针",
                detail: "focus_state 缺少固定单行记录，数据库状态异常".to_string(),
            },
        ));
    }
    Ok(())
}

/// 一条待写入的当前工作切换事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FocusEventRow {
    pub id: String,
    pub event_type: &'static str,
    pub from_work_item_id: Option<String>,
    pub to_work_item_id: Option<String>,
    pub occurred_at: String,
    pub pending_follow_up: bool,
}

/// 追加一条当前工作切换/跳过/结束事件。
pub(crate) fn insert_focus_event(
    transaction: &Transaction<'_>,
    database_path: &Path,
    event: &FocusEventRow,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "INSERT INTO focus_switch_events (\
                 id, event_type, from_work_item_id, to_work_item_id, occurred_at, pending_follow_up\
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                event.id,
                event.event_type,
                event.from_work_item_id,
                event.to_work_item_id,
                event.occurred_at,
                event.pending_follow_up
            ],
        )
        .map_err(|error| map_error("写入当前工作切换事件", database_path, error))?;
    Ok(())
}

/// 读取某工作事项当前的项目名称（未归属或不存在时为 `None`）。
pub(crate) fn find_project_name(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Option<String>, DailyWorkError> {
    connection
        .query_row(
            "SELECT p.name FROM work_items w \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE w.id = ?1",
            params![work_item_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|error| map_error("查询工作事项项目", database_path, error))
        .map(|value| value.flatten())
}

/// 读取当前工作指针指向的事项详情。
pub(crate) fn load_current_work(
    connection: &Connection,
    database_path: &Path,
) -> Result<Option<super::model::CurrentWork>, DailyWorkError> {
    let Some((Some(work_item_id), changed_at)) = load_focus_row(connection, database_path)? else {
        return Ok(None);
    };
    let Some(work_item) =
        crate::work_items::repository::find(connection, database_path, &work_item_id)?
    else {
        return Ok(None);
    };
    Ok(Some(super::model::CurrentWork {
        id: work_item.id,
        title: work_item.title,
        project_name: find_project_name(connection, database_path, &work_item_id)?,
        importance: work_item.importance,
        urgency: work_item.urgency,
        due_date: work_item.due_date,
        lifecycle_status: work_item.lifecycle_status,
        changed_at,
    }))
}

/// 读取今日明确完成的工作（依据今日范围内的 `completed` 历史，且当前状态仍为已完成）。
pub(crate) fn list_completed_today(
    connection: &Connection,
    database_path: &Path,
    start_utc: &str,
    end_utc: &str,
) -> Result<Vec<CompletedTodayItem>, DailyWorkError> {
    let mut statement = connection
        .prepare(
            "SELECT w.id, w.title, p.name, w.importance, w.urgency, w.due_date, \
                    (SELECT MAX(h.occurred_at) FROM work_item_history h \
                      WHERE h.work_item_id = w.id AND h.event_type = 'completed') AS completed_at \
             FROM work_items w \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE w.lifecycle_status = 'completed' \
               AND EXISTS (SELECT 1 FROM work_item_history h2 \
                           WHERE h2.work_item_id = w.id AND h2.event_type = 'completed' \
                             AND h2.occurred_at >= ?1 AND h2.occurred_at < ?2) \
             ORDER BY completed_at DESC, w.id DESC",
        )
        .map_err(|error| map_error("查询今日已完成工作", database_path, error))?;
    let rows = statement
        .query_map(params![start_utc, end_utc], |row| {
            Ok(CompletedTodayItem {
                id: row.get(0)?,
                title: row.get(1)?,
                project_name: row.get(2)?,
                importance: row.get(3)?,
                urgency: row.get(4)?,
                due_date: row.get(5)?,
                completed_at: row.get(6)?,
            })
        })
        .map_err(|error| map_error("读取今日已完成工作", database_path, error))?;

    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|error| map_error("解析今日已完成工作", database_path, error))?);
    }
    Ok(items)
}

/// 读取待跟进事项：未解决的暂时跳过事件按工作事项去重，旧的在前。
pub(crate) fn list_follow_ups(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<FollowUpItem>, DailyWorkError> {
    let mut statement = connection
        .prepare(
            "SELECT f.from_work_item_id, w.title, p.name, w.lifecycle_status, \
                    MAX(f.occurred_at) AS last_skipped_at, COUNT(*) AS pending_count \
             FROM focus_switch_events f \
             JOIN work_items w ON w.id = f.from_work_item_id \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE f.pending_follow_up = 1 AND f.resolved_at IS NULL \
             GROUP BY f.from_work_item_id, w.title, p.name, w.lifecycle_status \
             ORDER BY MAX(f.write_order) ASC",
        )
        .map_err(|error| map_error("查询待跟进事项", database_path, error))?;
    let rows = statement
        .query_map([], |row| {
            Ok(FollowUpItem {
                work_item_id: row.get(0)?,
                title: row.get(1)?,
                project_name: row.get(2)?,
                lifecycle_status: row.get(3)?,
                last_skipped_at: row.get(4)?,
                pending_event_count: row.get(5)?,
            })
        })
        .map_err(|error| map_error("读取待跟进事项", database_path, error))?;

    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|error| map_error("解析待跟进事项", database_path, error))?);
    }
    Ok(items)
}

/// 读取全局优先级列表：置顶优先，其余按评分降序、创建时间/ID 稳定次级键。
///
/// 只包含未开始/进行中事项；待安排不参与自动排序，已完成/已放弃不参与。
pub(crate) fn list_global_priority(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<GlobalPriorityItem>, DailyWorkError> {
    let mut statement = connection
        .prepare(
            "SELECT w.id, w.title, p.name, w.importance, w.urgency, \
                    COALESCE(w.importance, 0) + COALESCE(w.urgency, 0) AS priority_score, \
                    w.lifecycle_status, w.due_date, w.pinned_rank IS NOT NULL, w.pinned_rank \
             FROM work_items w \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE w.lifecycle_status IN ('not_started', 'in_progress') \
             ORDER BY (w.pinned_rank IS NOT NULL) DESC, w.pinned_rank ASC, \
                      priority_score DESC, w.created_at DESC, w.id DESC",
        )
        .map_err(|error| map_error("查询全局优先级", database_path, error))?;
    let rows = statement
        .query_map([], |row| {
            Ok(GlobalPriorityItem {
                id: row.get(0)?,
                title: row.get(1)?,
                project_name: row.get(2)?,
                importance: row.get(3)?,
                urgency: row.get(4)?,
                priority_score: row.get(5)?,
                lifecycle_status: row.get(6)?,
                due_date: row.get(7)?,
                is_pinned: row.get::<_, i64>(8)? != 0,
                pinned_rank: row.get(9)?,
            })
        })
        .map_err(|error| map_error("读取全局优先级", database_path, error))?;

    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|error| map_error("解析全局优先级", database_path, error))?);
    }
    Ok(items)
}

/// 清除一个事项的置顶顺序。
pub(crate) fn clear_pinned_rank(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "UPDATE work_items SET pinned_rank = NULL WHERE id = ?1",
            params![work_item_id],
        )
        .map_err(|error| map_error("取消工作事项置顶", database_path, error))?;
    Ok(())
}

/// 当前最大置顶顺序；没有置顶事项时返回 0。
pub(crate) fn max_pinned_rank(
    transaction: &Transaction<'_>,
    database_path: &Path,
) -> Result<i64, DailyWorkError> {
    transaction
        .query_row(
            "SELECT COALESCE(MAX(pinned_rank), 0) FROM work_items WHERE pinned_rank IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .map_err(|error| map_error("计算置顶顺序", database_path, error))
}

/// 按置顶顺序返回置顶事项 ID。
pub(crate) fn list_pinned_ids(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<String>, DailyWorkError> {
    let mut statement = connection
        .prepare(
            "SELECT id FROM work_items WHERE pinned_rank IS NOT NULL \
             ORDER BY pinned_rank ASC, id ASC",
        )
        .map_err(|error| map_error("查询置顶顺序", database_path, error))?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| map_error("读取置顶顺序", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析置顶顺序", database_path, error))
}

/// 更新一个事项的置顶顺序。
pub(crate) fn set_pinned_rank(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
    pinned_rank: i64,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "UPDATE work_items SET pinned_rank = ?2 WHERE id = ?1",
            params![work_item_id, pinned_rank],
        )
        .map_err(|error| map_error("更新工作事项置顶顺序", database_path, error))?;
    Ok(())
}

/// 解决某事项全部未解决的待补充进度事件。
pub(crate) fn resolve_pending_follow_ups(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
    resolved_at: &str,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "UPDATE focus_switch_events SET resolved_at = ?2 \
             WHERE from_work_item_id = ?1 AND pending_follow_up = 1 AND resolved_at IS NULL",
            params![work_item_id, resolved_at],
        )
        .map_err(|error| map_error("解决待补充进度事件", database_path, error))?;
    Ok(())
}

/// 某事项是否存在未解决的“暂时跳过”待补充事件。
///
/// 已完成/已放弃事项仅在存在此类事件时允许补录进度。
pub(crate) fn has_unresolved_pending_follow_up(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
) -> Result<bool, DailyWorkError> {
    transaction
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM focus_switch_events \
             WHERE from_work_item_id = ?1 AND pending_follow_up = 1 AND resolved_at IS NULL)",
            params![work_item_id],
            |row| row.get::<_, i64>(0),
        )
        .map(|flag| flag != 0)
        .map_err(|error| map_error("检查待补充进度事件", database_path, error))
}

/// 追加一条工作进度记录；`write_order` 由 SQLite 递增并持久化。
pub(crate) fn insert_work_log(
    transaction: &Transaction<'_>,
    database_path: &Path,
    log: &WorkLog,
) -> Result<(), DailyWorkError> {
    transaction
        .execute(
            "INSERT INTO work_logs (\
                 id, work_item_id, work_date, what_done, current_progress, problem, \
                 solution, next_step, created_at\
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                log.id,
                log.work_item_id,
                log.work_date,
                log.what_done,
                log.current_progress,
                log.problem,
                log.solution,
                log.next_step,
                log.created_at
            ],
        )
        .map_err(|error| map_error("追加工作进度记录", database_path, error))?;
    Ok(())
}

/// 按追加顺序（write_order）返回某工作的全部进度记录。
pub(crate) fn list_work_logs(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Vec<WorkLog>, DailyWorkError> {
    let mut statement = connection
        .prepare(
            "SELECT id, work_item_id, work_date, what_done, current_progress, problem, \
                    solution, next_step, created_at \
             FROM work_logs WHERE work_item_id = ?1 ORDER BY write_order ASC",
        )
        .map_err(|error| map_error("查询工作进度记录", database_path, error))?;
    let rows = statement
        .query_map(params![work_item_id], |row| {
            Ok(WorkLog {
                id: row.get(0)?,
                work_item_id: row.get(1)?,
                work_date: row.get(2)?,
                what_done: row.get(3)?,
                current_progress: row.get(4)?,
                problem: row.get(5)?,
                solution: row.get(6)?,
                next_step: row.get(7)?,
                created_at: row.get(8)?,
            })
        })
        .map_err(|error| map_error("读取工作进度记录", database_path, error))?;

    let mut logs = Vec::new();
    for row in rows {
        logs.push(row.map_err(|error| map_error("解析工作进度记录", database_path, error))?);
    }
    Ok(logs)
}

/// 组合四个页面共用的只读快照。
pub(crate) fn load_snapshot(
    connection: &Connection,
    database_path: &Path,
    business_date: &str,
    upcoming_dates: &[String],
    completed_start_utc: &str,
    completed_end_utc: &str,
    pending_work_items: Vec<crate::work_items::PendingWorkItem>,
) -> Result<WorkspaceSnapshot, DailyWorkError> {
    Ok(WorkspaceSnapshot {
        business_date: business_date.to_string(),
        today_plan: list_plan_items(connection, database_path, business_date)?,
        upcoming_days: list_upcoming_days(connection, database_path, upcoming_dates)?,
        current_work: load_current_work(connection, database_path)?,
        completed_today: list_completed_today(
            connection,
            database_path,
            completed_start_utc,
            completed_end_utc,
        )?,
        follow_ups: list_follow_ups(connection, database_path)?,
        global_priority: list_global_priority(connection, database_path)?,
        pending_work_items,
    })
}

fn map_plan_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DailyPlanItem> {
    Ok(DailyPlanItem {
        id: row.get(0)?,
        work_item_id: row.get(1)?,
        title: row.get(2)?,
        project_name: row.get(3)?,
        importance: row.get(4)?,
        urgency: row.get(5)?,
        due_date: row.get(6)?,
        lifecycle_status: row.get(7)?,
        is_pinned: row.get::<_, i64>(8)? != 0,
    })
}

fn map_error(
    context: &'static str,
    database_path: &Path,
    error: rusqlite::Error,
) -> DailyWorkError {
    DailyWorkError::Database(map_sqlite_error(context, database_path, error))
}
