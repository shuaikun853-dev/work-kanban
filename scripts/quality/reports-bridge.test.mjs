/**
 * M4 历史查询、日报、周报和月报 Bridge 运行时契约测试。
 *
 * 直接加载 src/lib/bridge/reportsValidation.ts（纯 TypeScript，无 Tauri/DOM 依赖），
 * 验证：
 * - 日报字段齐全；汇总数字与条目重新计算一致；完成复盘不得有未确认计划项；
 * - 周报/月报必须是自然周（周一至周日）或自然月；四项统计与条目一致；
 * - 历史条目执行结果、复盘状态与 `reviewConfirmed` 一致；
 * - 未指定事项时进度/状态历史必须为空；指定事项时进度与历史必须属于该事项；
 * - 历史查询条件在发 IPC 前校验日期、状态和日期范围。
 *
 * 不新增前端测试框架依赖，使用 Node 内置 `node:test` / `node:assert`。
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  REPORT_CONTRACT_VIOLATION_CODE,
  ReportIpcError,
  normalizeHistoryQueryInput,
  parseDailyReport,
  parseHistoryResult,
  parsePeriodReport
} from '../../src/lib/bridge/reportsValidation.ts';

const WORK_ITEM_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001';
const PROJECT_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a002';

function reportItem(overrides = {}) {
  return {
    workItemId: WORK_ITEM_ID,
    title: '虚构整理商品数据',
    projectId: PROJECT_ID,
    projectName: '虚构客户项目',
    source: 'planned',
    result: 'completed',
    lifecycleCompleted: true,
    summary: '虚构简要进度',
    nextStep: null,
    sortOrder: 1,
    ...overrides
  };
}

function completedItem(overrides = {}) {
  return {
    workItemId: WORK_ITEM_ID,
    title: '虚构整理商品数据',
    projectName: '虚构客户项目',
    ...overrides
  };
}

function dailyReport(overrides = {}) {
  return {
    workDate: '2026-11-24',
    reviewStatus: 'completed',
    reviewConfirmed: true,
    noWorkConfirmed: false,
    plannedCount: 2,
    completedCount: 2,
    progressedCount: 1,
    notExecutedCount: 0,
    unplannedCount: 1,
    unconfirmedCount: 0,
    items: [
      reportItem({ sortOrder: 1 }),
      reportItem({
        workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a004',
        title: '虚构推进中的工作',
        result: 'progressed',
        lifecycleCompleted: false,
        sortOrder: 2
      }),
      reportItem({
        workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a003',
        title: '虚构计划外工作',
        source: 'unplanned',
        sortOrder: 3
      })
    ],
    completedItems: [
      completedItem(),
      completedItem({
        workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a003',
        title: '虚构计划外工作'
      })
    ],
    projectDistribution: [{ projectId: PROJECT_ID, projectName: '虚构客户项目', itemCount: 3 }],
    generatedAt: '2026-11-25T00:00:00.000Z',
    ...overrides
  };
}

function periodItem(overrides = {}) {
  return {
    workItemId: WORK_ITEM_ID,
    title: '虚构连续五天工作',
    projectName: '虚构客户项目',
    plannedCount: 2,
    executedCount: 2,
    completed: true,
    progressed: true,
    notExecutedCount: 0,
    unconfirmedCount: 0,
    ...overrides
  };
}

function periodDay(overrides = {}) {
  return {
    workDate: '2026-11-24',
    reviewStatus: 'completed',
    reviewConfirmed: true,
    plannedCount: 1,
    executedCount: 1,
    completedCount: 0,
    progressedCount: 1,
    notExecutedCount: 0,
    unconfirmedCount: 0,
    ...overrides
  };
}

function periodReport(overrides = {}) {
  return {
    period: 'week',
    label: '2026-11-23 ~ 2026-11-29',
    fromDate: '2026-11-23',
    toDate: '2026-11-29',
    uniqueWorkItemCount: 1,
    dailyPlanCount: 2,
    dailyExecutionCount: 2,
    completedWorkItemCount: 1,
    unexecutedCount: 0,
    unconfirmedCount: 0,
    items: [periodItem()],
    projectDistribution: [{ projectId: PROJECT_ID, projectName: '虚构客户项目', itemCount: 2 }],
    days: [
      periodDay({ workDate: '2026-11-24' }),
      periodDay({
        workDate: '2026-11-25',
        completedCount: 1,
        progressedCount: 0
      })
    ],
    followUpPlans: [],
    ...overrides
  };
}

function historyResult(overrides = {}) {
  return {
    workItems: [],
    entries: [],
    workLogs: [],
    statusHistory: [],
    ...overrides
  };
}

function expectViolation(callback, label) {
  let thrown = null;
  try {
    callback();
  } catch (error) {
    thrown = error;
  }
  assert.ok(thrown instanceof ReportIpcError, `${label} 必须抛出 ReportIpcError`);
  assert.equal(thrown.code, REPORT_CONTRACT_VIOLATION_CODE, label);
}

test('合法日报通过严格校验', () => {
  const parsed = parseDailyReport(dailyReport());
  assert.equal(parsed.workDate, '2026-11-24');
  assert.equal(parsed.reviewConfirmed, true);
  assert.equal(parsed.items.length, 3);
  assert.equal(parsed.completedCount, 2);
  assert.equal(parsed.completedItems.length, 2);
  assert.equal(parsed.projectDistribution[0].itemCount, 3);
});

test('M1 直接完成的日报接受未确认复盘结果与生命周期完成事实', () => {
  const parsed = parseDailyReport(
    dailyReport({
      reviewStatus: 'not_started',
      reviewConfirmed: false,
      plannedCount: 1,
      completedCount: 1,
      progressedCount: 0,
      notExecutedCount: 0,
      unplannedCount: 0,
      unconfirmedCount: 0,
      items: [reportItem({ result: null, lifecycleCompleted: true, sortOrder: 1 })],
      completedItems: [completedItem()],
      projectDistribution: [{ projectId: PROJECT_ID, projectName: '虚构客户项目', itemCount: 1 }]
    })
  );
  assert.equal(parsed.items[0].result, null);
  assert.equal(parsed.items[0].lifecycleCompleted, true);
  assert.equal(parsed.completedCount, 1);
  assert.equal(parsed.unconfirmedCount, 0);

  // 已有完成事实的事项不得同时算作未确认。
  expectViolation(
    () =>
      parseDailyReport(
        dailyReport({
          reviewStatus: 'not_started',
          reviewConfirmed: false,
          plannedCount: 1,
          completedCount: 1,
          progressedCount: 0,
          notExecutedCount: 0,
          unconfirmedCount: 1,
          items: [reportItem({ result: null, lifecycleCompleted: true, sortOrder: 1 })],
          completedItems: [completedItem()]
        })
      ),
    '已完成事项被算作未确认'
  );
  // 条目存在完成事实，但对应的完成事项不在 completedItems 中。
  expectViolation(
    () =>
      parseDailyReport(
        dailyReport({
          items: [
            reportItem({ sortOrder: 1 }),
            reportItem({
              workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a099',
              title: '虚构未记录完成事实',
              result: 'progressed',
              lifecycleCompleted: true,
              sortOrder: 2
            }),
            reportItem({
              workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a003',
              title: '虚构计划外工作',
              source: 'unplanned',
              sortOrder: 3
            })
          ]
        })
      ),
    '条目完成事实不在 completedItems 中'
  );
  // 同一事项不得在完成事实数组中出现两次。
  expectViolation(
    () =>
      parseDailyReport(
        dailyReport({
          completedCount: 3,
          completedItems: [
            completedItem(),
            completedItem(),
            completedItem({
              workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a003',
              title: '虚构计划外工作'
            })
          ]
        })
      ),
    'completedItems 重复事项 ID'
  );
});

test('日报缺字段、未知字段、汇总不一致和未确认矛盾全部拒绝', () => {
  const missing = dailyReport();
  delete missing.generatedAt;
  expectViolation(() => parseDailyReport(missing), '缺字段');

  const missingCompleted = dailyReport();
  delete missingCompleted.completedItems;
  expectViolation(() => parseDailyReport(missingCompleted), '缺完成事实数组');

  expectViolation(
    () => parseDailyReport(dailyReport({ schemaVersion: 1 })),
    '未知字段'
  );
  expectViolation(
    () => parseDailyReport(dailyReport({ completedCount: 3 })),
    '完成数与完成事实不一致'
  );
  expectViolation(
    () => parseDailyReport(dailyReport({ completedItems: [completedItem()] })),
    '完成事实数量与汇总不一致'
  );
  expectViolation(
    () => parseDailyReport(dailyReport({ reviewConfirmed: false })),
    'reviewConfirmed 与状态不一致'
  );
  expectViolation(
    () =>
      parseDailyReport(
        dailyReport({ reviewStatus: 'skipped', reviewConfirmed: false, noWorkConfirmed: true })
      ),
    '跳过复盘却标记为确认无工作'
  );
});

test('周报和月报按自然周/自然月边界校验', () => {
  const week = parsePeriodReport(periodReport());
  assert.equal(week.period, 'week');
  assert.equal(week.dailyPlanCount, 2);

  const month = parsePeriodReport(
    periodReport({
      period: 'month',
      label: '2026年11月',
      fromDate: '2026-11-01',
      toDate: '2026-11-30'
    })
  );
  assert.equal(month.period, 'month');

  expectViolation(
    () => parsePeriodReport(periodReport({ fromDate: '2026-11-24' })),
    '周报起始不是周一'
  );
  expectViolation(
    () => parsePeriodReport(periodReport({ dailyExecutionCount: 3 })),
    '执行次数与条目不一致'
  );
  expectViolation(
    () =>
      parsePeriodReport(
        periodReport({
          period: 'month',
          label: '2026年11月',
          fromDate: '2026-11-02',
          toDate: '2026-11-30'
        })
      ),
    '月报起始不是 1 日'
  );
  expectViolation(
    () =>
      parsePeriodReport(
        periodReport({
          days: [periodDay({ workDate: '2026-11-24', plannedCount: 2, progressedCount: 2 })],
          items: [periodItem({ plannedCount: 2 })]
        })
      ),
    '日报明细合计与周报数字不一致'
  );
});

test('历史结果校验执行结果、复盘状态和进度归属', () => {
  const empty = parseHistoryResult(historyResult(), null);
  assert.equal(empty.entries.length, 0);

  const entry = {
    workDate: '2026-11-24',
    workItemId: WORK_ITEM_ID,
    title: '虚构历史事项',
    projectId: PROJECT_ID,
    projectName: '虚构客户项目',
    source: 'planned',
    result: 'completed',
    summary: '虚构历史进度',
    reviewStatus: 'completed',
    reviewConfirmed: true
  };
  const withItem = parseHistoryResult(
    historyResult({
      workItems: [
        {
          id: WORK_ITEM_ID,
          title: '虚构历史事项',
          projectId: PROJECT_ID,
          projectName: '虚构客户项目',
          lifecycleStatus: 'completed'
        }
      ],
      entries: [entry],
      workLogs: [
        {
          id: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a004',
          workItemId: WORK_ITEM_ID,
          workDate: '2026-11-24',
          whatDone: '虚构做了什么',
          currentProgress: null,
          problem: null,
          solution: null,
          nextStep: null,
          createdAt: '2026-11-24T00:00:00.000Z'
        }
      ],
      statusHistory: [
        {
          id: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a005',
          workItemId: WORK_ITEM_ID,
          eventType: 'completed',
          oldStatus: 'in_progress',
          newStatus: 'completed',
          occurredAt: '2026-11-24T00:00:00.000Z'
        }
      ]
    }),
    WORK_ITEM_ID
  );
  assert.equal(withItem.entries[0].result, 'completed');
  assert.equal(withItem.workLogs.length, 1);
  assert.equal(withItem.statusHistory.length, 1);

  expectViolation(
    () =>
      parseHistoryResult(
        historyResult({ workLogs: withItem.workLogs, entries: [entry] }),
        null
      ),
    '未指定事项却返回进度'
  );
  expectViolation(
    () =>
      parseHistoryResult(
        historyResult({
          workLogs: [
            {
              id: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a006',
              workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a099',
              workDate: '2026-11-24',
              whatDone: '虚构别的进度',
              currentProgress: null,
              problem: null,
              solution: null,
              nextStep: null,
              createdAt: '2026-11-24T00:00:00.000Z'
            }
          ]
        }),
        WORK_ITEM_ID
      ),
    '进度不属于查询事项'
  );
  expectViolation(
    () =>
      parseHistoryResult(
        historyResult({
          entries: [{ ...entry, reviewStatus: 'skipped', reviewConfirmed: true }]
        }),
        null
      ),
    '跳过复盘却标记为已确认'
  );
});

test('已清理事项的历史筛选项允许 null 生命周期状态', () => {
  const cleaned = {
    id: WORK_ITEM_ID,
    title: '虚构已清理事项',
    projectId: null,
    projectName: null,
    lifecycleStatus: null
  };
  const parsed = parseHistoryResult(historyResult({ workItems: [cleaned] }), null);
  assert.equal(parsed.workItems.length, 1);
  assert.equal(parsed.workItems[0].lifecycleStatus, null);

  expectViolation(
    () =>
      parseHistoryResult(
        historyResult({ workItems: [{ ...cleaned, lifecycleStatus: 'deleted' }] }),
        null
      ),
    '已清理事项不得返回伪造状态'
  );
});

test('历史查询条件在发 IPC 前校验日期、状态和范围', () => {
  const empty = normalizeHistoryQueryInput({});
  assert.deepEqual(empty, {
    workItemId: null,
    projectId: null,
    status: null,
    fromDate: null,
    toDate: null
  });
  const filled = normalizeHistoryQueryInput({
    workItemId: WORK_ITEM_ID,
    projectId: PROJECT_ID,
    status: 'completed',
    fromDate: '2026-11-01',
    toDate: '2026-11-30'
  });
  assert.equal(filled.status, 'completed');

  expectViolation(
    () => normalizeHistoryQueryInput({ status: 'done' }),
    '非法生命周期状态'
  );
  expectViolation(
    () => normalizeHistoryQueryInput({ fromDate: '2026-11-31' }),
    '非法业务日期'
  );
  expectViolation(
    () =>
      normalizeHistoryQueryInput({
        fromDate: '2026-11-30',
        toDate: '2026-11-01'
      }),
    '日期范围颠倒'
  );
});
