//! 应用设置（M3-04 / M3-05）。
//!
//! 复用迁移 0001 已建立的 `settings` 表；只保存用户明确确认的设置，不写任何未确认的
//! 默认上班时间。设置是业务状态的一部分，必须由 Rust Core 持久化，前端不得使用
//! localStorage。

mod error;
pub(crate) mod model;
pub(crate) mod repository;
mod service;

pub use error::SettingsError;
pub use model::{
    AppSettings, INSTALLATION_ID_KEY, REMINDER_WINDOW_END, TOAST_ENABLED_KEY, WORK_START_TIME_KEY,
};
pub use service::SettingsService;
