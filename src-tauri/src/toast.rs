//! Windows Toast 通知与开始菜单快捷方式。
//!
//! 便携版默认使用应用内提醒 + 托盘提示，不创建任何系统级入口（DEC-024）。
//! 只有用户在设置页明确阅读快捷方式路径与用途并确认后，才创建开始菜单快捷方式
//! `%APPDATA%\Microsoft\Windows\Start Menu\Programs\WorkManager.lnk` 并启用 Toast；
//! 关闭时删除该快捷方式。通知内容固定为通用提示，不包含工作标题、项目或客户信息。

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
    CoTaskMemAlloc, CoUninitialize, IPersistFile,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::IShellLinkW;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR};

use crate::system_integration::{TOAST_APP_ID, toast_shortcut_path};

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

/// 创建/更新开始菜单快捷方式，返回快捷方式路径。
pub fn ensure_shortcut() -> Result<PathBuf, String> {
    let path = toast_shortcut_path()?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("创建开始菜单目录失败：{error}"))?;
    }
    if path.exists() {
        std::fs::remove_file(&path).map_err(|error| format!("替换旧快捷方式失败：{error}"))?;
    }

    create_shortcut_in_sta_thread(&path)?;

    if !path.exists() {
        return Err("快捷方式写入后未找到文件".to_string());
    }

    Ok(path)
}

/// 在独立 STA 线程中创建快捷方式：ShellLink 的属性提交在部分环境会阻塞消息循环，
/// 独立线程 + 超时避免阻塞命令线程；超时后仍以文件是否存在判断结果。
fn create_shortcut_in_sta_thread(path: &Path) -> Result<(), String> {
    let target = path.to_path_buf();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let result = create_shortcut(&target);
        let _ = sender.send(result);
        unsafe {
            CoUninitialize();
        }
    });
    match receiver.recv_timeout(Duration::from_secs(10)) {
        Ok(result) => result,
        Err(_) if path.exists() => {
            // 快捷方式已写入但 COM 提交未返回：保留文件，后续 Toast 发送单独校验。
            eprintln!("[WorkManager][toast] shortcut_commit_timeout_file_present");
            Ok(())
        }
        Err(_) => Err("创建开始菜单快捷方式超时".to_string()),
    }
}

/// 删除开始菜单快捷方式；只删除本程序固定路径下的文件。
pub fn remove_shortcut() -> Result<bool, String> {
    let path = toast_shortcut_path()?;
    if !path.exists() {
        return Ok(false);
    }
    std::fs::remove_file(&path).map_err(|error| format!("删除开始菜单快捷方式失败：{error}"))?;
    Ok(true)
}

/// 快捷方式当前是否存在。
pub fn shortcut_present() -> bool {
    toast_shortcut_path()
        .map(|path| path.exists())
        .unwrap_or(false)
}

/// 发送一条通用 Toast。调用方必须先获得用户授权（快捷方式已创建）。
pub fn send_generic(body: &str) -> Result<(), String> {
    initialize_winrt();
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
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(TOAST_APP_ID))
            .map_err(|error| format!("创建 Toast 通知器失败：{error}"))?;
    notifier
        .Show(&notification)
        .map_err(|error| format!("显示 Toast 失败：{error}"))
}

fn create_shortcut(path: &Path) -> Result<(), String> {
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

        let mut variant = propvariant_string(TOAST_APP_ID)?;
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
