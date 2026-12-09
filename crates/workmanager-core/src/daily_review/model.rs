//! 每日复盘、到岗与提醒读模型。
//!
//! 复盘结果是“某工作日的执行事实”，与工作事项生命周期分开保存（DEC-005 / PRD 7.3）。
//! 对外 DTO 不含任何工作标题以外的敏感信息；提醒文案由前端/托盘固定为通用提示。

use serde::Serialize;

/// 复盘主状态。
pub const REVIEW_STATUS_PENDING: &str = "pending";
pub const REVIEW_STATUS_IN_PROGRESS: &str = "in_progress";
pub const REVIEW_STATUS_COMPLETED: &str = "completed";
pub const REVIEW_STATUS_SKIPPED: &str = "skipped";

/// 复盘条目结果。
pub const REVIEW_RESULT_COMPLETED: &str = "completed";
pub const REVIEW_RESULT_PROGRESSED: &str = "progressed";
pub const REVIEW_RESULT_NOT_EXECUTED: &str = "not_executed";

/// 复盘条目来源。
pub const REVIEW_ITEM_PLANNED: &str = "planned";
pub const REVIEW_ITEM_UNPLANNED: &str = "unplanned";

/// 解析逐项复盘结果；只接受三种已确认取值。
pub fn parse_review_result(raw: &str) -> Option<&'static str> {
    match raw {
        REVIEW_RESULT_COMPLETED => Some(REVIEW_RESULT_COMPLETED),
        REVIEW_RESULT_PROGRESSED => Some(REVIEW_RESULT_PROGRESSED),
        REVIEW_RESULT_NOT_EXECUTED => Some(REVIEW_RESULT_NOT_EXECUTED),
        _ => None,
    }
}

/// 补录结果只允许已完成/有推进（没做没有补录意义）。
pub fn parse_backfill_result(raw: &str) -> Option<&'static str> {
    match raw {
        REVIEW_RESULT_COMPLETED => Some(REVIEW_RESULT_COMPLETED),
        REVIEW_RESULT_PROGRESSED => Some(REVIEW_RESULT_PROGRESSED),
        _ => None,
    }
}

/// 某工作日的到岗记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attendance {
    pub work_date: String,
    /// 到岗时快照的计划上班时间（UTC RFC3339）；未设置上班时间时为 `None`。
    pub planned_start_at: Option<String>,
    pub actual_arrival_at: String,
}

/// 一条复盘条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewItem {
    pub id: String,
    pub work_item_id: Option<String>,
    pub title: String,
    pub project_name: Option<String>,
    pub source: String,
    pub result: Option<String>,
    pub sort_order: i64,
}

/// 一次复盘的完整读模型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub work_date: String,
    pub status: String,
    pub no_work_confirmed: bool,
    pub plan_item_count: usize,
    pub confirmed_count: usize,
    pub items: Vec<ReviewItem>,
}

impl Review {
    /// 全部计划项都已确认，且空复盘至少补录了一项计划外工作。
    pub fn ready_to_complete(&self) -> bool {
        self.confirmed_count == self.plan_item_count
            && (self.plan_item_count > 0
                || self
                    .items
                    .iter()
                    .any(|item| item.source == REVIEW_ITEM_UNPLANNED))
    }
}

/// 工作总览/复盘页共用的权威快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSnapshot {
    pub business_date: String,
    /// 上个工作日（Asia/Shanghai），今天为工作日时即本次应复盘日期。
    pub previous_workday: String,
    pub today_is_workday: bool,
    pub work_start_time: Option<String>,
    pub reminder_window_end: String,
    pub today_attendance: Option<Attendance>,
    pub active_review: Option<Review>,
    pub pending_review_count: usize,
    /// 当前是否处于有效提醒时段且存在待复盘（用于启动/刷新时恢复提醒横幅）。
    pub reminder_active: bool,
    /// 最近一次实际发送提醒的 UTC 时间；用于前端区分“已关闭的旧提醒”和新的提醒。
    pub reminder_last_sent_at: Option<String>,
    /// 上个工作日没有任何复盘记录（含已完成/已跳过）时，总览可主动开始一次空复盘。
    pub can_start_previous_review: bool,
}

/// 提醒模式：启动/睡眠恢复在有效时段内各补发一次。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderMode {
    /// 应用启动后的首次检查：在有效时段内补发一次。
    Startup,
    /// 电脑睡眠恢复后的首次检查：在有效时段内补发一次。
    Resume,
    /// 普通调度：按 5 分钟节奏提醒。
    Regular,
}

/// 提醒检查结果；`notify` 为 true 时调用方应发出一次通用提醒。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReminderTick {
    pub notify: bool,
    pub reason: ReminderReason,
    pub pending_review_count: usize,
}

/// 提醒检查原因，用于日志和测试；日志不包含工作内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderReason {
    NoStartTime,
    RestDay,
    BeforeStart,
    AfterWindow,
    NoPending,
    NotDue,
    Sent,
}

impl ReminderReason {
    pub fn code(self) -> &'static str {
        match self {
            Self::NoStartTime => "no-work-start-time",
            Self::RestDay => "rest-day",
            Self::BeforeStart => "before-start",
            Self::AfterWindow => "after-window",
            Self::NoPending => "no-pending",
            Self::NotDue => "not-due",
            Self::Sent => "sent",
        }
    }
}

impl ReviewSnapshot {
    /// 便于测试断言：当前待复盘日期。
    pub fn active_work_date(&self) -> Option<&str> {
        self.active_review
            .as_ref()
            .map(|review| review.work_date.as_str())
    }
}
