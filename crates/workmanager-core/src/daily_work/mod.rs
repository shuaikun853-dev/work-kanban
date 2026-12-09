//! M2 每日工作管理领域模块。
//!
//! 结构：
//! - [`model`]：四个页面共用的快照、每日计划、当前工作、待跟进与进度记录读模型；
//! - [`repository`]：`pinned_rank`、`daily_plans`、`daily_plan_items`、`focus_state`、
//!   `focus_switch_events`、`work_logs` 的参数化 SQL；
//! - [`service`]：业务规则与事务边界（安排日期、每日顺序、置顶、当前工作、跳过、进度记录）；
//! - [`error`]：稳定的每日工作错误码。
//!
//! 本模块属于 `workmanager-core`，不依赖 Tauri；数据库连接与 SQL 不会暴露给前端。

mod error;
mod model;
mod repository;
mod service;

pub use error::DailyWorkError;
pub use model::{
    CompletedTodayItem, CurrentWork, DailyPlanItem, FollowUpItem, GlobalPriorityItem, UpcomingDay,
    WorkLog, WorkLogDraft, WorkspaceSnapshot,
};
pub use service::DailyWorkService;

pub(crate) use service::{insert_work_log_for_date, on_work_item_closed};
