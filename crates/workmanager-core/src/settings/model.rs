//! 设置读模型。
//!
//! 设置保存在既有 `settings` 表（key/value JSON），不写入 localStorage。缺省表示
//! 用户尚未设置；上班时间没有硬编码默认值（DEC-038）。

use serde::Serialize;

/// 上班时间设置键。
pub const WORK_START_TIME_KEY: &str = "work_start_time";
/// Windows Toast 授权设置键。
pub const TOAST_ENABLED_KEY: &str = "windows_toast_enabled";
/// 本便携安装的稳定标识：随数据目录移动，用于区分同一构建通道下的不同安装。
pub const INSTALLATION_ID_KEY: &str = "installation_id";
/// 提醒时段固定截止时刻（PRD 7.2 / DEC-014）。
pub const REMINDER_WINDOW_END: &str = "18:30";

/// 设置页需要的业务设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// `HH:mm`；`None` 表示用户尚未设置，提醒不启动。
    pub work_start_time: Option<String>,
    /// 固定 `18:30`。
    pub reminder_window_end: String,
    /// Windows Toast 是否已由用户明确授权启启用；默认 `false`。
    pub toast_enabled: bool,
}
