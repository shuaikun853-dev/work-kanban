//! M2 每日工作管理 Tauri 命令（typed IPC）。
//!
//! 安全边界（AGENTS.md / TD 6.1）：
//! - 只暴露明确的业务命令，不提供任意 SQL、任意文件读写或任意命令执行接口；
//! - 命令层只做参数转发、阻塞线程调度和错误 DTO 转换，不实现业务规则；
//! - 业务规则（日期/顺序/当前工作唯一性/置顶/进度追加）与事务在 `workmanager-core` 中执行，
//!   SQLite 连接不会进入前端；
//! - 所有命令都是 `async` + `spawn_blocking`：SQLite 操作在阻塞线程池执行，不阻塞 UI 主线程。

use serde::Deserialize;
use tauri::Manager;
use workmanager_core::{WorkLog, WorkspaceSnapshot};

use super::CommandError;
use crate::app_state::{AppState, DailyWorkContext};

/// 安排工作日期的请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanWorkItemRequest {
    pub work_item_id: String,
    pub work_date: String,
}

/// 保存每日计划顺序的请求。`itemIds` 必须恰好包含当天全部计划项。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReorderDailyPlanRequest {
    pub work_date: String,
    pub item_ids: Vec<String>,
}

/// 置顶/取消置顶请求。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkItemIdRequest {
    pub id: String,
}

/// 暂时跳过当前工作的请求：`workItemId` 是用户点击跳过时看到的当前工作 ID。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkipFocusWorkItemRequest {
    pub work_item_id: String,
}

/// 保存置顶顺序的请求。`ids` 必须恰好包含当前全部置顶事项。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReorderPinnedRequest {
    pub ids: Vec<String>,
}

/// 追加工作进度记录的请求。
///
/// “做了什么”必填；其余字段可省略或显式 `null`，空白按未填写处理。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppendWorkLogRequest {
    pub work_item_id: String,
    pub what_done: String,
    #[serde(default)]
    pub current_progress: Option<String>,
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default)]
    pub solution: Option<String>,
    #[serde(default)]
    pub next_step: Option<String>,
}

/// 四个页面共用的权威快照。
#[tauri::command]
pub async fn get_workspace_snapshot(
    app: tauri::AppHandle,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, |context| context.snapshot()).await
}

/// 把一项工作安排到某个工作日期（今天或以后）。
#[tauri::command]
pub async fn plan_work_item(
    app: tauri::AppHandle,
    input: PlanWorkItemRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| {
        context.plan_work_item(&input.work_item_id, &input.work_date)
    })
    .await
}

/// 保存某个工作日期的计划顺序；只影响该日期。
#[tauri::command]
pub async fn reorder_daily_plan(
    app: tauri::AppHandle,
    input: ReorderDailyPlanRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| {
        context.reorder_daily_plan(&input.work_date, &input.item_ids)
    })
    .await
}

/// 手动置顶一项未开始/进行中工作。
#[tauri::command]
pub async fn pin_work_item(
    app: tauri::AppHandle,
    input: WorkItemIdRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| context.pin_work_item(&input.id)).await
}

/// 取消一项工作的手动置顶。
#[tauri::command]
pub async fn unpin_work_item(
    app: tauri::AppHandle,
    input: WorkItemIdRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| context.unpin_work_item(&input.id)).await
}

/// 保存置顶顺序。
#[tauri::command]
pub async fn reorder_pinned_work_items(
    app: tauri::AppHandle,
    input: ReorderPinnedRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| {
        context.reorder_pinned_work_items(&input.ids)
    })
    .await
}

/// 开始或切换当前工作；原工作保持原状态。
#[tauri::command]
pub async fn set_focus_work_item(
    app: tauri::AppHandle,
    input: WorkItemIdRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| context.set_focus_work_item(&input.id)).await
}

/// 暂时跳过当前工作：清空当前工作指针，原工作保持进行中并进入待跟进。
///
/// 携带点击时看到的当前工作 ID；期间当前工作已被切换/结束时返回
/// `focus-work-item-changed`，不误跳其他工作。
#[tauri::command]
pub async fn skip_focus_work_item(
    app: tauri::AppHandle,
    input: SkipFocusWorkItemRequest,
) -> Result<WorkspaceSnapshot, CommandError> {
    run_daily_work_command(app, move |context| {
        context.skip_focus_work_item(&input.work_item_id)
    })
    .await
}

/// 追加一条工作进度记录；只追加，不覆盖历史。
#[tauri::command]
pub async fn append_work_log(
    app: tauri::AppHandle,
    input: AppendWorkLogRequest,
) -> Result<WorkLog, CommandError> {
    run_daily_work_command(app, move |context| {
        context.append_work_log(&workmanager_core::WorkLogDraft {
            work_item_id: input.work_item_id,
            what_done: input.what_done,
            current_progress: input.current_progress,
            problem: input.problem,
            solution: input.solution,
            next_step: input.next_step,
        })
    })
    .await
}

/// 按追加顺序读取一项工作的全部进度记录。
#[tauri::command]
pub async fn list_work_logs(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<WorkLog>, CommandError> {
    run_daily_work_command(app, move |context| context.list_work_logs(&id)).await
}

async fn run_daily_work_command<T, F>(app: tauri::AppHandle, action: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&DailyWorkContext) -> Result<T, workmanager_core::DailyWorkError> + Send + 'static,
{
    let context = app.state::<AppState>().daily_work_context();

    tauri::async_runtime::spawn_blocking(move || action(&context))
        .await
        .map_err(|error| CommandError {
            code: "daily-work-task-failed".to_string(),
            message: format!("每日工作命令任务执行失败：{error}"),
        })?
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use workmanager_core::{
        CompletedTodayItem, CurrentWork, DailyPlanItem, DailyWorkError, FollowUpItem,
        GlobalPriorityItem, UpcomingDay, WorkLog, WorkspaceSnapshot,
    };

    #[test]
    fn plan_request_requires_camel_case_and_known_fields() {
        let request: PlanWorkItemRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "workDate": "2026-12-04"
        }))
        .expect("合法安排日期请求");
        assert_eq!(request.work_item_id, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001");
        assert_eq!(request.work_date, "2026-12-04");

        for invalid in [
            json!({ "work_item_id": "x", "workDate": "2026-12-04" }),
            json!({ "workItemId": "x", "work_date": "2026-12-04" }),
            json!({ "workItemId": "x" }),
            json!({ "workItemId": "x", "workDate": "2026-12-04", "extra": true }),
        ] {
            assert!(
                serde_json::from_value::<PlanWorkItemRequest>(invalid.clone()).is_err(),
                "非法安排日期请求必须被拒绝：{invalid}"
            );
        }
    }

    #[test]
    fn reorder_requests_accept_arrays_and_reject_unknown_fields() {
        let daily: ReorderDailyPlanRequest = serde_json::from_value(json!({
            "workDate": "2026-12-04",
            "itemIds": ["plan-a", "plan-b"]
        }))
        .expect("合法每日顺序请求");
        assert_eq!(daily.item_ids, vec!["plan-a", "plan-b"]);

        let pinned: ReorderPinnedRequest = serde_json::from_value(json!({
            "ids": ["work-b", "work-a"]
        }))
        .expect("合法置顶顺序请求");
        assert_eq!(pinned.ids, vec!["work-b", "work-a"]);

        assert!(
            serde_json::from_value::<ReorderDailyPlanRequest>(json!({
                "workDate": "2026-12-04",
                "item_ids": []
            }))
            .is_err(),
            "每日顺序请求必须使用 camelCase"
        );
        assert!(
            serde_json::from_value::<ReorderPinnedRequest>(json!({
                "ids": [],
                "extra": true
            }))
            .is_err(),
            "置顶顺序请求拒绝未知字段"
        );
    }

    #[test]
    fn append_work_log_request_allows_optional_fields_and_rejects_wrong_types() {
        let request: AppendWorkLogRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "whatDone": "核对虚构清单",
            "currentProgress": "完成一半",
            "problem": null,
            "solution": null,
            "nextStep": "明天继续"
        }))
        .expect("完整进度请求");
        assert_eq!(request.what_done, "核对虚构清单");
        assert_eq!(request.current_progress.as_deref(), Some("完成一半"));
        assert_eq!(request.problem, None);
        assert_eq!(request.next_step.as_deref(), Some("明天继续"));

        let minimal: AppendWorkLogRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001",
            "whatDone": "只填写做了什么"
        }))
        .expect("可省略可选字段");
        assert_eq!(minimal.current_progress, None);

        for invalid in [
            json!({ "workItemId": "x" }),
            json!({ "whatDone": "缺少事项" }),
            json!({ "workItemId": "x", "whatDone": "内容", "currentProgress": 3 }),
            json!({ "workItemId": "x", "whatDone": "内容", "extra": true }),
            json!({ "work_item_id": "x", "what_done": "内容" }),
        ] {
            assert!(
                serde_json::from_value::<AppendWorkLogRequest>(invalid.clone()).is_err(),
                "非法进度请求必须被拒绝：{invalid}"
            );
        }
    }

    #[test]
    fn skip_focus_request_requires_camel_case_work_item_id() {
        let request: SkipFocusWorkItemRequest = serde_json::from_value(json!({
            "workItemId": "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001"
        }))
        .expect("合法跳过请求");
        assert_eq!(request.work_item_id, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001");

        for invalid in [
            json!({}),
            json!({ "work_item_id": "x" }),
            json!({ "id": "x" }),
            json!({ "workItemId": 3 }),
            json!({ "workItemId": "x", "extra": true }),
        ] {
            assert!(
                serde_json::from_value::<SkipFocusWorkItemRequest>(invalid.clone()).is_err(),
                "非法跳过请求必须被拒绝：{invalid}"
            );
        }
    }

    fn sample_snapshot() -> WorkspaceSnapshot {
        WorkspaceSnapshot {
            business_date: "2026-12-04".to_string(),
            today_plan: vec![DailyPlanItem {
                id: "plan-item-1".to_string(),
                work_item_id: Some("work-1".to_string()),
                title: "虚构今日计划".to_string(),
                project_name: None,
                importance: Some(3),
                urgency: Some(2),
                due_date: None,
                lifecycle_status: Some("not_started".to_string()),
                is_pinned: false,
            }],
            upcoming_days: vec![UpcomingDay {
                date: "2026-12-05".to_string(),
                items: vec![],
            }],
            current_work: Some(CurrentWork {
                id: "work-1".to_string(),
                title: "虚构当前工作".to_string(),
                project_name: None,
                importance: Some(3),
                urgency: Some(2),
                due_date: None,
                lifecycle_status: "in_progress".to_string(),
                changed_at: "2026-12-04T01:00:00.000Z".to_string(),
            }),
            completed_today: vec![CompletedTodayItem {
                id: "work-2".to_string(),
                title: "虚构今日完成".to_string(),
                project_name: None,
                importance: None,
                urgency: None,
                due_date: None,
                completed_at: "2026-12-04T02:00:00.000Z".to_string(),
            }],
            follow_ups: vec![FollowUpItem {
                work_item_id: "work-3".to_string(),
                title: "虚构待跟进".to_string(),
                project_name: None,
                lifecycle_status: "in_progress".to_string(),
                last_skipped_at: "2026-12-04T03:00:00.000Z".to_string(),
                pending_event_count: 1,
            }],
            global_priority: vec![GlobalPriorityItem {
                id: "work-1".to_string(),
                title: "虚构当前工作".to_string(),
                project_name: None,
                importance: Some(3),
                urgency: Some(2),
                priority_score: 5,
                lifecycle_status: "in_progress".to_string(),
                due_date: None,
                is_pinned: false,
                pinned_rank: None,
            }],
            pending_work_items: vec![],
        }
    }

    /// 快照 serde 输出必须恰好 8 个 camelCase 字段，且嵌套结构逐字段一致。
    #[test]
    fn workspace_snapshot_serializes_exact_camel_case_contract() {
        let value = serde_json::to_value(sample_snapshot()).expect("序列化快照");
        let object = value.as_object().expect("快照对象");
        let expected_keys = [
            "businessDate",
            "todayPlan",
            "upcomingDays",
            "currentWork",
            "completedToday",
            "followUps",
            "globalPriority",
            "pendingWorkItems",
        ];
        assert_eq!(object.len(), expected_keys.len());
        for key in expected_keys {
            assert!(object.contains_key(key), "快照缺少字段 {key}");
        }
        assert!(value.get("business_date").is_none());

        let plan_item = &value["todayPlan"][0];
        assert_eq!(plan_item.as_object().expect("计划项").len(), 9);
        assert_eq!(plan_item["workItemId"], "work-1");
        assert_eq!(plan_item["title"], "虚构今日计划");
        assert_eq!(plan_item["projectName"], serde_json::Value::Null);
        assert_eq!(plan_item["lifecycleStatus"], "not_started");
        assert_eq!(plan_item["isPinned"], false);

        let current = &value["currentWork"];
        assert_eq!(current.as_object().expect("当前工作").len(), 8);
        assert_eq!(current["title"], "虚构当前工作");
        assert_eq!(current["changedAt"], "2026-12-04T01:00:00.000Z");
        assert_eq!(
            value["completedToday"][0]
                .as_object()
                .expect("完成项")
                .len(),
            7
        );
        assert_eq!(value["followUps"][0].as_object().expect("待跟进").len(), 6);
        assert_eq!(
            value["globalPriority"][0]
                .as_object()
                .expect("全局优先级")
                .len(),
            10
        );
        assert_eq!(
            value["upcomingDays"][0]
                .as_object()
                .expect("未来一天")
                .len(),
            2
        );
    }

    #[test]
    fn work_log_serializes_nine_camel_case_fields() {
        let log = WorkLog {
            id: "log-1".to_string(),
            work_item_id: "work-1".to_string(),
            work_date: "2026-12-04".to_string(),
            what_done: "虚构进度正文".to_string(),
            current_progress: None,
            problem: None,
            solution: None,
            next_step: Some("下一步".to_string()),
            created_at: "2026-12-04T04:00:00.000Z".to_string(),
        };
        let value = serde_json::to_value(&log).expect("序列化进度记录");
        let object = value.as_object().expect("进度对象");
        assert_eq!(object.len(), 9);
        assert_eq!(value["workItemId"], "work-1");
        assert_eq!(value["workDate"], "2026-12-04");
        assert_eq!(value["whatDone"], "虚构进度正文");
        assert_eq!(value["currentProgress"], serde_json::Value::Null);
        assert_eq!(value["nextStep"], "下一步");
        assert_eq!(value["createdAt"], "2026-12-04T04:00:00.000Z");
        assert!(value.get("what_done").is_none());
    }

    #[test]
    fn command_error_maps_daily_work_codes() {
        for (error, expected_code) in [
            (DailyWorkError::InvalidWorkDate, "daily-work-date-invalid"),
            (
                DailyWorkError::DuplicatePlanItem,
                "daily-plan-item-duplicate",
            ),
            (DailyWorkError::PlanNotFound, "daily-plan-not-found"),
            (DailyWorkError::PlanOrderInvalid, "daily-plan-order-invalid"),
            (DailyWorkError::FocusNoCurrent, "focus-no-current"),
            (
                DailyWorkError::FocusWorkItemChanged,
                "focus-work-item-changed",
            ),
            (DailyWorkError::FocusItemInvalid, "focus-item-invalid"),
            (
                DailyWorkError::PinStatusInvalid,
                "work-item-pin-status-invalid",
            ),
            (
                DailyWorkError::PinOrderInvalid,
                "work-item-pin-order-invalid",
            ),
            (DailyWorkError::WorkLogEmpty, "work-log-empty"),
            (
                DailyWorkError::WorkLogStatusInvalid,
                "work-log-status-invalid",
            ),
        ] {
            let command_error = CommandError::from(error);
            assert_eq!(command_error.code, expected_code);
            assert!(!command_error.message.contains("SELECT"));
        }
    }
}
