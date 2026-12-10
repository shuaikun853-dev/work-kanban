/**
 * M4 历史与报表 IPC 返回值的纯运行时校验（不依赖 Tauri / DOM）。
 *
 * 严格契约策略：
 * - 必填字段缺失、字段类型错误、未列出的额外字段 → 拒绝；
 * - 枚举只接受契约中的取值；日期严格 `YYYY-MM-DD`；
 * - 日报/周报的汇总数字必须与条目重新计算一致，防止后端统计口径漂移；
 * - 周报/月报的日期边界必须是自然周（周一至周日）或自然月；
 * - 校验失败抛出稳定错误码 `ipc-contract-violation` 的 `ReportIpcError`。
 *
 * 该模块可被 TypeScript 页面与 Node 契约测试直接加载。
 */

import type {
  DailyCompletedItemDto,
  DailyReportDto,
  FollowUpPlanDto,
  HistoryEntryDto,
  HistoryQueryInput,
  HistoryResultDto,
  HistoryWorkItemDto,
  PeriodDayDto,
  PeriodItemDto,
  PeriodReportDto,
  ProjectDistributionDto,
  ReportItemDto,
  ReportPeriod,
  ReportResult,
  ReportReviewStatus,
  ReportSource
} from '../contracts/reports';
import { parseWorkLogList } from './dailyWorkValidation.ts';
import { parseWorkItemHistoryList } from './workItemValidation.ts';

export const REPORT_CONTRACT_VIOLATION_CODE = 'ipc-contract-violation';

const REVIEW_STATUSES = new Set<string>([
  'not_started',
  'pending',
  'in_progress',
  'completed',
  'skipped'
]);
const REPORT_RESULTS = new Set<string>(['completed', 'progressed', 'not_executed']);
const REPORT_SOURCES = new Set<string>(['planned', 'unplanned']);
const PERIODS = new Set<string>(['week', 'month']);
const LIFECYCLE_STATUSES = new Set<string>([
  'pending',
  'not_started',
  'in_progress',
  'completed',
  'abandoned'
]);

const REPORT_ITEM_KEYS = [
  'workItemId',
  'title',
  'projectId',
  'projectName',
  'source',
  'result',
  'lifecycleCompleted',
  'summary',
  'nextStep',
  'sortOrder'
] as const;

const DAILY_COMPLETED_ITEM_KEYS = ['workItemId', 'title', 'projectName'] as const;

const PROJECT_DISTRIBUTION_KEYS = ['projectId', 'projectName', 'itemCount'] as const;

const DAILY_REPORT_KEYS = [
  'workDate',
  'reviewStatus',
  'reviewConfirmed',
  'noWorkConfirmed',
  'plannedCount',
  'completedCount',
  'progressedCount',
  'notExecutedCount',
  'unplannedCount',
  'unconfirmedCount',
  'items',
  'completedItems',
  'projectDistribution',
  'generatedAt'
] as const;

const PERIOD_ITEM_KEYS = [
  'workItemId',
  'title',
  'projectName',
  'plannedCount',
  'executedCount',
  'completed',
  'progressed',
  'notExecutedCount',
  'unconfirmedCount'
] as const;

const PERIOD_DAY_KEYS = [
  'workDate',
  'reviewStatus',
  'reviewConfirmed',
  'plannedCount',
  'executedCount',
  'completedCount',
  'progressedCount',
  'notExecutedCount',
  'unconfirmedCount'
] as const;

const FOLLOW_UP_PLAN_KEYS = [
  'workItemId',
  'title',
  'projectName',
  'nextStep',
  'workDate'
] as const;

const PERIOD_REPORT_KEYS = [
  'period',
  'label',
  'fromDate',
  'toDate',
  'uniqueWorkItemCount',
  'dailyPlanCount',
  'dailyExecutionCount',
  'completedWorkItemCount',
  'unexecutedCount',
  'unconfirmedCount',
  'items',
  'projectDistribution',
  'days',
  'followUpPlans'
] as const;

const HISTORY_WORK_ITEM_KEYS = [
  'id',
  'title',
  'projectId',
  'projectName',
  'lifecycleStatus'
] as const;

const HISTORY_ENTRY_KEYS = [
  'workDate',
  'workItemId',
  'title',
  'projectId',
  'projectName',
  'source',
  'result',
  'summary',
  'reviewStatus',
  'reviewConfirmed'
] as const;

const HISTORY_RESULT_KEYS = ['workItems', 'entries', 'workLogs', 'statusHistory'] as const;

/** 历史/报表 IPC 的稳定错误。 */
export class ReportIpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'ReportIpcError';
    this.code = code;
  }
}

// ---------------------------------------------------------------------------
// 返回值解析
// ---------------------------------------------------------------------------

/** 严格解析日报。 */
export function parseDailyReport(raw: unknown): DailyReportDto {
  const record = expectStrictRecord(raw, DAILY_REPORT_KEYS, '日报');
  const workDate = expectBusinessDate(record.workDate, '日报.workDate');
  const reviewStatus = expectReviewStatus(record.reviewStatus, '日报.reviewStatus');
  const reviewConfirmed = expectBoolean(record.reviewConfirmed, '日报.reviewConfirmed');
  const noWorkConfirmed = expectBoolean(record.noWorkConfirmed, '日报.noWorkConfirmed');
  if (reviewConfirmed !== (reviewStatus === 'completed')) {
    throw contractViolation('日报.reviewConfirmed', '仅 completed 时为 true', reviewConfirmed);
  }
  if (noWorkConfirmed && reviewStatus !== 'completed') {
    throw contractViolation('日报.noWorkConfirmed', '仅在 completed 复盘上为 true', noWorkConfirmed);
  }
  const items = expectArray(record.items, '日报.items').map((item, index) =>
    parseReportItem(item, `日报.items[${index}]`)
  );
  for (const [index, item] of items.entries()) {
    if (item.sortOrder !== index + 1) {
      throw contractViolation(`日报.items[${index}].sortOrder`, `等于 ${index + 1}`, item.sortOrder);
    }
  }
  const plannedItems = items.filter((item) => item.source === 'planned');
  const completedItems = parseDailyCompletedItems(record.completedItems);
  const completedIds = new Set(completedItems.map((item) => item.workItemId));
  for (const [index, item] of items.entries()) {
    if (
      item.lifecycleCompleted !==
      (item.workItemId !== null && completedIds.has(item.workItemId))
    ) {
      throw contractViolation(
        `日报.items[${index}].lifecycleCompleted`,
        '与当天完成事项一致',
        item.lifecycleCompleted
      );
    }
  }
  const plannedCount = expectNonNegativeInteger(record.plannedCount, '日报.plannedCount');
  assertCount('日报.plannedCount', plannedCount, plannedItems.length);
  const completedCount = expectNonNegativeInteger(record.completedCount, '日报.completedCount');
  assertCount('日报.completedCount', completedCount, completedItems.length);
  const progressedCount = expectNonNegativeInteger(record.progressedCount, '日报.progressedCount');
  assertCount(
    '日报.progressedCount',
    progressedCount,
    plannedItems.filter((item) => item.result === 'progressed').length
  );
  const notExecutedCount = expectNonNegativeInteger(
    record.notExecutedCount,
    '日报.notExecutedCount'
  );
  assertCount(
    '日报.notExecutedCount',
    notExecutedCount,
    plannedItems.filter((item) => item.result === 'not_executed').length
  );
  const unconfirmedCount = expectNonNegativeInteger(
    record.unconfirmedCount,
    '日报.unconfirmedCount'
  );
  assertCount(
    '日报.unconfirmedCount',
    unconfirmedCount,
    plannedItems.filter((item) => item.result === null && !item.lifecycleCompleted).length
  );
  if (progressedCount + notExecutedCount + unconfirmedCount > plannedCount) {
    throw contractViolation(
      '日报',
      '推进+未执行+未确认不超过当日计划数',
      `${progressedCount}/${notExecutedCount}/${unconfirmedCount} > ${plannedCount}`
    );
  }
  if (reviewConfirmed && unconfirmedCount > 0) {
    throw contractViolation('日报.unconfirmedCount', '已完成复盘不得有未确认计划项', unconfirmedCount);
  }
  const unplannedCount = expectNonNegativeInteger(record.unplannedCount, '日报.unplannedCount');
  assertCount(
    '日报.unplannedCount',
    unplannedCount,
    items.filter((item) => item.source === 'unplanned').length
  );
  const projectDistribution = parseProjectDistribution(
    record.projectDistribution,
    '日报.projectDistribution'
  );
  assertCount(
    '日报.projectDistribution',
    projectDistribution.reduce((total, row) => total + row.itemCount, 0),
    items.length
  );
  const generatedAt = expectString(record.generatedAt, '日报.generatedAt');

  return {
    workDate,
    reviewStatus,
    reviewConfirmed,
    noWorkConfirmed,
    plannedCount,
    completedCount,
    progressedCount,
    notExecutedCount,
    unplannedCount,
    unconfirmedCount,
    items,
    completedItems,
    projectDistribution,
    generatedAt
  };
}

/** 严格解析周报或月报。 */
export function parsePeriodReport(raw: unknown): PeriodReportDto {
  const record = expectStrictRecord(raw, PERIOD_REPORT_KEYS, '周报/月报');
  const period = expectEnum<ReportPeriod>(record.period, PERIODS, '周报/月报.period');
  const fromDate = expectBusinessDate(record.fromDate, '周报/月报.fromDate');
  const toDate = expectBusinessDate(record.toDate, '周报/月报.toDate');
  assertPeriodRange(period, fromDate, toDate);
  const label = expectNonEmptyString(record.label, '周报/月报.label');
  const items = expectArray(record.items, '周报/月报.items').map((item, index) =>
    parsePeriodItem(item, `周报/月报.items[${index}]`)
  );
  const uniqueWorkItemCount = expectNonNegativeInteger(
    record.uniqueWorkItemCount,
    '周报/月报.uniqueWorkItemCount'
  );
  assertCount('周报/月报.uniqueWorkItemCount', uniqueWorkItemCount, items.length);
  const dailyPlanCount = expectNonNegativeInteger(record.dailyPlanCount, '周报/月报.dailyPlanCount');
  assertCount(
    '周报/月报.dailyPlanCount',
    dailyPlanCount,
    items.reduce((total, item) => total + item.plannedCount, 0)
  );
  const dailyExecutionCount = expectNonNegativeInteger(
    record.dailyExecutionCount,
    '周报/月报.dailyExecutionCount'
  );
  assertCount(
    '周报/月报.dailyExecutionCount',
    dailyExecutionCount,
    items.reduce((total, item) => total + item.executedCount, 0)
  );
  const completedWorkItemCount = expectNonNegativeInteger(
    record.completedWorkItemCount,
    '周报/月报.completedWorkItemCount'
  );
  assertCount(
    '周报/月报.completedWorkItemCount',
    completedWorkItemCount,
    items.filter((item) => item.completed).length
  );
  const unexecutedCount = expectNonNegativeInteger(
    record.unexecutedCount,
    '周报/月报.unexecutedCount'
  );
  assertCount(
    '周报/月报.unexecutedCount',
    unexecutedCount,
    items.reduce((total, item) => total + item.notExecutedCount, 0)
  );
  const unconfirmedCount = expectNonNegativeInteger(
    record.unconfirmedCount,
    '周报/月报.unconfirmedCount'
  );
  assertCount(
    '周报/月报.unconfirmedCount',
    unconfirmedCount,
    items.reduce((total, item) => total + item.unconfirmedCount, 0)
  );
  const projectDistribution = parseProjectDistribution(
    record.projectDistribution,
    '周报/月报.projectDistribution'
  );
  const days = expectArray(record.days, '周报/月报.days').map((day, index) =>
    parsePeriodDay(day, `周报/月报.days[${index}]`, fromDate, toDate)
  );
  for (const [index, day] of days.entries()) {
    if (index > 0 && day.workDate <= days[index - 1].workDate) {
      throw contractViolation(
        `周报/月报.days[${index}].workDate`,
        '严格递增的业务日期',
        day.workDate
      );
    }
  }
  assertCount(
    '周报/月报.days.plannedCount',
    dailyPlanCount,
    days.reduce((total, day) => total + day.plannedCount, 0)
  );
  assertCount(
    '周报/月报.days.executedCount',
    dailyExecutionCount,
    days.reduce((total, day) => total + day.executedCount, 0)
  );
  const followUpPlans = expectArray(record.followUpPlans, '周报/月报.followUpPlans').map(
    (plan, index) => parseFollowUpPlan(plan, `周报/月报.followUpPlans[${index}]`, fromDate, toDate)
  );

  return {
    period,
    label,
    fromDate,
    toDate,
    uniqueWorkItemCount,
    dailyPlanCount,
    dailyExecutionCount,
    completedWorkItemCount,
    unexecutedCount,
    unconfirmedCount,
    items,
    projectDistribution,
    days,
    followUpPlans
  };
}

/** 严格解析历史查询结果；`expectedWorkItemId` 用于校验进度和状态历史归属。 */
export function parseHistoryResult(
  raw: unknown,
  expectedWorkItemId: string | null
): HistoryResultDto {
  const record = expectStrictRecord(raw, HISTORY_RESULT_KEYS, '历史查询结果');
  const workItems = expectArray(record.workItems, '历史查询结果.workItems').map((item, index) =>
    parseHistoryWorkItem(item, `历史查询结果.workItems[${index}]`)
  );
  const seen = new Set<string>();
  for (const [index, item] of workItems.entries()) {
    if (seen.has(item.id)) {
      throw contractViolation(`历史查询结果.workItems[${index}].id`, '不重复的稳定 ID', item.id);
    }
    seen.add(item.id);
  }
  const entries = expectArray(record.entries, '历史查询结果.entries').map((entry, index) =>
    parseHistoryEntry(entry, `历史查询结果.entries[${index}]`)
  );
  const rawLogs = expectArray(record.workLogs, '历史查询结果.workLogs');
  const rawHistory = expectArray(record.statusHistory, '历史查询结果.statusHistory');
  if (expectedWorkItemId === null) {
    if (rawLogs.length > 0 || rawHistory.length > 0) {
      throw contractViolation(
        '历史查询结果',
        '未指定事项时进度与状态历史为空',
        `${rawLogs.length}/${rawHistory.length}`
      );
    }
    return { workItems, entries, workLogs: [], statusHistory: [] };
  }
  // 复用 M2/M1 的进度与状态历史严格解析，但统一转换成本模块的错误类型。
  try {
    return {
      workItems,
      entries,
      workLogs: parseWorkLogList(rawLogs, expectedWorkItemId),
      statusHistory: parseWorkItemHistoryList(rawHistory, expectedWorkItemId)
    };
  } catch (error) {
    throw new ReportIpcError(
      REPORT_CONTRACT_VIOLATION_CODE,
      `历史查询结果归属校验失败：${error instanceof Error ? error.message : String(error)}`
    );
  }
}

/** 严格解析历史筛选项。 */
export function parseHistoryWorkItemList(raw: unknown): HistoryWorkItemDto[] {
  const items = expectArray(raw, '历史筛选项').map((item, index) =>
    parseHistoryWorkItem(item, `历史筛选项[${index}]`)
  );
  const seen = new Set<string>();
  for (const [index, item] of items.entries()) {
    if (seen.has(item.id)) {
      throw contractViolation(`历史筛选项[${index}].id`, '不重复的稳定 ID', item.id);
    }
    seen.add(item.id);
  }
  return items;
}

export function parseReportItem(raw: unknown, path: string): ReportItemDto {
  const record = expectStrictRecord(raw, REPORT_ITEM_KEYS, path);
  const source = expectEnum<ReportSource>(record.source, REPORT_SOURCES, `${path}.source`);
  const result =
    record.result === null
      ? null
      : expectEnum<ReportResult>(record.result, REPORT_RESULTS, `${path}.result`);
  if (source === 'planned' && result === null) {
    // 未确认的 planned 条目允许 result 为 null。
  }
  return {
    workItemId: expectNullableNonEmptyString(record.workItemId, `${path}.workItemId`),
    title: expectNonEmptyString(record.title, `${path}.title`),
    projectId: expectNullableNonEmptyString(record.projectId, `${path}.projectId`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    source,
    result,
    lifecycleCompleted: expectBoolean(
      record.lifecycleCompleted,
      `${path}.lifecycleCompleted`
    ),
    summary: expectNullableString(record.summary, `${path}.summary`),
    nextStep: expectNullableString(record.nextStep, `${path}.nextStep`),
    sortOrder: expectPositiveInteger(record.sortOrder, `${path}.sortOrder`)
  };
}

/** 严格解析当天完成事项；同一事项只允许出现一次。 */
export function parseDailyCompletedItems(raw: unknown): DailyCompletedItemDto[] {
  const rows = expectArray(raw, '日报.completedItems').map((row, index) => {
    const expected = `日报.completedItems[${index}]`;
    const record = expectStrictRecord(row, DAILY_COMPLETED_ITEM_KEYS, expected);
    return {
      workItemId: expectNonEmptyString(record.workItemId, `${expected}.workItemId`),
      title: expectNonEmptyString(record.title, `${expected}.title`),
      projectName: expectNullableNonEmptyString(record.projectName, `${expected}.projectName`)
    };
  });
  const seen = new Set<string>();
  for (const [index, row] of rows.entries()) {
    if (seen.has(row.workItemId)) {
      throw contractViolation(
        `日报.completedItems[${index}].workItemId`,
        '不重复的稳定工作事项 ID',
        row.workItemId
      );
    }
    seen.add(row.workItemId);
  }
  return rows;
}

export function parseProjectDistribution(
  raw: unknown,
  path: string
): ProjectDistributionDto[] {
  const rows = expectArray(raw, path).map((row, index) => {
    const expected = `${path}[${index}]`;
    const record = expectStrictRecord(row, PROJECT_DISTRIBUTION_KEYS, expected);
    return {
      projectId: expectNullableNonEmptyString(record.projectId, `${expected}.projectId`),
      projectName: expectNullableNonEmptyString(record.projectName, `${expected}.projectName`),
      itemCount: expectPositiveInteger(record.itemCount, `${expected}.itemCount`)
    };
  });
  const seen = new Set<string>();
  for (const row of rows) {
    const key = `${row.projectId ?? ''}\u0000${row.projectName ?? ''}`;
    if (seen.has(key)) {
      throw contractViolation(path, '不重复的项目分组', key);
    }
    seen.add(key);
  }
  return rows;
}

export function parsePeriodItem(raw: unknown, path: string): PeriodItemDto {
  const record = expectStrictRecord(raw, PERIOD_ITEM_KEYS, path);
  return {
    workItemId: expectNullableNonEmptyString(record.workItemId, `${path}.workItemId`),
    title: expectNonEmptyString(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    plannedCount: expectNonNegativeInteger(record.plannedCount, `${path}.plannedCount`),
    executedCount: expectNonNegativeInteger(record.executedCount, `${path}.executedCount`),
    completed: expectBoolean(record.completed, `${path}.completed`),
    progressed: expectBoolean(record.progressed, `${path}.progressed`),
    notExecutedCount: expectNonNegativeInteger(
      record.notExecutedCount,
      `${path}.notExecutedCount`
    ),
    unconfirmedCount: expectNonNegativeInteger(
      record.unconfirmedCount,
      `${path}.unconfirmedCount`
    )
  };
}

export function parsePeriodDay(
  raw: unknown,
  path: string,
  fromDate: string,
  toDate: string
): PeriodDayDto {
  const record = expectStrictRecord(raw, PERIOD_DAY_KEYS, path);
  const workDate = expectBusinessDate(record.workDate, `${path}.workDate`);
  if (workDate < fromDate || workDate > toDate) {
    throw contractViolation(`${path}.workDate`, `${fromDate}～${toDate} 内日期`, workDate);
  }
  const reviewStatus = expectReviewStatus(record.reviewStatus, `${path}.reviewStatus`);
  const reviewConfirmed = expectBoolean(record.reviewConfirmed, `${path}.reviewConfirmed`);
  if (reviewConfirmed !== (reviewStatus === 'completed')) {
    throw contractViolation(`${path}.reviewConfirmed`, '仅 completed 时为 true', reviewConfirmed);
  }
  const plannedCount = expectNonNegativeInteger(record.plannedCount, `${path}.plannedCount`);
  const completedCount = expectNonNegativeInteger(record.completedCount, `${path}.completedCount`);
  const progressedCount = expectNonNegativeInteger(
    record.progressedCount,
    `${path}.progressedCount`
  );
  const notExecutedCount = expectNonNegativeInteger(
    record.notExecutedCount,
    `${path}.notExecutedCount`
  );
  const unconfirmedCount = expectNonNegativeInteger(
    record.unconfirmedCount,
    `${path}.unconfirmedCount`
  );
  if (progressedCount + notExecutedCount + unconfirmedCount > plannedCount) {
    throw contractViolation(
      `${path}`,
      '推进+未执行+未确认不超过计划数',
      `${progressedCount}/${notExecutedCount}/${unconfirmedCount} > ${plannedCount}`
    );
  }
  const executedCount = expectNonNegativeInteger(record.executedCount, `${path}.executedCount`);
  if (executedCount < progressedCount) {
    throw contractViolation(`${path}.executedCount`, '不少于推进数', executedCount);
  }
  return {
    workDate,
    reviewStatus,
    reviewConfirmed,
    plannedCount,
    executedCount,
    completedCount,
    progressedCount,
    notExecutedCount,
    unconfirmedCount
  };
}

export function parseFollowUpPlan(
  raw: unknown,
  path: string,
  fromDate: string,
  toDate: string
): FollowUpPlanDto {
  const record = expectStrictRecord(raw, FOLLOW_UP_PLAN_KEYS, path);
  const workDate = expectBusinessDate(record.workDate, `${path}.workDate`);
  if (workDate < fromDate || workDate > toDate) {
    throw contractViolation(`${path}.workDate`, `${fromDate}～${toDate} 内日期`, workDate);
  }
  return {
    workItemId: expectNullableNonEmptyString(record.workItemId, `${path}.workItemId`),
    title: expectNonEmptyString(record.title, `${path}.title`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    nextStep: expectNonEmptyString(record.nextStep, `${path}.nextStep`),
    workDate
  };
}

export function parseHistoryWorkItem(raw: unknown, path: string): HistoryWorkItemDto {
  const record = expectStrictRecord(raw, HISTORY_WORK_ITEM_KEYS, path);
  return {
    id: expectNonEmptyString(record.id, `${path}.id`),
    title: expectNonEmptyString(record.title, `${path}.title`),
    projectId: expectNullableNonEmptyString(record.projectId, `${path}.projectId`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    // 已清理档案没有当前生命周期状态；不得由前端补一个假状态。
    lifecycleStatus:
      record.lifecycleStatus === null
        ? null
        : expectEnum<string>(record.lifecycleStatus, LIFECYCLE_STATUSES, `${path}.lifecycleStatus`)
  };
}

export function parseHistoryEntry(raw: unknown, path: string): HistoryEntryDto {
  const record = expectStrictRecord(raw, HISTORY_ENTRY_KEYS, path);
  const reviewStatus = expectReviewStatus(record.reviewStatus, `${path}.reviewStatus`);
  const reviewConfirmed = expectBoolean(record.reviewConfirmed, `${path}.reviewConfirmed`);
  if (reviewConfirmed !== (reviewStatus === 'completed')) {
    throw contractViolation(`${path}.reviewConfirmed`, '仅 completed 时为 true', reviewConfirmed);
  }
  return {
    workDate: expectBusinessDate(record.workDate, `${path}.workDate`),
    workItemId: expectNullableNonEmptyString(record.workItemId, `${path}.workItemId`),
    title: expectNonEmptyString(record.title, `${path}.title`),
    projectId: expectNullableNonEmptyString(record.projectId, `${path}.projectId`),
    projectName: expectNullableNonEmptyString(record.projectName, `${path}.projectName`),
    source: expectEnum<ReportSource>(record.source, REPORT_SOURCES, `${path}.source`),
    result:
      record.result === null
        ? null
        : expectEnum<ReportResult>(record.result, REPORT_RESULTS, `${path}.result`),
    summary: expectNullableString(record.summary, `${path}.summary`),
    reviewStatus,
    reviewConfirmed
  };
}

// ---------------------------------------------------------------------------
// 请求参数
// ---------------------------------------------------------------------------

/** 校验业务日期字符串。 */
export function expectBusinessDate(value: unknown, label: string): string {
  if (typeof value !== 'string' || !isBusinessDate(value)) {
    throw contractViolation(label, '合法的 YYYY-MM-DD 业务日期', value);
  }
  return value;
}

/** 校验报告周期。 */
export function expectReportPeriod(value: string, label: string): ReportPeriod {
  return expectEnum<ReportPeriod>(value, PERIODS, label);
}

/** 规范化历史查询条件：空字符串视为未限定，校验日期与状态。 */
export function normalizeHistoryQueryInput(input: HistoryQueryInput): HistoryQueryInput {
  if (typeof input !== 'object' || input === null) {
    throw contractViolation('历史查询条件', '对象', input);
  }
  const workItemId = optionalNonEmpty(input.workItemId, '历史查询条件.workItemId');
  const projectId = optionalNonEmpty(input.projectId, '历史查询条件.projectId');
  const status = optionalNonEmpty(input.status, '历史查询条件.status');
  if (status !== null && !LIFECYCLE_STATUSES.has(status)) {
    throw contractViolation(
      '历史查询条件.status',
      `枚举 ${[...LIFECYCLE_STATUSES].join('/')}`,
      status
    );
  }
  const fromDate =
    input.fromDate === undefined || input.fromDate === null || input.fromDate === ''
      ? null
      : expectBusinessDate(input.fromDate, '历史查询条件.fromDate');
  const toDate =
    input.toDate === undefined || input.toDate === null || input.toDate === ''
      ? null
      : expectBusinessDate(input.toDate, '历史查询条件.toDate');
  if (fromDate !== null && toDate !== null && fromDate > toDate) {
    throw contractViolation('历史查询条件', 'fromDate 不晚于 toDate', `${fromDate} > ${toDate}`);
  }
  return { workItemId, projectId, status, fromDate, toDate };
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

function expectString(raw: unknown, path: string): string {
  if (typeof raw !== 'string') {
    throw contractViolation(path, '字符串', raw);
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

function expectReviewStatus(raw: unknown, path: string): ReportReviewStatus {
  return expectEnum<ReportReviewStatus>(raw, REVIEW_STATUSES, path);
}

function optionalNonEmpty(raw: string | null | undefined, path: string): string | null {
  if (raw === undefined || raw === null || raw === '') {
    return null;
  }
  return expectNonEmptyString(raw, path);
}

function assertCount(path: string, actual: number, expected: number): void {
  if (actual !== expected) {
    throw contractViolation(path, `等于重新计算的 ${expected}`, actual);
  }
}

function assertPeriodRange(period: ReportPeriod, fromDate: string, toDate: string): void {
  const from = parseBusinessDate(fromDate);
  const to = parseBusinessDate(toDate);
  if (period === 'week') {
    const weekday = (from.getUTCDay() + 6) % 7;
    if (weekday !== 0) {
      throw contractViolation('周报/月报.fromDate', '自然周周一', fromDate);
    }
    if (to.getTime() - from.getTime() !== 6 * 24 * 60 * 60 * 1000) {
      throw contractViolation('周报/月报.toDate', '周日起止的自然周', toDate);
    }
    return;
  }
  if (from.getUTCDate() !== 1) {
    throw contractViolation('周报/月报.fromDate', '自然月 1 日', fromDate);
  }
  const lastDay = new Date(Date.UTC(from.getUTCFullYear(), from.getUTCMonth() + 1, 0));
  if (to.getTime() !== lastDay.getTime()) {
    throw contractViolation('周报/月报.toDate', '自然月最后一天', toDate);
  }
}

function parseBusinessDate(value: string): Date {
  return new Date(`${value}T00:00:00.000Z`);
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

function contractViolation(path: string, expected: string, actual: unknown): ReportIpcError {
  return new ReportIpcError(
    REPORT_CONTRACT_VIOLATION_CODE,
    `报表 IPC 契约校验失败：${path} 应为 ${expected}，实际为 ${describeValue(actual)}`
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
