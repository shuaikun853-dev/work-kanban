//! M3 复盘、到岗、工作日历、设置与 Windows 集成 Tauri 命令。
//!
//! 安全边界（AGENTS.md / TD 6.1）：
//! - 只暴露明确的业务命令，不提供任意 SQL、任意文件读写或任意命令执行接口；
//! - 命令层只做参数转发、阻塞线程调度和错误 DTO 转换，业务规则与事务在 `workmanager-core`；
//! - Toast 只创建固定路径的开始菜单快捷方式，且必须先由用户在设置页明确授权；
//! - 开机启动只写当前用户 Run 注册项，值为当前 EXE 路径，不传业务参数。

use serde::{Deserialize, Serialize};
use tauri::Manager;
use workmanager_core::{AppSettings, CalendarDay, CalendarMonth, ReviewSnapshot};

use super::CommandError;
use crate::app_state::{AppState, ReviewContext};
use crate::{system_integration, toast};

/// 设置页需要的业务设置与 Windows 集成状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub work_start_time: Option<String>,
    pub reminder_window_end: String,
    pub toast_enabled: bool,
    pub toast_shortcut_path: String,
    pub autostart_enabled: bool,
    pub autostart_command: Option<String>,
}

/// 某业务日期请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkDateRequest {
    pub work_date: String,
}

/// 逐项复盘结果请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfirmReviewItemRequest {
    pub review_item_id: String,
    pub result: String,
}

/// 补录计划外工作请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddUnplannedReviewItemRequest {
    pub work_date: String,
    pub title: String,
    #[serde(default)]
    pub project_id: Option<String>,
    pub what_done: String,
    pub result: String,
}

/// 上班时间请求；`time = null` 表示清除设置。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetWorkStartTimeRequest {
    #[serde(default)]
    pub time: Option<String>,
}

/// Toast 授权请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetToastEnabledRequest {
    pub enabled: bool,
}

/// 开机启动请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetAutostartRequest {
    pub enabled: bool,
}

/// 月度工作日历请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CalendarMonthRequest {
    pub year: i32,
    pub month: u32,
}

/// 手动覆盖工作日历请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetCalendarOverrideRequest {
    pub date: String,
    pub day_type: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// 清除工作日历覆盖请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClearCalendarOverrideRequest {
    pub date: String,
}

#[tauri::command]
pub async fn get_review_snapshot(app: tauri::AppHandle) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, |context| context.snapshot()).await
}

#[tauri::command]
pub async fn start_review(
    app: tauri::AppHandle,
    input: WorkDateRequest,
) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, move |context| context.start_review(&input.work_date)).await
}

#[tauri::command]
pub async fn confirm_review_item(
    app: tauri::AppHandle,
    input: ConfirmReviewItemRequest,
) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, move |context| {
        context.confirm_item(&input.review_item_id, &input.result)
    })
    .await
}

#[tauri::command]
pub async fn add_unplanned_review_item(
    app: tauri::AppHandle,
    input: AddUnplannedReviewItemRequest,
) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, move |context| {
        context.add_unplanned_item(
            &input.work_date,
            &input.title,
            input.project_id.as_deref(),
            &input.what_done,
            &input.result,
        )
    })
    .await
}

#[tauri::command]
pub async fn complete_review(
    app: tauri::AppHandle,
    input: WorkDateRequest,
) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, move |context| {
        context.complete_review(&input.work_date)
    })
    .await
}

#[tauri::command]
pub async fn confirm_no_work(
    app: tauri::AppHandle,
    input: WorkDateRequest,
) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, move |context| {
        context.confirm_no_work(&input.work_date)
    })
    .await
}

#[tauri::command]
pub async fn skip_review(
    app: tauri::AppHandle,
    input: WorkDateRequest,
) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, move |context| context.skip_review(&input.work_date)).await
}

#[tauri::command]
pub async fn record_arrival(app: tauri::AppHandle) -> Result<ReviewSnapshot, CommandError> {
    run_review_command(app, |context| context.record_arrival()).await
}

#[tauri::command]
pub async fn get_app_settings(app: tauri::AppHandle) -> Result<AppSettingsDto, CommandError> {
    let context = app.state::<AppState>().review_context();
    tauri::async_runtime::spawn_blocking(move || app_settings_dto(&context))
        .await
        .map_err(|error| CommandError {
            code: "settings-task-failed".to_string(),
            message: format!("读取设置任务执行失败：{error}"),
        })?
}

#[tauri::command]
pub async fn set_work_start_time(
    app: tauri::AppHandle,
    input: SetWorkStartTimeRequest,
) -> Result<AppSettingsDto, CommandError> {
    let context = app.state::<AppState>().review_context();
    tauri::async_runtime::spawn_blocking(move || {
        context
            .set_work_start_time(input.time.as_deref())
            .map_err(CommandError::from)?;
        app_settings_dto(&context)
    })
    .await
    .map_err(|error| CommandError {
        code: "settings-task-failed".to_string(),
        message: format!("保存上班时间任务执行失败：{error}"),
    })?
}

#[tauri::command]
pub async fn set_toast_enabled(
    app: tauri::AppHandle,
    input: SetToastEnabledRequest,
) -> Result<AppSettingsDto, CommandError> {
    let context = app.state::<AppState>().review_context();
    tauri::async_runtime::spawn_blocking(move || {
        let installation_id = context.installation_id().map_err(CommandError::from)?;
        if input.enabled {
            eprintln!("[WorkManager][toast] enable_start");
            let shortcut =
                toast::ensure_shortcut(&installation_id).map_err(|message| CommandError {
                    code: "system-toast-shortcut-failed".to_string(),
                    message,
                })?;
            eprintln!("[WorkManager][toast] shortcut_ready");
            if let Err(message) = toast::send_generic(
                "Windows 系统通知已开启：有一项上一工作日复盘待处理时，将通过系统通知提醒。",
            ) {
                let _ = toast::remove_shortcut(&installation_id);
                return Err(CommandError {
                    code: "system-toast-failed".to_string(),
                    message: format!(
                        "无法发送测试通知，已撤销开启并删除快捷方式（{}）：{message}",
                        shortcut.display()
                    ),
                });
            }
            eprintln!("[WorkManager][toast] test_sent");
            if let Err(error) = context.set_toast_enabled(true) {
                let _ = toast::remove_shortcut(&installation_id);
                return Err(CommandError::from(error));
            }
            eprintln!("[WorkManager][toast] enabled_saved");
        } else {
            eprintln!("[WorkManager][toast] disable_start");
            toast::remove_shortcut(&installation_id).map_err(|message| CommandError {
                code: "system-toast-shortcut-failed".to_string(),
                message,
            })?;
            context
                .set_toast_enabled(false)
                .map_err(CommandError::from)?;
            eprintln!("[WorkManager][toast] disabled_saved");
        }
        app_settings_dto(&context)
    })
    .await
    .map_err(|error| CommandError {
        code: "settings-task-failed".to_string(),
        message: format!("保存 Toast 设置任务执行失败：{error}"),
    })?
}

#[tauri::command]
pub async fn set_autostart(
    app: tauri::AppHandle,
    input: SetAutostartRequest,
) -> Result<AppSettingsDto, CommandError> {
    let context = app.state::<AppState>().review_context();
    tauri::async_runtime::spawn_blocking(move || {
        let exe = std::env::current_exe().map_err(|error| CommandError {
            code: "system-autostart-failed".to_string(),
            message: format!("读取当前 EXE 路径失败：{error}"),
        })?;
        let installation_id = context.installation_id().map_err(CommandError::from)?;
        system_integration::set_autostart(input.enabled, &exe, &installation_id).map_err(
            |message| CommandError {
                code: "system-autostart-failed".to_string(),
                message,
            },
        )?;
        app_settings_dto(&context)
    })
    .await
    .map_err(|error| CommandError {
        code: "settings-task-failed".to_string(),
        message: format!("保存开机启动任务执行失败：{error}"),
    })?
}

#[tauri::command]
pub async fn quit_app(app: tauri::AppHandle) -> Result<(), CommandError> {
    // 与托盘“退出”走同一个 Tauri 退出路径：停止调度线程并触发 RunEvent::Exit 清理。
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn get_calendar_month(
    app: tauri::AppHandle,
    input: CalendarMonthRequest,
) -> Result<CalendarMonth, CommandError> {
    run_review_command(app, move |context| {
        context.calendar_month(input.year, input.month)
    })
    .await
}

#[tauri::command]
pub async fn set_calendar_override(
    app: tauri::AppHandle,
    input: SetCalendarOverrideRequest,
) -> Result<CalendarDay, CommandError> {
    run_review_command(app, move |context| {
        context.set_calendar_override(&input.date, &input.day_type, input.note.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn clear_calendar_override(
    app: tauri::AppHandle,
    input: ClearCalendarOverrideRequest,
) -> Result<CalendarDay, CommandError> {
    run_review_command(app, move |context| {
        context.clear_calendar_override(&input.date)
    })
    .await
}

fn app_settings_dto(context: &ReviewContext) -> Result<AppSettingsDto, CommandError> {
    let settings: AppSettings = context.settings().map_err(CommandError::from)?;
    let installation_id = context.installation_id().map_err(CommandError::from)?;
    let autostart =
        system_integration::autostart_status(&installation_id).map_err(|message| CommandError {
            code: "system-autostart-failed".to_string(),
            message,
        })?;
    let shortcut = system_integration::toast_shortcut_path().map_err(|message| CommandError {
        code: "system-toast-path-failed".to_string(),
        message,
    })?;
    Ok(AppSettingsDto {
        work_start_time: settings.work_start_time,
        reminder_window_end: settings.reminder_window_end,
        toast_enabled: settings.toast_enabled,
        toast_shortcut_path: shortcut.display().to_string(),
        autostart_enabled: autostart.enabled,
        autostart_command: autostart.command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use workmanager_core::ReviewError;

    #[test]
    fn app_settings_serializes_camel_case_fields() {
        let dto = AppSettingsDto {
            work_start_time: Some("09:00".to_string()),
            reminder_window_end: "18:30".to_string(),
            toast_enabled: false,
            toast_shortcut_path: r"C:\fixture\WorkManager.lnk".to_string(),
            autostart_enabled: false,
            autostart_command: None,
        };
        let value = serde_json::to_value(&dto).expect("序列化设置");
        assert_eq!(value.as_object().expect("设置对象").len(), 6);
        assert_eq!(value["workStartTime"], "09:00");
        assert_eq!(value["reminderWindowEnd"], "18:30");
        assert_eq!(value["toastEnabled"], false);
        assert_eq!(value["autostartCommand"], serde_json::Value::Null);
        assert!(value.get("work_start_time").is_none());
    }

    #[test]
    fn m3_requests_require_camel_case_and_known_fields() {
        let ok: WorkDateRequest =
            serde_json::from_value(serde_json::json!({ "workDate": "2026-12-04" }))
                .expect("合法复盘日期");
        assert_eq!(ok.work_date, "2026-12-04");
        assert!(
            serde_json::from_value::<WorkDateRequest>(
                serde_json::json!({ "work_date": "2026-12-04" })
            )
            .is_err(),
            "snake_case 必须拒绝"
        );
        assert!(
            serde_json::from_value::<WorkDateRequest>(
                serde_json::json!({ "workDate": "2026-12-04", "extra": true })
            )
            .is_err(),
            "未知字段必须拒绝"
        );

        let time: SetWorkStartTimeRequest =
            serde_json::from_value(serde_json::json!({ "time": null })).expect("清除上班时间");
        assert!(time.time.is_none());
        let unplanned: AddUnplannedReviewItemRequest = serde_json::from_value(serde_json::json!({
            "workDate": "2026-12-04",
            "title": "虚构补录",
            "whatDone": "虚构进度",
            "result": "progressed"
        }))
        .expect("projectId 可省略");
        assert!(unplanned.project_id.is_none());
    }

    #[test]
    fn command_error_maps_review_codes_without_content() {
        for (error, expected) in [
            (ReviewError::NotOpen, "review-not-open"),
            (ReviewError::ItemsPending, "review-items-pending"),
            (ReviewError::ItemResultInvalid, "review-item-result-invalid"),
            (ReviewError::NotWorkday, "review-date-not-workday"),
            (ReviewError::NotDue, "review-date-not-due"),
        ] {
            let command = CommandError::from(error);
            assert_eq!(command.code, expected);
            assert!(!command.message.contains("SELECT"));
        }
    }
}

async fn run_review_command<T, F>(app: tauri::AppHandle, action: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&ReviewContext) -> Result<T, workmanager_core::ReviewError> + Send + 'static,
{
    let context = app.state::<AppState>().review_context();
    tauri::async_runtime::spawn_blocking(move || action(&context))
        .await
        .map_err(|error| CommandError {
            code: "review-task-failed".to_string(),
            message: format!("复盘命令任务执行失败：{error}"),
        })?
        .map_err(CommandError::from)
}
