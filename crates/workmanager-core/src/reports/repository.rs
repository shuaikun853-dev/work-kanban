//! M4 日报快照与历史查询的参数化 SQL。
//!
//! 事务边界由 [`super::service::ReportsService`] 通过
//! [`crate::database::Database::write_transaction`] 建立；仓储层不执行任意 SQL 字符串。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::daily_work::WorkLog;
use crate::database::connection::map_sqlite_error;
use crate::work_items::WorkItemHistory;

use super::error::ReportError;

/// `daily_report_snapshots` 行。
#[derive(Debug, Clone)]
pub(crate) struct SnapshotRow {
    pub work_date: String,
    pub review_status: String,
    pub summary_json: String,
    pub generated_at: String,
}

/// 某日的计划项原始快照（标题/项目取计划当时的快照列，不取事项当前值）。
#[derive(Debug, Clone)]
pub(crate) struct PlanRow {
    pub plan_item_id: String,
    pub work_item_id: Option<String>,
    pub project_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
    pub sort_order: i64,
}

/// 某日的复盘条目快照。
#[derive(Debug, Clone)]
pub(crate) struct ReviewItemRow {
    pub id: String,
    pub plan_item_id: Option<String>,
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
    pub source: String,
    pub result: Option<String>,
    pub sort_order: i64,
}

/// 某日的一条进度记录（只取生成摘要所需字段）。
#[derive(Debug, Clone)]
pub(crate) struct DateLogRow {
    pub work_item_id: String,
    pub what_done: String,
    pub current_progress: Option<String>,
    pub next_step: Option<String>,
}

/// 工作事项及其当前项目（用于历史筛选与补录项目 ID 解析）。
#[derive(Debug, Clone)]
pub(crate) struct WorkItemRow {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub lifecycle_status: String,
}

/// 一次生命周期完成事件；`review_work_date` 是同一事务内确认复盘的日期。
#[derive(Debug, Clone)]
pub(crate) struct CompletionEventRow {
    pub work_item_id: String,
    pub occurred_at: String,
    pub review_work_date: Option<String>,
}

pub(crate) fn find_snapshot(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Option<SnapshotRow>, ReportError> {
    connection
        .query_row(
            "SELECT work_date, review_status, summary_json, generated_at \
             FROM daily_report_snapshots WHERE work_date = ?1",
            params![work_date],
            |row| {
                Ok(SnapshotRow {
                    work_date: row.get(0)?,
                    review_status: row.get(1)?,
                    summary_json: row.get(2)?,
                    generated_at: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|error| map_error("查询日报快照", database_path, error))
}

/// 按日期范围读取快照；`from` / `to` 为空表示不设边界。
pub(crate) fn list_snapshots(
    connection: &Connection,
    database_path: &Path,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<Vec<SnapshotRow>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT work_date, review_status, summary_json, generated_at \
             FROM daily_report_snapshots \
             WHERE (?1 IS NULL OR work_date >= ?1) AND (?2 IS NULL OR work_date <= ?2) \
             ORDER BY work_date ASC",
        )
        .map_err(|error| map_error("准备查询日报快照", database_path, error))?;
    let rows = statement
        .query_map(params![from, to], |row| {
            Ok(SnapshotRow {
                work_date: row.get(0)?,
                review_status: row.get(1)?,
                summary_json: row.get(2)?,
                generated_at: row.get(3)?,
            })
        })
        .map_err(|error| map_error("读取日报快照", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析日报快照", database_path, error))
}

/// 已有快照的日期集合。
pub(crate) fn list_snapshot_dates(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<String>, ReportError> {
    let mut statement = connection
        .prepare("SELECT work_date FROM daily_report_snapshots ORDER BY work_date ASC")
        .map_err(|error| map_error("准备查询日报日期", database_path, error))?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| map_error("读取日报日期", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析日报日期", database_path, error))
}

/// 全部生命周期完成事件（按持久写入顺序）。
///
/// M3 复盘确认完成时，`daily_review_items.updated_at` 与完成事件的 `occurred_at`
/// 在同一事务内写成同一时间戳；据此把完成事实归回被复盘的工作日期。
pub(crate) fn list_completion_events(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<CompletionEventRow>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT h.work_item_id, h.occurred_at, (\
                 SELECT ri.work_date FROM daily_review_items ri \
                 WHERE ri.work_item_id = h.work_item_id \
                   AND ri.result = 'completed' \
                   AND ri.updated_at = h.occurred_at \
                 ORDER BY ri.work_date ASC \
                 LIMIT 1) \
             FROM work_item_history h \
             WHERE h.event_type = 'completed' \
             ORDER BY h.write_order ASC",
        )
        .map_err(|error| map_error("准备查询生命周期完成事件", database_path, error))?;
    let rows = statement
        .query_map([], |row| {
            Ok(CompletionEventRow {
                work_item_id: row.get(0)?,
                occurred_at: row.get(1)?,
                review_work_date: row.get(2)?,
            })
        })
        .map_err(|error| map_error("读取生命周期完成事件", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析生命周期完成事件", database_path, error))
}

/// 写入或刷新一份日报；同一工作日只保留一行，首次生成时间不变。
pub(crate) fn upsert_snapshot(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_date: &str,
    review_status: &str,
    summary_json: &str,
    timestamp: &str,
) -> Result<(), ReportError> {
    transaction
        .execute(
            "INSERT INTO daily_report_snapshots \
                 (work_date, review_status, summary_json, generated_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?4) \
             ON CONFLICT(work_date) DO UPDATE SET \
                 review_status = excluded.review_status, \
                 summary_json = excluded.summary_json, \
                 updated_at = excluded.updated_at",
            params![work_date, review_status, summary_json, timestamp],
        )
        .map(|_| ())
        .map_err(|error| map_error("保存日报快照", database_path, error))
}

/// 某日是否有真实计划或复盘记录；没有时不为该日伪造日报。
pub(crate) fn has_source_data(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<bool, ReportError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM daily_plans WHERE work_date = ?1) \
                  OR EXISTS(SELECT 1 FROM daily_reviews WHERE work_date = ?1)",
            params![work_date],
            |row| row.get::<_, i64>(0),
        )
        .map(|value| value != 0)
        .map_err(|error| map_error("查询日报来源数据", database_path, error))
}

/// 有真实计划或复盘的工作日期；只返回不晚于 `up_to` 的日期。
pub(crate) fn list_source_dates(
    connection: &Connection,
    database_path: &Path,
    from: Option<&str>,
    to: Option<&str>,
    up_to: &str,
) -> Result<Vec<String>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT work_date FROM daily_plans \
             WHERE work_date <= ?3 \
               AND (?1 IS NULL OR work_date >= ?1) AND (?2 IS NULL OR work_date <= ?2) \
             UNION \
             SELECT work_date FROM daily_reviews \
             WHERE work_date <= ?3 \
               AND (?1 IS NULL OR work_date >= ?1) AND (?2 IS NULL OR work_date <= ?2) \
             ORDER BY work_date ASC",
        )
        .map_err(|error| map_error("准备查询日报来源日期", database_path, error))?;
    let rows = statement
        .query_map(params![from, to, up_to], |row| row.get::<_, String>(0))
        .map_err(|error| map_error("读取日报来源日期", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析日报来源日期", database_path, error))
}

/// 某日复盘状态；没有复盘记录时返回 `None`。
pub(crate) fn review_status(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Option<(String, bool)>, ReportError> {
    connection
        .query_row(
            "SELECT status, no_work_confirmed FROM daily_reviews WHERE work_date = ?1",
            params![work_date],
            |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0)),
        )
        .optional()
        .map_err(|error| map_error("查询复盘状态", database_path, error))
}

/// 某日的真实计划项；标题/项目只取计划当时的快照。
///
/// 历史报表读取真实存在过的计划，不应用 M2 当前计划可见性的恢复水位规则。
pub(crate) fn list_plan_rows(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Vec<PlanRow>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT dpi.id, dpi.work_item_id, dpi.project_id, dpi.work_title_snapshot, \
                    dpi.project_name_snapshot, dpi.sort_order \
             FROM daily_plans dp \
             JOIN daily_plan_items dpi ON dpi.daily_plan_id = dp.id \
             WHERE dp.work_date = ?1 \
             ORDER BY dpi.sort_order ASC, dpi.id ASC",
        )
        .map_err(|error| map_error("准备查询每日计划快照", database_path, error))?;
    let rows = statement
        .query_map(params![work_date], |row| {
            Ok(PlanRow {
                plan_item_id: row.get(0)?,
                work_item_id: row.get(1)?,
                project_id: row.get(2)?,
                title: row.get(3)?,
                project_name: row.get(4)?,
                sort_order: row.get(5)?,
            })
        })
        .map_err(|error| map_error("读取每日计划快照", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析每日计划快照", database_path, error))
}

/// 某日的复盘条目快照。
pub(crate) fn list_review_item_rows(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Vec<ReviewItemRow>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT id, plan_item_id, work_item_id, title_snapshot, project_name_snapshot, \
                    source, result, sort_order \
             FROM daily_review_items WHERE work_date = ?1 \
             ORDER BY sort_order ASC, id ASC",
        )
        .map_err(|error| map_error("准备查询复盘条目快照", database_path, error))?;
    let rows = statement
        .query_map(params![work_date], |row| {
            Ok(ReviewItemRow {
                id: row.get(0)?,
                plan_item_id: row.get(1)?,
                work_item_id: row.get(2)?,
                title: row.get(3)?,
                project_name: row.get(4)?,
                source: row.get(5)?,
                result: row.get(6)?,
                sort_order: row.get(7)?,
            })
        })
        .map_err(|error| map_error("读取复盘条目快照", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析复盘条目快照", database_path, error))
}

/// 某日全部进度记录，按写入顺序返回；后者覆盖前者的摘要。
pub(crate) fn list_date_logs(
    connection: &Connection,
    database_path: &Path,
    work_date: &str,
) -> Result<Vec<DateLogRow>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT work_item_id, what_done, current_progress, next_step \
             FROM work_logs WHERE work_date = ?1 ORDER BY write_order ASC",
        )
        .map_err(|error| map_error("准备查询当日进度记录", database_path, error))?;
    let rows = statement
        .query_map(params![work_date], |row| {
            Ok(DateLogRow {
                work_item_id: row.get(0)?,
                what_done: row.get(1)?,
                current_progress: row.get(2)?,
                next_step: row.get(3)?,
            })
        })
        .map_err(|error| map_error("读取当日进度记录", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析当日进度记录", database_path, error))
}

/// 全部工作事项及当前项目，用于历史筛选和补录项目 ID 解析。
pub(crate) fn list_work_items(
    connection: &Connection,
    database_path: &Path,
) -> Result<Vec<WorkItemRow>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT w.id, w.title, w.project_id, p.name, w.lifecycle_status \
             FROM work_items w LEFT JOIN projects p ON p.id = w.project_id \
             ORDER BY w.title ASC, w.id ASC",
        )
        .map_err(|error| map_error("准备查询工作事项", database_path, error))?;
    let rows = statement
        .query_map([], |row| {
            Ok(WorkItemRow {
                id: row.get(0)?,
                title: row.get(1)?,
                project_id: row.get(2)?,
                project_name: row.get(3)?,
                lifecycle_status: row.get(4)?,
            })
        })
        .map_err(|error| map_error("读取工作事项", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析工作事项", database_path, error))
}

/// 项目名称；项目不存在或未找到时返回 `None`。
pub(crate) fn find_project_name(
    connection: &Connection,
    database_path: &Path,
    project_id: &str,
) -> Result<Option<String>, ReportError> {
    connection
        .query_row(
            "SELECT name FROM projects WHERE id = ?1",
            params![project_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| map_error("查询项目名称", database_path, error))
}

/// 一项工作的全部进度记录（按追加顺序）。
pub(crate) fn list_item_logs(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Vec<WorkLog>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT id, work_item_id, work_date, what_done, current_progress, problem, \
                    solution, next_step, created_at \
             FROM work_logs WHERE work_item_id = ?1 ORDER BY write_order ASC",
        )
        .map_err(|error| map_error("准备查询工作进度记录", database_path, error))?;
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
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析工作进度记录", database_path, error))
}

/// 一项工作的状态变化历史（按持久写入顺序）。
pub(crate) fn list_item_status_history(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Vec<WorkItemHistory>, ReportError> {
    let mut statement = connection
        .prepare(
            "SELECT id, work_item_id, event_type, old_status, new_status, occurred_at \
             FROM work_item_history WHERE work_item_id = ?1 ORDER BY write_order ASC",
        )
        .map_err(|error| map_error("准备查询状态历史", database_path, error))?;
    let rows = statement
        .query_map(params![work_item_id], |row| {
            Ok(WorkItemHistory {
                id: row.get(0)?,
                work_item_id: row.get(1)?,
                event_type: row.get(2)?,
                old_status: row.get(3)?,
                new_status: row.get(4)?,
                occurred_at: row.get(5)?,
            })
        })
        .map_err(|error| map_error("读取状态历史", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析状态历史", database_path, error))
}

fn map_error(context: &'static str, database_path: &Path, error: rusqlite::Error) -> ReportError {
    ReportError::Database(map_sqlite_error(context, database_path, error))
}
