//! Windows 系统集成：开机启动注册项与 Toast 快捷方式身份。
//!
//! 正式版与 Debug/测试构建使用**不同的注册表值名、安装归属值、快捷方式文件名和
//! AppUserModelID**，因此操作 Debug 实例不会覆盖正式配置；反过来也成立。
//!
//! - 开机启动的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 只保存实际启动
//!   命令（带引号的当前 EXE）。安装归属保存在本应用自己的
//!   `HKCU\Software\WorkManager` 值中，不占用 Run 键。
//! - 启动时只为“归属值等于当前安装 ID”的启动项修复路径（便携目录移动）；归属缺失且
//!   路径不明确时一律保留原值，不猜测、不覆盖。
//! - 旧版本的安装标记曾写在 Run 键中（`WorkManager.Install` /
//!   `WorkManager.Debug.Install`）。只有标记值与当前安装 ID 完全一致时才迁移或清理；
//!   无法确认归属的旧标记和启动项保持原样。
//! - Toast 开始菜单快捷方式同样按构建通道使用固定且不同的文件名；替换/关闭清理前先
//!   核对快捷方式的 AppUserModelID、安装 ID 和目标路径归属，遇到同名但不属于当前安装
//!   的文件时保留原文件并返回失败。

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

/// 当前用户开机启动注册表键。
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// 本应用的安装归属注册表键；不在 Run 键内。
const APP_KEY: &str = r"Software\WorkManager";

/// 当前构建通道的系统集成身份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemChannel {
    /// 正式 Release：沿用正式版的值名、快捷方式名与 AUMID。
    Formal,
    /// Debug/测试构建：独立值名、安装归属值、快捷方式名与 AUMID。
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

    /// 本安装归属值名称（保存在应用注册表键，不在 Run 键）。
    pub fn install_value_name(self) -> &'static str {
        match self {
            Self::Formal => "WorkManager.Install",
            Self::DebugTest => "WorkManager.Debug.Install",
        }
    }

    /// 旧版本误写在 Run 键中的安装标记值名称。
    pub fn legacy_run_marker_name(self) -> &'static str {
        self.install_value_name()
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

/// 注册表布局；测试可指向隔离的临时键，生产使用 HKCU 下的固定键。
struct RegistryLayout {
    run_key: String,
    app_key: String,
}

impl RegistryLayout {
    fn current() -> Self {
        Self {
            run_key: RUN_KEY.to_string(),
            app_key: APP_KEY.to_string(),
        }
    }

    #[cfg(test)]
    fn isolated(label: &str) -> Self {
        let suffix = format!("{}-{label}", std::process::id());
        Self {
            run_key: format!(r"Software\WorkManager-Test\Run-{suffix}"),
            app_key: format!(r"Software\WorkManager-Test\App-{suffix}"),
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
    autostart_status_with(
        &RegistryLayout::current(),
        SystemChannel::current(),
        install_id,
    )
}

fn autostart_status_with(
    layout: &RegistryLayout,
    channel: SystemChannel,
    install_id: &str,
) -> Result<AutostartStatus, String> {
    let owner = match open_key(&layout.app_key, KEY_QUERY_VALUE)? {
        Some(key) => {
            let owner = query_value(key, channel.install_value_name());
            unsafe {
                RegCloseKey(key);
            }
            owner?
        }
        None => None,
    };
    let Some(run_key) = open_key(&layout.run_key, KEY_QUERY_VALUE)? else {
        return Ok(AutostartStatus {
            enabled: false,
            command: None,
        });
    };
    let command = query_value(run_key, channel.run_value_name());
    let legacy = query_value(run_key, channel.legacy_run_marker_name());
    unsafe {
        RegCloseKey(run_key);
    }
    let command = command?;
    let legacy = legacy?;
    // 旧版本标记仍可确认归属（迁移由启动修复执行）；状态读取本身不写注册表。
    let owned = owner.as_deref() == Some(install_id) || legacy.as_deref() == Some(install_id);
    Ok(AutostartStatus {
        enabled: owned && command.is_some(),
        command: owned.then_some(command).flatten(),
    })
}

/// 开启或关闭当前安装的开机启动；不会覆盖其他安装的启动项。
pub fn set_autostart(
    enabled: bool,
    exe: &Path,
    install_id: &str,
) -> Result<AutostartStatus, String> {
    set_autostart_with(
        &RegistryLayout::current(),
        SystemChannel::current(),
        enabled,
        exe,
        install_id,
    )
}

fn set_autostart_with(
    layout: &RegistryLayout,
    channel: SystemChannel,
    enabled: bool,
    exe: &Path,
    install_id: &str,
) -> Result<AutostartStatus, String> {
    let app_key = create_key(&layout.app_key)?;
    let result = (|| -> Result<(), String> {
        let owner = query_value(app_key, channel.install_value_name())?;
        let run_key = create_key(&layout.run_key)?;
        let run_result = (|| -> Result<(), String> {
            let current_command = query_value(run_key, channel.run_value_name())?;
            let legacy = query_value(run_key, channel.legacy_run_marker_name())?;
            let expected = autostart_command(exe);
            if enabled {
                if let Some(owner) = owner.as_deref() {
                    if owner != install_id {
                        return Err(format!(
                            "{}的开机启动项属于另一个 WorkManager 安装，已保留原设置。",
                            channel.label()
                        ));
                    }
                } else if let Some(owner) = legacy.as_deref() {
                    if owner != install_id {
                        return Err(format!(
                            "{}的开机启动项来源不明，已保留原设置；请先在系统中删除该启动项。",
                            channel.label()
                        ));
                    }
                } else if let Some(command) = current_command.as_deref() {
                    // 无任何归属记录的历史值：只有明确指向当前 EXE 时才可接管。
                    if command != expected {
                        return Err(format!(
                            "{}的开机启动项来源不明，已保留原设置；请先在系统中删除该启动项。",
                            channel.label()
                        ));
                    }
                }
                write_value(run_key, channel.run_value_name(), &expected)?;
                write_value(app_key, channel.install_value_name(), install_id)?;
                // 旧版本标记只有在确认属于本安装时才迁移清理。
                if legacy.as_deref() == Some(install_id) {
                    delete_value(run_key, channel.legacy_run_marker_name())?;
                }
                Ok(())
            } else {
                let owned = owner.as_deref() == Some(install_id)
                    || (owner.is_none()
                        && (legacy.as_deref() == Some(install_id)
                            || current_command
                                .as_deref()
                                .is_some_and(|command| command == expected)));
                if !owned && (current_command.is_some() || legacy.is_some()) {
                    return Err(format!(
                        "{}的开机启动项不属于当前安装，已保留原设置。",
                        channel.label()
                    ));
                }
                delete_value(run_key, channel.run_value_name())?;
                if legacy.as_deref() == Some(install_id) {
                    delete_value(run_key, channel.legacy_run_marker_name())?;
                }
                Ok(())
            }
        })();
        unsafe {
            RegCloseKey(run_key);
        }
        run_result?;
        // 开启成功后必须保留本安装归属；只有关闭成功才移除归属。
        if !enabled && owner.as_deref() == Some(install_id) {
            delete_value(app_key, channel.install_value_name())?;
        }
        Ok(())
    })();
    unsafe {
        RegCloseKey(app_key);
    }
    result?;
    autostart_status_with(layout, channel, install_id)
}

/// 便携目录移动后修复启动路径：只处理归属与当前安装一致的启动项。
pub fn repair_autostart(exe: &Path, install_id: &str) -> Result<bool, String> {
    repair_autostart_with(
        &RegistryLayout::current(),
        SystemChannel::current(),
        exe,
        install_id,
    )
}

fn repair_autostart_with(
    layout: &RegistryLayout,
    channel: SystemChannel,
    exe: &Path,
    install_id: &str,
) -> Result<bool, String> {
    let Some(run_key) = open_key(&layout.run_key, KEY_QUERY_VALUE | KEY_SET_VALUE)? else {
        return Ok(false);
    };
    let result = (|| -> Result<bool, String> {
        let command = query_value(run_key, channel.run_value_name())?;
        let Some(command) = command else {
            return Ok(false);
        };
        let legacy = query_value(run_key, channel.legacy_run_marker_name())?;
        let expected = autostart_command(exe);

        let owner = match open_key(&layout.app_key, KEY_QUERY_VALUE | KEY_SET_VALUE)? {
            Some(app_key) => {
                let owner = query_value(app_key, channel.install_value_name());
                unsafe {
                    RegCloseKey(app_key);
                }
                owner?
            }
            None => None,
        };

        if let Some(owner) = owner.as_deref() {
            if owner != install_id {
                return Ok(false);
            }
            let mut changed = false;
            if command != expected {
                write_value(run_key, channel.run_value_name(), &expected)?;
                changed = true;
            }
            if legacy.as_deref() == Some(install_id) {
                delete_value(run_key, channel.legacy_run_marker_name())?;
            }
            return Ok(changed);
        }

        // 没有应用归属值：旧版本标记可确认归属时迁移；否则只在路径已指向当前 EXE 时
        // 补充归属值，绝不改写未知路径。
        if legacy.as_deref() == Some(install_id) {
            let mut changed = false;
            if command != expected {
                write_value(run_key, channel.run_value_name(), &expected)?;
                changed = true;
            }
            let app_key = create_key(&layout.app_key)?;
            let write_result = write_value(app_key, channel.install_value_name(), install_id);
            unsafe {
                RegCloseKey(app_key);
            }
            write_result?;
            delete_value(run_key, channel.legacy_run_marker_name())?;
            return Ok(changed);
        }
        if legacy.is_none() && command == expected {
            let app_key = create_key(&layout.app_key)?;
            let write_result = write_value(app_key, channel.install_value_name(), install_id);
            unsafe {
                RegCloseKey(app_key);
            }
            write_result?;
        }
        Ok(false)
    })();
    unsafe {
        RegCloseKey(run_key);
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

fn open_key(subkey: &str, access: u32) -> Result<Option<HKEY>, String> {
    let subkey = wide(subkey);
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key) };
    match status {
        ERROR_SUCCESS => Ok(Some(key)),
        ERROR_FILE_NOT_FOUND => Ok(None),
        _ => Err(registry_error("打开注册表键", status)),
    }
}

fn create_key(subkey: &str) -> Result<HKEY, String> {
    let subkey = wide(subkey);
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
        return Err(registry_error("创建注册表键", status));
    }
    Ok(key)
}

#[cfg(test)]
fn delete_key(subkey: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::RegDeleteKeyW;
    let subkey = wide(subkey);
    let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, subkey.as_ptr()) };
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(registry_error("删除注册表键", status))
    }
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
        return Err(registry_error("读取注册项", status));
    }
    if kind != REG_SZ || size == 0 {
        return Err("注册项类型不是字符串，已停止处理".to_string());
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
        return Err(registry_error("读取注册项内容", status));
    }
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    let command =
        String::from_utf16(&units).map_err(|_| "注册项不是有效 UTF-16 字符串".to_string())?;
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
        return Err(registry_error("写入注册项", status));
    }
    Ok(())
}

fn delete_value(key: HKEY, name: &str) -> Result<(), String> {
    let name = wide(name);
    let status = unsafe { RegDeleteValueW(key, name.as_ptr()) };
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(registry_error("删除注册项", status))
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
    use super::*;

    const INSTALL_A: &str = "11111111-1111-4111-8111-111111111111";
    const INSTALL_B: &str = "22222222-2222-4222-8222-222222222222";

    fn cleanup(layout: &RegistryLayout) {
        for key_path in [&layout.run_key, &layout.app_key] {
            if let Ok(Some(key)) = open_key(key_path, KEY_QUERY_VALUE | KEY_SET_VALUE) {
                for name in [
                    SystemChannel::Formal.run_value_name(),
                    SystemChannel::DebugTest.run_value_name(),
                    SystemChannel::Formal.install_value_name(),
                    SystemChannel::DebugTest.install_value_name(),
                ] {
                    let _ = delete_value(key, name);
                }
                unsafe {
                    RegCloseKey(key);
                }
            }
            let _ = delete_key(key_path);
        }
    }

    fn setup(label: &str) -> RegistryLayout {
        let layout = RegistryLayout::isolated(label);
        cleanup(&layout);
        layout
    }

    #[test]
    fn formal_and_debug_channels_do_not_share_system_identities() {
        let formal = SystemChannel::Formal;
        let debug = SystemChannel::DebugTest;
        for (formal_value, debug_value) in [
            (formal.run_value_name(), debug.run_value_name()),
            (formal.install_value_name(), debug.install_value_name()),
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

    #[test]
    fn run_key_contains_only_the_command_and_owner_lives_outside_it() {
        let layout = setup("owner-outside-run");
        let channel = SystemChannel::DebugTest;
        let exe = Path::new(r"D:\WorkManager\WorkManager.exe");
        let status = set_autostart_with(&layout, channel, true, exe, INSTALL_A).expect("开启");
        assert!(status.enabled);
        assert_eq!(
            status.command.as_deref(),
            Some(r#""D:\WorkManager\WorkManager.exe""#)
        );

        let run_key = open_key(&layout.run_key, KEY_QUERY_VALUE)
            .expect("打开 Run")
            .expect("存在");
        assert_eq!(
            query_value(run_key, channel.run_value_name()).expect("读命令"),
            Some(r#""D:\WorkManager\WorkManager.exe""#.to_string())
        );
        assert_eq!(
            query_value(run_key, channel.legacy_run_marker_name()).expect("旧标记"),
            None
        );
        unsafe {
            RegCloseKey(run_key);
        }

        let app_key = open_key(&layout.app_key, KEY_QUERY_VALUE)
            .expect("打开应用键")
            .expect("存在");
        assert_eq!(
            query_value(app_key, channel.install_value_name()).expect("读归属"),
            Some(INSTALL_A.to_string())
        );
        unsafe {
            RegCloseKey(app_key);
        }
        cleanup(&layout);
    }

    #[test]
    fn other_install_cannot_overwrite_or_disable_owned_autostart() {
        let layout = setup("other-install");
        let channel = SystemChannel::DebugTest;
        let exe = Path::new(r"D:\WorkManager\WorkManager.exe");
        set_autostart_with(&layout, channel, true, exe, INSTALL_A).expect("安装 A 开启");

        let error = set_autostart_with(&layout, channel, false, exe, INSTALL_B)
            .expect_err("安装 B 不得关闭 A 的启动项");
        assert!(error.contains("不属于当前安装"), "{error}");
        let status = autostart_status_with(&layout, channel, INSTALL_A).expect("A 状态");
        assert!(status.enabled);
        assert_eq!(
            status.command.as_deref(),
            Some(r#""D:\WorkManager\WorkManager.exe""#)
        );

        let error = set_autostart_with(
            &layout,
            channel,
            true,
            Path::new(r"D:\Copy\WorkManager.exe"),
            INSTALL_B,
        )
        .expect_err("安装 B 不得覆盖 A 的启动项");
        assert!(error.contains("另一个 WorkManager 安装"), "{error}");
        cleanup(&layout);
    }

    #[test]
    fn moved_portable_directory_repairs_owned_command_only() {
        let layout = setup("repair");
        let channel = SystemChannel::DebugTest;
        let old_exe = Path::new(r"D:\Old\WorkManager.exe");
        let new_exe = Path::new(r"D:\New\WorkManager.exe");
        set_autostart_with(&layout, channel, true, old_exe, INSTALL_A).expect("首次开启");

        assert!(repair_autostart_with(&layout, channel, new_exe, INSTALL_A).expect("修复"));
        let status = autostart_status_with(&layout, channel, INSTALL_A).expect("状态");
        assert_eq!(
            status.command.as_deref(),
            Some(r#""D:\New\WorkManager.exe""#)
        );

        // 其他安装不触发修复。
        assert!(
            !repair_autostart_with(
                &layout,
                channel,
                Path::new(r"D:\Other\WorkManager.exe"),
                INSTALL_B
            )
            .expect("其他安装")
        );
        let status = autostart_status_with(&layout, channel, INSTALL_A).expect("状态");
        assert_eq!(
            status.command.as_deref(),
            Some(r#""D:\New\WorkManager.exe""#)
        );
        cleanup(&layout);
    }

    #[test]
    fn repeated_enable_keeps_ownership_then_move_and_disable_only_this_install() {
        let layout = setup("repeat-enable");
        let channel = SystemChannel::DebugTest;
        let old_exe = Path::new(r"D:\Old\WorkManager.exe");
        let new_exe = Path::new(r"D:\New\WorkManager.exe");

        set_autostart_with(&layout, channel, true, old_exe, INSTALL_A).expect("首次开启");
        let status =
            set_autostart_with(&layout, channel, true, old_exe, INSTALL_A).expect("再次开启");
        assert!(status.enabled);
        assert_eq!(
            status.command.as_deref(),
            Some(r#""D:\Old\WorkManager.exe""#)
        );

        let app_key = open_key(&layout.app_key, KEY_QUERY_VALUE)
            .expect("打开应用键")
            .expect("存在");
        assert_eq!(
            query_value(app_key, channel.install_value_name()).expect("读归属"),
            Some(INSTALL_A.to_string())
        );
        unsafe {
            RegCloseKey(app_key);
        }
        let run_key = open_key(&layout.run_key, KEY_QUERY_VALUE)
            .expect("打开 Run")
            .expect("存在");
        assert_eq!(
            query_value(run_key, channel.run_value_name()).expect("读命令"),
            Some(r#""D:\Old\WorkManager.exe""#.to_string())
        );
        assert_eq!(
            query_value(run_key, channel.legacy_run_marker_name()).expect("旧标记"),
            None
        );
        unsafe {
            RegCloseKey(run_key);
        }

        // 正式通道哨兵：关闭 Debug 安装时不得删除。
        set_autostart_with(
            &layout,
            SystemChannel::Formal,
            true,
            Path::new(r"D:\Formal\WorkManager.exe"),
            INSTALL_B,
        )
        .expect("正式通道开启");

        // 便携目录移动：修复命令，保留归属。
        assert!(repair_autostart_with(&layout, channel, new_exe, INSTALL_A).expect("修复"));
        let repaired = autostart_status_with(&layout, channel, INSTALL_A).expect("状态");
        assert!(repaired.enabled);
        assert_eq!(
            repaired.command.as_deref(),
            Some(r#""D:\New\WorkManager.exe""#)
        );

        // 主动关闭：只移除本安装的命令与归属。
        let disabled =
            set_autostart_with(&layout, channel, false, new_exe, INSTALL_A).expect("关闭");
        assert!(!disabled.enabled);
        assert_eq!(disabled.command, None);
        let app_key = open_key(&layout.app_key, KEY_QUERY_VALUE)
            .expect("打开应用键")
            .expect("存在");
        assert_eq!(
            query_value(app_key, channel.install_value_name()).expect("读归属"),
            None
        );
        unsafe {
            RegCloseKey(app_key);
        }
        let run_key = open_key(&layout.run_key, KEY_QUERY_VALUE)
            .expect("打开 Run")
            .expect("存在");
        assert_eq!(
            query_value(run_key, channel.run_value_name()).expect("读命令"),
            None
        );
        unsafe {
            RegCloseKey(run_key);
        }

        let formal =
            autostart_status_with(&layout, SystemChannel::Formal, INSTALL_B).expect("正式状态");
        assert!(formal.enabled);
        assert_eq!(
            formal.command.as_deref(),
            Some(r#""D:\Formal\WorkManager.exe""#)
        );
        cleanup(&layout);
    }

    #[test]
    fn legacy_marker_is_migrated_only_when_it_matches_this_install() {
        let layout = setup("legacy-migrate");
        let channel = SystemChannel::DebugTest;
        let exe = Path::new(r"D:\WorkManager\WorkManager.exe");
        let run_key = create_key(&layout.run_key).expect("创建 Run");
        write_value(
            run_key,
            channel.run_value_name(),
            r#""D:\Old\WorkManager.exe""#,
        )
        .expect("写旧命令");
        write_value(run_key, channel.legacy_run_marker_name(), INSTALL_A).expect("写旧标记");
        unsafe {
            RegCloseKey(run_key);
        }

        assert!(repair_autostart_with(&layout, channel, exe, INSTALL_A).expect("迁移并修复"));
        let run_key = open_key(&layout.run_key, KEY_QUERY_VALUE)
            .expect("打开 Run")
            .expect("存在");
        assert_eq!(
            query_value(run_key, channel.legacy_run_marker_name()).expect("旧标记"),
            None
        );
        assert_eq!(
            query_value(run_key, channel.run_value_name()).expect("命令"),
            Some(r#""D:\WorkManager\WorkManager.exe""#.to_string())
        );
        unsafe {
            RegCloseKey(run_key);
        }
        cleanup(&layout);
    }

    #[test]
    fn unknown_legacy_marker_and_command_are_left_untouched() {
        let layout = setup("legacy-unknown");
        let channel = SystemChannel::DebugTest;
        let run_key = create_key(&layout.run_key).expect("创建 Run");
        write_value(run_key, channel.run_value_name(), r#""C:\Fake\Other.exe""#).expect("写命令");
        write_value(run_key, channel.legacy_run_marker_name(), INSTALL_B).expect("写旧标记");
        unsafe {
            RegCloseKey(run_key);
        }

        assert!(
            !repair_autostart_with(
                &layout,
                channel,
                Path::new(r"D:\WorkManager\WorkManager.exe"),
                INSTALL_A
            )
            .expect("不得修复未知归属")
        );
        let status = autostart_status_with(&layout, channel, INSTALL_A).expect("状态");
        assert!(!status.enabled);

        let run_key = open_key(&layout.run_key, KEY_QUERY_VALUE)
            .expect("打开 Run")
            .expect("存在");
        assert_eq!(
            query_value(run_key, channel.run_value_name()).expect("命令"),
            Some(r#""C:\Fake\Other.exe""#.to_string())
        );
        assert_eq!(
            query_value(run_key, channel.legacy_run_marker_name()).expect("旧标记"),
            Some(INSTALL_B.to_string())
        );
        unsafe {
            RegCloseKey(run_key);
        }
        cleanup(&layout);
    }
}
