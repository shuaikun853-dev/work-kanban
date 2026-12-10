/**
 * M4 历史查询、日报、周报和月报 Tauri Bridge。
 *
 * 职责：
 * - 只调用 M4 明确定义的业务命令，不提供任意 SQL / 文件 / 命令执行入口；
 * - 防御式解析 invoke 失败载荷，统一转换为 `ReportIpcError`；
 * - 对成功返回值做严格运行时契约校验（`reportsValidation.ts`）；
 * - 对请求参数做最小校验（日期、周期、状态、ID、日期范围）；
 * - 不缓存任何业务状态：Rust Core 是唯一权威来源。
 */

import { invoke, isTauri } from '@tauri-apps/api/core';

import type { IpcErrorPayload } from '../contracts/ipc';
import {
  GET_DAILY_REPORT_COMMAND,
  GET_PERIOD_REPORT_COMMAND,
  LIST_HISTORY_WORK_ITEMS_COMMAND,
  QUERY_HISTORY_COMMAND
} from '../contracts/reports';
import type {
  DailyReportDto,
  HistoryQueryInput,
  HistoryResultDto,
  HistoryWorkItemDto,
  PeriodReportDto,
  ReportPeriod
} from '../contracts/reports';
import {
  REPORT_CONTRACT_VIOLATION_CODE,
  ReportIpcError,
  expectBusinessDate,
  expectReportPeriod,
  normalizeHistoryQueryInput,
  parseDailyReport,
  parseHistoryResult,
  parseHistoryWorkItemList,
  parsePeriodReport
} from './reportsValidation';

export {
  REPORT_CONTRACT_VIOLATION_CODE,
  ReportIpcError,
  parseDailyReport,
  parseHistoryResult,
  parseHistoryWorkItemList,
  parsePeriodReport
};

const COMMAND_FAILED_CODE = 'ipc-command-failed';
const UNKNOWN_IPC_ERROR_CODE = 'ipc-unknown-error';
const TAURI_UNAVAILABLE_CODE = 'tauri-runtime-unavailable';

/** 读取（必要时生成）某工作日日报。 */
export async function getDailyReport(workDate: string): Promise<DailyReportDto> {
  ensureDesktopRuntime();
  const date = expectBusinessDate(workDate, '请求 workDate');
  const raw = await invokeReportCommand(GET_DAILY_REPORT_COMMAND, {
    input: { workDate: date }
  });
  return parseDailyReport(raw);
}

/** 读取自然周或自然月报告；`anchorDate` 决定所在周期。 */
export async function getPeriodReport(
  period: ReportPeriod,
  anchorDate: string
): Promise<PeriodReportDto> {
  ensureDesktopRuntime();
  const checkedPeriod = expectReportPeriod(period, '请求 period');
  const date = expectBusinessDate(anchorDate, '请求 anchorDate');
  const raw = await invokeReportCommand(GET_PERIOD_REPORT_COMMAND, {
    input: { period: checkedPeriod, anchorDate: date }
  });
  return parsePeriodReport(raw);
}

/** 按事项、项目、日期和状态查询历史。 */
export async function queryHistory(input: HistoryQueryInput): Promise<HistoryResultDto> {
  ensureDesktopRuntime();
  const normalized = normalizeHistoryQueryInput(input);
  const raw = await invokeReportCommand(QUERY_HISTORY_COMMAND, {
    input: {
      workItemId: normalized.workItemId ?? null,
      projectId: normalized.projectId ?? null,
      status: normalized.status ?? null,
      fromDate: normalized.fromDate ?? null,
      toDate: normalized.toDate ?? null
    }
  });
  return parseHistoryResult(raw, normalized.workItemId ?? null);
}

/** 历史筛选的工作事项选项。 */
export async function listHistoryWorkItems(): Promise<HistoryWorkItemDto[]> {
  ensureDesktopRuntime();
  const raw = await invokeReportCommand(LIST_HISTORY_WORK_ITEMS_COMMAND);
  return parseHistoryWorkItemList(raw);
}

// ---------------------------------------------------------------------------
// invoke 与错误处理
// ---------------------------------------------------------------------------

async function invokeReportCommand(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (cause: unknown) {
    throw toReportIpcError(cause);
  }
}

function ensureDesktopRuntime(): void {
  if (!isTauri()) {
    throw new ReportIpcError(
      TAURI_UNAVAILABLE_CODE,
      '当前页面不在 Tauri 桌面窗口内运行，无法调用历史与报表命令。请使用 `npm run tauri dev` 启动应用，或打开打包后的 WorkManager。'
    );
  }
}

function toReportIpcError(cause: unknown): ReportIpcError {
  if (cause instanceof ReportIpcError) {
    return cause;
  }

  const payload = readIpcErrorPayload(cause);
  if (payload !== null) {
    return new ReportIpcError(payload.code, payload.message);
  }

  const serialized = stringifyUnknown(cause);
  return new ReportIpcError(
    UNKNOWN_IPC_ERROR_CODE,
    serialized === null
      ? '调用历史与报表命令时发生未知错误，且无法读取错误详情。'
      : `调用历史与报表命令时发生未知错误：${serialized}`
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
