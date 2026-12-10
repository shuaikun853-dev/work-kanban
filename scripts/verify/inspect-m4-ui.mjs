/**
 * M4 历史查询与报表 CDP 检查器（Debug WebView2）。
 *
 * 用法：
 *   node scripts/verify/inspect-m4-ui.mjs --port 9361 --stage first --evidence <dir> --data-root <dir> --database <path>
 *   node scripts/verify/inspect-m4-ui.mjs --port 9361 --stage cleaned --evidence <dir> ... --compare <first fingerprint>
 *
 * 阶段：
 * - first：A1 四种历史维度、A2 日报结果与复盘未确认、A3 周报/月报四项口径与边界、
 *   A5 「历史 → 日报 → 周报 → 月报」真实界面流程，以及 P2-02/P2-03/P2-04 回归；
 *   生成下阶段对比指纹。
 * - refresh：P1 完成 2026-09-23 复盘后不打开该日日报，直接查周报和历史仍读取最新结果。
 * - cleaned：A4 模拟工作档案清理后，历史、日报、周报仍能还原必要信息，去重口径不变；
 *   已清理事项仍出现在历史筛选项并可按稳定 ID 查询。
 *
 * 只操作隔离 Debug 实例；证据写在 D:\WorkManager-test-data 下。
 */

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const TEST_ROOT = 'D:\\WorkManager-test-data';
const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const GUARD_SCRIPT = path.join(SCRIPT_DIR, 'guard-t1-04-path.ps1');
const REPO_ROOT = path.resolve(SCRIPT_DIR, '..', '..');

const args = process.argv.slice(2);
function arg(name, fallback = '') {
  const index = args.indexOf(`--${name}`);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
}

const port = Number(arg('port', '9361'));
const stage = arg('stage', 'first');
const evidenceDir = path.resolve(arg('evidence', ''));
const dataRoot = path.resolve(arg('data-root', ''));
const database = path.resolve(arg('database', ''));
const comparePath = arg('compare', '') === '' ? null : path.resolve(arg('compare', ''));
const uatRoot = path.resolve(dataRoot, '..', '..');
const expectedDataRoot = path.join(uatRoot, 'app', 'data');
const ITEM = {
  week: 'm4-item-week',
  sameA: 'm4-item-same-a',
  sameB: 'm4-item-same-b',
  weekBoundary: 'm4-item-week-boundary',
  monthBoundary: 'm4-item-month-boundary',
  dailyA: 'm4-item-daily-a',
  dailyB: 'm4-item-daily-b',
  dailyC: 'm4-item-daily-c',
  unplanned: 'm4-item-unplanned',
  noReview: 'm4-item-no-review',
  noWork: 'm4-item-no-work',
  pending: 'm4-item-pending',
  skipped: 'm4-item-skipped',
  restoredPlan: 'm4-item-restored-plan',
  reassigned: 'm4-item-reassigned',
  m1Completed: 'm4-item-m1-completed',
  refresh: 'm4-item-refresh'
};

function sanitizeText(value) {
  let text = String(value);
  text = text.split(REPO_ROOT).join('<repo>');
  text = text.split(TEST_ROOT).join('<test-root>');
  if (process.env.APPDATA) text = text.split(process.env.APPDATA).join('%APPDATA%');
  if (process.env.USERPROFILE) text = text.split(process.env.USERPROFILE).join('%USERPROFILE%');
  text = text.split('C:\\WorkManagerFormalSentinel').join('<formal-sentinel>');
  return text;
}

function sanitizeValue(value) {
  if (typeof value === 'string') return sanitizeText(value);
  if (Array.isArray(value)) return value.map(sanitizeValue);
  if (value && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, sanitizeValue(item)])
    );
  }
  return value;
}

function failClosed(message) {
  console.error(`INSPECT_M4_FAIL ${message}`);
  process.exit(2);
}

function evaluateGuard(kind, parameters) {
  const command = [
    '-NoProfile',
    '-NonInteractive',
    '-ExecutionPolicy',
    'Bypass',
    '-File',
    GUARD_SCRIPT,
    '-Kind',
    kind,
    ...parameters
  ];
  const completed = spawnSync('powershell.exe', command, {
    encoding: 'utf8',
    timeout: 90_000
  });
  const output = `${completed.stdout ?? ''}\n${completed.stderr ?? ''}`;
  let parsed = null;
  for (const line of output.split(/\r?\n/).reverse()) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('{')) continue;
    try {
      parsed = JSON.parse(trimmed);
      break;
    } catch {
      // 继续查找结构化结果。
    }
  }
  if (completed.status !== 0 || parsed === null || parsed.ok !== true) {
    const detail = parsed?.message ?? output.trim().slice(0, 400);
    failClosed(`native path guard rejected ${kind}: ${detail}`);
  }
  return parsed;
}

function writeEvidenceJson(target, payload) {
  evaluateGuard('evidence-file', [
    '-UatRoot',
    uatRoot,
    '-EvidenceDirectory',
    path.dirname(target),
    '-Path',
    target
  ]);
  fs.writeFileSync(target, JSON.stringify(sanitizeValue(payload), null, 2), 'utf8');
}

function writeScreenshot(target, bytes) {
  evaluateGuard('screenshot-file', ['-UatRoot', path.dirname(target), '-Path', target]);
  fs.writeFileSync(target, bytes);
}

function assertUnderTestRoot(target) {
  const resolved = path.resolve(target);
  const root = path.resolve(TEST_ROOT);
  if (!resolved.startsWith(`${root}${path.sep}`) && resolved !== root) {
    failClosed(`evidence path outside test root: ${resolved}`);
  }
  return resolved;
}

if (!evidenceDir) {
  failClosed('--evidence is required');
}
if (!dataRoot || !database) {
  failClosed('--data-root and --database are required');
}
assertUnderTestRoot(evidenceDir);
assertUnderTestRoot(uatRoot);
assertUnderTestRoot(dataRoot);
assertUnderTestRoot(database);
if (path.win32.resolve(dataRoot).toLowerCase() !== path.win32.resolve(expectedDataRoot).toLowerCase()) {
  failClosed(`--data-root must be this round's <uat-root>\\app\\data: ${dataRoot}`);
}
if (!fs.existsSync(evidenceDir) || !fs.statSync(evidenceDir).isDirectory()) {
  failClosed('evidence directory must already exist');
}

evaluateGuard('test-root', ['-Path', TEST_ROOT]);
evaluateGuard('uat-root', ['-Path', uatRoot]);
evaluateGuard('evidence-dir', ['-DatabasePath', database, '-Path', evidenceDir]);

const checks = [];
const skipped = [];

function check(name, pass, detail = '') {
  checks.push({ name, pass: Boolean(pass), detail: sanitizeText(detail) });
  console.log(`${pass ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${sanitizeText(detail)}` : ''}`);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (response.ok) {
        const targets = await response.json();
        const pages = targets.filter(
          (target) =>
            target.type === 'page' &&
            typeof target.webSocketDebuggerUrl === 'string' &&
            !(typeof target.url === 'string' && target.url.startsWith('devtools://'))
        );
        const page =
          pages.find((target) =>
            /^https?:\/\/(tauri\.localhost|localhost)(:|\/|$)/.test(
              typeof target.url === 'string' ? target.url : ''
            )
          ) ?? pages[0];
        if (page) {
          return page;
        }
      }
    } catch {
      // 应用尚未启动或 CDP 尚未就绪。
    }
    await sleep(500);
  }
  throw new Error('CDP page target not available');
}

const pageTarget = await findPageTarget();
const socket = new WebSocket(pageTarget.webSocketDebuggerUrl);
let messageId = 0;
const pending = new Map();

socket.addEventListener('message', (event) => {
  const payload = JSON.parse(event.data);
  if (payload.id === undefined) {
    return;
  }
  const entry = pending.get(payload.id);
  if (!entry) {
    return;
  }
  pending.delete(payload.id);
  if (payload.error) {
    entry.reject(new Error(`${payload.error.message} (${payload.error.code})`));
  } else {
    entry.resolve(payload.result);
  }
});

await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', () => reject(new Error('CDP websocket error')), {
    once: true
  });
});

function send(method, params = {}, timeoutMs = 30_000) {
  const id = ++messageId;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`CDP ${method} timeout`));
    }, timeoutMs);
    pending.set(id, {
      resolve: (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      reject: (error) => {
        clearTimeout(timer);
        reject(error);
      }
    });
    socket.send(JSON.stringify({ id, method, params }));
  });
}

async function evaluate(expression) {
  const result = await send('Runtime.evaluate', {
    expression,
    awaitPromise: true,
    returnByValue: true
  });
  if (result.exceptionDetails) {
    throw new Error(
      `Runtime.evaluate exception: ${result.exceptionDetails.text ?? 'unknown'} ${
        result.exceptionDetails.exception?.description ?? ''
      }`
    );
  }
  return result.result?.value;
}

async function waitFor(expression, label, timeoutMs = 20_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(expression)) {
        return true;
      }
    } catch {
      // 页面切换期间表达式可能暂时失败。
    }
    await sleep(250);
  }
  check(label, false, `timeout after ${timeoutMs}ms`);
  return false;
}

async function waitText(selector, expected, label, timeoutMs = 20_000) {
  const deadline = Date.now() + timeoutMs;
  const encodedSelector = JSON.stringify(selector);
  const encodedExpected = JSON.stringify(expected);
  while (Date.now() < deadline) {
    try {
      const text = await evaluate(`(() => {
        const el = document.querySelector(${encodedSelector});
        return el ? (el.textContent ?? '').trim() : null;
      })()`);
      if (text !== null && text.includes(expected)) {
        return true;
      }
    } catch {
      // 页面切换期间表达式可能暂时失败。
    }
    await sleep(250);
  }
  check(label, false, `timeout waiting for ${expected}`);
  return false;
}

/**
 * 等待按钮结束上一轮查询后，在页面内安装加载周期观察器。
 *
 * `Button` 的 `loading` 同时渲染 `disabled` 和 `aria-busy`；观察这两个属性就能确认
 * 本轮查询真正开始和结束。安装观察器与触发动作分开，触发后必须等到本轮 finished，
 * 才能读取本轮结果，不能用固定 sleep 或上一轮残留摘要。
 */
async function armLoadingWatch(selector, key, label, timeoutMs = 20_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const result = await evaluate(`(() => {
      const button = document.querySelector(${JSON.stringify(selector)});
      if (!button) return 'missing';
      if (button.disabled || button.getAttribute('aria-busy') === 'true') return 'busy';
      const state = { started: false, finished: false, observer: null };
      state.observer = new MutationObserver(() => {
        if (!button.isConnected) return;
        if (button.disabled || button.getAttribute('aria-busy') === 'true') state.started = true;
        else if (state.started) state.finished = true;
      });
      state.observer.observe(button, {
        attributes: true,
        attributeFilter: ['disabled', 'aria-busy']
      });
      window[${JSON.stringify(key)}] = state;
      return 'armed';
    })()`);
    if (result === 'armed') {
      return true;
    }
    if (result === 'missing') {
      check(`${label}（等待查询按钮）`, false, '未找到按钮');
      return false;
    }
    await sleep(100);
  }
  check(`${label}（等待上一轮结束）`, false, `timeout after ${timeoutMs}ms`);
  return false;
}

/** 等待本轮加载完成；只有亲眼看到开始和结束才算完成。 */
async function waitLoadingCycle(key, label) {
  const started = await waitFor(
    `window[${JSON.stringify(key)}]?.started === true`,
    `${label}（查询开始）`
  );
  const finished =
    started &&
    (await waitFor(`window[${JSON.stringify(key)}]?.finished === true`, `${label}（查询结束）`));
  await evaluate(`(() => {
    window[${JSON.stringify(key)}]?.observer?.disconnect();
    window[${JSON.stringify(key)}] = null;
    return true;
  })()`);
  return Boolean(started && finished);
}

async function click(selector) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    if (!element) return false;
    element.click();
    return true;
  })()`);
}

async function clickByText(selector, text) {
  return evaluate(`(() => {
    const nodes = Array.from(document.querySelectorAll(${JSON.stringify(selector)}));
    const element = nodes.find((node) => (node.textContent ?? '').trim() === ${JSON.stringify(text)});
    if (!element) return false;
    element.click();
    return true;
  })()`);
}

async function textOf(selector) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    return element ? (element.textContent ?? '').trim() : null;
  })()`);
}

async function attr(selector, name) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    return element ? element.getAttribute(${JSON.stringify(name)}) : null;
  })()`);
}

async function setSelect(selector, value) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    if (!element) return false;
    element.value = ${JSON.stringify(value)};
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
}

async function setInput(selector, value) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    if (!element) return false;
    const prototype = element.tagName === 'TEXTAREA'
      ? HTMLTextAreaElement.prototype
      : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(prototype, 'value').set;
    setter.call(element, ${JSON.stringify(value)});
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
}

async function screenshot(name) {
  const result = await send('Page.captureScreenshot', { format: 'png' });
  const target = path.join(evidenceDir, name);
  assertUnderTestRoot(target);
  writeScreenshot(target, Buffer.from(result.data, 'base64'));
}

async function readDailyCounts() {
  return evaluate(`(() => {
    const read = (key) => {
      const el = document.querySelector('[data-report-count="' + key + '"]');
      return el ? Number((el.textContent ?? '').trim()) : null;
    };
    return {
      planned: read('planned'),
      completed: read('completed'),
      progressed: read('progressed'),
      notExecuted: read('not-executed'),
      unplanned: read('unplanned'),
      unconfirmed: read('unconfirmed')
    };
  })()`);
}

async function readPeriodStats() {
  return evaluate(`(() => {
    const read = (key) => {
      const el = document.querySelector('[data-period-stat="' + key + '"]');
      return el ? Number((el.textContent ?? '').trim()) : null;
    };
    return {
      unique: read('unique'),
      plans: read('plans'),
      executions: read('executions'),
      completed: read('completed')
    };
  })()`);
}

async function readDailyItems() {
  return evaluate(`Array.from(document.querySelectorAll('[data-report-item]')).map((el) => ({
    workItemId: el.getAttribute('data-work-item-id'),
    result: el.getAttribute('data-result'),
    lifecycleCompleted: el.getAttribute('data-lifecycle-completed'),
    source: el.getAttribute('data-source'),
    title: el.querySelector('[data-report-item-title]')?.textContent?.trim() ?? '',
    text: (el.textContent ?? '').trim()
  }))`);
}

async function readPeriodItems() {
  return evaluate(`Array.from(document.querySelectorAll('[data-period-item]')).map((el) => ({
    workItemId: el.getAttribute('data-work-item-id'),
    completed: el.getAttribute('data-completed'),
    title: el.querySelector('[data-period-item-title]')?.textContent?.trim() ?? ''
  }))`);
}

async function readHistoryEntries() {
  return evaluate(`Array.from(document.querySelectorAll('[data-history-entry]')).map((el) => ({
    workItemId: el.getAttribute('data-work-item-id'),
    result: el.getAttribute('data-result'),
    source: el.getAttribute('data-source'),
    title: el.querySelector('.entry-title')?.textContent?.trim() ?? '',
    text: (el.textContent ?? '').trim()
  }))`);
}

async function historySummary() {
  return evaluate(`(() => {
    const el = document.querySelector('[data-history-summary]');
    return el ? {
      items: Number(el.getAttribute('data-history-items')),
      entries: Number(el.getAttribute('data-history-entries')),
      text: (el.textContent ?? '').trim()
    } : null;
  })()`);
}

function countBy(rows, predicate) {
  return rows.filter(predicate).length;
}

function statText(stats) {
  return `${stats.unique}/${stats.plans}/${stats.executions}/${stats.completed}`;
}

async function openPage(label) {
  const clicked = await clickByText('.nav-item', label);
  check(`导航.${label}`, clicked);
  await sleep(300);
}

/**
 * 设置筛选条件并执行一次查询：先等到上一轮结束、按钮可点击，再点击；点击后必须
 * 等到本轮加载真正开始并结束，调用方才校验本轮结果。
 */
async function selectHistoryFilters(filters, label = '历史查询') {
  await setSelect('[data-history-filter="item"]', filters.item ?? '');
  await setSelect('[data-history-filter="project"]', filters.project ?? '');
  await setSelect('[data-history-filter="status"]', filters.status ?? '');
  await setInput('[data-history-filter="from"]', filters.from ?? '');
  await setInput('[data-history-filter="to"]', filters.to ?? '');
  if (!(await armLoadingWatch('[data-action="history-query"]', '__m4HistoryQuery', label))) {
    return false;
  }
  if (!(await click('[data-action="history-query"]'))) {
    check(`${label}（点击查询）`, false, '未找到查询按钮');
    return false;
  }
  return waitLoadingCycle('__m4HistoryQuery', label);
}

async function waitHistoryCounts(items, entries, label) {
  return waitFor(
    `(() => {
      const el = document.querySelector('[data-history-summary]');
      return el !== null &&
        el.getAttribute('data-history-items') === ${JSON.stringify(String(items))} &&
        el.getAttribute('data-history-entries') === ${JSON.stringify(String(entries))};
    })()`,
    label
  );
}

async function setReportDate(date, expectedLabel, expectedPlanned, expectedReview, label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m4ReportLoad', label))) {
    return;
  }
  await setInput('[data-report-date]', date);
  if (!(await waitLoadingCycle('__m4ReportLoad', label))) {
    return;
  }
  await waitText('[data-report-label]', expectedLabel, `${label}（日期）`);
  await waitText('[data-report-count="planned"]', String(expectedPlanned), `${label}（计划数）`);
  await waitFor(
    `document.querySelector('[data-report-review]')?.getAttribute('data-report-review') === ${JSON.stringify(expectedReview)}`,
    `${label}（复盘状态）`
  );
}

async function setWeekAnchor(date, expectedRange, expectedUnique, label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m4ReportLoad', label))) {
    return;
  }
  await setInput('[data-report-anchor]', date);
  if (!(await waitLoadingCycle('__m4ReportLoad', label))) {
    return;
  }
  await waitText('[data-period-range]', expectedRange, `${label}（范围）`);
  await waitText('[data-period-stat="unique"]', String(expectedUnique), `${label}（唯一事项）`);
}

async function setMonthAnchor(month, expectedLabel, expectedUnique, label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m4ReportLoad', label))) {
    return;
  }
  await setInput('[data-report-anchor]', month);
  if (!(await waitLoadingCycle('__m4ReportLoad', label))) {
    return;
  }
  await waitText('[data-period-label]', expectedLabel, `${label}（月份）`);
  await waitText('[data-period-stat="unique"]', String(expectedUnique), `${label}（唯一事项）`);
}

/** 点击「刷新」并等待本轮加载结束。 */
async function refreshReport(label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m4ReportLoad', label))) {
    return false;
  }
  if (!(await click('[data-action="report-refresh"]'))) {
    check(`${label}（点击刷新）`, false, '未找到刷新按钮');
    return false;
  }
  return waitLoadingCycle('__m4ReportLoad', label);
}

async function readPeriodDayCounts(workDate) {
  return evaluate(`(() => {
    const el = document.querySelector('[data-period-day="' + ${JSON.stringify(workDate)} + '"]');
    return el ? (el.textContent ?? '').replace(/\\s+/g, ' ').trim() : null;
  })()`);
}

function recordFingerprint(name, value) {
  fingerprint[name] = value;
}

const fingerprint = {};

async function stageFirst() {
  if (
    !(await waitFor(
      `document.querySelector('[data-workspace-page="overview"]') !== null`,
      '工作总览加载'
    ))
  ) {
    return writeResult();
  }

  // -------------------------------------------------------------------------
  // A1：从真实界面按事项、项目、日期、状态查询同一组虚构历史数据。
  // -------------------------------------------------------------------------
  await openPage('历史记录');
  if (!(await waitFor(`document.querySelector('[data-history-page]') !== null`, '历史页加载'))) {
    return writeResult();
  }
  check('a5.flow.history', true, '工作总览 → 历史记录');

  if (!(await selectHistoryFilters({
    item: ITEM.dailyA,
    from: '2026-10-01',
    to: '2026-12-10'
  }, 'A1 按事项查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(1, 1, 'A1 按事项查询完成'))) {
    return writeResult();
  }
  const byItemEntries = await readHistoryEntries();
  check(
    'a1.byItem.entry',
    byItemEntries.length === 1 &&
      byItemEntries[0].workItemId === ITEM.dailyA &&
      byItemEntries[0].result === 'completed' &&
      byItemEntries[0].title === '虚构日报完成事项',
    JSON.stringify(byItemEntries)
  );
  await waitFor(
    `document.querySelector('[data-history-detail="${ITEM.dailyA}"]') !== null`,
    'A1 事项进度详情加载'
  );
  const detailText = (await textOf(`[data-history-detail="${ITEM.dailyA}"]`)) ?? '';
  check('a1.byItem.log', detailText.includes('虚构完成当日工作'));
  check('a1.byItem.statusHistory', detailText.includes('确认完成'));
  await screenshot('m4-first-history-item.png');

  if (!(await selectHistoryFilters({
    project: 'm4-project-client',
    from: '2026-10-01',
    to: '2026-12-10'
  }, 'A1 按项目查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(5, 9, 'A1 按项目查询完成'))) {
    return writeResult();
  }
  const byProjectEntries = await readHistoryEntries();
  check(
    'a1.byProject.entries',
    byProjectEntries.length === 9 &&
      countBy(byProjectEntries, (entry) => entry.workItemId === ITEM.week) === 5 &&
      countBy(byProjectEntries, (entry) => entry.workItemId === ITEM.dailyA) === 1
  );
  check(
    'a1.byProject.snapshotTitles',
    byProjectEntries.some((entry) => entry.title === '虚构日报推进事项')
  );

  if (!(await selectHistoryFilters({
    from: '2026-12-08',
    to: '2026-12-08'
  }, 'A1 按日期查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(17, 4, 'A1 按日期查询完成'))) {
    return writeResult();
  }
  const byDateEntries = await readHistoryEntries();
  check(
    'a1.byDate.results',
    byDateEntries.length === 4 &&
      countBy(byDateEntries, (entry) => entry.result === 'completed') === 2 &&
      countBy(byDateEntries, (entry) => entry.result === 'progressed') === 1 &&
      countBy(byDateEntries, (entry) => entry.result === 'not_executed') === 1 &&
      countBy(byDateEntries, (entry) => entry.source === 'unplanned') === 1,
    JSON.stringify(byDateEntries.map((entry) => [entry.result, entry.source]))
  );
  check(
    'a1.byDate.unplanned',
    byDateEntries.some(
      (entry) => entry.source === 'unplanned' && entry.title === '虚构计划外补录'
    )
  );
  await screenshot('m4-first-history-date.png');

  if (!(await selectHistoryFilters({
    status: 'completed',
    from: '2026-10-01',
    to: '2026-12-10'
  }, 'A1 按状态查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(7, 9, 'A1 按状态查询完成'))) {
    return writeResult();
  }
  const byStatusEntries = await readHistoryEntries();
  const completedIds = new Set([
    ITEM.week,
    ITEM.sameA,
    ITEM.sameB,
    ITEM.dailyA,
    ITEM.unplanned
  ]);
  check(
    'a1.byStatus.ids',
    byStatusEntries.length === 9 &&
      byStatusEntries.every((entry) => completedIds.has(entry.workItemId)) &&
      byStatusEntries.some((entry) => entry.workItemId === ITEM.week && entry.result === 'progressed')
  );
  check(
    'a1.sameDataset',
    byStatusEntries.some((entry) => entry.workItemId === ITEM.dailyA && entry.result === 'completed')
  );

  // P2-02：放弃后恢复的事项，恢复前旧计划仍应出现在首次历史补齐结果中。
  if (!(await selectHistoryFilters({
    item: ITEM.restoredPlan,
    from: '2026-09-15',
    to: '2026-09-15'
  }, 'P2-02 恢复前历史计划查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(1, 1, 'P2-02 恢复前历史计划查询完成'))) {
    return writeResult();
  }
  const restoredEntries = await readHistoryEntries();
  check(
    'p2-02.restoredPlan',
    restoredEntries.length === 1 &&
      restoredEntries[0].workItemId === ITEM.restoredPlan &&
      restoredEntries[0].title === '虚构恢复前计划事项',
    JSON.stringify(restoredEntries.map((entry) => [entry.workItemId, entry.title]))
  );

  // P2-04：历史项目 A + 当前生命周期已完成，必须按两个条件分别计算后取 AND。
  if (!(await selectHistoryFilters({
    project: 'm4-project-client',
    status: 'completed',
    from: '2026-09-16',
    to: '2026-09-16'
  }, 'P2-04 历史项目+状态组合查询'))) { return writeResult(); }
  if (
    !(await waitFor(
      `Array.from(document.querySelectorAll('[data-history-entry]')).some(
        (el) => el.getAttribute('data-work-item-id') === ${JSON.stringify(ITEM.reassigned)}
      )`,
      'P2-04 历史项目+状态组合查询完成'
    ))
  ) {
    return writeResult();
  }
  if (!(await waitHistoryCounts(1, 1, 'P2-04 历史项目+状态组合计数'))) {
    return writeResult();
  }
  const combinedEntries = await readHistoryEntries();
  check(
    'p2-04.combined',
    combinedEntries.length === 1 &&
      combinedEntries[0].workItemId === ITEM.reassigned &&
      combinedEntries[0].title === '虚构改派事项',
    JSON.stringify(combinedEntries.map((entry) => [entry.workItemId, entry.title]))
  );
  if (!(await selectHistoryFilters({
    project: 'm4-project-client',
    from: '2026-09-16',
    to: '2026-09-16'
  }, 'P2-04 单独按历史项目查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(1, 1, 'P2-04 单独按历史项目查询完成'))) {
    return writeResult();
  }
  const historicalProjectEntries = await readHistoryEntries();
  check(
    'p2-04.historicalProject',
    historicalProjectEntries.length === 1 &&
      historicalProjectEntries[0].workItemId === ITEM.reassigned,
    JSON.stringify(historicalProjectEntries.map((entry) => entry.workItemId))
  );

  // -------------------------------------------------------------------------
  // A2：日报完成/推进/未执行/计划外/无工作/复盘未确认。
  // -------------------------------------------------------------------------
  await openPage('报告');
  if (!(await waitFor(`document.querySelector('[data-report-page]') !== null`, '报告页加载'))) {
    return writeResult();
  }
  check('a5.flow.daily', true, '历史记录 → 报告日报');
  await setReportDate('2026-12-08', '12月8日 星期二', 3, 'completed', 'A2 日报 12-08 加载');
  await waitText('[data-report-count="planned"]', '3', 'A2 日报计划数');
  const dailyCounts = await readDailyCounts();
  check(
    'a2.daily.counts',
    dailyCounts.planned === 3 &&
      dailyCounts.completed === 2 &&
      dailyCounts.progressed === 1 &&
      dailyCounts.notExecuted === 1 &&
      dailyCounts.unplanned === 1 &&
      dailyCounts.unconfirmed === 0,
    JSON.stringify(dailyCounts)
  );
  check('a2.daily.reviewConfirmed', (await attr('[data-report-review]', 'data-report-review')) === 'completed');
  const dailyText = (await textOf('[data-report-page]')) ?? '';
  check('a2.daily.reviewBanner', dailyText.includes('复盘已确认'));
  const dailyItems = await readDailyItems();
  check(
    'a2.daily.items',
    dailyItems.some((item) => item.title === '虚构日报完成事项' && item.result === 'completed') &&
      dailyItems.some((item) => item.title === '虚构日报推进事项' && item.result === 'progressed') &&
      dailyItems.some((item) => item.title === '虚构日报未执行事项' && item.result === 'not_executed') &&
      dailyItems.some((item) => item.title === '虚构计划外补录' && item.source === 'unplanned'),
    JSON.stringify(dailyItems.map((item) => [item.title, item.result, item.source]))
  );
  check('a2.daily.summary', dailyText.includes('全部完成') && dailyText.includes('完成一半'));
  await screenshot('m4-first-daily-1208.png');

  const firstRepeat = JSON.stringify({
    counts: await readDailyCounts(),
    items: await readDailyItems()
  });
  if (!(await refreshReport('A2 日报重复刷新'))) {
    return writeResult();
  }
  const secondRepeat = JSON.stringify({
    counts: await readDailyCounts(),
    items: await readDailyItems()
  });
  check('a2.daily.repeatGeneration', firstRepeat === secondRepeat);

  // 日报与周报每日摘要必须使用同一完成口径：12-08 当天有 2 个完成事项。
  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-12-08', '2026-12-07 ~ 2026-12-13', 6, 'A2 周报每日摘要加载');
  const dailyWeekDay = await readPeriodDayCounts('2026-12-08');
  check(
    'a2.daily.weekConsistency',
    dailyWeekDay !== null && dailyWeekDay.includes('计划 3') && dailyWeekDay.includes('完成 2'),
    dailyWeekDay ?? 'missing'
  );
  await click('[data-report-tab="daily"]');

  await setReportDate('2026-12-05', '12月5日 星期六', 1, 'completed', 'A2 无工作日加载');
  const noWorkCounts = await readDailyCounts();
  const noWorkText = (await textOf('[data-report-page]')) ?? '';
  check(
    'a2.noWork',
    (await attr('[data-report-review]', 'data-report-review')) === 'completed' &&
      noWorkCounts.notExecuted === 1 &&
      noWorkText.includes('没有工作'),
    JSON.stringify(noWorkCounts)
  );

  await setReportDate('2026-12-09', '12月9日 星期三', 1, 'skipped', 'A2 跳过复盘日加载');
  check(
    'a2.unconfirmed.skipped',
    (await attr('[data-report-review]', 'data-report-review')) === 'skipped' &&
      (await readDailyCounts()).unconfirmed === 1 &&
      ((await textOf('[data-report-page]')) ?? '').includes('复盘未确认')
  );

  await setReportDate('2026-12-07', '12月7日 星期一', 1, 'pending', 'A2 待复盘日加载');
  check(
    'a2.unconfirmed.pending',
    (await attr('[data-report-review]', 'data-report-review')) === 'pending' &&
      (await readDailyCounts()).unconfirmed === 1
  );

  await setReportDate('2026-12-04', '12月4日 星期五', 1, 'not_started', 'A2 无复盘日加载');
  check(
    'a2.unconfirmed.notStarted',
    (await attr('[data-report-review]', 'data-report-review')) === 'not_started' &&
      (await readDailyCounts()).unconfirmed === 1
  );

  // -------------------------------------------------------------------------
  // A3：周报/月报四项口径、自然周/月边界、同名不同 ID。
  // -------------------------------------------------------------------------
  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-10-07', '2026-10-05 ~ 2026-10-11', 1, 'A3 周报 10 月加载');
  const weekOct = await readPeriodStats();
  check('a3.week.fourCounts', statText(weekOct) === '1/5/5/1', statText(weekOct));
  const weekOctRange = (await textOf('[data-period-range]')) ?? '';
  check(
    'a3.week.range',
    weekOctRange.includes('2026-10-05') && weekOctRange.includes('2026-10-11'),
    weekOctRange
  );
  const weekOctItems = await readPeriodItems();
  check(
    'a3.week.itemCompleted',
    weekOctItems.length === 1 &&
      weekOctItems[0].workItemId === ITEM.week &&
      weekOctItems[0].completed === 'true'
  );
  await screenshot('m4-first-week-oct.png');

  await click('[data-report-tab="month"]');
  await setMonthAnchor('2026-10', '2026年10月', 1, 'A3 月报 10 月加载');
  const monthOct = await readPeriodStats();
  check('a3.month.fourCounts', statText(monthOct) === '1/5/5/1', statText(monthOct));

  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-11-27', '2026-11-23 ~ 2026-11-29', 1, 'A3 跨周第一周加载');
  const weekBefore = await readPeriodStats();
  check('a3.boundary.weekBefore', statText(weekBefore) === '1/1/1/0', statText(weekBefore));

  await setWeekAnchor('2026-11-30', '2026-11-30 ~ 2026-12-06', 4, 'A3 跨周第二周加载');
  const weekAfter = await readPeriodStats();
  check('a3.boundary.weekAfter', statText(weekAfter) === '4/5/3/0', statText(weekAfter));
  const weekAfterItems = await readPeriodItems();
  check(
    'a3.boundary.weekSplit',
    weekAfterItems.some((item) => item.workItemId === ITEM.weekBoundary) &&
      weekAfterItems.some((item) => item.workItemId === ITEM.monthBoundary),
    JSON.stringify(weekAfterItems.map((item) => item.workItemId))
  );

  await click('[data-report-tab="month"]');
  await setMonthAnchor('2026-11', '2026年11月', 4, 'A3 月报 11 月加载');
  const monthNov = await readPeriodStats();
  check('a3.boundary.monthNov', statText(monthNov) === '4/5/5/2', statText(monthNov));

  await setMonthAnchor('2026-12', '2026年12月', 9, 'A3 月报 12 月加载');
  const monthDec = await readPeriodStats();
  check('a3.boundary.monthDec', statText(monthDec) === '9/8/4/2', statText(monthDec));
  await screenshot('m4-first-month-dec.png');

  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-11-16', '2026-11-16 ~ 2026-11-22', 2, 'A3 同名事项周加载');
  const sameWeek = await readPeriodStats();
  const sameItems = await readPeriodItems();
  check('a3.sameTitle.counts', statText(sameWeek) === '2/2/2/2', statText(sameWeek));
  check(
    'a3.sameTitle.distinctIds',
    sameItems.length === 2 &&
      new Set(sameItems.map((item) => item.workItemId)).size === 2 &&
      sameItems.every((item) => item.title === '同名虚构工作' && item.completed === 'true'),
    JSON.stringify(sameItems.map((item) => [item.workItemId, item.title]))
  );
  check('a5.flow.week', true, '日报 → 周报');
  check('a5.flow.month', true, '周报 → 月报');

  // P2-02：恢复前旧计划计入首次补齐的历史周报。
  await setWeekAnchor('2026-09-16', '2026-09-14 ~ 2026-09-20', 2, 'P2-02 恢复前计划周加载');
  const restoredWeek = await readPeriodStats();
  check('p2-02.week', statText(restoredWeek) === '2/2/0/1', statText(restoredWeek));

  // P2-03：M1 直接确认完成、没有复盘结果的完成事件也计入最终完成数量。
  await setWeekAnchor('2026-09-23', '2026-09-21 ~ 2026-09-27', 2, 'P2-03 M1 完成周加载');
  const m1Week = await readPeriodStats();
  check('p2-03.m1Week', statText(m1Week) === '2/2/0/1', statText(m1Week));
  const m1Items = await readPeriodItems();
  check(
    'p2-03.m1ItemCompleted',
    m1Items.some((item) => item.workItemId === ITEM.m1Completed && item.completed === 'true'),
    JSON.stringify(m1Items.map((item) => [item.workItemId, item.completed]))
  );
  // 周报每日摘要与日报同一完成口径：09-22 当天完成 1、未确认 0。
  const m1DayText = await readPeriodDayCounts('2026-09-22');
  check(
    'p2-03.m1DaySummary',
    m1DayText !== null &&
      m1DayText.includes('计划 1') &&
      m1DayText.includes('完成 1') &&
      m1DayText.includes('未确认 0'),
    m1DayText ?? 'missing'
  );

  // P2-03 日报：M1 直接完成、没有复盘结果时显示已完成而不是未确认。
  await click('[data-report-tab="daily"]');
  await setReportDate('2026-09-22', '9月22日 星期二', 1, 'not_started', 'P2-03 M1 完成日报加载');
  const m1DailyCounts = await readDailyCounts();
  const m1DailyItems = await readDailyItems();
  check(
    'p2-03.m1Daily',
    m1DailyCounts.planned === 1 &&
      m1DailyCounts.completed === 1 &&
      m1DailyCounts.unconfirmed === 0 &&
      (await attr('[data-report-review]', 'data-report-review')) === 'not_started' &&
      m1DailyItems.some(
        (item) =>
          item.workItemId === ITEM.m1Completed &&
          item.lifecycleCompleted === 'true' &&
          item.text.includes('已完成')
      ),
    JSON.stringify({ counts: m1DailyCounts, items: m1DailyItems })
  );
  await screenshot('m4-first-daily-m1-completion.png');

  // 保存下阶段对比指纹：日报条目、10 月周/月、11 月与 12 月月报。
  await click('[data-report-tab="month"]');
  await setMonthAnchor('2026-11', '2026年11月', 4, 'A3 指纹 11 月加载');
  const fingerprintNov = await readPeriodStats();
  await setMonthAnchor('2026-12', '2026年12月', 9, 'A3 指纹 12 月加载');
  const fingerprintDec = await readPeriodStats();
  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-10-07', '2026-10-05 ~ 2026-10-11', 1, 'A3 指纹 10 月周加载');
  const fingerprintWeekOct = await readPeriodStats();
  const fingerprintWeekOctItems = await readPeriodItems();
  await click('[data-report-tab="month"]');
  await setMonthAnchor('2026-10', '2026年10月', 1, 'A3 指纹 10 月月报加载');
  const fingerprintMonthOct = await readPeriodStats();

  await click('[data-report-tab="daily"]');
  await setReportDate('2026-12-08', '12月8日 星期二', 3, 'completed', 'A2 指纹日报加载');
  recordFingerprint('daily', {
    workDate: '2026-12-08',
    reviewStatus: await attr('[data-report-review]', 'data-report-review'),
    counts: await readDailyCounts(),
    items: await readDailyItems()
  });
  recordFingerprint('weekOct', {
    stats: fingerprintWeekOct,
    items: fingerprintWeekOctItems
  });
  recordFingerprint('monthOct', fingerprintMonthOct);
  recordFingerprint('monthNov', fingerprintNov);
  recordFingerprint('monthDec', fingerprintDec);

  const fingerprintPath = path.join(evidenceDir, 'm4-fingerprint.json');
  assertUnderTestRoot(fingerprintPath);
  writeEvidenceJson(fingerprintPath, { stage: 'first', fingerprint });
  console.log(`INSPECT_M4_FINGERPRINT=${fingerprintPath}`);
}

async function stageRefresh() {
  // P1：先生成待复盘日报快照，完成复盘后不打开该日报，直接查周报和历史。
  await openPage('工作总览');
  if (!(await waitFor(`document.querySelector('[data-review-panel]') !== null`, '复盘面板加载'))) {
    return writeResult();
  }
  check(
    'p1.reviewPanel',
    (await textOf('[data-review-panel]'))?.includes('9月23日') === true,
    (await textOf('[data-review-panel]')) ?? ''
  );
  if (!(await click('[data-action="start-review"]'))) {
    check('p1.startReview', false, '未找到开始复盘按钮');
    return writeResult();
  }
  if (
    !(await waitFor(
      `document.querySelector('dialog[data-dialog="review"]') !== null`,
      '复盘对话框加载'
    ))
  ) {
    return writeResult();
  }
  if (
    !(await waitFor(
      `document.querySelector('[data-review-item-id]') !== null`,
      '复盘明细加载'
    ))
  ) {
    return writeResult();
  }
  check(
    'p1.reviewDate',
    (await textOf('.dialog-subtitle'))?.includes('9月23日') === true,
    (await textOf('.dialog-subtitle')) ?? ''
  );
  const confirmed = await evaluate(`(() => {
    const item = document.querySelector('[data-review-item-id]');
    const button = item?.querySelector('[data-result="completed"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('p1.confirmCompleted', confirmed);
  if (
    !(await waitFor(
      `document.querySelector('[data-review-item-id]')?.getAttribute('data-unconfirmed') === 'false'`,
      '复盘结果保存'
    ))
  ) {
    return writeResult();
  }
  if (
    !(await waitFor(
      `!document.querySelector('[data-action="complete-review"]')?.disabled`,
      '完成复盘按钮可用'
    ))
  ) {
    return writeResult();
  }
  if (!(await click('[data-action="complete-review"]'))) {
    check('p1.completeReview', false, '未找到完成复盘按钮');
    return writeResult();
  }
  if (
    !(await waitFor(
      `document.querySelector('dialog[data-dialog="review"]')?.open !== true`,
      '复盘对话框关闭'
    ))
  ) {
    return writeResult();
  }

  // 直接进入报告周报，不打开 2026-09-23 日报。
  await openPage('报告');
  if (!(await waitFor(`document.querySelector('[data-report-page]') !== null`, '报告页加载'))) {
    return writeResult();
  }
  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-09-23', '2026-09-21 ~ 2026-09-27', 2, 'P1 复盘刷新周加载');
  const week = await readPeriodStats();
  check('p1.week.refreshed', statText(week) === '2/2/1/2', statText(week));
  check(
    'p1.week.reviewStatus',
    await waitFor(
      `document.querySelector('[data-period-day="2026-09-23"]')?.getAttribute('data-review-status') === 'completed'`,
      'P1 周报复盘状态刷新'
    )
  );

  await openPage('历史记录');
  if (!(await waitFor(`document.querySelector('[data-history-page]') !== null`, '历史页加载'))) {
    return writeResult();
  }
  if (!(await selectHistoryFilters({
    item: ITEM.refresh,
    from: '2026-09-23',
    to: '2026-09-23'
  }, 'P1 历史刷新查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(1, 1, 'P1 历史刷新查询完成'))) {
    return writeResult();
  }
  const entries = await readHistoryEntries();
  check(
    'p1.history.refreshed',
    entries.length === 1 &&
      entries[0].workItemId === ITEM.refresh &&
      entries[0].result === 'completed' &&
      entries[0].text.includes('复盘已确认'),
    JSON.stringify(entries.map((entry) => [entry.workItemId, entry.result, entry.text]))
  );
  await screenshot('m4-refresh-review.png');
}

async function stageCleaned() {
  let expected = null;
  if (comparePath !== null) {
    if (!fs.existsSync(comparePath)) {
      failClosed(`compare fingerprint not found: ${comparePath}`);
    }
    expected = JSON.parse(fs.readFileSync(comparePath, 'utf8')).fingerprint ?? null;
    check('a4.fingerprint.available', expected !== null);
  }

  if (
    !(await waitFor(
      `document.querySelector('[data-workspace-page="overview"]') !== null`,
      '清理后工作总览加载'
    ))
  ) {
    return writeResult();
  }

  // A4：工作档案清理后，历史仍按原日期、原标题、稳定 ID 展示。
  await openPage('历史记录');
  await waitFor(`document.querySelector('[data-history-page]') !== null`, '清理后历史页加载');

  // P2-05：已清理事项仍出现在历史筛选项，并可稳定 ID 查询。
  const cleanedOptions = await evaluate(
    `Array.from(document.querySelectorAll('[data-history-filter="item"] option')).map((option) => ({
      value: option.value,
      text: (option.textContent ?? '').trim()
    }))`
  );
  check(
    'p2-05.cleanedOptions',
    cleanedOptions.some(
      (option) =>
        option.value === ITEM.dailyA &&
        option.text.includes('虚构日报完成事项') &&
        option.text.includes('档案已清理')
    ),
    JSON.stringify(cleanedOptions.filter((option) => option.value.startsWith('m4-item-')))
  );
  if (!(await selectHistoryFilters({
    item: ITEM.dailyA,
    from: '2026-12-08',
    to: '2026-12-08'
  }, 'P2-05 已清理事项按稳定 ID 查询'))) { return writeResult(); }
  if (!(await waitHistoryCounts(0, 1, 'P2-05 已清理事项按稳定 ID 查询完成'))) {
    return writeResult();
  }
  const cleanedEntries = await readHistoryEntries();
  check(
    'p2-05.cleanedEntry',
    cleanedEntries.length === 1 &&
      cleanedEntries[0].workItemId === ITEM.dailyA &&
      cleanedEntries[0].title === '虚构日报完成事项' &&
      cleanedEntries[0].result === 'completed',
    JSON.stringify(cleanedEntries.map((entry) => [entry.workItemId, entry.title, entry.result]))
  );

  if (!(await selectHistoryFilters({ from: '2026-12-08', to: '2026-12-08' }, 'A4 清理后按日期查询'))) {
    return writeResult();
  }
  if (!(await waitHistoryCounts(0, 4, 'A4 清理后按日期查询完成'))) {
    return writeResult();
  }
  const entries = await readHistoryEntries();
  const ids = new Set(entries.map((entry) => entry.workItemId));
  check(
    'a4.history.preserved',
    entries.length === 4 &&
      ids.has(ITEM.dailyA) &&
      ids.has(ITEM.dailyB) &&
      ids.has(ITEM.dailyC) &&
      ids.has(ITEM.unplanned) &&
      entries.some((entry) => entry.title === '虚构日报完成事项') &&
      entries.some((entry) => entry.title === '虚构计划外补录'),
    JSON.stringify(entries.map((entry) => [entry.workItemId, entry.title]))
  );
  await screenshot('m4-cleaned-history.png');

  // A2 重启一致性 + A4 日报仍可还原。
  await openPage('报告');
  await waitFor(`document.querySelector('[data-report-page]') !== null`, '清理后报告页加载');
  await setReportDate('2026-12-08', '12月8日 星期二', 3, 'completed', 'A4 清理后日报加载');
  const daily = {
    workDate: '2026-12-08',
    reviewStatus: await attr('[data-report-review]', 'data-report-review'),
    counts: await readDailyCounts(),
    items: await readDailyItems()
  };
  check(
    'a4.daily.preserved',
    daily.counts.planned === 3 &&
      daily.counts.completed === 2 &&
      daily.counts.progressed === 1 &&
      daily.counts.notExecuted === 1 &&
      daily.counts.unplanned === 1 &&
      daily.items.some((item) => item.workItemId === ITEM.dailyA && item.title === '虚构日报完成事项') &&
      daily.items.some((item) => item.text.includes('全部完成')),
    JSON.stringify(daily)
  );
  await screenshot('m4-cleaned-daily.png');

  if (expected !== null) {
    check(
      'a2.restart.dailyStable',
      JSON.stringify(daily.counts) === JSON.stringify(expected.daily.counts) &&
        JSON.stringify(daily.items.map((item) => [item.workItemId, item.title, item.result])) ===
          JSON.stringify(
            expected.daily.items.map((item) => [item.workItemId, item.title, item.result])
          ),
      JSON.stringify(daily.counts)
    );
  }

  await click('[data-report-tab="week"]');
  await setWeekAnchor('2026-10-07', '2026-10-05 ~ 2026-10-11', 1, 'A4 清理后 10 月周报加载');
  const weekOct = await readPeriodStats();
  const weekOctItems = await readPeriodItems();
  check(
    'a4.week.preserved',
    statText(weekOct) === '1/5/5/1' &&
      weekOctItems.length === 1 &&
      weekOctItems[0].workItemId === ITEM.week,
    statText(weekOct)
  );
  if (expected !== null) {
    check('a2.restart.weekStable', statText(weekOct) === statText(expected.weekOct.stats));
  }
  await screenshot('m4-cleaned-week.png');

  await click('[data-report-tab="month"]');
  await setMonthAnchor('2026-10', '2026年10月', 1, 'A4 清理后 10 月月报加载');
  const monthOct = await readPeriodStats();
  check('a4.monthOct.preserved', statText(monthOct) === '1/5/5/1', statText(monthOct));

  await setMonthAnchor('2026-11', '2026年11月', 4, 'A4 清理后 11 月月报加载');
  const monthNov = await readPeriodStats();
  check('a4.monthNov.preserved', statText(monthNov) === '4/5/5/2', statText(monthNov));

  await setMonthAnchor('2026-12', '2026年12月', 9, 'A4 清理后 12 月月报加载');
  const monthDec = await readPeriodStats();
  const monthDecItems = await readPeriodItems();
  check(
    'a4.monthDec.dedup',
    statText(monthDec) === '9/8/4/2' &&
      monthDecItems.some((item) => item.workItemId === ITEM.dailyA) &&
      monthDecItems.some((item) => item.workItemId === ITEM.unplanned),
    statText(monthDec)
  );
  if (expected !== null) {
    check(
      'a2.restart.monthsStable',
      statText(monthOct) === statText(expected.monthOct) &&
        statText(monthNov) === statText(expected.monthNov) &&
        statText(monthDec) === statText(expected.monthDec)
    );
  }
  await screenshot('m4-cleaned-month.png');
}

async function writeResult() {
  const total = checks.length;
  const passed = checks.filter((entry) => entry.pass).length;
  const payload = {
    stage,
    generatedAt: new Date().toISOString(),
    passed,
    total,
    failed: total - passed,
    skipped,
    checks
  };
  const target = path.join(evidenceDir, `m4-ui-${stage}.json`);
  assertUnderTestRoot(target);
  writeEvidenceJson(target, payload);
  console.log(`INSPECT_M4_RESULT stage=${stage} passed=${passed} total=${total}`);
  socket.close();
  process.exit(passed === total ? 0 : 1);
}

try {
  if (stage === 'first') {
    await stageFirst();
  } else if (stage === 'refresh') {
    await stageRefresh();
  } else if (stage === 'cleaned') {
    await stageCleaned();
  } else {
    failClosed(`unknown stage: ${stage}`);
  }
  await writeResult();
} catch (error) {
  console.error(`INSPECT_M4_FAIL ${error instanceof Error ? error.stack : String(error)}`);
  socket.close();
  process.exit(2);
}
