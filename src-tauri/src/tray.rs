//! Windows 系统托盘：打开窗口、立即复盘、记录到岗、退出。
//!
//! 关闭按钮隐藏到托盘而不是退出；托盘菜单的“退出”是唯一完全停止后台与提醒的入口。

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::AppState;

/// 托盘图标 ID。
pub const TRAY_ID: &str = "main-tray";

/// 创建托盘图标与菜单。
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "tray-open", "打开 WorkManager", true, None::<&str>)?;
    let review = MenuItem::with_id(app, "tray-review", "立即复盘", true, None::<&str>)?;
    let arrival = MenuItem::with_id(app, "tray-arrival", "我已到工位", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "tray-quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &review, &arrival, &quit])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| tauri::Error::AssetNotFound("缺少默认窗口图标".to_string()))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("WorkManager")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray-open" => show_main_window(app),
            "tray-review" => {
                show_main_window(app);
                let _ = app.emit("open-review", ());
            }
            "tray-arrival" => record_arrival_from_tray(app),
            "tray-quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// 更新托盘提示为通用文案，只显示待复盘数量，不显示工作内容。
pub fn update_tooltip(app: &AppHandle, pending_review_count: usize) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let text = if pending_review_count > 0 {
        format!("WorkManager · {pending_review_count} 项复盘待处理")
    } else {
        "WorkManager".to_string()
    };
    let _ = tray.set_tooltip(Some(text));
}

/// 显示并聚焦主窗口。
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn record_arrival_from_tray(app: &AppHandle) {
    let context = app.state::<AppState>().review_context();
    let app_handle = app.clone();
    // 到岗写入很短，但仍放到后台线程，避免菜单回调阻塞托盘消息循环。
    std::thread::spawn(move || match context.record_arrival() {
        Ok(snapshot) => {
            let _ = app_handle.emit("review-updated", &snapshot);
        }
        Err(error) => {
            eprintln!(
                "[WorkManager][tray] record_arrival_failed code={}",
                error.code()
            );
        }
    });
}
