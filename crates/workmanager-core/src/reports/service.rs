//! M4 历史查询、日报、周报与月报应用服务。
//!
//! 核心规则：
//! - 日报按真实工作日期生成并保存；同一工作日只保留一份，后续复盘完成时刷新同一条目；
//! - 日报快照冻结生成当时的标题、项目、事项 ID、执行结果和简要进度；工作档案清理后
//!   重新生成时优先保留已记录的稳定信息（PRD 9.2）；
//! - 周报和月报从日报快照派生，四项统计口径分开保存：唯一事项、每日计划次数、
//!   每日实际执行次数、最终完成事项数（PRD 8.3、DEC-019）；
//! - 自然周为周一至周日，月报为自然月；业务日期固定 Asia/Shanghai（DEC-025）；
//! - 历史查询支持按事项、项目、日期和生命周期状态筛选，执行结果只来自快照，
//!   不根据当前生命周期状态推断某天做过什么；
//! - 所有写操作在 `IMMEDIATE` 事务内完成。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, Months, NaiveDate};

use crate::business_time;
use crate::database::Database;

use super::error::ReportError;
use super::model::{
    CompletedItem, DailyReport, FollowUpPlan, HistoryEntry, HistoryQuery, HistoryResult,
    HistoryWorkItem, PERIOD_MONTH, PERIOD_WEEK, PeriodDay, PeriodItem, PeriodReport,
    ProjectDistribution, REVIEW_STATUS_NOT_STARTED, SNAPSHOT_SCHEMA_VERSION, SnapshotBody,
    SnapshotEntry, completed_facts, parse_period,
};
use super::repository::{
    self, CompletionEventRow, DateLogRow, PlanRow, ReviewItemRow, SnapshotRow, WorkItemRow,
};

/// 历史与报表应用服务（无状态）。
pub struct ReportsService;

/// 每日数据的保留期（12 个日历月，DEC-039）：早于或等于该日期的历史不再重新生成。
///
/// M5-02 要求：重启、刷新或补齐日报时，已按保留规则清理的过期历史不得重新生成。
/// 读取已有快照仍允许（清理尚未执行时用户仍可查看），但不为过期日期新建或刷新快照。
pub(crate) fn daily_data_cutoff(today: NaiveDate) -> NaiveDate {
    today
        .checked_sub_months(Months::new(12))
        .unwrap_or(NaiveDate::MIN)
}

fn is_expired(work_date: &str, cutoff: NaiveDate) -> bool {
    business_time::parse_date(work_date).is_some_and(|date| date <= cutoff)
}

impl ReportsService {
    /// 读取某工作日的日报；有真实计划/复盘时先按当前数据刷新快照。
    pub fn daily(database: &mut Database, work_date: &str) -> Result<DailyReport, ReportError> {
        let date = parse_required_date(work_date)?;
        if date > business_time::today() {
            return Err(ReportError::FutureDate);
        }
        let date_text = date.format("%Y-%m-%d").to_string();
        // 超过保留期的日期只读取已有快照，不为它重新生成历史。
        if is_expired(&date_text, daily_data_cutoff(business_time::today())) {
            let row = repository::find_snapshot(
                database.connection(),
                database.database_path(),
                &date_text,
            )?;
            return match row {
                Some(row) => {
                    let body = parse_snapshot(&row)?;
                    DailyReport::from_snapshot(
                        &row.work_date,
                        &row.review_status,
                        &row.generated_at,
                        body,
                    )
                }
                None => Ok(DailyReport::empty(&date_text)),
            };
        }
        let has_source = repository::has_source_data(
            database.connection(),
            database.database_path(),
            &date_text,
        )?;
        // 生命周期完成事件本身也是该日的真实来源：没有计划/复盘时也必须生成日报快照。
        let completions = completion_ids_by_date(database)?;
        let completed_item_ids = completions.get(&date_text).cloned().unwrap_or_default();
        if has_source || !completed_item_ids.is_empty() {
            Self::generate(database, &date_text, &completed_item_ids)?;
        }
        let row =
            repository::find_snapshot(database.connection(), database.database_path(), &date_text)?;
        match row {
            Some(row) => {
                let body = parse_snapshot(&row)?;
                DailyReport::from_snapshot(
                    &row.work_date,
                    &row.review_status,
                    &row.generated_at,
                    body,
                )
            }
            None => Ok(DailyReport::empty(&date_text)),
        }
    }

    /// 为全部已有真实计划或复盘的历史日期补齐日报；返回本次新增数量。
    pub fn backfill(database: &mut Database) -> Result<usize, ReportError> {
        Self::ensure_range(database, None, None)
    }

    /// 读取自然周或自然月报告；缺失的每日快照会先补齐。
    pub fn period(
        database: &mut Database,
        period: &str,
        anchor_date: &str,
    ) -> Result<PeriodReport, ReportError> {
        let period = parse_period(period)?;
        let anchor = parse_required_date(anchor_date)?;
        let (from, to, label) = match period {
            PERIOD_WEEK => {
                let from =
                    anchor - Duration::days(i64::from(anchor.weekday().num_days_from_monday()));
                let to = from + Duration::days(6);
                (from, to, format!("{from} ~ {to}"))
            }
            PERIOD_MONTH => {
                let from = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1)
                    .ok_or(ReportError::InvalidDate)?;
                let next_month = if anchor.month() == 12 {
                    NaiveDate::from_ymd_opt(anchor.year() + 1, 1, 1)
                } else {
                    NaiveDate::from_ymd_opt(anchor.year(), anchor.month() + 1, 1)
                }
                .ok_or(ReportError::InvalidDate)?;
                let to = next_month - Duration::days(1);
                (from, to, format!("{}年{}月", anchor.year(), anchor.month()))
            }
            _ => unreachable!("parse_period 只接受 week / month"),
        };
        let from_text = from.format("%Y-%m-%d").to_string();
        let to_text = to.format("%Y-%m-%d").to_string();
        Self::ensure_range(database, Some(&from_text), Some(&to_text))?;

        let rows = repository::list_snapshots(
            database.connection(),
            database.database_path(),
            Some(&from_text),
            Some(&to_text),
        )?;
        aggregate_period(period, &from_text, &to_text, &label, rows)
    }

    /// 历史查询：按事项、项目、日期和生命周期状态筛选。
    pub fn history(
        database: &mut Database,
        query: &HistoryQuery,
    ) -> Result<HistoryResult, ReportError> {
        let from = query
            .from_date
            .as_deref()
            .map(parse_required_date)
            .transpose()?
            .map(|date| date.format("%Y-%m-%d").to_string());
        let to = query
            .to_date
            .as_deref()
            .map(parse_required_date)
            .transpose()?
            .map(|date| date.format("%Y-%m-%d").to_string());
        if let (Some(from), Some(to)) = (from.as_deref(), to.as_deref()) {
            if from > to {
                return Err(ReportError::InvalidDateRange);
            }
        }
        let status = query
            .status
            .as_deref()
            .map(|raw| {
                crate::work_items::model::parse_lifecycle_status(raw)
                    .map_err(|_| ReportError::InvalidStatus)
            })
            .transpose()?;

        Self::ensure_range(database, from.as_deref(), to.as_deref())?;
        let database_path = database.database_path();
        let connection = database.connection();
        let all_items = repository::list_work_items(connection, database_path)?;
        let project_name = match query.project_id.as_deref() {
            Some(project_id) => {
                repository::find_project_name(connection, database_path, project_id)?
            }
            None => None,
        };

        // 生命周期状态只取事项当前值，与项目筛选分开计算；项目筛选始终依据历史快照。
        let status_matching_ids: HashSet<&str> = all_items
            .iter()
            .filter(|item| status.is_none_or(|status| item.lifecycle_status == status))
            .map(|item| item.id.as_str())
            .collect();

        let rows =
            repository::list_snapshots(connection, database_path, from.as_deref(), to.as_deref())?;
        let mut entries = Vec::new();
        let mut matched_item_ids: HashSet<String> = HashSet::new();
        for row in rows {
            let body = parse_snapshot(&row)?;
            for item in body.items {
                if query
                    .work_item_id
                    .as_deref()
                    .is_some_and(|id| item.work_item_id.as_deref() != Some(id))
                {
                    continue;
                }
                if let Some(project_id) = query.project_id.as_deref() {
                    let matched = item.project_id.as_deref() == Some(project_id)
                        || (item.project_id.is_none()
                            && project_name.is_some()
                            && item.project_name == project_name);
                    if !matched {
                        continue;
                    }
                }
                if status.is_some()
                    && !item
                        .work_item_id
                        .as_deref()
                        .is_some_and(|id| status_matching_ids.contains(id))
                {
                    continue;
                }
                if let Some(id) = item.work_item_id.as_deref() {
                    matched_item_ids.insert(id.to_string());
                }
                entries.push(HistoryEntry {
                    work_date: row.work_date.clone(),
                    work_item_id: item.work_item_id,
                    title: item.title,
                    project_id: item.project_id,
                    project_name: item.project_name,
                    source: item.source,
                    result: item.result,
                    summary: item.summary,
                    review_status: row.review_status.clone(),
                    review_confirmed: row.review_status == "completed",
                });
            }
        }
        entries.sort_by(|left, right| {
            right
                .work_date
                .cmp(&left.work_date)
                .then_with(|| left.title.cmp(&right.title))
        });

        let mut work_items: Vec<HistoryWorkItem> = all_items
            .iter()
            .filter(|item| query.work_item_id.as_deref().is_none_or(|id| item.id == id))
            .filter(|item| status.is_none_or(|status| item.lifecycle_status == status))
            .filter(|item| {
                query.project_id.is_none() || matched_item_ids.contains(item.id.as_str())
            })
            .map(history_work_item)
            .collect();
        work_items.sort_by(|left, right| {
            left.title
                .cmp(&right.title)
                .then_with(|| left.id.cmp(&right.id))
        });

        let (work_logs, status_history) = match query.work_item_id.as_deref() {
            Some(work_item_id) => (
                repository::list_item_logs(connection, database_path, work_item_id)?,
                repository::list_item_status_history(connection, database_path, work_item_id)?,
            ),
            None => (Vec::new(), Vec::new()),
        };

        Ok(HistoryResult {
            work_items,
            entries,
            work_logs,
            status_history,
        })
    }

    /// 历史筛选项：当前工作事项 + 只存在于日报快照中的已清理事项。
    pub fn history_work_items(database: &Database) -> Result<Vec<HistoryWorkItem>, ReportError> {
        let database_path = database.database_path();
        let connection = database.connection();
        let rows = repository::list_work_items(connection, database_path)?;
        let mut items: Vec<HistoryWorkItem> = rows.iter().map(history_work_item).collect();
        let current_ids: HashSet<String> = items.iter().map(|item| item.id.clone()).collect();

        // 快照按日期升序返回；同一稳定 ID 用最后（最近）一次快照的标题和项目。
        let mut historical: HashMap<String, HistoryWorkItem> = HashMap::new();
        for row in repository::list_snapshots(connection, database_path, None, None)? {
            for item in parse_snapshot(&row)?.items {
                let Some(id) = item.work_item_id else {
                    continue;
                };
                if current_ids.contains(&id) {
                    continue;
                }
                historical.insert(
                    id.clone(),
                    HistoryWorkItem {
                        id,
                        title: item.title,
                        project_id: item.project_id,
                        project_name: item.project_name,
                        lifecycle_status: None,
                    },
                );
            }
        }
        items.extend(historical.into_values());
        items.sort_by(|left, right| {
            left.title
                .cmp(&right.title)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(items)
    }

    /// 生成或刷新一份日报快照。
    fn generate(
        database: &mut Database,
        work_date: &str,
        completed_item_ids: &[String],
    ) -> Result<(), ReportError> {
        let database_path = database.database_path().to_path_buf();
        let work_date = work_date.to_string();
        let completed_item_ids = completed_item_ids.to_vec();
        let timestamp = business_time::now_utc_string();
        database.write_transaction(move |transaction| {
            let review = repository::review_status(transaction, &database_path, &work_date)?;
            let plans = repository::list_plan_rows(transaction, &database_path, &work_date)?;
            let review_items =
                repository::list_review_item_rows(transaction, &database_path, &work_date)?;
            let logs = repository::list_date_logs(transaction, &database_path, &work_date)?;
            let work_items = repository::list_work_items(transaction, &database_path)?;
            let existing = repository::find_snapshot(transaction, &database_path, &work_date)?;
            let body = build_snapshot_body(
                &work_date,
                review.as_ref(),
                plans,
                review_items,
                logs,
                work_items,
                completed_item_ids,
                existing.as_ref(),
            )?;
            let summary_json =
                serde_json::to_string(&body).map_err(|_| ReportError::SnapshotInvalid)?;
            repository::upsert_snapshot(
                transaction,
                &database_path,
                &work_date,
                &body.review_status,
                &summary_json,
                &timestamp,
            )
        })
    }

    /// 补齐范围内缺失的日报，并刷新已有快照；`None` 表示不设日期边界。
    ///
    /// 周报、月报和历史查询都经过这里，因此复盘完成、跳过复盘、计划外补录、
    /// 进度摘要或生命周期完成事件发生变化后，不需要先打开日报页面也能读到最新结果。
    /// 刷新不改变 `generated_at`，并沿用快照合并规则保留稳定信息。
    fn ensure_range(
        database: &mut Database,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<usize, ReportError> {
        if let (Some(from), Some(to)) = (from, to) {
            if from > to {
                return Err(ReportError::InvalidDateRange);
            }
        }
        let today_text = business_time::today().format("%Y-%m-%d").to_string();
        let source_dates = {
            let connection = database.connection();
            let database_path = database.database_path();
            repository::list_source_dates(connection, database_path, from, to, &today_text)?
        };
        let existing_dates = {
            let connection = database.connection();
            let database_path = database.database_path();
            repository::list_snapshot_dates(connection, database_path)?
        };
        let completions = completion_ids_by_date(database)?;

        let mut work_dates: BTreeSet<String> = source_dates.into_iter().collect();
        for work_date in completions.keys() {
            let in_range = from.is_none_or(|from| work_date.as_str() >= from)
                && to.is_none_or(|to| work_date.as_str() <= to);
            if in_range && work_date.as_str() <= today_text.as_str() {
                work_dates.insert(work_date.clone());
            }
        }
        // M5-02：超过 12 个日历月保留期的日期不再补齐或刷新日报；已清理的历史
        // 不会在重启、刷新或周报/月报聚合时重新生成。已有快照仍可被读取和聚合。
        let cutoff = daily_data_cutoff(business_time::today());
        work_dates.retain(|work_date| !is_expired(work_date, cutoff));

        let existing: HashSet<String> = existing_dates.into_iter().collect();
        let mut generated = 0usize;
        for work_date in work_dates {
            let is_new = !existing.contains(&work_date);
            let completed_item_ids = completions
                .get(&work_date)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            Self::generate(database, &work_date, completed_item_ids)?;
            if is_new {
                generated += 1;
            }
        }
        Ok(generated)
    }
}

/// 生命周期完成事件按业务日期分组；同一事项同一日期只保留一次。
fn completion_ids_by_date(
    database: &Database,
) -> Result<BTreeMap<String, Vec<String>>, ReportError> {
    let rows = repository::list_completion_events(database.connection(), database.database_path())?;
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in rows {
        let work_date = completion_work_date(&row)?;
        map.entry(work_date).or_default().push(row.work_item_id);
    }
    for ids in map.values_mut() {
        ids.sort();
        ids.dedup();
    }
    Ok(map)
}

/// 完成事件的业务日期：M3 复盘确认归回被复盘的工作日期；M1 直接完成按事件时刻的
/// Asia/Shanghai 日期归属。不得用事项当前状态或缺省日期反推。
fn completion_work_date(row: &CompletionEventRow) -> Result<String, ReportError> {
    if let Some(work_date) = row.review_work_date.as_deref() {
        return Ok(work_date.to_string());
    }
    let occurred_at =
        DateTime::parse_from_rfc3339(&row.occurred_at).map_err(|_| ReportError::SnapshotInvalid)?;
    Ok(occurred_at
        .with_timezone(&business_time::business_offset())
        .date_naive()
        .format("%Y-%m-%d")
        .to_string())
}

fn parse_required_date(raw: &str) -> Result<NaiveDate, ReportError> {
    business_time::parse_date(raw).ok_or(ReportError::InvalidDate)
}

fn parse_snapshot(row: &SnapshotRow) -> Result<SnapshotBody, ReportError> {
    let body: SnapshotBody =
        serde_json::from_str(&row.summary_json).map_err(|_| ReportError::SnapshotInvalid)?;
    if !body.validate(&row.work_date) || body.review_status != row.review_status {
        return Err(ReportError::SnapshotInvalid);
    }
    Ok(body)
}

fn history_work_item(row: &WorkItemRow) -> HistoryWorkItem {
    HistoryWorkItem {
        id: row.id.clone(),
        title: row.title.clone(),
        project_id: row.project_id.clone(),
        project_name: row.project_name.clone(),
        lifecycle_status: Some(row.lifecycle_status.clone()),
    }
}

/// 生成日报快照正文：先按真实计划与复盘构建，再合并已保存快照的稳定信息。
#[allow(clippy::too_many_arguments)]
fn build_snapshot_body(
    work_date: &str,
    review: Option<&(String, bool)>,
    plans: Vec<PlanRow>,
    review_items: Vec<ReviewItemRow>,
    logs: Vec<DateLogRow>,
    work_items: Vec<WorkItemRow>,
    completed_item_ids: Vec<String>,
    existing: Option<&SnapshotRow>,
) -> Result<SnapshotBody, ReportError> {
    let log_map = latest_log_summaries(logs);
    let item_map: HashMap<&str, &WorkItemRow> = work_items
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();
    let review_by_plan: HashMap<&str, &ReviewItemRow> = review_items
        .iter()
        .filter_map(|item| item.plan_item_id.as_deref().map(|plan_id| (plan_id, item)))
        .collect();
    let mut consumed_reviews: HashSet<&str> = HashSet::new();

    let mut items: Vec<SnapshotEntry> = Vec::with_capacity(plans.len() + review_items.len());
    for plan in &plans {
        let matched = review_by_plan.get(plan.plan_item_id.as_str()).copied();
        if let Some(matched) = matched {
            consumed_reviews.insert(matched.id.as_str());
        }
        let work_item_id = matched
            .and_then(|item| item.work_item_id.clone())
            .or_else(|| plan.work_item_id.clone());
        let (summary, next_step) = log_summary_for(&log_map, work_item_id.as_deref());
        items.push(SnapshotEntry {
            key: format!("plan:{}", plan.plan_item_id),
            work_item_id,
            title: matched
                .map(|item| item.title.clone())
                .unwrap_or_else(|| plan.title.clone()),
            project_id: plan.project_id.clone(),
            project_name: matched
                .and_then(|item| item.project_name.clone())
                .or_else(|| plan.project_name.clone()),
            source: "planned".to_string(),
            result: matched.and_then(|item| item.result.clone()),
            summary,
            next_step,
            sort_order: plan.sort_order,
        });
    }
    for review_item in &review_items {
        if consumed_reviews.contains(review_item.id.as_str()) {
            continue;
        }
        let key = review_item
            .plan_item_id
            .as_ref()
            .map(|plan_id| format!("plan:{plan_id}"))
            .unwrap_or_else(|| format!("review:{}", review_item.id));
        let work_item_id = review_item.work_item_id.clone();
        let (summary, next_step) = log_summary_for(&log_map, work_item_id.as_deref());
        let project_id = match (work_item_id.as_deref(), review_item.project_name.as_deref()) {
            (Some(id), Some(project_name)) => item_map
                .get(id)
                .filter(|item| item.project_name.as_deref() == Some(project_name))
                .and_then(|item| item.project_id.clone()),
            _ => None,
        };
        items.push(SnapshotEntry {
            key,
            work_item_id,
            title: review_item.title.clone(),
            project_id,
            project_name: review_item.project_name.clone(),
            source: review_item.source.clone(),
            result: review_item.result.clone(),
            summary,
            next_step,
            sort_order: review_item.sort_order,
        });
    }

    // 生命周期完成事实：只来自 work_item_history 的 completed 事件，不依赖复盘结果。
    let mut completed_by_id: BTreeMap<String, CompletedItem> = BTreeMap::new();
    for work_item_id in completed_item_ids {
        let (title, project_name) = item_map
            .get(work_item_id.as_str())
            .map(|item| (item.title.clone(), item.project_name.clone()))
            .unwrap_or_else(|| (work_item_id.clone(), None));
        completed_by_id.insert(
            work_item_id.clone(),
            CompletedItem {
                work_item_id,
                title,
                project_name,
            },
        );
    }

    // 合并已保存快照：冻结首次记录的标题/项目/事项 ID，保留已确认结果与摘要，
    // 工作档案清理导致新数据缺失时仍能还原历史。
    let mut previous_review: Option<(String, bool)> = None;
    if let Some(existing) = existing {
        let previous = parse_snapshot(existing)?;
        previous_review = Some((previous.review_status.clone(), previous.no_work_confirmed));
        let mut previous_by_key: HashMap<String, SnapshotEntry> = previous
            .items
            .into_iter()
            .map(|item| (item.key.clone(), item))
            .collect();
        for item in &mut items {
            let Some(old) = previous_by_key.remove(&item.key) else {
                continue;
            };
            item.title = old.title;
            item.work_item_id = item.work_item_id.take().or(old.work_item_id);
            item.project_id = item.project_id.take().or(old.project_id);
            item.project_name = old.project_name.or(item.project_name.take());
            item.summary = item.summary.take().or(old.summary);
            item.next_step = item.next_step.take().or(old.next_step);
            item.result = item.result.take().or(old.result);
        }
        // 已记录但当前来源不再返回的条目保留，不因同日调整或档案缺失丢失历史。
        items.extend(previous_by_key.into_values());

        // 已完成事项同样是历史事实：档案清理后事件被级联删除时仍保留原记录。
        for old in previous.completed_items {
            match completed_by_id.get_mut(&old.work_item_id) {
                Some(current) => {
                    current.title = old.title;
                    current.project_name = old.project_name.or(current.project_name.take());
                }
                None => {
                    completed_by_id.insert(old.work_item_id.clone(), old);
                }
            }
        }
    }

    items.sort_by(|left, right| {
        left.sort_order
            .cmp(&right.sort_order)
            .then_with(|| left.key.cmp(&right.key))
    });
    for (index, item) in items.iter_mut().enumerate() {
        item.sort_order = (index + 1) as i64;
    }

    let (review_status, no_work_confirmed) = match review {
        Some((status, no_work)) => (status.clone(), *no_work),
        // 复盘来源被后续清理删除时，保留快照中已确认的复盘状态，不把已确认结果降级为未开始。
        None => match previous_review {
            Some((status, no_work)) if status != REVIEW_STATUS_NOT_STARTED => (status, no_work),
            _ => (REVIEW_STATUS_NOT_STARTED.to_string(), false),
        },
    };
    Ok(SnapshotBody {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        work_date: work_date.to_string(),
        review_status,
        no_work_confirmed,
        items,
        completed_items: completed_by_id.into_values().collect(),
    })
}

fn latest_log_summaries(
    logs: Vec<DateLogRow>,
) -> HashMap<String, (Option<String>, Option<String>)> {
    let mut map = HashMap::new();
    for log in logs {
        let progress = non_empty(&log.current_progress).map(str::to_string);
        let what_done = log.what_done.trim();
        let summary = progress.or_else(|| (!what_done.is_empty()).then(|| what_done.to_string()));
        let next_step = non_empty(&log.next_step).map(str::to_string);
        map.insert(log.work_item_id, (summary, next_step));
    }
    map
}

fn log_summary_for(
    log_map: &HashMap<String, (Option<String>, Option<String>)>,
    work_item_id: Option<&str>,
) -> (Option<String>, Option<String>) {
    work_item_id
        .and_then(|id| log_map.get(id).cloned())
        .unwrap_or((None, None))
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// 周报/月报聚合累加器。
struct PeriodAccumulator {
    work_item_id: Option<String>,
    title: String,
    project_name: Option<String>,
    planned_count: i64,
    executed_count: i64,
    completed: bool,
    progressed: bool,
    not_executed_count: i64,
    unconfirmed_count: i64,
    latest_date: String,
    latest_sort_order: i64,
    latest_next_step: Option<String>,
    latest_next_step_date: String,
}

fn aggregate_period(
    period: &str,
    from_date: &str,
    to_date: &str,
    label: &str,
    rows: Vec<SnapshotRow>,
) -> Result<PeriodReport, ReportError> {
    let mut items: BTreeMap<String, PeriodAccumulator> = BTreeMap::new();
    let mut project_counts: BTreeMap<(Option<String>, Option<String>), i64> = BTreeMap::new();
    let mut days: Vec<PeriodDay> = Vec::new();
    // 生命周期最终完成只来自快照 completedItems（work_item_history 的 completed 事件）。
    let mut lifecycle_completed_ids: HashSet<String> = HashSet::new();
    let mut daily_plan_count = 0i64;
    let mut daily_execution_count = 0i64;
    let mut unexecuted_count = 0i64;
    let mut unconfirmed_count = 0i64;

    for row in rows {
        let body = parse_snapshot(&row)?;
        let mut day = PeriodDay {
            work_date: row.work_date.clone(),
            review_status: row.review_status.clone(),
            review_confirmed: row.review_status == "completed",
            planned_count: 0,
            executed_count: 0,
            completed_count: 0,
            progressed_count: 0,
            not_executed_count: 0,
            unconfirmed_count: 0,
        };
        // 完成事实与日报同一口径：生命周期完成事件 + 复盘确认完成，按事项去重。
        // 只用于每日摘要和事项列表；最终完成数量另取生命周期完成集合。
        let completed = completed_facts(&body);
        for completed_item in &body.completed_items {
            lifecycle_completed_ids.insert(completed_item.work_item_id.clone());
        }
        for completed_item in completed.values() {
            let key = format!("id:{}", completed_item.work_item_id);
            items.entry(key).or_insert_with(|| PeriodAccumulator {
                work_item_id: Some(completed_item.work_item_id.clone()),
                title: completed_item.title.clone(),
                project_name: completed_item.project_name.clone(),
                planned_count: 0,
                executed_count: 0,
                completed: false,
                progressed: false,
                not_executed_count: 0,
                unconfirmed_count: 0,
                latest_date: row.work_date.clone(),
                latest_sort_order: -1,
                latest_next_step: None,
                latest_next_step_date: String::new(),
            });
        }
        for item in &body.items {
            let key = work_item_key(item);
            let accumulator = items
                .entry(key.clone())
                .or_insert_with(|| PeriodAccumulator {
                    work_item_id: item.work_item_id.clone(),
                    title: item.title.clone(),
                    project_name: item.project_name.clone(),
                    planned_count: 0,
                    executed_count: 0,
                    completed: false,
                    progressed: false,
                    not_executed_count: 0,
                    unconfirmed_count: 0,
                    latest_date: String::new(),
                    latest_sort_order: -1,
                    latest_next_step: None,
                    latest_next_step_date: String::new(),
                });
            if row.work_date > accumulator.latest_date
                || (row.work_date == accumulator.latest_date
                    && item.sort_order >= accumulator.latest_sort_order)
            {
                accumulator.latest_date = row.work_date.clone();
                accumulator.latest_sort_order = item.sort_order;
                accumulator.title = item.title.clone();
                accumulator.project_name = item.project_name.clone();
            }
            if item.next_step.is_some() && row.work_date >= accumulator.latest_next_step_date {
                accumulator.latest_next_step = item.next_step.clone();
                accumulator.latest_next_step_date = row.work_date.clone();
            }
            *project_counts
                .entry((item.project_id.clone(), item.project_name.clone()))
                .or_insert(0) += 1;
            if item.source == "planned" {
                accumulator.planned_count += 1;
                day.planned_count += 1;
                daily_plan_count += 1;
                match item.result.as_deref() {
                    Some("completed") => {}
                    Some("progressed") => {
                        day.progressed_count += 1;
                    }
                    Some("not_executed") => {
                        accumulator.not_executed_count += 1;
                        day.not_executed_count += 1;
                        unexecuted_count += 1;
                    }
                    Some(_) => {}
                    None => {
                        if !item
                            .work_item_id
                            .as_deref()
                            .is_some_and(|id| completed.contains_key(id))
                        {
                            accumulator.unconfirmed_count += 1;
                            day.unconfirmed_count += 1;
                            unconfirmed_count += 1;
                        }
                    }
                }
            }
            if matches!(
                item.result.as_deref(),
                Some("completed") | Some("progressed")
            ) {
                accumulator.executed_count += 1;
                day.executed_count += 1;
                daily_execution_count += 1;
                match item.result.as_deref() {
                    Some("completed") => {}
                    Some("progressed") => {
                        accumulator.progressed = true;
                    }
                    _ => {}
                }
            }
        }
        day.completed_count = completed.len() as i64;
        days.push(day);
    }

    // 只有生命周期完成事件算“最终完成”；复盘 progressed 与复盘 completed 结果都不单独计数。
    for item in items.values_mut() {
        item.completed = item
            .work_item_id
            .as_deref()
            .is_some_and(|id| lifecycle_completed_ids.contains(id));
    }

    let mut period_items: Vec<PeriodItem> = items
        .values()
        .map(|item| PeriodItem {
            work_item_id: item.work_item_id.clone(),
            title: item.title.clone(),
            project_name: item.project_name.clone(),
            planned_count: item.planned_count,
            executed_count: item.executed_count,
            completed: item.completed,
            progressed: item.progressed,
            not_executed_count: item.not_executed_count,
            unconfirmed_count: item.unconfirmed_count,
        })
        .collect();
    period_items.sort_by(|left, right| {
        left.title
            .cmp(&right.title)
            .then_with(|| left.work_item_id.cmp(&right.work_item_id))
    });

    let mut project_distribution: Vec<ProjectDistribution> = project_counts
        .into_iter()
        .map(
            |((project_id, project_name), item_count)| ProjectDistribution {
                project_id,
                project_name,
                item_count,
            },
        )
        .collect();
    project_distribution.sort_by(|left, right| {
        right
            .item_count
            .cmp(&left.item_count)
            .then_with(|| left.project_name.cmp(&right.project_name))
    });

    let mut follow_up_plans: Vec<FollowUpPlan> = items
        .values()
        .filter(|item| !item.completed)
        .filter_map(|item| {
            item.latest_next_step
                .as_ref()
                .map(|next_step| FollowUpPlan {
                    work_item_id: item.work_item_id.clone(),
                    title: item.title.clone(),
                    project_name: item.project_name.clone(),
                    next_step: next_step.clone(),
                    work_date: item.latest_next_step_date.clone(),
                })
        })
        .collect();
    follow_up_plans.sort_by(|left, right| {
        right
            .work_date
            .cmp(&left.work_date)
            .then_with(|| left.title.cmp(&right.title))
    });

    Ok(PeriodReport {
        period: period.to_string(),
        label: label.to_string(),
        from_date: from_date.to_string(),
        to_date: to_date.to_string(),
        unique_work_item_count: period_items.len() as i64,
        daily_plan_count,
        daily_execution_count,
        completed_work_item_count: lifecycle_completed_ids.len() as i64,
        unexecuted_count,
        unconfirmed_count,
        items: period_items,
        project_distribution,
        days,
        follow_up_plans,
    })
}

/// 去重键：优先稳定事项 ID；没有 ID 的旧记录按标题回退，避免把它们合并成一个事项。
fn work_item_key(item: &SnapshotEntry) -> String {
    match item.work_item_id.as_deref() {
        Some(id) => format!("id:{id}"),
        None => format!("title:{}", item.title),
    }
}
