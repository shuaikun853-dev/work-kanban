//! 原生文件选择器（M5-01）。
//!
//! 只返回用户明确选择的文件绝对路径；不读取文件内容，也不提供任意路径输入接口。
//! 使用 Windows `IFileOpenDialog`（`FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST`），
//! 在独立 STA 线程内运行并在返回前释放 COM。
//!
//! Debug 构建允许通过 `WORKMANAGER_TEST_ATTACHMENT_PATH` 注入一个虚构测试路径，
//! 使隔离的真实界面联测可以覆盖“选择 → 关联 → 失效 → 重选”链路；Release 构建不读取该变量。

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FileOpenDialog, IFileOpenDialog,
    SIGDN_FILESYSPATH,
};
use windows::core::PWSTR;

/// 用户取消选择时 `IFileDialog::Show` 返回的 HRESULT（HRESULT_FROM_WIN32(ERROR_CANCELLED)）。
const ERROR_CANCELLED_HRESULT: u32 = 0x8007_04C7;
/// Debug 测试路径注入变量（与 M3 的可控时钟属于同一类隔离测试接缝）。
pub const TEST_ATTACHMENT_PATH_ENV: &str = "WORKMANAGER_TEST_ATTACHMENT_PATH";

/// 打开原生文件选择器；用户取消时返回 `Ok(None)`。
pub fn pick_file() -> Result<Option<String>, String> {
    #[cfg(debug_assertions)]
    if let Some(path) = test_path_override() {
        return Ok(Some(path));
    }
    std::thread::spawn(pick_file_on_sta_thread)
        .join()
        .map_err(|_| "文件选择器线程异常结束".to_string())?
}

#[cfg(debug_assertions)]
fn test_path_override() -> Option<String> {
    let raw = std::env::var(TEST_ATTACHMENT_PATH_ENV).ok()?;
    let value = raw.trim();
    // `@<file>` 形式每次调用重新读取文件内容，便于隔离联测在“新增”和“重新选择”之间
    // 切换测试文件路径；普通值按原样返回。两者都只在 Debug 构建生效。
    if let Some(source) = value.strip_prefix('@') {
        return std::fs::read_to_string(source)
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty());
    }
    (!value.is_empty()).then(|| value.to_string())
}

fn pick_file_on_sta_thread() -> Result<Option<String>, String> {
    // SAFETY: COM 只在本次新建线程内初始化，并在返回前配对释放；对话框对象不跨线程。
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = pick_file_inner();
        if initialized {
            CoUninitialize();
        }
        result
    }
}

unsafe fn pick_file_inner() -> Result<Option<String>, String> {
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }
            .map_err(|error| format!("创建文件选择器失败（HRESULT {:#010X}）", error.code().0))?;

    let options = unsafe { dialog.GetOptions() }
        .map_err(|error| format!("读取文件选择器选项失败（HRESULT {:#010X}）", error.code().0))?;
    unsafe {
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST)
    }
    .map_err(|error| format!("配置文件选择器失败（HRESULT {:#010X}）", error.code().0))?;

    match unsafe { dialog.Show(None) } {
        Ok(()) => {}
        Err(error) if error.code().0 as u32 == ERROR_CANCELLED_HRESULT => return Ok(None),
        Err(error) => {
            return Err(format!(
                "打开文件选择器失败（HRESULT {:#010X}）",
                error.code().0
            ));
        }
    }

    let item = unsafe { dialog.GetResult() }
        .map_err(|error| format!("读取所选文件失败（HRESULT {:#010X}）", error.code().0))?;
    let name: PWSTR = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }
        .map_err(|error| format!("读取所选文件路径失败（HRESULT {:#010X}）", error.code().0))?;
    if name.is_null() {
        return Err("文件选择器没有返回文件路径".to_string());
    }
    let path =
        unsafe { name.to_string() }.map_err(|_| "文件选择器返回的路径不是有效 Unicode".to_string());
    unsafe { CoTaskMemFree(Some(name.0 as *const core::ffi::c_void)) };
    path.map(Some)
}
