/**
 * M5-01 附件 Bridge 的严格运行时校验（纯 TypeScript，无 Tauri/DOM 依赖）。
 *
 * 成功返回值必须恰好包含 6 个 camelCase 字段且类型正确；多余、缺失或类型不符都
 * 视为契约违规。错误信息不回显用户路径或工作内容。
 */

import type { AttachmentDto } from '../contracts/attachments';

export const ATTACHMENT_CONTRACT_VIOLATION_CODE = 'attachment-contract-violation';
export const ATTACHMENT_INVALID_INPUT_CODE = 'attachment-invalid-input';

const ATTACHMENT_FIELDS = [
  'id',
  'workItemId',
  'originalPath',
  'displayName',
  'addedAt',
  'exists'
] as const;

/** 附件命令错误；`code` 来自 Rust 稳定错误码或前端契约校验。 */
export class AttachmentIpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'AttachmentIpcError';
    this.code = code;
  }
}

function contractViolation(detail: string): never {
  throw new AttachmentIpcError(
    ATTACHMENT_CONTRACT_VIOLATION_CODE,
    `附件数据不符合前后端契约：${detail}`
  );
}

function invalidInput(detail: string): never {
  throw new AttachmentIpcError(ATTACHMENT_INVALID_INPUT_CODE, detail);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function expectString(value: unknown, field: string): string {
  if (typeof value !== 'string') {
    contractViolation(`${field} 必须是字符串`);
  }
  return value;
}

function expectBoolean(value: unknown, field: string): boolean {
  if (typeof value !== 'boolean') {
    contractViolation(`${field} 必须是布尔值`);
  }
  return value;
}

function expectExactFields(record: Record<string, unknown>, fields: readonly string[], label: string): void {
  const actual = Object.keys(record).sort();
  const expected = [...fields].sort();
  if (actual.length !== expected.length || actual.some((key, index) => key !== expected[index])) {
    contractViolation(`${label} 字段集合不匹配`);
  }
}

/** 校验一条附件路径关联。 */
export function parseAttachment(raw: unknown): AttachmentDto {
  if (!isRecord(raw)) {
    contractViolation('附件记录必须是对象');
  }
  expectExactFields(raw, ATTACHMENT_FIELDS, '附件记录');
  const id = expectString(raw.id, 'id');
  if (id.trim().length === 0) {
    contractViolation('id 不能为空');
  }
  const originalPath = expectString(raw.originalPath, 'originalPath');
  if (originalPath.trim().length === 0) {
    contractViolation('originalPath 不能为空');
  }
  return {
    id,
    workItemId: expectString(raw.workItemId, 'workItemId'),
    originalPath,
    displayName: expectString(raw.displayName, 'displayName'),
    addedAt: expectString(raw.addedAt, 'addedAt'),
    exists: expectBoolean(raw.exists, 'exists')
  };
}

/** 校验附件列表。 */
export function parseAttachmentList(raw: unknown): AttachmentDto[] {
  if (!Array.isArray(raw)) {
    contractViolation('附件列表必须是数组');
  }
  return raw.map((entry) => parseAttachment(entry));
}

/** 校验原生文件选择器返回值：文件路径或取消（null）。 */
export function parseChosenPath(raw: unknown): string | null {
  if (raw === null || raw === undefined) {
    return null;
  }
  if (typeof raw !== 'string' || raw.trim().length === 0) {
    contractViolation('文件选择器必须返回非空路径或 null');
  }
  return raw;
}

/** 校验非空工作事项 ID。 */
export function expectWorkItemId(raw: string): string {
  const value = raw.trim();
  if (value.length === 0) {
    invalidInput('工作事项 ID 不能为空。');
  }
  return value;
}

/** 校验非空附件记录 ID。 */
export function expectAttachmentId(raw: string): string {
  const value = raw.trim();
  if (value.length === 0) {
    invalidInput('附件记录 ID 不能为空。');
  }
  return value;
}

/** 校验待保存的绝对路径文本；路径存在性由 Rust Core 用文件元数据校验。 */
export function expectAttachmentPath(raw: string): string {
  if (typeof raw !== 'string' || raw.trim().length === 0) {
    invalidInput('附件路径不能为空。');
  }
  return raw;
}
