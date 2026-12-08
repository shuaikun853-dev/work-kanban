/**
 * M3 阶段联测 CDP 检查器（Debug WebView2）。
 *
 * 用法：
 *   node scripts/verify/inspect-m3-ui.mjs --port 9361 --stage first --evidence <dir> --clock <file>
 *
 * 阶段：
 * - first：总览复盘入口、启动提醒、到岗、5 分钟节奏、提醒文案隐私；09:07 结束等待睡眠恢复模拟。
 * - resume：睡眠恢复补发提醒、开始复盘、逐项保存两项、关闭窗口（由编排脚本核对隐藏）。
 * - tray-reminder：窗口隐藏后提醒重新显示窗口。
 * - restart：重启后启动补发、继续并完成复盘、提醒停止、设置页（上班时间/Toast/开机启动/工作日历）。
 * - cutoff：18:29 提醒、18:31 不再提醒。
 *
 * 只操作隔离 Debug 实例；证据写在 D:\WorkManager-test-data 下。
 */

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const TEST_ROOT = 'D:\\WorkManager-test-data';
const REMINDER_TEXT = '有一项上一工作日复盘待处理';
const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const GUARD_SCRIPT = path.join(SCRIPT_DIR, 'guard-t1-04-path.ps1');

const args = process.argv.slice(2);
function arg(name, fallback = '') {
  const index = args.indexOf(`--${name}`);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
}

const port = Number(arg('port', '9361'));
const stage = arg('stage', 'first');
const evidenceDir = path.resolve(arg('evidence', ''));
const clockFile = path.resolve(arg('clock', ''));
const dataRoot = path.resolve(arg('data-root', ''));
const database = path.resolve(arg('database', ''));
// M3 隔离布局固定为 <uat-root>\app\data；证据文件守卫需要 UAT 根目录。
const uatRoot = path.resolve(dataRoot, '..', '..');
const expectedDataRoot = path.join(uatRoot, 'app', 'data');
const expectedClockFile = path.join(uatRoot, 'clock.txt');
const REPO_ROOT = path.resolve(SCRIPT_DIR, '..', '..');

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
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, sanitizeValue(item)]));
  }
  return value;
}

function failClosed(message) {
  console.error(`INSPECT_M3_FAIL ${message}`);
  process.exit(2);
}

function normalizeWinPath(value) {
  return path.win32.resolve(value).toLowerCase();
}

function runGuard(kind, parameters) {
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
  runGuard('evidence-file', [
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
  runGuard('screenshot-file', ['-UatRoot', path.dirname(target), '-Path', target]);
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

function assertClockFileTarget() {
  if (normalizeWinPath(clockFile) !== normalizeWinPath(expectedClockFile)) {
    failClosed(`clock path is not this round's ${expectedClockFile}`);
  }
  let info;
  try {
    info = fs.lstatSync(clockFile);
  } catch {
    failClosed(`clock file is missing: ${clockFile}`);
  }
  if (!info.isFile() || info.isSymbolicLink()) {
    failClosed(`clock target is not a regular file: ${clockFile}`);
  }
  if (info.nlink !== 1) {
    failClosed(`clock target has ${info.nlink} hard links: ${clockFile}`);
  }
  let real;
  try {
    real = fs.realpathSync.native(clockFile);
  } catch {
    failClosed(`clock target cannot be resolved: ${clockFile}`);
  }
  if (normalizeWinPath(real) !== normalizeWinPath(expectedClockFile)) {
    failClosed(`clock target resolves outside this round: ${real}`);
  }
}

if (!evidenceDir) {
  failClosed('--evidence is required');
}
if (!dataRoot || !database) {
  failClosed('--data-root and --database are required to verify this round instance');
}
if (!clockFile) {
  failClosed('--clock is required');
}
assertUnderTestRoot(evidenceDir);
assertUnderTestRoot(uatRoot);
assertUnderTestRoot(dataRoot);
assertUnderTestRoot(database);
if (normalizeWinPath(dataRoot) !== normalizeWinPath(expectedDataRoot)) {
  failClosed(`--data-root must be this round's <uat-root>\\app\\data: ${dataRoot}`);
}
if (normalizeWinPath(clockFile) !== normalizeWinPath(expectedClockFile)) {
  failClosed(`clock path is not this round's <uat-root>\\clock.txt: ${clockFile}`);
}
if (!fs.existsSync(evidenceDir) || !fs.statSync(evidenceDir).isDirectory()) {
  failClosed('evidence directory must already exist');
}

runGuard('test-root', ['-Path', TEST_ROOT]);
runGuard('uat-root', ['-Path', uatRoot]);
assertClockFileTarget();
runGuard('evidence-dir', ['-DatabasePath', database, '-Path', evidenceDir]);


const checks = [];
const skipped = [];
let roundIdentityVerified = false;

function check(name, pass, detail = '') {
  checks.push({ name, pass: Boolean(pass), detail });
  console.log(`${pass ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`);
}

function skip(name, reason) {
  skipped.push({ name, reason });
  console.log(`SKIP ${name} - ${reason}`);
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
    await sleep(300);
  }
  check(label, false, `timeout after ${timeoutMs}ms`);
  return false;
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

function setClock(value) {
  if (!roundIdentityVerified) {
    failClosed('refuse to write clock before round instance identity is verified');
  }
  assertClockFileTarget();
  const before = fs.lstatSync(clockFile);
  const fd = fs.openSync(clockFile, 'r+');
  try {
    const opened = fs.fstatSync(fd);
    if (!opened.isFile() || opened.nlink !== 1 || opened.ino !== before.ino || opened.dev !== before.dev) {
      failClosed('clock target changed, gained a hard link, or was replaced before write');
    }
    if (normalizeWinPath(fs.realpathSync.native(clockFile)) !== normalizeWinPath(expectedClockFile)) {
      failClosed('clock target real path changed before write');
    }
    const bytes = Buffer.from(value, 'utf8');
    fs.ftruncateSync(fd, 0);
    fs.writeSync(fd, bytes, 0, bytes.length);
  } finally {
    fs.closeSync(fd);
  }
}

async function dismissReminder() {
  await evaluate(`(() => {
    const button = document.querySelector('[data-reminder-banner] .reminder-dismiss');
    if (button) { button.click(); return true; } return false;
  })()`);
  await sleep(300);
}

async function bannerVisible() {
  return evaluate(`document.querySelector('[data-reminder-banner]') !== null`);
}

async function ensureNoBanner(label) {
  const visible = await bannerVisible();
  check(label, !visible, visible ? '提醒横幅仍然可见' : '');
}

async function waitBanner(label, timeoutMs = 20_000) {
  return waitFor(
    `document.querySelector('[data-reminder-banner]') !== null`,
    label,
    timeoutMs
  );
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
  const target = path.join(evidenceDir, `m3-ui-${stage}.json`);
  assertUnderTestRoot(target);
  writeEvidenceJson(target, payload);
  console.log(`INSPECT_M3_RESULT stage=${stage} passed=${passed} total=${total}`);
  socket.close();
  process.exit(passed === total ? 0 : 1);
}

async function stageFirst() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  if (!(await waitFor(`document.querySelector('[data-review-panel]') !== null`, '复盘面板加载'))) {
    return writeResult();
  }
  const panelText = (await textOf('[data-review-panel]')) ?? '';
  check('总览显示上个工作日日期', panelText.includes('12月4日'), panelText.slice(0, 120));
  check('复盘面板显示待复盘', panelText.includes('待复盘'), '');

  if (!(await waitBanner('启动后补发提醒'))) {
    return writeResult();
  }
  const bannerText = (await textOf('[data-reminder-banner]')) ?? '';
  check('提醒使用通用文案', bannerText.includes(REMINDER_TEXT), bannerText);
  check(
    '提醒不含工作标题/项目/客户',
    !bannerText.includes('虚构') && !bannerText.includes('商品') && !bannerText.includes('客户'),
    bannerText
  );
  await screenshot('m3-overview-reminder.png');

  const arrivalClicked = await click('[data-action="record-arrival"]');
  check('点击我已到工位', arrivalClicked);
  if (arrivalClicked) {
    await waitFor(
      `document.querySelector('[data-attendance-actual]') !== null`,
      '到岗记录显示',
      10_000
    );
    const attendanceText = (await textOf('[data-attendance]')) ?? '';
    check('计划与实际到岗分别展示', /计划 \d{2}:\d{2}/.test(attendanceText) && /实际 \d{2}:\d{2}/.test(attendanceText), attendanceText);
  }

  await dismissReminder();
  await ensureNoBanner('关闭提醒横幅');

  setClock('2026-12-07T09:06:00+08:00');
  await waitBanner('每 5 分钟再次提醒', 20_000);
  await dismissReminder();
  await screenshot('m3-overview-cadence.png');
  setClock('2026-12-07T09:07:00+08:00');
  await writeResult();
}

async function stageResume() {
  if (!(await waitBanner('睡眠恢复补发一次提醒', 20_000))) {
    return writeResult();
  }
  const bannerText = (await textOf('[data-reminder-banner]')) ?? '';
  check('睡眠补发使用通用文案', bannerText.includes(REMINDER_TEXT), bannerText);
  await dismissReminder();

  const started = await click('[data-action="start-review"]');
  check('点击开始复盘', started);
  if (!started) {
    return writeResult();
  }
  if (!(await waitFor(`document.querySelector('[data-dialog="review"]')?.open === true`, '复盘对话框打开'))) {
    return writeResult();
  }
  const itemCount = await evaluate(
    `document.querySelectorAll('[data-review-item-id]').length`
  );
  check('读取上个工作日真实计划两项', itemCount === 2, `items=${itemCount}`);

  const firstId = await evaluate(
    `document.querySelector('[data-review-item-id]')?.getAttribute('data-review-item-id') ?? null`
  );
  const resultsClicked = await evaluate(`(() => {
    const first = document.querySelector('[data-review-item-id]');
    if (!first) return false;
    const button = first.querySelector('[data-result="progressed"]');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check('第一项选择有推进', resultsClicked);
  await sleep(800);
  const firstPressed = await evaluate(`(() => {
    const first = document.querySelector('[data-review-item-id]');
    return first?.querySelector('[data-result="progressed"]')?.getAttribute('aria-pressed') === 'true';
  })()`);
  check('第一项结果已保存并回显', firstPressed, `item=${firstId}`);
  await screenshot('m3-review-partial.png');

  const secondClicked = await evaluate(`(() => {
    const items = document.querySelectorAll('[data-review-item-id]');
    if (items.length < 2) return false;
    const button = items[1].querySelector('[data-result="completed"]');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check('第二项选择已完成', secondClicked);
  await waitFor(
    `(() => {
      const subtitle = document.querySelector('[data-dialog="review"] .dialog-subtitle')?.textContent ?? '';
      return /已确认\\s*2\\s*\\/\\s*2/.test(subtitle);
    })()`,
    '两项结果均已确认',
    10_000
  );

  // 补录计划外工作：验证“创建工作事项 + 归属实际日期 + 生成复盘条”。
  await click('[data-action="toggle-unplanned"]');
  if (
    await waitFor(
      `document.querySelector('[data-backfill-form]') !== null`,
      '补录表单展开',
      5_000
    )
  ) {
    await setInput('[data-field="unplanned-title"]', '虚构临时补录');
    await setInput('[data-field="unplanned-what-done"]', '整理了临时样品并回复客户');
    await setSelect('[data-field="unplanned-result"]', 'progressed');
    await click('[data-action="submit-unplanned"]');
    const backfilled = await waitFor(
      `document.querySelectorAll('[data-review-item-id]').length === 3`,
      '补录条目出现',
      10_000
    );
    check('补录计划外工作生成复盘条', backfilled, '');
  } else {
    check('补录计划外工作生成复盘条', false, '补录表单未展开');
  }

  const closed = await click('[data-action="cancel-dialog"]');
  check('关闭复盘对话框后保留进度', closed);
  await sleep(500);
  const badge = (await textOf('[data-review-badge]')) ?? '';
  check('总览显示继续复盘与已确认进度', badge.includes('继续复盘') && badge.includes('2 / 2'), badge);

  await click('[data-window-control="close"]');
  await sleep(300);
  await writeResult();
}

async function stageShortResume() {
  if (!(await waitBanner('短睡眠恢复补发一次提醒', 15_000))) {
    return writeResult();
  }
  const bannerText = (await textOf('[data-reminder-banner]')) ?? '';
  check('短睡眠补发使用通用文案', bannerText.includes(REMINDER_TEXT), bannerText);
  await dismissReminder();
  await ensureNoBanner('关闭短睡眠提醒横幅');
  await writeResult();
}

async function stageEmptyReview() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  if (!(await waitFor(`document.querySelector('[data-review-panel]') !== null`, '复盘面板加载'))) {
    return writeResult();
  }
  const panelText = (await textOf('[data-review-panel]')) ?? '';
  check('无计划时显示没有需要复盘的计划', panelText.includes('没有需要复盘的计划'), panelText.slice(0, 120));
  const emptyButton = await evaluate(
    `document.querySelector('[data-action="start-empty-review"]') !== null`
  );
  check('总览提供开始空复盘入口', emptyButton === true);
  const clicked = await click('[data-action="start-empty-review"]');
  check('点击开始空复盘', clicked);
  if (!clicked) {
    return writeResult();
  }
  if (!(await waitFor(`document.querySelector('[data-dialog="review"]')?.open === true`, '空复盘对话框打开'))) {
    return writeResult();
  }
  const itemCount = await evaluate(`document.querySelectorAll('[data-review-item-id]').length`);
  check('空复盘没有计划项', itemCount === 0, `items=${itemCount}`);
  const completeDisabled = await evaluate(
    `document.querySelector('[data-action="complete-review"]')?.disabled === true`
  );
  check('空复盘未补录前不能完成', completeDisabled === true);
  const noWorkDisabled = await evaluate(
    `document.querySelector('[data-action="no-work"]')?.disabled === true`
  );
  check('空复盘可以直接确认昨天没有工作', noWorkDisabled === false);

  await click('[data-action="no-work"]');
  const finished = await waitFor(
    `document.querySelector('[data-dialog="review"]')?.open !== true`,
    '空复盘确认无工作后关闭',
    10_000
  );
  check('空复盘可确认昨天没有工作', finished);
  await waitFor(
    `document.querySelector('[data-action="start-empty-review"]') === null`,
    '已完成的日期不再提供空复盘入口',
    10_000
  );
  const panelAfter = (await textOf('[data-review-panel]')) ?? '';
  check('已完成日期不重复创建空复盘', !panelAfter.includes('待复盘') && !panelAfter.includes('继续复盘'), panelAfter.slice(0, 120));
  await writeResult();
}

async function stageEmptyReviewRestart() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '重启后总览页'))) {
    return writeResult();
  }
  const emptyButton = await evaluate(
    `document.querySelector('[data-action="start-empty-review"]') !== null`
  );
  check('重启后已完成日期仍不提供空复盘入口', emptyButton === false);
  const panelText = (await textOf('[data-review-panel]')) ?? '';
  check('重启后没有活动复盘', !panelText.includes('待复盘') && !panelText.includes('继续复盘'), panelText.slice(0, 120));
  await writeResult();
}

async function setCalendarRestDay(dateText) {
  await clickByText('.nav-item', '设置');
  if (!(await waitFor(`document.querySelector('[data-field="work-start-time"]') !== null`, '设置页加载', 10_000))) {
    return false;
  }
  await click('[data-action="open-calendar"]');
  if (!(await waitFor(`document.querySelector('[data-calendar-page]') !== null`, '工作日历页加载', 10_000))) {
    return false;
  }
  if (!(await waitFor(`document.querySelector('[data-calendar-date="${dateText}"]') !== null`, '日历日期加载', 10_000))) {
    return false;
  }
  await click(`[data-calendar-date="${dateText}"]`);
  if (!(await waitFor(`document.querySelector('[data-calendar-editor]') !== null`, '日历编辑器加载', 5_000))) {
    return false;
  }
  await setSelect('[data-field="calendar-day-type"]', 'restday');
  await setInput('[data-field="calendar-note"]', '公司临时调整');
  await click('[data-action="set-override"]');
  return waitFor(
    `document.querySelector('[data-calendar-date="${dateText}"]')?.getAttribute('data-day-type') === 'restday'`,
    '保存休息日覆盖',
    10_000
  );
}

async function stageCalendarPartial() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  if (!(await waitFor(`document.querySelector('[data-action="start-review"]') !== null`, '复盘入口加载'))) {
    return writeResult();
  }
  await click('[data-action="start-review"]');
  if (!(await waitFor(`document.querySelector('[data-dialog="review"]')?.open === true`, '复盘对话框打开'))) {
    return writeResult();
  }
  const firstClicked = await evaluate(`(() => {
    const first = document.querySelector('[data-review-item-id]');
    const button = first?.querySelector('[data-result="progressed"]');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check('修改日历前先保存一项有推进', firstClicked);
  await waitFor(
    `document.querySelector('[data-review-item-id] [data-result="progressed"]')?.getAttribute('aria-pressed') === 'true'`,
    '第一项结果已保存',
    10_000
  );
  await click('[data-action="cancel-dialog"]');
  await sleep(400);
  const calendarChanged = await setCalendarRestDay('2026-12-04');
  check('把已有未完成复盘的日期改为休息日', calendarChanged);
  await clickByText('.nav-item', '工作总览');
  await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '返回工作总览', 10_000);
  await writeResult();
}

async function stageCalendarResume() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '重启后总览页'))) {
    return writeResult();
  }
  const panelText = (await textOf('[data-review-panel]')) ?? '';
  check('日历改为休息日后仍显示未完成复盘', panelText.includes('继续复盘'), panelText.slice(0, 140));
  await click('[data-action="start-review"]');
  if (!(await waitFor(`document.querySelector('[data-dialog="review"]')?.open === true`, '续接复盘对话框打开'))) {
    return writeResult();
  }
  const restored = await evaluate(`(() => {
    const first = document.querySelector('[data-review-item-id]');
    return first?.querySelector('[data-result="progressed"]')?.getAttribute('aria-pressed') === 'true';
  })()`);
  check('续接后保留已确认的有推进结果', restored === true);
  const secondClicked = await evaluate(`(() => {
    const items = document.querySelectorAll('[data-review-item-id]');
    if (items.length < 2) return false;
    const button = items[1].querySelector('[data-result="completed"]');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check('续接后保存第二项已完成', secondClicked);
  await waitFor(
    `document.querySelector('[data-action="complete-review"]')?.disabled === false`,
    '复盘可以完成',
    10_000
  );
  await click('[data-action="complete-review"]');
  const finished = await waitFor(
    `document.querySelector('[data-dialog="review"]')?.open !== true`,
    '复盘完成并关闭',
    10_000
  );
  check('改日历后仍能完成原复盘', finished);
  await writeResult();
}

async function stageTrayReminder() {
  if (!(await waitBanner('窗口隐藏后提醒重新显示', 20_000))) {
    return writeResult();
  }
  const bannerText = (await textOf('[data-reminder-banner]')) ?? '';
  check('隐藏窗口后的提醒仍是通用文案', bannerText.includes(REMINDER_TEXT), bannerText);
  const badge = (await textOf('[data-review-badge]')) ?? '';
  check('复盘进度未丢失', badge.includes('继续复盘') && badge.includes('2 / 2'), badge);
  await screenshot('m3-tray-reminder.png');
  await dismissReminder();
  await writeResult();
}

async function stageRestart() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '重启后总览页'))) {
    return writeResult();
  }
  if (!(await waitBanner('重启后启动补发提醒', 20_000))) {
    return writeResult();
  }
  await dismissReminder();
  const badge = (await textOf('[data-review-badge]')) ?? '';
  check('重启后复盘进度保留', badge.includes('继续复盘') && badge.includes('2 / 2'), badge);

  await click('[data-action="start-review"]');
  if (!(await waitFor(`document.querySelector('[data-dialog="review"]')?.open === true`, '继续复盘对话框打开'))) {
    return writeResult();
  }
  const selected = await evaluate(`(() => {
    const items = Array.from(document.querySelectorAll('[data-review-item-id]'));
    if (items.length !== 3) return { count: items.length };
    const progressed = items[0].querySelector('[data-result="progressed"]')?.getAttribute('aria-pressed');
    const completed = items[1].querySelector('[data-result="completed"]')?.getAttribute('aria-pressed');
    const backfilled = items[2].querySelector('[data-result="progressed"]')?.getAttribute('aria-pressed');
    return { count: 3, progressed, completed, backfilled };
  })()`);
  check(
    '重启后逐项结果回显',
    selected?.count === 3 &&
      selected?.progressed === 'true' &&
      selected?.completed === 'true' &&
      selected?.backfilled === 'true',
    JSON.stringify(selected)
  );

  const completedClicked = await click('[data-action="complete-review"]');
  check('完成复盘按钮可用', completedClicked);
  await waitFor(
    `document.querySelector('[data-dialog="review"]') === null || document.querySelector('[data-dialog="review"]')?.open === false`,
    '复盘完成后关闭对话框',
    10_000
  );
  await sleep(800);
  const panelText = (await textOf('[data-review-panel]')) ?? '';
  check('完成后不再有活动复盘', panelText.includes('没有需要复盘的计划'), panelText.slice(0, 120));
  await ensureNoBanner('完成后提醒停止');

  setClock('2026-12-07T09:21:00+08:00');
  await sleep(5000);
  await ensureNoBanner('5 分钟后仍未再次提醒');
  await screenshot('m3-review-completed.png');

  await stageSettings();
  await writeResult();
}

async function stageSettings() {
  const navClicked = await clickByText('.nav-item', '设置');
  check('进入设置页', navClicked);
  if (!(await waitFor(`document.querySelector('[data-field="work-start-time"]') !== null`, '设置页加载'))) {
    return;
  }
  await waitFor(
    `(document.querySelector('[data-field="work-start-time"]')?.value ?? '').length === 5`,
    '设置数据加载完成',
    10_000
  );
  const timeValue = await evaluate(
    `document.querySelector('[data-field="work-start-time"]')?.value ?? null`
  );
  check('上班时间读取为 09:00', timeValue === '09:00', String(timeValue));

  const settingsText = (await textOf('.settings-groups')) ?? '';
  check('Toast 默认关闭', settingsText.includes('状态：关闭（未创建任何快捷方式）'), '');
  check('Toast 关闭时展示快捷方式路径', settingsText.includes('WorkManager.Debug.lnk'), '');

  await waitFor(
    `document.querySelector('[data-action="enable-toast"]:not([disabled])') !== null`,
    '设置数据加载完成',
    10_000
  );
  const enableClicked = await click('[data-action="enable-toast"]');
  check('点击开启 Toast', enableClicked);
  if (enableClicked) {
    if (
      await waitFor(
        `document.querySelector('[data-toast-disclosure]') !== null`,
        '显示快捷方式路径与用途',
        10_000
      )
    ) {
      const disclosure = (await textOf('[data-toast-disclosure]')) ?? '';
      check(
        '开启前说明路径与用途',
        disclosure.includes('WorkManager.Debug.lnk') && disclosure.includes('用途：'),
        disclosure.slice(0, 160)
      );
      await screenshot('m3-toast-disclosure.png');
      await click('[data-action="cancel-toast"]');
      await waitFor(
        `document.querySelector('[data-toast-disclosure]') === null`,
        '取消 Toast 开启'
      );
    }
  }

  if (await click('[data-action="enable-toast"]')) {
    await waitFor(`document.querySelector('[data-toast-disclosure]') !== null`, '再次显示确认', 5_000);
    await click('[data-action="confirm-toast"]');
    const enabled = await waitFor(
      `(document.querySelector('.settings-groups')?.textContent ?? '').includes('状态：已开启')`,
      'Toast 已开启',
      25_000
    );
    if (enabled) {
      await screenshot('m3-toast-enabled.png');
    }
  }

  const autostartBefore = await evaluate(
    `document.querySelector('[data-field="autostart"]')?.checked ?? null`
  );
  check('开机启动默认关闭', autostartBefore === false, String(autostartBefore));
  if (autostartBefore === false) {
    await click('[data-field="autostart"]');
    await waitFor(
      `document.querySelector('[data-field="autostart"]')?.checked === true`,
      '开启开机启动',
      10_000
    );
    await sleep(500);
  }

  const calendarClicked = await click('[data-action="open-calendar"]');
  check('打开工作日历页', calendarClicked);
  if (calendarClicked) {
    if (
      await waitFor(
        `document.querySelector('[data-calendar-page]') !== null`,
        '工作日历页加载',
        10_000
      )
    ) {
      await waitFor(
        `document.querySelectorAll('[data-calendar-date]').length > 0`,
        '日历日期渲染',
        10_000
      );
      const dayCount = await evaluate(
        `document.querySelectorAll('[data-calendar-date]').length`
      );
      check('2026 年 12 月显示 31 天', dayCount === 31, `days=${dayCount}`);
      await waitFor(
        `document.querySelector('[data-calendar-date="2026-12-04"]') !== null`,
        '日历日期加载完成',
        10_000
      );
      const defaultSource = await evaluate(
        `document.querySelector('[data-calendar-date="2026-12-04"]')?.getAttribute('data-source') ?? null`
      );
      check('普通工作日来源为默认推断', defaultSource === 'default', String(defaultSource));

      await click('[data-calendar-date="2026-12-05"]');
      if (
        await waitFor(
          `document.querySelector('[data-calendar-editor]') !== null`,
          '选中日期编辑器',
          5_000
        )
      ) {
        await setSelect('[data-field="calendar-day-type"]', 'workday');
        await setInput('[data-field="calendar-note"]', '公司临时加班');
        await click('[data-action="set-override"]');
        const manual = await waitFor(
          `document.querySelector('[data-calendar-date="2026-12-05"]')?.getAttribute('data-source') === 'manual'`,
          '保存手动覆盖',
          10_000
        );
        if (manual) {
          const dayType = await evaluate(
            `document.querySelector('[data-calendar-date="2026-12-05"]')?.getAttribute('data-day-type') ?? null`
          );
          check('手动把周末覆盖为工作日', dayType === 'workday', String(dayType));
          await screenshot('m3-calendar-manual.png');
        }
      }
      await clickByText('.nav-item', '工作总览');
      await waitFor(
        `document.querySelector('[data-workspace-page="overview"]') !== null`,
        '返回工作总览',
        10_000
      );
    }
  }
}

async function stageSettingsCleanup() {
  const navClicked = await clickByText('.nav-item', '设置');
  check('进入设置页清理', navClicked);
  if (!(await waitFor(`document.querySelector('[data-field="work-start-time"]') !== null`, '设置页加载'))) {
    return writeResult();
  }
  const settingsText = (await textOf('.settings-groups')) ?? '';
  check('清理前 Toast 为已开启', settingsText.includes('状态：已开启'), '');
  if (settingsText.includes('状态：已开启')) {
    await click('[data-action="disable-toast"]');
    await waitFor(
      `(document.querySelector('.settings-groups')?.textContent ?? '').includes('状态：关闭（未创建任何快捷方式）')`,
      '关闭并清理 Toast',
      15_000
    );
  }

  const autostartChecked = await evaluate(
    `document.querySelector('[data-field="autostart"]')?.checked ?? null`
  );
  check('清理前开机启动为开启', autostartChecked === true, String(autostartChecked));
  if (autostartChecked === true) {
    await click('[data-field="autostart"]');
    await waitFor(
      `document.querySelector('[data-field="autostart"]')?.checked === false`,
      '关闭开机启动',
      10_000
    );
    await sleep(500);
  }

  await click('[data-action="open-calendar"]');
  if (
    await waitFor(
      `document.querySelector('[data-calendar-page]') !== null`,
      '清理工作日历覆盖',
      10_000
    )
  ) {
    await waitFor(
      `document.querySelector('[data-calendar-date="2026-12-05"]') !== null`,
      '日历日期加载完成',
      10_000
    );
    const manualBefore = await evaluate(
      `document.querySelector('[data-calendar-date="2026-12-05"]')?.getAttribute('data-source') ?? null`
    );
    check('清理前手动覆盖存在', manualBefore === 'manual', String(manualBefore));
    await click('[data-calendar-date="2026-12-05"]');
    if (await waitFor(`document.querySelector('[data-calendar-editor]') !== null`, '选中 12-05', 5_000)) {
      await click('[data-action="clear-override"]');
      await waitFor(
        `document.querySelector('[data-calendar-date="2026-12-05"]')?.getAttribute('data-source') === 'default'`,
        '恢复默认成功',
        10_000
      );
    }
    await clickByText('.nav-item', '工作总览');
    await waitFor(
      `document.querySelector('[data-workspace-page="overview"]') !== null`,
      '返回工作总览',
      10_000
    );
  }
  await writeResult();
}

async function stageCutoff() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  if (!(await waitBanner('18:29 仍在提醒时段内', 20_000))) {
    return writeResult();
  }
  await dismissReminder();
  await screenshot('m3-cutoff-1829.png');
  setClock('2026-12-07T18:31:00+08:00');
  await sleep(6000);
  await ensureNoBanner('18:30 后不再提醒');
  const badge = (await textOf('[data-review-badge]')) ?? '';
  check('18:30 后复盘仍保留待处理', badge.includes('待复盘') || badge.includes('继续复盘'), badge);

  await click('[data-action="start-review"]');
  if (
    await waitFor(
      `document.querySelector('[data-dialog="review"]')?.open === true`,
      '18:30 后开始复盘',
      10_000
    )
  ) {
    await click('[data-action="no-work"]');
    const noWorkDone = await waitFor(
      `document.querySelector('[data-dialog="review"]')?.open !== true`,
      '昨天没有工作完成复盘',
      10_000
    );
    check('昨天没有工作可完成复盘', noWorkDone, '');
    await screenshot('m3-no-work-completed.png');
  } else {
    check('昨天没有工作可完成复盘', false, '复盘对话框未打开');
  }
  await writeResult();
}

async function stageToastSmoke() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  await clickByText('.nav-item', '设置');
  if (!(await waitFor(`document.querySelector('[data-field="work-start-time"]') !== null`, '设置页加载'))) {
    return writeResult();
  }
  await waitFor(
    `document.querySelector('[data-action="enable-toast"]:not([disabled])') !== null`,
    '设置数据加载完成',
    10_000
  );
  await click('[data-action="enable-toast"]');
  await waitFor(`document.querySelector('[data-toast-disclosure]') !== null`, '显示 Toast 披露', 5_000);
  await click('[data-action="confirm-toast"]');
  const enabled = await waitFor(
    `(document.querySelector('.settings-groups')?.textContent ?? '').includes('状态：已开启')`,
    'Toast 已开启',
    40_000
  );
  check('Toast 开启流程返回', enabled, '');
  const responsive = await evaluate('1 + 1 === 2');
  check('开启 Toast 后界面仍响应', responsive === true, String(responsive));
  if (enabled) {
    await screenshot('m3-toast-smoke-enabled.png');
    const disabled = await click('[data-action="disable-toast"]');
    check('点击关闭 Toast', disabled);
    await waitFor(
      `(document.querySelector('.settings-groups')?.textContent ?? '').includes('状态：关闭（未创建任何快捷方式）')`,
      'Toast 已关闭',
      15_000
    );
  }
  await writeResult();
}

async function invokeCommand(command, args) {
  return evaluate(`(async () => {
    try {
      const value = await window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)});
      return { ok: true, value };
    } catch (error) {
      return { ok: false, error: typeof error === 'string' ? error : JSON.stringify(error) };
    }
  })()`);
}

async function readSettings() {
  return invokeCommand('get_app_settings', {});
}

async function stageToastEnable() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  const result = await invokeCommand('set_toast_enabled', { input: { enabled: true } });
  check('安装 A 开启 Toast 并创建归属快捷方式', result.ok === true, String(result.error ?? ''));
  await writeResult();
}

async function stageToastDisable() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  const result = await invokeCommand('set_toast_enabled', { input: { enabled: false } });
  check('安装 A 关闭 Toast 并删除归属快捷方式', result.ok === true, String(result.error ?? ''));
  await writeResult();
}

async function stageToastConflict() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  const result = await invokeCommand('set_toast_enabled', { input: { enabled: true } });
  check(
    '同通道其他安装的快捷方式被拒绝替换',
    result.ok === false && /保留原文件|不是当前 WorkManager 安装/.test(result.error ?? ''),
    String(result.error ?? '').slice(0, 240)
  );
  const settings = await readSettings();
  check(
    '拒绝后本安装 Toast 设置保持关闭',
    settings.ok === true && settings.value?.toastEnabled === false,
    JSON.stringify(settings.value ?? settings.error)
  );
  await writeResult();
}

async function stageToastTimeout() {
  if (!(await waitFor(`document.querySelector('[data-workspace-page="overview"]') !== null`, '总览页加载'))) {
    return writeResult();
  }
  const result = await invokeCommand('set_toast_enabled', { input: { enabled: true } });
  check(
    '界面收到快捷方式超时失败',
    result.ok === false && /超时/.test(result.error ?? ''),
    String(result.error ?? '').slice(0, 240)
  );
  // 等后台任务原本的延迟结束，确认它没有在失败返回后发布快捷方式。
  await sleep(4_000);
  const settings = await readSettings();
  check(
    '超时后本安装 Toast 设置保持关闭',
    settings.ok === true && settings.value?.toastEnabled === false,
    JSON.stringify(settings.value ?? settings.error)
  );
  const shortcutPath = settings.ok === true ? settings.value?.toastShortcutPath ?? '' : '';
  check(
    '超时后后台任务未发布快捷方式',
    shortcutPath !== '' && !fs.existsSync(shortcutPath),
    String(shortcutPath)
  );
  await writeResult();
}

async function assertRoundIdentity() {
  const deadline = Date.now() + 45_000;
  let lastDetail = 'no attempt';
  while (Date.now() < deadline) {
    try {
      const page = await evaluate(`(() => ({
        href: String(location.href),
        hasShell: document.querySelector('.app-shell') !== null,
        hasInternals:
          typeof window.__TAURI_INTERNALS__ === 'object' &&
          window.__TAURI_INTERNALS__ !== null &&
          typeof window.__TAURI_INTERNALS__.invoke === 'function'
      }))()`);
      if (page && page.hasShell === true && page.hasInternals === true) {
        const healthResult = await evaluate(`(async () => {
          try {
            const value = await window.__TAURI_INTERNALS__.invoke('get_database_health');
            return { ok: true, value };
          } catch (error) {
            return { ok: false, error: String(error) };
          }
        })()`);
        if (healthResult && healthResult.ok === true && typeof healthResult.value === 'object') {
          const health = healthResult.value;
          if (health.runtimeMode !== 'debug-test') {
            failClosed(`runtimeMode=${JSON.stringify(health.runtimeMode)} 不是 debug-test`);
          }
          if (
            typeof health.dataRoot !== 'string' ||
            normalizeWinPath(health.dataRoot) !== normalizeWinPath(dataRoot) ||
            typeof health.databasePath !== 'string' ||
            normalizeWinPath(health.databasePath) !== normalizeWinPath(database)
          ) {
            failClosed(
              `实例身份不匹配：dataRoot=${JSON.stringify(
                health.dataRoot
              )} databasePath=${JSON.stringify(health.databasePath)}`
            );
          }
          console.log(
            `IDENTITY_VERIFIED=true dataRoot=${health.dataRoot} databasePath=${health.databasePath}`
          );
          roundIdentityVerified = true;
          return;
        }
        lastDetail = JSON.stringify(healthResult);
      } else {
        lastDetail = JSON.stringify(page);
      }
    } catch (error) {
      lastDetail = String(error);
    }
    await sleep(300);
  }
  failClosed(`无法确认本轮 Debug 实例身份：${lastDetail}`);
}

async function ensureAppEntry() {
  let href = '';
  try {
    href = String(await evaluate('location.href'));
  } catch {
    href = '';
  }
  if (!/^https?:\/\/(tauri\.localhost|localhost)(:|\/|$)/.test(href)) {
    await send('Page.navigate', { url: 'http://tauri.localhost/' }, 15_000);
    await sleep(1500);
  }
}

await ensureAppEntry();
await assertRoundIdentity();

try {
  if (stage === 'first') {
    await stageFirst();
  } else if (stage === 'resume') {
    await stageResume();
  } else if (stage === 'empty-review') {
    await stageEmptyReview();
  } else if (stage === 'empty-review-restart') {
    await stageEmptyReviewRestart();
  } else if (stage === 'calendar-partial') {
    await stageCalendarPartial();
  } else if (stage === 'calendar-resume') {
    await stageCalendarResume();
  } else if (stage === 'short-resume') {
    await stageShortResume();
  } else if (stage === 'tray-reminder') {
    await stageTrayReminder();
  } else if (stage === 'restart') {
    await stageRestart();
  } else if (stage === 'settings-cleanup') {
    await stageSettingsCleanup();
  } else if (stage === 'toast-smoke') {
    await stageToastSmoke();
  } else if (stage === 'toast-enable') {
    await stageToastEnable();
  } else if (stage === 'toast-disable') {
    await stageToastDisable();
  } else if (stage === 'toast-conflict') {
    await stageToastConflict();
  } else if (stage === 'toast-timeout') {
    await stageToastTimeout();
  } else if (stage === 'cutoff') {
    await stageCutoff();
  } else {
    failClosed(`unknown stage: ${stage}`);
  }
} catch (error) {
  console.error(`INSPECT_M3_FAIL ${error.stack ?? error}`);
  try {
    await screenshot('m3-failure.png');
  } catch {
    // 截图失败不掩盖原始错误。
  }
  check(`stage ${stage} 未抛出异常`, false, String(error));
  await writeResult();
}
