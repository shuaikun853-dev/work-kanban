//! 每日复盘、到岗与提醒的稳定错误。

use thiserror::Error;

use crate::calendar::CalendarError;
use crate::daily_work::DailyWorkError;
use crate::error::DatabaseError;
use crate::settings::SettingsError;
use crate::work_items::WorkItemError;

/// M3 复盘领域错误。
#[derive(Debug, Error)]
pub enum ReviewError {
    /// 业务日期格式无效。
    #[error("日期格式无效，请使用 YYYY-MM-DD。")]
    InvalidDate,

    /// 目标日期不是工作日，不能生成复盘。
    #[error("这一天不是工作日，不能生成复盘。")]
    NotWorkday,

    /// 目标日期既不是上个工作日，也没有未完成的复盘。
    #[error("只能复盘上个工作日或继续未完成的复盘。")]
    NotDue,

    /// 复盘不存在。
    #[error("复盘不存在，请刷新后重试。")]
    NotFound,

    /// 复盘已经完成或跳过，不能再修改。
    #[error("这次复盘已经结束，不能再修改。")]
    NotOpen,

    /// 复盘条目不存在。
    #[error("复盘条目不存在，请刷新后重试。")]
    ItemNotFound,

    /// 已经确认过的结果保持只读，不能通过通用入口改写。
    #[error("这条结果已经确认，不能再修改。")]
    ItemAlreadyConfirmed,

    /// 已有已完成/有推进/计划外补录时不能把整日改判为“昨天没有工作”。
    #[error("已有确认结果或计划外补录，不能确认昨天没有工作。")]
    NoWorkBlocked,

    /// 空复盘必须补录计划外工作或确认“昨天没有工作”才能完成。
    #[error("这次复盘没有计划项，请先补录计划外工作或确认昨天没有工作。")]
    EmptyReview,

    /// 结果不是已完成/有推进/没做。
    #[error("复盘结果无效，请选择已完成、有推进或没做。")]
    ItemResultInvalid,

    /// 还有计划项没有确认结果。
    #[error("还有计划项没有确认结果，请逐项确认后再完成复盘。")]
    ItemsPending,

    /// 补录内容无效（标题、做了什么或结果）。
    #[error("补录内容无效，请检查标题和做了什么。")]
    UnplannedInvalid,

    /// 补录结果只能是已完成或有推进。
    #[error("补录结果只能是已完成或有推进，未完成。")]
    BackfillResultInvalid,

    /// 写入后读回与预期不一致。
    #[error("复盘保存后读回校验失败，请重试。")]
    PersistenceVerificationFailed,

    /// 持久化的提醒状态损坏。
    #[error("提醒状态无效，请重新保存上班时间或重启应用。")]
    ReminderStateInvalid,

    /// 工作日历错误。
    #[error("{0}")]
    Calendar(#[from] CalendarError),

    /// 设置错误。
    #[error("{0}")]
    Settings(#[from] SettingsError),

    /// 工作事项领域错误。
    #[error("{0}")]
    WorkItem(#[from] WorkItemError),

    /// 每日工作领域错误（补录进度记录复用 M2 写入）。
    #[error("{0}")]
    DailyWork(#[from] DailyWorkError),

    /// 底层数据库错误。
    #[error("{0}")]
    Database(#[from] DatabaseError),
}

impl ReviewError {
    /// 稳定错误码，供 IPC 与测试断言使用。
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidDate => "review-date-invalid",
            Self::NotWorkday => "review-date-not-workday",
            Self::NotDue => "review-date-not-due",
            Self::NotFound => "review-not-found",
            Self::NotOpen => "review-not-open",
            Self::ItemNotFound => "review-item-not-found",
            Self::ItemAlreadyConfirmed => "review-item-already-confirmed",
            Self::NoWorkBlocked => "review-no-work-blocked",
            Self::EmptyReview => "review-empty",
            Self::ItemResultInvalid => "review-item-result-invalid",
            Self::ItemsPending => "review-items-pending",
            Self::UnplannedInvalid => "review-unplanned-invalid",
            Self::BackfillResultInvalid => "review-backfill-result-invalid",
            Self::PersistenceVerificationFailed => "review-persistence-verification-failed",
            Self::ReminderStateInvalid => "reminder-state-invalid",
            Self::Calendar(error) => error.code(),
            Self::Settings(error) => error.code(),
            Self::WorkItem(error) => error.code(),
            Self::DailyWork(error) => error.code(),
            Self::Database(error) => error.code(),
        }
    }
}
