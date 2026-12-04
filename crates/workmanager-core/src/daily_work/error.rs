//! M2 每日工作管理的结构化错误。
//!
//! 错误码供 Tauri IPC 与前端稳定映射；消息面向用户，不包含工作标题、项目名称、
//! 进度正文或 SQL 参数值。工作事项领域错误直接透传既有稳定错误码。

use thiserror::Error;

use crate::error::DatabaseError;
use crate::work_items::WorkItemError;

/// 每日工作管理领域错误。
#[derive(Debug, Error)]
pub enum DailyWorkError {
    /// 计划日期格式不是 `YYYY-MM-DD`，或早于今天。
    #[error("计划日期无效，请选择今天或之后的日期。")]
    InvalidWorkDate,

    /// 同一工作事项已经安排在这个日期。
    #[error("这项工作已经在当天计划中，请选择其他日期。")]
    DuplicatePlanItem,

    /// 调整顺序时该日期没有计划。
    #[error("当天还没有工作计划，无法调整顺序。")]
    PlanNotFound,

    /// 调整每日顺序提交的 ID 集合与当天计划不一致（缺失、重复或多余）。
    #[error("计划顺序已变化，请重新读取后再调整。")]
    PlanOrderInvalid,

    /// 暂时跳过时没有当前工作。
    #[error("当前没有正在处理的工作，无法暂时跳过。")]
    FocusNoCurrent,

    /// 暂时跳过的目标已不是当前工作（异步读取后当前工作被切换或结束）。
    ///
    /// 只返回稳定错误码，不回显工作标题；用户刷新后基于最新快照重新操作。
    #[error("当前工作已变化，请刷新后再试。")]
    FocusWorkItemChanged,

    /// 目标事项不存在，或已完成/已放弃，不能设为当前工作。
    #[error("这项工作当前不能开始，请刷新后再试。")]
    FocusItemInvalid,

    /// 只有未开始/进行中的工作可以手动置顶。
    #[error("待安排、已完成或已放弃的工作不能置顶。")]
    PinStatusInvalid,

    /// 置顶顺序提交的 ID 集合与当前置顶事项不一致。
    #[error("置顶顺序已变化，请重新读取后再调整。")]
    PinOrderInvalid,

    /// 进度记录缺少“做了什么”。
    #[error("请填写这次做了什么。")]
    WorkLogEmpty,

    /// 已完成或已放弃的工作不能追加进度。
    #[error("这项工作已经结束，不能再追加进度。")]
    WorkLogStatusInvalid,

    /// 工作事项领域错误（不存在、状态不允许、数据库错误等）透传。
    #[error("{0}")]
    WorkItem(#[from] WorkItemError),

    /// 底层数据库错误。
    #[error("{0}")]
    Database(#[from] DatabaseError),
}

impl DailyWorkError {
    /// 稳定的错误码，供 IPC 与测试断言使用。
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidWorkDate => "daily-work-date-invalid",
            Self::DuplicatePlanItem => "daily-plan-item-duplicate",
            Self::PlanNotFound => "daily-plan-not-found",
            Self::PlanOrderInvalid => "daily-plan-order-invalid",
            Self::FocusNoCurrent => "focus-no-current",
            Self::FocusWorkItemChanged => "focus-work-item-changed",
            Self::FocusItemInvalid => "focus-item-invalid",
            Self::PinStatusInvalid => "work-item-pin-status-invalid",
            Self::PinOrderInvalid => "work-item-pin-order-invalid",
            Self::WorkLogEmpty => "work-log-empty",
            Self::WorkLogStatusInvalid => "work-log-status-invalid",
            Self::WorkItem(error) => error.code(),
            Self::Database(error) => error.code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DailyWorkError;

    #[test]
    fn stable_error_codes_are_exposed() {
        assert_eq!(
            DailyWorkError::InvalidWorkDate.code(),
            "daily-work-date-invalid"
        );
        assert_eq!(
            DailyWorkError::DuplicatePlanItem.code(),
            "daily-plan-item-duplicate"
        );
        assert_eq!(DailyWorkError::PlanNotFound.code(), "daily-plan-not-found");
        assert_eq!(
            DailyWorkError::PlanOrderInvalid.code(),
            "daily-plan-order-invalid"
        );
        assert_eq!(DailyWorkError::FocusNoCurrent.code(), "focus-no-current");
        assert_eq!(
            DailyWorkError::FocusWorkItemChanged.code(),
            "focus-work-item-changed"
        );
        assert_eq!(
            DailyWorkError::FocusItemInvalid.code(),
            "focus-item-invalid"
        );
        assert_eq!(
            DailyWorkError::PinStatusInvalid.code(),
            "work-item-pin-status-invalid"
        );
        assert_eq!(
            DailyWorkError::PinOrderInvalid.code(),
            "work-item-pin-order-invalid"
        );
        assert_eq!(DailyWorkError::WorkLogEmpty.code(), "work-log-empty");
        assert_eq!(
            DailyWorkError::WorkLogStatusInvalid.code(),
            "work-log-status-invalid"
        );
    }

    #[test]
    fn error_messages_do_not_echo_business_content() {
        for error in [
            DailyWorkError::InvalidWorkDate,
            DailyWorkError::DuplicatePlanItem,
            DailyWorkError::PlanNotFound,
            DailyWorkError::PlanOrderInvalid,
            DailyWorkError::FocusNoCurrent,
            DailyWorkError::FocusWorkItemChanged,
            DailyWorkError::FocusItemInvalid,
            DailyWorkError::PinStatusInvalid,
            DailyWorkError::PinOrderInvalid,
            DailyWorkError::WorkLogEmpty,
            DailyWorkError::WorkLogStatusInvalid,
        ] {
            let message = error.to_string();
            assert!(!message.contains("整理中核商品数据"));
            assert!(!message.contains("虚构项目"));
            assert!(!message.contains("SELECT"));
        }
    }
}
