//! M3 每日复盘、到岗与提醒应用服务。
//!
//! 核心规则：
//! - 只复盘上一个工作日，未完成的复盘按最早优先续接（PRD 7.1、DEC-013）；
//! - 逐项结果与工作事项生命周期分离；完成复用既有完成逻辑与历史，推进写 `progressed` 历史，
//!   “没做/无工作/跳过”不改变生命周期和既有进度（PRD 7.3～7.6、DEC-015～DEC-017）；
//! - 提醒只在工作日的 `[上班时间, 18:30)` 内发出，每 5 分钟一次，启动/睡眠恢复各补发一次
//!   （PRD 7.2、DEC-014）；
//! - 所有写操作在 `IMMEDIATE` 事务内完成，并做写入后读回校验。

use std::collections::HashSet;

use chrono::{DateTime, Duration, NaiveTime, SecondsFormat, Utc};
use uuid::Uuid;

use crate::business_time::{self, business_offset};
use crate::calendar::CalendarService;
use crate::database::Database;
use crate::settings::{REMINDER_WINDOW_END, SettingsError, SettingsService};
use crate::work_items::{
    WORK_ITEM_STATUS_IN_PROGRESS, WORK_ITEM_STATUS_NOT_STARTED, WORK_ITEM_STATUS_PENDING,
    WorkItemAction, WorkItemService,
};

use super::error::ReviewError;
use super::model::{
    REVIEW_ITEM_PLANNED, REVIEW_ITEM_UNPLANNED, REVIEW_RESULT_COMPLETED, REVIEW_RESULT_PROGRESSED,
    REVIEW_STATUS_COMPLETED, REVIEW_STATUS_IN_PROGRESS, REVIEW_STATUS_PENDING,
    REVIEW_STATUS_SKIPPED, ReminderMode, ReminderReason, ReminderTick, Review, ReviewItem,
    ReviewSnapshot, parse_backfill_result, parse_review_result,
};
use super::repository::{self, ReviewItemRow};

/// 常规提醒间隔：5 分钟。
const REMINDER_INTERVAL_SECONDS: i64 = 300;

/// 每日复盘应用服务（无状态）。
pub struct DailyReviewService;

impl DailyReviewService {
    /// 读取工作总览与复盘页共用的权威快照。
    pub fn snapshot(database: &Database) -> Result<ReviewSnapshot, ReviewError> {
        Self::snapshot_as_of(database, business_time::today())
    }

    /// 按指定业务日期读取快照（供调度器与测试注入；生产入口使用 [`Self::snapshot`]）。
    pub fn snapshot_as_of(
        database: &Database,
        today: chrono::NaiveDate,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let connection = database.connection();
        let database_path = database.database_path();
        let today_text = today.format("%Y-%m-%d").to_string();
        let previous_workday = CalendarService::previous_workday(database, &today_text)?;
        let today_is_workday = CalendarService::is_workday(database, &today_text)?;
        let settings = SettingsService::load(database)?;
        let today_attendance = repository::find_attendance(connection, database_path, &today_text)?;
        let open_dates = repository::list_open_review_dates(connection, database_path)?;
        let active_review = match open_dates.first() {
            Some(date) => Some(load_review(connection, database_path, date)?),
            None => None,
        };
        let pending_review_count = open_dates.len();
        let now = business_time::now_local();
        let reminder_active = reminder_active(
            today_is_workday,
            settings.work_start_time.as_deref(),
            pending_review_count,
            now,
            today,
        );
        let reminder_last_sent_at = repository::reminder_state(connection, database_path)?.0;
        let previous_review_exists =
            repository::find_review(connection, database_path, &previous_workday)?.is_some();

        Ok(ReviewSnapshot {
            business_date: today_text,
            previous_workday,
            today_is_workday,
            work_start_time: settings.work_start_time,
            reminder_window_end: settings.reminder_window_end,
            today_attendance,
            active_review,
            pending_review_count,
            reminder_active,
            reminder_last_sent_at,
            can_start_previous_review: today_is_workday && !previous_review_exists,
        })
    }

    /// 工作日自动创建上个工作日的待复盘记录（有真实计划时）。
    ///
    /// 启动、跨业务日期和提醒检查时调用；已有任何状态的复盘时不再重复创建。
    pub fn ensure_due_review(database: &mut Database) -> Result<bool, ReviewError> {
        Self::ensure_due_review_as_of(database, business_time::today())
    }

    /// 按指定业务日期创建待复盘记录（供调度器与测试注入）。
    pub fn ensure_due_review_as_of(
        database: &mut Database,
        today: chrono::NaiveDate,
    ) -> Result<bool, ReviewError> {
        let today_text = today.format("%Y-%m-%d").to_string();
        if !CalendarService::is_workday(database, &today_text)? {
            return Ok(false);
        }
        let previous_workday = CalendarService::previous_workday(database, &today_text)?;
        let database_path = database.database_path().to_path_buf();
        if repository::find_review(database.connection(), &database_path, &previous_workday)?
            .is_some()
        {
            return Ok(false);
        }
        if repository::count_plan_sources(database.connection(), &database_path, &previous_workday)?
            == 0
        {
            return Ok(false);
        }

        let timestamp = business_time::now_utc_string();
        let created = database.write_transaction::<bool, ReviewError, _>(move |transaction| {
            if repository::find_review(transaction, &database_path, &previous_workday)?.is_some() {
                return Ok(false);
            }
            if repository::count_plan_sources(transaction, &database_path, &previous_workday)? == 0
            {
                return Ok(false);
            }
            repository::insert_review(
                transaction,
                &database_path,
                &previous_workday,
                REVIEW_STATUS_PENDING,
                &timestamp,
            )?;
            copy_planned_items(transaction, &database_path, &previous_workday, &timestamp)?;
            Ok(true)
        })?;
        Ok(created)
    }

    /// 开始或继续一次复盘；只能复盘上个工作日或已存在的未完成复盘。
    pub fn start_review(
        database: &mut Database,
        work_date: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        Self::start_review_as_of(database, work_date, business_time::today())
    }

    /// 按指定业务日期开始复盘（供测试注入）。
    pub fn start_review_as_of(
        database: &mut Database,
        work_date: &str,
        today: chrono::NaiveDate,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let date = parse_required_date(work_date)?;
        if date >= today {
            return Err(ReviewError::NotDue);
        }
        let date_text = date.format("%Y-%m-%d").to_string();
        let previous_workday =
            CalendarService::previous_workday(database, &today.format("%Y-%m-%d").to_string())?;
        let existing =
            repository::find_review(database.connection(), database.database_path(), &date_text)?;
        let resumable = existing
            .as_ref()
            .map(|row| is_open_status(&row.status))
            .unwrap_or(false);
        // 已有未完成复盘的日期即使后来改为休息日也必须可以续接；只有新开复盘要求工作日。
        if !resumable && !CalendarService::is_workday(database, &date_text)? {
            return Err(ReviewError::NotWorkday);
        }
        if date_text != previous_workday && !resumable {
            return Err(ReviewError::NotDue);
        }
        if let Some(row) = existing.as_ref() {
            if !is_open_status(&row.status) {
                return Err(ReviewError::NotOpen);
            }
        }

        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            match repository::find_review(transaction, &database_path, &date_text)? {
                Some(row) => {
                    if !is_open_status(&row.status) {
                        return Err(ReviewError::NotOpen);
                    }
                    repository::mark_in_progress(
                        transaction,
                        &database_path,
                        &date_text,
                        &timestamp,
                    )?;
                }
                None => {
                    repository::insert_review(
                        transaction,
                        &database_path,
                        &date_text,
                        REVIEW_STATUS_PENDING,
                        &timestamp,
                    )?;
                    repository::mark_in_progress(
                        transaction,
                        &database_path,
                        &date_text,
                        &timestamp,
                    )?;
                }
            }
            copy_planned_items(transaction, &database_path, &date_text, &timestamp)?;
            Ok(())
        })?;

        Self::snapshot(database)
    }

    /// 保存一条逐项复盘结果，并在同一事务内按规则应用生命周期变化。
    pub fn confirm_item(
        database: &mut Database,
        review_item_id: &str,
        result: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let result = parse_review_result(result).ok_or(ReviewError::ItemResultInvalid)?;
        let item_id = review_item_id.to_string();
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let item = repository::find_review_item(transaction, &database_path, &item_id)?
                .ok_or(ReviewError::ItemNotFound)?;
            let review = repository::find_review(transaction, &database_path, &item.work_date)?
                .ok_or(ReviewError::NotFound)?;
            if !is_open_status(&review.status) {
                return Err(ReviewError::NotOpen);
            }
            // 已确认结果只读：通用确认入口不能把补录或已完成/有推进改成“没做”。
            if item.result.is_some() {
                return Err(ReviewError::ItemAlreadyConfirmed);
            }
            repository::update_review_item_result(
                transaction,
                &database_path,
                &item.id,
                result,
                &timestamp,
            )?;
            repository::mark_in_progress(transaction, &database_path, &item.work_date, &timestamp)?;
            apply_result_to_work_item(
                transaction,
                &database_path,
                item.work_item_id.as_deref(),
                result,
                &timestamp,
            )?;
            let stored = repository::find_review_item(transaction, &database_path, &item.id)?
                .ok_or(ReviewError::ItemNotFound)?;
            if stored.result.as_deref() != Some(result) {
                return Err(ReviewError::PersistenceVerificationFailed);
            }
            Ok(())
        })?;

        Self::snapshot(database)
    }

    /// 在打开的复盘内补录一项计划外工作：创建工作事项、写归属实际日期的进度记录，
    /// 并生成当日复盘条目。
    #[allow(clippy::too_many_arguments)]
    pub fn add_unplanned_item(
        database: &mut Database,
        work_date: &str,
        title: &str,
        project_id: Option<&str>,
        what_done: &str,
        result: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let result = parse_backfill_result(result).ok_or(ReviewError::BackfillResultInvalid)?;
        let date = parse_required_date(work_date)?;
        let date_text = date.format("%Y-%m-%d").to_string();
        let title = crate::work_items::model::normalize_title(title)
            .map_err(|_| ReviewError::UnplannedInvalid)?;
        let what_done = what_done.trim();
        if what_done.is_empty() {
            return Err(ReviewError::UnplannedInvalid);
        }
        let what_done = what_done.to_string();
        let project_id = project_id.map(str::to_string);
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let review = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if !is_open_status(&review.status) {
                return Err(ReviewError::NotOpen);
            }
            let item = WorkItemService::insert_new_in_transaction(
                transaction,
                &database_path,
                &title,
                project_id.as_deref(),
                &timestamp,
            )?;
            crate::daily_work::insert_work_log_for_date(
                transaction,
                &database_path,
                &item.id,
                &date_text,
                &what_done,
                &timestamp,
            )?;
            apply_result_to_work_item(
                transaction,
                &database_path,
                Some(&item.id),
                result,
                &timestamp,
            )?;
            let next_order =
                repository::list_review_items(transaction, &database_path, &date_text)?
                    .iter()
                    .map(|row| row.sort_order)
                    .max()
                    .unwrap_or(0)
                    + 1;
            let project_name =
                repository::project_name(transaction, &database_path, item.project_id.as_deref())?;
            repository::insert_review_item(
                transaction,
                &database_path,
                &ReviewItemRow {
                    id: Uuid::new_v4().to_string(),
                    work_date: date_text.clone(),
                    plan_item_id: None,
                    work_item_id: Some(item.id),
                    title: item.title,
                    project_name,
                    source: REVIEW_ITEM_UNPLANNED.to_string(),
                    result: Some(result.to_string()),
                    sort_order: next_order,
                },
                &timestamp,
            )?;
            Ok(())
        })?;

        Self::snapshot(database)
    }

    /// 完成复盘；要求全部计划项都有结果。
    pub fn complete_review(
        database: &mut Database,
        work_date: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let date_text = parse_required_date(work_date)?
            .format("%Y-%m-%d")
            .to_string();
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            let review = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if !is_open_status(&review.status) {
                return Err(ReviewError::NotOpen);
            }
            let items = repository::list_review_items(transaction, &database_path, &date_text)?;
            if items
                .iter()
                .any(|row| row.source == REVIEW_ITEM_PLANNED && row.result.is_none())
            {
                return Err(ReviewError::ItemsPending);
            }
            if items.is_empty() {
                return Err(ReviewError::EmptyReview);
            }
            repository::mark_completed(transaction, &database_path, &date_text, false, &timestamp)?;
            let stored = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if stored.status != REVIEW_STATUS_COMPLETED {
                return Err(ReviewError::PersistenceVerificationFailed);
            }
            Ok(())
        })?;
        Self::snapshot(database)
    }

    /// “昨天没有工作”：计划项保留未执行快照并完成复盘，不改变任何事项状态与进度。
    pub fn confirm_no_work(
        database: &mut Database,
        work_date: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let date_text = parse_required_date(work_date)?
            .format("%Y-%m-%d")
            .to_string();
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            let review = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if !is_open_status(&review.status) {
                return Err(ReviewError::NotOpen);
            }
            let items = repository::list_review_items(transaction, &database_path, &date_text)?;
            // 已完成、有推进或计划外补录都代表用户已经确认过当天的事实，不能被整日改判。
            let protected = items.iter().any(|row| {
                row.source == REVIEW_ITEM_UNPLANNED
                    || matches!(
                        row.result.as_deref(),
                        Some(REVIEW_RESULT_COMPLETED) | Some(REVIEW_RESULT_PROGRESSED)
                    )
            });
            if protected {
                return Err(ReviewError::NoWorkBlocked);
            }
            repository::mark_planned_items_not_executed(
                transaction,
                &database_path,
                &date_text,
                &timestamp,
            )?;
            repository::mark_completed(transaction, &database_path, &date_text, true, &timestamp)?;
            let stored = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if stored.status != REVIEW_STATUS_COMPLETED || !stored.no_work_confirmed {
                return Err(ReviewError::PersistenceVerificationFailed);
            }
            Ok(())
        })?;
        Self::snapshot(database)
    }

    /// 整日跳过：只改变复盘状态，保留已确认结果，不修改任何事项。
    pub fn skip_review(
        database: &mut Database,
        work_date: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let date_text = parse_required_date(work_date)?
            .format("%Y-%m-%d")
            .to_string();
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            let review = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if !is_open_status(&review.status) {
                return Err(ReviewError::NotOpen);
            }
            repository::mark_skipped(transaction, &database_path, &date_text, &timestamp)?;
            let stored = repository::find_review(transaction, &database_path, &date_text)?
                .ok_or(ReviewError::NotFound)?;
            if stored.status != REVIEW_STATUS_SKIPPED {
                return Err(ReviewError::PersistenceVerificationFailed);
            }
            Ok(())
        })?;
        Self::snapshot(database)
    }

    /// 记录“我已到工位”：只写实际到岗时间并快照计划上班时间，不触发复盘或状态变化。
    pub fn record_arrival(database: &mut Database) -> Result<ReviewSnapshot, ReviewError> {
        let today = business_time::today();
        let today_text = today.format("%Y-%m-%d").to_string();
        let settings = SettingsService::load(database)?;
        let planned_start_at = match settings.work_start_time.as_deref() {
            Some(time) => Some(planned_start_timestamp(today, time)?),
            None => None,
        };
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        let work_date = today_text.clone();
        let actual_arrival_at = timestamp.clone();
        database.write_transaction(move |transaction| {
            repository::insert_attendance(
                transaction,
                &database_path,
                &work_date,
                planned_start_at.as_deref(),
                &actual_arrival_at,
                &timestamp,
            )?;
            Ok::<(), ReviewError>(())
        })?;
        Self::snapshot(database)
    }

    /// 提醒检查：在工作日有效时段内按 5 分钟节奏返回一次提醒；启动/睡眠恢复各补发一次。
    pub fn reminder_tick(
        database: &mut Database,
        now: DateTime<Utc>,
        mode: ReminderMode,
    ) -> Result<ReminderTick, ReviewError> {
        let local = now.with_timezone(&business_offset());
        let today = local.date_naive();
        Self::ensure_due_review_as_of(database, today)?;
        let settings = SettingsService::load(database)?;
        let open_dates =
            repository::list_open_review_dates(database.connection(), database.database_path())?;
        let pending_review_count = open_dates.len();
        let idle = |reason: ReminderReason| ReminderTick {
            notify: false,
            reason,
            pending_review_count,
        };

        let Some(work_start_time) = settings.work_start_time.as_deref() else {
            return Ok(idle(ReminderReason::NoStartTime));
        };
        let today_text = today.format("%Y-%m-%d").to_string();
        if !CalendarService::is_workday(database, &today_text)? {
            return Ok(idle(ReminderReason::RestDay));
        }

        let start_time = NaiveTime::parse_from_str(work_start_time, "%H:%M")
            .map_err(|_| ReviewError::Settings(SettingsError::InvalidStoredValue))?;
        let start = today
            .and_time(start_time)
            .and_local_timezone(business_offset())
            .single()
            .ok_or(ReviewError::ReminderStateInvalid)?;
        let window_end =
            NaiveTime::parse_from_str(REMINDER_WINDOW_END, "%H:%M").expect("提醒截止时刻常量有效");
        let end = today
            .and_time(window_end)
            .and_local_timezone(business_offset())
            .single()
            .ok_or(ReviewError::ReminderStateInvalid)?;

        if local < start {
            return Ok(idle(ReminderReason::BeforeStart));
        }
        if local >= end {
            return Ok(idle(ReminderReason::AfterWindow));
        }
        if pending_review_count == 0 {
            return Ok(idle(ReminderReason::NoPending));
        }

        if mode == ReminderMode::Regular {
            let (last_sent_at, last_sent_for) =
                repository::reminder_state(database.connection(), database.database_path())?;
            if let Some(last_sent_at) = last_sent_at {
                let last_sent = DateTime::parse_from_rfc3339(&last_sent_at)
                    .map_err(|_| ReviewError::ReminderStateInvalid)?
                    .with_timezone(&Utc);
                if last_sent_for.as_deref() == Some(today_text.as_str())
                    && now.signed_duration_since(last_sent)
                        < Duration::seconds(REMINDER_INTERVAL_SECONDS)
                {
                    return Ok(idle(ReminderReason::NotDue));
                }
            }
        }

        let timestamp = now.to_rfc3339_opts(SecondsFormat::Millis, true);
        let database_path = database.database_path().to_path_buf();
        let state_date = today_text.clone();
        database.write_transaction(move |transaction| {
            repository::save_reminder_state(
                transaction,
                &database_path,
                &timestamp,
                &state_date,
                &timestamp,
            )
        })?;

        Ok(ReminderTick {
            notify: true,
            reason: ReminderReason::Sent,
            pending_review_count,
        })
    }
}

fn load_review(
    connection: &rusqlite::Connection,
    database_path: &std::path::Path,
    work_date: &str,
) -> Result<Review, ReviewError> {
    let row = repository::find_review(connection, database_path, work_date)?
        .ok_or(ReviewError::NotFound)?;
    let items = repository::list_review_items(connection, database_path, work_date)?;
    let plan_item_count = items
        .iter()
        .filter(|item| item.source == REVIEW_ITEM_PLANNED)
        .count();
    let confirmed_count = items
        .iter()
        .filter(|item| item.source == REVIEW_ITEM_PLANNED && item.result.is_some())
        .count();
    Ok(Review {
        work_date: row.work_date,
        status: row.status,
        no_work_confirmed: row.no_work_confirmed,
        plan_item_count,
        confirmed_count,
        items: items.into_iter().map(review_item_from_row).collect(),
    })
}

fn review_item_from_row(row: ReviewItemRow) -> ReviewItem {
    ReviewItem {
        id: row.id,
        work_item_id: row.work_item_id,
        title: row.title,
        project_name: row.project_name,
        source: row.source,
        result: row.result,
        sort_order: row.sort_order,
    }
}

/// 把计划项复制为复盘快照；已存在的计划项不重复复制。
fn copy_planned_items(
    transaction: &rusqlite::Transaction<'_>,
    database_path: &std::path::Path,
    work_date: &str,
    timestamp: &str,
) -> Result<(), ReviewError> {
    let existing = repository::list_review_items(transaction, database_path, work_date)?;
    let existing_plan_ids: HashSet<String> = existing
        .iter()
        .filter_map(|item| item.plan_item_id.clone())
        .collect();
    let mut next_order = existing
        .iter()
        .map(|item| item.sort_order)
        .max()
        .unwrap_or(0)
        + 1;

    for plan in repository::list_plan_sources(transaction, database_path, work_date)? {
        if existing_plan_ids.contains(&plan.plan_item_id) {
            continue;
        }
        repository::insert_review_item(
            transaction,
            database_path,
            &ReviewItemRow {
                id: Uuid::new_v4().to_string(),
                work_date: work_date.to_string(),
                plan_item_id: Some(plan.plan_item_id),
                work_item_id: plan.work_item_id,
                title: plan.title,
                project_name: plan.project_name,
                source: REVIEW_ITEM_PLANNED.to_string(),
                result: None,
                sort_order: next_order,
            },
            timestamp,
        )?;
        next_order += 1;
    }
    Ok(())
}

/// 按逐项结果应用事项生命周期；没做/无工作/跳过不调用这里。
fn apply_result_to_work_item(
    transaction: &rusqlite::Transaction<'_>,
    database_path: &std::path::Path,
    work_item_id: Option<&str>,
    result: &str,
    timestamp: &str,
) -> Result<(), ReviewError> {
    let Some(work_item_id) = work_item_id else {
        return Ok(());
    };
    let Some(existing) =
        crate::work_items::repository::find(transaction, database_path, work_item_id)?
    else {
        // 事项被后续清理时仍保留当日执行事实，不阻断复盘完成。
        return Ok(());
    };
    match result {
        REVIEW_RESULT_COMPLETED if is_open_work_item_status(&existing.lifecycle_status) => {
            WorkItemService::apply_action_in_transaction(
                transaction,
                database_path,
                work_item_id,
                WorkItemAction::Complete,
                timestamp,
            )?;
        }
        REVIEW_RESULT_PROGRESSED
            if matches!(
                existing.lifecycle_status.as_str(),
                WORK_ITEM_STATUS_PENDING | WORK_ITEM_STATUS_NOT_STARTED
            ) =>
        {
            WorkItemService::mark_progressed_in_transaction(
                transaction,
                database_path,
                work_item_id,
                timestamp,
            )?;
        }
        _ => {}
    }
    Ok(())
}

fn is_open_work_item_status(status: &str) -> bool {
    matches!(
        status,
        WORK_ITEM_STATUS_PENDING | WORK_ITEM_STATUS_NOT_STARTED | WORK_ITEM_STATUS_IN_PROGRESS
    )
}

fn is_open_status(status: &str) -> bool {
    matches!(status, REVIEW_STATUS_PENDING | REVIEW_STATUS_IN_PROGRESS)
}

/// 到岗时把“计划上班时间”快照为 UTC 时间戳。
fn planned_start_timestamp(
    date: chrono::NaiveDate,
    work_start_time: &str,
) -> Result<String, ReviewError> {
    let time = NaiveTime::parse_from_str(work_start_time, "%H:%M")
        .map_err(|_| ReviewError::Settings(SettingsError::InvalidStoredValue))?;
    let local = date
        .and_time(time)
        .and_local_timezone(business_offset())
        .single()
        .ok_or(ReviewError::ReminderStateInvalid)?;
    Ok(local
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn parse_required_date(raw: &str) -> Result<chrono::NaiveDate, ReviewError> {
    business_time::parse_date(raw).ok_or(ReviewError::InvalidDate)
}

/// 当前是否处于“工作日 + 已设置上班时间 + [上班时间, 18:30) + 有待复盘”的有效提醒时段。
fn reminder_active(
    today_is_workday: bool,
    work_start_time: Option<&str>,
    pending_review_count: usize,
    now: chrono::DateTime<chrono::FixedOffset>,
    today: chrono::NaiveDate,
) -> bool {
    if !today_is_workday || pending_review_count == 0 {
        return false;
    }
    let Some(work_start_time) = work_start_time else {
        return false;
    };
    if now.date_naive() != today {
        return false;
    }
    let Ok(start_time) = NaiveTime::parse_from_str(work_start_time, "%H:%M") else {
        return false;
    };
    let Ok(window_end) = NaiveTime::parse_from_str(REMINDER_WINDOW_END, "%H:%M") else {
        return false;
    };
    let time = now.time();
    time >= start_time && time < window_end
}
