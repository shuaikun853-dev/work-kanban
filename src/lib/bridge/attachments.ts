/**
 * M5-01 附件路径关联 Tauri Bridge。
 *
 * 只调用 M5 明确定义的五个附件命令 + 一个原生文件选择命令；不提供任意文件读写、
 * 删除或命令执行入口。成功返回值都经过严格运行时契约校验。
 */

import { invoke, isTauri } from '@tauri-apps/api/core';

import type { AttachmentDto } from '../contracts/attachments';
import {
  ADD_ATTACHMENT_COMMAND,
  LIST_ATTACHMENTS_COMMAND,
  OPEN_ATTACHMENT_COMMAND,
  PICK_ATTACHMENT_FILE_COMMAND,
  RELINK_ATTACHMENT_COMMAND,
  REMOVE_ATTACHMENT_COMMAND
} from '../contracts/attachments';
import {
  ATTACHMENT_CONTRACT_VIOLATION_CODE,
  AttachmentIpcError,
  expectAttachmentId,
  expectAttachmentPath,
  expectWorkItemId,
  parseAttachment,
  parseAttachmentList,
  parseChosenPath
} from './attachmentsValidation';
export {
  ATTACHMENT_CONTRACT_VIOLATION_CODE,
  AttachmentIpcError,
  parseAttachment,
  parseAttachmentList,
  parseChosenPath
};

const COMMAND_FAILED_CODE = 'ipc-command-failed';
const UNKNOWN_IPC_ERROR_CODE = 'ipc-unknown-error';
const TAURI_UNAVAILABLE_CODE = 'tauri-runtime-unavailable';

/** 读取某工作事项的附件路径关联。 */
export async function listAttachments(workItemId: string): Promise<AttachmentDto[]> {
  ensureDesktopRuntime();
  const id = expectWorkItemId(workItemId);
  const raw = await invokeAttachmentCommand(LIST_ATTACHMENTS_COMMAND, {
    input: { workItemId: id }
  });
  return parseAttachmentList(raw);
}

/** 打开原生文件选择器；用户取消时返回 `null`。 */
export async function pickAttachmentFile(): Promise<string | null> {
  ensureDesktopRuntime();
  const raw = await invokeAttachmentCommand(PICK_ATTACHMENT_FILE_COMMAND);
  return parseChosenPath(raw);
}

/** 关联一个已存在的原始文件路径（只保存路径记录）。 */
export async function addAttachment(workItemId: string, path: string): Promise<AttachmentDto> {
  ensureDesktopRuntime();
  const id = expectWorkItemId(workItemId);
  const chosen = expectAttachmentPath(path);
  const raw = await invokeAttachmentCommand(ADD_ATTACHMENT_COMMAND, {
    input: { workItemId: id, path: chosen }
  });
  return parseAttachment(raw);
}

/** 路径失效后重新选择文件，更新同一关联记录。 */
export async function relinkAttachment(attachmentId: string, path: string): Promise<AttachmentDto> {
  ensureDesktopRuntime();
  const id = expectAttachmentId(attachmentId);
  const chosen = expectAttachmentPath(path);
  const raw = await invokeAttachmentCommand(RELINK_ATTACHMENT_COMMAND, {
    input: { attachmentId: id, path: chosen }
  });
  return parseAttachment(raw);
}

/** 解除附件关联（只删除数据库记录）。 */
export async function removeAttachment(attachmentId: string): Promise<void> {
  ensureDesktopRuntime();
  const id = expectAttachmentId(attachmentId);
  await invokeAttachmentCommand(REMOVE_ATTACHMENT_COMMAND, {
    input: { attachmentId: id }
  });
}

/** 用系统默认程序打开原始附件文件。 */
export async function openAttachment(attachmentId: string): Promise<void> {
  ensureDesktopRuntime();
  const id = expectAttachmentId(attachmentId);
  await invokeAttachmentCommand(OPEN_ATTACHMENT_COMMAND, {
    input: { attachmentId: id }
  });
}

// ---------------------------------------------------------------------------
// invoke 与错误处理
// ---------------------------------------------------------------------------

async function invokeAttachmentCommand(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (cause: unknown) {
    throw toAttachmentIpcError(cause);
  }
}

function ensureDesktopRuntime(): void {
  if (!isTauri()) {
    throw new AttachmentIpcError(
      TAURI_UNAVAILABLE_CODE,
      '当前页面不在 Tauri 桌面窗口内运行，无法调用附件命令。请使用 `npm run tauri dev` 启动应用，或打开打包后的 WorkManager。'
    );
  }
}

function toAttachmentIpcError(cause: unknown): AttachmentIpcError {
  if (cause instanceof AttachmentIpcError) {
    return cause;
  }
  if (typeof cause === 'string' && cause.trim().length > 0) {
    return new AttachmentIpcError(COMMAND_FAILED_CODE, cause.trim());
  }
  if (cause instanceof Error && cause.message.trim().length > 0) {
    return new AttachmentIpcError(COMMAND_FAILED_CODE, cause.message.trim());
  }
  if (isRecord(cause)) {
    const code = readNonEmptyString(cause.code);
    const message = readNonEmptyString(cause.message);
    if (code !== null) {
      return new AttachmentIpcError(code, message ?? '附件命令失败，但没有提供可读的错误消息。');
    }
    if (message !== null) {
      return new AttachmentIpcError(COMMAND_FAILED_CODE, message);
    }
  }
  return new AttachmentIpcError(UNKNOWN_IPC_ERROR_CODE, '调用附件命令时发生未知错误。');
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
