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
use windows_sys::Win32::System::Power::{CallNtPowerInformation, LastWakeTime};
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
    last_notified: Option<Instant>,
    notified_wake_time: Option<u64>,
    pending: bool,
    suspend_observed: bool,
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
            last_notified: None,
            notified_wake_time: None,
            pending: false,
            suspend_observed: false,
            episode_limit,
        }
    }

    /// 返回是否应触发一次补发。
    fn on_power_message(
        &mut self,
        message: u32,
        wparam: usize,
        now: Instant,
        wake_time: Option<u64>,
    ) -> bool {
        if message != WM_POWERBROADCAST {
            return false;
        }
        match wparam {
            PBT_APMSUSPEND => {
                self.last_notified = None;
                self.notified_wake_time = None;
                self.pending = false;
                self.suspend_observed = true;
                return false;
            }
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {}
            _ => return false,
        }
        let follows_suspend =
            wparam == PBT_APMRESUMEAUTOMATIC && std::mem::take(&mut self.suspend_observed);
        if let Some(last) = self.last_notified {
            // Windows 的唤醒时间在漏收挂起消息时仍能区分同次唤醒与下一次短睡眠。
            let same_wake = match (self.notified_wake_time, wake_time) {
                (Some(previous), Some(current)) => previous == current,
                _ => {
                    follows_suspend
                        || wparam == PBT_APMRESUMESUSPEND
                        || now.saturating_duration_since(last) < self.episode_limit
                }
            };
            if same_wake {
                self.notified_wake_time = self.notified_wake_time.or(wake_time);
                return false;
            }
        }
        self.last_notified = Some(now);
        self.notified_wake_time = wake_time;
        self.pending = true;
        self.suspend_observed = false;
        true
    }

    fn take_resume(&mut self, gap_elapsed: bool, now: Instant, wake_time: Option<u64>) -> bool {
        if std::mem::take(&mut self.pending) {
            return true;
        }
        if gap_elapsed {
            self.last_notified = Some(now);
            self.notified_wake_time = wake_time;
        }
        gap_elapsed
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
        let wake_time = if matches!(wparam, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) {
            last_system_wake_time()
        } else {
            None
        };
        let notify = RESUME_EPISODE
            .get()
            .and_then(|episode| episode.lock().ok())
            .is_some_and(|mut episode| {
                episode.on_power_message(message, wparam, Instant::now(), wake_time)
            });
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

fn last_system_wake_time() -> Option<u64> {
    let mut time = 0_u64;
    let status = unsafe {
        CallNtPowerInformation(
            LastWakeTime,
            std::ptr::null(),
            0,
            std::ptr::from_mut(&mut time).cast(),
            std::mem::size_of::<u64>() as u32,
        )
    };
    (status >= 0 && time != 0).then_some(time)
}

/// 在同一个恢复状态内领取一次补发，优先领取已到达的系统消息。
pub fn take_resume(gap_elapsed: bool, now: Instant) -> bool {
    let wake_time = if gap_elapsed {
        last_system_wake_time()
    } else {
        None
    };
    RESUME_EPISODE
        .get()
        .and_then(|episode| episode.lock().ok())
        .map_or(gap_elapsed, |mut episode| {
            episode.take_resume(gap_elapsed, now, wake_time)
        })
}

/// 通道只负责唤醒调度线程，是否补发由恢复状态决定。
pub fn wait_for_resume(receiver: &Receiver<()>, timeout: Duration) {
    match receiver.recv_timeout(timeout) {
        Ok(()) => while receiver.try_recv().is_ok() {},
        Err(mpsc::RecvTimeoutError::Timeout) => {}
        Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(timeout),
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
    fn gap_resume_consumes_late_native_messages_for_the_same_wake() {
        for delay in [Duration::from_secs(1), Duration::from_secs(11 * 60)] {
            let mut episode = ResumeEpisode::default();
            let sleep = Instant::now();
            let wake = sleep + Duration::from_secs(95);
            assert!(!episode.on_power_message(WM_POWERBROADCAST, PBT_APMSUSPEND, sleep, None));
            assert!(episode.take_resume(true, wake, None));

            let late = wake + delay;
            assert!(!episode.on_power_message(
                WM_POWERBROADCAST,
                PBT_APMRESUMEAUTOMATIC,
                late,
                None
            ));
            assert!(!episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND, late, None));
            assert!(!episode.take_resume(false, late, None));

            let next_wake = late + Duration::from_secs(10);
            assert!(!episode.on_power_message(WM_POWERBROADCAST, PBT_APMSUSPEND, late, None));
            assert!(episode.on_power_message(
                WM_POWERBROADCAST,
                PBT_APMRESUMEAUTOMATIC,
                next_wake,
                None
            ));
            assert!(episode.take_resume(false, next_wake, None));
        }
    }

    #[test]
    fn pending_native_resume_also_satisfies_the_gap_fallback() {
        let mut episode = ResumeEpisode::default();
        let wake = Instant::now();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, wake, None));
        assert!(episode.take_resume(true, wake, None));
        assert!(!episode.take_resume(false, wake, None));
    }

    #[test]
    fn gap_without_suspend_preserves_the_next_independent_automatic_resume() {
        let mut episode = ResumeEpisode::default();
        let wake = Instant::now();
        assert!(episode.take_resume(true, wake, None));
        let next_wake = wake + RESUME_EPISODE_LIMIT + Duration::from_secs(1);
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            next_wake,
            None
        ));
        assert!(episode.take_resume(false, next_wake, None));
    }

    #[test]
    fn windows_wake_time_distinguishes_a_new_short_sleep_without_suspend_message() {
        for initial_suspend_received in [false, true] {
            let mut episode = ResumeEpisode::default();
            let first_wake = Instant::now();
            if initial_suspend_received {
                assert!(!episode.on_power_message(
                    WM_POWERBROADCAST,
                    PBT_APMSUSPEND,
                    first_wake,
                    None,
                ));
            }
            assert!(episode.take_resume(true, first_wake, Some(1001)));

            let next_wake = first_wake + Duration::from_secs(120);
            assert!(episode.on_power_message(
                WM_POWERBROADCAST,
                PBT_APMRESUMEAUTOMATIC,
                next_wake,
                Some(1002),
            ));
            assert!(episode.take_resume(false, next_wake, None));

            let late = next_wake + Duration::from_secs(11 * 60);
            assert!(!episode.on_power_message(
                WM_POWERBROADCAST,
                PBT_APMRESUMESUSPEND,
                late,
                Some(1002),
            ));
            assert!(!episode.take_resume(false, late, None));
        }
    }

    #[test]
    fn matching_windows_wake_time_deduplicates_a_late_automatic_message() {
        let mut episode = ResumeEpisode::default();
        let wake = Instant::now();
        assert!(episode.take_resume(true, wake, Some(1001)));
        let late = wake + Duration::from_secs(11 * 60);
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            late,
            Some(1001),
        ));
        assert!(!episode.take_resume(false, late, None));
    }

    #[test]
    fn automatic_resume_then_late_user_resume_notifies_only_once() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, start, None));
        // 键鼠输入后 3 秒到达的 PBT_APMRESUMESUSPEND 不得触发第二次补发。
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(3),
            None
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(30),
            None
        ));
        // 同次唤醒晚到 11 分钟以上的键鼠恢复消息也不得再次补发。
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(11 * 60),
            None
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(20 * 60),
            None
        ));
        // 新的挂起与自动恢复开启下一周期，仍只补发一次。
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMSUSPEND,
            start + Duration::from_secs(21 * 60),
            None
        ));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            start + Duration::from_secs(21 * 60 + 1),
            None
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(21 * 60 + 4),
            None
        ));
    }

    #[test]
    fn next_independent_wake_notifies_again_after_suspend() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, start, None));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(3),
            None
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMSUSPEND,
            start + Duration::from_secs(60),
            None
        ));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            start + Duration::from_secs(600),
            None
        ));
    }

    #[test]
    fn suspend_only_environments_still_notify_once_per_wake() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND, start, None));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(2),
            None
        ));
        assert!(!episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMSUSPEND,
            start + Duration::from_secs(10),
            None
        ));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMESUSPEND,
            start + Duration::from_secs(20),
            None
        ));
    }

    #[test]
    fn unrelated_power_messages_are_ignored() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(!episode.on_power_message(WM_POWERBROADCAST, 0x000A, start, None));
        assert!(!episode.on_power_message(0x0010, PBT_APMRESUMEAUTOMATIC, start, None));
        // 未知恢复类消息同样不触发。
        assert!(!episode.on_power_message(WM_POWERBROADCAST, 0x0013, start, None));
    }

    #[test]
    fn long_gap_without_suspend_still_allows_next_wake() {
        let start = Instant::now();
        let mut episode = ResumeEpisode::default();
        assert!(!episode.on_power_message(WM_POWERBROADCAST, PBT_APMSUSPEND, start, None));
        let wake = start + Duration::from_secs(10);
        assert!(episode.on_power_message(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND, wake, None));
        assert!(episode.take_resume(false, wake, None));
        assert!(episode.on_power_message(
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC,
            wake + RESUME_EPISODE_LIMIT + Duration::from_secs(1),
            None
        ));
    }
}
