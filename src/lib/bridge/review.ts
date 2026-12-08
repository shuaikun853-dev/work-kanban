/**
 * M3 复盘/到岗/日历/设置 Tauri Bridge。
 *
 * 职责：
 * - 只调用任务说明中明确的 M3 业务命令，不提供任意 SQL / 文件 / 命令执行入口；
 * - 防御式解析 invoke 失败载荷，统一转换为 `ReviewIpcError`；
 * - 对成功返回值做严格运行时契约校验（`reviewValidation.ts`）；
 * - 对请求参数做最小校验（日期、枚举、上班时间、ID）；
 * - 不缓存任何业务状态：Rust Core 是唯一权威来源。
 */

import { invoke, isTauri } from '@tauri-apps/api/core';

import type { IpcErrorPayload } from '../contracts/ipc';
import {
  ADD_UNPLANNED_REVIEW_ITEM_COMMAND,
  CLEAR_CALENDAR_OVERRIDE_COMMAND,
  COMPLETE_REVIEW_COMMAND,
  CONFIRM_NO_WORK_COMMAND,
  CONFIRM_REVIEW_ITEM_COMMAND,
  GET_APP_SETTINGS_COMMAND,
  GET_CALENDAR_MONTH_COMMAND,
  GET_REVIEW_SNAPSHOT_COMMAND,
  QUIT_APP_COMMAND,
  RECORD_ARRIVAL_COMMAND,
  SET_AUTOSTART_COMMAND,
  SET_CALENDAR_OVERRIDE_COMMAND,
  SET_TOAST_ENABLED_COMMAND,
  SET_WORK_START_TIME_COMMAND,
  SKIP_REVIEW_COMMAND,
  START_REVIEW_COMMAND
} from '../contracts/review';
import type {
  AddUnplannedReviewItemInput,
  AppSettingsDto,
  CalendarDayDto,
  CalendarDayType,
  CalendarMonthDto,
  ReviewSnapshotDto
} from '../contracts/review';
import {
  REVIEW_CONTRACT_VIOLATION_CODE,
  ReviewIpcError,
  expectBusinessDate,
  expectCalendarDayType,
  expectCalendarNote,
  expectCalendarYearMonth,
  expectReviewItemId,
  expectReviewResult,
  expectWorkStartTimeInput,
  normalizeAddUnplannedReviewItemInput,
  parseAppSettings,
  parseCalendarDay,
  parseCalendarMonth,
  parseReviewSnapshot
} from './reviewValidation';

export {
  REVIEW_CONTRACT_VIOLATION_CODE,
  ReviewIpcError,
  parseAppSettings,
  parseCalendarDay,
  parseCalendarMonth,
  parseReviewSnapshot
};

const COMMAND_FAILED_CODE = 'ipc-command-failed';
const UNKNOWN_IPC_ERROR_CODE = 'ipc-unknown-error';
const TAURI_UNAVAILABLE_CODE = 'tauri-runtime-unavailable';

/** 读取工作总览/复盘页权威快照。 */
export async function getReviewSnapshot(): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const raw = await invokeReviewCommand(GET_REVIEW_SNAPSHOT_COMMAND);
  return parseReviewSnapshot(raw);
}

/** 开始或继续一次复盘。 */
export async function startReview(workDate: string): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const date = expectBusinessDate(workDate, '请求 workDate');
  const raw = await invokeReviewCommand(START_REVIEW_COMMAND, { input: { workDate: date } });
  return parseReviewSnapshot(raw);
}

/** 保存一条逐项复盘结果。 */
export async function confirmReviewItem(
  reviewItemId: string,
  result: string
): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const id = expectReviewItemId(reviewItemId, '请求 reviewItemId');
  const checked = expectReviewResult(result, '请求 result');
  const raw = await invokeReviewCommand(CONFIRM_REVIEW_ITEM_COMMAND, {
    input: { reviewItemId: id, result: checked }
  });
  return parseReviewSnapshot(raw);
}

/** 补录计划外工作（创建工作事项 + 归属实际日期的进度记录 + 当日复盘条）。 */
export async function addUnplannedReviewItem(
  input: AddUnplannedReviewItemInput
): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const normalized = normalizeAddUnplannedReviewItemInput(input);
  const raw = await invokeReviewCommand(ADD_UNPLANNED_REVIEW_ITEM_COMMAND, {
    input: normalized
  });
  return parseReviewSnapshot(raw);
}

/** 完成复盘；要求全部计划项已确认。 */
export async function completeReview(workDate: string): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const date = expectBusinessDate(workDate, '请求 workDate');
  const raw = await invokeReviewCommand(COMPLETE_REVIEW_COMMAND, { input: { workDate: date } });
  return parseReviewSnapshot(raw);
}

/** “昨天没有工作”：计划项保留未执行快照并完成复盘。 */
export async function confirmNoWork(workDate: string): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const date = expectBusinessDate(workDate, '请求 workDate');
  const raw = await invokeReviewCommand(CONFIRM_NO_WORK_COMMAND, { input: { workDate: date } });
  return parseReviewSnapshot(raw);
}

/** 整日跳过复盘。 */
export async function skipReview(workDate: string): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const date = expectBusinessDate(workDate, '请求 workDate');
  const raw = await invokeReviewCommand(SKIP_REVIEW_COMMAND, { input: { workDate: date } });
  return parseReviewSnapshot(raw);
}

/** 记录「我已到工位」。 */
export async function recordArrival(): Promise<ReviewSnapshotDto> {
  ensureDesktopRuntime();
  const raw = await invokeReviewCommand(RECORD_ARRIVAL_COMMAND);
  return parseReviewSnapshot(raw);
}

/** 用户主动退出应用；退出后提醒与后台线程完全停止。 */
export async function quitApp(): Promise<void> {
  ensureDesktopRuntime();
  await invokeReviewCommand(QUIT_APP_COMMAND);
}

/** 读取设置与 Windows 集成状态。 */
export async function getAppSettings(): Promise<AppSettingsDto> {
  ensureDesktopRuntime();
  const raw = await invokeReviewCommand(GET_APP_SETTINGS_COMMAND);
  return parseAppSettings(raw);
}

/** 保存或清除上班时间；null 表示未设置。 */
export async function setWorkStartTime(time: string | null): Promise<AppSettingsDto> {
  ensureDesktopRuntime();
  const checked = expectWorkStartTimeInput(time, '请求 time');
  const raw = await invokeReviewCommand(SET_WORK_START_TIME_COMMAND, {
    input: { time: checked }
  });
  return parseAppSettings(raw);
}

/** 开启/关闭 Windows Toast（开启时 Rust 创建快捷方式并发送测试通知）。 */
export async function setToastEnabled(enabled: boolean): Promise<AppSettingsDto> {
  ensureDesktopRuntime();
  const raw = await invokeReviewCommand(SET_TOAST_ENABLED_COMMAND, {
    input: { enabled: expectBoolean(enabled, '请求 enabled') }
  });
  return parseAppSettings(raw);
}

/** 开启/关闭开机启动。 */
export async function setAutostart(enabled: boolean): Promise<AppSettingsDto> {
  ensureDesktopRuntime();
  const raw = await invokeReviewCommand(SET_AUTOSTART_COMMAND, {
    input: { enabled: expectBoolean(enabled, '请求 enabled') }
  });
  return parseAppSettings(raw);
}

/** 读取月度工作日历。 */
export async function getCalendarMonth(year: number, month: number): Promise<CalendarMonthDto> {
  ensureDesktopRuntime();
  const checked = expectCalendarYearMonth(year, month);
  const raw = await invokeReviewCommand(GET_CALENDAR_MONTH_COMMAND, { input: checked });
  return parseCalendarMonth(raw);
}

/** 保存某日手动覆盖。 */
export async function setCalendarOverride(
  date: string,
  dayType: string,
  note: string | null = null
): Promise<CalendarDayDto> {
  ensureDesktopRuntime();
  const checkedDate = expectBusinessDate(date, '请求 date');
  const checkedType: CalendarDayType = expectCalendarDayType(dayType, '请求 dayType');
  const checkedNote = expectCalendarNote(note, '请求 note');
  const raw = await invokeReviewCommand(SET_CALENDAR_OVERRIDE_COMMAND, {
    input: { date: checkedDate, dayType: checkedType, note: checkedNote }
  });
  return parseCalendarDay(raw, '覆盖结果');
}

/** 清除某日手动覆盖。 */
export async function clearCalendarOverride(date: string): Promise<CalendarDayDto> {
  ensureDesktopRuntime();
  const checkedDate = expectBusinessDate(date, '请求 date');
  const raw = await invokeReviewCommand(CLEAR_CALENDAR_OVERRIDE_COMMAND, {
    input: { date: checkedDate }
  });
  return parseCalendarDay(raw, '恢复默认结果');
}

// ---------------------------------------------------------------------------
// invoke 与错误处理
// ---------------------------------------------------------------------------

async function invokeReviewCommand(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (cause: unknown) {
    throw toReviewIpcError(cause);
  }
}

function ensureDesktopRuntime(): void {
  if (!isTauri()) {
    throw new ReviewIpcError(
      TAURI_UNAVAILABLE_CODE,
      '当前页面不在 Tauri 桌面窗口内运行，无法调用复盘与设置命令。请使用 `npm run tauri dev` 启动应用，或打开打包后的 WorkManager。'
    );
  }
}

function toReviewIpcError(cause: unknown): ReviewIpcError {
  if (cause instanceof ReviewIpcError) {
    return cause;
  }

  const payload = readIpcErrorPayload(cause);
  if (payload !== null) {
    return new ReviewIpcError(payload.code, payload.message);
  }

  const serialized = stringifyUnknown(cause);
  return new ReviewIpcError(
    UNKNOWN_IPC_ERROR_CODE,
    serialized === null
      ? '调用复盘命令时发生未知错误，且无法读取错误详情。'
      : `调用复盘命令时发生未知错误：${serialized}`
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

function expectBoolean(value: boolean, label: string): boolean {
  if (typeof value !== 'boolean') {
    throw new ReviewIpcError(REVIEW_CONTRACT_VIOLATION_CODE, `${label} 必须是布尔值`);
  }
  return value;
}
