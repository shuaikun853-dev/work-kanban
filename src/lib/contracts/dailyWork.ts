/**
 * M2 每日工作管理 IPC 契约（前端唯一每日工作数据契约来源）。
 *
 * 字段必须与 Rust 后端 serde camelCase 输出逐字段一致（docs/development/tasks/
 * M2-Daily-Work-Management.md「IPC / DTO 契约（前后端唯一契约，冻结）」）：
 * - `get_workspace_snapshot` / `plan_work_item` / `reorder_daily_plan` / `pin_work_item` /
 *   `unpin_work_item` / `reorder_pinned_work_items` / `set_focus_work_item` /
 *   `skip_focus_work_item`（携带点击时看到的 `workItemId`）成功返回 `WorkspaceSnapshotDto`；
 * - `append_work_log` 成功返回 `WorkLogDto`；
 * - `list_work_logs` 成功返回 `WorkLogDto[]`。
 *
 * 运行时严格契约（与 `bridge/dailyWorkValidation.ts` 一致）：
 * - 必填字段缺失、字段类型错误、未列出的额外字段一律拒绝；
 * - 可空字段必须输出 `null` 或合法值，不允许省略字段；
 * - 生命周期状态只接受 schema 中的五个合法值；
 * - `upcomingDays` 必须恰好 7 天，且为业务日期今天 + 1 … 今天 + 7；
 * - 同一快照内的动态列表 ID 必须唯一，前端用稳定业务 ID 作为 key；
 * - `pendingWorkItems` 复用既有 8 字段待安排 DTO（`contracts/workItems.ts`）。
 *
 * Rust Core 是业务规则与持久化状态的唯一权威来源：前端只缓存命令返回的只读快照，
 * 不自行构造或持久化业务状态（不写 localStorage / IndexedDB）。
 */

import type { PendingWorkItemDto } from './workItems';

// ---------------------------------------------------------------------------
// 命令名
// ---------------------------------------------------------------------------

export const GET_WORKSPACE_SNAPSHOT_COMMAND = 'get_workspace_snapshot' as const;
export const PLAN_WORK_ITEM_COMMAND = 'plan_work_item' as const;
export const REORDER_DAILY_PLAN_COMMAND = 'reorder_daily_plan' as const;
export const PIN_WORK_ITEM_COMMAND = 'pin_work_item' as const;
export const UNPIN_WORK_ITEM_COMMAND = 'unpin_work_item' as const;
export const REORDER_PINNED_WORK_ITEMS_COMMAND = 'reorder_pinned_work_items' as const;
export const SET_FOCUS_WORK_ITEM_COMMAND = 'set_focus_work_item' as const;
export const SKIP_FOCUS_WORK_ITEM_COMMAND = 'skip_focus_work_item' as const;
export const APPEND_WORK_LOG_COMMAND = 'append_work_log' as const;
export const LIST_WORK_LOGS_COMMAND = 'list_work_logs' as const;

// ---------------------------------------------------------------------------
// DTO
// ---------------------------------------------------------------------------

/**
 * 某日期计划中的一项（`daily_plan_items` 读回）。
 *
 * `workItemId` 在工作事项被删除后为 `null`，此时展示 `title` 快照；
 * `lifecycleStatus` 同样为 `null`。`id` 是每日计划项 ID，可稳定作为列表 key。
 */
export interface DailyPlanItemDto {
  readonly id: string;
  readonly workItemId: string | null;
  /** 事项仍在时展示当前标题；缺失时回退计划保存的标题快照。 */
  readonly title: string;
  readonly projectName: string | null;
  readonly importance: number | null;
  readonly urgency: number | null;
  readonly dueDate: string | null;
  readonly lifecycleStatus: string | null;
  readonly isPinned: boolean;
}

/** 未来某一天的计划（`upcomingDays` 恰好 7 天：今天+1 … 今天+7）。 */
export interface UpcomingDayDto {
  /** `YYYY-MM-DD`，Asia/Shanghai 业务日期。 */
  readonly date: string;
  readonly items: readonly DailyPlanItemDto[];
}

/** 唯一当前工作（`focus_state` 指针 + 工作事项当前字段）。 */
export interface CurrentWorkDto {
  /** 工作事项 ID。 */
  readonly id: string;
  readonly title: string;
  readonly projectName: string | null;
  readonly importance: number | null;
  readonly urgency: number | null;
  readonly dueDate: string | null;
  readonly lifecycleStatus: string;
  /** 指针最近变化时间，UTC RFC3339。 */
  readonly changedAt: string;
}

/** 今天明确完成的工作（按完成时间排序由 Rust Core 决定）。 */
export interface CompletedTodayItemDto {
  readonly id: string;
  readonly title: string;
  readonly projectName: string | null;
  readonly importance: number | null;
  readonly urgency: number | null;
  readonly dueDate: string | null;
  /** 完成事件时间，UTC RFC3339。 */
  readonly completedAt: string;
}

/** 待跟进事项（由未解决的 skipped 切换事件派生，按事项去重）。 */
export interface FollowUpItemDto {
  readonly workItemId: string;
  readonly title: string;
  readonly projectName: string | null;
  readonly lifecycleStatus: string;
  /** 最近一次被跳过的时间，UTC RFC3339。 */
  readonly lastSkippedAt: string;
  /** 该事项未解决的待补充事件数量，正整数。 */
  readonly pendingEventCount: number;
}

/** 全局优先级列表项（未开始 / 进行中；置顶优先，其余按评分降序）。 */
export interface GlobalPriorityItemDto {
  readonly id: string;
  readonly title: string;
  readonly projectName: string | null;
  readonly importance: number | null;
  readonly urgency: number | null;
  /** `importance + urgency`，未设置按 0 参与计算。 */
  readonly priorityScore: number;
  readonly lifecycleStatus: string;
  readonly dueDate: string | null;
  readonly isPinned: boolean;
  /** 置顶顺序，从 1 开始；未置顶为 `null`。 */
  readonly pinnedRank: number | null;
}

/** 一条追加式工作进度记录（只追加、不覆盖）。 */
export interface WorkLogDto {
  readonly id: string;
  readonly workItemId: string;
  /** 记录所属业务日期 `YYYY-MM-DD`（Asia/Shanghai）。 */
  readonly workDate: string;
  /** 做了什么；必填，去除首尾空白后非空。 */
  readonly whatDone: string;
  readonly currentProgress: string | null;
  readonly problem: string | null;
  readonly solution: string | null;
  readonly nextStep: string | null;
  /** 写入时间，UTC RFC3339。 */
  readonly createdAt: string;
}

/** 命令一次读回的权威工作区快照（工作总览 / 今日 / 未来 7 天 / 待安排的唯一数据来源）。 */
export interface WorkspaceSnapshotDto {
  /** 业务日期 `YYYY-MM-DD`（Asia/Shanghai）。 */
  readonly businessDate: string;
  readonly todayPlan: readonly DailyPlanItemDto[];
  /** 恰好 7 天：今天 + 1 … 今天 + 7。 */
  readonly upcomingDays: readonly UpcomingDayDto[];
  readonly currentWork: CurrentWorkDto | null;
  readonly completedToday: readonly CompletedTodayItemDto[];
  readonly followUps: readonly FollowUpItemDto[];
  readonly globalPriority: readonly GlobalPriorityItemDto[];
  /** 复用既有 8 字段待安排 DTO；排序由 Rust Core 决定（created_at DESC, id DESC）。 */
  readonly pendingWorkItems: readonly PendingWorkItemDto[];
}

// ---------------------------------------------------------------------------
// 请求参数
// ---------------------------------------------------------------------------

/** `append_work_log` 请求体。除 `whatDone` 外均为可选（为空时发送 `null`）。 */
export interface AppendWorkLogInput {
  readonly workItemId: string;
  readonly whatDone: string;
  readonly currentProgress: string | null;
  readonly problem: string | null;
  readonly solution: string | null;
  readonly nextStep: string | null;
}
