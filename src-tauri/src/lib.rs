//! WorkManager Tauri 适配层。
//!
//! 职责边界（AGENTS.md / TD 2.3）：
//! - 解析便携路径、初始化数据库、创建主窗口（含 WebView2 绝对数据目录）；
//! - 暴露最小受限命令：数据库健康检查（T1-01）、项目列表/创建/编辑/归档（T1-02）、
//!   工作事项创建/待安排列表/多项目独立副本批量创建（T1-03 / T1-04），
//!   完整注册列表见 [`run`] 中的 `tauri::generate_handler!`；
//! - 不实现业务规则，不向前端暴露数据库连接或任意 SQL；
//! - 任何启动失败都在创建 WebView2 窗口之前 fail-closed，绝不回退到 C 盘默认目录。

mod app_state;
mod commands;
mod file_dialog;
mod power_monitor;
mod scheduler;
mod shell_open;
mod startup_error;
mod system_integration;
mod toast;
mod tray;

use std::error::Error;

use tauri::Manager;
use workmanager_core::{
    BackupService, CalendarService, DailyReviewService, Database, PortablePaths, SettingsService,
};

use app_state::AppState;

/// 应用名称（仅显示用途，不包含用户数据）。
pub const APP_NAME: &str = "WorkManager";

fn setup_app(app: &mut tauri::App, paths: PortablePaths) -> Result<(), Box<dyn Error>> {
    // 便携路径、目录布局与进程 TEMP/TMP 已在 run() 中、Tauri/WebView2 初始化之前完成。
    // 2.9 上次恢复若在替换数据库 / migration / 清理途中被强制结束，先用恢复前副本回到
    //     操作前状态；该检查必须早于正常数据库初始化、migration 和日报补齐（M5-A03）。
    let recovered_database = match BackupService::recover_interrupted_restore(&paths) {
        Ok(database) => database,
        Err(error) => startup_error::fatal(&format!(
            "检测到未完成的数据库恢复，自动恢复失败，已停止启动。\n\
             恢复状态与恢复前副本均已保留，请人工处理。\n\n错误码：{}\n{}",
            error.code(),
            error
        )),
    };
    if recovered_database.is_some() {
        println!("[WorkManager][startup] restore_recovered_from_pre_restore=true");
    }

    // 3. 初始化或打开普通 SQLite 数据库；失败时保留原文件并停止启动。
    let mut database = match recovered_database {
        Some(database) => database,
        None => match Database::initialize(&paths) {
            Ok(database) => database,
            Err(error) => startup_error::fatal(&format!(
                "数据库初始化失败，已停止启动，原始数据库未被删除或覆盖。\n\n错误码：{}\n{}",
                error.code(),
                error
            )),
        },
    };

    // 3.1 导入内置中国大陆工作日历（官方数据 + 手动覆盖分层存储）。
    let official_days = match CalendarService::import_builtin(&mut database) {
        Ok(count) => count,
        Err(error) => startup_error::fatal(&format!(
            "内置工作日历数据不可用，已停止启动。\n\n错误码：{}\n{}",
            error.code(),
            error
        )),
    };
    // 3.2 若今天为工作日且上个工作日有计划，创建待复盘记录。
    let due_review_created = match DailyReviewService::ensure_due_review(&mut database) {
        Ok(created) => created,
        Err(error) => {
            eprintln!(
                "[WorkManager][startup] ensure_due_review_failed code={}",
                error.code()
            );
            false
        }
    };
    // 3.3 按真实计划和复盘补齐历史日报；失败只记录，页面读取时还会再次尝试。
    let backfilled_reports = match workmanager_core::ReportsService::backfill(&mut database) {
        Ok(count) => count,
        Err(error) => {
            eprintln!(
                "[WorkManager][startup] backfill_reports_failed code={}",
                error.code()
            );
            0
        }
    };

    let schema_version = database.schema_version().unwrap_or(-1);
    println!(
        "[WorkManager][startup] mode={} source={} exe={} data_root={} database={} schema_version={} created_new={} official_calendar_days={} due_review_created={} backfilled_reports={}",
        paths.mode.as_str(),
        paths.data_source,
        paths.exe_path.display(),
        paths.data_root.display(),
        paths.database_file.display(),
        schema_version,
        database.created_new(),
        official_days,
        due_review_created,
        backfilled_reports
    );

    // 3.3 便携目录移动后修复本安装已授权的开机启动路径；其他安装的启动项保持原样。
    let installation_id = match SettingsService::ensure_installation_id(&mut database) {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!(
                "[WorkManager][startup] installation_id_failed code={}",
                error.code()
            );
            None
        }
    };
    if let Some(installation_id) = installation_id.as_deref() {
        match system_integration::repair_autostart(&paths.exe_path, installation_id) {
            Ok(true) => println!("[WorkManager][startup] autostart_path_repaired"),
            Ok(false) => {}
            Err(error) => eprintln!("[WorkManager][startup] autostart_repair_failed: {error}"),
        }
    }

    let webview2_data_dir = paths.webview2_dir.clone();
    app.manage(AppState::new(paths, database));

    // 4. 使用 Rust 侧绝对路径创建主窗口，指定 WebView2 data_directory。
    let window_config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .unwrap_or_else(|| {
            startup_error::fatal("tauri.conf.json 中找不到 label=main 的主窗口配置，已停止启动。")
        });

    if window_config.create {
        startup_error::fatal(
            "主窗口配置必须为 create=false，由 Rust 在解析便携路径后使用 data_directory 创建；\
             已停止启动，避免 WebView2 在初始化前写入 C 盘默认目录。",
        );
    }

    let builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)
        .unwrap_or_else(|error| {
            startup_error::fatal(&format!("读取主窗口配置失败：{error}。已停止启动。"))
        });

    builder
        .data_directory(webview2_data_dir.clone())
        .build()
        .unwrap_or_else(|error| {
            startup_error::fatal(&format!(
                "创建主窗口/WebView2 失败：{error}。\nWebView2 data_directory={}；\
                 已停止启动，不会回退到 C 盘、AppData 或系统 Temp。",
                webview2_data_dir.display()
            ))
        });

    println!(
        "[WorkManager][startup] webview2_data_directory={}",
        webview2_data_dir.display()
    );

    // 5. 关闭按钮隐藏到托盘；只有托盘“退出”才完全停止进程与提醒。
    if let Some(window) = app.get_webview_window("main") {
        let window_for_event = window.clone();
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window_for_event.hide();
            }
        });
    }

    // 6. 托盘菜单：打开、立即复盘、我已到工位、退出。
    if let Err(error) = tray::setup(app.handle()) {
        eprintln!("[WorkManager][startup] tray_setup_failed: {error}");
    }

    // 7. Toast 仅在此前已由用户授权时确保快捷方式存在；失败只记录，调度器会回退到窗口提醒。
    if let Some(state) = app.try_state::<AppState>() {
        match state.review_context().settings() {
            Ok(settings) if settings.toast_enabled => match installation_id.as_deref() {
                Some(installation_id) => {
                    if let Err(error) = toast::ensure_shortcut(installation_id) {
                        eprintln!("[WorkManager][startup] toast_shortcut_failed: {error}");
                    }
                }
                None => {
                    eprintln!("[WorkManager][startup] toast_shortcut_skipped: missing_install_id")
                }
            },
            Ok(_) => {}
            Err(error) => eprintln!(
                "[WorkManager][startup] settings_read_failed code={}",
                error.code()
            ),
        }
    }

    // 8. 后台提醒线程与此后的命令共用同一数据库锁。
    scheduler::spawn(app.handle().clone());

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 1. 便携路径必须在创建任何 WebView2 窗口之前解析完成，否则 WebView2 可能
    //    回落到 C 盘默认用户数据目录。
    let paths = match PortablePaths::resolve_for_current_exe() {
        Ok(paths) => paths,
        Err(error) => startup_error::fatal(&format!(
            "便携路径解析失败，已停止启动。\n\n错误码：{}\n{}",
            error.code(),
            error.message
        )),
    };

    // 2. 创建并验证完整便携目录布局（含 WebView2 目录可写性）。
    let paths = match paths.ensure_directories() {
        Ok(()) => paths,
        Err(error) => startup_error::fatal(&format!(
            "便携数据目录不可用，已停止启动。\n\n错误码：{}\n{}",
            error.code(),
            error.message
        )),
    };

    // 3. 在 Tauri/WebView2 初始化之前把当前进程的 TEMP/TMP 指向便携 data/temp；
    //    WebView2 子进程继承该环境变量，不再在系统 TEMP 创建运行时临时文件。
    paths.apply_process_temp_environment();

    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_database_health,
            commands::projects::list_projects,
            commands::projects::create_project,
            commands::projects::update_project,
            commands::projects::archive_project,
            commands::work_items::create_work_item,
            commands::work_items::create_work_item_copies,
            commands::work_items::get_work_item,
            commands::work_items::list_pending_work_items,
            commands::work_items::update_work_item,
            commands::work_items::transition_work_item,
            commands::work_items::list_work_item_history,
            commands::work_items::list_work_items_by_status,
            commands::work_items::list_subtasks,
            commands::work_items::create_subtask,
            commands::work_items::set_subtask_completed,
            commands::work_items::delete_subtask,
            commands::daily_work::get_workspace_snapshot,
            commands::daily_work::plan_work_item,
            commands::daily_work::reorder_daily_plan,
            commands::daily_work::pin_work_item,
            commands::daily_work::unpin_work_item,
            commands::daily_work::reorder_pinned_work_items,
            commands::daily_work::set_focus_work_item,
            commands::daily_work::skip_focus_work_item,
            commands::daily_work::append_work_log,
            commands::daily_work::list_work_logs,
            commands::review::get_review_snapshot,
            commands::review::start_review,
            commands::review::confirm_review_item,
            commands::review::add_unplanned_review_item,
            commands::review::complete_review,
            commands::review::confirm_no_work,
            commands::review::skip_review,
            commands::review::record_arrival,
            commands::review::get_app_settings,
            commands::review::set_work_start_time,
            commands::review::set_toast_enabled,
            commands::review::set_autostart,
            commands::review::quit_app,
            commands::review::get_calendar_month,
            commands::review::set_calendar_override,
            commands::review::clear_calendar_override,
            commands::reports::get_daily_report,
            commands::reports::get_period_report,
            commands::reports::query_history,
            commands::reports::list_history_work_items,
            commands::attachments::list_attachments,
            commands::attachments::add_attachment,
            commands::attachments::relink_attachment,
            commands::attachments::remove_attachment,
            commands::attachments::open_attachment,
            commands::attachments::pick_attachment_file,
            commands::maintenance::preview_cleanup,
            commands::maintenance::execute_cleanup,
            commands::maintenance::list_backups,
            commands::maintenance::create_backup,
            commands::maintenance::restore_backup,
        ])
        .setup(move |app| {
            setup_app(app, paths)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("WorkManager Tauri 应用构建失败");

    // 正常退出时显式关闭 SQLite 连接（触发 WAL checkpoint 并清理 -wal/-shm）。
    // 强制结束进程时不会执行该逻辑，依赖 SQLite WAL 崩溃恢复与启动完整性检查。
    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.shutdown();
            }
        }
    });
}
