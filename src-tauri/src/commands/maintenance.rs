//! M5-02 清理与 M5-03 备份恢复 Tauri 命令（typed IPC）。
//!
//! 安全边界：
//! - 只暴露预览、执行、列表、创建和恢复五个明确命令，不提供任意 SQL 或任意文件操作；
//! - 清理范围、到期判定、历史快照复核、事务回滚都在 `workmanager-core`；
//! - 备份文件名由前端从列表中选择，路径解析和校验在 Core 内完成（拒绝目录穿越）；
//! - 恢复期间会关闭并重新打开唯一数据库连接，失败时保留或恢复当前库。

use serde::Deserialize;
use tauri::Manager;
use workmanager_core::{
    BackupList, CleanupPreview, CleanupResult, MaintenanceError, RestoreResult,
};

use super::CommandError;
use crate::app_state::{AppState, MaintenanceContext};

/// 执行清理请求：必须携带预览日期和预览中的到期事项 ID 全集。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CleanupExecuteRequest {
    pub previewed_on: String,
    pub work_item_ids: Vec<String>,
}

/// 恢复备份请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreBackupRequest {
    pub file_name: String,
}

/// 生成清理预览（只读）。
#[tauri::command]
pub async fn preview_cleanup(app: tauri::AppHandle) -> Result<CleanupPreview, CommandError> {
    run_maintenance_command(app, |context| context.preview_cleanup()).await
}

/// 执行清理。
#[tauri::command]
pub async fn execute_cleanup(
    app: tauri::AppHandle,
    input: CleanupExecuteRequest,
) -> Result<CleanupResult, CommandError> {
    run_maintenance_command(app, move |context| {
        context.execute_cleanup(&input.previewed_on, &input.work_item_ids)
    })
    .await
}

/// 列出 `data/backups/` 中的备份文件。
#[tauri::command]
pub async fn list_backups(app: tauri::AppHandle) -> Result<BackupList, CommandError> {
    run_maintenance_command(app, |context| context.list_backups()).await
}

/// 立即创建一份手动备份并按保留数量轮转。
#[tauri::command]
pub async fn create_backup(app: tauri::AppHandle) -> Result<BackupList, CommandError> {
    run_maintenance_command(app, |context| context.create_backup()).await
}

/// 从选定备份恢复数据库。
#[tauri::command]
pub async fn restore_backup(
    app: tauri::AppHandle,
    input: RestoreBackupRequest,
) -> Result<RestoreResult, CommandError> {
    run_maintenance_command(app, move |context| context.restore_backup(&input.file_name)).await
}

async fn run_maintenance_command<T, F>(app: tauri::AppHandle, action: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&MaintenanceContext) -> Result<T, MaintenanceError> + Send + 'static,
{
    let context = app.state::<AppState>().maintenance_context();
    tauri::async_runtime::spawn_blocking(move || action(&context))
        .await
        .map_err(|error| CommandError {
            code: "maintenance-task-failed".to_string(),
            message: format!("数据维护命令任务执行失败：{error}"),
        })?
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_requests_require_camel_case_and_known_fields() {
        let execute: CleanupExecuteRequest = serde_json::from_value(serde_json::json!({
            "previewedOn": "2026-12-11",
            "workItemIds": ["id-1", "id-2"]
        }))
        .expect("合法清理执行请求");
        assert_eq!(execute.work_item_ids.len(), 2);
        assert!(
            serde_json::from_value::<CleanupExecuteRequest>(serde_json::json!({
                "previewed_on": "2026-12-11",
                "workItemIds": []
            }))
            .is_err(),
            "snake_case 必须拒绝"
        );
        let restore: RestoreBackupRequest = serde_json::from_value(serde_json::json!({
            "fileName": "workmanager-backup-20261211T120000000-abcd.db"
        }))
        .expect("合法恢复请求");
        assert_eq!(
            restore.file_name,
            "workmanager-backup-20261211T120000000-abcd.db"
        );
    }

    #[test]
    fn maintenance_error_codes_are_stable() {
        for (error, expected) in [
            (MaintenanceError::PreviewStale, "cleanup-preview-stale"),
            (
                MaintenanceError::PreviewMismatch,
                "cleanup-preview-mismatch",
            ),
            (
                MaintenanceError::SnapshotMissing,
                "cleanup-snapshot-missing",
            ),
            (MaintenanceError::InvalidBackupName, "backup-name-invalid"),
            (MaintenanceError::BackupMissing, "backup-not-found"),
            (MaintenanceError::BackupInvalid, "backup-invalid"),
            (MaintenanceError::RestoreFailed, "backup-restore-failed"),
            (
                MaintenanceError::RestoreRecoveryFailed,
                "backup-restore-recovery-failed",
            ),
        ] {
            let command = CommandError::from(error);
            assert_eq!(command.code, expected);
        }
    }
}
