/**
 * 每日工作 IPC 返回值的纯运行时校验（不依赖 Tauri / DOM / 浏览器 API）。
 *
 * 该模块可被 TypeScript 页面与 Node 契约测试直接加载：
 * - 页面通过 `bridge/dailyWork.ts` 在每次成功 IPC 后调用；
 * - `scripts/quality/daily-work-bridge.test.mjs` 用 Node 直接验证合法/非法返回值。
 *
 * 严格契约策略（与 `contracts/dailyWork.ts` 一致，契约已在 M2 任务说明中冻结）：
 * - 必填字段缺失 → 拒绝；
 * - 字段类型错误 → 拒绝；
 * - 未列出的额外字段 → 拒绝（不静默忽略未知字段）；
 * - 可空字段只接受 `null` 或合法值；
 * - 生命周期状态只接受 schema 中的五个合法值；
 * - `upcomingDays` 必须恰好 7 天且为业务日期今天 + 1 … 今天 + 7；
 * - 同一快照内动态列表的稳定业务 ID 必须唯一（列表 key 不重复）；
 * - `pendingWorkItems` 复用既有 8 字段待安排 DTO 的严格校验；
 * - 校验失败抛出稳定错误码 `ipc-contract-violation` 的 `DailyWorkIpcError`。
 */

import { normalizeWorkItemTitle } from '../contracts/workItemTitle.ts';
import type {
  AppendWorkLogInput,
  CompletedTodayItemDto,
  CurrentWorkDto,
  DailyPlanItemDto,
  FollowUpItemDto,
  GlobalPriorityItemDto,
  UpcomingDayDto,
  WorkLogDto,
  WorkspaceSnapshotDto
} from '../contracts/dailyWork';
import type { PendingWorkItemDto } from '../contracts/workItems';
import { WorkItemIpcError, parsePendingWorkItemList } from './workItemValidation.ts';

export const DAILY_WORK_CONTRACT_VIOLATION_CODE = 'ipc-contract-violation';

/** 与 `work_items.lifecycle_status` 的 CHECK 约束一致。 */
const STORED_LIFECYCLE_STATUSES = new Set<string>([
  'pending',
  'not_started',
  'in_progress',
  'completed',
  'abandoned'
]);

/** 全局优先级只承载可参与自动排序的事项。 */
const GLOBAL_PRIORITY_LIFECYCLE_STATUSES = new Set<string>(['not_started', 'in_progress']);

/** `upcomingDays` 固定 7 天（今天 + 1 … 今天 + 7）。 */
const UPCOMING_DAY_COUNT = 7;

const SNAPSHOT_KEYS = [
  'businessDate',
  'todayPlan',
  'upcomingDays',
  'currentWork',
  'completedToday',
  'followUps',
  'globalPriority',
  'pendingWorkItems'
] as const;

const DAILY_PLAN_ITEM_KEYS = [
  'id',
  'workItemId',
  'title',
  'projectName',
  'importance',
  'urgency',
  'dueDate',
  'lifecycleStatus',
  'isPinned'
] as const;

const UPCOMING_DAY_KEYS = ['date', 'items'] as const;

const CURRENT_WORK_KEYS = [
  'id',
  'title',
  'projectName',
  'importance',
  'urgency',
  'dueDate',
  'lifecycleStatus',
  'changedAt'
] as const;

const COMPLETED_TODAY_KEYS = [
  'id',
  'title',
  'projectName',
  'importance',
  'urgency',
  'dueDate',
  'completedAt'
] as const;

const FOLLOW_UP_KEYS = [
  'workItemId',
  'title',
  'projectName',
  'lifecycleStatus',
  'lastSkippedAt',
  'pendingEventCount'
] as const;

const GLOBAL_PRIORITY_KEYS = [
  'id',
  'title',
  'projectName',
  'importance',
  'urgency',
  'priorityScore',
  'lifecycleStatus',
  'dueDate',
  'isPinned',
  'pinnedRank'
] as const;

const WORK_LOG_KEYS = [
  'id',
  'workItemId',
  'workDate',
  'whatDone',
  'currentProgress',
  'problem',
  'solution',
  'nextStep',
  'createdAt'
] as const;

const WORK_DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const DAY_MS = 24 * 60 * 60 * 1000;

/** 面向 UI 的每日工作 IPC 错误：稳定错误码 + 中文可读消息。 */
export class DailyWorkIpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'DailyWorkIpcError';
    this.code = code;
  }
}

// ---------------------------------------------------------------------------
// 快照（get_workspace_snapshot 及所有返回快照的写命令）
// ---------------------------------------------------------------------------

/** 校验并解析命令返回的权威工作区快照。 */
export function parseWorkspaceSnapshot(raw: unknown): WorkspaceSnapshotDto {
  const record = expectStrictRecord(raw, SNAPSHOT_KEYS, '工作区快照');
  const businessDate = expectBusinessDate(record.businessDate, '工作区快照.businessDate');

  const todayPlan = parseDailyPlanItemList(record.todayPlan, '工作区快照.todayPlan');
  expectUniqueIds(todayPlan, '工作区快照.todayPlan', (item) => item.id);
  expectUniqueWorkItemIds(todayPlan, '工作区快照.todayPlan');

  if (!Array.isArray(record.upcomingDays)) {
    throw contractViolation('工作区快照.upcomingDays', '数组', record.upcomingDays);
  }
  if (record.upcomingDays.length !== UPCOMING_DAY_COUNT) {
    throw contractViolation(
      '工作区快照.upcomingDays',
      `长度为 ${UPCOMING_DAY_COUNT}（今天 + 1 … 今天 + 7）`,
      record.upcomingDays.length
    );
  }
  const upcomingDays = record.upcomingDays.map((item, index) =>
    parseUpcomingDay(item, `工作区快照.upcomingDays[${index}]`, addBusinessDays(businessDate, index + 1))
  );
  const seenPlanItemIds = new Set(todayPlan.map((item) => item.id));
  upcomingDays.forEach((day, index) => {
    expectUniqueIds(day.items, `工作区快照.upcomingDays[${index}].items`, (item) => item.id);
    expectUniqueWorkItemIds(day.items, `工作区快照.upcomingDays[${index}].items`);
    for (const item of day.items) {
      if (seenPlanItemIds.has(item.id)) {
        throw contractViolation(
          `工作区快照.upcomingDays[${index}].items`,
          '与其他日期的计划项 ID 不重复的稳定业务 ID',
          item.id
        );
      }
      seenPlanItemIds.add(item.id);
    }
  });

  const currentWork =
    record.currentWork === null
      ? null
      : parseCurrentWork(record.currentWork, '工作区快照.currentWork');

  const completedToday = parseList(record.completedToday, '工作区快照.completedToday', parseCompletedToday);
  expectUniqueIds(completedToday, '工作区快照.completedToday', (item) => item.id);

  const followUps = parseList(record.followUps, '工作区快照.followUps', parseFollowUp);
  expectUniqueIds(followUps, '工作区快照.followUps', (item) => item.workItemId);

  const globalPriority = parseList(
    record.globalPriority,
    '工作区快照.globalPriority',
    parseGlobalPriorityItem
  );
  expectUniqueIds(globalPriority, '工作区快照.globalPriority', (item) => item.id);

  const pendingWorkItems = parsePendingWorkItemListUnified(
    record.pendingWorkItems,
    '工作区快照.pendingWorkItems'
  );
  expectUniqueIds(pendingWorkItems, '工作区快照.pendingWorkItems', (item) => item.id);

  return {
    businessDate,
    todayPlan,
    upcomingDays,
    currentWork,
    completedToday,
    followUps,
    globalPriority,
    pendingWorkItems
  };
}

function parseDailyPlanItemList(raw: unknown, path: string): DailyPlanItemDto[] {
  return parseList(raw, path, parseDailyPlanItem);
}

function parseDailyPlanItem(raw: unknown, path: string): DailyPlanItemDto {
  const record = expectStrictRecord(raw, DAILY_PLAN_ITEM_KEYS, path);
  const workItemId = expectNullableNonEmptyString(record.workItemId, `${path}.workItemId`);
  const lifecycleStatus =
    record.lifecycleStatus === null
      ? null
      : expectStoredLifecycleStatus(record.lifecycleStatus, `${path}.lifecycleStatus`);

  // 事项缺失（workItemId = null）时没有生命周期状态；事项存在时状态必须齐全。
  if (workItemId === null && lifecycleStatus !== null) {
    throw contractViolation(`${path}.lifecycleStatus`, 'workItemId 为 null 时也为 null', lifecycleStatus);
  }
  if (workItemId !== null && lifecycleStatus === null) {
    throw contractViolation(`${path}.lifecycleStatus`, '事项存在时的合法生命周期状态', lifecycleStatus);
  }

  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    workItemId,
    title: expectNonEmptyTitle(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    importance: expectNullableScore(record.importance, `${path}.importance`),
    urgency: expectNullableScore(record.urgency, `${path}.urgency`),
    dueDate: expectNullableNonEmptyString(record.dueDate, `${path}.dueDate`),
    lifecycleStatus,
    isPinned: expectBoolean(record.isPinned, `${path}.isPinned`)
  };
}

function parseUpcomingDay(raw: unknown, path: string, expectedDate: string): UpcomingDayDto {
  const record = expectStrictRecord(raw, UPCOMING_DAY_KEYS, path);
  const date = expectBusinessDate(record.date, `${path}.date`);
  if (date !== expectedDate) {
    throw contractViolation(`${path}.date`, `业务日期 ${expectedDate}（今天+${pathIndexToOffset(path)}）`, date);
  }
  return {
    date,
    items: parseDailyPlanItemList(record.items, `${path}.items`)
  };
}

/** 从 `upcomingDays[3]` 这类路径提取偏移，仅用于错误消息可读性。 */
function pathIndexToOffset(path: string): number {
  const match = /\[(\d+)\]$/.exec(path);
  return match === null ? 1 : Number(match[1]) + 1;
}

function parseCurrentWork(raw: unknown, path: string): CurrentWorkDto {
  const record = expectStrictRecord(raw, CURRENT_WORK_KEYS, path);
  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    title: expectNonEmptyTitle(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    importance: expectNullableScore(record.importance, `${path}.importance`),
    urgency: expectNullableScore(record.urgency, `${path}.urgency`),
    dueDate: expectNullableNonEmptyString(record.dueDate, `${path}.dueDate`),
    lifecycleStatus: expectStoredLifecycleStatus(record.lifecycleStatus, `${path}.lifecycleStatus`),
    changedAt: expectNonEmptyString(record.changedAt, `${path}.changedAt`)
  };
}

function parseCompletedToday(raw: unknown, path: string): CompletedTodayItemDto {
  const record = expectStrictRecord(raw, COMPLETED_TODAY_KEYS, path);
  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    title: expectNonEmptyTitle(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    importance: expectNullableScore(record.importance, `${path}.importance`),
    urgency: expectNullableScore(record.urgency, `${path}.urgency`),
    dueDate: expectNullableNonEmptyString(record.dueDate, `${path}.dueDate`),
    completedAt: expectNonEmptyString(record.completedAt, `${path}.completedAt`)
  };
}

function parseFollowUp(raw: unknown, path: string): FollowUpItemDto {
  const record = expectStrictRecord(raw, FOLLOW_UP_KEYS, path);
  const pendingEventCount = expectPositiveInteger(record.pendingEventCount, `${path}.pendingEventCount`);
  return {
    workItemId: expectNonEmptyString(record.workItemId, `${path}.workItemId`),
    title: expectNonEmptyTitle(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    lifecycleStatus: expectStoredLifecycleStatus(record.lifecycleStatus, `${path}.lifecycleStatus`),
    lastSkippedAt: expectNonEmptyString(record.lastSkippedAt, `${path}.lastSkippedAt`),
    pendingEventCount
  };
}

function parseGlobalPriorityItem(raw: unknown, path: string): GlobalPriorityItemDto {
  const record = expectStrictRecord(raw, GLOBAL_PRIORITY_KEYS, path);
  const isPinned = expectBoolean(record.isPinned, `${path}.isPinned`);
  const pinnedRank = parsePinnedRank(record.pinnedRank, `${path}.pinnedRank`, isPinned);
  const lifecycleStatus = expectString(record.lifecycleStatus, `${path}.lifecycleStatus`);
  if (!GLOBAL_PRIORITY_LIFECYCLE_STATUSES.has(lifecycleStatus)) {
    throw contractViolation(`${path}.lifecycleStatus`, 'not_started 或 in_progress', lifecycleStatus);
  }
  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    title: expectNonEmptyTitle(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    importance: expectNullableScore(record.importance, `${path}.importance`),
    urgency: expectNullableScore(record.urgency, `${path}.urgency`),
    priorityScore: expectScoreSum(record.priorityScore, `${path}.priorityScore`),
    lifecycleStatus,
    dueDate: expectNullableNonEmptyString(record.dueDate, `${path}.dueDate`),
    isPinned,
    pinnedRank
  };
}

function parsePinnedRank(
  raw: unknown,
  path: string,
  isPinned: boolean
): number | null {
  if (raw === null) {
    if (isPinned) {
      throw contractViolation(path, '已置顶事项的置顶顺序（从 1 开始的整数）', raw);
    }
    return null;
  }
  if (typeof raw !== 'number' || !Number.isInteger(raw) || raw < 1) {
    throw contractViolation(path, 'null 或从 1 开始的整数', raw);
  }
  if (!isPinned) {
    throw contractViolation(path, '未置顶时 pinnedRank 为 null', raw);
  }
  return raw;
}

/** `priority_score = importance + urgency`（未设置按 0），合法范围 0–10。 */
function expectScoreSum(value: unknown, path: string): number {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 0 || value > 10) {
    throw contractViolation(path, '0–10 的整数（important + urgency）', value);
  }
  return value;
}

// ---------------------------------------------------------------------------
// 工作进度记录（append_work_log / list_work_logs）
// ---------------------------------------------------------------------------

/** 校验并解析一条进度记录；必须属于所操作的工作事项。 */
export function parseWorkLog(raw: unknown, expectedWorkItemId: string): WorkLogDto {
  const record = expectStrictRecord(raw, WORK_LOG_KEYS, '工作进度记录');
  const workItemId = expectNonEmptyString(record.workItemId, '工作进度记录.workItemId');
  if (workItemId !== expectedWorkItemId) {
    throw contractViolation(
      '工作进度记录.workItemId',
      `与所操作事项 ${expectedWorkItemId} 相同`,
      workItemId
    );
  }
  return {
    id: expectNonEmptyString(record.id, '工作进度记录.id'),
    workItemId,
    workDate: expectBusinessDate(record.workDate, '工作进度记录.workDate'),
    whatDone: expectNonEmptyTitle(record.whatDone, '工作进度记录.whatDone'),
    currentProgress: expectNullableString(record.currentProgress, '工作进度记录.currentProgress'),
    problem: expectNullableString(record.problem, '工作进度记录.problem'),
    solution: expectNullableString(record.solution, '工作进度记录.solution'),
    nextStep: expectNullableString(record.nextStep, '工作进度记录.nextStep'),
    createdAt: expectNonEmptyString(record.createdAt, '工作进度记录.createdAt')
  };
}

/** 校验进度记录清单：顺序保持后端追加顺序，ID 必须唯一。 */
export function parseWorkLogList(raw: unknown, expectedWorkItemId: string): WorkLogDto[] {
  const logs = parseList(raw, '工作进度记录清单', (item, path) =>
    parseWorkLogAt(item, path, expectedWorkItemId)
  );
  expectUniqueIds(logs, '工作进度记录清单', (item) => item.id);
  return logs;
}

function parseWorkLogAt(raw: unknown, path: string, expectedWorkItemId: string): WorkLogDto {
  const record = expectStrictRecord(raw, WORK_LOG_KEYS, path);
  const workItemId = expectNonEmptyString(record.workItemId, `${path}.workItemId`);
  if (workItemId !== expectedWorkItemId) {
    throw contractViolation(
      `${path}.workItemId`,
      `与所操作事项 ${expectedWorkItemId} 相同`,
      workItemId
    );
  }
  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    workItemId,
    workDate: expectBusinessDate(record.workDate, `${path}.workDate`),
    whatDone: expectNonEmptyTitle(record.whatDone, `${path}.whatDone`),
    currentProgress: expectNullableString(record.currentProgress, `${path}.currentProgress`),
    problem: expectNullableString(record.problem, `${path}.problem`),
    solution: expectNullableString(record.solution, `${path}.solution`),
    nextStep: expectNullableString(record.nextStep, `${path}.nextStep`),
    createdAt: expectNonEmptyString(record.createdAt, `${path}.createdAt`)
  };
}

// ---------------------------------------------------------------------------
// 请求参数（桥接层发 IPC 前的防御式校验）
// ---------------------------------------------------------------------------

/** 校验写命令的工作事项 ID：非空白字符串。 */
export function expectWorkItemId(value: string, label: string): string {
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw contractViolation(label, '非空字符串', value);
  }
  return value;
}

/** 校验计划日期：合法业务日期字符串。 */
export function expectPlanDate(value: string, label: string): string {
  return expectBusinessDate(value, label);
}

/** 校验每日计划顺序列表：非空数组、元素为不重复的非空字符串。 */
export function expectOrderedIds(value: readonly string[], label: string): string[] {
  if (!Array.isArray(value) || value.length === 0) {
    throw contractViolation(label, '非空的稳定 ID 数组', value);
  }
  const seen = new Set<string>();
  return value.map((id, index) => {
    if (typeof id !== 'string' || id.trim().length === 0) {
      throw contractViolation(`${label}[${index}]`, '非空字符串', id);
    }
    if (seen.has(id)) {
      throw contractViolation(`${label}[${index}]`, '不重复的稳定 ID', id);
    }
    seen.add(id);
    return id;
  });
}

/**
 * 校验 `append_work_log` 请求：`whatDone` 去除首尾 Unicode `White_Space` 后必须非空。
 * 可空字段允许 `null` 或字符串；`whatDone` 返回规范化后的文本。
 */
export function normalizeAppendWorkLogInput(input: AppendWorkLogInput): AppendWorkLogInput {
  if (typeof input !== 'object' || input === null) {
    throw contractViolation('进度记录请求', '对象', input);
  }
  const workItemId = expectWorkItemId(input.workItemId, '进度记录请求.workItemId');
  const whatDone = normalizeWorkItemTitle(input.whatDone);
  if (whatDone.length === 0) {
    throw contractViolation('进度记录请求.whatDone', '去除首尾空白后非空字符串', input.whatDone);
  }
  return {
    workItemId,
    whatDone,
    currentProgress: expectNullableString(input.currentProgress, '进度记录请求.currentProgress'),
    problem: expectNullableString(input.problem, '进度记录请求.problem'),
    solution: expectNullableString(input.solution, '进度记录请求.solution'),
    nextStep: expectNullableString(input.nextStep, '进度记录请求.nextStep')
  };
}

// ---------------------------------------------------------------------------
// 基础工具（与 workItemValidation.ts 相同的严格风格）
// ---------------------------------------------------------------------------

/** 复用既有待安排 DTO 的严格校验，并把错误统一为 `DailyWorkIpcError`。 */
function parsePendingWorkItemListUnified(raw: unknown, path: string): PendingWorkItemDto[] {
  try {
    return parsePendingWorkItemList(raw);
  } catch (cause: unknown) {
    if (cause instanceof WorkItemIpcError) {
      throw new DailyWorkIpcError(cause.code, `${path}：${cause.message}`);
    }
    throw cause;
  }
}

function parseList<T>(
  raw: unknown,
  path: string,
  parseItem: (item: unknown, path: string) => T
): T[] {
  if (!Array.isArray(raw)) {
    throw contractViolation(path, '数组', raw);
  }
  return raw.map((item, index) => parseItem(item, `${path}[${index}]`));
}

function expectUniqueIds<T>(items: readonly T[], path: string, readId: (item: T) => string): void {
  const seen = new Set<string>();
  items.forEach((item, index) => {
    const id = readId(item);
    if (seen.has(id)) {
      throw contractViolation(`${path}[${index}].id`, '唯一的稳定业务 ID', id);
    }
    seen.add(id);
  });
}

function expectUniqueWorkItemIds(items: readonly DailyPlanItemDto[], path: string): void {
  const seen = new Set<string>();
  items.forEach((item, index) => {
    if (item.workItemId === null) {
      return;
    }
    if (seen.has(item.workItemId)) {
      throw contractViolation(
        `${path}[${index}].workItemId`,
        '同一天计划中不重复的工作事项 ID',
        item.workItemId
      );
    }
    seen.add(item.workItemId);
  });
}

/** 严格对象校验：必须包含全部约定字段，且不得包含任何额外字段。 */
function expectStrictRecord(
  value: unknown,
  requiredKeys: readonly string[],
  path: string
): Record<string, unknown> {
  if (!isRecord(value)) {
    throw contractViolation(path, '对象', value);
  }
  for (const key of requiredKeys) {
    if (!Object.prototype.hasOwnProperty.call(value, key)) {
      throw contractViolation(`${path}.${key}`, '必需的字段（缺失）', undefined);
    }
  }
  for (const key of Object.keys(value)) {
    if (!requiredKeys.includes(key)) {
      throw contractViolation(`${path}.${key}`, '未定义字段（严格契约拒绝未知字段）', value[key]);
    }
  }
  return value;
}

function expectString(value: unknown, path: string): string {
  if (typeof value !== 'string') {
    throw contractViolation(path, '字符串', value);
  }
  return value;
}

function expectNonEmptyString(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (text.trim().length === 0) {
    throw contractViolation(path, '非空字符串', value);
  }
  return text;
}

/** 标题类字段：使用与 Rust 相同的 Unicode `White_Space` 规则判断非空，不改写原值。 */
function expectNonEmptyTitle(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (normalizeWorkItemTitle(text).length === 0) {
    throw contractViolation(path, '去除首尾 Unicode White_Space 后非空字符串', value);
  }
  return text;
}

function expectNullableString(value: unknown, path: string): string | null {
  if (value === null) {
    return null;
  }
  return expectString(value, path);
}

function expectNullableNonEmptyString(value: unknown, path: string): string | null {
  if (value === null) {
    return null;
  }
  return expectNonEmptyString(value, path);
}

function expectBoolean(value: unknown, path: string): boolean {
  if (typeof value !== 'boolean') {
    throw contractViolation(path, '布尔值', value);
  }
  return value;
}

/** 重要程度/紧急程度：`null` 或 1–5 的整数（与数据库 CHECK 约束一致）。 */
function expectNullableScore(value: unknown, path: string): number | null {
  if (value === null) {
    return null;
  }
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 1 || value > 5) {
    throw contractViolation(path, 'null 或 1–5 的整数', value);
  }
  return value;
}

function expectPositiveInteger(value: unknown, path: string): number {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 1) {
    throw contractViolation(path, '从 1 开始的整数', value);
  }
  return value;
}

function expectStoredLifecycleStatus(value: unknown, path: string): string {
  const status = expectString(value, path);
  if (!STORED_LIFECYCLE_STATUSES.has(status)) {
    throw contractViolation(path, 'pending、not_started、in_progress、completed 或 abandoned', value);
  }
  return status;
}

function expectBusinessDate(value: unknown, path: string): string {
  const text = expectNonEmptyString(value, path);
  if (!WORK_DATE_PATTERN.test(text)) {
    throw contractViolation(path, 'YYYY-MM-DD 业务日期', value);
  }
  const parts = text.split('-').map(Number);
  const utcMs = Date.UTC(parts[0], parts[1] - 1, parts[2]);
  const date = new Date(utcMs);
  if (
    date.getUTCFullYear() !== parts[0] ||
    date.getUTCMonth() !== parts[1] - 1 ||
    date.getUTCDate() !== parts[2]
  ) {
    throw contractViolation(path, '存在的公历日期（YYYY-MM-DD）', value);
  }
  return text;
}

/** `YYYY-MM-DD` 视为 UTC 日历日期做无时区加减，返回 `YYYY-MM-DD`。 */
function addBusinessDays(date: string, days: number): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (match === null) {
    return date;
  }
  const utcMs = Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])) + days * DAY_MS;
  const result = new Date(utcMs);
  const month = String(result.getUTCMonth() + 1).padStart(2, '0');
  const day = String(result.getUTCDate()).padStart(2, '0');
  return `${result.getUTCFullYear()}-${month}-${day}`;
}

function contractViolation(path: string, expected: string, actual: unknown): DailyWorkIpcError {
  return new DailyWorkIpcError(
    DAILY_WORK_CONTRACT_VIOLATION_CODE,
    `每日工作 IPC 返回值不符合契约：${path} 应为 ${expected}，实际为 ${describeType(actual)}。请检查前后端版本是否一致。`
  );
}

function describeType(value: unknown): string {
  if (value === null) {
    return 'null';
  }
  if (Array.isArray(value)) {
    return 'array';
  }
  return typeof value;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}
