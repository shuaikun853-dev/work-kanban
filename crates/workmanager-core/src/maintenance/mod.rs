//! M5-02 工作档案与历史数据清理、M5-03 SQLite 一致性备份与恢复。
//!
//! 两个服务都只由 Rust Core 执行：前端只能通过 typed IPC 调用，不能执行 SQL 或任意文件操作。

mod backup;
mod error;
mod model;
mod repository;
mod retention;

pub use backup::{BACKUP_KEEP_LIMIT, BackupService};
pub use error::MaintenanceError;
pub use model::{
    BackupEntry, BackupList, CleanupCounts, CleanupPreview, CleanupResult, CleanupWorkItem,
    RestoreResult,
};
pub use retention::{DAILY_DATA_RETENTION_MONTHS, RetentionService, WORK_ITEM_RETENTION_MONTHS};
