//! 数据保留清理（M5-02）。
//!
//! **已确认规则（用户 2026-12-11，DEC-039 / DEC-040）：**
//! - 已完成 / 已放弃工作档案保留 3 个**日历月**：进入该状态的业务日期 + 3 个日历月为到期日，
//!   业务日期到达到期日当天即视为到期（该月无对应日时取该月最后一天）。
//! - 未完成 / 进行中工作长期保留，永不清理。
//! - 每日计划、复盘明细、执行日志和日报快照保留 1 年（12 个日历月），到期清理。
//! - 清理前提供预览；执行时在同一事务内复核到期条件与当前状态，任一失败完整回滚。
//! - 清理只删除数据库记录；绝不删除、移动、覆盖或重命名磁盘原始附件。

use chrono::{DateTime, Months, NaiveDate, SecondsFormat, Utc};

use crate::business_time;
use crate::database::Database;
use crate::reports::ReportsService;

use super::error::MaintenanceError;
use super::model::{CleanupPreview, CleanupResult, CleanupWorkItem};
use super::repository;

/// 工作档案保留的日历月数（DEC-020）。
pub const WORK_ITEM_RETENTION_MONTHS: u32 = 3;
/// 每日数据保留的日历月数（DEC-020）。
pub const DAILY_DATA_RETENTION_MONTHS: u32 = 12;

/// 到期判定依据。
struct DueCandidate {
    item: CleanupWorkItem,
    entered: NaiveDate,
    /// 进入当前状态的日期来自状态历史；只有这类日期才会生成过日报快照。
    entered_from_history: bool,
}

/// 数据保留清理服务（无状态）。
pub struct RetentionService;

impl RetentionService {
    /// 生成清理预览：只读，不修改任何数据。
    pub fn preview(database: &mut Database) -> Result<CleanupPreview, MaintenanceError> {
        let today = business_time::today();
        let daily_cutoff = sub_months(today, DAILY_DATA_RETENTION_MONTHS)?;
        let candidates =
            Self::due_candidates(database.connection(), database.database_path(), today)?;
        let ids: Vec<String> = candidates.iter().map(|row| row.item.id.clone()).collect();
        let cutoff_text = date_text(daily_cutoff);
        let cutoff_utc = business_day_end_exclusive_utc(daily_cutoff)?;

        let connection = database.connection();
        let database_path = database.database_path();
        let counts =
            repository::counts(connection, database_path, &ids, &cutoff_text, &cutoff_utc)?;
        let scope = repository::snapshot_scope(connection, database_path, &ids, &cutoff_text)?;
        let refresh_dates = Self::refresh_dates(&candidates, &scope.dates, &cutoff_text, today);
        let mut snapshots_to_refresh = 0;
        for work_date in &refresh_dates {
            if !repository::snapshot_exists(connection, database_path, work_date)? {
                snapshots_to_refresh += 1;
            }
        }

        Ok(CleanupPreview {
            previewed_on: date_text(today),
            daily_cutoff: cutoff_text,
            retention_months: WORK_ITEM_RETENTION_MONTHS,
            work_items: candidates.into_iter().map(|row| row.item).collect(),
            counts,
            snapshot_dates: refresh_dates.len(),
            snapshots_to_refresh,
        })
    }

    /// 执行清理。
    ///
    /// `previewed_on` 必须是生成预览时的业务日期，`expected_work_item_ids` 必须是预览中的
    /// 到期事项 ID 全集；任一项与当前实际范围不一致时返回稳定错误码且不修改数据。
    pub fn execute(
        database: &mut Database,
        previewed_on: &str,
        expected_work_item_ids: &[String],
    ) -> Result<CleanupResult, MaintenanceError> {
        let today = business_time::today();
        let today_text = date_text(today);
        if previewed_on != today_text {
            return Err(MaintenanceError::PreviewStale);
        }
        let daily_cutoff = sub_months(today, DAILY_DATA_RETENTION_MONTHS)?;
        let cutoff_text = date_text(daily_cutoff);
        let cutoff_utc = business_day_end_exclusive_utc(daily_cutoff)?;

        // 1. 事务前复核范围，并补齐保留期内的历史快照（发现变化立即终止）。
        let candidates =
            Self::due_candidates(database.connection(), database.database_path(), today)?;
        let current_ids = sorted_ids(candidates.iter().map(|row| row.item.id.as_str()));
        let expected_ids = sorted_ids(expected_work_item_ids.iter().map(String::as_str));
        if current_ids != expected_ids {
            return Err(MaintenanceError::PreviewMismatch);
        }

        let scope = repository::snapshot_scope(
            database.connection(),
            database.database_path(),
            &current_ids,
            &cutoff_text,
        )?;
        let refresh_dates = Self::refresh_dates(&candidates, &scope.dates, &cutoff_text, today);
        for work_date in &refresh_dates {
            ReportsService::daily(database, work_date)?;
        }
        let pairs: Vec<(String, String)> = scope
            .pairs
            .iter()
            .filter(|(_, date)| date.as_str() <= today_text.as_str())
            .cloned()
            .collect();

        // 2. 单事务执行：事务内再次复核到期条件、历史快照和当前状态。
        let database_path = database.database_path().to_path_buf();
        let ids = current_ids.clone();
        let refresh_for_check = refresh_dates.clone();
        database.write_transaction(move |transaction| {
            let recheck = repository::terminal_items(transaction, &database_path)?;
            let mut recheck_ids: Vec<String> = Vec::new();
            for row in &recheck {
                let entered = entered_on(row)?;
                if is_due(entered, today) {
                    recheck_ids.push(row.id.clone());
                }
            }
            recheck_ids.sort();
            if recheck_ids != expected_ids {
                return Err(MaintenanceError::PreviewMismatch);
            }

            for work_date in &refresh_for_check {
                if !repository::snapshot_exists(transaction, &database_path, work_date)? {
                    return Err(MaintenanceError::SnapshotMissing);
                }
            }
            for (work_item_id, work_date) in &pairs {
                if !repository::snapshot_exists(transaction, &database_path, work_date)?
                    || !repository::snapshot_contains(
                        transaction,
                        &database_path,
                        work_date,
                        work_item_id,
                    )?
                {
                    return Err(MaintenanceError::SnapshotMissing);
                }
            }

            let mut deleted =
                repository::counts(transaction, &database_path, &ids, &cutoff_text, &cutoff_utc)?;
            let work_items = repository::delete_work_items(transaction, &database_path, &ids)?;
            if work_items != ids.len() {
                return Err(MaintenanceError::PreviewMismatch);
            }
            repository::delete_empty_creation_groups(transaction, &database_path)?;
            let daily = repository::delete_expired_daily_data(
                transaction,
                &database_path,
                &cutoff_text,
                &cutoff_utc,
            )?;

            if repository::remaining_due_items(transaction, &database_path, &ids)? != 0 {
                return Err(MaintenanceError::PreviewMismatch);
            }
            let violations = repository::foreign_key_violation_count(transaction, &database_path)?;
            if violations != 0 {
                return Err(MaintenanceError::Database(
                    crate::error::DatabaseError::ForeignKeyViolations { count: violations },
                ));
            }

            // 结果按实际删除数量回填，避免预览与实际不一致时静默通过。
            deleted.work_items = work_items as i64;
            deleted.daily_plans = daily.daily_plans;
            deleted.daily_review_items = daily.daily_review_items;
            deleted.report_snapshots = daily.report_snapshots;
            deleted.expired_focus_events = daily.expired_focus_events;
            deleted.recalculate_total();
            Ok(CleanupResult {
                daily_cutoff: cutoff_text.clone(),
                deleted,
                refreshed_snapshots: refresh_for_check.len() as i64,
            })
        })
    }

    /// 按保留规则立即执行一次清理（恢复备份后使用，DEC-042）。
    ///
    /// 调用方无法提供人工预览，因此内部先生成预览并立即执行；仍然走事务内复核和回滚。
    pub fn enforce_policy(database: &mut Database) -> Result<CleanupResult, MaintenanceError> {
        let preview = Self::preview(database)?;
        let ids: Vec<String> = preview
            .work_items
            .iter()
            .map(|item| item.id.clone())
            .collect();
        Self::execute(database, &preview.previewed_on, &ids)
    }

    /// 读取到期候选：仅已完成 / 已放弃，且进入该状态的业务日期 + 3 个日历月 <= 今天。
    fn due_candidates(
        connection: &rusqlite::Connection,
        database_path: &std::path::Path,
        today: NaiveDate,
    ) -> Result<Vec<DueCandidate>, MaintenanceError> {
        let rows = repository::terminal_items(connection, database_path)?;
        let mut candidates = Vec::new();
        for row in rows {
            let entered = entered_on(&row)?;
            if !is_due(entered, today) {
                continue;
            }
            let due_on = add_months(entered, WORK_ITEM_RETENTION_MONTHS)?;
            candidates.push(DueCandidate {
                item: CleanupWorkItem {
                    id: row.id,
                    title: row.title,
                    project_name: row.project_name,
                    lifecycle_status: row.lifecycle_status,
                    entered_on: date_text(entered),
                    due_on: date_text(due_on),
                },
                entered,
                entered_from_history: row.entered_from_history,
            });
        }
        Ok(candidates)
    }

    /// 需要刷新/核对日报快照的工作日期：保留期内的事项计划、复盘、进度记录日期，
    /// 加上进入**已完成**状态的日期；未来日期不参与（尚未形成历史）。
    ///
    /// 已放弃状态没有对应的日报完成事实（M4 只为生命周期完成事件生成快照），
    /// 因此不把进入已放弃状态的日期列为必须存在快照的日期，否则没有计划/复盘的那一天
    /// 会让清理永远以 `cleanup-snapshot-missing` 失败。
    fn refresh_dates(
        candidates: &[DueCandidate],
        scope_dates: &[String],
        cutoff_text: &str,
        today: NaiveDate,
    ) -> Vec<String> {
        let today_text = date_text(today);
        let mut dates: Vec<String> = scope_dates
            .iter()
            .filter(|date| date.as_str() > cutoff_text && date.as_str() <= today_text.as_str())
            .cloned()
            .collect();
        for candidate in candidates {
            if !candidate.entered_from_history
                || candidate.item.lifecycle_status != crate::work_items::WORK_ITEM_STATUS_COMPLETED
            {
                continue;
            }
            let entered_text = date_text(candidate.entered);
            if entered_text.as_str() > cutoff_text && entered_text.as_str() <= today_text.as_str() {
                dates.push(entered_text);
            }
        }
        dates.sort();
        dates.dedup();
        dates
    }
}

/// 进入当前（已完成/已放弃）状态的业务日期。
fn entered_on(row: &repository::TerminalRow) -> Result<NaiveDate, MaintenanceError> {
    let parsed = DateTime::parse_from_rfc3339(&row.entered_at)
        .map_err(|_| MaintenanceError::InvalidTimestamp)?;
    Ok(parsed
        .with_timezone(&business_time::business_offset())
        .date_naive())
}

fn is_due(entered: NaiveDate, today: NaiveDate) -> bool {
    match entered.checked_add_months(Months::new(WORK_ITEM_RETENTION_MONTHS)) {
        Some(due) => today >= due,
        None => false,
    }
}

fn add_months(date: NaiveDate, months: u32) -> Result<NaiveDate, MaintenanceError> {
    date.checked_add_months(Months::new(months))
        .ok_or(MaintenanceError::InvalidTimestamp)
}

fn sub_months(date: NaiveDate, months: u32) -> Result<NaiveDate, MaintenanceError> {
    date.checked_sub_months(Months::new(months))
        .ok_or(MaintenanceError::InvalidTimestamp)
}

fn date_text(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn sorted_ids<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut ids: Vec<String> = ids.map(str::to_string).collect();
    ids.sort();
    ids
}

/// 保留截止业务日期的次日零点（业务时区 → UTC）作为执行日志的排他上界。
///
/// 每日计划、复盘明细和日报快照按 `work_date <= daily_cutoff` 清理；执行日志必须使用同一
/// 到期口径，否则到期业务日期当天的事件会多保留一天（M5-A05）。
fn business_day_end_exclusive_utc(date: NaiveDate) -> Result<String, MaintenanceError> {
    let next = date.succ_opt().ok_or(MaintenanceError::InvalidTimestamp)?;
    Ok(business_day_start_utc(next))
}

/// 业务日期 00:00 对应的 UTC 时间戳；用于比较 UTC 存储的执行日志时间。
fn business_day_start_utc(date: NaiveDate) -> String {
    let midnight = date.and_hms_opt(0, 0, 0).expect("日期固定有效");
    let offset = business_time::business_offset();
    midnight
        .and_local_timezone(offset)
        .single()
        .expect("业务时区无夏令时")
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}
