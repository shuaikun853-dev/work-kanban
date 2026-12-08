//! Windows Toast 通知与开始菜单快捷方式。
//!
//! 便携版默认使用应用内提醒 + 托盘提示，不创建任何系统级入口（DEC-024）。
//! 只有用户在设置页明确阅读快捷方式路径与用途并确认后，才创建本构建通道专用的开始菜单
//! 快捷方式并启用 Toast；关闭时删除该快捷方式。
//!
//! 正式版与 Debug/测试实例使用不同的快捷方式文件名与 AppUserModelID。替换、关闭清理和
//! 失败回滚前都读取现有 `.lnk` 的 AppUserModelID 核对归属：同名但不是本通道创建的文件
//! 会保留原样并返回错误，不会被删除或覆盖。
//!
//! 通知内容固定为通用提示，不包含工作标题、项目或客户信息。

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0, PropVariantClear,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemAlloc, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

use crate::system_integration::{SystemChannel, toast_shortcut_path};

/// `CLSID_ShellLink`：`{00021401-0000-0000-C000-000000000046}`（windows crate 不导出该 CLSID）。
const CLSID_SHELL_LINK: GUID = GUID {
    data1: 0x0002_1401,
    data2: 0,
    data3: 0,
    data4: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};

/// `PKEY_AppUserModel_ID`（propkey.h）：`{9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5`。
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID {
        data1: 0x9f4c2855,
        data2: 0x9f79,
        data3: 0x4b39,
        data4: [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3],
    },
    pid: 5,
};

/// 创建/更新本通道的开始菜单快捷方式，返回快捷方式路径。
pub fn ensure_shortcut() -> Result<PathBuf, String> {
    let path = toast_shortcut_path()?;
    ensure_shortcut_at(&path)?;
    Ok(path)
}

fn ensure_shortcut_at(path: &Path) -> Result<(), String> {
    let path = path.to_path_buf();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("创建开始菜单目录失败：{error}"))?;
    }
    run_shortcut_job(move || replace_owned_shortcut(&path))
}

/// 在 STA 线程内核对归属并原子替换快捷方式；旧文件只在成功生成新文件后替换。
fn replace_owned_shortcut(path: &Path) -> Result<(), String> {
    let channel = SystemChannel::current();
    if path.exists() {
        let owned = shortcut_belongs_to_channel(path, channel).map_err(|error| {
            format!(
                "{} 已存在同名快捷方式，但无法确认它由当前实例创建（{error}）；已保留原文件。",
                path.display()
            )
        })?;
        if !owned {
            return Err(format!(
                "{} 已存在同名快捷方式，但它不是当前 WorkManager 实例创建的；已保留原文件。",
                path.display()
            ));
        }
    }
    let temporary = temporary_shortcut_path(path);
    let created = create_shortcut(&temporary);
    if let Err(error) = created {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    if !temporary.exists() {
        return Err("快捷方式写入后未找到文件".to_string());
    }
    if let Err(error) = replace_file(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("保存开始菜单快捷方式失败，原文件已保留：{error}"));
    }
    Ok(())
}

/// 删除本通道的开始菜单快捷方式；同名但非本通道创建的文件保留并返回错误。
pub fn remove_shortcut() -> Result<bool, String> {
    let path = toast_shortcut_path()?;
    remove_shortcut_at(&path)
}

fn remove_shortcut_at(path: &Path) -> Result<bool, String> {
    let path = path.to_path_buf();
    if !path.exists() {
        return Ok(false);
    }
    run_shortcut_job(move || {
        let owned =
            shortcut_belongs_to_channel(&path, SystemChannel::current()).map_err(|error| {
                format!(
                    "{} 已存在同名快捷方式，但无法确认它由当前实例创建（{error}）；已保留原文件。",
                    path.display()
                )
            })?;
        if !owned {
            return Err(format!(
                "{} 不是当前 WorkManager 实例创建的快捷方式，已保留原文件。",
                path.display()
            ));
        }
        std::fs::remove_file(&path)
            .map_err(|error| format!("删除开始菜单快捷方式失败：{error}"))?;
        Ok(true)
    })
}

/// 快捷方式当前是否存在（发送 Toast 前的轻量检查）。
pub fn shortcut_present() -> bool {
    toast_shortcut_path()
        .map(|path| path.exists())
        .unwrap_or(false)
}

/// 发送一条通用 Toast。调用方必须先获得用户授权（快捷方式已创建）。
pub fn send_generic(body: &str) -> Result<(), String> {
    initialize_winrt();
    let channel = SystemChannel::current();
    let xml_text = format!(
        "<toast><visual><binding template=\"ToastGeneric\">\
         <text>WorkManager</text><text>{}</text></binding></visual></toast>",
        escape_xml(body)
    );
    let xml = XmlDocument::new().map_err(|error| format!("创建通知 XML 失败：{error}"))?;
    xml.LoadXml(&HSTRING::from(xml_text))
        .map_err(|error| format!("载入通知 XML 失败：{error}"))?;
    let notification = ToastNotification::CreateToastNotification(&xml)
        .map_err(|error| format!("创建 Toast 失败：{error}"))?;
    let notifier =
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(channel.toast_app_id()))
            .map_err(|error| format!("创建 Toast 通知器失败：{error}"))?;
    notifier
        .Show(&notification)
        .map_err(|error| format!("显示 Toast 失败：{error}"))
}

/// 在独立 STA 线程中执行快捷方式操作：ShellLink 的属性提交在部分环境会阻塞消息循环，
/// 独立线程 + 超时避免阻塞命令线程。
fn run_shortcut_job<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let result = job();
        let _ = sender.send(result);
        unsafe {
            CoUninitialize();
        }
    });
    match receiver.recv_timeout(Duration::from_secs(10)) {
        Ok(result) => result,
        Err(_) => Err("操作开始菜单快捷方式超时".to_string()),
    }
}

/// 读取现有 `.lnk` 的 AppUserModelID，确认它由本构建通道创建。
fn shortcut_belongs_to_channel(path: &Path, channel: SystemChannel) -> Result<bool, String> {
    let path_text = HSTRING::from(path.to_string_lossy().as_ref());
    unsafe {
        // 该函数既在快捷方式 STA 工作线程内调用，也被单元测试直接调用；
        // 重复初始化只增加引用计数，函数结束统一配平。
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let result = (|| -> Result<bool, String> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| format!("读取快捷方式对象失败：{error}"))?;
            let file: IPersistFile = link
                .cast()
                .map_err(|error| format!("读取快捷方式保存接口失败：{error}"))?;
            file.Load(PCWSTR(path_text.as_ptr()), STGM_READ)
                .map_err(|error| format!("读取快捷方式文件失败：{error}"))?;
            let store: IPropertyStore = link
                .cast()
                .map_err(|error| format!("读取快捷方式属性失败：{error}"))?;
            let mut variant = match store.GetValue(&PKEY_APP_USER_MODEL_ID) {
                Ok(value) => value,
                Err(error) => {
                    return Err(format!("读取快捷方式 AppUserModelID 失败：{error}"));
                }
            };
            let app_id = propvariant_to_string(&variant);
            let _ = PropVariantClear(&mut variant);
            Ok(app_id.as_deref() == Some(channel.toast_app_id()))
        }
    })();
    unsafe {
        CoUninitialize();
    }
    result
}

fn propvariant_to_string(value: &PROPVARIANT) -> Option<String> {
    let inner: &PROPVARIANT_0_0 = unsafe { &value.Anonymous.Anonymous };
    if inner.vt != VT_LPWSTR {
        return None;
    }
    let raw: PWSTR = unsafe { inner.Anonymous.pwszVal };
    if raw.is_null() {
        return None;
    }
    // 与 shell 属性存储一致：VT_LPWSTR 以 NUL 结尾，复制出来后再由调用方释放 PROPVARIANT。
    Some(unsafe { raw.to_string().ok()? })
}

fn temporary_shortcut_path(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "WorkManager.lnk".to_string());
    path.with_file_name(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ))
}

/// 用新快捷方式原子替换旧文件；失败时旧文件保持不变。
fn replace_file(source: &Path, target: &Path) -> Result<(), String> {
    let source = wide(source);
    let target = wide(target);
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            target.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

fn create_shortcut(path: &Path) -> Result<(), String> {
    let channel = SystemChannel::current();
    let exe = std::env::current_exe().map_err(|error| format!("读取当前 EXE 路径失败：{error}"))?;
    let working_dir = exe
        .parent()
        .ok_or_else(|| "当前 EXE 没有父目录".to_string())?;
    let exe_text = HSTRING::from(exe.to_string_lossy().as_ref());
    let working_text = HSTRING::from(working_dir.to_string_lossy().as_ref());
    let path_text = HSTRING::from(path.to_string_lossy().as_ref());

    unsafe {
        let link: IShellLinkW = CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("创建快捷方式对象失败：{error}"))?;

        link.SetPath(PCWSTR(exe_text.as_ptr()))
            .map_err(|error| format!("设置快捷方式目标失败：{error}"))?;
        link.SetWorkingDirectory(PCWSTR(working_text.as_ptr()))
            .map_err(|error| format!("设置快捷方式工作目录失败：{error}"))?;
        link.SetDescription(&HSTRING::from("WorkManager 复盘提醒"))
            .map_err(|error| format!("设置快捷方式说明失败：{error}"))?;
        link.SetIconLocation(PCWSTR(exe_text.as_ptr()), 0)
            .map_err(|error| format!("设置快捷方式图标失败：{error}"))?;

        let mut variant = propvariant_string(channel.toast_app_id())?;
        let store: IPropertyStore = link
            .cast()
            .map_err(|error| format!("获取快捷方式属性存储失败：{error}"))?;

        let set_result = store
            .SetValue(&PKEY_APP_USER_MODEL_ID, &variant)
            .map_err(|error| format!("写入 AppUserModelID 失败：{error}"));
        // PROPVARIANT 由 SetValue 复制；调用方必须释放自己持有的 CoTaskMem 字符串。
        let _ = PropVariantClear(&mut variant);
        set_result?;

        store
            .Commit()
            .map_err(|error| format!("提交快捷方式属性失败：{error}"))?;

        let file: IPersistFile = link
            .cast()
            .map_err(|error| format!("获取快捷方式保存接口失败：{error}"))?;

        file.Save(PCWSTR(path_text.as_ptr()), true)
            .map_err(|error| format!("保存快捷方式失败：{error}"))?;
    }

    Ok(())
}

/// 构造 `VT_LPWSTR` PROPVARIANT：字符串必须用 `CoTaskMemAlloc` 分配，
/// 由调用方在 `IPropertyStore::SetValue` 之后用 `PropVariantClear` 释放。
fn propvariant_string(value: &str) -> Result<PROPVARIANT, String> {
    let units: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = units
        .len()
        .checked_mul(std::mem::size_of::<u16>())
        .ok_or_else(|| "AppUserModelID 过长".to_string())?;
    let raw = unsafe { CoTaskMemAlloc(bytes) } as *mut u16;
    if raw.is_null() {
        return Err("分配 AppUserModelID 内存失败".to_string());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(units.as_ptr(), raw, units.len());
    }
    let mut variant = PROPVARIANT::default();
    let mut inner = PROPVARIANT_0_0::default();
    inner.vt = VT_LPWSTR;
    inner.Anonymous = PROPVARIANT_0_0_0 {
        pwszVal: PWSTR(raw),
    };
    variant.Anonymous = PROPVARIANT_0 {
        Anonymous: std::mem::ManuallyDrop::new(inner),
    };
    Ok(variant)
}

fn initialize_winrt() {
    // 线程池线程可能已初始化 COM；失败（如 RPC_E_CHANGED_MODE）不阻止后续调用，
    // WinRT 激活会在已初始化的线程上继续工作。
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn wide(value: &Path) -> Vec<u16> {
    value
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_directory(label: &str) -> PathBuf {
        let path = PathBuf::from(format!(
            r"D:\WorkManager-test-data\src-tauri-toast-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("创建隔离测试目录");
        path
    }

    fn shortcut_path(directory: &Path) -> PathBuf {
        directory.join(SystemChannel::current().toast_shortcut_name())
    }

    #[test]
    fn owned_shortcut_can_be_replaced_and_removed() {
        let directory = test_directory("roundtrip");
        let path = shortcut_path(&directory);
        ensure_shortcut_at(&path).expect("创建本实例快捷方式");
        assert!(path.exists());
        assert!(shortcut_belongs_to_channel(&path, SystemChannel::current()).expect("读取归属"));

        ensure_shortcut_at(&path).expect("替换本实例快捷方式");
        assert!(path.exists());
        assert!(remove_shortcut_at(&path).expect("删除本实例快捷方式"));
        assert!(!path.exists());
        assert!(!remove_shortcut_at(&path).expect("重复删除返回 false"));

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn same_named_foreign_file_is_preserved_on_replace_and_remove() {
        let directory = test_directory("foreign");
        let path = shortcut_path(&directory);
        std::fs::write(&path, b"foreign-shortcut").expect("写入外部同名文件");

        let error = ensure_shortcut_at(&path).expect_err("外部文件必须拒绝替换");
        assert!(error.contains("已保留原文件"), "{error}");
        assert_eq!(
            std::fs::read(&path).expect("读取外部文件"),
            b"foreign-shortcut"
        );

        let error = remove_shortcut_at(&path).expect_err("外部文件必须拒绝删除");
        assert!(error.contains("已保留原文件"), "{error}");
        assert_eq!(
            std::fs::read(&path).expect("读取外部文件"),
            b"foreign-shortcut"
        );

        let _ = std::fs::remove_dir_all(&directory);
    }
}
