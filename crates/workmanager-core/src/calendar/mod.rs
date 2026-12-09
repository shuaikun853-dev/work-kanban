//! 中国大陆工作日历（M3-01）。
//!
//! 结构：
//! - [`data`]：编译期内置的国务院办公厅年度数据文件与校验；
//! - [`model`]：有效日期类型、来源与月度视图；
//! - [`repository`]：`calendar_days` 参数化 SQL；
//! - [`service`]：导入、上一个工作日、手动覆盖与月度视图；
//! - [`error`]：稳定错误码。
//!
//! 本模块属于 `workmanager-core`，不依赖 Tauri，也不联网获取数据。

mod data;
mod error;
pub(crate) mod model;
pub(crate) mod repository;
mod service;

pub use error::CalendarError;
pub use model::{
    CalendarDay, CalendarMonth, DAY_TYPE_RESTDAY, DAY_TYPE_WORKDAY, SOURCE_DEFAULT, SOURCE_MANUAL,
    SOURCE_OFFICIAL,
};
pub use service::CalendarService;
