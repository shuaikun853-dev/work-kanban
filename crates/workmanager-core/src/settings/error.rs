//! 应用设置的稳定错误。

use thiserror::Error;

use crate::error::DatabaseError;

/// 设置领域错误。
#[derive(Debug, Error)]
pub enum SettingsError {
    /// 上班时间不是合法的 `HH:mm`。
    #[error("上班时间格式无效，请使用 HH:mm（例如 09:00）。")]
    InvalidWorkStartTime,

    /// 数据库中已存在的设置值无法解析；不静默覆盖用户数据。
    #[error("设置值已损坏，请在设置页重新保存该项。")]
    InvalidStoredValue,

    /// 底层数据库错误。
    #[error("{0}")]
    Database(#[from] DatabaseError),
}

impl SettingsError {
    /// 稳定错误码。
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidWorkStartTime => "settings-work-start-time-invalid",
            Self::InvalidStoredValue => "settings-value-invalid",
            Self::Database(error) => error.code(),
        }
    }
}
