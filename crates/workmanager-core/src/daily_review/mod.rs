//! 每日复盘、到岗与提醒（M3-02 ～ M3-04）。
//!
//! 结构：
//! - [`model`]：到岗、复盘条目、复盘快照与提醒检查结果；
//! - [`repository`]：`daily_reviews`、`daily_review_items`、`attendance_records`、
//!   `reminder_state` 的参数化 SQL；
//! - [`service`]：上个工作日待办、逐项结果、补录、无工作、跳过、到岗与提醒策略；
//! - [`error`]：稳定错误码。
//!
//! 本模块属于 `workmanager-core`，不依赖 Tauri；工作日历与设置分别由 `calendar` /
//! `settings` 模块提供。

mod error;
pub(crate) mod model;
pub(crate) mod repository;
mod service;

pub use error::ReviewError;
pub use model::{
    Attendance, ReminderMode, ReminderReason, ReminderTick, Review, ReviewItem, ReviewSnapshot,
};
pub use service::DailyReviewService;
