//! 工作事项 Tauri 命令（T1-03 / T1-04 typed IPC）。
//!
//! 安全边界（AGENTS.md / TD 6.1）：
//! - 只暴露明确的业务命令，不提供任意 SQL、任意文件读写或任意命令执行接口；
//! - 命令层只做参数转发、阻塞线程调度和错误 DTO 转换，不实现工作事项业务规则；
//! - 业务规则（标题规范化、项目存在性/归档校验、默认 pending 状态、多项目整批原子提交）
//!   与事务在 `workmanager-core` 中执行，SQLite 连接不会进入前端；
//! - 所有命令都是 `async` + `spawn_blocking`：SQLite 操作在阻塞线程池执行，
//!   不阻塞 Tauri UI 主线程。

use serde::Deserialize;
use serde::Deserializer;
use tauri::Manager;
use workmanager_core::{
    CreatedWorkItemCopies, PendingWorkItem, Subtask, WorkItem, WorkItemError, WorkItemHistory,
    WorkItemUpdate,
};

use super::CommandError;
use crate::app_state::{AppState, WorkItemContext};

/// 创建工作事项请求。
///
/// - `title` 必填，由 Rust Core 负责 trim 与空值拒绝；
/// - `projectId` 显式 `null` 表示未归属项目；字段缺省同样按 `null` 处理。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateWorkItemRequest {
    pub title: String,
    #[serde(default)]
    pub project_id: Option<String>,
}

/// 创建多项目独立副本请求（T1-04）。
///
/// - `requestId` 必填：客户端为一次逻辑创建操作生成的规范 UUID，在失败/重试时复用；
///   Rust Core 直接以该标识作为创建组主键实现幂等，不新增 schema 字段；
/// - `title` 必填，由 Rust Core 负责 trim 与空值拒绝；
/// - `projectIds` 必填字符串数组：批量接口由 Rust Core 校验“至少两个项目且不重复”，
///   命令层不做业务校验，只做 serde 结构校验（`deny_unknown_fields`）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateWorkItemCopiesRequest {
    pub request_id: String,
    pub title: String,
    pub project_ids: Vec<String>,
}

/// 创建工作事项并返回数据库中的最终记录。
///
/// ID、默认生命周期状态 `pending` 与时间戳全部由 Rust Core 生成；前端不得自行生成业务 ID。
#[tauri::command]
pub async fn create_work_item(
    app: tauri::AppHandle,
    input: CreateWorkItemRequest,
) -> Result<WorkItem, CommandError> {
    run_work_item_command(app, move |context| {
        context.create_work_item(&input.title, input.project_id.as_deref())
    })
    .await
}

/// 为多个项目批量创建互相独立的工作事项副本（整批原子提交，DEC-034）。
///
/// 任意项目不存在/已归档或任意写入失败时整批回滚，命令层不实现该规则。
/// 相同 `requestId` 的幂等重试由 Rust Core 在写事务内识别。
#[tauri::command]
pub async fn create_work_item_copies(
    app: tauri::AppHandle,
    input: CreateWorkItemCopiesRequest,
) -> Result<CreatedWorkItemCopies, CommandError> {
    run_work_item_command(app, move |context| {
        context.create_work_item_copies(&input.request_id, &input.title, &input.project_ids)
    })
    .await
}

/// 查看或编辑一项已有工作的请求。
///
/// 每个可空字段都必须显式出现：JSON `null` 表示清空。省略字段会被拒绝，避免误清空。
/// 字段必须出现。Serde 对裸 `Option` 会把缺省字段当成 `None`，这里用
/// `deserialize_with` 让缺省直接报错，只有显式 `null` 才表示清空。
fn deserialize_present_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateWorkItemRequest {
    pub id: String,
    pub title: String,
    #[serde(deserialize_with = "deserialize_present_option")]
    pub project_id: Option<String>,
    #[serde(deserialize_with = "deserialize_present_option")]
    pub importance: Option<i64>,
    #[serde(deserialize_with = "deserialize_present_option")]
    pub urgency: Option<i64>,
    #[serde(deserialize_with = "deserialize_present_option")]
    pub due_date: Option<String>,
    #[serde(deserialize_with = "deserialize_present_option")]
    pub description: Option<String>,
    #[serde(deserialize_with = "deserialize_present_option")]
    pub work_link: Option<String>,
}

/// 按稳定 ID 读取一项工作的完整字段。
#[tauri::command]
pub async fn get_work_item(app: tauri::AppHandle, id: String) -> Result<WorkItem, CommandError> {
    run_work_item_command(app, move |context| context.get_work_item(&id)).await
}

/// 保存一项已有工作的可编辑字段。不改变生命周期状态，也不改其他工作副本。
#[tauri::command]
pub async fn update_work_item(
    app: tauri::AppHandle,
    input: UpdateWorkItemRequest,
) -> Result<WorkItem, CommandError> {
    run_work_item_command(app, move |context| {
        context.update_work_item(
            &input.id,
            &WorkItemUpdate {
                title: input.title,
                project_id: input.project_id,
                importance: input.importance,
                urgency: input.urgency,
                due_date: input.due_date,
                description: input.description,
                work_link: input.work_link,
            },
        )
    })
    .await
}

/// 查询待安排工作事项（`lifecycle_status = 'pending'`，含未归属与已归档项目历史关联）。
#[tauri::command]
pub async fn list_pending_work_items(
    app: tauri::AppHandle,
) -> Result<Vec<PendingWorkItem>, CommandError> {
    run_work_item_command(app, |context| context.list_pending_work_items()).await
}

/// 用户明确完成、放弃或恢复一项工作。
///
/// `action` 只接受 `complete`、`abandon`、`restore`。暂时跳过和没做不是本命令。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransitionWorkItemRequest {
    pub id: String,
    pub action: String,
}

#[tauri::command]
pub async fn transition_work_item(
    app: tauri::AppHandle,
    input: TransitionWorkItemRequest,
) -> Result<WorkItem, CommandError> {
    run_work_item_command(app, move |context| {
        context.transition_work_item(&input.id, &input.action)
    })
    .await
}

/// 按稳定 ID 读取一项工作的状态历史。顺序由 Rust Core 决定。
#[tauri::command]
pub async fn list_work_item_history(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<WorkItemHistory>, CommandError> {
    run_work_item_command(app, move |context| context.list_work_item_history(&id)).await
}

/// 按一个合法生命周期状态读取工作事项，供界面找到离开待安排的记录。
#[tauri::command]
pub async fn list_work_items_by_status(
    app: tauri::AppHandle,
    status: String,
) -> Result<Vec<PendingWorkItem>, CommandError> {
    run_work_item_command(app, move |context| {
        context.list_work_items_by_status(&status)
    })
    .await
}

/// 新增子任务请求。标题由 Rust Core 负责 trim 与空值拒绝。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateSubtaskRequest {
    pub work_item_id: String,
    pub title: String,
}

/// 勾选或取消勾选子任务请求。
///
/// 父事项 ID 和子任务 ID 都必须出现；Rust Core 在写事务内按两个 ID 同时匹配。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetSubtaskCompletedRequest {
    pub work_item_id: String,
    pub id: String,
    pub completed: bool,
}

/// 删除子任务请求。
///
/// 父事项 ID 和子任务 ID 都必须出现；Rust Core 在写事务内按两个 ID 同时匹配。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteSubtaskRequest {
    pub work_item_id: String,
    pub id: String,
}

/// 读取一项工作的子任务清单。顺序由 Rust Core 决定。
#[tauri::command]
pub async fn list_subtasks(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<Subtask>, CommandError> {
    run_work_item_command(app, move |context| context.list_subtasks(&id)).await
}

/// 为一项工作追加子任务。子任务不改变父事项状态或状态历史。
#[tauri::command]
pub async fn create_subtask(
    app: tauri::AppHandle,
    input: CreateSubtaskRequest,
) -> Result<Subtask, CommandError> {
    run_work_item_command(app, move |context| {
        context.create_subtask(&input.work_item_id, &input.title)
    })
    .await
}

/// 勾选或取消勾选一条子任务。
#[tauri::command]
pub async fn set_subtask_completed(
    app: tauri::AppHandle,
    input: SetSubtaskCompletedRequest,
) -> Result<Subtask, CommandError> {
    run_work_item_command(app, move |context| {
        context.set_subtask_completed(&input.work_item_id, &input.id, input.completed)
    })
    .await
}

/// 删除一条子任务。父事项 ID 或子任务 ID 不匹配时返回稳定错误码。
#[tauri::command]
pub async fn delete_subtask(
    app: tauri::AppHandle,
    input: DeleteSubtaskRequest,
) -> Result<(), CommandError> {
    run_work_item_command(app, move |context| {
        context.delete_subtask(&input.work_item_id, &input.id)
    })
    .await
}

async fn run_work_item_command<T, F>(app: tauri::AppHandle, action: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&WorkItemContext) -> Result<T, WorkItemError> + Send + 'static,
{
    let context = app.state::<AppState>().work_item_context();

    tauri::async_runtime::spawn_blocking(move || action(&context))
        .await
        .map_err(|error| CommandError {
            code: "work-item-task-failed".to_string(),
            message: format!("工作事项命令任务执行失败：{error}"),
        })?
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use workmanager_core::{
        CreatedWorkItemCopies, PendingWorkItem, Subtask, WORK_ITEM_STATUS_PENDING, WorkItem,
        WorkItemHistory,
    };

    #[test]
    fn create_request_accepts_camel_case_null_and_missing_project_id() {
        let with_project: CreateWorkItemRequest = serde_json::from_value(json!({
            "title": "整理中核商品数据",
            "projectId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001"
        }))
        .expect("带项目请求");
        assert_eq!(with_project.title, "整理中核商品数据");
        assert_eq!(
            with_project.project_id.as_deref(),
            Some("9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001")
        );

        let unassigned_null: CreateWorkItemRequest =
            serde_json::from_value(json!({ "title": "未归属工作", "projectId": null }))
                .expect("projectId=null 请求");
        assert_eq!(unassigned_null.project_id, None);

        let unassigned_missing: CreateWorkItemRequest =
            serde_json::from_value(json!({ "title": "未归属工作" })).expect("缺省 projectId 请求");
        assert_eq!(unassigned_missing.project_id, None);
    }

    #[test]
    fn create_request_rejects_unknown_fields_and_snake_case() {
        assert!(
            serde_json::from_value::<CreateWorkItemRequest>(json!({
                "title": "虚构工作",
                "unexpected": true
            }))
            .is_err(),
            "请求 DTO 必须拒绝未知字段"
        );
        assert!(
            serde_json::from_value::<CreateWorkItemRequest>(json!({
                "title": "虚构工作",
                "project_id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001"
            }))
            .is_err(),
            "契约必须使用 camelCase projectId；snake_case 字段应被拒绝"
        );
        assert!(
            serde_json::from_value::<CreateWorkItemRequest>(json!({})).is_err(),
            "title 必填"
        );
    }

    /// Rust `WorkItem` 的 serde 输出字段必须与 TypeScript `WorkItemDto` 逐字段一致：
    /// 11 个 camelCase 字段，五个可空字段为 JSON null，禁止 snake_case 字段。
    #[test]
    fn created_work_item_serializes_full_camel_case_contract() {
        let work_item = WorkItem {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001".to_string(),
            project_id: None,
            title: "整理中核商品数据".to_string(),
            lifecycle_status: WORK_ITEM_STATUS_PENDING.to_string(),
            importance: None,
            urgency: None,
            due_date: None,
            description: None,
            work_link: None,
            created_at: "2026-11-19T10:00:00.000Z".to_string(),
            updated_at: "2026-11-19T10:00:00.000Z".to_string(),
        };
        let value = serde_json::to_value(&work_item).expect("序列化工作事项");
        let object = value.as_object().expect("工作事项 JSON 对象");

        let expected_keys = [
            "id",
            "projectId",
            "title",
            "lifecycleStatus",
            "importance",
            "urgency",
            "dueDate",
            "description",
            "workLink",
            "createdAt",
            "updatedAt",
        ];
        assert_eq!(
            object.len(),
            expected_keys.len(),
            "创建 DTO 必须只包含 11 个已定义字段"
        );
        for key in expected_keys {
            assert!(
                object.contains_key(key),
                "创建 DTO 必须包含字段 {key}；实际字段：{:?}",
                object.keys().collect::<Vec<_>>()
            );
        }
        for snake_case_key in [
            "project_id",
            "lifecycle_status",
            "due_date",
            "work_link",
            "created_at",
            "updated_at",
        ] {
            assert!(
                object.get(snake_case_key).is_none(),
                "创建 DTO 不得包含 snake_case 字段 {snake_case_key}"
            );
        }

        assert_eq!(value["projectId"], serde_json::Value::Null);
        assert_eq!(value["importance"], serde_json::Value::Null);
        assert_eq!(value["urgency"], serde_json::Value::Null);
        assert_eq!(value["dueDate"], serde_json::Value::Null);
        assert_eq!(value["description"], serde_json::Value::Null);
        assert_eq!(value["workLink"], serde_json::Value::Null);
        assert_eq!(value["lifecycleStatus"], "pending");
        assert_eq!(value["createdAt"], "2026-11-19T10:00:00.000Z");
        assert_eq!(value["updatedAt"], "2026-11-19T10:00:00.000Z");
    }

    /// 四个可空字段具有合法值时，序列化类型与字段名保持一致（数字/字符串）。
    #[test]
    fn created_work_item_serializes_optional_values_with_exact_contract() {
        let work_item = WorkItem {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001".to_string(),
            project_id: Some("3f0b8f28-5d5a-4f73-9a52-3a8a0f0f0000".to_string()),
            title: "关联项目的工作".to_string(),
            lifecycle_status: WORK_ITEM_STATUS_PENDING.to_string(),
            importance: Some(3),
            urgency: Some(5),
            due_date: Some("2026-12-31".to_string()),
            description: Some("虚构描述：已补齐可选字段".to_string()),
            work_link: Some("https://example.com/work".to_string()),
            created_at: "2026-11-19T10:00:00.000Z".to_string(),
            updated_at: "2026-11-19T10:00:00.000Z".to_string(),
        };
        let value = serde_json::to_value(&work_item).expect("序列化工作事项");
        assert_eq!(value.as_object().expect("对象").len(), 11);
        assert_eq!(value["importance"], 3);
        assert_eq!(value["urgency"], 5);
        assert_eq!(value["dueDate"], "2026-12-31");
        assert_eq!(value["description"], "虚构描述：已补齐可选字段");
        assert_eq!(value["workLink"], "https://example.com/work");
        assert_eq!(value["projectId"], "3f0b8f28-5d5a-4f73-9a52-3a8a0f0f0000");
        assert!(value["importance"].is_number(), "importance 必须是数字");
        assert!(value["urgency"].is_number(), "urgency 必须是数字");
    }

    #[test]
    fn pending_work_item_serializes_camel_case_and_null_project() {
        let pending = PendingWorkItem {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a002".to_string(),
            project_id: None,
            project_name: None,
            project_is_archived: false,
            title: "未归属工作".to_string(),
            lifecycle_status: WORK_ITEM_STATUS_PENDING.to_string(),
            created_at: "2026-11-19T10:00:00.000Z".to_string(),
            updated_at: "2026-11-19T10:00:00.000Z".to_string(),
        };
        let value = serde_json::to_value(&pending).expect("序列化待安排工作");
        assert_eq!(value["projectId"], serde_json::Value::Null);
        assert_eq!(value["projectName"], serde_json::Value::Null);
        assert_eq!(value["projectIsArchived"], false);
        assert_eq!(value["lifecycleStatus"], "pending");
        assert!(value.get("project_is_archived").is_none());
        assert_eq!(value.as_object().expect("对象").len(), 8);

        let archived = PendingWorkItem {
            project_id: Some("9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a003".to_string()),
            project_name: Some("虚构归档项目".to_string()),
            project_is_archived: true,
            ..pending
        };
        let archived_value = serde_json::to_value(&archived).expect("序列化归档项目关联");
        assert_eq!(
            archived_value["projectName"],
            serde_json::Value::String("虚构归档项目".to_string())
        );
        assert_eq!(archived_value["projectIsArchived"], true);
    }

    #[test]
    fn create_copies_request_accepts_camel_case_array() {
        let request: CreateWorkItemCopiesRequest = serde_json::from_value(json!({
            "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020",
            "title": "中核商品价格异常排查",
            "projectIds": ["project-a", "project-b"]
        }))
        .expect("合法批量创建请求");
        assert_eq!(request.request_id, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020");
        assert_eq!(request.title, "中核商品价格异常排查");
        assert_eq!(request.project_ids, vec!["project-a", "project-b"]);

        // “至少两个项目”属于 Rust Core 业务规则：命令层只校验结构，
        // 因此单元素数组在 serde 层是合法请求，必须在 Core 返回稳定错误码。
        let single: CreateWorkItemCopiesRequest = serde_json::from_value(json!({
            "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a021",
            "title": "单项目请求",
            "projectIds": ["project-a"]
        }))
        .expect("结构合法的单项目请求");
        assert_eq!(single.project_ids.len(), 1);
    }

    #[test]
    fn create_copies_request_rejects_invalid_shapes() {
        for invalid in [
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "projectIds": ["a", "b"] }),
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x" }),
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x", "projectIds": null }),
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x", "projectIds": "a,b" }),
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x", "projectIds": [1, 2] }),
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x", "projectIds": ["a", "b"], "extra": true }),
            json!({ "requestId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x", "project_ids": ["a", "b"] }),
            json!({ "title": "x", "projectIds": ["a", "b"] }),
            json!({ "requestId": null, "title": "x", "projectIds": ["a", "b"] }),
            json!({ "request_id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a020", "title": "x", "projectIds": ["a", "b"] }),
        ] {
            assert!(
                serde_json::from_value::<CreateWorkItemCopiesRequest>(invalid.clone()).is_err(),
                "非法批量创建请求必须被拒绝：{invalid}"
            );
        }
    }

    /// Rust `CreatedWorkItemCopies` 的 serde 输出必须恰好为 `{groupId, workItems}`，
    /// `workItems` 每项复用 `WorkItem` 的 11 字段 camelCase 契约。
    #[test]
    fn created_copies_serialize_full_camel_case_contract() {
        let first = WorkItem {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a010".to_string(),
            project_id: Some("11111111-1111-4111-8111-111111111111".to_string()),
            title: "中核商品价格异常排查".to_string(),
            lifecycle_status: WORK_ITEM_STATUS_PENDING.to_string(),
            importance: None,
            urgency: None,
            due_date: None,
            description: None,
            work_link: None,
            created_at: "2026-11-24T10:00:00.000Z".to_string(),
            updated_at: "2026-11-24T10:00:00.000Z".to_string(),
        };
        let second = WorkItem {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a011".to_string(),
            project_id: Some("22222222-2222-4222-8222-222222222222".to_string()),
            ..first.clone()
        };
        let response = CreatedWorkItemCopies {
            group_id: "33333333-3333-4333-8333-333333333333".to_string(),
            work_items: vec![first, second],
        };
        let value = serde_json::to_value(&response).expect("序列化批量创建结果");
        let object = value.as_object().expect("批量创建结果 JSON 对象");
        assert_eq!(object.len(), 2, "批量创建结果只能有两个字段");
        assert_eq!(value["groupId"], "33333333-3333-4333-8333-333333333333");
        assert!(value.get("group_id").is_none(), "禁止 snake_case 字段");
        let items = value["workItems"].as_array().expect("workItems 数组");
        assert_eq!(items.len(), 2);
        for item in items {
            let item_object = item.as_object().expect("工作副本对象");
            assert_eq!(item_object.len(), 11, "每个副本必须是 11 字段 WorkItem");
            assert_eq!(item["lifecycleStatus"], "pending");
            assert_eq!(item["importance"], serde_json::Value::Null);
            assert_eq!(item["urgency"], serde_json::Value::Null);
            assert_eq!(item["dueDate"], serde_json::Value::Null);
            assert_eq!(item["description"], serde_json::Value::Null);
            assert_eq!(item["workLink"], serde_json::Value::Null);
            assert!(item["projectId"].is_string());
        }
        assert_eq!(items[0]["id"], "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a010");
        assert_eq!(items[1]["id"], "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a011");
    }

    #[test]
    fn update_request_requires_explicit_nulls_and_camel_case() {
        let request: UpdateWorkItemRequest = serde_json::from_value(json!({
            "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "title": "修改后的工作",
            "projectId": null,
            "importance": 2,
            "urgency": null,
            "dueDate": "2026-12-31",
            "description": null,
            "workLink": "https://example.com/work"
        }))
        .expect("完整编辑请求");
        assert_eq!(request.importance, Some(2));
        assert_eq!(request.urgency, None);
        assert_eq!(
            request.work_link.as_deref(),
            Some("https://example.com/work")
        );

        assert!(
            serde_json::from_value::<UpdateWorkItemRequest>(json!({
                "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
                "title": "修改后的工作",
                "projectId": null,
                "urgency": null,
                "dueDate": null,
                "description": null,
                "workLink": null
            }))
            .is_err(),
            "省略 importance 不得被当成清空"
        );
        assert!(
            serde_json::from_value::<UpdateWorkItemRequest>(json!({
                "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
                "title": "修改后的工作",
                "projectId": null,
                "importance": null,
                "urgency": null,
                "dueDate": null,
                "description": null,
                "workLink": null,
                "lifecycleStatus": "completed"
            }))
            .is_err(),
            "编辑请求不得携带生命周期状态"
        );
    }

    #[test]
    fn transition_request_accepts_only_camel_case_actions() {
        let request: TransitionWorkItemRequest = serde_json::from_value(json!({
            "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "action": "abandon"
        }))
        .expect("合法状态动作");
        assert_eq!(request.action, "abandon");

        for invalid in [
            json!({ "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001" }),
            json!({ "action": "complete" }),
            json!({ "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "action": "complete", "lifecycleStatus": "completed" }),
            json!({ "work_item_id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "action": "complete" }),
        ] {
            assert!(
                serde_json::from_value::<TransitionWorkItemRequest>(invalid.clone()).is_err(),
                "非法状态动作请求必须被拒绝：{invalid}"
            );
        }
    }

    #[test]
    fn history_serializes_six_camel_case_fields() {
        let history = WorkItemHistory {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a090".to_string(),
            work_item_id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001".to_string(),
            event_type: "restored".to_string(),
            old_status: "abandoned".to_string(),
            new_status: "pending".to_string(),
            occurred_at: "2026-12-02T02:00:00.000Z".to_string(),
        };
        let value = serde_json::to_value(&history).expect("序列化状态历史");
        let object = value.as_object().expect("状态历史对象");
        assert_eq!(object.len(), 6);
        assert_eq!(value["workItemId"], "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001");
        assert_eq!(value["eventType"], "restored");
        assert_eq!(value["oldStatus"], "abandoned");
        assert_eq!(value["newStatus"], "pending");
        assert_eq!(value["occurredAt"], "2026-12-02T02:00:00.000Z");
        assert!(value.get("work_item_id").is_none());
        assert!(value.get("event_type").is_none());
    }

    #[test]
    fn subtask_serializes_four_camel_case_fields() {
        let subtask = Subtask {
            id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071".to_string(),
            work_item_id: "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001".to_string(),
            title: "核对虚构清单第一项".to_string(),
            is_completed: true,
        };
        let value = serde_json::to_value(&subtask).expect("序列化子任务");
        let object = value.as_object().expect("子任务对象");
        assert_eq!(object.len(), 4);
        assert_eq!(value["workItemId"], "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001");
        assert_eq!(value["title"], "核对虚构清单第一项");
        assert_eq!(value["isCompleted"], true);
        assert!(value.get("work_item_id").is_none());
        assert!(value.get("sort_order").is_none(), "排序号不进入 DTO");
    }

    #[test]
    fn subtask_requests_require_camel_case_and_reject_unknown_fields() {
        let create: CreateSubtaskRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "title": "新增虚构子任务"
        }))
        .expect("合法新增子任务请求");
        assert_eq!(create.title, "新增虚构子任务");

        let toggle: SetSubtaskCompletedRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071",
            "completed": false
        }))
        .expect("合法勾选请求");
        assert!(!toggle.completed);
        assert_eq!(toggle.work_item_id, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001");

        let delete: DeleteSubtaskRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071"
        }))
        .expect("合法删除请求");
        assert_eq!(delete.work_item_id, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001");
        assert_eq!(delete.id, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071");

        for invalid in [
            json!({ "work_item_id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "title": "x" }),
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "title": "x", "extra": true }),
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001" }),
        ] {
            assert!(
                serde_json::from_value::<CreateSubtaskRequest>(invalid.clone()).is_err(),
                "非法新增子任务请求必须被拒绝：{invalid}"
            );
        }
        for invalid in [
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071", "completed": "false" }),
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071" }),
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "completed": true }),
            json!({ "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071", "completed": true }),
            json!({ "work_item_id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071", "completed": true }),
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071", "completed": true, "extra": true }),
        ] {
            assert!(
                serde_json::from_value::<SetSubtaskCompletedRequest>(invalid.clone()).is_err(),
                "非法勾选请求必须被拒绝：{invalid}"
            );
        }
        for invalid in [
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001" }),
            json!({ "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071" }),
            json!({ "work_item_id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071" }),
            json!({ "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001", "id": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a071", "extra": true }),
        ] {
            assert!(
                serde_json::from_value::<DeleteSubtaskRequest>(invalid.clone()).is_err(),
                "非法删除子任务请求必须被拒绝：{invalid}"
            );
        }
    }

    #[test]
    fn command_error_maps_work_item_codes() {
        for (error, expected_code) in [
            (WorkItemError::EmptyTitle, "work-item-title-empty"),
            (WorkItemError::ProjectNotFound, "project-not-found"),
            (WorkItemError::ProjectArchived, "project-archived"),
            (
                WorkItemError::CopiesTooFewProjects,
                "work-item-copies-too-few",
            ),
            (
                WorkItemError::CopiesDuplicateProject,
                "work-item-copies-duplicate-project",
            ),
            (
                WorkItemError::InvalidCreateRequestId,
                "work-item-create-request-id-invalid",
            ),
            (
                WorkItemError::CreateRequestConflict,
                "work-item-create-request-conflict",
            ),
            (WorkItemError::NotFound, "work-item-not-found"),
            (
                WorkItemError::InvalidImportance,
                "work-item-importance-invalid",
            ),
            (WorkItemError::InvalidUrgency, "work-item-urgency-invalid"),
            (WorkItemError::InvalidDueDate, "work-item-due-date-invalid"),
            (
                WorkItemError::InvalidStatusTransition,
                "work-item-status-transition-invalid",
            ),
            (WorkItemError::SubtaskTitleEmpty, "subtask-title-empty"),
            (WorkItemError::SubtaskNotFound, "subtask-not-found"),
        ] {
            let command_error = CommandError::from(error);
            assert_eq!(command_error.code, expected_code);
            assert!(
                !command_error.message.contains("SELECT"),
                "错误消息不得包含 SQL"
            );
        }
    }
}
