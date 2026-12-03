/**
 * T1-03 / T1-04 工作事项 IPC 契约（前端唯一工作事项数据契约来源）。
 *
 * 字段必须与 Rust 后端 serde camelCase 输出逐字段一致：
 * - 命令：`create_work_item` / `list_pending_work_items` / `create_work_item_copies` /
 *   `get_work_item` / `update_work_item` / `transition_work_item` / `list_work_item_history`
 * - 成功：`WorkItem`（创建、查看和保存返回，11 字段）、`PendingWorkItem`（待安排列表，8 字段）、
 *   `CreatedWorkItemCopies`（多项目批量创建，`{groupId, workItems}`）
 *   （crates/workmanager-core/src/work_items/model.rs）
 * - 失败：`IpcErrorPayload`（src-tauri/src/commands/mod.rs 的 CommandError）
 *
 * 运行时严格契约（与 `bridge/workItemValidation.ts` 一致）：
 * - DTO 必须包含下列全部字段；缺少任何字段都会被拒绝；
 * - 未列出的额外字段一律拒绝（不允许静默忽略未知字段）；
 * - `importance`、`urgency` 为 `null` 或 1–5 的整数；
 * - `dueDate`、`description`、`workLink` 为 `null` 或字符串；
 * - `workLink` 只保存和展示文本，不抓取链接、不读取页面、不上传；
 * - `lifecycleStatus` 在待安排列表和单条创建响应里只接受 `"pending"`；
 *   批量创建重试接受已保存的合法状态；
 * - 查看和保存返回已保存记录，接受 `pending`、`not_started`、`in_progress`、
 *   `completed`、`abandoned`；
 * - 批量创建响应数量必须与请求项目数一致，工作事项 ID 不重复。首次创建时副本为
 *   `pending`；同一请求重试可以带回后来流转的合法生命周期状态；
 * - 批量创建 `groupId` 必须与本次请求的 `requestId` 逐字相等（Rust Core 校验后直接
 *   复用请求标识作为创建组主键，合法但不同的 UUID 也是契约错误）；
 * - 批量创建的请求标题仍按 Unicode `White_Space` 规范化。响应副本是已保存记录：
 *   同一请求重试时保留后来的标题、项目或清空后的归属。规范化实现见
 *   `contracts/workItemTitle.ts`。
 *
 * 身份来源（创建组与工作事项不同，不得混淆）：
 * - 工作事项 ID 由 Rust Core 生成，前端禁止自行生成工作事项业务 ID；
 * - 批量创建组 ID（`groupId`）由客户端为一次逻辑创建操作生成规范 UUID `requestId`，
 *   Rust Core 在同一 `IMMEDIATE` 写事务内校验后直接复用为创建组主键。创建时的项目
 *   集合记在 `source_project_id`，不把 `requestId` 另存一列。
 *
 * 前端不直接访问 SQLite，也不在前端保存/模拟工作事项状态。
 */

export const CREATE_WORK_ITEM_COMMAND = 'create_work_item' as const;
export const CREATE_WORK_ITEM_COPIES_COMMAND = 'create_work_item_copies' as const;
export const LIST_PENDING_WORK_ITEMS_COMMAND = 'list_pending_work_items' as const;
export const GET_WORK_ITEM_COMMAND = 'get_work_item' as const;
export const UPDATE_WORK_ITEM_COMMAND = 'update_work_item' as const;
export const TRANSITION_WORK_ITEM_COMMAND = 'transition_work_item' as const;
export const LIST_WORK_ITEM_HISTORY_COMMAND = 'list_work_item_history' as const;
export const LIST_WORK_ITEMS_BY_STATUS_COMMAND = 'list_work_items_by_status' as const;
export const LIST_SUBTASKS_COMMAND = 'list_subtasks' as const;
export const CREATE_SUBTASK_COMMAND = 'create_subtask' as const;
export const SET_SUBTASK_COMPLETED_COMMAND = 'set_subtask_completed' as const;
export const DELETE_SUBTASK_COMMAND = 'delete_subtask' as const;

/** 用户明确发起的状态动作。跳过和没做不是这里的动作。 */
export const WORK_ITEM_ACTIONS = ['complete', 'abandon', 'restore'] as const;
export type WorkItemActionName = (typeof WORK_ITEM_ACTIONS)[number];

/** 生命周期状态全集，与 `work_items.lifecycle_status` 的 CHECK 约束一致。 */
export const WORK_ITEM_LIFECYCLE_STATUSES = [
  'pending',
  'not_started',
  'in_progress',
  'completed',
  'abandoned'
] as const;
export type WorkItemLifecycleStatus = (typeof WORK_ITEM_LIFECYCLE_STATUSES)[number];

/** T1-03 唯一会写入的生命周期状态：待安排。 */
export const WORK_ITEM_STATUS_PENDING = 'pending' as const;

/** 工作事项 DTO（对应 Rust `WorkItem`，serde camelCase，共 11 字段）。 */
export interface WorkItemDto {
  /** Rust Core 生成的稳定 UUID。 */
  readonly id: string;
  /** 未归属项目时为 `null`；后端不会返回缺省字段。 */
  readonly projectId: string | null;
  readonly title: string;
  readonly lifecycleStatus: string;
  /** 重要程度；未设置为 `null`，已设置为 1–5 的整数。 */
  readonly importance: number | null;
  /** 紧急程度；未设置为 `null`，已设置为 1–5 的整数。 */
  readonly urgency: number | null;
  /** 截止日期；未设置为 `null`，已设置为 `YYYY-MM-DD`。 */
  readonly dueDate: string | null;
  /** 描述；未设置为 `null`。 */
  readonly description: string | null;
  /** 工作链接；未设置为 `null`。只保存文本。 */
  readonly workLink: string | null;
  /** UTC RFC3339 时间字符串。 */
  readonly createdAt: string;
  /** UTC RFC3339 时间字符串。 */
  readonly updatedAt: string;
}

/** 工作事项列表项 DTO（对应 Rust `PendingWorkItem`，serde camelCase，共 8 字段）。 */
export interface PendingWorkItemDto {
  /** Rust Core 生成的稳定 UUID；作为 Svelte keyed each 的 key。 */
  readonly id: string;
  readonly projectId: string | null;
  /** 关联项目的名称；未归属项目时为 `null`。 */
  readonly projectName: string | null;
  /** 关联项目是否已归档；未归属项目时为 `false`。 */
  readonly projectIsArchived: boolean;
  readonly title: string;
  readonly lifecycleStatus: WorkItemLifecycleStatus;
  readonly createdAt: string;
  readonly updatedAt: string;
}

/**
 * `create_work_item` 请求体（对应 Rust `CreateWorkItemRequest`）。
 *
 * `projectId` 必须显式发送：未选择项目时发送 `null`，不要省略字段。
 */
export interface CreateWorkItemInput {
  readonly title: string;
  readonly projectId: string | null;
}

/**
 * `update_work_item` 请求体（对应 Rust `UpdateWorkItemRequest`）。
 *
 * 每个可空字段都必须显式发送：清空时发送 `null`，不要省略字段。
 * 本请求不包含生命周期状态；保存不会改变状态，也不会改其他项目副本。
 */
export interface UpdateWorkItemInput {
  readonly id: string;
  readonly title: string;
  readonly projectId: string | null;
  readonly importance: number | null;
  readonly urgency: number | null;
  readonly dueDate: string | null;
  readonly description: string | null;
  readonly workLink: string | null;
}

/**
 * `create_work_item_copies` 请求体（对应 Rust `CreateWorkItemCopiesRequest`）。
 *
 * - `requestId` 必须由客户端为一次逻辑创建操作生成**规范小写连字符 UUID**，并在 IPC/
 *   Bridge 结果不确定或用户重试时复用；成功确认后必须丢弃。Rust Core 在同一个
 *   `IMMEDIATE` 写事务内校验该标识并**直接复用**为创建组主键（`groupId`）实现幂等：
 *   相同 `requestId` + 相同创建标题 + 相同创建项目集合返回既有批次和已保存的副本；
 *   相同 `requestId` 不同原始参数返回稳定冲突；不同 `requestId` 可创建新的独立批次；
 * - `projectIds` 必须包含 2 个及以上不同项目；少于 2 个或重复项目由 Rust Core 拒绝；
 * - 项目顺序即返回 `workItems` 的顺序；前端不得自行去重后提交；
 * - `title` 由前端先按 `normalizeWorkItemTitle`（Unicode `White_Space`）规范化再提交，
 *   Rust Core 使用同一字符集合再次规范化并保存。
 */
export interface CreateWorkItemCopiesInput {
  readonly requestId: string;
  readonly title: string;
  readonly projectIds: readonly string[];
}

/**
 * `create_work_item_copies` 成功响应（对应 Rust `CreatedWorkItemCopies`）。
 *
 * - `groupId`：客户端本次请求的 `requestId`（规范 UUID）——Rust Core 校验后直接复用
 *   为 `work_item_creation_groups.id`，不是 Rust Core 新生成的 UUID；Bridge 必须验证
 *   `groupId === requestId`；
 * - `workItems`：数量与请求项目数一致；副本 ID 由 Rust Core 生成。
 *   首次创建时标题、项目和状态与当时写入的待安排副本一致。重试返回已保存的副本，
 *   可以保留后来的编辑，也可以保留后来流转的状态；
 * - 整批原子提交（DEC-034）：成功响应保证全部副本与成员关系已提交，不存在部分成功。
 */
export interface CreatedWorkItemCopiesDto {
  readonly groupId: string;
  readonly workItems: readonly WorkItemDto[];
}

/** `transition_work_item` 请求体。`action` 只能是完成、放弃或恢复。 */
export interface TransitionWorkItemInput {
  readonly id: string;
  readonly action: WorkItemActionName;
}

/**
 * 一条状态历史（对应 Rust `WorkItemHistory`，serde camelCase，共 6 字段）。
 *
 * 只追加。恢复记录不会替换原来的放弃记录。
 */
export interface WorkItemHistoryDto {
  readonly id: string;
  readonly workItemId: string;
  readonly eventType: string;
  readonly oldStatus: string;
  readonly newStatus: string;
  /** UTC RFC3339。展示时转换为 Asia/Shanghai。 */
  readonly occurredAt: string;
}

/**
 * 一条轻量子任务（对应 Rust `Subtask`，serde camelCase，共 4 字段）。
 *
 * 只属于一个工作事项。顺序由 Rust Core 按新增顺序返回，前端不得自行重排。
 * 勾选或取消只改 `isCompleted`；不改变父工作事项状态，也不产生状态历史。
 */
export interface SubtaskDto {
  readonly id: string;
  readonly workItemId: string;
  readonly title: string;
  readonly isCompleted: boolean;
}

/** `create_subtask` 请求体（对应 Rust `CreateSubtaskRequest`）。 */
export interface CreateSubtaskInput {
  readonly workItemId: string;
  readonly title: string;
}

/** `set_subtask_completed` 请求体（对应 Rust `SetSubtaskCompletedRequest`）。 */
export interface SetSubtaskCompletedInput {
  readonly workItemId: string;
  readonly id: string;
  readonly completed: boolean;
}

/** `delete_subtask` 请求体（对应 Rust `DeleteSubtaskRequest`）。 */
export interface DeleteSubtaskInput {
  readonly workItemId: string;
  readonly id: string;
}
