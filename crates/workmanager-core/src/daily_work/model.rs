//! M2 每日工作管理领域模型。
//!
//! 覆盖全局优先级与手动置顶（M2-01）、每日计划与未来 7 天（M2-02）、
//! 当前工作/切换/暂时跳过（M2-03）和工作进度记录（M2-04）的读模型。
//!
//! 所有结构体都是 Rust Core 从数据库读回的权威结果；前端只展示，不自行计算排序或状态。
//! 序列化契约为 serde `camelCase`，可空字段输出 JSON `null`（不省略字段），
//! 前端 Bridge 对字段集合做严格运行时校验，新增/删除字段必须同步 TypeScript 契约。

use serde::Serialize;

use crate::work_items::PendingWorkItem;

/// 某一天计划中的一项工作（标题/项目已按快照回退规则解析）。
///
/// **序列化契约：** 恰好 9 个 camelCase 字段：
/// `id`、`workItemId`、`title`、`projectName`、`importance`、`urgency`、`dueDate`、
/// `lifecycleStatus`、`isPinned`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyPlanItem {
    /// `daily_plan_items.id`：计划项身份，不是工作事项身份。
    pub id: String,
    /// 工作事项 ID；工作事项被清理后为 `None`（计划快照仍保留）。
    pub work_item_id: Option<String>,
    /// 事项存在时为当前标题；事项缺失时回退计划保存的标题快照。
    pub title: String,
    /// 事项存在时为当前项目名；未归属或事项缺失且无快照时为 `None`。
    pub project_name: Option<String>,
    pub importance: Option<i64>,
    pub urgency: Option<i64>,
    pub due_date: Option<String>,
    /// 事项当前生命周期状态；事项缺失时为 `None`。
    pub lifecycle_status: Option<String>,
    /// 事项当前是否在手动置顶列表内（用于计划行轻量标记）。
    pub is_pinned: bool,
}

/// 未来 7 天中的一天。
///
/// **序列化契约：** 恰好 2 个 camelCase 字段：`date`、`items`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingDay {
    /// 业务日期 `YYYY-MM-DD`（Asia/Shanghai）。
    pub date: String,
    pub items: Vec<DailyPlanItem>,
}

/// 当前工作（唯一指针指向的工作事项）。
///
/// **序列化契约：** 恰好 8 个 camelCase 字段：
/// `id`、`title`、`projectName`、`importance`、`urgency`、`dueDate`、
/// `lifecycleStatus`、`changedAt`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentWork {
    pub id: String,
    pub title: String,
    pub project_name: Option<String>,
    pub importance: Option<i64>,
    pub urgency: Option<i64>,
    pub due_date: Option<String>,
    pub lifecycle_status: String,
    /// 当前工作指针变更时间（UTC RFC3339）。
    pub changed_at: String,
}

/// 今日明确完成的工作。
///
/// **序列化契约：** 恰好 7 个 camelCase 字段：
/// `id`、`title`、`projectName`、`importance`、`urgency`、`dueDate`、`completedAt`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedTodayItem {
    pub id: String,
    pub title: String,
    pub project_name: Option<String>,
    pub importance: Option<i64>,
    pub urgency: Option<i64>,
    pub due_date: Option<String>,
    /// 今日最近一次完成历史的发生时间（UTC RFC3339）。
    pub completed_at: String,
}

/// 待跟进事项（由未解决的“暂时跳过”事件派生，按事项去重）。
///
/// **序列化契约：** 恰好 6 个 camelCase 字段：
/// `workItemId`、`title`、`projectName`、`lifecycleStatus`、`lastSkippedAt`、
/// `pendingEventCount`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpItem {
    pub work_item_id: String,
    pub title: String,
    pub project_name: Option<String>,
    pub lifecycle_status: String,
    /// 最近一次暂时跳过事件时间（UTC RFC3339）。
    pub last_skipped_at: String,
    /// 该事项当前未解决的待补充事件数。
    pub pending_event_count: i64,
}

/// 全局优先级列表项（只包含未开始/进行中事项）。
///
/// **序列化契约：** 恰好 10 个 camelCase 字段：
/// `id`、`title`、`projectName`、`importance`、`urgency`、`priorityScore`、
/// `lifecycleStatus`、`dueDate`、`isPinned`、`pinnedRank`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalPriorityItem {
    pub id: String,
    pub title: String,
    pub project_name: Option<String>,
    pub importance: Option<i64>,
    pub urgency: Option<i64>,
    /// `coalesce(importance, 0) + coalesce(urgency, 0)`；截止日期不参与评分。
    pub priority_score: i64,
    pub lifecycle_status: String,
    pub due_date: Option<String>,
    pub is_pinned: bool,
    /// 置顶顺序（1 为最前）；未置顶为 `None`。
    pub pinned_rank: Option<i64>,
}

/// 一条追加式工作进度记录。
///
/// **序列化契约：** 恰好 9 个 camelCase 字段：
/// `id`、`workItemId`、`workDate`、`whatDone`、`currentProgress`、`problem`、
/// `solution`、`nextStep`、`createdAt`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkLog {
    pub id: String,
    pub work_item_id: String,
    /// 业务日期 `YYYY-MM-DD`（Asia/Shanghai）。
    pub work_date: String,
    pub what_done: String,
    pub current_progress: Option<String>,
    pub problem: Option<String>,
    pub solution: Option<String>,
    pub next_step: Option<String>,
    pub created_at: String,
}

/// 工作总览 / 今日工作 / 未来 7 天 / 待安排四个页面共用的只读快照。
///
/// **序列化契约：** 恰好 8 个 camelCase 字段：
/// `businessDate`、`todayPlan`、`upcomingDays`、`currentWork`、`completedToday`、
/// `followUps`、`globalPriority`、`pendingWorkItems`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    /// 业务日期 `YYYY-MM-DD`（Asia/Shanghai），用于“今天/未来 7 天”口径。
    pub business_date: String,
    /// 今日计划，按每日顺序排列（包含已完成/已放弃事项，由 UI 分组）。
    pub today_plan: Vec<DailyPlanItem>,
    /// 今天 + 1 至今天 + 7 共 7 个自然日，每天独立顺序。
    pub upcoming_days: Vec<UpcomingDay>,
    pub current_work: Option<CurrentWork>,
    pub completed_today: Vec<CompletedTodayItem>,
    pub follow_ups: Vec<FollowUpItem>,
    pub global_priority: Vec<GlobalPriorityItem>,
    /// 待安排事项，复用既有 `PendingWorkItem` 8 字段契约。
    pub pending_work_items: Vec<PendingWorkItem>,
}

/// 追加工作进度记录的输入（已在校验后规范化）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkLogDraft {
    pub work_item_id: String,
    pub what_done: String,
    pub current_progress: Option<String>,
    pub problem: Option<String>,
    pub solution: Option<String>,
    pub next_step: Option<String>,
}
