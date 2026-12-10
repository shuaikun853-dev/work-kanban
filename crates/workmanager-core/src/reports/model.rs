//! M4 历史查询与报表读模型。
//!
//! 日报快照是历史与报表的稳定来源：生成后保存当时的稳定事项 ID、标题、项目、执行结果
//! 和简要进度；工作档案清理后仍能还原历史并保持去重口径（PRD 8.3、9.2）。
//! 生命周期状态与某日执行结果使用不同字段和不同 UI 语义，不互相推断。

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::error::ReportError;

/// 周报周期标识。
pub const PERIOD_WEEK: &str = "week";
/// 月报周期标识。
pub const PERIOD_MONTH: &str = "month";

/// 该日没有复盘记录（尚未自动创建或用户从未开始）。
pub const REVIEW_STATUS_NOT_STARTED: &str = "not_started";
/// 日报快照 JSON 结构版本；字段变化时递增并在读取时拒绝未知版本。
pub const SNAPSHOT_SCHEMA_VERSION: i64 = 1;

pub(crate) const REVIEW_STATUSES: [&str; 5] = [
    REVIEW_STATUS_NOT_STARTED,
    "pending",
    "in_progress",
    "completed",
    "skipped",
];

pub(crate) const REPORT_RESULTS: [&str; 3] = ["completed", "progressed", "not_executed"];

pub(crate) const REPORT_SOURCES: [&str; 2] = ["planned", "unplanned"];

/// 解析报告周期；只接受周报和月报。
pub fn parse_period(raw: &str) -> Result<&'static str, ReportError> {
    match raw {
        PERIOD_WEEK => Ok(PERIOD_WEEK),
        PERIOD_MONTH => Ok(PERIOD_MONTH),
        _ => Err(ReportError::InvalidPeriod),
    }
}

/// 一条日报条目（某日的一条计划或计划外工作）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportItem {
    /// 稳定工作事项 ID；事项被清理后仍来自已保存快照。
    pub work_item_id: Option<String>,
    /// 生成当时的标题快照。
    pub title: String,
    pub project_id: Option<String>,
    /// 生成当时的项目名称快照。
    pub project_name: Option<String>,
    /// `planned` 或 `unplanned`。
    pub source: String,
    /// `completed` / `progressed` / `not_executed`；未确认时为 `None`。
    pub result: Option<String>,
    /// 当天存在生命周期完成事实（M1 直接完成或 M3 复盘确认完成）；复盘结果本身不变。
    pub lifecycle_completed: bool,
    /// 当日最后一条进度记录的简要进度；没有进度记录时为 `None`。
    pub summary: Option<String>,
    /// 当日最后一条进度记录的下一步计划。
    pub next_step: Option<String>,
    pub sort_order: i64,
}

/// 项目分布；未归属项目使用 `project_id = None`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDistribution {
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// 该日/该期间属于该项目的工作条目数（计划项与补录项）。
    pub item_count: i64,
}

/// 某个工作日期的完整日报（已保存快照的读模型）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyReport {
    pub work_date: String,
    /// `not_started` / `pending` / `in_progress` / `completed` / `skipped`。
    pub review_status: String,
    /// 仅 `completed` 为 true；跳过或未完成时界面必须显示“复盘未确认”。
    pub review_confirmed: bool,
    /// 用户明确选择“昨天没有工作”并完成复盘。
    pub no_work_confirmed: bool,
    /// 当日计划项数。
    pub planned_count: i64,
    /// 当天完成事项数：M3 复盘确认完成 + M1 生命周期完成事件，按稳定事项 ID 去重。
    pub completed_count: i64,
    /// 计划项中有推进但未完成数。
    pub progressed_count: i64,
    /// 计划项中未执行数。
    pub not_executed_count: i64,
    /// 计划外补录条目数。
    pub unplanned_count: i64,
    /// 尚未确认结果、且当天没有完成事实的计划项数。
    pub unconfirmed_count: i64,
    pub items: Vec<ReportItem>,
    /// 当天有完成事实的唯一事项；没有日报计划条目的完成事项也在这里。
    pub completed_items: Vec<CompletedItem>,
    pub project_distribution: Vec<ProjectDistribution>,
    /// 首次生成时间（UTC RFC3339）；后续刷新不改写。
    pub generated_at: String,
}

/// 周报/月报中按稳定事项 ID 聚合的一项工作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodItem {
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
    /// 期间该事项出现的计划条目数。
    pub planned_count: i64,
    /// 期间该事项确有执行的条目数（已完成或有推进）。
    pub executed_count: i64,
    pub completed: bool,
    pub progressed: bool,
    pub not_executed_count: i64,
    pub unconfirmed_count: i64,
}

/// 周报/月报中的一天执行摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodDay {
    pub work_date: String,
    pub review_status: String,
    pub review_confirmed: bool,
    pub planned_count: i64,
    pub executed_count: i64,
    /// 与同日日报一致的完成事项数（复盘确认完成 + 生命周期完成事件，按事项去重）。
    pub completed_count: i64,
    pub progressed_count: i64,
    pub not_executed_count: i64,
    pub unconfirmed_count: i64,
}

/// 期间未完成事项已有的后续计划（来自日报快照中最后一条进度记录）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpPlan {
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
    pub next_step: String,
    pub work_date: String,
}

/// 周报/月报读模型；四项统计口径分别保存，不合并成一个完成率。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodReport {
    /// `week` 或 `month`。
    pub period: String,
    /// 周报为 `开始 ~ 结束`，月报为 `YYYY年M月`。
    pub label: String,
    pub from_date: String,
    pub to_date: String,
    /// 唯一工作事项数：按稳定事项 ID 去重。
    pub unique_work_item_count: i64,
    /// 每日计划次数：按工作日期与事项 ID 的组合统计。
    pub daily_plan_count: i64,
    /// 每日实际执行次数：确有执行（已完成/有推进）的复盘明细数。
    pub daily_execution_count: i64,
    /// 最终完成工作数量：期间进入“已完成”的事项 ID 去重。
    pub completed_work_item_count: i64,
    pub unexecuted_count: i64,
    pub unconfirmed_count: i64,
    pub items: Vec<PeriodItem>,
    pub project_distribution: Vec<ProjectDistribution>,
    pub days: Vec<PeriodDay>,
    pub follow_up_plans: Vec<FollowUpPlan>,
}

/// 历史筛选项中的工作事项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryWorkItem {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// 当前仍存在的事项返回生命周期状态；只存在于日报快照的已清理事项为 `None`，
    /// 不能为已清理档案虚构当前状态。
    pub lifecycle_status: Option<String>,
}

/// 一条历史执行记录（来自日报快照，保留当时的标题和项目）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub work_date: String,
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub source: String,
    pub result: Option<String>,
    pub summary: Option<String>,
    pub review_status: String,
    pub review_confirmed: bool,
}

/// 历史查询结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryResult {
    /// 符合筛选条件的当前工作事项（已清理档案不在其中）。
    pub work_items: Vec<HistoryWorkItem>,
    /// 符合筛选条件的每日执行记录。
    pub entries: Vec<HistoryEntry>,
    /// 指定单个事项时的全部进度记录。
    pub work_logs: Vec<crate::daily_work::WorkLog>,
    /// 指定单个事项时的全部状态变化历史。
    pub status_history: Vec<crate::work_items::WorkItemHistory>,
}

/// 历史查询条件；字段全部可选，空条件表示全部历史。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryQuery {
    pub work_item_id: Option<String>,
    pub project_id: Option<String>,
    pub status: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
}

/// 保存到 `daily_report_snapshots.summary_json` 的条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotEntry {
    /// 稳定条目标识：计划项为 `plan:<plan_item_id>`，补录项为 `review:<review_item_id>`。
    pub key: String,
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub source: String,
    pub result: Option<String>,
    pub summary: Option<String>,
    pub next_step: Option<String>,
    pub sort_order: i64,
}

/// 快照中冻结的生命周期完成事实，以及当天由复盘确认完成的事项；
/// 工作档案清理后仍据此统计“最终完成工作数量”，并在日报中展示完成事实。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedItem {
    pub work_item_id: String,
    pub title: String,
    pub project_name: Option<String>,
}

/// 保存到 `summary_json` 的完整快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotBody {
    pub schema_version: i64,
    pub work_date: String,
    pub review_status: String,
    pub no_work_confirmed: bool,
    pub items: Vec<SnapshotEntry>,
    /// 该工作日期（Asia/Shanghai）实际进入“已完成”的唯一事项。
    /// 旧快照没有该字段时按空集读取，刷新时由生命周期事件重新补齐。
    #[serde(default)]
    pub completed_items: Vec<CompletedItem>,
}

impl SnapshotBody {
    /// 读取时严格校验；损坏或未知版本必须 fail-closed，不能伪装成空日报。
    pub(crate) fn validate(&self, expected_work_date: &str) -> bool {
        self.schema_version == SNAPSHOT_SCHEMA_VERSION
            && self.work_date == expected_work_date
            && REVIEW_STATUSES.contains(&self.review_status.as_str())
            && self.items.iter().all(|item| {
                !item.key.is_empty()
                    && !item.title.trim().is_empty()
                    && REPORT_SOURCES.contains(&item.source.as_str())
                    && item
                        .result
                        .as_deref()
                        .is_none_or(|result| REPORT_RESULTS.contains(&result))
                    && item.sort_order >= 0
            })
            && self
                .completed_items
                .iter()
                .all(|item| !item.work_item_id.trim().is_empty() && !item.title.trim().is_empty())
            && self
                .completed_items
                .iter()
                .map(|item| item.work_item_id.as_str())
                .collect::<HashSet<_>>()
                .len()
                == self.completed_items.len()
    }
}

/// 当天有完成事实的唯一事项，按稳定事项 ID 去重。
///
/// 完成事实有两个来源：快照冻结的生命周期完成事件（M1 直接完成、M3 复盘确认完成），
/// 以及复盘条目中已确认 `completed` 的事项；同一事项只保留一条，避免重复计数。
pub(crate) fn completed_facts(body: &SnapshotBody) -> BTreeMap<String, CompletedItem> {
    let mut facts: BTreeMap<String, CompletedItem> = body
        .completed_items
        .iter()
        .cloned()
        .map(|item| (item.work_item_id.clone(), item))
        .collect();
    for item in &body.items {
        if item.result.as_deref() != Some("completed") {
            continue;
        }
        let Some(work_item_id) = item.work_item_id.as_deref() else {
            // 没有稳定 ID 的旧记录无法确认归属，不伪造完成事项。
            continue;
        };
        facts
            .entry(work_item_id.to_string())
            .or_insert_with(|| CompletedItem {
                work_item_id: work_item_id.to_string(),
                title: item.title.clone(),
                project_name: item.project_name.clone(),
            });
    }
    facts
}

impl DailyReport {
    pub(crate) fn from_snapshot(
        work_date: &str,
        review_status: &str,
        generated_at: &str,
        body: SnapshotBody,
    ) -> Result<Self, ReportError> {
        if !body.validate(work_date) {
            return Err(ReportError::SnapshotInvalid);
        }
        let completed = completed_facts(&body);
        let items: Vec<ReportItem> = body
            .items
            .into_iter()
            .map(|item| {
                let lifecycle_completed = item
                    .work_item_id
                    .as_deref()
                    .is_some_and(|id| completed.contains_key(id));
                ReportItem {
                    work_item_id: item.work_item_id,
                    title: item.title,
                    project_id: item.project_id,
                    project_name: item.project_name,
                    source: item.source,
                    result: item.result,
                    lifecycle_completed,
                    summary: item.summary,
                    next_step: item.next_step,
                    sort_order: item.sort_order,
                }
            })
            .collect();
        let planned = items.iter().filter(|item| item.source == "planned");
        let planned_count = planned.clone().count() as i64;
        let progressed_count = planned
            .clone()
            .filter(|item| item.result.as_deref() == Some("progressed"))
            .count() as i64;
        let not_executed_count = planned
            .clone()
            .filter(|item| item.result.as_deref() == Some("not_executed"))
            .count() as i64;
        let unconfirmed_count = planned
            .filter(|item| item.result.is_none() && !item.lifecycle_completed)
            .count() as i64;
        let unplanned_count = items
            .iter()
            .filter(|item| item.source == "unplanned")
            .count() as i64;
        let project_distribution = project_distribution(&items);
        Ok(Self {
            work_date: work_date.to_string(),
            review_status: review_status.to_string(),
            review_confirmed: review_status == "completed",
            no_work_confirmed: body.no_work_confirmed,
            planned_count,
            completed_count: completed.len() as i64,
            progressed_count,
            not_executed_count,
            unplanned_count,
            unconfirmed_count,
            items,
            completed_items: completed.into_values().collect(),
            project_distribution,
            generated_at: generated_at.to_string(),
        })
    }

    pub(crate) fn empty(work_date: &str) -> Self {
        Self {
            work_date: work_date.to_string(),
            review_status: REVIEW_STATUS_NOT_STARTED.to_string(),
            review_confirmed: false,
            no_work_confirmed: false,
            planned_count: 0,
            completed_count: 0,
            progressed_count: 0,
            not_executed_count: 0,
            unplanned_count: 0,
            unconfirmed_count: 0,
            items: Vec::new(),
            completed_items: Vec::new(),
            project_distribution: Vec::new(),
            generated_at: String::new(),
        }
    }
}

/// 项目分布：按（项目 ID，项目名称快照）分组，按条目数降序、名称升序排列。
pub(crate) fn project_distribution(items: &[ReportItem]) -> Vec<ProjectDistribution> {
    use std::collections::BTreeMap;

    let mut groups: BTreeMap<(Option<String>, Option<String>), i64> = BTreeMap::new();
    for item in items {
        *groups
            .entry((item.project_id.clone(), item.project_name.clone()))
            .or_insert(0) += 1;
    }
    let mut rows: Vec<ProjectDistribution> = groups
        .into_iter()
        .map(
            |((project_id, project_name), item_count)| ProjectDistribution {
                project_id,
                project_name,
                item_count,
            },
        )
        .collect();
    rows.sort_by(|left, right| {
        right
            .item_count
            .cmp(&left.item_count)
            .then_with(|| left.project_name.cmp(&right.project_name))
    });
    rows
}
