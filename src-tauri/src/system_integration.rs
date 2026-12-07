//! Windows 系统集成：开机启动注册项与 Toast 授权状态。
//!
//! - 开机启动写入当前用户 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的
//!   `WorkManager` 值，数据仅为带引号的当前 EXE 路径，不传任何业务参数；关闭时删除该值。
//!   启动时若值存在但与当前 EXE 不一致（便携目录移动），自动修复为当前路径。
//! - Toast 开始菜单快捷方式路径固定、只由用户明确授权后创建；清理时只删除该文件。

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

/// 当前用户开机启动注册表键。
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// 开机启动值名称。
const RUN_VALUE: &str = "WorkManager";
/// Toast 使用的 AppUserModelID；与开始菜单快捷方式保持一致。
pub const TOAST_APP_ID: &str = "WorkManager.Portable";
/// Toast 创建的开始菜单快捷方式文件名。
pub const TOAST_SHORTCUT_NAME: &str = "WorkManager.lnk";

/// 开机启动状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartStatus {
    pub enabled: bool,
    pub command: Option<String>,
}

/// 当前 EXE 对应的开机启动命令（带引号，不附加参数）。
pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// 读取开机启动状态；值不存在表示未启用。
pub fn autostart_status() -> Result<AutostartStatus, String> {
    let Some(key) = open_run_key(KEY_QUERY_VALUE)? else {
        return Ok(AutostartStatus {
            enabled: false,
            command: None,
        });
    };
    let value = query_run_value(key);
    unsafe {
        RegCloseKey(key);
    }
    let command = value?;
    Ok(AutostartStatus {
        enabled: command.is_some(),
        command,
    })
}

/// 开启或关闭当前用户开机启动。
pub fn set_autostart(enabled: bool, exe: &Path) -> Result<AutostartStatus, String> {
    let key = create_run_key()?;
    let result = if enabled {
        let command = autostart_command(exe);
        write_run_value(key, &command)
    } else {
        delete_run_value(key)
    };
    unsafe {
        RegCloseKey(key);
    }
    result?;
    autostart_status()
}

/// 便携目录移动后修复启动路径：值存在且与当前 EXE 不一致时重写。
pub fn repair_autostart(exe: &Path) -> Result<bool, String> {
    let status = autostart_status()?;
    if !status.enabled {
        return Ok(false);
    }
    let expected = autostart_command(exe);
    if status.command.as_deref() == Some(expected.as_str()) {
        return Ok(false);
    }
    set_autostart(true, exe)?;
    Ok(true)
}

/// Toast 授权后创建的开始菜单快捷方式路径。
pub fn toast_shortcut_path() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| "无法读取 APPDATA，不能确定开始菜单快捷方式路径".to_string())?;
    Ok(PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(TOAST_SHORTCUT_NAME))
}

fn open_run_key(access: u32) -> Result<Option<HKEY>, String> {
    let subkey = wide(RUN_KEY);
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key) };
    match status {
        ERROR_SUCCESS => Ok(Some(key)),
        ERROR_FILE_NOT_FOUND => Ok(None),
        _ => Err(registry_error("打开开机启动注册表键", status)),
    }
}

fn create_run_key() -> Result<HKEY, String> {
    let subkey = wide(RUN_KEY);
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(registry_error("创建开机启动注册表键", status));
    }
    Ok(key)
}

fn query_run_value(key: HKEY) -> Result<Option<String>, String> {
    let name = wide(RUN_VALUE);
    let mut kind = REG_SZ;
    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(registry_error("读取开机启动注册项", status));
    }
    if kind != REG_SZ || size == 0 {
        return Err("开机启动注册项类型不是字符串，已停止处理".to_string());
    }

    let mut buffer = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            buffer.as_mut_ptr(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(registry_error("读取开机启动注册项内容", status));
    }
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    let command = String::from_utf16(&units)
        .map_err(|_| "开机启动注册项不是有效 UTF-16 字符串".to_string())?;
    Ok(Some(command))
}

fn write_run_value(key: HKEY, command: &str) -> Result<(), String> {
    let name = wide(RUN_VALUE);
    let data = wide(command);
    let bytes = (data.len() * std::mem::size_of::<u16>()) as u32;
    let status = unsafe {
        RegSetValueExW(
            key,
            name.as_ptr(),
            0,
            REG_SZ,
            data.as_ptr().cast::<u8>(),
            bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(registry_error("写入开机启动注册项", status));
    }
    Ok(())
}

fn delete_run_value(key: HKEY) -> Result<(), String> {
    let name = wide(RUN_VALUE);
    let status = unsafe { RegDeleteValueW(key, name.as_ptr()) };
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(registry_error("删除开机启动注册项", status))
    }
}

fn registry_error(context: &str, status: u32) -> String {
    format!(
        "{context}失败（Windows 错误码 {status}）：{}",
        std::io::Error::from_raw_os_error(status as i32)
    )
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
