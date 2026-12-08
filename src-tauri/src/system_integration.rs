//! Windows 系统集成：开机启动注册项与 Toast 快捷方式身份。
//!
//! 正式版与 Debug/测试构建使用**不同的注册表值名、安装标记、快捷方式文件名和
//! AppUserModelID**，因此操作 Debug 实例不会覆盖正式配置；反过来也成立。
//!
//! - 开机启动写入当前用户 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 中
//!   本构建通道的值，命令仅为带引号的当前 EXE；同时写入本安装的稳定安装 ID 标记。
//!   启动时只为“标记与当前安装一致”的启动项修复路径（便携目录移动）；标记缺失或属于
//!   其他安装时一律保留原值，不猜测、不覆盖。
//! - Toast 开始菜单快捷方式同样按构建通道使用固定且不同的文件名；替换/关闭清理前先
//!   核对快捷方式的 AppUserModelID 归属，遇到同名但非本通道管理的文件时保留原文件并
//!   返回失败。

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

/// 当前用户开机启动注册表键。
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// 当前构建通道的系统集成身份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemChannel {
    /// 正式 Release：沿用正式版的值名、快捷方式名与 AUMID。
    Formal,
    /// Debug/测试构建：独立值名、安装标记、快捷方式名与 AUMID。
    DebugTest,
}

impl SystemChannel {
    /// 当前进程所属通道；Debug 构建只会以隔离测试模式运行。
    pub fn current() -> Self {
        if cfg!(debug_assertions) {
            Self::DebugTest
        } else {
            Self::Formal
        }
    }

    /// 开机启动值名称。
    pub fn run_value_name(self) -> &'static str {
        match self {
            Self::Formal => "WorkManager",
            Self::DebugTest => "WorkManager.Debug",
        }
    }

    /// 本安装授权的标记值名称。
    pub fn run_marker_name(self) -> &'static str {
        match self {
            Self::Formal => "WorkManager.Install",
            Self::DebugTest => "WorkManager.Debug.Install",
        }
    }

    /// Toast 开始菜单快捷方式文件名。
    pub fn toast_shortcut_name(self) -> &'static str {
        match self {
            Self::Formal => "WorkManager.lnk",
            Self::DebugTest => "WorkManager.Debug.lnk",
        }
    }

    /// Toast 使用的 AppUserModelID；与开始菜单快捷方式保持一致。
    pub fn toast_app_id(self) -> &'static str {
        match self {
            Self::Formal => "WorkManager.Portable",
            Self::DebugTest => "WorkManager.Portable.Debug",
        }
    }

    /// 用户可读的通道名称，用于错误消息。
    pub fn label(self) -> &'static str {
        match self {
            Self::Formal => "正式版",
            Self::DebugTest => "Debug/测试实例",
        }
    }
}

/// 开机启动状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartStatus {
    /// 仅当启动项存在且属于当前安装时为 `true`。
    pub enabled: bool,
    /// 仅返回本安装的命令；其他安装或未知归属时返回 `None`。
    pub command: Option<String>,
}

/// 当前 EXE 对应的开机启动命令（带引号，不附加参数）。
pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// 读取本安装的开机启动状态；值不存在或属于其他安装时表示未启用。
pub fn autostart_status(install_id: &str) -> Result<AutostartStatus, String> {
    autostart_status_with(SystemChannel::current(), install_id)
}

fn autostart_status_with(
    channel: SystemChannel,
    install_id: &str,
) -> Result<AutostartStatus, String> {
    let Some(key) = open_run_key(KEY_QUERY_VALUE)? else {
        return Ok(AutostartStatus {
            enabled: false,
            command: None,
        });
    };
    let command = query_value(key, channel.run_value_name());
    let marker = query_value(key, channel.run_marker_name());
    unsafe {
        RegCloseKey(key);
    }
    let command = command?;
    let marker = marker?;
    let Some(command) = command else {
        return Ok(AutostartStatus {
            enabled: false,
            command: None,
        });
    };
    let owned = marker.as_deref() == Some(install_id);
    Ok(AutostartStatus {
        enabled: owned,
        command: owned.then_some(command),
    })
}

/// 开启或关闭当前安装的开机启动；不会覆盖其他安装的启动项。
pub fn set_autostart(
    enabled: bool,
    exe: &Path,
    install_id: &str,
) -> Result<AutostartStatus, String> {
    set_autostart_with(SystemChannel::current(), enabled, exe, install_id)
}

fn set_autostart_with(
    channel: SystemChannel,
    enabled: bool,
    exe: &Path,
    install_id: &str,
) -> Result<AutostartStatus, String> {
    let key = create_run_key()?;
    let result = (|| -> Result<(), String> {
        let current_command = query_value(key, channel.run_value_name())?;
        let marker = query_value(key, channel.run_marker_name())?;
        if enabled {
            if let Some(owner) = marker.as_deref() {
                if owner != install_id {
                    return Err(format!(
                        "{}的开机启动项属于另一个 WorkManager 安装，已保留原设置。",
                        channel.label()
                    ));
                }
            } else if let Some(command) = current_command.as_deref() {
                // 无标记的历史值：只有明确指向当前 EXE 时才可接管，未知路径不覆盖。
                if command != autostart_command(exe) {
                    return Err(format!(
                        "{}的开机启动项来源不明，已保留原设置；请先在系统中删除该启动项。",
                        channel.label()
                    ));
                }
            }
            write_value(key, channel.run_value_name(), &autostart_command(exe))?;
            write_value(key, channel.run_marker_name(), install_id)?;
        } else {
            let owned = marker.as_deref() == Some(install_id)
                || (marker.is_none()
                    && current_command
                        .as_deref()
                        .is_some_and(|command| command == autostart_command(exe)));
            if !owned && (current_command.is_some() || marker.is_some()) {
                return Err(format!(
                    "{}的开机启动项不属于当前安装，已保留原设置。",
                    channel.label()
                ));
            }
            delete_value(key, channel.run_value_name())?;
            delete_value(key, channel.run_marker_name())?;
        }
        Ok(())
    })();
    unsafe {
        RegCloseKey(key);
    }
    result?;
    autostart_status_with(channel, install_id)
}

/// 便携目录移动后修复启动路径：只处理标记与当前安装一致的启动项。
pub fn repair_autostart(exe: &Path, install_id: &str) -> Result<bool, String> {
    repair_autostart_with(SystemChannel::current(), exe, install_id)
}

fn repair_autostart_with(
    channel: SystemChannel,
    exe: &Path,
    install_id: &str,
) -> Result<bool, String> {
    let Some(key) = open_run_key(KEY_QUERY_VALUE | KEY_SET_VALUE)? else {
        return Ok(false);
    };
    let result = (|| -> Result<bool, String> {
        let command = query_value(key, channel.run_value_name())?;
        let marker = query_value(key, channel.run_marker_name())?;
        let Some(command) = command else {
            return Ok(false);
        };
        let expected = autostart_command(exe);
        match marker.as_deref() {
            Some(owner) if owner == install_id => {
                if command == expected {
                    return Ok(false);
                }
                // 只有本安装已授权的启动项才跟随便携目录移动修复路径。
                write_value(key, channel.run_value_name(), &expected)?;
                Ok(true)
            }
            Some(_) => Ok(false),
            None => {
                // 历史值没有安装标记：只有已经指向当前 EXE 时才补写标记，绝不改写未知路径。
                if command == expected {
                    write_value(key, channel.run_marker_name(), install_id)?;
                }
                Ok(false)
            }
        }
    })();
    unsafe {
        RegCloseKey(key);
    }
    result
}

/// 当前通道的 Toast 开始菜单快捷方式路径。
pub fn toast_shortcut_path() -> Result<PathBuf, String> {
    toast_shortcut_path_for(SystemChannel::current())
}

/// 指定通道的 Toast 快捷方式路径（测试与诊断使用）。
pub fn toast_shortcut_path_for(channel: SystemChannel) -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| "无法读取 APPDATA，不能确定开始菜单快捷方式路径".to_string())?;
    Ok(PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(channel.toast_shortcut_name()))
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

fn query_value(key: HKEY, name: &str) -> Result<Option<String>, String> {
    let name = wide(name);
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

fn write_value(key: HKEY, name: &str, value: &str) -> Result<(), String> {
    let name = wide(name);
    let data = wide(value);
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

fn delete_value(key: HKEY, name: &str) -> Result<(), String> {
    let name = wide(name);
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

#[cfg(test)]
mod tests {
    use super::SystemChannel;

    #[test]
    fn formal_and_debug_channels_do_not_share_system_identities() {
        let formal = SystemChannel::Formal;
        let debug = SystemChannel::DebugTest;
        for (formal_value, debug_value) in [
            (formal.run_value_name(), debug.run_value_name()),
            (formal.run_marker_name(), debug.run_marker_name()),
            (formal.toast_shortcut_name(), debug.toast_shortcut_name()),
            (formal.toast_app_id(), debug.toast_app_id()),
        ] {
            assert_ne!(formal_value, debug_value);
        }
        assert_eq!(formal.run_value_name(), "WorkManager");
        assert_eq!(debug.run_value_name(), "WorkManager.Debug");
        assert_eq!(formal.toast_shortcut_name(), "WorkManager.lnk");
        assert_eq!(debug.toast_shortcut_name(), "WorkManager.Debug.lnk");
    }
}
