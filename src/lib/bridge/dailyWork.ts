/**
 * 每日工作 Tauri Bridge：类型安全地封装 M2 的十个每日工作命令。
 *
 * 职责：
 * - 只调用任务说明中冻结的明确业务命令，不提供任意 SQL / 任意文件读写入口；
 * - 防御式解析 Tauri invoke 失败载荷，统一转换为 `DailyWorkIpcError`；
 * - 对成功返回值做严格运行时契约校验（`dailyWorkValidation.ts`），拒绝后端字段漂移；
 * - 对发往 Rust Core 的请求做最小防御式校验（空 ID、非法日期、空进度记录）；
 * - 不缓存、不持久化任何业务状态：Rust Core 是唯一权威来源，成功返回的只读快照
 *   由页面共享 store 缓存，失败不伪造业务状态。
 */

import { invoke, isTauri } from '@tauri-apps/api/core';

import type { IpcErrorPayload } from '../contracts/ipc';
import {
  APPEND_WORK_LOG_COMMAND,
  GET_WORKSPACE_SNAPSHOT_COMMAND,
  LIST_WORK_LOGS_COMMAND,
  PIN_WORK_ITEM_COMMAND,
  PLAN_WORK_ITEM_COMMAND,
  REORDER_DAILY_PLAN_COMMAND,
  REORDER_PINNED_WORK_ITEMS_COMMAND,
  SET_FOCUS_WORK_ITEM_COMMAND,
  SKIP_FOCUS_WORK_ITEM_COMMAND,
  UNPIN_WORK_ITEM_COMMAND
} from '../contracts/dailyWork';
import type { AppendWorkLogInput, WorkLogDto, WorkspaceSnapshotDto } from '../contracts/dailyWork';
import {
  DAILY_WORK_CONTRACT_VIOLATION_CODE,
  DailyWorkIpcError,
  expectOrderedIds,
  expectPlanDate,
  expectWorkItemId,
  normalizeAppendWorkLogInput,
  parseWorkLog,
  parseWorkLogList,
  parseWorkspaceSnapshot
} from './dailyWorkValidation';

export {
  DAILY_WORK_CONTRACT_VIOLATION_CODE,
  DailyWorkIpcError,
  parseWorkLog,
  parseWorkLogList,
  parseWorkspaceSnapshot
};

const COMMAND_FAILED_CODE = 'ipc-command-failed';
const UNKNOWN_IPC_ERROR_CODE = 'ipc-unknown-error';
const TAURI_UNAVAILABLE_CODE = 'tauri-runtime-unavailable';

/** 读取一次权威工作区快照。 */
export async function getWorkspaceSnapshot(): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const raw = await invokeDailyWorkCommand(GET_WORKSPACE_SNAPSHOT_COMMAND);
  return parseWorkspaceSnapshot(raw);
}

/** 把一项待安排工作安排到某个业务日期（今天或以后）。 */
export async function planWorkItem(
  workItemId: string,
  workDate: string
): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const id = expectWorkItemId(workItemId, '请求 workItemId');
  const date = expectPlanDate(workDate, '请求 workDate');
  const raw = await invokeDailyWorkCommand(PLAN_WORK_ITEM_COMMAND, {
    input: { workItemId: id, workDate: date }
  });
  return parseWorkspaceSnapshot(raw);
}

/** 调整某一天的计划顺序；`itemIds` 必须是该日期全部计划项的新顺序。 */
export async function reorderDailyPlan(
  workDate: string,
  itemIds: readonly string[]
): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const date = expectPlanDate(workDate, '请求 workDate');
  const ids = expectOrderedIds(itemIds, '请求 itemIds');
  const raw = await invokeDailyWorkCommand(REORDER_DAILY_PLAN_COMMAND, {
    input: { workDate: date, itemIds: ids }
  });
  return parseWorkspaceSnapshot(raw);
}

/** 置顶一项未开始/进行中的工作。 */
export async function pinWorkItem(id: string): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const workItemId = expectWorkItemId(id, '请求 id');
  const raw = await invokeDailyWorkCommand(PIN_WORK_ITEM_COMMAND, {
    input: { id: workItemId }
  });
  return parseWorkspaceSnapshot(raw);
}

/** 取消一项工作的置顶。 */
export async function unpinWorkItem(id: string): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const workItemId = expectWorkItemId(id, '请求 id');
  const raw = await invokeDailyWorkCommand(UNPIN_WORK_ITEM_COMMAND, {
    input: { id: workItemId }
  });
  return parseWorkspaceSnapshot(raw);
}

/** 调整置顶顺序；`ids` 必须是全部已置顶工作事项的新顺序。 */
export async function reorderPinnedWorkItems(
  ids: readonly string[]
): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const pinnedIds = expectOrderedIds(ids, '请求 ids');
  const raw = await invokeDailyWorkCommand(REORDER_PINNED_WORK_ITEMS_COMMAND, {
    input: { ids: pinnedIds }
  });
  return parseWorkspaceSnapshot(raw);
}

/** 把一项工作设为唯一当前工作（必要时变为进行中并追加历史）。 */
export async function setFocusWorkItem(id: string): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const workItemId = expectWorkItemId(id, '请求 id');
  const raw = await invokeDailyWorkCommand(SET_FOCUS_WORK_ITEM_COMMAND, {
    input: { id: workItemId }
  });
  return parseWorkspaceSnapshot(raw);
}

/**
 * 暂时跳过当前工作，清空当前工作指针并标记待补充进度。
 *
 * `workItemId` 是用户点击跳过时看到的当前工作 ID；Rust 在同一事务内核对它仍是
 * 当前工作后才执行跳过，过期的点击（期间已切换）返回 `focus-work-item-changed`，
 * 不会误跳其他工作。
 */
export async function skipFocusWorkItem(workItemId: string): Promise<WorkspaceSnapshotDto> {
  ensureDesktopRuntime();
  const id = expectWorkItemId(workItemId, '请求 workItemId');
  const raw = await invokeDailyWorkCommand(SKIP_FOCUS_WORK_ITEM_COMMAND, {
    input: { workItemId: id }
  });
  return parseWorkspaceSnapshot(raw);
}

/** 追加一条工作进度记录（只追加、不覆盖）。成功返回数据库读回的单条记录。 */
export async function appendWorkLog(input: AppendWorkLogInput): Promise<WorkLogDto> {
  ensureDesktopRuntime();
  const normalized = normalizeAppendWorkLogInput(input);
  const raw = await invokeDailyWorkCommand(APPEND_WORK_LOG_COMMAND, { input: normalized });
  return parseWorkLog(raw, normalized.workItemId);
}

/** 读取一项工作的全部进度记录；顺序保持后端追加顺序。 */
export async function listWorkLogs(workItemId: string): Promise<WorkLogDto[]> {
  ensureDesktopRuntime();
  const id = expectWorkItemId(workItemId, '请求 id');
  const raw = await invokeDailyWorkCommand(LIST_WORK_LOGS_COMMAND, { id });
  return parseWorkLogList(raw, id);
}

// ---------------------------------------------------------------------------
// invoke 与错误处理
// ---------------------------------------------------------------------------

async function invokeDailyWorkCommand(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (cause: unknown) {
    throw toDailyWorkIpcError(cause);
  }
}

function ensureDesktopRuntime(): void {
  if (!isTauri()) {
    throw new DailyWorkIpcError(
      TAURI_UNAVAILABLE_CODE,
      '当前页面不在 Tauri 桌面窗口内运行，无法调用本机每日工作命令。请使用 `npm run tauri dev` 启动应用，或打开打包后的 WorkManager。'
    );
  }
}

function toDailyWorkIpcError(cause: unknown): DailyWorkIpcError {
  if (cause instanceof DailyWorkIpcError) {
    return cause;
  }

  const payload = readIpcErrorPayload(cause);
  if (payload !== null) {
    return new DailyWorkIpcError(payload.code, payload.message);
  }

  const serialized = stringifyUnknown(cause);
  return new DailyWorkIpcError(
    UNKNOWN_IPC_ERROR_CODE,
    serialized === null
      ? '调用每日工作命令时发生未知错误，且无法读取错误详情。'
      : `调用每日工作命令时发生未知错误：${serialized}`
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
