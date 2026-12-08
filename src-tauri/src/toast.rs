//! Windows Toast 通知与开始菜单快捷方式。
//!
//! 便携版默认使用应用内提醒 + 托盘提示，不创建任何系统级入口（DEC-024）。
//! 只有用户在设置页明确阅读快捷方式路径与用途并确认后，才创建本构建通道专用的开始菜单
//! 快捷方式并启用 Toast；关闭时删除该快捷方式。
//!
//! 正式版与 Debug/测试实例使用不同的快捷方式文件名与 AppUserModelID，并且快捷方式说明
//! 中带本安装的稳定安装 ID。替换、关闭清理和失败回滚前都读取现有 `.lnk` 的
//! AppUserModelID、安装 ID 和目标路径核对归属：同名但不是本安装创建的文件会保留原样并
//! 返回错误，不会被删除或覆盖。
//!
//! 快捷方式操作在独立 STA 线程中执行。若调用方等待超时，会取消尚未提交的后台写入；
//! 已经提交的操作不会被误报为失败。通知内容固定为通用提示，不包含工作标题、项目或
//! 客户信息。

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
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

/// 快捷方式说明的固定前缀；安装 ID 追加在后面用于归属校验。
const SHORTCUT_DESCRIPTION: &str = "WorkManager 复盘提醒";
/// 安装 ID 在说明中的分隔符。
const INSTALL_MARKER_PREFIX: &str = "|install=";
/// 快捷方式操作的默认等待上限；超时后取消尚未提交的后台写入。
const SHORTCUT_JOB_TIMEOUT: Duration = Duration::from_secs(10);

/// 创建/更新本安装的开始菜单快捷方式，返回快捷方式路径。
pub fn ensure_shortcut(install_id: &str) -> Result<PathBuf, String> {
    let path = toast_shortcut_path()?;
    ensure_shortcut_at(&path, install_id)?;
    Ok(path)
}

fn ensure_shortcut_at(path: &Path, install_id: &str) -> Result<(), String> {
    let path = path.to_path_buf();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("创建开始菜单目录失败：{error}"))?;
    }
    let install_id = install_id.to_string();
    run_shortcut_job(move |gate| replace_owned_shortcut(&path, &install_id, gate))
}

/// 在 STA 线程内核对归属并原子替换快捷方式；旧文件只在成功生成新文件后替换。
fn replace_owned_shortcut(path: &Path, install_id: &str, gate: Arc<JobGate>) -> Result<(), String> {
    let channel = SystemChannel::current();
    if path.exists() {
        let owned = shortcut_belongs_to_install(path, channel, install_id).map_err(|error| {
            format!(
                "{} 已存在同名快捷方式，但无法确认它由当前安装创建（{error}）；已保留原文件。",
                path.display()
            )
        })?;
        if !owned {
            return Err(format!(
                "{} 已存在同名快捷方式，但它不是当前 WorkManager 安装创建的；已保留原文件。",
                path.display()
            ));
        }
    }
    let temporary = temporary_shortcut_path(path);
    let created = create_shortcut(&temporary, install_id);
    if let Err(error) = created {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    if !temporary.exists() {
        return Err("快捷方式写入后未找到文件".to_string());
    }
    let commit = gate.commit(|| {
        if !temporary.exists() {
            return Err("快捷方式写入后未找到文件".to_string());
        }
        replace_file(&temporary, path)
            .map_err(|error| format!("保存开始菜单快捷方式失败，原文件已保留：{error}"))
    });
    if commit.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    commit
}

/// 删除本安装的开始菜单快捷方式；同名但非本安装创建的文件保留并返回错误。
pub fn remove_shortcut(install_id: &str) -> Result<bool, String> {
    let path = toast_shortcut_path()?;
    remove_shortcut_at(&path, install_id)
}

fn remove_shortcut_at(path: &Path, install_id: &str) -> Result<bool, String> {
    let path = path.to_path_buf();
    if !path.exists() {
        return Ok(false);
    }
    let install_id = install_id.to_string();
    run_shortcut_job(move |gate| {
        let owned = shortcut_belongs_to_install(&path, SystemChannel::current(), &install_id)
            .map_err(|error| {
                format!(
                    "{} 已存在同名快捷方式，但无法确认它由当前安装创建（{error}）；已保留原文件。",
                    path.display()
                )
            })?;
        if !owned {
            return Err(format!(
                "{} 不是当前 WorkManager 安装创建的快捷方式，已保留原文件。",
                path.display()
            ));
        }
        let removed = gate.commit(|| {
            std::fs::remove_file(&path)
                .map_err(|error| format!("删除开始菜单快捷方式失败：{error}"))?;
            Ok(true)
        })?;
        Ok(removed)
    })
}

/// 快捷方式当前是否存在且属于本安装（发送 Toast 前的轻量检查）。
pub fn shortcut_present(install_id: &str) -> bool {
    let Ok(path) = toast_shortcut_path() else {
        return false;
    };
    if !path.exists() {
        return false;
    }
    shortcut_belongs_to_install(&path, SystemChannel::current(), install_id).unwrap_or(false)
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

#[derive(Default)]
struct GateState {
    cancelled: bool,
    finished: bool,
}

/// 后台快捷方式写入的提交门闩。
///
/// 不可逆的文件替换/删除在持有门闩时执行；调用方超时后在同一门闩上标记取消，因此
/// 要么操作已完成（调用方会取回已完成的结果而不是报超时），要么操作在提交前被取消，
/// 不会出现“界面已收到失败但后台随后发布/删除”的情况。
struct JobGate {
    state: Mutex<GateState>,
}

impl JobGate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(GateState::default()),
        })
    }

    fn commit<T>(&self, operation: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "快捷方式操作状态已损坏".to_string())?;
        if state.cancelled {
            return Err("快捷方式操作已取消".to_string());
        }
        let result = operation();
        state.finished = true;
        drop(state);
        result
    }

    /// 超时取消；返回后台操作是否已在取消前完成。
    fn cancel(&self) -> bool {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return false,
        };
        state.cancelled = true;
        state.finished
    }
}

/// 在独立 STA 线程中执行快捷方式操作：ShellLink 的属性提交在部分环境会阻塞消息循环，
/// 独立线程 + 超时避免阻塞命令线程；超时会取消尚未提交的后台写入。
fn run_shortcut_job<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(Arc<JobGate>) -> Result<T, String> + Send + 'static,
{
    run_shortcut_job_with_timeout(job, job_timeout())
}

fn run_shortcut_job_with_timeout<T, F>(job: F, timeout: Duration) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(Arc<JobGate>) -> Result<T, String> + Send + 'static,
{
    let (sender, receiver) = mpsc::channel();
    let gate = JobGate::new();
    let worker_gate = Arc::clone(&gate);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        std::thread::sleep(job_delay());
        let result = job(worker_gate);
        let _ = sender.send(result);
        unsafe {
            CoUninitialize();
        }
    });
    match receiver.recv_timeout(timeout) {
        Ok(result) => result,
        Err(_) => {
            let finished = gate.cancel();
            if finished {
                // 操作刚好在超时前完成：返回真实结果，不把已提交的操作误报为失败。
                receiver
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap_or_else(|_| Err("操作开始菜单快捷方式超时".to_string()))
            } else {
                Err("操作开始菜单快捷方式超时；已取消后台写入".to_string())
            }
        }
    }
}

fn job_timeout() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(value) = test_millis("WORKMANAGER_TEST_TOAST_TIMEOUT_MS", 100) {
        return Duration::from_millis(value);
    }
    SHORTCUT_JOB_TIMEOUT
}

fn job_delay() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(value) = test_millis("WORKMANAGER_TEST_TOAST_JOB_DELAY_MS", 0) {
        return Duration::from_millis(value);
    }
    Duration::ZERO
}

#[cfg(debug_assertions)]
fn test_millis(name: &str, minimum: u64) -> Option<u64> {
    let value = std::env::var(name).ok()?.parse::<u64>().ok()?;
    (value >= minimum).then_some(value)
}

/// 读取现有 `.lnk` 并确认它由本构建通道、本安装 ID 创建。
///
/// 没有安装 ID 的旧快捷方式无法与同通道的其他安装区分，按“无法确认归属”保留原文件；
/// 用户可在系统的开始菜单中手动删除后重新开启 Toast。
fn shortcut_belongs_to_install(
    path: &Path,
    channel: SystemChannel,
    install_id: &str,
) -> Result<bool, String> {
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
            if app_id.as_deref() != Some(channel.toast_app_id()) {
                return Ok(false);
            }

            let mut description = [0u16; 1024];
            link.GetDescription(&mut description)
                .map_err(|error| format!("读取快捷方式说明失败：{error}"))?;
            let description = wide_string(&description);
            Ok(description == shortcut_description(install_id))
        }
    })();
    unsafe {
        CoUninitialize();
    }
    result
}

fn shortcut_description(install_id: &str) -> String {
    format!("{SHORTCUT_DESCRIPTION}{INSTALL_MARKER_PREFIX}{install_id}")
}

fn wide_string(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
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

fn create_shortcut(path: &Path, install_id: &str) -> Result<(), String> {
    let channel = SystemChannel::current();
    let exe = std::env::current_exe().map_err(|error| format!("读取当前 EXE 路径失败：{error}"))?;
    let working_dir = exe
        .parent()
        .ok_or_else(|| "当前 EXE 没有父目录".to_string())?;
    let exe_text = HSTRING::from(exe.to_string_lossy().as_ref());
    let working_text = HSTRING::from(working_dir.to_string_lossy().as_ref());
    let path_text = HSTRING::from(path.to_string_lossy().as_ref());
    let description = HSTRING::from(shortcut_description(install_id));

    unsafe {
        let link: IShellLinkW = CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("创建快捷方式对象失败：{error}"))?;

        link.SetPath(PCWSTR(exe_text.as_ptr()))
            .map_err(|error| format!("设置快捷方式目标失败：{error}"))?;
        link.SetWorkingDirectory(PCWSTR(working_text.as_ptr()))
            .map_err(|error| format!("设置快捷方式工作目录失败：{error}"))?;
        link.SetDescription(&description)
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

    const INSTALL_A: &str = "11111111-1111-4111-8111-111111111111";
    const INSTALL_B: &str = "22222222-2222-4222-8222-222222222222";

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
        ensure_shortcut_at(&path, INSTALL_A).expect("创建本安装快捷方式");
        assert!(path.exists());
        assert!(
            shortcut_belongs_to_install(&path, SystemChannel::current(), INSTALL_A)
                .expect("读取归属")
        );

        ensure_shortcut_at(&path, INSTALL_A).expect("替换本安装快捷方式");
        assert!(path.exists());
        assert!(remove_shortcut_at(&path, INSTALL_A).expect("删除本安装快捷方式"));
        assert!(!path.exists());
        assert!(!remove_shortcut_at(&path, INSTALL_A).expect("重复删除返回 false"));

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn same_channel_other_install_cannot_replace_or_remove() {
        let directory = test_directory("other-install");
        let path = shortcut_path(&directory);
        ensure_shortcut_at(&path, INSTALL_A).expect("安装 A 创建快捷方式");
        let before = std::fs::read(&path).expect("读取 A 的快捷方式");

        let error = ensure_shortcut_at(&path, INSTALL_B).expect_err("安装 B 必须拒绝替换");
        assert!(error.contains("已保留原文件"), "{error}");
        assert_eq!(std::fs::read(&path).expect("读取 A 的快捷方式"), before);

        let error = remove_shortcut_at(&path, INSTALL_B).expect_err("安装 B 必须拒绝删除");
        assert!(error.contains("已保留原文件"), "{error}");
        assert_eq!(std::fs::read(&path).expect("读取 A 的快捷方式"), before);

        assert!(remove_shortcut_at(&path, INSTALL_A).expect("安装 A 可删除"));
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn same_named_foreign_file_is_preserved_on_replace_and_remove() {
        let directory = test_directory("foreign");
        let path = shortcut_path(&directory);
        std::fs::write(&path, b"foreign-shortcut").expect("写入外部同名文件");

        let error = ensure_shortcut_at(&path, INSTALL_A).expect_err("外部文件必须拒绝替换");
        assert!(error.contains("已保留原文件"), "{error}");
        assert_eq!(
            std::fs::read(&path).expect("读取外部文件"),
            b"foreign-shortcut"
        );

        let error = remove_shortcut_at(&path, INSTALL_A).expect_err("外部文件必须拒绝删除");
        assert!(error.contains("已保留原文件"), "{error}");
        assert_eq!(
            std::fs::read(&path).expect("读取外部文件"),
            b"foreign-shortcut"
        );

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn timed_out_job_cancels_before_commit_and_does_not_publish() {
        let directory = test_directory("timeout");
        let target = directory.join("published.lnk");
        let worker_target = target.clone();
        let result = run_shortcut_job_with_timeout(
            move |gate| {
                std::thread::sleep(Duration::from_millis(300));
                gate.commit(|| {
                    std::fs::write(&worker_target, b"late-content")
                        .map_err(|error| error.to_string())
                })
            },
            Duration::from_millis(80),
        );
        let error = result.expect_err("超时后不应报告成功");
        assert!(error.contains("超时"), "{error}");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!target.exists(), "超时后后台任务不得发布文件");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn job_finishing_at_timeout_returns_its_result_instead_of_failing() {
        let result = run_shortcut_job_with_timeout(
            |gate| {
                std::thread::sleep(Duration::from_millis(50));
                gate.commit(|| Ok::<u32, String>(7))
            },
            Duration::from_millis(120),
        );
        assert_eq!(result.expect("操作已完成时不得误报超时"), 7);
    }
}
