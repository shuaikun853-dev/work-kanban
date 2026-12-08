//! 复盘提醒后台调度线程。
//!
//! - 默认 20 秒检查一次；工作日 `[上班时间, 18:30)` 内存在待复盘时，按 5 分钟节奏提醒；
//! - 首次检查（应用启动）补发一次，Windows 睡眠恢复信号与 90 秒间隔兜底共用恢复状态；
//! - 恢复信号由 `power_monitor` 的隐藏窗口接收，短睡眠也能触发补发；
//! - 提醒只使用通用文案；启用 Toast 且快捷方式存在时发 Toast，否则显示主窗口并发出
//!   `review-reminder` 事件，由前端显示通用横幅；
//! - 调度器与命令共用 `AppState` 的同一把数据库锁，不另开数据库连接。

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use workmanager_core::{ReminderMode, now_utc};

use crate::app_state::AppState;
use crate::power_monitor;
use crate::toast;
use crate::tray;

/// 通用提醒文案；不包含工作标题、项目或客户信息。
const GENERIC_REMINDER: &str = "有一项上一工作日复盘待处理";

/// 睡眠恢复判定兜底阈值；收不到系统恢复消息时按调度间隔推断。
const DEFAULT_RESUME_GAP_MS: u64 = 90_000;
/// 常规检查间隔。
const DEFAULT_TICK_MS: u64 = 20_000;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ReminderPayload {
    pending_review_count: usize,
}

/// 启动后台提醒线程。
pub fn spawn(app: AppHandle) {
    let (resume_sender, resume_receiver) = mpsc::channel();
    if let Err(error) = power_monitor::start(resume_sender) {
        eprintln!("[WorkManager][power] resume_monitor_unavailable: {error}");
    }
    let _ = std::thread::Builder::new()
        .name("workmanager-reminder".to_string())
        .spawn(move || run(app, resume_receiver));
}

fn run(app: AppHandle, resume_receiver: Receiver<()>) {
    // 等主窗口与前端完成首帧，避免启动补发事件早于监听器注册。
    std::thread::sleep(Duration::from_millis(1500));
    let mut startup = true;
    let mut last_cycle = Instant::now();

    loop {
        let cycle_started = Instant::now();
        let gap_elapsed = !startup
            && cycle_started.duration_since(last_cycle) >= Duration::from_millis(resume_gap_ms());
        let resuming = power_monitor::take_resume(gap_elapsed, cycle_started);
        let now = now_utc();
        let mode = if startup {
            ReminderMode::Startup
        } else if resuming {
            ReminderMode::Resume
        } else {
            ReminderMode::Regular
        };
        startup = false;

        let context = app.state::<AppState>().review_context();
        match context.reminder_tick(now, mode) {
            Ok(tick) => {
                tray::update_tooltip(&app, tick.pending_review_count);
                if tick.notify {
                    eprintln!(
                        "[WorkManager][reminder] notify reason={} mode={} pending={}",
                        tick.reason.code(),
                        reminder_mode_code(mode),
                        tick.pending_review_count
                    );
                    deliver(&app, &context, tick.pending_review_count);
                }
            }
            Err(error) => {
                eprintln!(
                    "[WorkManager][reminder] tick_failed reason_code={}",
                    error.code()
                );
            }
        }

        last_cycle = Instant::now();
        power_monitor::wait_for_resume(&resume_receiver, Duration::from_millis(tick_interval_ms()));
    }
}

fn deliver(
    app: &AppHandle,
    context: &crate::app_state::ReviewContext,
    pending_review_count: usize,
) {
    let toast_enabled = context
        .settings()
        .map(|settings| settings.toast_enabled)
        .unwrap_or(false);
    let toast_sent = toast_enabled
        && context.installation_id().is_ok_and(|install_id| {
            toast::shortcut_present(&install_id) && toast::send_generic(GENERIC_REMINDER).is_ok()
        });

    if !toast_sent {
        // 纯便携模式的可见提醒：显示主窗口，由前端展示通用提醒横幅。
        tray::show_main_window(app);
    }
    let _ = app.emit(
        "review-reminder",
        ReminderPayload {
            pending_review_count,
        },
    );
}

fn reminder_mode_code(mode: ReminderMode) -> &'static str {
    match mode {
        ReminderMode::Startup => "startup",
        ReminderMode::Resume => "resume",
        ReminderMode::Regular => "regular",
    }
}

fn tick_interval_ms() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(value) = debug_millis("WORKMANAGER_TEST_REMINDER_TICK_MS", 500) {
        return value;
    }
    DEFAULT_TICK_MS
}

fn resume_gap_ms() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(value) = debug_millis("WORKMANAGER_TEST_RESUME_GAP_MS", 500) {
        return value;
    }
    DEFAULT_RESUME_GAP_MS
}

#[cfg(debug_assertions)]
fn debug_millis(name: &str, minimum: u64) -> Option<u64> {
    let value = std::env::var(name).ok()?.parse::<u64>().ok()?;
    (value >= minimum).then_some(value)
}
