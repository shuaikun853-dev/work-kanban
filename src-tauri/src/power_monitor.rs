//! Windows 睡眠恢复信号监听。
//!
//! 用消息窗口接收 `WM_POWERBROADCAST` 的 `PBT_APMRESUMESUSPEND` /
//! `PBT_APMRESUMEAUTOMATIC`，通知提醒调度器立即补发一次。该信号覆盖不足 90 秒的
//! 短睡眠；保留调度器原有的 90 秒间隔兜底，避免个别环境收不到系统通知时漏发。
//!
//! 窗口是不显示的隐藏工具窗口（无 `WS_VISIBLE`，`WS_EX_TOOLWINDOW`），不接收用户输入；
//! 线程随进程退出结束。

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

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
/// 从挂起恢复（powrprof.h）。
const PBT_APMRESUMESUSPEND: usize = 0x0007;
/// 系统自动从睡眠恢复（powrprof.h）。
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
/// `WS_EX_TOOLWINDOW`：隐藏工具窗口，不出现在任务栏/Alt+Tab（winuser.h）。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// 内部窗口类名。
pub const POWER_WINDOW_CLASS: &str = "WorkManagerPowerMonitor";

/// 当前进程的恢复通知发送端；只允许一个监听线程。
static RESUME_NOTIFY: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();

/// 启动恢复信号监听；`sender` 收到消息表示发生了一次系统恢复。
pub fn start(sender: Sender<()>) -> Result<(), String> {
    let slot = RESUME_NOTIFY.get_or_init(|| Mutex::new(None));
    {
        let mut guard = slot
            .lock()
            .map_err(|_| "恢复信号监听状态已损坏".to_string())?;
        *guard = Some(sender);
    }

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

/// 是否是需要补发的恢复消息（供单元测试与消息处理共用）。
pub fn is_resume_message(message: u32, wparam: usize) -> bool {
    message == WM_POWERBROADCAST
        && (wparam == PBT_APMRESUMESUSPEND || wparam == PBT_APMRESUMEAUTOMATIC)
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
    if is_resume_message(message, wparam) {
        notify_resume();
        return 1;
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
            // 同一次恢复通常会连续送达 SUSPEND + AUTOMATIC；短暂合并为一个信号。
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
    use super::is_resume_message;

    #[test]
    fn only_resume_power_broadcasts_are_accepted() {
        assert!(is_resume_message(0x0218, 0x0007));
        assert!(is_resume_message(0x0218, 0x0012));
        assert!(!is_resume_message(0x0218, 0x0004)); // PBT_APMSUSPEND
        assert!(!is_resume_message(0x0218, 0x000A)); // PBT_APMPOWERSTATUSCHANGE
        assert!(!is_resume_message(0x0010, 0x0007)); // WM_CLOSE
    }
}
