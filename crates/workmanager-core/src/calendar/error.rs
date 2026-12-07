//! 工作日历领域错误。

use thiserror::Error;

use crate::error::DatabaseError;

/// 工作日历领域错误。
#[derive(Debug, Error)]
pub enum CalendarError {
    /// 日期不是严格的 `YYYY-MM-DD`。
    #[error("日期格式无效，请使用 YYYY-MM-DD。")]
    InvalidDate,

    /// 月份或年份超出支持范围。
    #[error("月份无效，请选择有效月份。")]
    InvalidMonth,

    /// 日期类型不是工作日/休息日。
    #[error("日期类型无效，请选择工作日或休息日。")]
    InvalidDayType,

    /// 手动覆盖备注过长或包含不可保存内容。
    #[error("备注无效，请缩短后重试。")]
    InvalidNote,

    /// 向前查找超过上限仍未找到工作日（数据异常）。
    #[error("无法计算上一个工作日，请检查工作日历设置。")]
    WorkdayNotFound,

    /// 内置日历数据文件无效（编译期资源，启动时 fail-closed）。
    #[error("内置工作日历数据无效：{0}")]
    DataInvalid(String),

    /// 底层数据库错误。
    #[error("{0}")]
    Database(#[from] DatabaseError),
}

impl CalendarError {
    /// 稳定错误码，供 IPC 与测试断言使用。
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidDate => "calendar-date-invalid",
            Self::InvalidMonth => "calendar-month-invalid",
            Self::InvalidDayType => "calendar-day-type-invalid",
            Self::InvalidNote => "calendar-note-invalid",
            Self::WorkdayNotFound => "calendar-workday-not-found",
            Self::DataInvalid(_) => "calendar-data-invalid",
            Self::Database(error) => error.code(),
        }
    }
}
