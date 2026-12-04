//! M2 每日工作管理应用服务：业务规则与事务边界。
//!
//! Rust Core 是当前工作、每日计划、全局优先级和进度记录的权威来源：
//! - 所有写操作通过 [`crate::database::Database::write_transaction`] 的 `IMMEDIATE` 事务完成；
//! - 安排日期、每日顺序、置顶/取消/置顶顺序、设置当前工作、暂时跳过、追加进度均为
//!   单事务多表更新，任一步失败整体回滚；
//! - “今天/未来 7 天”和“今日已完成”口径固定使用业务时区 `Asia/Shanghai`；
//! - 读完即取权威快照，前端不自行计算排序或状态。

use std::collections::HashSet;

use chrono::{DateTime, Days, Duration, FixedOffset, NaiveDate, SecondsFormat, Utc};
use uuid::Uuid;

use crate::database::Database;
use crate::work_items::{
    WORK_ITEM_STATUS_IN_PROGRESS, WORK_ITEM_STATUS_NOT_STARTED, WORK_ITEM_STATUS_PENDING, WorkItem,
    WorkItemError, WorkItemHistory, WorkItemService, model::normalize_title,
};

use super::error::DailyWorkError;
use super::model::{
    CurrentWork, DailyPlanItem, UpcomingDay, WorkLog, WorkLogDraft, WorkspaceSnapshot,
};
use super::repository;

/// 业务时区固定为 Asia/Shanghai（UTC+8，无夏令时）。
const BUSINESS_UTC_OFFSET_SECONDS: i32 = 8 * 3600;
/// “未来 7 天”包含今天之后的 7 个自然日。
const UPCOMING_DAYS: u64 = 7;

/// 每日工作管理应用服务（无状态）。
pub struct DailyWorkService;

impl DailyWorkService {
    /// 当前业务日期（Asia/Shanghai，`YYYY-MM-DD`）。
    pub fn business_today() -> String {
        business_today().format("%Y-%m-%d").to_string()
    }

    /// 读取四个页面共用的权威快照。
    pub fn snapshot(database: &Database) -> Result<WorkspaceSnapshot, DailyWorkError> {
        Self::build_snapshot(database, business_today())
    }

    /// 把一项工作安排到某个工作日期。
    ///
    /// - 日期必须是有效 `YYYY-MM-DD`，且不早于今天（Asia/Shanghai）；
    /// - 同一事项同一日期只允许一条计划，重复返回 `daily-plan-item-duplicate`；
    /// - 计划保存安排当时的标题与项目名快照；
    /// - 待安排事项在同一事务内变为未开始，并追加 `planned` 状态历史；
    /// - 恢复后重新安排时，计划时间保证晚于最近一次恢复；恢复前安排的旧日期计划行
    ///   只作历史快照保留，重新安排其中某天时复用并刷新该行（不新增重复行）；
    /// - 每个日期的顺序独立：新计划追加到当天末尾。
    pub fn plan_work_item(
        database: &mut Database,
        work_item_id: &str,
        work_date: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let date = parse_business_date(work_date)?;
        if date < business_today() {
            return Err(DailyWorkError::InvalidWorkDate);
        }
        let work_date = date.format("%Y-%m-%d").to_string();
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();
        let work_item_id = work_item_id.to_string();

        database.write_transaction(move |transaction| {
            let work_item =
                crate::work_items::repository::find(transaction, &database_path, &work_item_id)?
                    .ok_or(WorkItemError::NotFound)?;
            if !is_plannable_status(&work_item.lifecycle_status) {
                return Err(DailyWorkError::WorkItem(
                    WorkItemError::InvalidStatusTransition,
                ));
            }

            // 恢复后重新安排：本次计划必须晚于最近一次恢复，恢复前安排的旧日期快照行
            // 才会继续隐藏；同一毫秒内恢复与安排时顺延到恢复时间 +1ms。
            let latest_restored = repository::latest_restored_occurred_at(
                transaction,
                &database_path,
                &work_item_id,
            )?;
            let timestamp = plan_timestamp_after_restore(timestamp, latest_restored.as_deref());

            let plan_id = match repository::find_plan_id(transaction, &database_path, &work_date)? {
                Some(plan_id) => plan_id,
                None => {
                    let plan_id = Uuid::new_v4().to_string();
                    repository::insert_plan(
                        transaction,
                        &database_path,
                        &plan_id,
                        &work_date,
                        &timestamp,
                    )?;
                    plan_id
                }
            };
            let project_name =
                repository::find_project_name(transaction, &database_path, &work_item_id)?;
            let sort_order =
                repository::next_plan_item_sort_order(transaction, &database_path, &plan_id)?;
            if let Some(existing) =
                repository::find_plan_item(transaction, &database_path, &plan_id, &work_item_id)?
            {
                // 恢复前安排的旧计划行只作历史：重新安排同一天时复用原行并刷新快照；
                // 待安排事项也可以重新安排同一天；正常活动事项重复安排同一天仍拒绝。
                let stale_before_restore = latest_restored
                    .as_deref()
                    .is_some_and(|restored| existing.updated_at.as_str() <= restored);
                if work_item.lifecycle_status != WORK_ITEM_STATUS_PENDING && !stale_before_restore {
                    return Err(DailyWorkError::DuplicatePlanItem);
                }
                repository::update_plan_item_snapshot(
                    transaction,
                    &database_path,
                    &existing.id,
                    work_item.project_id.as_deref(),
                    &work_item.title,
                    project_name.as_deref(),
                    sort_order,
                    &timestamp,
                )?;
            } else {
                repository::insert_plan_item(
                    transaction,
                    &database_path,
                    &Uuid::new_v4().to_string(),
                    &plan_id,
                    &work_item_id,
                    work_item.project_id.as_deref(),
                    &work_item.title,
                    project_name.as_deref(),
                    sort_order,
                    &timestamp,
                )?;
            }
            repository::touch_plan(transaction, &database_path, &plan_id, &timestamp)?;

            if work_item.lifecycle_status == WORK_ITEM_STATUS_PENDING {
                transition_inside_transaction(
                    transaction,
                    &database_path,
                    &work_item,
                    WORK_ITEM_STATUS_NOT_STARTED,
                    crate::work_items::WORK_ITEM_EVENT_PLANNED,
                    &timestamp,
                )?;
            }
            Ok(())
        })?;

        Self::snapshot(database)
    }

    /// 保存某个工作日期的新顺序（`item_ids` 必须恰好是当天全部计划项，不允许部分排序）。
    ///
    /// 只改当天的 `daily_plan_items.sort_order`，不改变全局优先级、其他日期顺序或事项状态。
    pub fn reorder_daily_plan(
        database: &mut Database,
        work_date: &str,
        item_ids: &[String],
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let date = parse_business_date(work_date)?;
        let work_date = date.format("%Y-%m-%d").to_string();
        let item_ids = item_ids.to_vec();
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let Some(plan_id) = repository::find_plan_id(transaction, &database_path, &work_date)?
            else {
                return Err(DailyWorkError::PlanNotFound);
            };
            let current_ids =
                repository::list_visible_plan_item_ids(transaction, &database_path, &plan_id)?;
            if !same_id_set(&current_ids, &item_ids) {
                return Err(DailyWorkError::PlanOrderInvalid);
            }
            for (index, item_id) in item_ids.iter().enumerate() {
                repository::update_plan_item_sort_order(
                    transaction,
                    &database_path,
                    item_id,
                    (index + 1) as i64,
                )?;
            }
            repository::touch_plan(transaction, &database_path, &plan_id, &timestamp)?;
            Ok::<(), DailyWorkError>(())
        })?;

        Self::snapshot(database)
    }

    /// 置顶一项工作：追加到当前置顶顺序末尾。
    ///
    /// 只允许未开始/进行中事项；待安排不参与自动排序，也不允许置顶。
    /// 已置顶时重复调用保持原顺序（幂等）。
    pub fn pin_work_item(
        database: &mut Database,
        work_item_id: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let work_item_id = work_item_id.to_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let work_item =
                crate::work_items::repository::find(transaction, &database_path, &work_item_id)?
                    .ok_or(WorkItemError::NotFound)?;
            if !is_pinnable_status(&work_item.lifecycle_status) {
                return Err(DailyWorkError::PinStatusInvalid);
            }
            if work_item_pinned_rank(transaction, &database_path, &work_item_id)?.is_none() {
                let rank = repository::max_pinned_rank(transaction, &database_path)? + 1;
                repository::set_pinned_rank(transaction, &database_path, &work_item_id, rank)?;
            }
            Ok(())
        })?;

        Self::snapshot(database)
    }

    /// 取消一项工作的置顶；未置顶时保持原状（幂等）。
    pub fn unpin_work_item(
        database: &mut Database,
        work_item_id: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let work_item_id = work_item_id.to_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            crate::work_items::repository::find(transaction, &database_path, &work_item_id)?
                .ok_or(WorkItemError::NotFound)?;
            repository::clear_pinned_rank(transaction, &database_path, &work_item_id)?;
            Ok::<(), DailyWorkError>(())
        })?;

        Self::snapshot(database)
    }

    /// 保存置顶顺序：`ids` 必须恰好是当前全部置顶事项，不允许部分顺序。
    pub fn reorder_pinned_work_items(
        database: &mut Database,
        ids: &[String],
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let ids = ids.to_vec();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let current_ids = repository::list_pinned_ids(transaction, &database_path)?;
            if !same_id_set(&current_ids, &ids) {
                return Err(DailyWorkError::PinOrderInvalid);
            }
            // 两阶段更新：先把全部置顶顺序移到当前最大值之后，避免交换时
            // 部分唯一索引在中间状态冲突；再写入最终 1..n 顺序。
            let offset = repository::max_pinned_rank(transaction, &database_path)?;
            for (index, id) in ids.iter().enumerate() {
                repository::set_pinned_rank(
                    transaction,
                    &database_path,
                    id,
                    offset + 1 + index as i64,
                )?;
            }
            for (index, id) in ids.iter().enumerate() {
                repository::set_pinned_rank(transaction, &database_path, id, (index + 1) as i64)?;
            }
            Ok::<(), DailyWorkError>(())
        })?;

        Self::snapshot(database)
    }

    /// 设置当前工作（开始/切换）。
    ///
    /// - 目标事项必须存在且不是已完成/已放弃；
    /// - 目标当前为待安排/未开始时，在同一事务内变为进行中并追加 `started` 历史；
    /// - 当前工作指针在同一事务内更新；此前没有当前工作时追加 `started` 事件，
    ///   否则追加 `switched` 事件（原工作保持原状态，不自动进入待跟进）；
    /// - 目标已经是当前工作时幂等返回，不追加事件。
    pub fn set_focus_work_item(
        database: &mut Database,
        work_item_id: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let work_item_id = work_item_id.to_string();
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let work_item =
                crate::work_items::repository::find(transaction, &database_path, &work_item_id)?
                    .ok_or(WorkItemError::NotFound)?;
            if !is_focusable_status(&work_item.lifecycle_status) {
                return Err(DailyWorkError::FocusItemInvalid);
            }

            let current = repository::load_focus_row(transaction, &database_path)?
                .and_then(|(current, _)| current);
            if current.as_deref() == Some(work_item_id.as_str()) {
                return Ok(());
            }

            if work_item.lifecycle_status != WORK_ITEM_STATUS_IN_PROGRESS {
                transition_inside_transaction(
                    transaction,
                    &database_path,
                    &work_item,
                    WORK_ITEM_STATUS_IN_PROGRESS,
                    crate::work_items::WORK_ITEM_EVENT_STARTED,
                    &timestamp,
                )?;
            }

            let (event_type, pending_follow_up) = if current.is_some() {
                ("switched", false)
            } else {
                ("started", false)
            };
            repository::insert_focus_event(
                transaction,
                &database_path,
                &repository::FocusEventRow {
                    id: Uuid::new_v4().to_string(),
                    event_type,
                    from_work_item_id: current.clone(),
                    to_work_item_id: Some(work_item_id.clone()),
                    occurred_at: timestamp.clone(),
                    pending_follow_up,
                },
            )?;
            repository::set_focus_row(
                transaction,
                &database_path,
                Some(&work_item_id),
                &timestamp,
            )?;
            Ok(())
        })?;

        Self::snapshot(database)
    }

    /// 暂时跳过当前工作：清空当前工作指针，原事项保持进行中，追加待补充事件。
    ///
    /// 在同一个写事务内核对 `expected_work_item_id` 仍是当前工作后才执行跳过：
    /// 当前没有工作时返回 `focus-no-current`；期间当前工作已被切换/结束时返回
    /// `focus-work-item-changed`，不误跳其他工作。不改变事项状态或状态历史。
    pub fn skip_focus_work_item(
        database: &mut Database,
        expected_work_item_id: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let expected_work_item_id = expected_work_item_id.to_string();
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let current = repository::load_focus_row(transaction, &database_path)?
                .and_then(|(current, _)| current)
                .ok_or(DailyWorkError::FocusNoCurrent)?;
            if current != expected_work_item_id {
                return Err(DailyWorkError::FocusWorkItemChanged);
            }
            repository::insert_focus_event(
                transaction,
                &database_path,
                &repository::FocusEventRow {
                    id: Uuid::new_v4().to_string(),
                    event_type: "skipped",
                    from_work_item_id: Some(current),
                    to_work_item_id: None,
                    occurred_at: timestamp.clone(),
                    pending_follow_up: true,
                },
            )?;
            repository::set_focus_row(transaction, &database_path, None, &timestamp)?;
            Ok::<(), DailyWorkError>(())
        })?;

        Self::snapshot(database)
    }

    /// 追加一条工作进度记录（只追加，不覆盖）。
    ///
    /// - 只允许待安排/未开始/进行中事项；已完成/已放弃事项仅在仍有未解决的
    ///   “暂时跳过”待补充事件时允许补录；
    /// - “做了什么”必填（trim 后非空），其余可空字段空白视为未填写；
    /// - 同一事务内解决该事项全部未解决的待补充进度事件。
    pub fn append_work_log(
        database: &mut Database,
        draft: &WorkLogDraft,
    ) -> Result<WorkLog, DailyWorkError> {
        let work_item_id = draft.work_item_id.clone();
        let timestamp = now_utc();
        let work_date = Self::business_today();
        let log = WorkLog {
            id: Uuid::new_v4().to_string(),
            work_item_id: work_item_id.clone(),
            work_date,
            what_done: normalize_required(&draft.what_done)?,
            current_progress: blank_to_none(draft.current_progress.as_deref()),
            problem: blank_to_none(draft.problem.as_deref()),
            solution: blank_to_none(draft.solution.as_deref()),
            next_step: blank_to_none(draft.next_step.as_deref()),
            created_at: timestamp.clone(),
        };
        let stored = log.clone();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let work_item =
                crate::work_items::repository::find(transaction, &database_path, &work_item_id)?
                    .ok_or(WorkItemError::NotFound)?;
            if !is_plannable_status(&work_item.lifecycle_status)
                && !repository::has_unresolved_pending_follow_up(
                    transaction,
                    &database_path,
                    &work_item_id,
                )?
            {
                return Err(DailyWorkError::WorkLogStatusInvalid);
            }
            repository::insert_work_log(transaction, &database_path, &log)?;
            repository::resolve_pending_follow_ups(
                transaction,
                &database_path,
                &work_item_id,
                &timestamp,
            )?;
            let logs = repository::list_work_logs(transaction, &database_path, &work_item_id)?;
            if logs.last() != Some(&log) {
                return Err(DailyWorkError::WorkItem(
                    WorkItemError::PersistenceVerificationFailed,
                ));
            }
            Ok(())
        })?;

        Ok(stored)
    }

    /// 按追加顺序读取一项工作的全部进度记录。
    pub fn list_work_logs(
        database: &Database,
        work_item_id: &str,
    ) -> Result<Vec<WorkLog>, DailyWorkError> {
        let database_path = database.database_path();
        if crate::work_items::repository::find(database.connection(), database_path, work_item_id)?
            .is_none()
        {
            return Err(DailyWorkError::WorkItem(WorkItemError::NotFound));
        }
        repository::list_work_logs(database.connection(), database_path, work_item_id)
    }

    fn build_snapshot(
        database: &Database,
        today: NaiveDate,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let database_path = database.database_path();
        let business_date = today.format("%Y-%m-%d").to_string();
        let upcoming_dates: Vec<String> = (1..=UPCOMING_DAYS)
            .map(|offset| (today + Days::new(offset)).format("%Y-%m-%d").to_string())
            .collect();
        let (completed_start_utc, completed_end_utc) = business_day_utc_bounds(today);
        let pending_work_items = WorkItemService::list_pending(database)?;
        repository::load_snapshot(
            database.connection(),
            database_path,
            &business_date,
            &upcoming_dates,
            &completed_start_utc,
            &completed_end_utc,
            pending_work_items,
        )
    }
}

/// 完成/放弃事项时在同一事务内做 M2 联动：清置顶、清当前工作指针并追加结束事件。
///
/// 该事项未解决的待补充进度事件保留不解决：已完成/已放弃事项仍留在待跟进，
/// 用户可在结束后补录进度。仅供 [`crate::work_items::WorkItemService::transition`] 调用。
pub(crate) fn on_work_item_closed(
    transaction: &rusqlite::Transaction<'_>,
    database_path: &std::path::Path,
    work_item_id: &str,
    timestamp: &str,
) -> Result<(), WorkItemError> {
    repository::clear_pinned_rank(transaction, database_path, work_item_id)
        .map_err(to_work_item_error)?;
    let current = repository::load_focus_row(transaction, database_path)
        .map_err(to_work_item_error)?
        .and_then(|(current, _)| current);
    if current.as_deref() == Some(work_item_id) {
        repository::insert_focus_event(
            transaction,
            database_path,
            &repository::FocusEventRow {
                id: Uuid::new_v4().to_string(),
                event_type: "ended",
                from_work_item_id: Some(work_item_id.to_string()),
                to_work_item_id: None,
                occurred_at: timestamp.to_string(),
                pending_follow_up: false,
            },
        )
        .map_err(to_work_item_error)?;
        repository::set_focus_row(transaction, database_path, None, timestamp)
            .map_err(to_work_item_error)?;
    }
    Ok(())
}

fn to_work_item_error(error: DailyWorkError) -> WorkItemError {
    match error {
        DailyWorkError::WorkItem(error) => error,
        DailyWorkError::Database(error) => WorkItemError::Database(error),
        _ => WorkItemError::PersistenceVerificationFailed,
    }
}

/// 在写事务内把工作事项从旧状态改到新状态并追加状态历史。
///
/// 只用于 M2 的 `planned`（待安排 → 未开始）与 `started`（→ 进行中）两种真实状态变化；
/// 完成/放弃仍由 [`WorkItemService::transition`] 处理。
fn transition_inside_transaction(
    transaction: &rusqlite::Transaction<'_>,
    database_path: &std::path::Path,
    work_item: &WorkItem,
    new_status: &'static str,
    event_type: &'static str,
    timestamp: &str,
) -> Result<(), DailyWorkError> {
    crate::work_items::repository::update_lifecycle(
        transaction,
        database_path,
        &work_item.id,
        &work_item.lifecycle_status,
        new_status,
        timestamp,
    )?;
    crate::work_items::repository::insert_history(
        transaction,
        database_path,
        &WorkItemHistory {
            id: Uuid::new_v4().to_string(),
            work_item_id: work_item.id.clone(),
            event_type: event_type.to_string(),
            old_status: work_item.lifecycle_status.clone(),
            new_status: new_status.to_string(),
            occurred_at: timestamp.to_string(),
        },
    )?;
    Ok(())
}

fn work_item_pinned_rank(
    connection: &rusqlite::Connection,
    database_path: &std::path::Path,
    work_item_id: &str,
) -> Result<Option<i64>, DailyWorkError> {
    connection
        .query_row(
            "SELECT pinned_rank FROM work_items WHERE id = ?1",
            rusqlite::params![work_item_id],
            |row| row.get(0),
        )
        .map_err(|error| {
            DailyWorkError::Database(crate::database::connection::map_sqlite_error(
                "查询工作事项置顶顺序",
                database_path,
                error,
            ))
        })
}

/// 解析业务日期；只接受严格 `YYYY-MM-DD`。
fn parse_business_date(raw: &str) -> Result<NaiveDate, DailyWorkError> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| DailyWorkError::InvalidWorkDate)
}

/// 业务时区“今天”。
fn business_today() -> NaiveDate {
    let offset = FixedOffset::east_opt(BUSINESS_UTC_OFFSET_SECONDS).expect("业务时区偏移固定有效");
    Utc::now().with_timezone(&offset).date_naive()
}

/// 某业务日期的 UTC 时间范围 `[start, end)`，用于“今日已完成”历史查询。
fn business_day_utc_bounds(date: NaiveDate) -> (String, String) {
    let start_local = date.and_hms_opt(0, 0, 0).expect("每天 00:00:00 有效");
    let end_local = (date + Days::new(1))
        .and_hms_opt(0, 0, 0)
        .expect("每天 00:00:00 有效");
    let start_utc = start_local - Duration::seconds(i64::from(BUSINESS_UTC_OFFSET_SECONDS));
    let end_utc = end_local - Duration::seconds(i64::from(BUSINESS_UTC_OFFSET_SECONDS));
    (
        start_utc
            .and_utc()
            .to_rfc3339_opts(SecondsFormat::Millis, true),
        end_utc
            .and_utc()
            .to_rfc3339_opts(SecondsFormat::Millis, true),
    )
}

/// 两个 ID 列表是否是同一集合（长度一致、无重复、元素完全相同）。
fn same_id_set(current: &[String], requested: &[String]) -> bool {
    if current.len() != requested.len() {
        return false;
    }
    let current_set: HashSet<&str> = current.iter().map(String::as_str).collect();
    let requested_set: HashSet<&str> = requested.iter().map(String::as_str).collect();
    current_set.len() == current.len()
        && requested_set.len() == requested.len()
        && current_set == requested_set
}

fn is_plannable_status(status: &str) -> bool {
    matches!(
        status,
        WORK_ITEM_STATUS_PENDING | WORK_ITEM_STATUS_NOT_STARTED | WORK_ITEM_STATUS_IN_PROGRESS
    )
}

fn is_pinnable_status(status: &str) -> bool {
    matches!(
        status,
        WORK_ITEM_STATUS_NOT_STARTED | WORK_ITEM_STATUS_IN_PROGRESS
    )
}

fn is_focusable_status(status: &str) -> bool {
    matches!(
        status,
        WORK_ITEM_STATUS_PENDING | WORK_ITEM_STATUS_NOT_STARTED | WORK_ITEM_STATUS_IN_PROGRESS
    )
}

fn normalize_required(raw: &str) -> Result<String, DailyWorkError> {
    normalize_title(raw).map_err(|_| DailyWorkError::WorkLogEmpty)
}

fn blank_to_none(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// M2 时间戳统一使用 UTC RFC3339（毫秒精度），展示时由前端转换为业务时区。
fn now_utc() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// 恢复后重新安排时使用的计划时间戳：必须严格晚于最近一次恢复事件。
///
/// 恢复与重新安排可能落在同一毫秒，若计划行 `updated_at` 与 `restored.occurred_at`
/// 相等，活跃条件会把新计划误判为恢复前旧行；此时顺延到恢复时间 +1ms。
fn plan_timestamp_after_restore(now: String, latest_restored: Option<&str>) -> String {
    let Some(latest_restored) = latest_restored else {
        return now;
    };
    let (Ok(restored_at), Ok(now_at)) = (
        DateTime::parse_from_rfc3339(latest_restored),
        DateTime::parse_from_rfc3339(&now),
    ) else {
        return now;
    };
    if now_at > restored_at {
        return now;
    }
    (restored_at + Duration::milliseconds(1))
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

impl WorkspaceSnapshot {
    /// 便于测试断言：按业务日期找到未来某天的计划项。
    pub fn plan_items_for_date(&self, date: &str) -> Vec<DailyPlanItem> {
        if self.business_date == date {
            return self.today_plan.clone();
        }
        self.upcoming_days
            .iter()
            .find(|day| day.date == date)
            .map(|day: &UpcomingDay| day.items.clone())
            .unwrap_or_default()
    }

    /// 便于测试断言：当前工作 ID。
    pub fn current_work_id(&self) -> Option<&str> {
        self.current_work.as_ref().map(|work| work.id.as_str())
    }
}

impl CurrentWork {
    /// 便于测试断言：当前工作是否处于进行中。
    pub fn is_in_progress(&self) -> bool {
        self.lifecycle_status == WORK_ITEM_STATUS_IN_PROGRESS
    }
}

#[cfg(test)]
mod tests {
    use super::plan_timestamp_after_restore;

    /// 恢复与重新安排同一毫秒（或时钟回拨）时，计划时间必须顺延到恢复时间 +1ms。
    #[test]
    fn plan_timestamp_is_strictly_after_latest_restore() {
        let restored = "2026-12-04T07:31:42.123Z";
        assert_eq!(
            plan_timestamp_after_restore(restored.to_string(), Some(restored)),
            "2026-12-04T07:31:42.124Z"
        );
        assert_eq!(
            plan_timestamp_after_restore("2026-12-04T07:31:42.000Z".to_string(), Some(restored)),
            "2026-12-04T07:31:42.124Z"
        );

        // 当前时间已晚于恢复时间时保持当前时间；从未恢复时也保持当前时间。
        let now = "2026-12-04T07:31:42.200Z".to_string();
        assert_eq!(
            plan_timestamp_after_restore(now.clone(), Some(restored)),
            now
        );
        assert_eq!(plan_timestamp_after_restore(now.clone(), None), now);
    }
}
