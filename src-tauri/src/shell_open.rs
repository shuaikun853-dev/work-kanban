//! 用系统默认程序打开原始附件文件（M5-01）。
//!
//! 只调用 Windows `ShellExecuteW("open")`；不读取文件内容、不改写文件、不经过命令解释器。

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

/// 用系统默认程序打开路径；失败时返回面向用户的错误说明。
pub fn open_with_default_program(path: &str) -> Result<(), String> {
    let operation = HSTRING::from("open");
    let file = HSTRING::from(path);
    // SAFETY: 两个字符串在调用期间保持有效；不传参数、目录或自定义窗口。
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW 返回值大于 32 才表示成功。
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "无法用系统默认程序打开该文件（ShellExecute 返回 {}）",
            result.0 as isize
        ))
    }
}
