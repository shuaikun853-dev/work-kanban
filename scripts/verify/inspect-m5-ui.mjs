/**
 * M5 数据清理 / 备份恢复 / 附件路径 CDP 检查器（Debug WebView2）。
 *
 * 用法：
 *   node scripts/verify/inspect-m5-ui.mjs --port 9361 --stage first --evidence <dir> \
 *       --data-root <dir> --database <path> --facts <m5-seed-facts.json>
 *   stage ∈ first | restart | rollback | rollback-retry
 *
 * 运行前已由 verify-m5-ui.ps1 通过种子脚本创建 schema 13 数据库并启动应用；应用启动时
 * 由真实 migration 引擎升级到 schema 15（attachments 表与执行事件独立保留）。
 *
 * 探索结论（以实际页面为准，写入脚本以免后来者重复探索）：
 * - 一级导航没有「待安排」；入口在侧边栏「今日工作」→ 页面内视图切换
 *   `[data-today-view="pending"]`（今日工作 / 待安排两个按钮）。
 * - 待安排状态筛选按钮是 `[data-pending-view="<status>"]`（如 in_progress），
 *   行是 `[data-edit-work-item="<id>"]`，行内「查看 / 编辑」按钮 aria-label 为
 *   `查看或编辑 <标题>`；「新增工作」按钮在 `[data-workspace-page="pending"]` 工具栏。
 * - 附件区没有常驻的「重读附件」按钮：路径失效后先点「打开」触发
 *   `[data-attachment-error]`（稳定错误码 attachment-file-missing），错误块内的
 *   「重读附件」才会重新读取列表并显示 `data-attachment-missing="true"` 与失效徽标。
 *   因此 A1 的真实操作顺序是：打开失败 → 重读附件 → 重新选择；这比伪造重读按钮更可靠。
 * - 设置页数据维护区在多个设置分组之后，点击按钮前必须 `scrollIntoView` 再用
 *   `HTMLElement.click()`，不做坐标点击。
 * - 历史/报告选择器沿用 M4：`[data-history-filter=...]`、`[data-report-tab=...]`、
 *   `[data-report-date]`、`[data-report-anchor]`、`[data-period-stat=...]` 等。
 *
 * 安全：只操作隔离 Debug 实例；证据/截图/文件删除写前全部经原生路径守卫；证据脱敏。
 */

import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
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
const factsPath = path.resolve(arg('facts', ''));
const uatRoot = path.resolve(dataRoot, '..', '..');
const expectedDataRoot = path.join(uatRoot, 'app', 'data');
const filesDir = path.join(uatRoot, 'files');
const backupsDir = path.join(dataRoot, 'backups');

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
  console.error(`INSPECT_M5_FAIL ${message}`);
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
    failClosed(`path outside test root: ${resolved}`);
  }
  return resolved;
}

if (!evidenceDir) {
  failClosed('--evidence is required');
}
if (!dataRoot || !database) {
  failClosed('--data-root and --database are required');
}
if (!factsPath) {
  failClosed('--facts is required');
}
assertUnderTestRoot(evidenceDir);
assertUnderTestRoot(uatRoot);
assertUnderTestRoot(dataRoot);
assertUnderTestRoot(database);
assertUnderTestRoot(factsPath);
if (path.win32.resolve(dataRoot).toLowerCase() !== path.win32.resolve(expectedDataRoot).toLowerCase()) {
  failClosed(`--data-root must be this round's <uat-root>\\app\\data: ${dataRoot}`);
}
if (!fs.existsSync(evidenceDir) || !fs.statSync(evidenceDir).isDirectory()) {
  failClosed('evidence directory must already exist');
}
if (!fs.existsSync(factsPath)) {
  failClosed('facts file must already exist');
}

evaluateGuard('test-root', ['-Path', TEST_ROOT]);
evaluateGuard('uat-root', ['-Path', uatRoot]);
evaluateGuard('evidence-dir', ['-DatabasePath', database, '-Path', evidenceDir]);

const facts = JSON.parse(fs.readFileSync(factsPath, 'utf8').replace(/^\uFEFF/, ''));
const IDS = {
  due: facts.dueItemId,
  fresh: facts.freshItemId,
  abandoned: facts.abandonedItemId,
  open: facts.openItemId,
  attach: facts.attachItemId,
  oldBackup: facts.oldBackupItemId
};
const TITLES = facts.titles;
const DATES = facts.dates;
const ATTACH_NAMES = facts.attachmentNames;
const ORIGINAL_PATH = path.join(filesDir, ATTACH_NAMES.original);
const REPLACEMENT_PATH = path.join(filesDir, ATTACH_NAMES.replacement);
const PICK_PATH_FILE = path.join(filesDir, 'pick-path.txt');
const DUE_TITLE = TITLES.due;
const CREATED_TITLE = TITLES.created;

const checks = [];
const unexpectedErrors = [];
const fingerprint = {};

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

/** 安装加载周期观察器：Button 的 loading 同时渲染 disabled 和 aria-busy。 */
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
      check(`${label}（等待按钮）`, false, '未找到按钮');
      return false;
    }
    await sleep(100);
  }
  check(`${label}（等待上一轮结束）`, false, `timeout after ${timeoutMs}ms`);
  return false;
}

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

/** 设置页分组在首屏下方：滚动到视口中央后用 DOM click，不做坐标点击。 */
async function clickScrolled(selector) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    if (!element) return false;
    element.scrollIntoView({ block: 'center' });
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

async function setInput(selector, value) {
  return evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    if (!element) return false;
    const prototype = element.tagName === 'TEXTAREA'
      ? HTMLTextAreaElement.prototype
      : (element.tagName === 'SELECT' ? HTMLSelectElement.prototype : HTMLInputElement.prototype);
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

function sha256File(target) {
  return createHash('sha256').update(fs.readFileSync(target)).digest('hex');
}

/** 捕获本轮不应出现的错误块；用于 A5 汇总。 */
async function noteUnexpectedErrors(label) {
  const found = await evaluate(`(() => {
    const selectors = [
      '[data-edit-error]',
      '[data-backup-error]',
      '[data-cleanup-error]',
      '[data-restore-error]',
      '[data-attachment-error]'
    ];
    const found = [];
    for (const selector of selectors) {
      const element = document.querySelector(selector);
      if (element) {
        found.push({ selector, text: (element.textContent ?? '').trim().slice(0, 200) });
      }
    }
    return found;
  })()`);
  for (const entry of found ?? []) {
    unexpectedErrors.push(`${label}:${entry.selector}:${sanitizeText(entry.text)}`);
  }
}

async function openPrimaryPage(label, marker, pageLabel) {
  const clicked = await clickByText('.nav-item', label);
  check(`导航.${label}`, clicked);
  await sleep(200);
  return waitFor(`document.querySelector(${JSON.stringify(marker)}) !== null`, pageLabel);
}

async function openPendingView() {
  const nav = await clickByText('.nav-item', '今日工作');
  if (!nav) {
    check('导航.今日工作', false, '未找到导航按钮');
    return false;
  }
  if (!(await waitFor(`document.querySelector('[data-today-view="pending"]') !== null`, '今日工作页加载'))) {
    return false;
  }
  const switched = await click('[data-today-view="pending"]');
  check('今日工作 → 待安排视图', switched);
  return waitFor(
    `document.querySelector('[data-workspace-page="pending"]') !== null`,
    '待安排视图加载'
  );
}

async function selectPendingStatus(status) {
  const selector = `[data-pending-view="${status}"]`;
  // 初次加载列表时状态按钮 disabled；此时点击会被 selectView 的 loading 守卫忽略。
  if (
    !(await waitFor(
      `(() => {
        const button = document.querySelector(${JSON.stringify(selector)});
        return button !== null && !button.disabled;
      })()`,
      `状态筛选 ${status} 可用`
    ))
  ) {
    return false;
  }
  const clicked = await click(selector);
  check(`待安排状态筛选.${status}`, clicked);
  if (!clicked) return false;
  return waitFor(
    `document.querySelector(${JSON.stringify(selector)})?.getAttribute('aria-pressed') === 'true'`,
    `状态筛选 ${status} 生效`
  );
}

async function readPendingRows() {
  return evaluate(`Array.from(document.querySelectorAll('[data-edit-work-item]')).map((row) => ({
    workItemId: row.getAttribute('data-edit-work-item'),
    title: row.querySelector('.work-item-title')?.textContent?.trim() ?? '',
    text: (row.textContent ?? '').trim()
  }))`);
}

async function openWorkItemRow(workItemId, label) {
  const clicked = await evaluate(`(() => {
    const row = document.querySelector('[data-edit-work-item="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const buttons = Array.from(row.querySelectorAll('.work-item-actions button'));
    const button = buttons.find((entry) =>
      (entry.getAttribute('aria-label') ?? '').startsWith('查看或编辑')
    );
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check(`${label}（点击查看/编辑）`, clicked);
  if (!clicked) return false;
  if (
    !(await waitFor(
      `(() => {
        const dialog = document.querySelector('dialog[data-edit-work-item-dialog]');
        return dialog !== null && dialog.open &&
          dialog.getAttribute('data-work-item-id') === ${JSON.stringify(workItemId)};
      })()`,
      `${label}（详情对话框）`
    ))
  ) {
    return false;
  }
  return waitFor(
    `!document.querySelector('[data-action="add-attachment"]')?.disabled`,
    `${label}（附件区加载）`
  );
}

async function closeWorkItemDialog(label) {
  const clicked = await evaluate(`(() => {
    const dialog = document.querySelector('dialog[data-edit-work-item-dialog]');
    if (!dialog) return false;
    const button = Array.from(dialog.querySelectorAll('.dialog-actions button'))
      .find((entry) => (entry.textContent ?? '').trim() === '关闭');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check(`${label}（关闭详情）`, clicked);
  if (!clicked) return false;
  return waitFor(
    `document.querySelector('dialog[data-edit-work-item-dialog]')?.open !== true`,
    `${label}（详情已关闭）`
  );
}

async function readAttachments() {
  return evaluate(`Array.from(document.querySelectorAll('[data-attachment-id]')).map((row) => ({
    id: row.getAttribute('data-attachment-id'),
    missing: row.getAttribute('data-attachment-missing'),
    name: row.querySelector('.attachment-name')?.textContent?.trim() ?? '',
    path: row.querySelector('.attachment-path')?.textContent?.trim() ?? '',
    badge: row.querySelector('[data-attachment-missing-badge]')?.textContent?.trim() ?? '',
    text: (row.textContent ?? '').trim()
  }))`);
}

async function waitAttachmentIdle(label) {
  return waitFor(
    `(() => {
      const button = document.querySelector('[data-action="open-attachment"]');
      return button !== null && !button.disabled;
    })()`,
    label
  );
}

async function clickAttachmentAction(action, label) {
  const clicked = await click(`[data-action="${action}"]`);
  check(`${label}（点击 ${action}）`, clicked);
  return clicked;
}

// ---------------------------------------------------------------------------
// 历史与报告读取（沿用 M4 选择器）
// ---------------------------------------------------------------------------

async function readHistoryEntries() {
  return evaluate(`Array.from(document.querySelectorAll('[data-history-entry]')).map((el) => ({
    workItemId: el.getAttribute('data-work-item-id'),
    result: el.getAttribute('data-result'),
    source: el.getAttribute('data-source'),
    title: el.querySelector('.entry-title')?.textContent?.trim() ?? '',
    text: (el.textContent ?? '').trim()
  }))`);
}

async function readHistoryEntriesCount() {
  return evaluate(`(() => {
    const el = document.querySelector('[data-history-summary]');
    return el ? Number(el.getAttribute('data-history-entries')) : null;
  })()`);
}

async function selectHistoryFilters(filters, label) {
  if (filters.item !== undefined) {
    if (
      !(await waitFor(
        `document.querySelector('[data-history-filter="item"] option[value="' + ${JSON.stringify(filters.item || '')} + '"]') !== null`,
        `${label}（事项选项加载）`
      ))
    ) {
      return false;
    }
    await setInput('[data-history-filter="item"]', filters.item);
  }
  if (filters.project !== undefined) await setInput('[data-history-filter="project"]', filters.project);
  if (filters.status !== undefined) await setInput('[data-history-filter="status"]', filters.status);
  if (filters.from !== undefined) await setInput('[data-history-filter="from"]', filters.from);
  if (filters.to !== undefined) await setInput('[data-history-filter="to"]', filters.to);
  if (!(await armLoadingWatch('[data-action="history-query"]', '__m5HistoryQuery', label))) {
    return false;
  }
  if (!(await click('[data-action="history-query"]'))) {
    check(`${label}（点击查询）`, false, '未找到查询按钮');
    return false;
  }
  return waitLoadingCycle('__m5HistoryQuery', label);
}

async function queryHistory(filters, label) {
  if (!(await openPrimaryPage('历史记录', '[data-history-page]', '历史页加载'))) {
    return false;
  }
  if (!(await waitFor(`document.querySelector('[data-history-summary]') !== null`, '历史页数据加载'))) {
    return false;
  }
  return selectHistoryFilters(filters, label);
}

async function waitHistoryEntriesCount(expected, label, timeoutMs = 20_000) {
  return waitFor(
    `(() => {
      const el = document.querySelector('[data-history-summary]');
      return el !== null && el.getAttribute('data-history-entries') === ${JSON.stringify(String(expected))};
    })()`,
    label,
    timeoutMs
  );
}

function readDailyCounts() {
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

function readPeriodStats() {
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

function readDailyItems() {
  return evaluate(`Array.from(document.querySelectorAll('[data-report-item]')).map((el) => ({
    workItemId: el.getAttribute('data-work-item-id'),
    result: el.getAttribute('data-result'),
    lifecycleCompleted: el.getAttribute('data-lifecycle-completed'),
    source: el.getAttribute('data-source'),
    title: el.querySelector('[data-report-item-title]')?.textContent?.trim() ?? ''
  }))`);
}

function readPeriodItems() {
  return evaluate(`Array.from(document.querySelectorAll('[data-period-item]')).map((el) => ({
    workItemId: el.getAttribute('data-work-item-id'),
    completed: el.getAttribute('data-completed'),
    title: el.querySelector('[data-period-item-title]')?.textContent?.trim() ?? ''
  }))`);
}

async function loadDailyReport(date, label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m5ReportLoad', label))) {
    return false;
  }
  await setInput('[data-report-date]', date);
  if (!(await waitLoadingCycle('__m5ReportLoad', label))) {
    return false;
  }
  return waitFor(
    `document.querySelector('[data-report-review]') !== null`,
    `${label}（复盘区加载）`
  );
}

async function loadWeekReport(anchor, expectedRange, label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m5ReportLoad', label))) {
    return false;
  }
  await setInput('[data-report-anchor]', anchor);
  if (!(await waitLoadingCycle('__m5ReportLoad', label))) {
    return false;
  }
  if (expectedRange) {
    await waitText('[data-period-range]', expectedRange, `${label}（范围）`);
  }
  return waitFor(`document.querySelector('[data-period-range]') !== null`, `${label}（期间数据）`);
}

async function loadMonthReport(month, expectedLabel, label) {
  if (!(await armLoadingWatch('[data-action="report-refresh"]', '__m5ReportLoad', label))) {
    return false;
  }
  await setInput('[data-report-anchor]', month);
  if (!(await waitLoadingCycle('__m5ReportLoad', label))) {
    return false;
  }
  if (expectedLabel) {
    await waitText('[data-period-label]', expectedLabel, `${label}（月份）`);
  }
  return waitFor(`document.querySelector('[data-period-label]') !== null`, `${label}（月报数据）`);
}

async function openReportsTab(tab, label) {
  if (!(await openPrimaryPage('报告', '[data-report-page]', '报告页加载'))) {
    return false;
  }
  await click(`[data-report-tab="${tab}"]`);
  return waitFor(
    `document.querySelector('[data-report-tab="${tab}"]')?.getAttribute('aria-selected') === 'true'`,
    `${label}（${tab} 标签）`
  );
}

// ---------------------------------------------------------------------------
// 阶段实现
// ---------------------------------------------------------------------------

async function stageFirst() {
  if (!(await waitForAppShell('工作总览加载'))) {
    return;
  }

  // -------------------------------------------------------------------------
  // A1：附件路径新增 → 打开 → 文件失效 → 打开错误 → 重读 → 重选。
  // -------------------------------------------------------------------------
  if (!(await openPendingView())) return;
  if (!(await selectPendingStatus('in_progress'))) return;
  if (!(await waitFor(
    `document.querySelector('[data-edit-work-item="${IDS.attach}"]') !== null`,
    'A1 进行中事项 ATTACH 出现'
  ))) return;
  const rows = await readPendingRows();
  check(
    'a1.pending.inProgressRow',
    rows.some((row) => row.workItemId === IDS.attach && row.title === TITLES.attach),
    JSON.stringify(rows.map((row) => [row.workItemId, row.title]))
  );
  if (!(await openWorkItemRow(IDS.attach, 'A1 打开 ATTACH 详情'))) return;

  if (!(await clickAttachmentAction('add-attachment', 'A1 添加附件'))) return;
  if (!(await waitFor(`document.querySelectorAll('[data-attachment-id]').length === 1`, 'A1 附件记录出现'))) return;
  await waitAttachmentIdle('A1 附件操作空闲');
  let attachments = await readAttachments();
  check(
    'a1.add.record',
    attachments.length === 1 &&
      attachments[0].name === ATTACH_NAMES.original &&
      attachments[0].missing === 'false' &&
      attachments[0].path.endsWith(ATTACH_NAMES.original),
    JSON.stringify(attachments.map((row) => [row.name, row.missing]))
  );
  const attachmentId = attachments[0]?.id ?? null;
  check('a1.add.attachmentId', typeof attachmentId === 'string' && attachmentId.length > 0);

  if (!(await clickAttachmentAction('open-attachment', 'A1 打开原始附件'))) return;
  await sleep(1_200);
  let openError = await textOf('[data-attachment-error]');
  check('a1.open.original.noError', openError === null, openError ?? '');
  await noteUnexpectedErrors('a1.open.original');

  // 测试自身删除隔离的原始文件；绝不触碰任何真实附件。
  evaluateGuard('uat-root', ['-Path', filesDir]);
  fs.unlinkSync(ORIGINAL_PATH);
  check('a1.original.deletedByTest', !fs.existsSync(ORIGINAL_PATH), ATTACH_NAMES.original);
  await sleep(300);

  if (!(await clickAttachmentAction('open-attachment', 'A1 打开失效附件'))) return;
  if (!(await waitFor(`document.querySelector('[data-attachment-error]') !== null`, 'A1 失效错误块出现'))) return;
  openError = await textOf('[data-attachment-error]');
  check('a1.open.missing.errorCode', (openError ?? '').includes('attachment-file-missing'), openError ?? '');

  // 错误块内的「重读附件」是真实控件；重读后列表显示路径失效徽标。
  const reloadClicked = await evaluate(`(() => {
    const button = document.querySelector('[data-attachment-error] button');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  check('a1.reload.clicked', reloadClicked);
  if (!(await waitFor(
    `(() => {
      const row = document.querySelector('[data-attachment-id="${attachmentId}"]');
      return row !== null && row.getAttribute('data-attachment-missing') === 'true';
    })()`,
    'A1 重读后显示路径失效'
  ))) return;
  attachments = await readAttachments();
  check(
    'a1.reload.missingBadge',
    attachments.length === 1 &&
      attachments[0].id === attachmentId &&
      attachments[0].name.includes(ATTACH_NAMES.original) &&
      (attachments[0].badge.includes('路径失效') || attachments[0].text.includes('路径失效')),
    JSON.stringify(attachments.map((row) => [row.name, row.missing, row.badge]))
  );

  // 更新接缝文件后点击「重新选择」：同一附件 ID，路径与展示名更新，missing=false。
  evaluateGuard('uat-root', ['-Path', filesDir]);
  fs.writeFileSync(PICK_PATH_FILE, REPLACEMENT_PATH, 'utf8');
  if (!(await clickAttachmentAction('relink-attachment', 'A1 重新选择附件'))) return;
  if (!(await waitFor(
    `(() => {
      const row = document.querySelector('[data-attachment-id="${attachmentId}"]');
      return row !== null &&
        row.getAttribute('data-attachment-missing') === 'false' &&
        (row.querySelector('.attachment-path')?.textContent ?? '').includes(${JSON.stringify(ATTACH_NAMES.replacement)});
    })()`,
    'A1 重新选择后路径更新'
  ))) return;
  attachments = await readAttachments();
  check(
    'a1.relink.sameIdUpdated',
    attachments.length === 1 &&
      attachments[0].id === attachmentId &&
      attachments[0].name === ATTACH_NAMES.replacement &&
      attachments[0].missing === 'false' &&
      attachments[0].path.endsWith(ATTACH_NAMES.replacement),
    JSON.stringify(attachments.map((row) => [row.id === attachmentId, row.name, row.missing]))
  );
  check(
    'a1.files.state',
    !fs.existsSync(ORIGINAL_PATH) &&
      fs.existsSync(REPLACEMENT_PATH) &&
      sha256File(REPLACEMENT_PATH) === facts.hashes.replacement,
    '原始文件已由测试删除；重选文件存在且哈希不变'
  );
  await screenshot('m5-first-attachment.png');
  await noteUnexpectedErrors('a1.afterRelink');
  if (!(await closeWorkItemDialog('A1'))) return;
  check('a5.flow.attachment', true, '附件 → 打开 → 失效 → 重读 → 重新选择');

  // -------------------------------------------------------------------------
  // A2：清理预览范围与计数。
  // -------------------------------------------------------------------------
  if (!(await openPrimaryPage('设置', '[data-maintenance-cleanup]', '设置页数据维护区加载'))) return;
  await waitFor(`document.querySelector('[data-backup-section]') !== null`, '设置页备份区加载');
  if (!(await clickScrolled('[data-action="preview-cleanup"]'))) {
    check('a2.preview.click', false, '未找到生成清理预览按钮');
    return;
  }
  if (!(await waitFor(`document.querySelector('[data-cleanup-preview-result]') !== null`, 'A2 清理预览出现'))) return;
  await noteUnexpectedErrors('a2.preview');
  const dueRows = await evaluate(`Array.from(document.querySelectorAll('[data-cleanup-due-id]')).map((el) => ({
    id: el.getAttribute('data-cleanup-due-id'),
    text: (el.textContent ?? '').replace(/\\s+/g, ' ').trim()
  }))`);
  const dueIds = dueRows.map((row) => row.id);
  check(
    'a2.preview.dueScope',
    dueIds.includes(IDS.due) &&
      dueIds.includes(IDS.abandoned) &&
      !dueIds.includes(IDS.fresh) &&
      !dueIds.includes(IDS.open),
    JSON.stringify(dueIds)
  );
  check(
    'a2.preview.titles',
    dueRows.some((row) => row.id === IDS.due && row.text.includes(TITLES.due)) &&
      dueRows.some((row) => row.id === IDS.abandoned && row.text.includes(TITLES.abandoned)),
    JSON.stringify(dueRows.map((row) => row.id))
  );
  const dueRow = dueRows.find((row) => row.id === IDS.due);
  const dueMatch = /(\d{4}-\d{2}-\d{2}) 到期 (\d{4}-\d{2}-\d{2})/.exec(dueRow?.text ?? '');
  const enteredOn = dueMatch?.[1] ?? '';
  const dueOn = dueMatch?.[2] ?? '';
  check(
    'a2.preview.dueOn',
    dueOn === facts.expectedDueOn &&
      (facts.dueOnIsToday ? dueOn === facts.today : true) &&
      enteredOn === facts.dueEnteredOn,
    `enteredOn=${enteredOn} dueOn=${dueOn} expected=${facts.expectedDueOn} today=${facts.today}`
  );
  const counts = await evaluate(`(() => {
    const root = document.querySelector('[data-cleanup-counts]');
    if (!root) return [];
    return Array.from(root.querySelectorAll('div')).map((el) => ({
      label: el.querySelector('dt')?.textContent?.trim() ?? '',
      value: Number(el.querySelector('dd')?.textContent?.trim() ?? 'NaN')
    }));
  })()`);
  const workItemCount = counts.find((row) => row.label === '工作档案')?.value ?? -1;
  const totalCount = counts.find((row) => row.label === '合计')?.value ?? -1;
  check(
    'a2.preview.counts',
    counts.length >= 8 && workItemCount === 2 && totalCount >= 2,
    JSON.stringify(counts)
  );
  check(
    'a2.preview.notEmptyHint',
    (await evaluate(`document.querySelector('[data-cleanup-none]') === null`)) === true
  );
  await screenshot('m5-first-cleanup-preview.png');

  // -------------------------------------------------------------------------
  // A3（清理前）：历史与报告指纹。
  // -------------------------------------------------------------------------
  if (!(await queryHistory({ item: IDS.due, from: DATES.w, to: DATES.w }, 'A3 清理前历史查询'))) return;
  if (!(await waitHistoryEntriesCount(1, 'A3 清理前历史查询完成'))) return;
  const beforeHistory = await readHistoryEntries();
  check(
    'a3.before.history',
    beforeHistory.length === 1 &&
      beforeHistory[0].workItemId === IDS.due &&
      beforeHistory[0].result === 'completed' &&
      beforeHistory[0].title.includes(DUE_TITLE),
    JSON.stringify(beforeHistory.map((row) => [row.workItemId, row.result, row.title]))
  );
  await screenshot('m5-first-history-before.png');

  if (!(await openReportsTab('daily', 'A3 清理前日报'))) return;
  if (!(await loadDailyReport(DATES.w, 'A3 清理前日报加载'))) return;
  const beforeDaily = {
    reviewStatus: await attr('[data-report-review]', 'data-report-review'),
    counts: await readDailyCounts(),
    items: await readDailyItems()
  };
  check(
    'a3.before.daily',
    beforeDaily.counts.planned === 1 &&
      beforeDaily.counts.completed === 1 &&
      beforeDaily.reviewStatus === 'completed' &&
      beforeDaily.items.some(
        (item) => item.workItemId === IDS.due && item.result === 'completed' && item.title.includes(DUE_TITLE)
      ),
    JSON.stringify(beforeDaily)
  );

  await click('[data-report-tab="week"]');
  if (!(await loadWeekReport(DATES.w, `${facts.week.from} ~ ${facts.week.to}`, 'A3 清理前周报加载'))) return;
  const beforeWeek = {
    label: await textOf('[data-period-label]'),
    range: await textOf('[data-period-range]'),
    stats: await readPeriodStats(),
    items: await readPeriodItems()
  };
  check(
    'a3.before.week',
    beforeWeek.stats.unique === 1 &&
      beforeWeek.stats.plans === 1 &&
      beforeWeek.stats.executions === 1 &&
      beforeWeek.items.some((item) => item.workItemId === IDS.due),
    JSON.stringify({ stats: beforeWeek.stats, items: beforeWeek.items })
  );

  await click('[data-report-tab="month"]');
  if (!(await loadMonthReport(facts.month.value, facts.month.label, 'A3 清理前月报加载'))) return;
  const beforeMonth = {
    label: await textOf('[data-period-label]'),
    stats: await readPeriodStats(),
    items: await readPeriodItems()
  };
  check(
    'a3.before.month',
    beforeMonth.stats.unique === 1 &&
      beforeMonth.stats.plans === 1 &&
      beforeMonth.stats.executions === 1 &&
      beforeMonth.items.some((item) => item.workItemId === IDS.due),
    JSON.stringify(beforeMonth)
  );
  await screenshot('m5-first-report-before.png');

  fingerprint.daily = {
    workDate: DATES.w,
    reviewStatus: beforeDaily.reviewStatus,
    counts: beforeDaily.counts,
    items: beforeDaily.items.map((item) => ({
      workItemId: item.workItemId,
      title: item.title,
      result: item.result,
      source: item.source
    }))
  };
  fingerprint.week = beforeWeek;
  fingerprint.month = beforeMonth;
  fingerprint.history = beforeHistory.map((row) => ({
    workItemId: row.workItemId,
    result: row.result,
    title: row.title
  }));

  // -------------------------------------------------------------------------
  // A2（执行）：生成新预览 → 执行 → 确认 → 清理结果。
  // -------------------------------------------------------------------------
  if (!(await openPrimaryPage('设置', '[data-maintenance-cleanup]', '设置页重新加载'))) return;
  if (!(await clickScrolled('[data-action="preview-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-preview-result]') !== null`, 'A2 执行前预览出现'))) return;
  if (!(await clickScrolled('[data-action="execute-cleanup"]'))) {
    check('a2.execute.click', false, '未找到执行清理按钮');
    return;
  }
  if (!(await waitFor(`document.querySelector('[data-cleanup-confirm]') !== null`, 'A2 清理确认块出现'))) return;
  if (!(await clickScrolled('[data-action="confirm-cleanup"]'))) {
    check('a2.confirm.click', false, '未找到确认执行清理按钮');
    return;
  }
  if (!(await waitFor(`document.querySelector('[data-cleanup-result]') !== null`, 'A2 清理结果出现'))) return;
  const cleanupResultText = await textOf('[data-cleanup-result]');
  const deletedMatch = /删除工作档案 (\d+) 项/.exec(cleanupResultText ?? '');
  const snapshotMatch = /日报快照 (\d+) 条/.exec(cleanupResultText ?? '');
  check(
    'a2.execute.result',
    deletedMatch !== null &&
      Number(deletedMatch[1]) === 2 &&
      snapshotMatch !== null &&
      Number(snapshotMatch[1]) === 1 &&
      (cleanupResultText ?? '').includes('清理完成'),
    cleanupResultText ?? ''
  );
  check(
    'a2.execute.previewCleared',
    (await evaluate(`document.querySelector('[data-cleanup-preview-result]') === null`)) === true
  );
  check(
    'a2.execute.noError',
    (await evaluate(`document.querySelector('[data-cleanup-error]') === null`)) === true
  );
  await screenshot('m5-first-cleanup-result.png');
  await noteUnexpectedErrors('a2.afterCleanup');

  // -------------------------------------------------------------------------
  // A3（清理后）：历史/报表仍可从快照还原；O 已清空；K 仍可读。
  // -------------------------------------------------------------------------
  if (!(await queryHistory({ item: IDS.due, from: DATES.w, to: DATES.w }, 'A3 清理后历史查询'))) return;
  if (!(await waitHistoryEntriesCount(1, 'A3 清理后历史查询完成'))) return;
  const afterHistory = await readHistoryEntries();
  check(
    'a3.after.history',
    afterHistory.length === 1 &&
      afterHistory[0].workItemId === IDS.due &&
      afterHistory[0].result === 'completed' &&
      afterHistory[0].title.includes(DUE_TITLE),
    JSON.stringify(afterHistory.map((row) => [row.workItemId, row.result, row.title]))
  );

  if (!(await openReportsTab('daily', 'A3 清理后日报'))) return;
  if (!(await loadDailyReport(DATES.w, 'A3 清理后日报加载'))) return;
  const afterDaily = {
    reviewStatus: await attr('[data-report-review]', 'data-report-review'),
    counts: await readDailyCounts(),
    items: await readDailyItems()
  };
  const afterDailyComparable = {
    reviewStatus: afterDaily.reviewStatus,
    counts: afterDaily.counts,
    items: afterDaily.items.map((item) => ({
      workItemId: item.workItemId,
      title: item.title,
      result: item.result,
      source: item.source
    }))
  };
  check(
    'a3.after.dailyStable',
    JSON.stringify({
      reviewStatus: afterDailyComparable.reviewStatus,
      counts: afterDailyComparable.counts,
      items: afterDailyComparable.items
    }) ===
      JSON.stringify({
        reviewStatus: fingerprint.daily.reviewStatus,
        counts: fingerprint.daily.counts,
        items: fingerprint.daily.items
      }),
    JSON.stringify(afterDailyComparable)
  );

  await click('[data-report-tab="week"]');
  if (!(await loadWeekReport(DATES.w, `${facts.week.from} ~ ${facts.week.to}`, 'A3 清理后周报加载'))) return;
  const afterWeek = {
    label: await textOf('[data-period-label]'),
    range: await textOf('[data-period-range]'),
    stats: await readPeriodStats(),
    items: await readPeriodItems()
  };
  check(
    'a3.after.weekStable',
    JSON.stringify(afterWeek) === JSON.stringify(fingerprint.week),
    JSON.stringify(afterWeek.stats)
  );

  await click('[data-report-tab="month"]');
  if (!(await loadMonthReport(facts.month.value, facts.month.label, 'A3 清理后月报加载'))) return;
  const afterMonth = {
    label: await textOf('[data-period-label]'),
    stats: await readPeriodStats(),
    items: await readPeriodItems()
  };
  check(
    'a3.after.monthStable',
    JSON.stringify(afterMonth) === JSON.stringify(fingerprint.month),
    JSON.stringify(afterMonth.stats)
  );

  // O 日期（今天 - 12 个月）已被清理：日报为空、周/月无数据。
  await click('[data-report-tab="daily"]');
  if (!(await loadDailyReport(DATES.o, 'A3 清理后 O 日报加载'))) return;
  const oDaily = {
    reviewStatus: await attr('[data-report-review]', 'data-report-review'),
    counts: await readDailyCounts(),
    items: await readDailyItems(),
    text: await textOf('[data-report-page]')
  };
  check(
    'a3.after.oDailyEmpty',
    oDaily.reviewStatus === 'not_started' &&
      oDaily.items.length === 0 &&
      (oDaily.text ?? '').includes('这一天没有计划或复盘记录'),
    JSON.stringify({ review: oDaily.reviewStatus, items: oDaily.items.length })
  );

  // K 日期（今天 - 11 个月）仍可读，标题来自快照。
  if (!(await loadDailyReport(DATES.k, 'A3 清理后 K 日报加载'))) return;
  const kDaily = {
    counts: await readDailyCounts(),
    items: await readDailyItems()
  };
  check(
    'a3.after.kDailyReadable',
    kDaily.counts.planned === 1 &&
      kDaily.items.some((item) => item.workItemId === IDS.due && item.title.includes(DUE_TITLE)),
    JSON.stringify(kDaily)
  );
  check('a5.flow.historyReports', true, '清理前 → 清理 → 历史/报表仍可还原');
  await screenshot('m5-first-report-after.png');

  // -------------------------------------------------------------------------
  // A4：备份 → 新增事项 → 恢复；损坏备份；旧 schema 备份；恢复回正常数据。
  // -------------------------------------------------------------------------
  if (!(await openPrimaryPage('设置', '[data-backup-section]', '设置页备份区加载'))) return;
  if (!(await waitFor(`document.querySelectorAll('[data-backup-entry]').length >= 2`, '备份列表加载'))) return;
  const initialBackups = await evaluate(`Array.from(document.querySelectorAll('[data-backup-entry]')).map((el) => el.getAttribute('data-backup-file'))`);
  check(
    'a4.backup.seededFiles',
    initialBackups.includes(facts.backupFiles.corrupt) &&
      initialBackups.includes(facts.backupFiles.oldSchema),
    JSON.stringify(initialBackups)
  );
  if (!(await clickScrolled('[data-action="create-backup"]'))) return;
  if (!(await waitFor(
    `document.querySelectorAll('[data-backup-entry]').length === ${initialBackups.length + 1}`,
    'A4 立即备份后列表新增 1 份'
  ))) return;
  const afterBackups = await evaluate(`Array.from(document.querySelectorAll('[data-backup-entry]')).map((el) => el.getAttribute('data-backup-file'))`);
  const newBackup = afterBackups.find((name) => !initialBackups.includes(name)) ?? '';
  check(
    'a4.backup.created',
    newBackup.startsWith('workmanager-backup-') && newBackup.endsWith('.db'),
    newBackup
  );
  check(
    'a4.backup.message',
    ((await textOf('[data-backup-message]')) ?? '').includes('已创建备份')
  );

  // 通过真实 UI 创建一项待安排工作（备份之后新增，恢复后应消失）。
  if (!(await openPendingView())) return;
  if (!(await waitFor(
    `document.querySelector('[data-workspace-page="pending"] [data-pending-view="pending"]') !== null`,
    'A4 待安排视图就绪'
  ))) return;
  const createClicked = await clickByText('[data-workspace-page="pending"] button', '新增工作');
  check('a4.create.click', createClicked);
  if (!createClicked) return;
  if (!(await waitFor(`document.querySelector('dialog[data-create-mode]')?.open === true`, 'A4 创建对话框打开'))) return;
  await setInput('#work-item-title', CREATED_TITLE);
  if (!(await waitFor(
    `!document.querySelector('dialog[data-create-mode] button[type="submit"]')?.disabled`,
    'A4 创建提交按钮可用'
  ))) return;
  if (!(await click('dialog[data-create-mode] button[type="submit"]'))) return;
  if (!(await waitFor(`document.querySelector('dialog[data-create-mode]')?.open !== true`, 'A4 创建对话框关闭'))) return;
  if (!(await waitFor(
    `Array.from(document.querySelectorAll('[data-edit-work-item]')).some((row) =>
      (row.querySelector('.work-item-title')?.textContent ?? '').trim() === ${JSON.stringify(CREATED_TITLE)})`,
    'A4 新建事项出现在待安排列表'
  ))) return;
  const createdRow = await evaluate(`(() => {
    const row = Array.from(document.querySelectorAll('[data-edit-work-item]')).find((entry) =>
      (entry.querySelector('.work-item-title')?.textContent ?? '').trim() === ${JSON.stringify(CREATED_TITLE)});
    return row ? { id: row.getAttribute('data-edit-work-item') } : null;
  })()`);
  check('a4.create.row', createdRow !== null && typeof createdRow.id === 'string', JSON.stringify(createdRow));
  const createdId = createdRow?.id ?? '';

  // 恢复刚创建的备份：新事项消失，OPEN 仍在，出现 prerestore 条目。
  if (!(await openPrimaryPage('设置', '[data-backup-section]', '设置页备份区重新加载'))) return;
  if (!(await waitFor(
    `document.querySelector('[data-backup-entry][data-backup-file="${newBackup}"] [data-action="restore-backup"]') !== null`,
    'A4 定位新备份恢复按钮'
  ))) return;
  await clickScrolled(`[data-backup-entry][data-backup-file="${newBackup}"] [data-action="restore-backup"]`);
  if (!(await waitFor(`document.querySelector('[data-backup-confirm]') !== null`, 'A4 恢复确认块出现'))) return;
  if (!(await clickScrolled('[data-action="confirm-restore"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-restore-result]') !== null`, 'A4 恢复结果出现'))) return;
  const restoreText = await textOf('[data-restore-result]');
  check(
    'a4.restore.result',
    (restoreText ?? '').includes('已恢复') &&
      (restoreText ?? '').includes('schema 15') &&
      !(restoreText ?? '').includes('已从旧版本迁移'),
    restoreText ?? ''
  );
  if (!(await openPendingView())) return;
  await waitFor(`document.querySelector('[data-pending-list]') !== null || document.querySelector('[data-workspace-page="pending"]') !== null`, '待安排列表可读');
  const pendingAfterRestore = await readPendingRows();
  check(
    'a4.restore.newItemGone',
    createdId !== '' && !pendingAfterRestore.some((row) => row.workItemId === createdId),
    JSON.stringify(pendingAfterRestore.map((row) => [row.workItemId, row.title]))
  );
  if (!(await selectPendingStatus('in_progress'))) return;
  if (!(await waitFor(`document.querySelector('[data-edit-work-item="${IDS.open}"]') !== null`, 'A4 OPEN 仍在'))) return;
  check(
    'a4.restore.openStillPresent',
    (await readPendingRows()).some((row) => row.workItemId === IDS.open)
  );
  await noteUnexpectedErrors('a4.afterRestore');

  if (!(await openPrimaryPage('设置', '[data-backup-section]', '设置页备份区加载（prerestore）'))) return;
  if (!(await waitFor(`document.querySelector('[data-backup-list]') !== null`, '备份列表加载（prerestore）'))) return;
  const backupsWithPre = await evaluate(`Array.from(document.querySelectorAll('[data-backup-entry]')).map((el) => ({
    file: el.getAttribute('data-backup-file'),
    text: (el.textContent ?? '').trim()
  }))`);
  check(
    'a4.restore.preRestoreEntry',
    backupsWithPre.some(
      (entry) => entry.file.startsWith('workmanager-prerestore-') && entry.text.includes('恢复前自动保留')
    ),
    JSON.stringify(backupsWithPre.map((entry) => entry.file))
  );
  await screenshot('m5-first-backup-list.png');
  await screenshot('m5-first-restore-result.png');

  // 损坏备份：恢复失败但当前数据库仍可用。
  if (!(await waitFor(
    `document.querySelector('[data-backup-entry][data-backup-file="${facts.backupFiles.corrupt}"] [data-action="restore-backup"]') !== null`,
    'A4 定位损坏备份'
  ))) return;
  await clickScrolled(`[data-backup-entry][data-backup-file="${facts.backupFiles.corrupt}"] [data-action="restore-backup"]`);
  if (!(await waitFor(`document.querySelector('[data-backup-confirm]') !== null`, 'A4 损坏备份确认块'))) return;
  if (!(await clickScrolled('[data-action="confirm-restore"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-restore-error]') !== null`, 'A4 损坏备份错误块'))) return;
  const invalidError = await textOf('[data-restore-error]');
  check(
    'a4.invalid.errorCode',
    (invalidError ?? '').includes('backup-invalid'),
    invalidError ?? ''
  );
  check(
    'a4.invalid.noResult',
    (await evaluate(`document.querySelector('[data-restore-result]') === null`)) === true
  );
  if (!(await openPendingView())) return;
  if (!(await selectPendingStatus('in_progress'))) return;
  if (!(await waitFor(`document.querySelector('[data-edit-work-item="${IDS.open}"]') !== null`, 'A4 损坏恢复后库仍可用'))) return;
  check('a4.invalid.dbStillUsable', true, '损坏备份失败后 OPEN 仍在待安排');

  // 旧 schema 备份：恢复后迁移到 14，并显示旧备份事项。
  if (!(await openPrimaryPage('设置', '[data-backup-section]', '设置页备份区加载（旧 schema）'))) return;
  if (!(await waitFor(
    `document.querySelector('[data-backup-entry][data-backup-file="${facts.backupFiles.oldSchema}"] [data-action="restore-backup"]') !== null`,
    'A4 定位旧 schema 备份'
  ))) return;
  await clickScrolled(`[data-backup-entry][data-backup-file="${facts.backupFiles.oldSchema}"] [data-action="restore-backup"]`);
  if (!(await waitFor(`document.querySelector('[data-backup-confirm]') !== null`, 'A4 旧 schema 确认块'))) return;
  if (!(await clickScrolled('[data-action="confirm-restore"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-restore-result]') !== null`, 'A4 旧 schema 恢复结果'))) return;
  const oldSchemaText = await textOf('[data-restore-result]');
  check(
    'a4.oldSchema.migrated',
    (oldSchemaText ?? '').includes('schema 15') &&
      (oldSchemaText ?? '').includes('已从旧版本迁移'),
    oldSchemaText ?? ''
  );
  if (!(await openPendingView())) return;
  if (!(await selectPendingStatus('in_progress'))) return;
  if (!(await waitFor(
    `Array.from(document.querySelectorAll('[data-edit-work-item]')).some((row) =>
      (row.querySelector('.work-item-title')?.textContent ?? '').trim() === ${JSON.stringify(TITLES.oldBackup)})`,
    'A4 旧备份事项出现'
  ))) return;
  check(
    'a4.oldSchema.itemVisible',
    (await readPendingRows()).some((row) => row.title === TITLES.oldBackup)
  );

  // 再用正常备份恢复一次，回到正常数据（为 restart 阶段准备）。
  if (!(await openPrimaryPage('设置', '[data-backup-section]', '设置页备份区加载（恢复回正常）'))) return;
  if (!(await waitFor(
    `document.querySelector('[data-backup-entry][data-backup-file="${newBackup}"] [data-action="restore-backup"]') !== null`,
    'A4 定位正常备份（第二次）'
  ))) return;
  await clickScrolled(`[data-backup-entry][data-backup-file="${newBackup}"] [data-action="restore-backup"]`);
  if (!(await waitFor(`document.querySelector('[data-backup-confirm]') !== null`, 'A4 正常备份确认块（第二次）'))) return;
  if (!(await clickScrolled('[data-action="confirm-restore"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-restore-result]') !== null`, 'A4 正常备份恢复结果（第二次）'))) return;
  const finalRestoreText = await textOf('[data-restore-result]');
  check(
    'a4.finalRestore.result',
    (finalRestoreText ?? '').includes('schema 15') &&
      !(finalRestoreText ?? '').includes('已从旧版本迁移'),
    finalRestoreText ?? ''
  );
  if (!(await openPendingView())) return;
  if (!(await selectPendingStatus('in_progress'))) return;
  if (!(await waitFor(`document.querySelector('[data-edit-work-item="${IDS.open}"]') !== null`, 'A4 最终 OPEN 仍在'))) return;
  if (!(await selectPendingStatus('completed'))) return;
  if (!(await waitFor(`document.querySelector('[data-edit-work-item="${IDS.fresh}"]') !== null`, 'A4 最终 FRESH 仍在'))) return;
  const finalCompletedRows = await readPendingRows();
  check(
    'a4.finalState',
    finalCompletedRows.some((row) => row.workItemId === IDS.fresh) &&
      !finalCompletedRows.some((row) => row.workItemId === IDS.due) &&
      !finalCompletedRows.some((row) => row.workItemId === IDS.abandoned),
    JSON.stringify(finalCompletedRows.map((row) => [row.workItemId, row.title]))
  );

  await noteUnexpectedErrors('a4.final');
  check(
    'a5.noUnexpectedErrorBlocks',
    unexpectedErrors.length === 0,
    JSON.stringify(unexpectedErrors)
  );
  check('a5.flow.backup', true, '备份 → 新增 → 恢复 → 损坏 → 旧 schema → 恢复正常');
}

async function stageRestart() {
  if (!(await waitForAppShell('重启后工作总览加载'))) {
    return;
  }

  // O 日期没有重新生成；K 仍有快照可读。
  if (!(await queryHistory({ item: '', from: DATES.o, to: DATES.o }, 'R1 重启后 O 历史查询'))) return;
  if (!(await waitHistoryEntriesCount(0, 'R1 重启后 O 历史为空'))) return;
  const oEntries = await readHistoryEntries();
  check('r1.oHistory.empty', oEntries.length === 0);

  if (!(await queryHistory({ item: IDS.due, from: DATES.k, to: DATES.k }, 'R2 重启后 K 历史查询'))) return;
  if (!(await waitHistoryEntriesCount(1, 'R2 重启后 K 历史可读'))) return;
  const kEntries = await readHistoryEntries();
  check(
    'r2.kHistory.readable',
    kEntries.length === 1 && kEntries[0].title.includes(DUE_TITLE),
    JSON.stringify(kEntries.map((row) => [row.workItemId, row.title]))
  );

  if (!(await openReportsTab('daily', 'R3 重启后日报'))) return;
  if (!(await loadDailyReport(DATES.o, 'R3 重启后 O 日报加载'))) return;
  const oDaily = {
    reviewStatus: await attr('[data-report-review]', 'data-report-review'),
    items: await readDailyItems(),
    text: await textOf('[data-report-page]')
  };
  check(
    'r3.oDaily.empty',
    oDaily.reviewStatus === 'not_started' &&
      oDaily.items.length === 0 &&
      (oDaily.text ?? '').includes('这一天没有计划或复盘记录'),
    JSON.stringify({ review: oDaily.reviewStatus, items: oDaily.items.length })
  );

  const oMonth = DATES.o.slice(0, 7);
  await click('[data-report-tab="month"]');
  if (!(await loadMonthReport(oMonth, '', 'R3 重启后 O 月报加载'))) return;
  const oMonthText = await textOf('[data-report-page]');
  const oMonthStats = await readPeriodStats();
  check(
    'r3.oMonth.empty',
    oMonthStats.unique === null &&
      (oMonthText ?? '').includes('这一期间没有计划或复盘记录'),
    JSON.stringify(oMonthStats)
  );

  await click('[data-report-tab="daily"]');
  if (!(await loadDailyReport(DATES.k, 'R4 重启后 K 日报加载'))) return;
  const kDaily = { counts: await readDailyCounts(), items: await readDailyItems() };
  check(
    'r4.kDaily.readable',
    kDaily.counts.planned === 1 &&
      kDaily.items.some((item) => item.workItemId === IDS.due && item.title.includes(DUE_TITLE)),
    JSON.stringify(kDaily)
  );
  await screenshot('m5-restart-history.png');

  // OPEN / FRESH 仍在；DUE / ABANDONED 不存在。
  if (!(await openPendingView())) return;
  if (!(await selectPendingStatus('in_progress'))) return;
  if (!(await waitFor(`document.querySelector('[data-edit-work-item="${IDS.open}"]') !== null`, 'R5 OPEN 仍在'))) return;
  if (!(await selectPendingStatus('completed'))) return;
  if (!(await waitFor(`document.querySelector('[data-edit-work-item="${IDS.fresh}"]') !== null`, 'R5 FRESH 仍在'))) return;
  const completedRows = await readPendingRows();
  check(
    'r5.lifecycleState',
    completedRows.some((row) => row.workItemId === IDS.fresh) &&
      !completedRows.some((row) => row.workItemId === IDS.due) &&
      !completedRows.some((row) => row.workItemId === IDS.abandoned),
    JSON.stringify(completedRows.map((row) => [row.workItemId, row.title]))
  );

  // 备份列表仍含 previous 备份与 prerestore 条目。
  if (!(await openPrimaryPage('设置', '[data-backup-section]', 'R6 设置页备份区加载'))) return;
  if (!(await waitFor(`document.querySelector('[data-backup-list]') !== null`, 'R6 备份列表加载'))) return;
  const backupEntries = await evaluate(`Array.from(document.querySelectorAll('[data-backup-entry]')).map((el) => ({
    file: el.getAttribute('data-backup-file'),
    text: (el.textContent ?? '').trim()
  }))`);
  const manualEntries = backupEntries.filter(
    (entry) => entry.file.startsWith('workmanager-backup-') &&
      !entry.file.endsWith('-dead.db') && !entry.file.endsWith('-beef.db')
  );
  check(
    'r6.backups.retained',
    backupEntries.some((entry) => entry.file === facts.backupFiles.corrupt) &&
      backupEntries.some((entry) => entry.file === facts.backupFiles.oldSchema) &&
      manualEntries.length >= 1 &&
      backupEntries.some((entry) => entry.file.startsWith('workmanager-prerestore-')),
    JSON.stringify(backupEntries.map((entry) => entry.file))
  );
  check('r6.backups.prerestoreBadge', backupEntries.some(
    (entry) => entry.file.startsWith('workmanager-prerestore-') && entry.text.includes('恢复前自动保留')
  ));
  check('a5.restart', true, '重启后 O 未重新生成、K/OPEN/FRESH 与备份均保留');
}

/**
 * 等待应用壳挂载。首次使用全新 WebView2 配置目录时冷启动可能明显慢于 20 秒，
 * 因此最多等待 60 秒；仍未挂载时重载一次页面再等 30 秒，避免把环境慢启动误报为产品失败。
 */
async function waitForAppShell(label) {
  const expression = `document.querySelector('[data-workspace-page]') !== null`;
  if (await waitFor(expression, label, 60_000)) {
    return true;
  }
  try {
    await send('Page.reload', { ignoreCache: true });
  } catch {
    // 页面正在切换时 reload 可能失败；下面的第二次等待仍会给出明确结果。
  }
  return waitFor(expression, `${label}（页面重载后）`, 30_000);
}

async function stageRollback() {
  if (!(await waitForAppShell('回滚场景工作总览加载'))) {
    return;
  }
  if (!(await openPrimaryPage('设置', '[data-maintenance-cleanup]', '回滚场景设置页加载'))) return;
  if (!(await clickScrolled('[data-action="preview-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-preview-result]') !== null`, '回滚场景预览出现'))) return;
  const dueIds = await evaluate(`Array.from(document.querySelectorAll('[data-cleanup-due-id]')).map((el) => el.getAttribute('data-cleanup-due-id'))`);
  check(
    'rb.preview.scope',
    dueIds.includes(IDS.due) && dueIds.includes(IDS.abandoned),
    JSON.stringify(dueIds)
  );
  if (!(await clickScrolled('[data-action="execute-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-confirm]') !== null`, '回滚场景确认块出现'))) return;
  if (!(await clickScrolled('[data-action="confirm-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-error]') !== null`, '回滚场景清理错误出现'))) return;
  const errorText = await textOf('[data-cleanup-error]');
  check(
    'rb.cleanup.errorCode',
    /database-sqlite-error|cleanup-[a-z-]+/.test(errorText ?? ''),
    errorText ?? ''
  );
  check(
    'rb.cleanup.noResult',
    (await evaluate(`document.querySelector('[data-cleanup-result]') === null`)) === true
  );
  check(
    'rb.cleanup.previewRetained',
    (await evaluate(`document.querySelector('[data-cleanup-preview-result]') !== null`)) === true
  );
  await screenshot('m5-rollback-error.png');
}

async function stageRollbackRetry() {
  if (!(await waitForAppShell('重试场景工作总览加载'))) {
    return;
  }
  if (!(await openPrimaryPage('设置', '[data-maintenance-cleanup]', '重试场景设置页加载'))) return;
  if (!(await clickScrolled('[data-action="preview-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-preview-result]') !== null`, '重试场景预览出现'))) return;
  if (!(await clickScrolled('[data-action="execute-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-confirm]') !== null`, '重试场景确认块出现'))) return;
  if (!(await clickScrolled('[data-action="confirm-cleanup"]'))) return;
  if (!(await waitFor(`document.querySelector('[data-cleanup-result]') !== null`, '重试场景清理成功'))) return;
  const resultText = await textOf('[data-cleanup-result]');
  const deletedMatch = /删除工作档案 (\d+) 项/.exec(resultText ?? '');
  check(
    'rb-retry.cleanup.result',
    deletedMatch !== null && Number(deletedMatch[1]) === 2 && (resultText ?? '').includes('清理完成'),
    resultText ?? ''
  );
  check(
    'rb-retry.cleanup.noError',
    (await evaluate(`document.querySelector('[data-cleanup-error]') === null`)) === true
  );
  await screenshot('m5-rollback-retry.png');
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
    fingerprint: stage === 'first' ? fingerprint : undefined,
    checks
  };
  const target = path.join(evidenceDir, `m5-ui-${stage}.json`);
  assertUnderTestRoot(target);
  writeEvidenceJson(target, payload);
  console.log(`INSPECT_M5_RESULT stage=${stage} passed=${passed} total=${total}`);
  socket.close();
  process.exit(passed === total ? 0 : 1);
}

try {
  if (stage === 'first') {
    await stageFirst();
  } else if (stage === 'restart') {
    await stageRestart();
  } else if (stage === 'rollback') {
    await stageRollback();
  } else if (stage === 'rollback-retry') {
    await stageRollbackRetry();
  } else {
    failClosed(`unknown stage: ${stage}`);
  }
  await writeResult();
} catch (error) {
  console.error(`INSPECT_M5_FAIL ${error instanceof Error ? error.stack : String(error)}`);
  socket.close();
  process.exit(2);
}
