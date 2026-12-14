/**
 * M5-02 清理与 M5-03 备份恢复 Tauri Bridge。
 *
 * 只调用五个明确命令；清理执行必须携带预览日期和预览中的到期事项 ID 全集，
 * 备份恢复只能使用列表返回的文件名。所有返回值都经过严格运行时契约校验。
 */

import { invoke, isTauri } from '@tauri-apps/api/core';

import {
  CREATE_BACKUP_COMMAND,
  EXECUTE_CLEANUP_COMMAND,
  LIST_BACKUPS_COMMAND,
  PREVIEW_CLEANUP_COMMAND,
  RESTORE_BACKUP_COMMAND
} from '../contracts/maintenance';
import type {
  BackupListDto,
  CleanupPreviewDto,
  CleanupResultDto,
  RestoreResultDto
} from '../contracts/maintenance';
import {
  MAINTENANCE_CONTRACT_VIOLATION_CODE,
  MaintenanceIpcError,
  expectBackupFileName,
  expectPreviewedOn,
  expectWorkItemIdList,
  parseBackupList,
  parseCleanupPreview,
  parseCleanupResult,
  parseRestoreResult
} from './maintenanceValidation';

export {
  MAINTENANCE_CONTRACT_VIOLATION_CODE,
  MaintenanceIpcError,
  parseBackupList,
  parseCleanupPreview,
  parseCleanupResult,
  parseRestoreResult
};

const COMMAND_FAILED_CODE = 'ipc-command-failed';
const UNKNOWN_IPC_ERROR_CODE = 'ipc-unknown-error';
const TAURI_UNAVAILABLE_CODE = 'tauri-runtime-unavailable';

/** 生成清理预览（只读）。 */
export async function previewCleanup(): Promise<CleanupPreviewDto> {
  ensureDesktopRuntime();
  const raw = await invokeMaintenanceCommand(PREVIEW_CLEANUP_COMMAND);
  return parseCleanupPreview(raw);
}

/** 执行清理；范围必须与预览一致。 */
export async function executeCleanup(
  previewedOn: string,
  workItemIds: readonly string[]
): Promise<CleanupResultDto> {
  ensureDesktopRuntime();
  const date = expectPreviewedOn(previewedOn);
  const ids = expectWorkItemIdList(workItemIds);
  const raw = await invokeMaintenanceCommand(EXECUTE_CLEANUP_COMMAND, {
    input: { previewedOn: date, workItemIds: ids }
  });
  return parseCleanupResult(raw);
}

/** 列出备份目录中的文件。 */
export async function listBackups(): Promise<BackupListDto> {
  ensureDesktopRuntime();
  const raw = await invokeMaintenanceCommand(LIST_BACKUPS_COMMAND);
  return parseBackupList(raw);
}

/** 立即创建一份手动备份。 */
export async function createBackup(): Promise<BackupListDto> {
  ensureDesktopRuntime();
  const raw = await invokeMaintenanceCommand(CREATE_BACKUP_COMMAND);
  return parseBackupList(raw);
}

/** 从选定备份恢复数据库。 */
export async function restoreBackup(fileName: string): Promise<RestoreResultDto> {
  ensureDesktopRuntime();
  const name = expectBackupFileName(fileName);
  const raw = await invokeMaintenanceCommand(RESTORE_BACKUP_COMMAND, {
    input: { fileName: name }
  });
  return parseRestoreResult(raw);
}

// ---------------------------------------------------------------------------
// invoke 与错误处理
// ---------------------------------------------------------------------------

async function invokeMaintenanceCommand(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (cause: unknown) {
    throw toMaintenanceIpcError(cause);
  }
}

function ensureDesktopRuntime(): void {
  if (!isTauri()) {
    throw new MaintenanceIpcError(
      TAURI_UNAVAILABLE_CODE,
      '当前页面不在 Tauri 桌面窗口内运行，无法调用数据维护命令。请使用 `npm run tauri dev` 启动应用，或打开打包后的 WorkManager。'
    );
  }
}

function toMaintenanceIpcError(cause: unknown): MaintenanceIpcError {
  if (cause instanceof MaintenanceIpcError) {
    return cause;
  }
  if (typeof cause === 'string' && cause.trim().length > 0) {
    return new MaintenanceIpcError(COMMAND_FAILED_CODE, cause.trim());
  }
  if (cause instanceof Error && cause.message.trim().length > 0) {
    return new MaintenanceIpcError(COMMAND_FAILED_CODE, cause.message.trim());
  }
  if (isRecord(cause)) {
    const code = readNonEmptyString(cause.code);
    const message = readNonEmptyString(cause.message);
    if (code !== null) {
      return new MaintenanceIpcError(code, message ?? '数据维护命令失败，但没有提供可读的错误消息。');
    }
    if (message !== null) {
      return new MaintenanceIpcError(COMMAND_FAILED_CODE, message);
    }
  }
  return new MaintenanceIpcError(UNKNOWN_IPC_ERROR_CODE, '调用数据维护命令时发生未知错误。');
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function readNonEmptyString(value: unknown): string | null {
  if (typeof value !== 'string') {
    return null;
  }
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}
