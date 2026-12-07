/**
 * M2 每日工作 Bridge 运行时契约测试。
 *
 * 直接加载 src/lib/bridge/dailyWorkValidation.ts（纯 TypeScript，无 Tauri/DOM 依赖），
 * 验证 Bridge 对 M2 冻结契约返回值的严格运行时校验：
 * - `WorkspaceSnapshotDto` 8 字段齐全；缺字段/类型错误/未知字段一律拒绝；
 * - `upcomingDays` 恰好 7 天且为业务日期今天 + 1 … 今天 + 7；
 * - 计划项/优先级/待跟进/今日完成/进度记录 DTO 逐字段校验；
 * - 生命周期状态、置顶顺序、评分、待补录数量等语义约束；
 * - 同一快照动态列表的业务 ID 唯一（前端 keyed each 的稳定 key）；
 * - `pendingWorkItems` 复用既有 8 字段待安排 DTO 的严格校验；
 * - 进度记录追加顺序保持后端返回，`whatDone` 必填；
 * - 校验失败抛出稳定错误码 `ipc-contract-violation` 的 `DailyWorkIpcError`。
 *
 * 不新增前端测试框架依赖，使用 Node 内置 `node:test` / `node:assert`。
 * 运行：node --test scripts/quality/daily-work-bridge.test.mjs
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  DAILY_WORK_CONTRACT_VIOLATION_CODE,
  DailyWorkIpcError,
  expectOrderedIds,
  expectPlanDate,
  expectWorkItemId,
  normalizeAppendWorkLogInput,
  parseWorkLog,
  parseWorkLogList,
  parseWorkspaceSnapshot
} from '../../src/lib/bridge/dailyWorkValidation.ts';
import {
  addBusinessDays,
  businessDateDiff,
  formatBusinessDateWithWeekday,
  formatPlanDateLabel,
  formatRelativeBusinessDate,
  isBusinessDate,
  todayBusinessDate
} from '../../src/lib/presentation/businessDate.ts';

const BUSINESS_DATE = '2026-12-03';
const WORK_ITEM_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001';
const PLAN_ITEM_ID = 'c0a2b7d4-1f2e-4a5b-8c9d-0e1f2a3b4c5d';

/** 测试内独立实现的 UTC 日期加天（只用于构造夹具，不复用被测实现）。 */
function addDays(date, days) {
  const [year, month, day] = date.split('-').map(Number);
  const result = new Date(Date.UTC(year, month - 1, day) + days * 24 * 60 * 60 * 1000);
  const mm = String(result.getUTCMonth() + 1).padStart(2, '0');
  const dd = String(result.getUTCDate()).padStart(2, '0');
  return `${result.getUTCFullYear()}-${mm}-${dd}`;
}

/** 与 Rust `DailyPlanItemDto` serde(camelCase) 输出一致的 9 字段夹具。 */
function rustSerializedPlanItem(overrides = {}) {
  return {
    id: PLAN_ITEM_ID,
    workItemId: WORK_ITEM_ID,
    title: '整理虚构商品数据',
    projectName: null,
    importance: null,
    urgency: null,
    dueDate: null,
    lifecycleStatus: 'not_started',
    isPinned: false,
    ...overrides
  };
}

/** 与 Rust `WorkspaceSnapshotDto` 输出一致的 8 字段夹具（未来 7 天日期正确）。 */
function rustSerializedSnapshot(overrides = {}) {
  const upcomingDays = [1, 2, 3, 4, 5, 6, 7].map((offset) => ({
    date: addDays(BUSINESS_DATE, offset),
    items: []
  }));
  return {
    businessDate: BUSINESS_DATE,
    todayPlan: [],
    upcomingDays,
    currentWork: null,
    completedToday: [],
    followUps: [],
    globalPriority: [],
    pendingWorkItems: [],
    ...overrides
  };
}

/** 与 Rust `CurrentWorkDto` 输出一致的 8 字段夹具。 */
function rustSerializedCurrentWork(overrides = {}) {
  return {
    id: WORK_ITEM_ID,
    title: '整理虚构商品数据',
    projectName: '虚构项目',
    importance: 3,
    urgency: 4,
    dueDate: '2026-12-20',
    lifecycleStatus: 'in_progress',
    changedAt: '2026-12-03T01:00:00.000Z',
    ...overrides
  };
}

/** 与 Rust `CompletedTodayItemDto` 输出一致的 7 字段夹具。 */
function rustSerializedCompletedItem(overrides = {}) {
  return {
    id: WORK_ITEM_ID,
    title: '整理虚构商品数据',
    projectName: null,
    importance: null,
    urgency: null,
    dueDate: null,
    completedAt: '2026-12-03T03:00:00.000Z',
    ...overrides
  };
}

/** 与 Rust `FollowUpItemDto` 输出一致的 6 字段夹具。 */
function rustSerializedFollowUp(overrides = {}) {
  return {
    workItemId: WORK_ITEM_ID,
    title: '整理虚构商品数据',
    projectName: null,
    lifecycleStatus: 'in_progress',
    lastSkippedAt: '2026-12-03T02:00:00.000Z',
    pendingEventCount: 1,
    ...overrides
  };
}

/** 与 Rust `GlobalPriorityItemDto` 输出一致的 10 字段夹具。 */
function rustSerializedPriorityItem(overrides = {}) {
  return {
    id: WORK_ITEM_ID,
    title: '整理虚构商品数据',
    projectName: null,
    importance: 3,
    urgency: 4,
    priorityScore: 7,
    lifecycleStatus: 'not_started',
    dueDate: null,
    isPinned: false,
    pinnedRank: null,
    ...overrides
  };
}

/** 与 Rust `WorkLogDto` 输出一致的 9 字段夹具。 */
function rustSerializedWorkLog(overrides = {}) {
  return {
    id: 'e0b3c8d5-2a3f-4b6c-9d0e-1f2a3b4c5d6e',
    workItemId: WORK_ITEM_ID,
    workDate: BUSINESS_DATE,
    whatDone: '核对了虚构商品数据差异',
    currentProgress: null,
    problem: null,
    solution: null,
    nextStep: null,
    createdAt: '2026-12-03T02:30:00.000Z',
    ...overrides
  };
}

/** 与既有 `PendingWorkItem` 8 字段夹具一致（见 work-item-bridge.test.mjs）。 */
function rustSerializedPendingWorkItem(overrides = {}) {
  return {
    id: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a002',
    projectId: null,
    projectName: null,
    projectIsArchived: false,
    title: '整理虚构待安排工作',
    lifecycleStatus: 'pending',
    createdAt: '2026-12-03T00:00:00.000Z',
    updatedAt: '2026-12-03T00:00:00.000Z',
    ...overrides
  };
}

function expectContractViolation(action, ...pathPatterns) {
  assert.throws(action, (error) => {
    assert.ok(error instanceof DailyWorkIpcError, '必须抛出 DailyWorkIpcError');
    assert.equal(error.code, DAILY_WORK_CONTRACT_VIOLATION_CODE);
    assert.match(error.message, /不符合契约/);
    for (const pattern of pathPatterns) {
      assert.match(error.message, pattern);
    }
    return true;
  });
}

// ---------------------------------------------------------------------------
// WorkspaceSnapshotDto
// ---------------------------------------------------------------------------

test('空快照（8 字段齐全、7 天日期正确）通过严格校验', () => {
  const raw = rustSerializedSnapshot();
  const parsed = parseWorkspaceSnapshot(raw);
  assert.deepEqual(parsed, raw);
  assert.deepEqual(Object.keys(parsed).sort(), [
    'businessDate',
    'completedToday',
    'currentWork',
    'followUps',
    'globalPriority',
    'pendingWorkItems',
    'todayPlan',
    'upcomingDays'
  ]);
  assert.equal(parsed.upcomingDays.length, 7);
});

test('完整快照（计划/当前工作/已完成/待跟进/全局优先级/待安排）通过校验', () => {
  const raw = rustSerializedSnapshot({
    todayPlan: [rustSerializedPlanItem()],
    upcomingDays: [1, 2, 3, 4, 5, 6, 7].map((offset) => ({
      date: addDays(BUSINESS_DATE, offset),
      items:
        offset === 1
          ? [
              rustSerializedPlanItem({
                id: 'c0a2b7d4-1f2e-4a5b-8c9d-0e1f2a3b4c5e',
                lifecycleStatus: 'in_progress'
              })
            ]
          : []
    })),
    currentWork: rustSerializedCurrentWork(),
    completedToday: [rustSerializedCompletedItem()],
    followUps: [rustSerializedFollowUp({ pendingEventCount: 2 })],
    globalPriority: [
      rustSerializedPriorityItem({ isPinned: true, pinnedRank: 1 }),
      rustSerializedPriorityItem({
        id: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a009',
        lifecycleStatus: 'in_progress',
        importance: null,
        urgency: null,
        priorityScore: 0
      })
    ],
    pendingWorkItems: [rustSerializedPendingWorkItem()]
  });
  const parsed = parseWorkspaceSnapshot(raw);
  assert.equal(parsed.currentWork?.id, WORK_ITEM_ID);
  assert.equal(parsed.followUps[0].pendingEventCount, 2);
  assert.equal(parsed.globalPriority[0].pinnedRank, 1);
  assert.equal(parsed.pendingWorkItems.length, 1);
});

test('快照缺少任一顶层字段都被拒绝（8 字段逐一验证）', () => {
  for (const field of Object.keys(rustSerializedSnapshot())) {
    const malformed = rustSerializedSnapshot();
    delete malformed[field];
    expectContractViolation(() => parseWorkspaceSnapshot(malformed), new RegExp(field));
  }
});

test('快照顶层未知字段被严格拒绝（含 snake_case 漂移）', () => {
  expectContractViolation(
    () => parseWorkspaceSnapshot(rustSerializedSnapshot({ unexpected: true })),
    /unexpected/
  );
  expectContractViolation(() =>
    parseWorkspaceSnapshot(rustSerializedSnapshot({ current_work: null }))
  );
});

test('快照非对象或 businessDate 非法时被拒绝', () => {
  for (const raw of [null, undefined, [], 'snapshot', 42]) {
    expectContractViolation(() => parseWorkspaceSnapshot(raw));
  }
  for (const businessDate of ['', '2026/12/03', '2026-13-01', '2026-02-30', '2026-12-3', 20261203]) {
    expectContractViolation(
      () => parseWorkspaceSnapshot(rustSerializedSnapshot({ businessDate })),
      /businessDate/
    );
  }
});

test('upcomingDays 必须恰好 7 天且为今天 + 1 … 今天 + 7', () => {
  const short = rustSerializedSnapshot();
  short.upcomingDays = short.upcomingDays.slice(0, 6);
  expectContractViolation(() => parseWorkspaceSnapshot(short), /upcomingDays/);

  const long = rustSerializedSnapshot();
  long.upcomingDays = [...long.upcomingDays, { date: addDays(BUSINESS_DATE, 8), items: [] }];
  expectContractViolation(() => parseWorkspaceSnapshot(long), /upcomingDays/);

  const wrongStart = rustSerializedSnapshot();
  wrongStart.upcomingDays[0].date = BUSINESS_DATE;
  expectContractViolation(() => parseWorkspaceSnapshot(wrongStart), /upcomingDays\[0\]\.date/);

  const nonSequential = rustSerializedSnapshot();
  nonSequential.upcomingDays[3].date = addDays(BUSINESS_DATE, 9);
  expectContractViolation(() => parseWorkspaceSnapshot(nonSequential), /upcomingDays\[3\]\.date/);

  expectContractViolation(() =>
    parseWorkspaceSnapshot(rustSerializedSnapshot({ upcomingDays: {} }))
  );
});

test('今日计划项 9 字段缺字段/类型错误/未知字段被拒绝', () => {
  for (const field of Object.keys(rustSerializedPlanItem())) {
    const malformed = rustSerializedPlanItem();
    delete malformed[field];
    expectContractViolation(
      () => parseWorkspaceSnapshot(rustSerializedSnapshot({ todayPlan: [malformed] })),
      /todayPlan\[0\]/
    );
  }
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ extra: true })] })
    )
  );
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ importance: '3' })] })
    )
  );
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ isPinned: 'false' })] })
    )
  );
});

test('计划项生命周期状态与工作事项 ID 语义必须一致', () => {
  // 事项存在但没有生命周期状态
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({
        todayPlan: [rustSerializedPlanItem({ lifecycleStatus: null })]
      })
    )
  );
  // 事项已删除（workItemId = null）却带生命周期状态
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({
        todayPlan: [rustSerializedPlanItem({ workItemId: null, lifecycleStatus: 'not_started' })]
      })
    )
  );
  // 非法生命周期状态
  for (const lifecycleStatus of ['unknown', 'skipped', 'PENDING', 'done']) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(
        rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ lifecycleStatus })] })
      )
    );
  }
  // 工作事项缺失时允许快照标题回退（workItemId 与 lifecycleStatus 同为 null）
  const parsed = parseWorkspaceSnapshot(
    rustSerializedSnapshot({
      todayPlan: [rustSerializedPlanItem({ workItemId: null, lifecycleStatus: null })]
    })
  );
  assert.equal(parsed.todayPlan[0].workItemId, null);
  assert.equal(parsed.todayPlan[0].lifecycleStatus, null);
});

test('计划项评分范围与可空字段类型被严格校验', () => {
  for (const importance of [0, 6, 3.5, '3', true]) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(
        rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ importance })] })
      )
    );
  }
  for (const projectName of [123, '', {}]) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(
        rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ projectName })] })
      )
    );
  }
  const parsed = parseWorkspaceSnapshot(
    rustSerializedSnapshot({
      todayPlan: [
        rustSerializedPlanItem({
          importance: 5,
          urgency: 1,
          dueDate: '2026-12-31',
          projectName: '虚构项目'
        })
      ]
    })
  );
  assert.equal(parsed.todayPlan[0].importance, 5);
});

test('同一快照内动态列表业务 ID 必须唯一', () => {
  const duplicatedItemIds = rustSerializedSnapshot({
    todayPlan: [rustSerializedPlanItem(), rustSerializedPlanItem()]
  });
  expectContractViolation(() => parseWorkspaceSnapshot(duplicatedItemIds), /todayPlan\[1\]/);

  const duplicatedWorkItemIds = rustSerializedSnapshot({
    todayPlan: [
      rustSerializedPlanItem(),
      rustSerializedPlanItem({ id: 'c0a2b7d4-1f2e-4a5b-8c9d-0e1f2a3b4c5f' })
    ]
  });
  expectContractViolation(
    () => parseWorkspaceSnapshot(duplicatedWorkItemIds),
    /todayPlan\[1\]\.workItemId/
  );

  const duplicatedAcrossDays = rustSerializedSnapshot();
  duplicatedAcrossDays.upcomingDays[1].items = [
    rustSerializedPlanItem({ id: 'c0a2b7d4-1f2e-4a5b-8c9d-0e1f2a3b4c5a' })
  ];
  duplicatedAcrossDays.upcomingDays[2].items = [
    rustSerializedPlanItem({ id: 'c0a2b7d4-1f2e-4a5b-8c9d-0e1f2a3b4c5a' })
  ];
  expectContractViolation(() => parseWorkspaceSnapshot(duplicatedAcrossDays), /upcomingDays\[2\]/);

  const duplicatedCompleted = rustSerializedSnapshot({
    completedToday: [rustSerializedCompletedItem(), rustSerializedCompletedItem()]
  });
  expectContractViolation(() => parseWorkspaceSnapshot(duplicatedCompleted));

  const duplicatedFollowUps = rustSerializedSnapshot({
    followUps: [rustSerializedFollowUp(), rustSerializedFollowUp()]
  });
  expectContractViolation(() => parseWorkspaceSnapshot(duplicatedFollowUps));
});

test('当前工作为 null 或合法对象；字段类型错误被拒绝', () => {
  assert.equal(parseWorkspaceSnapshot(rustSerializedSnapshot()).currentWork, null);
  for (const currentWork of [true, {}, 'work', []]) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(rustSerializedSnapshot({ currentWork }))
    );
  }
  for (const field of Object.keys(rustSerializedCurrentWork())) {
    const malformed = rustSerializedCurrentWork();
    delete malformed[field];
    expectContractViolation(() =>
      parseWorkspaceSnapshot(rustSerializedSnapshot({ currentWork: malformed }))
    );
  }
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ currentWork: rustSerializedCurrentWork({ lifecycleStatus: 'x' }) })
    )
  );
});

test('今日已完成与待跟进 DTO 逐字段严格校验', () => {
  for (const field of Object.keys(rustSerializedCompletedItem())) {
    const malformed = rustSerializedCompletedItem();
    delete malformed[field];
    expectContractViolation(() =>
      parseWorkspaceSnapshot(rustSerializedSnapshot({ completedToday: [malformed] }))
    );
  }
  for (const field of Object.keys(rustSerializedFollowUp())) {
    const malformed = rustSerializedFollowUp();
    delete malformed[field];
    expectContractViolation(() =>
      parseWorkspaceSnapshot(rustSerializedSnapshot({ followUps: [malformed] }))
    );
  }
  for (const pendingEventCount of [0, -1, 1.5, '1']) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(
        rustSerializedSnapshot({ followUps: [rustSerializedFollowUp({ pendingEventCount })] })
      )
    );
  }
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ followUps: [rustSerializedFollowUp({ extra: 1 })] })
    )
  );
});

test('全局优先级项：状态、置顶顺序与评分被严格校验', () => {
  for (const lifecycleStatus of ['pending', 'completed', 'abandoned', 'unknown']) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(
        rustSerializedSnapshot({ globalPriority: [rustSerializedPriorityItem({ lifecycleStatus })] })
      )
    );
  }
  // 已置顶必须有从 1 开始的 pinnedRank
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({
        globalPriority: [rustSerializedPriorityItem({ isPinned: true, pinnedRank: null })]
      })
    )
  );
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({
        globalPriority: [rustSerializedPriorityItem({ isPinned: true, pinnedRank: 0 })]
      })
    )
  );
  // 未置顶必须 pinnedRank = null
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({
        globalPriority: [rustSerializedPriorityItem({ isPinned: false, pinnedRank: 1 })]
      })
    )
  );
  for (const priorityScore of [-1, 11, 3.5, '7']) {
    expectContractViolation(() =>
      parseWorkspaceSnapshot(
        rustSerializedSnapshot({ globalPriority: [rustSerializedPriorityItem({ priorityScore })] })
      )
    );
  }
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ globalPriority: [rustSerializedPriorityItem({ extra: 1 })] })
    )
  );
});

test('快照中的待安排列表复用既有 8 字段严格校验并被统一为 DailyWorkIpcError', () => {
  const valid = parseWorkspaceSnapshot(
    rustSerializedSnapshot({ pendingWorkItems: [rustSerializedPendingWorkItem()] })
  );
  assert.equal(valid.pendingWorkItems.length, 1);
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({
        pendingWorkItems: [rustSerializedPendingWorkItem({ lifecycleStatus: 'completed' })]
      })
    )
  );
  expectContractViolation(() =>
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ pendingWorkItems: [rustSerializedPendingWorkItem({ extra: 1 })] })
    )
  );
});

// ---------------------------------------------------------------------------
// WorkLogDto（append_work_log / list_work_logs）
// ---------------------------------------------------------------------------

test('合法进度记录（可空字段全为 null）通过校验并保留字段集合', () => {
  const raw = rustSerializedWorkLog();
  const parsed = parseWorkLog(raw, WORK_ITEM_ID);
  assert.deepEqual(parsed, raw);
  assert.deepEqual(Object.keys(parsed).sort(), [
    'createdAt',
    'currentProgress',
    'id',
    'nextStep',
    'problem',
    'solution',
    'whatDone',
    'workDate',
    'workItemId'
  ]);
});

test('进度记录缺少任一字段、未知字段、类型错误被拒绝', () => {
  for (const field of Object.keys(rustSerializedWorkLog())) {
    const malformed = rustSerializedWorkLog();
    delete malformed[field];
    expectContractViolation(() => parseWorkLog(malformed, WORK_ITEM_ID), new RegExp(field));
  }
  expectContractViolation(() =>
    parseWorkLog(rustSerializedWorkLog({ extra: true }), WORK_ITEM_ID)
  );
  for (const createdAt of [0, null, {}]) {
    expectContractViolation(() => parseWorkLog(rustSerializedWorkLog({ createdAt }), WORK_ITEM_ID));
  }
  for (const workDate of ['', '2026-02-30', '2026-1-1', 20260101]) {
    expectContractViolation(() => parseWorkLog(rustSerializedWorkLog({ workDate }), WORK_ITEM_ID));
  }
});

test('进度记录必须属于所操作事项，且 whatDone 去除首尾空白后非空', () => {
  expectContractViolation(() =>
    parseWorkLog(
      rustSerializedWorkLog({ workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a099' }),
      WORK_ITEM_ID
    )
  );
  for (const whatDone of ['', '   ', '\t\n', '\u3000', 123, null]) {
    expectContractViolation(() => parseWorkLog(rustSerializedWorkLog({ whatDone }), WORK_ITEM_ID));
  }
  const parsed = parseWorkLog(
    rustSerializedWorkLog({
      whatDone: '  核对了虚构商品数据差异  ',
      currentProgress: '已完成一半',
      problem: '虚构字段缺失',
      solution: '用虚构脚本补齐',
      nextStep: '明天继续核对'
    }),
    WORK_ITEM_ID
  );
  assert.equal(parsed.whatDone, '  核对了虚构商品数据差异  ');
  assert.equal(parsed.solution, '用虚构脚本补齐');
});

test('进度记录清单保持后端追加顺序、拒绝重复 ID 与非数组', () => {
  const first = rustSerializedWorkLog();
  const second = rustSerializedWorkLog({
    id: 'e0b3c8d5-2a3f-4b6c-9d0e-1f2a3b4c5d6f',
    whatDone: '追加的第二条进度'
  });
  const parsed = parseWorkLogList([first, second], WORK_ITEM_ID);
  assert.deepEqual(
    parsed.map((log) => log.id),
    [first.id, second.id]
  );
  assert.deepEqual(
    parsed.map((log) => log.whatDone),
    [first.whatDone, second.whatDone]
  );
  expectContractViolation(() => parseWorkLogList([first, first], WORK_ITEM_ID));
  expectContractViolation(() => parseWorkLogList({ items: [first] }, WORK_ITEM_ID));
  expectContractViolation(() =>
    parseWorkLogList(
      [{ ...second, workItemId: '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a099' }],
      WORK_ITEM_ID
    )
  );
  assert.deepEqual(parseWorkLogList([], WORK_ITEM_ID), []);
});

// ---------------------------------------------------------------------------
// 请求参数防御式校验（Bridge 发 IPC 前）
// ---------------------------------------------------------------------------

test('append_work_log 请求：whatDone 必填，可空字段保留 null', () => {
  const normalized = normalizeAppendWorkLogInput({
    workItemId: WORK_ITEM_ID,
    whatDone: '\u3000  核对了虚构数据\u3000',
    currentProgress: '一半',
    problem: null,
    solution: null,
    nextStep: '明天继续'
  });
  assert.equal(normalized.whatDone, '核对了虚构数据');
  assert.equal(normalized.currentProgress, '一半');
  assert.equal(normalized.problem, null);
  assert.equal(normalized.nextStep, '明天继续');

  for (const whatDone of ['', '   ', '\t\n']) {
    expectContractViolation(
      () =>
        normalizeAppendWorkLogInput({
          workItemId: WORK_ITEM_ID,
          whatDone,
          currentProgress: null,
          problem: null,
          solution: null,
          nextStep: null
        }),
      /whatDone/
    );
  }
  expectContractViolation(
    () =>
      normalizeAppendWorkLogInput({
        workItemId: '   ',
        whatDone: '做了虚构工作',
        currentProgress: null,
        problem: null,
        solution: null,
        nextStep: null
      }),
    /workItemId/
  );
});

test('排序/日期/事项 ID 请求参数防御式校验', () => {
  for (const ids of [[], ['a', 'a'], ['a', ' '], 'a', null]) {
    expectContractViolation(() => expectOrderedIds(ids, '请求 itemIds'));
  }
  assert.deepEqual(expectOrderedIds(['a', 'b'], '请求 itemIds'), ['a', 'b']);

  for (const date of ['', '2026-02-30', '2026/12/03', 'today']) {
    expectContractViolation(() => expectPlanDate(date, '请求 workDate'));
  }
  assert.equal(expectPlanDate('2026-12-03', '请求 workDate'), '2026-12-03');

  for (const id of ['', '   ', 42, null]) {
    expectContractViolation(() => expectWorkItemId(id, '请求 id'));
  }
});

test('契约错误码稳定且包含字段路径', () => {
  try {
    parseWorkspaceSnapshot(
      rustSerializedSnapshot({ todayPlan: [rustSerializedPlanItem({ importance: '3' })] })
    );
    assert.fail('必须抛出契约错误');
  } catch (error) {
    assert.ok(error instanceof DailyWorkIpcError);
    assert.equal(error.name, 'DailyWorkIpcError');
    assert.equal(error.code, 'ipc-contract-violation');
    assert.match(error.message, /todayPlan\[0\]\.importance/);
    assert.match(error.message, /每日工作 IPC 返回值不符合契约/);
  }
});

// ---------------------------------------------------------------------------
// 业务日期纯展示（presentation/businessDate.ts）
//
// 业务时区固定 Asia/Shanghai（+08:00），必须与浏览器本地时区无关。
// ---------------------------------------------------------------------------

test('当前业务日期固定按 +08:00 计算，不依赖本地时区', () => {
  // UTC 16:30 = 北京时间次日 00:30
  assert.equal(todayBusinessDate(new Date('2026-12-03T16:30:00.000Z')), '2026-12-04');
  // UTC 15:59 = 北京时间当天 23:59
  assert.equal(todayBusinessDate(new Date('2026-12-03T15:59:00.000Z')), '2026-12-03');
});

test('业务日期加减天、跨月跨年、相对日期与星期展示', () => {
  assert.equal(addBusinessDays('2026-12-31', 1), '2027-01-01');
  assert.equal(addBusinessDays('2028-02-28', 1), '2028-02-29');
  assert.equal(addBusinessDays('2026-12-03', -3), '2026-11-30');
  assert.equal(businessDateDiff('2027-01-01', '2026-12-31'), 1);
  assert.equal(formatRelativeBusinessDate('2026-12-03', '2026-12-03'), '今天');
  assert.equal(formatRelativeBusinessDate('2026-12-04', '2026-12-03'), '明天');
  assert.equal(formatRelativeBusinessDate('2026-12-02', '2026-12-03'), '昨天');
  assert.equal(formatRelativeBusinessDate('2026-12-05', '2026-12-03'), '12月5日');
  assert.equal(formatPlanDateLabel('2026-12-03', '2026-12-03'), '今天 · 12月3日 星期四');
  assert.equal(formatPlanDateLabel('2026-12-04', '2026-12-03'), '明天 · 12月4日 星期五');
  assert.equal(formatPlanDateLabel('2026-12-05', '2026-12-03'), '12月5日 星期六');
  assert.equal(formatBusinessDateWithWeekday('2026-12-03'), '12月3日 星期四');
});

test('非法业务日期输入退化展示原字符串而不崩溃', () => {
  assert.equal(isBusinessDate('2026-02-30'), false);
  assert.equal(isBusinessDate('2026-12-03'), true);
  assert.equal(formatBusinessDateWithWeekday('2026-02-30'), '2026-02-30');
  assert.equal(addBusinessDays('bad-date', 1), 'bad-date');
  assert.equal(formatRelativeBusinessDate('bad-date', '2026-12-03'), 'bad-date');
});

