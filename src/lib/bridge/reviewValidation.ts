/**
 * M3 复盘/日历/设置 IPC 返回值的纯运行时校验（不依赖 Tauri / DOM）。
 *
 * 严格契约策略：
 * - 必填字段缺失、字段类型错误、未列出的额外字段 → 拒绝；
 * - 枚举只接受契约中的取值；日期/时间格式严格；
 * - 复盘条目 ID 唯一；`planItemCount` / `confirmedCount` 必须与条目一致；
 * - 工作日历的日期必须连续覆盖整月，来源与 `note` 组合合法；
 * - 校验失败抛出稳定错误码 `ipc-contract-violation` 的 `ReviewIpcError`。
 *
 * 该模块可被 TypeScript 页面与 Node 契约测试直接加载。
 */

import type {
  AddUnplannedReviewItemInput,
  AppSettingsDto,
  AttendanceDto,
  BackfillResult,
  CalendarDayDto,
  CalendarDayType,
  CalendarMonthDto,
  CalendarSource,
  ReviewDto,
  ReviewItemDto,
  ReviewItemSource,
  ReviewResult,
  ReviewSnapshotDto,
  ReviewStatus
} from '../contracts/review';
import { normalizeWorkItemTitle } from '../contracts/workItemTitle.ts';

export const REVIEW_CONTRACT_VIOLATION_CODE = 'ipc-contract-violation';

/** 与 `daily_reviews.status` CHECK 一致。 */
const REVIEW_STATUSES = new Set<string>(['pending', 'in_progress', 'completed', 'skipped']);
/** 与 `daily_review_items.result` CHECK 一致。 */
const REVIEW_RESULTS = new Set<string>(['completed', 'progressed', 'not_executed']);
const REVIEW_ITEM_SOURCES = new Set<string>(['planned', 'unplanned']);
const CALENDAR_DAY_TYPES = new Set<string>(['workday', 'restday']);
const CALENDAR_SOURCES = new Set<string>(['official', 'manual', 'default']);

const SNAPSHOT_KEYS = [
  'businessDate',
  'previousWorkday',
  'todayIsWorkday',
  'workStartTime',
  'reminderWindowEnd',
  'todayAttendance',
  'activeReview',
  'pendingReviewCount',
  'reminderActive',
  'reminderLastSentAt',
  'canStartPreviousReview'
] as const;

const ATTENDANCE_KEYS = ['workDate', 'plannedStartAt', 'actualArrivalAt'] as const;

const REVIEW_KEYS = [
  'workDate',
  'status',
  'noWorkConfirmed',
  'planItemCount',
  'confirmedCount',
  'items'
] as const;

const REVIEW_ITEM_KEYS = [
  'id',
  'workItemId',
  'title',
  'projectName',
  'source',
  'result',
  'sortOrder'
] as const;

const APP_SETTINGS_KEYS = [
  'workStartTime',
  'reminderWindowEnd',
  'toastEnabled',
  'toastShortcutPath',
  'autostartEnabled',
  'autostartCommand'
] as const;

const CALENDAR_DAY_KEYS = ['date', 'dayType', 'source', 'note', 'isToday'] as const;
const CALENDAR_MONTH_KEYS = ['year', 'month', 'days'] as const;

/** 复盘/设置/日历 IPC 的稳定错误。 */
export class ReviewIpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'ReviewIpcError';
    this.code = code;
  }
}

// ---------------------------------------------------------------------------
// 返回值解析
// ---------------------------------------------------------------------------

/** 严格解析工作总览/复盘页快照。 */
export function parseReviewSnapshot(raw: unknown): ReviewSnapshotDto {
  const record = expectStrictRecord(raw, SNAPSHOT_KEYS, '复盘快照');
  const businessDate = expectBusinessDate(record.businessDate, '复盘快照.businessDate');
  const previousWorkday = expectBusinessDate(
    record.previousWorkday,
    '复盘快照.previousWorkday'
  );
  if (previousWorkday >= businessDate) {
    throw contractViolation('复盘快照.previousWorkday', '早于 businessDate 的业务日期', previousWorkday);
  }
  const todayIsWorkday = expectBoolean(record.todayIsWorkday, '复盘快照.todayIsWorkday');
  const workStartTime =
    record.workStartTime === null
      ? null
      : expectClockTime(record.workStartTime, '复盘快照.workStartTime');
  const reminderWindowEnd = expectClockTime(
    record.reminderWindowEnd,
    '复盘快照.reminderWindowEnd'
  );
  if (reminderWindowEnd !== '18:30') {
    throw contractViolation('复盘快照.reminderWindowEnd', '固定 18:30 的提醒截止时刻', reminderWindowEnd);
  }
  const todayAttendance =
    record.todayAttendance === null
      ? null
      : parseAttendance(record.todayAttendance, '复盘快照.todayAttendance');
  if (todayAttendance !== null && todayAttendance.workDate !== businessDate) {
    throw contractViolation(
      '复盘快照.todayAttendance.workDate',
      `等于 businessDate ${businessDate}`,
      todayAttendance.workDate
    );
  }
  const activeReview =
    record.activeReview === null ? null : parseReview(record.activeReview, '复盘快照.activeReview');
  if (activeReview !== null && activeReview.workDate >= businessDate) {
    throw contractViolation(
      '复盘快照.activeReview.workDate',
      '早于 businessDate 的业务日期',
      activeReview.workDate
    );
  }
  const pendingReviewCount = expectNonNegativeInteger(
    record.pendingReviewCount,
    '复盘快照.pendingReviewCount'
  );
  if ((activeReview === null) !== (pendingReviewCount === 0)) {
    throw contractViolation(
      '复盘快照.pendingReviewCount',
      'activeReview 非空时为正数、activeReview 为空时为 0',
      pendingReviewCount
    );
  }
  const reminderActive = expectBoolean(record.reminderActive, '复盘快照.reminderActive');
  if (reminderActive && (pendingReviewCount === 0 || workStartTime === null)) {
    throw contractViolation(
      '复盘快照.reminderActive',
      '存在待复盘且已设置上班时间时为 true',
      reminderActive
    );
  }
  const reminderLastSentAt = expectNullableTimestamp(
    record.reminderLastSentAt,
    '复盘快照.reminderLastSentAt'
  );
  const canStartPreviousReview = expectBoolean(
    record.canStartPreviousReview,
    '复盘快照.canStartPreviousReview'
  );
  if (canStartPreviousReview && !todayIsWorkday) {
    throw contractViolation(
      '复盘快照.canStartPreviousReview',
      '休息日不提供主动空复盘入口',
      canStartPreviousReview
    );
  }

  return {
    businessDate,
    previousWorkday,
    todayIsWorkday,
    workStartTime,
    reminderWindowEnd,
    todayAttendance,
    activeReview,
    pendingReviewCount,
    reminderActive,
    reminderLastSentAt,
    canStartPreviousReview
  };
}

/** 严格解析到岗记录。 */
export function parseAttendance(raw: unknown, path: string): AttendanceDto {
  const record = expectStrictRecord(raw, ATTENDANCE_KEYS, path);
  return {
    workDate: expectBusinessDate(record.workDate, `${path}.workDate`),
    plannedStartAt: expectNullableTimestamp(record.plannedStartAt, `${path}.plannedStartAt`),
    actualArrivalAt: expectTimestamp(record.actualArrivalAt, `${path}.actualArrivalAt`)
  };
}

/** 严格解析一次复盘及其条目。 */
export function parseReview(raw: unknown, path: string): ReviewDto {
  const record = expectStrictRecord(raw, REVIEW_KEYS, path);
  const workDate = expectBusinessDate(record.workDate, `${path}.workDate`);
  const status = expectEnum<ReviewStatus>(record.status, REVIEW_STATUSES, `${path}.status`);
  const noWorkConfirmed = expectBoolean(record.noWorkConfirmed, `${path}.noWorkConfirmed`);
  if (noWorkConfirmed && status !== 'completed') {
    throw contractViolation(`${path}.noWorkConfirmed`, '仅在 completed 复盘上为 true', noWorkConfirmed);
  }
  const rawItems = expectArray(record.items, `${path}.items`);
  const items = rawItems.map((item, index) => parseReviewItem(item, `${path}.items[${index}]`));
  const ids = new Set<string>();
  for (const [index, item] of items.entries()) {
    if (ids.has(item.id)) {
      throw contractViolation(`${path}.items[${index}].id`, '不重复的稳定 ID', item.id);
    }
    ids.add(item.id);
  }
  const plannedItems = items.filter((item) => item.source === 'planned');
  const planItemCount = expectNonNegativeInteger(record.planItemCount, `${path}.planItemCount`);
  if (planItemCount !== plannedItems.length) {
    throw contractViolation(
      `${path}.planItemCount`,
      `等于计划项条目数 ${plannedItems.length}`,
      planItemCount
    );
  }
  const confirmedCount = expectNonNegativeInteger(record.confirmedCount, `${path}.confirmedCount`);
  const confirmedPlanned = plannedItems.filter((item) => item.result !== null).length;
  if (confirmedCount !== confirmedPlanned) {
    throw contractViolation(
      `${path}.confirmedCount`,
      `等于已确认计划项数 ${confirmedPlanned}`,
      confirmedCount
    );
  }

  return {
    workDate,
    status,
    noWorkConfirmed,
    planItemCount,
    confirmedCount,
    items
  };
}

/** 严格解析一条复盘条目。 */
export function parseReviewItem(raw: unknown, path: string): ReviewItemDto {
  const record = expectStrictRecord(raw, REVIEW_ITEM_KEYS, path);
  const source = expectEnum<ReviewItemSource>(
    record.source,
    REVIEW_ITEM_SOURCES,
    `${path}.source`
  );
  const result =
    record.result === null
      ? null
      : expectEnum<ReviewResult>(record.result, REVIEW_RESULTS, `${path}.result`);
  const workItemId =
    record.workItemId === null ? null : expectNonEmptyString(record.workItemId, `${path}.workItemId`);
  if (source === 'unplanned' && (result === null || workItemId === null)) {
    throw contractViolation(`${path}`, '补录项必须有结果并关联工作事项', record);
  }
  const sortOrder = expectPositiveInteger(record.sortOrder, `${path}.sortOrder`);
  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    workItemId,
    title: expectNonEmptyString(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    source,
    result,
    sortOrder
  };
}

/** 严格解析设置与 Windows 集成状态。 */
export function parseAppSettings(raw: unknown): AppSettingsDto {
  const record = expectStrictRecord(raw, APP_SETTINGS_KEYS, '应用设置');
  const reminderWindowEnd = expectClockTime(record.reminderWindowEnd, '应用设置.reminderWindowEnd');
  if (reminderWindowEnd !== '18:30') {
    throw contractViolation('应用设置.reminderWindowEnd', '固定 18:30', reminderWindowEnd);
  }
  return {
    workStartTime:
      record.workStartTime === null
        ? null
        : expectClockTime(record.workStartTime, '应用设置.workStartTime'),
    reminderWindowEnd,
    toastEnabled: expectBoolean(record.toastEnabled, '应用设置.toastEnabled'),
    toastShortcutPath: expectNonEmptyString(
      record.toastShortcutPath,
      '应用设置.toastShortcutPath'
    ),
    autostartEnabled: expectBoolean(record.autostartEnabled, '应用设置.autostartEnabled'),
    autostartCommand: expectNullableNonEmptyString(
      record.autostartCommand,
      '应用设置.autostartCommand'
    )
  };
}

/** 严格解析一个月的工作日历。 */
export function parseCalendarMonth(raw: unknown): CalendarMonthDto {
  const record = expectStrictRecord(raw, CALENDAR_MONTH_KEYS, '工作日历');
  const year = expectInteger(record.year, '工作日历.year');
  if (year < 2000 || year > 2100) {
    throw contractViolation('工作日历.year', '2000～2100', year);
  }
  const month = expectInteger(record.month, '工作日历.month');
  if (month < 1 || month > 12) {
    throw contractViolation('工作日历.month', '1～12', month);
  }
  const rawDays = expectArray(record.days, '工作日历.days');
  const expectedDays = new Date(Date.UTC(year, month, 0)).getUTCDate();
  if (rawDays.length !== expectedDays) {
    throw contractViolation('工作日历.days', `恰好 ${expectedDays} 天`, rawDays.length);
  }
  const days = rawDays.map((day, index) => parseCalendarDay(day, `工作日历.days[${index}]`));
  const prefix = `${year.toString().padStart(4, '0')}-${month.toString().padStart(2, '0')}`;
  if (days[0]?.date !== `${prefix}-01`) {
    throw contractViolation('工作日历.days[0].date', `${prefix}-01`, days[0]?.date);
  }
  const seen = new Set<string>();
  let todayCount = 0;
  for (const [index, day] of days.entries()) {
    if (!day.date.startsWith(`${prefix}-`)) {
      throw contractViolation(`工作日历.days[${index}].date`, `${prefix} 月内日期`, day.date);
    }
    const expectedDate = `${prefix}-${String(index + 1).padStart(2, '0')}`;
    if (day.date !== expectedDate) {
      throw contractViolation(`工作日历.days[${index}].date`, expectedDate, day.date);
    }
    if (seen.has(day.date)) {
      throw contractViolation(`工作日历.days[${index}].date`, '不重复日期', day.date);
    }
    seen.add(day.date);
    if (day.isToday) {
      todayCount += 1;
    }
  }
  if (todayCount > 1) {
    throw contractViolation('工作日历.days', '最多一天 isToday=true', todayCount);
  }
  return { year, month, days };
}

/** 严格解析一天的工作日历。 */
export function parseCalendarDay(raw: unknown, path: string): CalendarDayDto {
  const record = expectStrictRecord(raw, CALENDAR_DAY_KEYS, path);
  const source = expectEnum<CalendarSource>(record.source, CALENDAR_SOURCES, `${path}.source`);
  const note = expectNullableString(record.note, `${path}.note`);
  if (source === 'default' && note !== null) {
    throw contractViolation(`${path}.note`, '默认推断日期没有备注', note);
  }
  return {
    date: expectBusinessDate(record.date, `${path}.date`),
    dayType: expectEnum<CalendarDayType>(record.dayType, CALENDAR_DAY_TYPES, `${path}.dayType`),
    source,
    note,
    isToday: expectBoolean(record.isToday, `${path}.isToday`)
  };
}

// ---------------------------------------------------------------------------
// 请求参数（桥接层发 IPC 前的防御式校验）
// ---------------------------------------------------------------------------

/** 校验业务日期字符串。 */
export function expectBusinessDate(value: unknown, label: string): string {
  if (typeof value !== 'string' || !isBusinessDate(value)) {
    throw contractViolation(label, '合法的 YYYY-MM-DD 业务日期', value);
  }
  return value;
}

/** 校验复盘条目 ID：非空字符串。 */
export function expectReviewItemId(value: string, label: string): string {
  return expectNonEmptyString(value, label);
}

/** 校验逐项结果。 */
export function expectReviewResult(value: string, label: string): ReviewResult {
  return expectEnum<ReviewResult>(value, REVIEW_RESULTS, label);
}

/** 校验补录结果。 */
export function expectBackfillResult(value: string, label: string): BackfillResult {
  if (value !== 'completed' && value !== 'progressed') {
    throw contractViolation(label, 'completed 或 progressed', value);
  }
  return value;
}

/** 校验工作日历日期类型。 */
export function expectCalendarDayType(value: string, label: string): CalendarDayType {
  return expectEnum<CalendarDayType>(value, CALENDAR_DAY_TYPES, label);
}

/** 校验上班时间输入：null 表示清除，否则严格 `HH:mm`。 */
export function expectWorkStartTimeInput(value: string | null, label: string): string | null {
  if (value === null) {
    return null;
  }
  return expectClockTime(value, label);
}

/** 校验年月。 */
export function expectCalendarYearMonth(
  year: number,
  month: number
): { readonly year: number; readonly month: number } {
  const checkedYear = expectInteger(year, '请求 year');
  if (checkedYear < 2000 || checkedYear > 2100) {
    throw contractViolation('请求 year', '2000～2100', checkedYear);
  }
  const checkedMonth = expectInteger(month, '请求 month');
  if (checkedMonth < 1 || checkedMonth > 12) {
    throw contractViolation('请求 month', '1～12', checkedMonth);
  }
  return { year: checkedYear, month: checkedMonth };
}

/** 校验并规范化补录请求。 */
export function normalizeAddUnplannedReviewItemInput(
  input: AddUnplannedReviewItemInput
): AddUnplannedReviewItemInput {
  if (typeof input !== 'object' || input === null) {
    throw contractViolation('补录请求', '对象', input);
  }
  const workDate = expectBusinessDate(input.workDate, '补录请求.workDate');
  const title = normalizeWorkItemTitle(input.title);
  if (title.length === 0) {
    throw contractViolation('补录请求.title', '去除首尾空白后非空字符串', input.title);
  }
  const whatDone = normalizeWorkItemTitle(input.whatDone);
  if (whatDone.length === 0) {
    throw contractViolation('补录请求.whatDone', '去除首尾空白后非空字符串', input.whatDone);
  }
  const projectId =
    input.projectId === null
      ? null
      : expectNonEmptyString(input.projectId, '补录请求.projectId');
  const result = expectBackfillResult(input.result, '补录请求.result');
  return { workDate, title, projectId, whatDone, result };
}

/** 校验手动覆盖备注：null 或去除首尾空白后不超过 200 字符。 */
export function expectCalendarNote(value: string | null, label: string): string | null {
  if (value === null) {
    return null;
  }
  const trimmed = value.trim();
  if (trimmed.length === 0) {
    return null;
  }
  if (trimmed.length > 200) {
    throw contractViolation(label, '不超过 200 字符', trimmed.length);
  }
  return trimmed;
}

// ---------------------------------------------------------------------------
// 基础工具
// ---------------------------------------------------------------------------

function expectStrictRecord<K extends readonly string[]>(
  raw: unknown,
  keys: K,
  path: string
): Record<K[number], unknown> {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    throw contractViolation(path, '对象', raw);
  }
  const record = raw as Record<string, unknown>;
  const allowed = new Set<string>(keys);
  for (const key of keys) {
    if (!Object.prototype.hasOwnProperty.call(record, key)) {
      throw contractViolation(`${path}.${key}`, '存在的字段', undefined);
    }
  }
  for (const key of Object.keys(record)) {
    if (!allowed.has(key)) {
      throw contractViolation(`${path}.${key}`, '契约中不存在的字段', record[key]);
    }
  }
  return record as Record<K[number], unknown>;
}

function expectArray(raw: unknown, path: string): unknown[] {
  if (!Array.isArray(raw)) {
    throw contractViolation(path, '数组', raw);
  }
  return raw;
}

function expectNonEmptyString(raw: unknown, path: string): string {
  if (typeof raw !== 'string' || raw.trim().length === 0) {
    throw contractViolation(path, '非空字符串', raw);
  }
  return raw;
}

function expectNullableString(raw: unknown, path: string): string | null {
  if (raw === null) {
    return null;
  }
  if (typeof raw !== 'string') {
    throw contractViolation(path, '字符串或 null', raw);
  }
  return raw;
}

function expectNullableNonEmptyString(raw: unknown, path: string): string | null {
  if (raw === null) {
    return null;
  }
  return expectNonEmptyString(raw, path);
}

function expectBoolean(raw: unknown, path: string): boolean {
  if (typeof raw !== 'boolean') {
    throw contractViolation(path, '布尔值', raw);
  }
  return raw;
}

function expectInteger(raw: unknown, path: string): number {
  if (typeof raw !== 'number' || !Number.isInteger(raw)) {
    throw contractViolation(path, '整数', raw);
  }
  return raw;
}

function expectPositiveInteger(raw: unknown, path: string): number {
  const value = expectInteger(raw, path);
  if (value < 1) {
    throw contractViolation(path, '正整数', value);
  }
  return value;
}

function expectNonNegativeInteger(raw: unknown, path: string): number {
  const value = expectInteger(raw, path);
  if (value < 0) {
    throw contractViolation(path, '非负整数', value);
  }
  return value;
}

function expectEnum<T extends string>(
  raw: unknown,
  allowed: ReadonlySet<string>,
  path: string
): T {
  if (typeof raw !== 'string' || !allowed.has(raw)) {
    throw contractViolation(path, `枚举 ${[...allowed].join('/')}`, raw);
  }
  return raw as T;
}

function expectClockTime(raw: unknown, path: string): string {
  if (typeof raw !== 'string' || !/^(?:[01]\d|2[0-3]):[0-5]\d$/.test(raw)) {
    throw contractViolation(path, 'HH:mm 时间', raw);
  }
  return raw;
}

function expectTimestamp(raw: unknown, path: string): string {
  if (typeof raw !== 'string' || raw.trim().length === 0) {
    throw contractViolation(path, 'RFC3339 时间戳字符串', raw);
  }
  return raw;
}

function expectNullableTimestamp(raw: unknown, path: string): string | null {
  if (raw === null) {
    return null;
  }
  return expectTimestamp(raw, path);
}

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

function contractViolation(path: string, expected: string, actual: unknown): ReviewIpcError {
  return new ReviewIpcError(
    REVIEW_CONTRACT_VIOLATION_CODE,
    `复盘 IPC 契约校验失败：${path} 应为 ${expected}，实际为 ${describeValue(actual)}`
  );
}

function describeValue(value: unknown): string {
  if (value === undefined) {
    return 'undefined';
  }
  if (typeof value === 'string') {
    return value.length > 80 ? `${JSON.stringify(value.slice(0, 80))}…` : JSON.stringify(value);
  }
  try {
    const text = JSON.stringify(value);
    if (typeof text !== 'string') {
      return String(value);
    }
    return text.length > 120 ? `${text.slice(0, 120)}…` : text;
  } catch {
    return String(value);
  }
}
