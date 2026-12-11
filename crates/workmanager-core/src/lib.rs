//! WorkManager 独立 Rust Core。
//!
//! 本 crate 不依赖 Tauri，可用普通 `cargo test` 运行，负责：
//! - [`portable_paths`]：便携路径解析（EXE 跟随、D 盘约束、Debug/Test 隔离）；
//! - [`database`]：普通 SQLite 连接、PRAGMA 配置、`user_version` migration、完整性检查与健康快照；
//! - [`error`]：结构化错误码；
//! - [`projects`]：项目创建、编辑、归档（T1-02）；
//! - [`work_items`]：工作事项快速创建、待安排查询与多项目独立副本批量创建（T1-03 / T1-04）；
//! - [`daily_work`]：每日工作管理（M2-01 ～ M2-04）：全局优先级与置顶、每日计划、
//!   当前工作/切换/暂时跳过、工作进度记录。
//!
//! Tauri 适配层（`src-tauri`）只负责命令、窗口和 IPC DTO，不在此 crate 内出现。

pub mod attachments;
pub mod business_time;
pub mod calendar;
pub mod daily_review;
pub mod daily_work;
pub mod database;
pub mod error;
pub mod maintenance;
pub mod portable_paths;
pub mod projects;
pub mod reports;
pub mod settings;
pub mod work_items;

pub use attachments::{Attachment, AttachmentError, AttachmentService};
pub use business_time::{
    BUSINESS_UTC_OFFSET_SECONDS, business_offset, now_local, now_utc, now_utc_string, today,
};
pub use calendar::{
    CalendarDay, CalendarError, CalendarMonth, CalendarService, DAY_TYPE_RESTDAY, DAY_TYPE_WORKDAY,
    SOURCE_DEFAULT, SOURCE_MANUAL, SOURCE_OFFICIAL,
};
pub use daily_review::{
    Attendance, DailyReviewService, ReminderMode, ReminderReason, ReminderTick, Review,
    ReviewError, ReviewItem, ReviewSnapshot,
};
pub use daily_work::{
    CompletedTodayItem, CurrentWork, DailyPlanItem, DailyWorkError, DailyWorkService, FollowUpItem,
    GlobalPriorityItem, UpcomingDay, WorkLog, WorkLogDraft, WorkspaceSnapshot,
};
pub use database::{
    AppliedMigration, BUSY_TIMEOUT_MS, Database, DatabaseHealth, InitializationLock,
    LATEST_SCHEMA_VERSION, MIGRATIONS, Migration, MigrationOutcome,
};
pub use error::DatabaseError;
pub use maintenance::{
    BACKUP_KEEP_LIMIT, BackupEntry, BackupList, BackupService, CleanupCounts, CleanupPreview,
    CleanupResult, CleanupWorkItem, DAILY_DATA_RETENTION_MONTHS, MaintenanceError, RestoreResult,
    RetentionService, WORK_ITEM_RETENTION_MONTHS,
};
pub use portable_paths::{
    FORMAL_RELEASE_ROOT, PortablePathError, PortablePaths, RuntimeMode, TEST_PORTABLE_ROOT_ENV,
};
pub use projects::{Project, ProjectError, ProjectService};
pub use reports::{
    DailyReport, FollowUpPlan, HistoryEntry, HistoryQuery, HistoryResult, HistoryWorkItem,
    PERIOD_MONTH, PERIOD_WEEK, PeriodDay, PeriodItem, PeriodReport, ProjectDistribution,
    ReportError, ReportItem, ReportsService,
};
pub use settings::{
    AppSettings, INSTALLATION_ID_KEY, REMINDER_WINDOW_END, SettingsError, SettingsService,
    TOAST_ENABLED_KEY, WORK_START_TIME_KEY,
};
pub use work_items::{
    CreatedWorkItemCopies, PendingWorkItem, StatusNeutralEvent, Subtask, WORK_ITEM_EVENT_ABANDONED,
    WORK_ITEM_EVENT_COMPLETED, WORK_ITEM_EVENT_PLANNED, WORK_ITEM_EVENT_PROGRESSED,
    WORK_ITEM_EVENT_RESTORED, WORK_ITEM_EVENT_STARTED, WORK_ITEM_STATUS_ABANDONED,
    WORK_ITEM_STATUS_COMPLETED, WORK_ITEM_STATUS_IN_PROGRESS, WORK_ITEM_STATUS_NOT_STARTED,
    WORK_ITEM_STATUS_PENDING, WorkItem, WorkItemAction, WorkItemError, WorkItemHistory,
    WorkItemService, WorkItemUpdate, participates_in_automatic_order,
};
