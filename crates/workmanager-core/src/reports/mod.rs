//! M4 历史查询与报表领域模块。
//!
//! 结构：
//! - [`model`]：日报/周报/月报/历史查询读模型与日报快照 JSON 结构；
//! - [`repository`]：`daily_report_snapshots`、每日计划/复盘快照、进度记录与状态历史的参数化 SQL；
//! - [`service`]：快照生成与合并、四项统计口径、自然周/自然月边界和历史查询规则；
//! - [`error`]：稳定错误码。
//!
//! 本模块属于 `workmanager-core`，不依赖 Tauri；日报快照是历史与报表的稳定来源。

mod error;
mod model;
mod repository;
mod service;

pub use error::ReportError;
pub use model::{
    CompletedItem, DailyReport, FollowUpPlan, HistoryEntry, HistoryQuery, HistoryResult,
    HistoryWorkItem, PERIOD_MONTH, PERIOD_WEEK, PeriodDay, PeriodItem, PeriodReport,
    ProjectDistribution, ReportItem, parse_period,
};
pub use service::ReportsService;
