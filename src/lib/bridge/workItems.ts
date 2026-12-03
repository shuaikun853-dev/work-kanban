/**
 * 工作事项 Tauri Bridge：类型安全地封装
 * `create_work_item` / `create_work_item_copies` / `list_pending_work_items` /
 * `list_work_items_by_status` / `get_work_item` / `update_work_item` /
 * `transition_work_item` / `list_work_item_history`。
 *
 * 职责：
 * - 只调用明确的业务命令，不提供任意 SQL / 任意文件读写入口；
 * - 防御式解析 Tauri invoke 失败载荷，统一转换为 `WorkItemIpcError`；
 * - 对成功返回值做运行时契约校验（`workItemValidation.ts`），拒绝后端字段漂移；
 * - 批量创建响应校验必须带上完整请求上下文：`groupId` 必须等于请求 `requestId`
 *   （Rust 直接复用请求标识作为创建组主键）。副本数量与请求项目数一致。
 *   返回的是已保存副本，重试时可以保留后来的标题、项目或清空后的归属；
 * - 不缓存、不持久化工作事项业务状态（Rust Core 是唯一权威来源）。
 */

import { invoke, isTauri } from '@tauri-apps/api/core';

import type { IpcErrorPayload } from '../contracts/ipc';
import {
  CREATE_SUBTASK_COMMAND,
  CREATE_WORK_ITEM_COMMAND,
  CREATE_WORK_ITEM_COPIES_COMMAND,
  DELETE_SUBTASK_COMMAND,
  GET_WORK_ITEM_COMMAND,
  LIST_PENDING_WORK_ITEMS_COMMAND,
  LIST_SUBTASKS_COMMAND,
  LIST_WORK_ITEM_HISTORY_COMMAND,
  LIST_WORK_ITEMS_BY_STATUS_COMMAND,
  SET_SUBTASK_COMPLETED_COMMAND,
  TRANSITION_WORK_ITEM_COMMAND,
  UPDATE_WORK_ITEM_COMMAND
} from '../contracts/workItems';
import type {
  CreateSubtaskInput,
  CreateWorkItemCopiesInput,
  CreateWorkItemInput,
  CreatedWorkItemCopiesDto,
  DeleteSubtaskInput,
  PendingWorkItemDto,
  SetSubtaskCompletedInput,
  SubtaskDto,
  TransitionWorkItemInput,
  UpdateWorkItemInput,
  WorkItemDto,
  WorkItemHistoryDto,
  WorkItemLifecycleStatus
} from '../contracts/workItems';
import {
  WorkItemIpcError,
  parseCreatedWorkItemCopies,
  parsePendingWorkItemList,
  parseStoredWorkItem,
  parseSubtask,
  parseSubtaskList,
  parseWorkItem,
  parseWorkItemHistoryList,
  parseWorkItemListByStatus
} from './workItemValidation';

export {
  WorkItemIpcError,
  parseCreatedWorkItemCopies,
  parsePendingWorkItemList,
  parseStoredWorkItem,
  parseSubtask,
  parseSubtaskList,
  parseWorkItem,
  parseWorkItemHistoryList,
  parseWorkItemListByStatus
};

const COMMAND_FAILED_CODE = 'ipc-command-failed';
const UNKNOWN_IPC_ERROR_CODE = 'ipc-unknown-error';
const TAURI_UNAVAILABLE_CODE = 'tauri-runtime-unavailable';

/** 创建工作事项；`projectId` 必须显式传 `null` 表示未归属项目。 */
export async function createWorkItem(
  title: string,
  projectId: string | null
): Promise<WorkItemDto> {
  ensureDesktopRuntime();
  const input: CreateWorkItemInput = { title, projectId };
  const raw = await invokeWorkItemCommand(CREATE_WORK_ITEM_COMMAND, { input });
  return parseWorkItem(raw);
}

/**
 * 为多个项目批量创建互相独立的工作事项副本（整批原子提交，DEC-034）。
 *
 * - `requestId` 是调用方为一次逻辑创建操作生成的规范小写连字符 UUID；同一次操作在 IPC
 *   失败、Bridge 解析失败或用户重试时必须复用，成功确认后才可丢弃；Rust Core 直接把它
 *   作为创建组主键，因此响应 `groupId` 必须与本次 `requestId` 逐字相等；
 * - `projectIds` 必须包含 2 个及以上不同项目；少于 2 个或重复项目由 Rust Core 拒绝；
 * - 响应必须通过严格运行时契约校验（groupId == requestId、数量与请求项目数一致、
 *   ID 唯一）。首次创建的副本是 pending；同一请求重试可以带回后来的合法状态。
 *   标题和项目按已保存的副本返回；
 * - 任一项目不存在/已归档时后端整批失败，不会返回部分成功。
 */
export async function createWorkItemCopies(
  requestId: string,
  title: string,
  projectIds: readonly string[]
): Promise<CreatedWorkItemCopiesDto> {
  ensureDesktopRuntime();
  const input: CreateWorkItemCopiesInput = {
    requestId,
    title,
    projectIds: [...projectIds]
  };
  const raw = await invokeWorkItemCommand(CREATE_WORK_ITEM_COPIES_COMMAND, { input });
  return parseCreatedWorkItemCopies(raw, { requestId, title, projectIds });
}

/** 按稳定 ID 读取一项工作的完整字段。 */
export async function getWorkItem(id: string): Promise<WorkItemDto> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(GET_WORK_ITEM_COMMAND, { id });
  return parseStoredWorkItem(raw);
}

/**
 * 保存一项已有工作的可编辑字段。
 *
 * 可空字段必须显式为 `null` 或值。返回值是数据库读回的最终记录。
 * 本命令不修改生命周期状态，也不修改其他工作副本。
 */
export async function updateWorkItem(input: UpdateWorkItemInput): Promise<WorkItemDto> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(UPDATE_WORK_ITEM_COMMAND, { input });
  return parseStoredWorkItem(raw);
}

/** 用户明确完成、放弃或恢复。返回数据库读回的事项，不在这里改字段。 */
export async function transitionWorkItem(input: TransitionWorkItemInput): Promise<WorkItemDto> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(TRANSITION_WORK_ITEM_COMMAND, { input });
  return parseStoredWorkItem(raw);
}

/** 读取一项工作的状态历史。顺序保持后端返回的旧到新。 */
export async function listWorkItemHistory(id: string): Promise<WorkItemHistoryDto[]> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(LIST_WORK_ITEM_HISTORY_COMMAND, { id });
  return parseWorkItemHistoryList(raw, id);
}

/** 查询待安排工作事项（排序由 Rust Core 决定：created_at DESC, id DESC）。 */
export async function listPendingWorkItems(): Promise<PendingWorkItemDto[]> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(LIST_PENDING_WORK_ITEMS_COMMAND);
  return parsePendingWorkItemList(raw);
}

/**
 * 按一个合法生命周期状态查询工作事项，供「查看 / 编辑」找到离开待安排的记录。
 * 状态由 Rust Core 再次校验；响应里每个条目必须与查询状态一致。
 */
export async function listWorkItemsByStatus(
  status: WorkItemLifecycleStatus
): Promise<PendingWorkItemDto[]> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(LIST_WORK_ITEMS_BY_STATUS_COMMAND, { status });
  return parseWorkItemListByStatus(raw, status);
}

/** 读取一项工作的子任务清单。顺序保持后端返回的新增顺序。 */
export async function listSubtasks(workItemId: string): Promise<SubtaskDto[]> {
  ensureDesktopRuntime();
  const raw = await invokeWorkItemCommand(LIST_SUBTASKS_COMMAND, { id: workItemId });
  return parseSubtaskList(raw, workItemId);
}

/** 为一项工作追加子任务。返回数据库读回的记录。 */
export async function createSubtask(
  workItemId: string,
  title: string
): Promise<SubtaskDto> {
  ensureDesktopRuntime();
  const input: CreateSubtaskInput = { workItemId, title };
  const raw = await invokeWorkItemCommand(CREATE_SUBTASK_COMMAND, { input });
  return parseSubtask(raw, workItemId);
}

/** 勾选或取消勾选一条子任务。父事项 ID 与子任务 ID 一起交给 Rust 核对归属。 */
export async function setSubtaskCompleted(
  workItemId: string,
  id: string,
  completed: boolean
): Promise<SubtaskDto> {
  ensureDesktopRuntime();
  const input: SetSubtaskCompletedInput = { workItemId, id, completed };
  const raw = await invokeWorkItemCommand(SET_SUBTASK_COMPLETED_COMMAND, { input });
  return parseSubtask(raw, workItemId);
}

/** 删除一条子任务。父事项 ID 与子任务 ID 一起交给 Rust 核对归属。 */
export async function deleteSubtask(workItemId: string, id: string): Promise<void> {
  ensureDesktopRuntime();
  const input: DeleteSubtaskInput = { workItemId, id };
  await invokeWorkItemCommand(DELETE_SUBTASK_COMMAND, { input });
}

async function invokeWorkItemCommand(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (cause: unknown) {
    throw toWorkItemIpcError(cause);
  }
}

function ensureDesktopRuntime(): void {
  if (!isTauri()) {
    throw new WorkItemIpcError(
      TAURI_UNAVAILABLE_CODE,
      '当前页面不在 Tauri 桌面窗口内运行，无法调用本机工作事项命令。请使用 `npm run tauri dev` 启动应用，或打开打包后的 WorkManager。'
    );
  }
}

function toWorkItemIpcError(cause: unknown): WorkItemIpcError {
  if (cause instanceof WorkItemIpcError) {
    return cause;
  }

  const payload = readIpcErrorPayload(cause);
  if (payload !== null) {
    return new WorkItemIpcError(payload.code, payload.message);
  }

  const serialized = stringifyUnknown(cause);
  return new WorkItemIpcError(
    UNKNOWN_IPC_ERROR_CODE,
    serialized === null
      ? '调用工作事项命令时发生未知错误，且无法读取错误详情。'
      : `调用工作事项命令时发生未知错误：${serialized}`
  );
}

function readIpcErrorPayload(cause: unknown): IpcErrorPayload | null {
  if (typeof cause === 'string') {
    const text = cause.trim();
    if (text.length === 0) {
      return null;
    }
    const parsed = parseJsonRecord(text);
    if (parsed !== null) {
      const nested = readIpcErrorPayload(parsed);
      return nested ?? { code: COMMAND_FAILED_CODE, message: text };
    }
    return { code: COMMAND_FAILED_CODE, message: text };
  }

  if (cause instanceof Error) {
    const message = cause.message.trim();
    return message.length > 0 ? { code: COMMAND_FAILED_CODE, message } : null;
  }

  if (isRecord(cause)) {
    const code = readNonEmptyString(cause.code);
    const message = readNonEmptyString(cause.message);
    if (code !== null && message !== null) {
      return { code, message };
    }
    if (code !== null) {
      return { code, message: '后端返回了错误码，但没有提供可读的错误消息。' };
    }
    if (message !== null) {
      return { code: COMMAND_FAILED_CODE, message };
    }
  }

  return null;
}

function parseJsonRecord(text: string): Record<string, unknown> | null {
  const trimmed = text.trim();
  if (!trimmed.startsWith('{') || !trimmed.endsWith('}')) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return isRecord(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function stringifyUnknown(value: unknown): string | null {
  if (value === undefined) {
    return null;
  }
  try {
    const text: unknown = JSON.stringify(value);
    return typeof text === 'string' ? text : null;
  } catch {
    return null;
  }
}

function readNonEmptyString(value: unknown): string | null {
  if (typeof value !== 'string') {
    return null;
  }
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}
