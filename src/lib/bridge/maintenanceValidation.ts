/**
 * M5-02 / M5-03 清理与备份 Bridge 的严格运行时校验（纯 TypeScript，无 Tauri/DOM 依赖）。
 *
 * 预览、执行结果、备份列表和恢复结果都必须逐字段校验；汇总数量必须是非负整数，
 * 清理范围必须与预览一致。错误消息不回显工作标题、附件路径或数据库内容。
 */

import type {
  BackupEntryDto,
  BackupListDto,
  CleanupCountsDto,
  CleanupPreviewDto,
  CleanupResultDto,
  CleanupWorkItemDto,
  RestoreResultDto
} from '../contracts/maintenance';

export const MAINTENANCE_CONTRACT_VIOLATION_CODE = 'maintenance-contract-violation';
export const MAINTENANCE_INVALID_INPUT_CODE = 'maintenance-invalid-input';

/** 清理与备份命令错误。 */
export class MaintenanceIpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'MaintenanceIpcError';
    this.code = code;
  }
}

function contractViolation(detail: string): never {
  throw new MaintenanceIpcError(
    MAINTENANCE_CONTRACT_VIOLATION_CODE,
    `数据维护数据不符合前后端契约：${detail}`
  );
}

function invalidInput(detail: string): never {
  throw new MaintenanceIpcError(MAINTENANCE_INVALID_INPUT_CODE, detail);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function expectRecord(raw: unknown, label: string): Record<string, unknown> {
  if (!isRecord(raw)) {
    contractViolation(`${label} 必须是对象`);
  }
  return raw;
}

function expectExactFields(record: Record<string, unknown>, fields: readonly string[], label: string): void {
  const actual = Object.keys(record).sort();
  const expected = [...fields].sort();
  if (actual.length !== expected.length || actual.some((key, index) => key !== expected[index])) {
    contractViolation(`${label} 字段集合不匹配`);
  }
}

function expectString(value: unknown, field: string): string {
  if (typeof value !== 'string') {
    contractViolation(`${field} 必须是字符串`);
  }
  return value;
}

function expectNonEmptyString(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (text.trim().length === 0) {
    contractViolation(`${field} 不能为空`);
  }
  return text;
}

function expectBoolean(value: unknown, field: string): boolean {
  if (typeof value !== 'boolean') {
    contractViolation(`${field} 必须是布尔值`);
  }
  return value;
}

function expectNonNegativeInteger(value: unknown, field: string): number {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 0) {
    contractViolation(`${field} 必须是非负整数`);
  }
  return value;
}

function expectPositiveInteger(value: unknown, field: string): number {
  const parsed = expectNonNegativeInteger(value, field);
  if (parsed === 0) {
    contractViolation(`${field} 必须大于 0`);
  }
  return parsed;
}

function expectDate(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (!isBusinessDate(text)) {
    contractViolation(`${field} 必须是有效业务日期`);
  }
  return text;
}

/** 与 M4 报表契约一致的严格业务日期校验（YYYY-MM-DD，2000–2100）。 */
function isBusinessDate(value: string): boolean {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (match === null) {
    return false;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  if (year < 2000 || year > 2100 || month < 1 || month > 12 || day < 1 || day > 31) {
    return false;
  }
  const date = new Date(Date.UTC(year, month - 1, day));
  return (
    date.getUTCFullYear() === year &&
    date.getUTCMonth() === month - 1 &&
    date.getUTCDate() === day
  );
}

const COUNT_FIELDS = [
  'workItems',
  'workLogs',
  'historyEvents',
  'attachments',
  'subtasks',
  'creationGroupMembers',
  'workFocusEvents',
  'emptyCreationGroups',
  'dailyPlans',
  'dailyReviewItems',
  'expiredFocusEvents',
  'reportSnapshots',
  'total'
] as const;

/** 校验清理数量；`total` 必须等于其余各项之和，避免前后端口径漂移。 */
export function parseCleanupCounts(raw: unknown, label = '清理数量'): CleanupCountsDto {
  const record = expectRecord(raw, label);
  expectExactFields(record, COUNT_FIELDS, label);
  const counts = {} as Record<(typeof COUNT_FIELDS)[number], number>;
  for (const field of COUNT_FIELDS) {
    counts[field] = expectNonNegativeInteger(record[field], `${label}.${field}`);
  }
  const sum =
    counts.workItems +
    counts.workLogs +
    counts.historyEvents +
    counts.attachments +
    counts.subtasks +
    counts.creationGroupMembers +
    counts.workFocusEvents +
    counts.emptyCreationGroups +
    counts.dailyPlans +
    counts.dailyReviewItems +
    counts.expiredFocusEvents +
    counts.reportSnapshots;
  if (sum !== counts.total) {
    contractViolation(`${label}.total 必须等于各项之和`);
  }
  return counts;
}

/** 校验一份到期工作档案摘要。 */
export function parseCleanupWorkItem(raw: unknown): CleanupWorkItemDto {
  const record = expectRecord(raw, '到期工作档案');
  expectExactFields(
    record,
    ['id', 'title', 'projectName', 'lifecycleStatus', 'enteredOn', 'dueOn'],
    '到期工作档案'
  );
  const status = expectNonEmptyString(record.lifecycleStatus, 'lifecycleStatus');
  if (status !== 'completed' && status !== 'abandoned') {
    contractViolation('lifecycleStatus 只能是 completed 或 abandoned');
  }
  const projectName = record.projectName;
  if (projectName !== null && typeof projectName !== 'string') {
    contractViolation('projectName 必须是字符串或 null');
  }
  return {
    id: expectNonEmptyString(record.id, 'id'),
    title: expectNonEmptyString(record.title, 'title'),
    projectName,
    lifecycleStatus: status,
    enteredOn: expectDate(record.enteredOn, 'enteredOn'),
    dueOn: expectDate(record.dueOn, 'dueOn')
  };
}

/** 校验清理预览。 */
export function parseCleanupPreview(raw: unknown): CleanupPreviewDto {
  const record = expectRecord(raw, '清理预览');
  expectExactFields(
    record,
    [
      'previewedOn',
      'dailyCutoff',
      'retentionMonths',
      'workItems',
      'counts',
      'snapshotDates',
      'snapshotsToRefresh'
    ],
    '清理预览'
  );
  if (!Array.isArray(record.workItems)) {
    contractViolation('workItems 必须是数组');
  }
  return {
    previewedOn: expectDate(record.previewedOn, 'previewedOn'),
    dailyCutoff: expectDate(record.dailyCutoff, 'dailyCutoff'),
    retentionMonths: expectPositiveInteger(record.retentionMonths, 'retentionMonths'),
    workItems: record.workItems.map((item) => parseCleanupWorkItem(item)),
    counts: parseCleanupCounts(record.counts),
    snapshotDates: expectNonNegativeInteger(record.snapshotDates, 'snapshotDates'),
    snapshotsToRefresh: expectNonNegativeInteger(record.snapshotsToRefresh, 'snapshotsToRefresh')
  };
}

/** 校验清理执行结果。 */
export function parseCleanupResult(raw: unknown): CleanupResultDto {
  const record = expectRecord(raw, '清理结果');
  expectExactFields(record, ['dailyCutoff', 'deleted', 'refreshedSnapshots'], '清理结果');
  return {
    dailyCutoff: expectDate(record.dailyCutoff, 'dailyCutoff'),
    deleted: parseCleanupCounts(record.deleted, '已删除数量'),
    refreshedSnapshots: expectNonNegativeInteger(record.refreshedSnapshots, 'refreshedSnapshots')
  };
}

/** 校验一份备份文件。 */
export function parseBackupEntry(raw: unknown): BackupEntryDto {
  const record = expectRecord(raw, '备份文件');
  expectExactFields(record, ['fileName', 'sizeBytes', 'modifiedAt', 'isPreRestore'], '备份文件');
  const fileName = expectNonEmptyString(record.fileName, 'fileName');
  if (fileName.includes('/') || fileName.includes('\\')) {
    contractViolation('fileName 只能是文件名');
  }
  return {
    fileName,
    sizeBytes: expectNonNegativeInteger(record.sizeBytes, 'sizeBytes'),
    modifiedAt: expectNonEmptyString(record.modifiedAt, 'modifiedAt'),
    isPreRestore: expectBoolean(record.isPreRestore, 'isPreRestore')
  };
}

/** 校验备份列表。 */
export function parseBackupList(raw: unknown): BackupListDto {
  const record = expectRecord(raw, '备份列表');
  expectExactFields(record, ['backupDir', 'keepLimit', 'entries'], '备份列表');
  if (!Array.isArray(record.entries)) {
    contractViolation('entries 必须是数组');
  }
  const keepLimit = expectPositiveInteger(record.keepLimit, 'keepLimit');
  const entries = record.entries.map((entry) => parseBackupEntry(entry));
  const manual = entries.filter((entry) => !entry.isPreRestore).length;
  if (manual > keepLimit) {
    contractViolation('手动备份数量超过保留上限');
  }
  return {
    backupDir: expectNonEmptyString(record.backupDir, 'backupDir'),
    keepLimit,
    entries
  };
}

/** 校验恢复结果。 */
export function parseRestoreResult(raw: unknown): RestoreResultDto {
  const record = expectRecord(raw, '恢复结果');
  expectExactFields(
    record,
    ['fileName', 'schemaVersion', 'migrated', 'preRestoreFile', 'cleanup'],
    '恢复结果'
  );
  return {
    fileName: expectNonEmptyString(record.fileName, 'fileName'),
    schemaVersion: expectNonNegativeInteger(record.schemaVersion, 'schemaVersion'),
    migrated: expectBoolean(record.migrated, 'migrated'),
    preRestoreFile: expectNonEmptyString(record.preRestoreFile, 'preRestoreFile'),
    cleanup: parseCleanupResult(record.cleanup)
  };
}

/** 校验清理执行请求中的预览日期。 */
export function expectPreviewedOn(raw: string): string {
  if (typeof raw !== 'string' || !isBusinessDate(raw)) {
    invalidInput('清理预览日期无效。');
  }
  return raw;
}

/** 校验清理执行请求中的到期事项 ID 列表。 */
export function expectWorkItemIdList(raw: readonly string[]): string[] {
  if (!Array.isArray(raw)) {
    invalidInput('到期事项列表必须是数组。');
  }
  return raw.map((id) => {
    if (typeof id !== 'string' || id.trim().length === 0) {
      invalidInput('到期事项 ID 不能为空。');
    }
    return id.trim();
  });
}

/** 校验备份文件名（只能是列表中的文件名，不能包含路径分隔符）。 */
export function expectBackupFileName(raw: string): string {
  if (typeof raw !== 'string' || raw.trim().length === 0) {
    invalidInput('备份文件名不能为空。');
  }
  const name = raw.trim();
  if (name.includes('/') || name.includes('\\') || name.includes('..')) {
    invalidInput('备份文件名不能包含路径分隔符。');
  }
  return name;
}
