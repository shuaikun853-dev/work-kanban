//! M4 历史查询、日报、周报和月报 Tauri 命令（typed IPC）。
//!
//! 安全边界（AGENTS.md / TD 6.1）：
//! - 只暴露明确的业务命令，不提供任意 SQL、任意文件读写或任意命令执行接口；
//! - 命令层只做参数转发、阻塞线程调度和错误 DTO 转换，不实现业务规则；
//! - 日报生成、快照合并、统计口径和历史筛选都在 `workmanager-core` 中执行，
//!   SQLite 连接不会进入前端；
//! - 所有命令都是 `async` + `spawn_blocking`：SQLite 操作在阻塞线程池执行。

use serde::Deserialize;
use tauri::Manager;
use workmanager_core::{DailyReport, HistoryQuery, HistoryResult, HistoryWorkItem, PeriodReport};

use super::CommandError;
use crate::app_state::{AppState, ReportContext};

/// 某工作日日报请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DailyReportRequest {
    pub work_date: String,
}

/// 周报/月报请求：`period` 只接受 `week` / `month`，`anchorDate` 决定所在自然周/月。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PeriodReportRequest {
    pub period: String,
    pub anchor_date: String,
}

/// 历史查询请求；字段全部可省略，空条件表示全部历史。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryQueryRequest {
    #[serde(default)]
    pub work_item_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

impl From<HistoryQueryRequest> for HistoryQuery {
    fn from(request: HistoryQueryRequest) -> Self {
        Self {
            work_item_id: request.work_item_id,
            project_id: request.project_id,
            status: request.status,
            from_date: request.from_date,
            to_date: request.to_date,
        }
    }
}

/// 读取（必要时生成）某工作日日报。
#[tauri::command]
pub async fn get_daily_report(
    app: tauri::AppHandle,
    input: DailyReportRequest,
) -> Result<DailyReport, CommandError> {
    run_report_command(app, move |context| context.daily(&input.work_date)).await
}

/// 读取自然周或自然月报告。
#[tauri::command]
pub async fn get_period_report(
    app: tauri::AppHandle,
    input: PeriodReportRequest,
) -> Result<PeriodReport, CommandError> {
    run_report_command(app, move |context| {
        context.period(&input.period, &input.anchor_date)
    })
    .await
}

/// 按事项、项目、日期和状态查询历史。
#[tauri::command]
pub async fn query_history(
    app: tauri::AppHandle,
    input: HistoryQueryRequest,
) -> Result<HistoryResult, CommandError> {
    run_report_command(app, move |context| context.history(&input.into())).await
}

/// 历史筛选的工作事项选项。
#[tauri::command]
pub async fn list_history_work_items(
    app: tauri::AppHandle,
) -> Result<Vec<HistoryWorkItem>, CommandError> {
    run_report_command(app, |context| context.history_work_items()).await
}

async fn run_report_command<T, F>(app: tauri::AppHandle, action: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&ReportContext) -> Result<T, workmanager_core::ReportError> + Send + 'static,
{
    let context = app.state::<AppState>().report_context();
    tauri::async_runtime::spawn_blocking(move || action(&context))
        .await
        .map_err(|error| CommandError {
            code: "report-task-failed".to_string(),
            message: format!("历史与报表命令任务执行失败：{error}"),
        })?
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use workmanager_core::ReportError;

    #[test]
    fn report_requests_require_camel_case_and_known_fields() {
        let daily: DailyReportRequest =
            serde_json::from_value(serde_json::json!({ "workDate": "2026-11-24" }))
                .expect("合法日报日期");
        assert_eq!(daily.work_date, "2026-11-24");
        assert!(
            serde_json::from_value::<DailyReportRequest>(
                serde_json::json!({ "work_date": "2026-11-24" })
            )
            .is_err(),
            "snake_case 必须拒绝"
        );

        let period: PeriodReportRequest = serde_json::from_value(serde_json::json!({
            "period": "week",
            "anchorDate": "2026-11-24"
        }))
        .expect("合法周报请求");
        assert_eq!(period.period, "week");

        let empty: HistoryQueryRequest =
            serde_json::from_value(serde_json::json!({})).expect("空查询条件");
        assert!(empty.work_item_id.is_none());
        assert!(
            serde_json::from_value::<HistoryQueryRequest>(
                serde_json::json!({ "workDate": "2026-11-24" })
            )
            .is_err(),
            "未知字段必须拒绝"
        );
    }

    #[test]
    fn command_error_maps_report_codes_without_content() {
        for (error, expected) in [
            (ReportError::InvalidDate, "report-date-invalid"),
            (ReportError::FutureDate, "report-date-future"),
            (ReportError::InvalidPeriod, "report-period-invalid"),
            (ReportError::InvalidDateRange, "report-date-range-invalid"),
            (ReportError::InvalidStatus, "report-status-invalid"),
            (ReportError::SnapshotInvalid, "report-snapshot-invalid"),
        ] {
            let command = CommandError::from(error);
            assert_eq!(command.code, expected);
            assert!(!command.message.contains("SELECT"));
        }
    }
}
