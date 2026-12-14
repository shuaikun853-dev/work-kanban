//! M5-02 / M5-03 数据保留清理与 SQLite 备份恢复的稳定错误码。
//!
//! 错误消息不包含工作标题、项目名、附件路径或 SQL 参数。

use thiserror::Error;

use crate::error::DatabaseError;
use crate::reports::ReportError;

#[derive(Debug, Error)]
pub enum MaintenanceError {
    #[error("清理预览已过期，请重新生成预览后再确认")]
    PreviewStale,
    #[error("清理范围已变化，请重新生成预览后再确认")]
    PreviewMismatch,
    #[error("历史快照不完整，已取消清理并回滚；请先刷新日报后重试")]
    SnapshotMissing,
    #[error("备份文件名无效")]
    InvalidBackupName,
    #[error("备份文件不存在")]
    BackupMissing,
    #[error("备份文件不是有效的 WorkManager 数据库备份")]
    BackupInvalid,
    #[error("备份的 schema 版本（{found}）高于当前应用支持的最新版本（{supported}）")]
    BackupSchemaTooNew { found: i64, supported: i64 },
    #[error("创建备份失败，当前数据库未被修改")]
    BackupCreateFailed,
    #[error("恢复备份失败，当前数据库已保留")]
    RestoreFailed,
    #[error(
        "上次备份恢复未完成，无法用恢复前副本自动恢复；恢复状态与恢复前副本均已保留，请人工处理"
    )]
    RestoreRecoveryFailed,
    #[error("数据库中的时间戳无效")]
    InvalidTimestamp,
    #[error("数据库错误")]
    Database(#[from] DatabaseError),
    #[error("历史与报表错误")]
    Reports(#[from] ReportError),
}

impl MaintenanceError {
    /// 前端和测试使用的稳定错误码。
    pub fn code(&self) -> &'static str {
        match self {
            Self::PreviewStale => "cleanup-preview-stale",
            Self::PreviewMismatch => "cleanup-preview-mismatch",
            Self::SnapshotMissing => "cleanup-snapshot-missing",
            Self::InvalidBackupName => "backup-name-invalid",
            Self::BackupMissing => "backup-not-found",
            Self::BackupInvalid => "backup-invalid",
            Self::BackupSchemaTooNew { .. } => "backup-schema-too-new",
            Self::BackupCreateFailed => "backup-create-failed",
            Self::RestoreFailed => "backup-restore-failed",
            Self::RestoreRecoveryFailed => "backup-restore-recovery-failed",
            Self::InvalidTimestamp => "maintenance-timestamp-invalid",
            Self::Database(error) => error.code(),
            Self::Reports(error) => error.code(),
        }
    }
}
