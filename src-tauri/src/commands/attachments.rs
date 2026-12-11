//! M5-01 附件路径关联 Tauri 命令（typed IPC）。
//!
//! 安全边界（AGENTS.md / TD 6.1 / TD 12）：
//! - 只暴露附件路径记录的 CRUD 与“用系统默认程序打开”命令；
//! - 不提供任意文件读写、复制、删除、移动或命令执行接口；
//! - 原生文件选择器只返回用户明确选择的路径；Debug 构建的测试路径注入不进入 Release；
//! - 命令层只做参数转发、阻塞线程调度和错误 DTO 转换，业务校验在 `workmanager-core`。

use serde::Deserialize;
use tauri::Manager;
use workmanager_core::{Attachment, AttachmentError};

use super::CommandError;
use crate::app_state::{AppState, AttachmentContext};
use crate::{file_dialog, shell_open};

/// 按工作事项读取附件列表。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentListRequest {
    pub work_item_id: String,
}

/// 新增或重新选择附件路径。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentPathRequest {
    pub work_item_id: String,
    pub path: String,
}

/// 重新选择已有关联的附件路径。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentRelinkRequest {
    pub attachment_id: String,
    pub path: String,
}

/// 按附件记录 ID 操作（解除关联 / 打开）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentIdRequest {
    pub attachment_id: String,
}

/// 读取某工作事项的附件路径关联。
#[tauri::command]
pub async fn list_attachments(
    app: tauri::AppHandle,
    input: AttachmentListRequest,
) -> Result<Vec<Attachment>, CommandError> {
    run_attachment_command(app, move |context| context.list(&input.work_item_id)).await
}

/// 关联一个已存在的原始文件路径（只保存路径记录）。
#[tauri::command]
pub async fn add_attachment(
    app: tauri::AppHandle,
    input: AttachmentPathRequest,
) -> Result<Attachment, CommandError> {
    run_attachment_command(app, move |context| {
        context.add(&input.work_item_id, &input.path)
    })
    .await
}

/// 路径失效后重新选择文件，更新同一关联记录。
#[tauri::command]
pub async fn relink_attachment(
    app: tauri::AppHandle,
    input: AttachmentRelinkRequest,
) -> Result<Attachment, CommandError> {
    run_attachment_command(app, move |context| {
        context.relink(&input.attachment_id, &input.path)
    })
    .await
}

/// 解除附件关联（只删除数据库记录，绝不删除磁盘文件）。
#[tauri::command]
pub async fn remove_attachment(
    app: tauri::AppHandle,
    input: AttachmentIdRequest,
) -> Result<(), CommandError> {
    run_attachment_command(app, move |context| context.remove(&input.attachment_id)).await
}

/// 用系统默认程序打开原始附件文件。
#[tauri::command]
pub async fn open_attachment(
    app: tauri::AppHandle,
    input: AttachmentIdRequest,
) -> Result<(), CommandError> {
    let context = app.state::<AppState>().attachment_context();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), CommandError> {
        let path = context
            .open_path(&input.attachment_id)
            .map_err(CommandError::from)?;
        shell_open::open_with_default_program(&path).map_err(|message| CommandError {
            code: "attachment-open-failed".to_string(),
            message,
        })
    })
    .await
    .map_err(|error| CommandError {
        code: "attachment-task-failed".to_string(),
        message: format!("附件命令任务执行失败：{error}"),
    })?
}

/// 打开原生文件选择器；用户取消时返回 `null`。
#[tauri::command]
pub async fn pick_attachment_file(_app: tauri::AppHandle) -> Result<Option<String>, CommandError> {
    tauri::async_runtime::spawn_blocking(file_dialog::pick_file)
        .await
        .map_err(|error| CommandError {
            code: "attachment-task-failed".to_string(),
            message: format!("文件选择器任务执行失败：{error}"),
        })?
        .map_err(|message| CommandError {
            code: "attachment-picker-failed".to_string(),
            message,
        })
}

async fn run_attachment_command<T, F>(app: tauri::AppHandle, action: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&AttachmentContext) -> Result<T, AttachmentError> + Send + 'static,
{
    let context = app.state::<AppState>().attachment_context();
    tauri::async_runtime::spawn_blocking(move || action(&context))
        .await
        .map_err(|error| CommandError {
            code: "attachment-task-failed".to_string(),
            message: format!("附件命令任务执行失败：{error}"),
        })?
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachment_requests_require_camel_case_and_known_fields() {
        let list: AttachmentListRequest =
            serde_json::from_value(serde_json::json!({ "workItemId": "id-1" }))
                .expect("合法附件列表请求");
        assert_eq!(list.work_item_id, "id-1");
        assert!(
            serde_json::from_value::<AttachmentListRequest>(
                serde_json::json!({ "work_item_id": "id-1" })
            )
            .is_err(),
            "snake_case 必须拒绝"
        );
        let add: AttachmentPathRequest = serde_json::from_value(serde_json::json!({
            "workItemId": "id-1",
            "path": "D:\\虚构\\附件.txt"
        }))
        .expect("合法附件新增请求");
        assert_eq!(add.path, "D:\\虚构\\附件.txt");
        assert!(
            serde_json::from_value::<AttachmentPathRequest>(serde_json::json!({
                "workItemId": "id-1",
                "path": "D:\\虚构\\附件.txt",
                "extra": true
            }))
            .is_err(),
            "未知字段必须拒绝"
        );
    }

    #[test]
    fn attachment_error_codes_are_stable_and_do_not_echo_paths() {
        for (error, expected) in [
            (
                AttachmentError::WorkItemNotFound,
                "attachment-work-item-not-found",
            ),
            (AttachmentError::NotFound, "attachment-not-found"),
            (AttachmentError::InvalidPath, "attachment-path-invalid"),
            (AttachmentError::FileMissing, "attachment-file-missing"),
            (AttachmentError::NotAFile, "attachment-not-a-file"),
            (AttachmentError::Duplicate, "attachment-duplicate"),
        ] {
            let command = CommandError::from(error);
            assert_eq!(command.code, expected);
            assert!(!command.message.contains("D:\\"));
        }
    }
}
