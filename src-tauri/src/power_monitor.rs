//! Windows 睡眠恢复信号监听。
//!
//! 用消息窗口接收 `WM_POWERBROADCAST` 的 `PBT_APMRESUMEAUTOMATIC` /
//! `PBT_APMRESUMESUSPEND`，通知提醒调度器立即补发一次。该信号覆盖不足 90 秒的
//! 短睡眠；保留调度器原有的 90 秒间隔兜底，避免个别环境收不到系统通知时漏发。
//!
//! 同一次唤醒会先收到 `PBT_APMRESUMEAUTOMATIC`，用户键鼠输入后还可能收到
//! `PBT_APMRESUMESUSPEND`。恢复通知按 Windows 事件语义去重：一次唤醒只补发一次；
//! 自动恢复已补发后，同次唤醒晚到的键鼠恢复消息无论间隔多久都不再补发。下一次进入
//! 睡眠（`PBT_APMSUSPEND`）后重新允许补发。
//!
//! 窗口是不显示的隐藏工具窗口（无 `WS_VISIBLE`，`WS_EX_TOOLWINDOW`），不接收用户输入；
//! 线程随进程退出结束。

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
    TranslateMessage, WNDCLASSW,
};

/// `WM_POWERBROADCAST`（winuser.h）。
const WM_POWERBROADCAST: u32 = 0x0218;
/// 系统即将挂起（powrprof.h）。
const PBT_APMSUSPEND: usize = 0x0004;
/// 从挂起恢复（powrprof.h）。
const PBT_APMRESUMESUSPEND: usize = 0x0007;
/// 系统自动从睡眠恢复（powrprof.h）。
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
/// 未观察到挂起消息时，超过该间隔的下一次自动恢复视为新一次唤醒（兜底）。
const RESUME_EPISODE_LIMIT: Duration = Duration::from_secs(600);
/// `WS_EX_TOOLWINDOW`：隐藏工具窗口，不出现在任务栏/Alt+Tab（winuser.h）。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// 内部窗口类名。
pub const POWER_WINDOW_CLASS: &str = "WorkManagerPowerMonitor";

/// 当前进程的恢复通知发送端；只允许一个监听线程。
static RESUME_NOTIFY: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();
/// 当前恢复事件状态机。
static RESUME_EPISODE: OnceLock<Mutex<ResumeEpisode>> = OnceLock::new();

/// 一次唤醒只补发一次；挂起消息开启新的唤醒周期。
#[derive(Debug)]
struct ResumeEpisode {
    notified: bool,
    last_notified: Option<Instant>,
    episode_limit: Duration,
}

impl Default for ResumeEpisode {
    fn default() -> Self {
        Self::new(RESUME_EPISODE_LIMIT)
    }
}

impl ResumeEpisode {
    fn new(episode_limit: Duration) -> Self {
        Self {
            notified: false,
            last_notified: None,
            episode_limit,
        }
    }

    /// 返回是否应触发一次补发。
    fn on_power_message(&mut self, message: u32, wparam: usize, now: Instant) -> bool {
        if message != WM_POWERBROADCAST {
            return false;
        }
        match wparam {
            PBT_APMSUSPEND => {
                self.notified = false;
                self.last_notified = None;
                false
            }
            PBT_APMRESUMEAUTOMATIC => {
                if self.notified {
                    // 没有观察到挂起消息时，只有新的自动恢复才按间隔兜底开启下一次唤醒；
                    // 同次唤醒晚到的键鼠 SUSPEND 永远不会走到这里。
                    if self.last_notified.is_some_and(|last| {
                        now.saturating_duration_since(last) < self.episode_limit
                    }) {
                        return false;
                    }
                }
                self.notified = true;
                self.last_notified = Some(now);
                true
            }
            PBT_APMRESUMESUSPEND => {
                // 自动恢复已经补发后，同次唤醒晚到的键鼠恢复消息不再补发，不论间隔多久。
                if self.notified {
                    return false;
                }
                self.notified = true;
                self.last_notified = Some(now);
                true
            }
            _ => false,
        }
    }
}

/// 兜底间隔；Debug/测试构建允许用环境变量缩短，以便用真实消息路径复现晚到恢复消息。
fn resume_episode_limit() -> Duration {
    #[cfg(debug_assertions)]
    if let Ok(value) = std::env::var("WORKMANAGER_TEST_RESUME_EPISODE_LIMIT_MS") {
        if let Ok(millis) = value.parse::<u64>() {
            if millis >= 100 {
                return Duration::from_millis(millis);
            }
        }
    }
    RESUME_EPISODE_LIMIT
}

/// 启动恢复信号监听；`sender` 收到消息表示发生了一次系统恢复。
pub fn start(sender: Sender<()>) -> Result<(), String> {
    let slot = RESUME_NOTIFY.get_or_init(|| Mutex::new(None));
    {
        let mut guard = slot
            .lock()
            .map_err(|_| "恢复信号监听状态已损坏".to_string())?;
        *guard = Some(sender);
    }
    let _ = RESUME_EPISODE.get_or_init(|| Mutex::new(ResumeEpisode::new(resume_episode_limit())));

    let (ready_sender, ready_receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("workmanager-power-monitor".to_string())
        .spawn(move || run_message_loop(ready_sender))
        .map_err(|error| format!("启动恢复信号线程失败：{error}"))?;

    match ready_receiver.recv_timeout(Duration::from_secs(3)) {
        Ok(true) => Ok(()),
        Ok(false) => Err("创建 Windows 恢复信号窗口失败".to_string()),
        Err(_) => Err("创建 Windows 恢复信号窗口超时".to_string()),
    }
}

fn run_message_loop(ready: Sender<bool>) {
    let class_name = wide(POWER_WINDOW_CLASS);
    let window_title = wide(POWER_WINDOW_CLASS);
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let window_class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&window_class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            eprintln!("[WorkManager][power] register_window_class_failed");
            let _ = ready.send(false);
            return;
        }

        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            window_title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if window.is_null() {
            eprintln!("[WorkManager][power] create_message_window_failed");
            let _ = ready.send(false);
            return;
        }
        let _ = ready.send(true);
        eprintln!("[WorkManager][power] resume_monitor_ready");

        let mut message: MSG = std::mem::zeroed();
        loop {
            let result = GetMessageW(&mut message, std::ptr::null_mut(), 0, 0);
            if result == -1 {
                eprintln!("[WorkManager][power] message_loop_failed");
                return;
            }
            if result == 0 {
                return;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_POWERBROADCAST {
        let notify = RESUME_EPISODE
            .get()
            .and_then(|episode| episode.lock().ok())
            .is_some_and(|mut episode| episode.on_power_message(message, wparam, Instant::now()));
        if notify {
            notify_resume();
            return 1;
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn notify_resume() {
    let Some(slot) = RESUME_NOTIFY.get() else {
        return;
    };
    let Ok(guard) = slot.lock() else {
        return;
    };
    if let Some(sender) = guard.as_ref() {
        let _ = sender.send(());
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 测试/诊断用：等待一次恢复信号；正常调度器使用自己的接收端。
pub fn wait_for_resume(receiver: &Receiver<()>, timeout: Duration) -> bool {
    match receiver.recv_timeout(timeout) {
        Ok(()) => {
            // 同一次恢复可能还有后续消息；短暂合并，避免调度循环立即重复检查。
            std::thread::sleep(Duration::from_millis(500));
            while receiver.try_recv().is_ok() {}
            true
        }
        Err(mpsc::RecvTimeoutError::Timeout) => false,
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            std::thread::sleep(timeout);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, RESUME_EPISODE_LIMIT,
        ResumeEpisode, WM_POWERBROADCAST,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn automatic_resume_then_late_user_resume_notifies_only_once() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, start));
        // 键鼠输入后 3 秒到达的 PBT_APMRESUMESUSPEND 不得触发第二次补发。
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(3)
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(30)
        ));
        // 同次唤醒晚到 11 分钟以上的键鼠恢复消息也不得再次补发。
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(11 * 60)
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(20 * 60)
        ));
        // 新的挂起与自动恢复开启下一周期，仍只补发一次。
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMSUSPEND,
            start + Duration::from_secs(21 * 60)
        ));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            start + Duration::from_secs(21 * 60 + 1)
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(21 * 60 + 4)
        ));
    }

    #[test]
    fn next_independent_wake_notifies_again_after_suspend() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, start));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(3)
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMSUSPEND,
            start + Duration::from_secs(60)
        ));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            start + Duration::from_secs(600)
        ));
    }

    #[test]
    fn suspend_only_environments_still_notify_once_per_wake() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND, start));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(2)
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMSUSPEND,
            start + Duration::from_secs(10)
        ));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(20)
        ));
    }

    #[test]
    fn unrelated_power_messages_are_ignored() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(!episode.on_power_message(WM_POWERBROADCAST, 0x000A, start));
        assert!(!episode.on_power_message(0x0010, PBT_APMRESUMEAUTOMATIC, start));
        // 未知恢复类消息同样不触发。
        assert!(!episode.on_power_message(WM_POWERBROADCAST, 0x0013, start));
    }

    #[test]
    fn long_gap_without_suspend_still_allows_next_wake() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, start));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            start + RESUME_EPISODE_LIMIT + Duration::from_secs(1)
        ));
    }
}
