/**
 * M3 复盘/日历/设置 Bridge 运行时契约测试。
 *
 * 直接加载 src/lib/bridge/reviewValidation.ts（纯 TypeScript，无 Tauri/DOM 依赖），
 * 验证：
 * - ReviewSnapshotDto 8 字段齐全；缺字段/类型错误/未知字段一律拒绝；
 * - 复盘条目 ID 唯一，planItemCount / confirmedCount 与条目一致；
 * - 补录项必须有结果并关联工作事项；
 * - 到岗记录日期与 businessDate 一致；activeReview 必须早于 businessDate；
 * - 工作日历覆盖整月、日期连续、来源与 note 组合合法；
 * - 设置与提醒截止时刻固定 18:30；
 * - 请求参数（日期/结果/补录/年月/上班时间）在发 IPC 前被校验。
 *
 * 不新增前端测试框架依赖，使用 Node 内置 `node:test` / `node:assert`。
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  REVIEW_CONTRACT_VIOLATION_CODE,
  ReviewIpcError,
  expectBackfillResult,
  expectBusinessDate,
  expectCalendarYearMonth,
  expectReviewResult,
  expectWorkStartTimeInput,
  normalizeAddUnplannedReviewItemInput,
  parseAppSettings,
  parseCalendarMonth,
  parseReviewSnapshot
} from '../../src/lib/bridge/reviewValidation.ts';

const BUSINESS_DATE = '2026-12-07';
const PREVIOUS_WORKDAY = '2026-12-04';
const WORK_ITEM_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a001';
const REVIEW_ITEM_ID = 'c0a2b7d4-1f2e-4a5b-8c9d-0e1f2a3b4c5d';

function attendance(overrides = {}) {
  return {
    workDate: BUSINESS_DATE,
    plannedStartAt: '2026-12-07T01:00:00.000Z',
    actualArrivalAt: '2026-12-07T01:04:00.000Z',
    ...overrides
  };
}

function reviewItem(overrides = {}) {
  return {
    id: REVIEW_ITEM_ID,
    workItemId: WORK_ITEM_ID,
    title: '虚构整理商品数据',
    projectName: null,
    source: 'planned',
    result: null,
    sortOrder: 1,
    ...overrides
  };
}

function review(overrides = {}) {
  return {
    workDate: PREVIOUS_WORKDAY,
    status: 'pending',
    noWorkConfirmed: false,
    planItemCount: 1,
    confirmedCount: 0,
    items: [reviewItem()],
    ...overrides
  };
}

function snapshot(overrides = {}) {
  return {
    businessDate: BUSINESS_DATE,
    previousWorkday: PREVIOUS_WORKDAY,
    todayIsWorkday: true,
    workStartTime: '09:00',
    reminderWindowEnd: '18:30',
    todayAttendance: null,
    activeReview: review(),
    pendingReviewCount: 1,
    reminderActive: true,
    reminderLastSentAt: null,
    canStartPreviousReview: false,
    ...overrides
  };
}

function calendarDay(date, overrides = {}) {
  return {
    date,
    dayType: 'workday',
    source: 'default',
    note: null,
    isToday: false,
    ...overrides
  };
}

function calendarMonth(year, month, overrides = {}) {
  const count = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const prefix = `${year}-${String(month).padStart(2, '0')}`;
  const days = Array.from({ length: count }, (_, index) =>
    calendarDay(`${prefix}-${String(index + 1).padStart(2, '0')}`)
  );
  return { year, month, days, ...overrides };
}

function expectContractError(fn) {
  assert.throws(fn, (error) => {
    assert.ok(error instanceof ReviewIpcError);
    assert.equal(error.code, REVIEW_CONTRACT_VIOLATION_CODE);
    return true;
  });
}

test('valid snapshot parses and keeps generic counts', () => {
  const parsed = parseReviewSnapshot(
    snapshot({ todayAttendance: attendance() })
  );
  assert.equal(parsed.businessDate, BUSINESS_DATE);
  assert.equal(parsed.previousWorkday, PREVIOUS_WORKDAY);
  assert.equal(parsed.activeReview?.status, 'pending');
  assert.equal(parsed.pendingReviewCount, 1);
  assert.equal(parsed.todayAttendance?.plannedStartAt, '2026-12-07T01:00:00.000Z');
});

test('快照允许无计划的上个工作日主动开始空复盘', () => {
  const parsed = parseReviewSnapshot(
    snapshot({
      activeReview: null,
      pendingReviewCount: 0,
      reminderActive: false,
      canStartPreviousReview: true
    })
  );
  assert.equal(parsed.activeReview, null);
  assert.equal(parsed.canStartPreviousReview, true);
  // 休息日不提供空复盘入口；类型错误和未知字段仍然拒绝。
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({
        todayIsWorkday: false,
        activeReview: null,
        pendingReviewCount: 0,
        reminderActive: false,
        canStartPreviousReview: true
      })
    )
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ canStartPreviousReview: 'yes' }))
  );
});

test('snapshot rejects missing, extra and wrong-typed fields', () => {
  const missing = snapshot();
  delete missing.todayIsWorkday;
  expectContractError(() => parseReviewSnapshot(missing));

  const missingCanStart = snapshot();
  delete missingCanStart.canStartPreviousReview;
  expectContractError(() => parseReviewSnapshot(missingCanStart));

  expectContractError(() =>
    parseReviewSnapshot(snapshot({ extraField: true }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ pendingReviewCount: '1' }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ businessDate: '2026-2-07' }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ workStartTime: '9:00' }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ reminderWindowEnd: '18:00' }))
  );
});

test('snapshot enforces previous workday, attendance date and active review bounds', () => {
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ previousWorkday: BUSINESS_DATE }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ todayAttendance: attendance({ workDate: PREVIOUS_WORKDAY }) }))
  );
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({
        activeReview: review({ workDate: BUSINESS_DATE })
      })
    )
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ activeReview: null, pendingReviewCount: 1 }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ activeReview: review(), pendingReviewCount: 0 }))
  );
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({ activeReview: null, pendingReviewCount: 0, reminderActive: true })
    )
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ workStartTime: null }))
  );
});

test('reminder state fields are strict and nullable', () => {
  const parsed = parseReviewSnapshot(
    snapshot({ reminderLastSentAt: '2026-12-07T01:05:00.000Z' })
  );
  assert.equal(parsed.reminderActive, true);
  assert.equal(parsed.reminderLastSentAt, '2026-12-07T01:05:00.000Z');
  const idle = parseReviewSnapshot(
    snapshot({
      activeReview: null,
      pendingReviewCount: 0,
      reminderActive: false,
      reminderLastSentAt: '2026-12-04T01:05:00.000Z'
    })
  );
  assert.equal(idle.reminderActive, false);
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ reminderActive: 'yes' }))
  );
});

test('review rejects inconsistent counts, duplicate ids and invalid unplanned items', () => {
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ activeReview: review({ planItemCount: 2 }) }))
  );
  expectContractError(() =>
    parseReviewSnapshot(snapshot({ activeReview: review({ confirmedCount: 1 }) }))
  );
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({
        activeReview: review({
          items: [reviewItem(), reviewItem()],
          planItemCount: 2
        })
      })
    )
  );
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({
        activeReview: review({
          items: [reviewItem({ source: 'unplanned', workItemId: null, result: 'progressed' })],
          planItemCount: 0
        })
      })
    )
  );
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({ activeReview: review({ status: 'done' }) })
    )
  );
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({
        activeReview: review({ items: [reviewItem({ result: 'finished' })] })
      })
    )
  );
});

test('no-work confirmation is only allowed on completed reviews', () => {
  const parsed = parseReviewSnapshot(
    snapshot({
      activeReview: null,
      pendingReviewCount: 0,
      reminderActive: false
    })
  );
  assert.equal(parsed.activeReview, null);
  expectContractError(() =>
    parseReviewSnapshot(
      snapshot({
        activeReview: review({ noWorkConfirmed: true, status: 'in_progress' })
      })
    )
  );
});

test('app settings are strict and reminder end is fixed at 18:30', () => {
  const settings = {
    workStartTime: null,
    reminderWindowEnd: '18:30',
    toastEnabled: false,
    toastShortcutPath: 'C:\\Users\\fixture\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\WorkManager.lnk',
    autostartEnabled: false,
    autostartCommand: null
  };
  assert.equal(parseAppSettings(settings).workStartTime, null);
  expectContractError(() => parseAppSettings({ ...settings, extra: 1 }));
  expectContractError(() => parseAppSettings({ ...settings, reminderWindowEnd: '18:31' }));
  expectContractError(() => parseAppSettings({ ...settings, workStartTime: '09:00:00' }));
  expectContractError(() => parseAppSettings({ ...settings, toastShortcutPath: '' }));
  expectContractError(() => parseAppSettings({ ...settings, autostartEnabled: 'false' }));
});

test('calendar month requires every day in order and valid sources', () => {
  const month = parseCalendarMonth(calendarMonth(2026, 10));
  assert.equal(month.days.length, 31);
  assert.equal(month.days[0].date, '2026-10-01');

  const missingDay = calendarMonth(2026, 10);
  missingDay.days.pop();
  expectContractError(() => parseCalendarMonth(missingDay));

  const swapped = calendarMonth(2026, 10);
  [swapped.days[0], swapped.days[1]] = [swapped.days[1], swapped.days[0]];
  expectContractError(() => parseCalendarMonth(swapped));

  const defaultWithNote = calendarMonth(2026, 10);
  defaultWithNote.days[0].note = '不应出现';
  expectContractError(() => parseCalendarMonth(defaultWithNote));

  const badSource = calendarMonth(2026, 10);
  badSource.days[0].source = 'holiday';
  expectContractError(() => parseCalendarMonth(badSource));

  const twoToday = calendarMonth(2026, 10);
  twoToday.days[0].isToday = true;
  twoToday.days[1].isToday = true;
  expectContractError(() => parseCalendarMonth(twoToday));
});

test('official and manual calendar rows keep their notes', () => {
  const month = calendarMonth(2026, 10);
  month.days[0] = calendarDay('2026-10-01', {
    dayType: 'restday',
    source: 'official',
    note: '国庆节'
  });
  month.days[9] = calendarDay('2026-10-10', {
    dayType: 'workday',
    source: 'official',
    note: '国庆节调休上班'
  });
  month.days[7] = calendarDay('2026-10-08', {
    dayType: 'workday',
    source: 'manual',
    note: '公司临时调整'
  });
  const parsed = parseCalendarMonth(month);
  assert.equal(parsed.days[0].note, '国庆节');
  assert.equal(parsed.days[9].dayType, 'workday');
  assert.equal(parsed.days[7].source, 'manual');
});

test('request validators reject malformed input before IPC', () => {
  assert.equal(expectBusinessDate('2026-12-07', 'date'), '2026-12-07');
  assert.throws(() => expectBusinessDate('2026-12-7', 'date'));
  assert.throws(() => expectBusinessDate('2026-02-30', 'date'));

  assert.equal(expectReviewResult('progressed', 'result'), 'progressed');
  assert.throws(() => expectReviewResult('done', 'result'));

  assert.equal(expectBackfillResult('completed', 'result'), 'completed');
  assert.throws(() => expectBackfillResult('not_executed', 'result'));

  assert.deepEqual(expectCalendarYearMonth(2026, 12), { year: 2026, month: 12 });
  assert.throws(() => expectCalendarYearMonth(2026, 13));

  assert.equal(expectWorkStartTimeInput(null, 'time'), null);
  assert.equal(expectWorkStartTimeInput('09:00', 'time'), '09:00');
  assert.throws(() => expectWorkStartTimeInput('9:00', 'time'));
  assert.throws(() => expectWorkStartTimeInput('18:30:00', 'time'));

  const normalized = normalizeAddUnplannedReviewItemInput({
    workDate: '2026-12-04',
    title: '  临时处理样品  ',
    projectId: null,
    whatDone: '  整理了样品清单  ',
    result: 'progressed'
  });
  assert.equal(normalized.title, '临时处理样品');
  assert.equal(normalized.whatDone, '整理了样品清单');
  assert.throws(() =>
    normalizeAddUnplannedReviewItemInput({
      workDate: '2026-12-04',
      title: '   ',
      projectId: null,
      whatDone: '有效内容',
      result: 'progressed'
    })
  );
  assert.throws(() =>
    normalizeAddUnplannedReviewItemInput({
      workDate: '2026-12-04',
      title: '标题',
      projectId: null,
      whatDone: '内容',
      result: 'not_executed'
    })
  );
});

test('contract errors expose the stable code', () => {
  try {
    parseReviewSnapshot({});
    assert.fail('should throw');
  } catch (error) {
    assert.ok(error instanceof ReviewIpcError);
    assert.equal(error.code, REVIEW_CONTRACT_VIOLATION_CODE);
    assert.match(error.message, /复盘 IPC 契约校验失败/);
  }
});
