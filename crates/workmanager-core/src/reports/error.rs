//! M4 历史查询、日报、周报和月报的稳定错误码。
//!
//! 错误消息不包含工作标题、项目名、进度正文或 SQL 参数。

use thiserror::Error;

use crate::error::DatabaseError;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("工作日期格式无效")]
    InvalidDate,
    #[error("不能为未来日期生成日报")]
    FutureDate,
    #[error("报告周期无效")]
    InvalidPeriod,
    #[error("日期范围无效")]
    InvalidDateRange,
    #[error("生命周期状态无效")]
    InvalidStatus,
    #[error("日报快照内容无效")]
    SnapshotInvalid,
    #[error("数据库错误")]
    Database(#[from] DatabaseError),
}

impl ReportError {
    /// 前端和测试使用的稳定错误码。
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidDate => "report-date-invalid",
            Self::FutureDate => "report-date-future",
            Self::InvalidPeriod => "report-period-invalid",
            Self::InvalidDateRange => "report-date-range-invalid",
            Self::InvalidStatus => "report-status-invalid",
            Self::SnapshotInvalid => "report-snapshot-invalid",
            Self::Database(_) => "database-sqlite-error",
        }
    }
}
