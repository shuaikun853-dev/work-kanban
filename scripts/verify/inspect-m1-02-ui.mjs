/**
 * M1-02 状态动作与历史检查（真实界面 + 真实 IPC + 真实 SQLite）。
 *
 * 前提：Debug 进程已用
 * `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`
 * 和 `WORKMANAGER_TEST_PORTABLE_ROOT=<D: 盘隔离目录>` 启动。第一轮启动前，
 * 该目录已由 Debug 应用初始化过一次，并由 `seed-m1-02-in-progress.py` 写入一条
 * 进行中的虚构工作事项（界面没有把事项放进进行中的入口，属测试夹具）。
 *
 * 用法：
 *   node scripts/verify/inspect-m1-02-ui.mjs <port> <outputDir>
 *   node scripts/verify/inspect-m1-02-ui.mjs <port> <outputDir> --restart
 *   node scripts/verify/inspect-m1-02-ui.mjs <port> <outputDir> --final-restart
 *
 * 第一轮（用户第一条真实操作路径）：在「进行中」筛选找到进行中事项 → 界面明确放弃
 * → 注入历史读取失败 → 延迟「重读历史」返回，证明等待期间恢复按钮禁用、状态变更
 * 调用为 0 → 历史返回后恢复为待安排 → 回到「待安排」。
 * 重启轮：验证重启后事项仍在、放弃+恢复两条历史可读；编辑字段不改状态；明确完成；
 * 在「已完成」筛选仍能找到并查看历史；非法状态动作被拒绝；批量创建副本流转后重试
 * 原请求仍返回原批次和原副本 ID。再次重启：验证完成状态、三条历史和批量重试仍在。
 *
 * 创建目录、写截图和写 JSON 之前，必须通过 `guard-t1-04-path.ps1`。
 * 截图使用独占创建。路径越界或实例不符时退出码 2。
 */

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { fileURLToPath } from 'node:url';

const port = Number(process.argv[2] ?? '9342');
const outputDir = process.argv[3] ?? `D:\\WorkManager-test-data\\m1-02-ui-${Date.now()}`;
const restartMode = process.argv.includes('--restart');
const finalRestartMode = process.argv.includes('--final-restart');
const mode = finalRestartMode ? 'final' : restartMode ? 'restart' : 'first';
const TEST_ROOT = 'D:\\WorkManager-test-data';
const SEED_TITLE = '虚构进行中事项';
const EDITED_TITLE = '虚构已恢复并改标题事项';
const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const guardScript = path.join(scriptDir, 'guard-t1-04-path.ps1');
const evidenceDir = path.join(outputDir, 'evidence');
const expectedPath = path.join(evidenceDir, 'expected.json');
const expectedFinalPath = path.join(evidenceDir, 'expected-final.json');
const SCREENSHOT_NAMES = new Set([
  'pending-initial.png',
  'in-progress-filter.png',
  'in-progress-dialog.png',
  'abandon-history-error.png',
  'history-reread-waiting.png',
  'abandoned-dialog.png',
  'abandoned-filter.png',
  'restored-dialog.png',
  'restored-pending.png',
  'after-restart-dialog.png',
  'edit-keeps-status.png',
  'completed-dialog.png',
  'completed-filter.png',
  'final-restart.png',
  'failure.png'
]);
const JSON_NAMES = new Set([
  'm1-02-ui.json',
  'm1-02-ui-restart.json',
  'm1-02-ui-final.json',
  'expected.json',
  'expected-final.json'
]);

function failClosed(message) {
  console.error(message);
  process.exit(2);
}

function decodeGuardText(value) {
  if (typeof value !== 'string' || !value.includes('\u0000')) {
    return value ?? '';
  }
  const bytes = Buffer.from(value, 'utf8');
  return bytes.toString('utf16le');
}

function guard(kind, parameters) {
  const args = [
    '-NoProfile',
    '-NonInteractive',
    '-ExecutionPolicy',
    'Bypass',
    '-File',
    guardScript,
    '-Kind',
    kind
  ];
  for (const [name, value] of Object.entries(parameters)) {
    args.push(`-${name}`, String(value));
  }
  const completed = spawnSync('powershell.exe', args, {
    encoding: 'utf8',
    windowsHide: true,
    timeout: 90000
  });
  if (completed.error) {
    failClosed(`无法执行路径守卫（${kind}）：${completed.error.message}。已在写入前停止。`);
  }
  const stdout = decodeGuardText(completed.stdout);
  const lines = stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith('{'))
    .reverse();
  let parsed = null;
  for (const line of lines) {
    try {
      const value = JSON.parse(line);
      if (value && typeof value === 'object') {
        parsed = value;
        break;
      }
    } catch {
      // 继续查找最后一行可解析的 JSON。
    }
  }
  if (!parsed || parsed.ok !== true || completed.status !== 0) {
    const detail =
      parsed?.message || decodeGuardText(completed.stderr).trim().slice(0, 400) || '无结构化结果';
    failClosed(`路径守卫拒绝 ${kind}：${detail} 已在写入前停止。`);
  }
  return parsed;
}

function identityOf(result) {
  const identity = result?.identity;
  if (
    !identity ||
    typeof identity.fileIdHex !== 'string' ||
    identity.fileIdHex.length === 0 ||
    typeof identity.volumeSerialNumber !== 'string' ||
    identity.volumeSerialNumber.length === 0
  ) {
    return null;
  }
  return identity;
}

function sameIdentity(left, right) {
  return left.fileIdHex === right.fileIdHex && left.volumeSerialNumber === right.volumeSerialNumber;
}

let outputIdentity = null;
let isolatedInstanceConfirmed = false;

function prepareOutputDirectory() {
  guard('test-root', { Path: TEST_ROOT });
  guard('uat-root-target', { Path: outputDir });
  if (!fs.existsSync(outputDir)) {
    fs.mkdirSync(outputDir);
  }
  const verified = guard('uat-root', { Path: outputDir });
  outputIdentity = identityOf(verified);
  if (!outputIdentity) {
    failClosed('无法确认隔离目录身份。已在写入前停止。');
  }
}

function prepareEvidenceDirectory() {
  guard('evidence-dir-target', { UatRoot: outputDir, Path: evidenceDir });
  if (!fs.existsSync(evidenceDir)) {
    fs.mkdirSync(evidenceDir);
  }
}

function writeGuardedJson(name, payload) {
  if (!JSON_NAMES.has(name)) {
    failClosed('JSON 文件名不在允许列表内。已在写入前停止。');
  }
  const filePath = path.join(evidenceDir, name);
  guard('evidence-file', {
    UatRoot: outputDir,
    EvidenceDirectory: evidenceDir,
    Path: filePath
  });
  fs.writeFileSync(filePath, `${JSON.stringify(payload, null, 2)}\n`, 'utf8');
  return filePath;
}

function writeExclusiveBytes(filePath, bytes) {
  let handle;
  try {
    handle = fs.openSync(filePath, 'wx');
  } catch (error) {
    failClosed(`截图目标无法独占创建：${error.message}。已在写入前停止。`);
  }
  try {
    fs.writeFileSync(handle, bytes);
  } finally {
    fs.closeSync(handle);
  }
}

prepareOutputDirectory();

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  let lastError = null;
  for (let attempt = 0; attempt < 1200; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (response.ok) {
        const targets = await response.json();
        const page = targets.find(
          (target) => target.type === 'page' && typeof target.webSocketDebuggerUrl === 'string'
        );
        if (page) {
          return page;
        }
        lastError = `no page target yet: ${JSON.stringify(targets)}`;
      } else {
        lastError = `HTTP ${response.status}`;
      }
    } catch (error) {
      lastError = String(error);
    }
    await sleep(250);
  }
  throw new Error(`CDP page target not found on port ${port}. Last error: ${lastError}`);
}

const pageTarget = await findPageTarget();
const socket = new WebSocket(pageTarget.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', reject, { once: true });
});

let nextId = 1;
const pending = new Map();
let historyFaultEnabled = false;
socket.addEventListener('message', (event) => {
  let message;
  try {
    message = JSON.parse(event.data);
  } catch {
    return;
  }
  if (message.method === 'Fetch.requestPaused') {
    void handleFetchPaused(message.params);
    return;
  }
  const waiter = pending.get(message.id);
  if (!waiter) {
    return;
  }
  pending.delete(message.id);
  if (message.error) {
    waiter.reject(new Error(JSON.stringify(message.error)));
    return;
  }
  waiter.resolve(message.result);
});

function send(method, params = {}, timeoutMs = 20000) {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`CDP timeout waiting for ${method}`));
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
    returnByValue: true,
    awaitPromise: true,
    userGesture: true
  });
  if (result.exceptionDetails) {
    throw new Error(`Runtime.evaluate failed: ${JSON.stringify(result.exceptionDetails)}`);
  }
  return result.result.value;
}

const checks = [];
function check(name, pass, detail = '') {
  const text = typeof detail === 'string' ? detail : JSON.stringify(detail);
  checks.push({ name, pass: Boolean(pass), detail: text });
  console.log(`${pass ? 'PASS' : 'FAIL'} ${name}${text ? ` — ${text}` : ''}`);
  return Boolean(pass);
}

async function waitFor(expression, timeoutMs = 15000, label = expression) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(expression)) {
        return true;
      }
    } catch {
      // 页面刷新时执行上下文会短暂失效。
    }
    await sleep(150);
  }
  throw new Error(`Timed out waiting for: ${label}`);
}

async function screenshot(name) {
  if (!SCREENSHOT_NAMES.has(name)) {
    failClosed('截图文件名不在允许列表内。已在写入前停止。');
  }
  const filePath = path.join(outputDir, name);
  guard('uat-root', { Path: outputDir });
  guard('screenshot-file', { UatRoot: outputDir, Path: filePath });
  const shot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
  writeExclusiveBytes(filePath, Buffer.from(shot.data, 'base64'));
  return filePath;
}

function clickByText(containerSelector, label) {
  return evaluate(`(() => {
    const scope = document.querySelector(${JSON.stringify(containerSelector)}) || document;
    const wanted = ${JSON.stringify(label)};
    const button = Array.from(scope.querySelectorAll('button')).find((item) => {
      const text = (item.textContent || '').replace(/\\s+/g, ' ').trim();
      return text === wanted || text.includes(wanted);
    });
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function directIpc(command, args) {
  const call =
    args === undefined
      ? `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)})`
      : `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`;
  return evaluate(`(async () => {
    try {
      const value = await ${call};
      return { ok: true, value };
    } catch (error) {
      const payload = typeof error === 'string'
        ? error
        : (error && typeof error === 'object' ? JSON.stringify(error) : String(error));
      return { ok: false, error: payload };
    }
  })()`);
}

async function assertIsolatedDebugInstance() {
  await waitFor(`typeof window.__TAURI_INTERNALS__?.invoke === 'function'`, 20000, 'tauri invoke');
  const health = await directIpc('get_database_health');
  if (!health || health.ok !== true || !health.value || typeof health.value !== 'object') {
    failClosed('无法读取数据库健康信息，不能确认 Debug 实例。已在创建测试数据和写入前停止。');
  }
  if (health.value.runtimeMode !== 'debug-test') {
    failClosed('连接的不是 Debug 测试实例。已在创建测试数据和写入前停止。');
  }
  if (health.value.database?.schemaVersion !== 15) {
    failClosed(`当前数据库不是 schema 13：${health.value.database?.schemaVersion}。已停止。`);
  }
  check('ipc.schemaVersion15', true, String(health.value.database.schemaVersion));
  const dataRootIdentity = identityOf(guard('uat-root', { Path: health.value.dataRoot }));
  if (!dataRootIdentity || !outputIdentity || !sameIdentity(dataRootIdentity, outputIdentity)) {
    failClosed('数据根目录与本次隔离目录不一致。已在创建测试数据和写入前停止。');
  }
  const expectedDatabase = path.win32.join(outputDir, 'database', 'work.db');
  const expectedDb = identityOf(guard('database', { Path: expectedDatabase }));
  const actualDb = identityOf(guard('database', { Path: health.value.databasePath }));
  if (!expectedDb || !actualDb || !sameIdentity(expectedDb, actualDb)) {
    failClosed('数据库文件与本次隔离目录中的 work.db 不一致。已在创建测试数据和写入前停止。');
  }
  isolatedInstanceConfirmed = true;
  return health.value;
}

function writeReport() {
  if (!isolatedInstanceConfirmed) {
    failClosed('尚未确认 Debug 实例与隔离数据库，拒绝写入检查结果。');
  }
  const report = {
    generatedAt: new Date().toISOString(),
    mode,
    port,
    pass: checks.every((item) => item.pass),
    checks
  };
  const reportName =
    mode === 'final' ? 'm1-02-ui-final.json' : mode === 'restart' ? 'm1-02-ui-restart.json' : 'm1-02-ui.json';
  writeGuardedJson(reportName, report);
  console.log(`M1-02 UI ${mode} ${report.pass ? 'PASS' : 'FAIL'} checks=${checks.length}`);
  if (!report.pass) {
    process.exitCode = 1;
  }
}

async function openPendingView() {
  await waitFor(
    `document.querySelector('.app-shell') !== null && document.querySelector('nav.sidebar') !== null`,
    20000,
    'app shell'
  );
  check('nav.today', (await clickByText('nav.sidebar', '今日工作')) === true);
  await waitFor(`(document.querySelector('h1') || {}).textContent === '今日工作'`, 8000, 'today page');
  check('view.pending', (await clickByText('.view-switcher', '待安排')) === true);
  await waitFor(
    `document.querySelector('[data-status-filter-group]') !== null && document.querySelectorAll('[data-status-filter]').length === 5`,
    15000,
    'status filter group'
  );
  await waitForListSettled();
}

async function waitForListSettled() {
  await waitFor(
    `(() => {
      const main = document.querySelector('main');
      if (!main) return false;
      const text = main.innerText || '';
      if (text.includes('正在读取')) return false;
      return document.querySelector('[data-pending-list]') !== null ||
        document.querySelector('.empty-state, [role="status"]') !== null;
    })()`,
    15000,
    'list settled'
  );
}

async function selectFilter(status) {
  const clicked = await evaluate(`(() => {
    const button = document.querySelector('[data-status-filter="' + ${JSON.stringify(status)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`filter.click.${status}`, clicked === true);
  await waitFor(
    `(() => {
      const button = document.querySelector('[data-status-filter="' + ${JSON.stringify(status)} + '"]');
      if (!button || button.getAttribute('aria-pressed') !== 'true') return false;
      const main = document.querySelector('main');
      return main !== null && !main.innerText.includes('正在读取');
    })()`,
    15000,
    `filter ${status} applied`
  );
  await waitForListSettled();
}

function rowPresent(workItemId) {
  return evaluate(
    `document.querySelector(${JSON.stringify(`article[data-work-item-id="${workItemId}"]`)}) !== null`
  );
}

async function waitForRow(workItemId) {
  await waitFor(
    `document.querySelector(${JSON.stringify(`[data-work-item-id="${workItemId}"]`)}) !== null`,
    15000,
    'work item row'
  );
}

async function openItem(workItemId) {
  await waitFor(
    `(() => {
      const row = document.querySelector(${JSON.stringify(`[data-work-item-id="${workItemId}"]`)});
      if (!row) return false;
      const button = Array.from(row.querySelectorAll('button')).find((item) =>
        (item.textContent || '').includes('查看')
      );
      return Boolean(button) && button.disabled !== true;
    })()`,
    15000,
    'edit button ready'
  );
  const opened = await evaluate(`(() => {
    const row = document.querySelector('[data-work-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = Array.from(row.querySelectorAll('button')).find((item) =>
      (item.textContent || '').includes('查看')
    );
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`edit.opened.${workItemId.slice(0, 8)}`, opened === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') !== null && document.querySelector('[data-edit-field="title"]') !== null && document.querySelector('[data-history-empty], [data-history-list]') !== null`,
    12000,
    'edit dialog and history'
  );
}

async function readDialog() {
  return evaluate(`(() => {
    const dialog = document.querySelector('[data-edit-work-item-dialog]');
    if (!dialog) return null;
    const title = dialog.querySelector('[data-edit-field="title"]');
    const restore = dialog.querySelector('[data-status-action="restore"]');
    const dialogText = (dialog.innerText || '').replace(/\\s+/g, ' ').trim();
    const events = Array.from(dialog.querySelectorAll('[data-history-event]')).map((item) =>
      item.getAttribute('data-history-event')
    );
    return {
      open: dialog.open === true,
      id: dialog.getAttribute('data-work-item-id'),
      title: title ? title.value : null,
      lifecycle: ((dialog.querySelector('[data-edit-lifecycle]') || {}).textContent || '').trim(),
      historyEmpty: dialog.querySelector('[data-history-empty]') !== null,
      events,
      historyLoading: dialogText.includes('正在读取状态历史'),
      historyError: dialog.querySelector('[data-history-error]') !== null,
      historyErrorText: ((dialog.querySelector('[data-history-error]') || {}).textContent || '')
        .replace(/\\s+/g, ' ')
        .trim(),
      restoreHint: ((dialog.querySelector('[data-restore-hint]') || {}).textContent || '').trim(),
      restoreDisabled: restore ? restore.disabled === true : null,
      actions: Array.from(dialog.querySelectorAll('[data-status-action]')).map((item) =>
        item.getAttribute('data-status-action')
      )
    };
  })()`);
}

async function closeDialog() {
  const clicked = await clickByText('[data-edit-work-item-dialog]', '关闭');
  check('dialog.close', clicked === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    12000,
    'dialog closed'
  );
}

/** 对话框内容较长时会因焦点滚动；截图前把当前状态和状态按钮滚到可见区域。 */
async function scrollDialogToStatus() {
  await evaluate(`(() => {
    const lifecycle = document.querySelector('[data-edit-lifecycle]');
    if (!lifecycle) return false;
    lifecycle.scrollIntoView({ block: 'start' });
    return true;
  })()`);
  await sleep(100);
}

async function setTitle(value) {
  const changed = await evaluate(`(() => {
    const element = document.querySelector('[data-edit-field="title"]');
    if (!element) return false;
    element.focus();
    element.value = ${JSON.stringify(value)};
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
  check('edit.titleTyped', changed === true);
}

async function clickStatus(action, label) {
  const selector = `[data-status-action="${action}"]`;
  await waitFor(
    `(() => {
      const button = document.querySelector(${JSON.stringify(selector)});
      return Boolean(button) && button.disabled !== true;
    })()`,
    12000,
    `${action} button ready`
  );
  const clicked = await evaluate(`(() => {
    const button = document.querySelector(${JSON.stringify(selector)});
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`status.click.${action}`, clicked === true, label);
}

const HISTORY_FAULT_CORS_HEADERS = [
  { name: 'Access-Control-Allow-Origin', value: '*' },
  { name: 'Access-Control-Allow-Methods', value: 'POST, OPTIONS' },
  {
    name: 'Access-Control-Allow-Headers',
    value: 'content-type, tauri-callback, tauri-error, tauri-invoke-key'
  },
  { name: 'Access-Control-Expose-Headers', value: 'Tauri-Response, Content-Type' }
];

/** 本轮重叠修复定向检查：重读等待期间实际发起的状态变更 IPC 次数。 */
let transitionRequestCount = 0;
/** 在 IPC 传输层暂停下一次历史读取请求，稍后用动作前捕获的真实历史响应放行。 */
let staleHistoryFulfillArmed = false;
let heldHistoryRequestId = null;
let staleHistoryPayload = null;

/**
 * A2 故障注入 + 本轮重叠修复定向检查：
 * - 故障注入：只让 `list_work_item_history` 返回错误；
 * - 延迟注入：在请求到达 Rust 前暂停下一次历史读取，稍后放行动作前捕获的真实旧响应，
 *   模拟“读取已发生、响应晚到”，让旧历史有覆盖新状态的机会；
 * - `transition_work_item` 只计数并立即放行，用于证明重读期间状态变更调用数为 0。
 * 全部只在 Debug 验证脚本的 CDP Fetch 层生效，不修改产品代码、Rust 命令或数据库。
 */
async function handleFetchPaused(params) {
  const url = params.request.url;
  const isHistoryRequest = url.includes('list_work_item_history');
  const isTransitionRequest = url.includes('transition_work_item');
  try {
    if (isTransitionRequest) {
      if (params.request.method !== 'OPTIONS') {
        transitionRequestCount += 1;
      }
      await send('Fetch.continueRequest', { requestId: params.requestId });
      return;
    }
    if (!isHistoryRequest) {
      await send('Fetch.continueRequest', { requestId: params.requestId });
      return;
    }
    if (staleHistoryFulfillArmed && params.request.method !== 'OPTIONS') {
      staleHistoryFulfillArmed = false;
      heldHistoryRequestId = params.requestId;
      return;
    }
    if (!historyFaultEnabled) {
      await send('Fetch.continueRequest', { requestId: params.requestId });
      return;
    }
    if (params.request.method === 'OPTIONS') {
      await send('Fetch.fulfillRequest', {
        requestId: params.requestId,
        responseCode: 204,
        responseHeaders: HISTORY_FAULT_CORS_HEADERS
      });
      return;
    }
    const body = Buffer.from(
      JSON.stringify({
        code: 'injected-history-read-failure',
        message: '注入的状态历史读取失败（仅用于验证界面恢复路径）'
      }),
      'utf8'
    ).toString('base64');
    await send('Fetch.fulfillRequest', {
      requestId: params.requestId,
      responseCode: 200,
      responseHeaders: [
        { name: 'Tauri-Response', value: 'error' },
        { name: 'Content-Type', value: 'application/json' },
        ...HISTORY_FAULT_CORS_HEADERS
      ],
      body
    });
  } catch (error) {
    console.error(`Fetch fault handling failed: ${error}`);
  }
}

async function installHistoryReadFault() {
  historyFaultEnabled = true;
  transitionRequestCount = 0;
  await send('Fetch.enable', {
    patterns: [
      { urlPattern: '*list_work_item_history*', requestStage: 'Request' },
      { urlPattern: '*transition_work_item*', requestStage: 'Request' }
    ]
  });
  check('a2.historyFaultInstalled', true);
}

function resetTransitionRequestCount() {
  transitionRequestCount = 0;
}

/**
 * 捕获动作前的真实历史响应。重读时在请求到达 Rust 前暂停，再放行这份旧响应，
 * 模拟“旧历史读取已经发生、响应晚到”，而不是让 Rust 重新读取当前状态。
 */
async function captureStaleHistoryPayload(id) {
  const history = await directIpc('list_work_item_history', { id });
  if (history.ok !== true || !Array.isArray(history.value)) {
    throw new Error(`无法捕获重读前的真实历史响应：${JSON.stringify(history)}`);
  }
  staleHistoryPayload = history.value;
  check(
    'overlap.staleHistoryCaptured',
    history.value.map((row) => row.eventType).join(',') === 'abandoned',
    history.value.map((row) => row.eventType).join(',')
  );
}

async function armDelayedHistoryRead() {
  staleHistoryFulfillArmed = true;
  check('overlap.historyDelayArmed', true);
}

async function waitForHeldHistoryRequest(timeoutMs = 10000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (heldHistoryRequestId !== null) {
      return true;
    }
    await sleep(50);
  }
  throw new Error('历史重读请求没有被延迟处理器截获');
}

/** 放行动作前捕获的旧历史响应；返回后界面应保持动作前的状态。 */
async function releaseDelayedHistoryRead() {
  const requestId = heldHistoryRequestId;
  if (requestId === null || staleHistoryPayload === null) {
    throw new Error('没有可放行的延迟历史读取请求');
  }
  heldHistoryRequestId = null;
  const body = Buffer.from(JSON.stringify(staleHistoryPayload), 'utf8').toString('base64');
  await send('Fetch.fulfillRequest', {
    requestId,
    responseCode: 200,
    responseHeaders: [
      { name: 'Tauri-Response', value: 'ok' },
      { name: 'Content-Type', value: 'application/json' },
      ...HISTORY_FAULT_CORS_HEADERS
    ],
    body
  });
  check('overlap.delayedHistoryReleased', true);
}

async function setHistoryReadFault(enabled) {
  historyFaultEnabled = enabled;
  check(`a2.historyFault${enabled ? 'On' : 'Off'}`, true);
}

async function restoreHistoryReadFault() {
  historyFaultEnabled = false;
  await send('Fetch.disable');
  check('a2.historyFaultRestored', true);
}

async function firstPath() {
  await assertIsolatedDebugInstance();
  prepareEvidenceDirectory();
  await openPendingView();
  await screenshot('pending-initial.png');

  const filterLabels = await evaluate(
    `Array.from(document.querySelectorAll('[data-status-filter]')).map((item) => item.textContent.trim())`
  );
  check(
    'filter.options',
    Array.isArray(filterLabels) &&
      filterLabels.join(',') === '待安排,未开始,进行中,已完成,已放弃',
    filterLabels?.join(',')
  );
  const defaultPressed = await evaluate(
    `document.querySelector('[data-status-filter="pending"]')?.getAttribute('aria-pressed') === 'true'`
  );
  check('filter.defaultPending', defaultPressed === true);

  const seeded = await directIpc('list_work_items_by_status', { status: 'in_progress' });
  const seededItem =
    seeded.ok === true && Array.isArray(seeded.value)
      ? seeded.value.find((item) => item.title === SEED_TITLE)
      : undefined;
  if (!seededItem) {
    throw new Error(`隔离数据中没有进行中的「${SEED_TITLE}」：${JSON.stringify(seeded)}`);
  }
  const itemId = seededItem.id;
  check('seed.inProgress', seededItem.lifecycleStatus === 'in_progress', seededItem.lifecycleStatus);

  await selectFilter('in_progress');
  await waitForRow(itemId);
  await screenshot('in-progress-filter.png');
  await openItem(itemId);
  let dialog = await readDialog();
  check(
    'firstPath.beforeAbandon',
    dialog?.open === true &&
      dialog.lifecycle === '进行中' &&
      dialog.historyEmpty === true &&
      dialog.actions.join(',') === 'complete,abandon',
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')} / ${dialog?.actions?.join(',')}`
  );
  await screenshot('in-progress-dialog.png');

  await installHistoryReadFault();
  await clickStatus('abandon', '放弃这项工作');
  await waitFor(
    `document.querySelector('[data-edit-lifecycle]')?.textContent.includes('已放弃') && document.querySelector('[data-history-error]') !== null`,
    12000,
    'abandoned state with injected history failure'
  );
  dialog = await readDialog();
  check(
    'a2.savedStatusShownBeforeHistory',
    dialog?.open === true &&
      dialog.lifecycle === '已放弃' &&
      dialog.actions.join(',') === 'restore' &&
      dialog.events.length === 0 &&
      dialog.historyError === true,
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')} / ${dialog?.actions?.join(',')}`
  );
  check(
    'a2.historyFailureExplainsSavedState',
    dialog?.historyErrorText.includes('状态已保存') === true &&
      dialog?.historyErrorText.includes('重读历史') === true,
    dialog?.historyErrorText
  );
  await waitFor(
    `document.querySelector(${JSON.stringify(`article[data-work-item-id="${itemId}"]`)}) === null`,
    12000,
    'item removed from current filter after abandon'
  );
  check(
    'a2.removedFromCurrentFilter',
    (await rowPresent(itemId)) === false,
    '原「进行中」筛选已移除该事项'
  );
  await screenshot('abandon-history-error.png');

  // 本轮定向：重读历史尚未返回时点击「恢复为待安排」，晚到的旧历史会盖掉刚显示的恢复
  // 记录。关闭错误注入后，先在动作前捕获真实历史响应；再在 IPC 传输层暂停这次重读，
  // 检查等待期间恢复按钮禁用、状态变更调用数为 0，最后才放行这份旧历史响应。
  await setHistoryReadFault(false);
  await captureStaleHistoryPayload(itemId);
  resetTransitionRequestCount();
  await armDelayedHistoryRead();
  const retried = await clickByText('[data-history-error]', '重读历史');
  check('a2.historyRetryClicked', retried === true);
  await waitForHeldHistoryRequest();
  await sleep(250);
  let duringRead = await readDialog();
  const statusCallsDuringRead = transitionRequestCount;
  check(
    'overlap.restoreDisabledDuringHistoryRead',
    duringRead?.open === true &&
      duringRead.historyLoading === true &&
      duringRead.restoreDisabled === true,
    `${duringRead?.lifecycle} / restoreDisabled=${duringRead?.restoreDisabled} / historyLoading=${duringRead?.historyLoading}`
  );
  check(
    'overlap.statusChangeCallsZeroDuringHistoryRead',
    statusCallsDuringRead === 0,
    `transition_work_item 调用数=${statusCallsDuringRead}`
  );
  const storedDuringRead = await directIpc('get_work_item', { id: itemId });
  check(
    'overlap.itemStillAbandonedDuringHistoryRead',
    duringRead?.lifecycle === '已放弃' &&
      storedDuringRead.ok === true &&
      storedDuringRead.value.lifecycleStatus === 'abandoned',
    `${duringRead?.lifecycle} / db=${storedDuringRead.ok ? storedDuringRead.value.lifecycleStatus : storedDuringRead.error}`
  );
  await scrollDialogToStatus();
  await screenshot('history-reread-waiting.png');

  // 同一事件循环内点击恢复时，disabled 属性可能还没刷新；直接向恢复按钮派发 click
  // 事件，验证 submitStatus 入口的 editHistoryLoading 守卫也会拦截这次状态操作。
  const guardedAttempt = await evaluate(`(() => {
    const dialog = document.querySelector('[data-edit-work-item-dialog]');
    const restore = dialog?.querySelector('[data-status-action="restore"]');
    if (!restore) return { dispatched: false };
    restore.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    return { dispatched: true };
  })()`);
  check('overlap.guardedEntryAttemptDispatched', guardedAttempt.dispatched === true);
  await sleep(250);
  const afterGuardedAttempt = await readDialog();
  const storedAfterGuardedAttempt = await directIpc('get_work_item', { id: itemId });
  check(
    'overlap.guardedStatusEntryBlocksDuringHistoryRead',
    transitionRequestCount === 0 &&
      afterGuardedAttempt?.lifecycle === '已放弃' &&
      storedAfterGuardedAttempt.ok === true &&
      storedAfterGuardedAttempt.value.lifecycleStatus === 'abandoned',
    `transition_work_item 调用数=${transitionRequestCount} / ${afterGuardedAttempt?.lifecycle} / db=${
      storedAfterGuardedAttempt.ok ? storedAfterGuardedAttempt.value.lifecycleStatus : storedAfterGuardedAttempt.error
    }`
  );

  await releaseDelayedHistoryRead();
  await waitFor(
    `(() => {
      const dialog = document.querySelector('[data-edit-work-item-dialog]');
      if (!dialog) return false;
      const text = (dialog.innerText || '').replace(/\\s+/g, ' ');
      return (
        dialog.querySelectorAll('[data-history-event]').length === 1 &&
        dialog.querySelector('[data-history-error]') === null &&
        !text.includes('正在读取状态历史')
      );
    })()`,
    20000,
    'delayed history re-read returned'
  );
  dialog = await readDialog();
  check(
    'overlap.historyAfterReturn',
    dialog?.open === true &&
      dialog.lifecycle === '已放弃' &&
      dialog.historyError === false &&
      dialog.events.join(',') === 'abandoned',
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );
  check(
    'overlap.restoreEnabledAfterHistoryRead',
    dialog?.restoreDisabled === false,
    `restoreDisabled=${dialog?.restoreDisabled}`
  );
  check(
    'a2.historyRetryShowsSingleAbandon',
    dialog?.open === true &&
      dialog.lifecycle === '已放弃' &&
      dialog.historyError === false &&
      dialog.events.join(',') === 'abandoned',
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );
  await restoreHistoryReadFault();

  dialog = await readDialog();
  check(
    'firstPath.abandoned',
    dialog?.open === true &&
      dialog.lifecycle === '已放弃' &&
      dialog.events.join(',') === 'abandoned' &&
      dialog.actions.join(',') === 'restore',
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')} / ${dialog?.actions?.join(',')}`
  );
  await screenshot('abandoned-dialog.png');
  await closeDialog();
  check('firstPath.leftInProgress', (await rowPresent(itemId)) === false);

  await selectFilter('abandoned');
  await waitForRow(itemId);
  await screenshot('abandoned-filter.png');
  await openItem(itemId);
  dialog = await readDialog();
  check(
    'firstPath.foundAbandoned',
    dialog?.open === true &&
      dialog.title === SEED_TITLE &&
      dialog.lifecycle === '已放弃' &&
      dialog.events.join(',') === 'abandoned' &&
      dialog.actions.join(',') === 'restore',
    `${dialog?.title} / ${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );

  await clickStatus('restore', '恢复为待安排');
  await waitFor(
    `document.querySelector('[data-edit-lifecycle]')?.textContent.includes('待安排') && document.querySelector('[data-restore-hint]') !== null && document.querySelectorAll('[data-history-event]').length === 2`,
    12000,
    'restored state and history'
  );
  dialog = await readDialog();
  check(
    'firstPath.restored',
    dialog?.open === true &&
      dialog.lifecycle === '待安排' &&
      dialog.events.join(',') === 'abandoned,restored' &&
      dialog.restoreHint.includes('重新安排后才参与自动排序'),
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')} / ${dialog?.restoreHint}`
  );
  await screenshot('restored-dialog.png');
  await closeDialog();
  await selectFilter('pending');
  await waitForRow(itemId);
  check('firstPath.backInPending', (await rowPresent(itemId)) === true);
  await screenshot('restored-pending.png');

  writeGuardedJson('expected.json', {
    itemId,
    title: SEED_TITLE,
    eventTypes: ['abandoned', 'restored']
  });
  writeReport();
}

async function restartRound() {
  await assertIsolatedDebugInstance();
  prepareEvidenceDirectory();
  const expected = JSON.parse(fs.readFileSync(expectedPath, 'utf8'));
  const itemId = expected.itemId;

  const stored = await directIpc('get_work_item', { id: itemId });
  check(
    'restart.status',
    stored.ok === true &&
      stored.value.lifecycleStatus === 'pending' &&
      stored.value.title === expected.title,
    stored.ok ? `${stored.value.lifecycleStatus} / ${stored.value.title}` : stored.error
  );
  const history = await directIpc('list_work_item_history', { id: itemId });
  const storedEvents = Array.isArray(history.value)
    ? history.value.map((row) => row.eventType).join(',')
    : history.error;
  check('restart.history', history.ok === true && storedEvents === 'abandoned,restored', storedEvents);

  await openPendingView();
  await waitForRow(itemId);
  await openItem(itemId);
  let dialog = await readDialog();
  check(
    'restart.dialog',
    dialog?.lifecycle === '待安排' &&
      dialog.events.join(',') === 'abandoned,restored' &&
      dialog.restoreHint.includes('重新安排后才参与自动排序'),
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );
  await screenshot('after-restart-dialog.png');

  // A1：编辑字段不改变状态，也不追加状态历史。
  await setTitle(EDITED_TITLE);
  check('edit.saved', (await clickByText('[data-edit-work-item-dialog]', '保存')) === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    12000,
    'dialog closed after save'
  );
  await waitForRow(itemId);
  await openItem(itemId);
  dialog = await readDialog();
  check(
    'edit.keepsStatusAndHistory',
    dialog?.title === EDITED_TITLE &&
      dialog.lifecycle === '待安排' &&
      dialog.events.join(',') === 'abandoned,restored',
    `${dialog?.title} / ${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );
  await screenshot('edit-keeps-status.png');

  // A1/A2：明确完成；完成后的记录在「已完成」筛选仍能找到并查看三条历史。
  await clickStatus('complete', '确认完成');
  await waitFor(
    `document.querySelector('[data-edit-lifecycle]')?.textContent.includes('已完成') && document.querySelectorAll('[data-history-event]').length === 3`,
    12000,
    'completed state and history'
  );
  dialog = await readDialog();
  check(
    'complete.explicit',
    dialog?.open === true &&
      dialog.lifecycle === '已完成' &&
      dialog.events.join(',') === 'abandoned,restored,completed' &&
      dialog.actions.length === 0,
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')} / ${dialog?.actions?.join(',')}`
  );
  await screenshot('completed-dialog.png');
  await closeDialog();
  check('complete.leftPending', (await rowPresent(itemId)) === false);

  await selectFilter('completed');
  await waitForRow(itemId);
  await openItem(itemId);
  dialog = await readDialog();
  check(
    'completed.findableWithHistory',
    dialog?.open === true &&
      dialog.lifecycle === '已完成' &&
      dialog.events.join(',') === 'abandoned,restored,completed',
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );
  await screenshot('completed-filter.png');
  await closeDialog();

  // A1：非法动作、非法筛选状态都由 Core 拒绝，不写历史。
  const skip = await directIpc('transition_work_item', { input: { id: itemId, action: 'skip' } });
  check(
    'reject.invalidAction',
    skip.ok === false && String(skip.error).includes('work-item-status-transition-invalid'),
    String(skip.error).slice(0, 120)
  );
  const repeat = await directIpc('transition_work_item', { input: { id: itemId, action: 'complete' } });
  check(
    'reject.repeatComplete',
    repeat.ok === false && String(repeat.error).includes('work-item-status-transition-invalid'),
    String(repeat.error).slice(0, 120)
  );
  const invalidFilter = await directIpc('list_work_items_by_status', { status: 'skipped' });
  check(
    'reject.invalidFilter',
    invalidFilter.ok === false && String(invalidFilter.error).includes('work-item-status-invalid'),
    String(invalidFilter.error).slice(0, 120)
  );
  const afterRejects = await directIpc('list_work_item_history', { id: itemId });
  check(
    'reject.historyUnchanged',
    afterRejects.ok === true &&
      afterRejects.value.map((row) => row.eventType).join(',') === 'abandoned,restored,completed'
  );

  // A4：多项目批量创建在副本流转后重试，仍返回原批次、原副本 ID 和副本已保存状态。
  const projectA = await directIpc('create_project', { input: { name: '虚构甲项目' } });
  const projectB = await directIpc('create_project', { input: { name: '虚构乙项目' } });
  if (!projectA.ok || !projectB.ok) {
    throw new Error(`创建项目失败：${projectA.error || projectB.error}`);
  }
  const batchTitle = '虚构批量状态副本';
  const requestId = randomUUID();
  const projectIds = [projectA.value.id, projectB.value.id];
  const first = await directIpc('create_work_item_copies', {
    input: { requestId, title: batchTitle, projectIds }
  });
  if (!first.ok) {
    throw new Error(`批量创建失败：${first.error}`);
  }
  const originalIds = first.value.workItems.map((item) => item.id);
  check(
    'batch.firstPending',
    first.value.groupId === requestId &&
      first.value.workItems.length === 2 &&
      first.value.workItems.every((item) => item.lifecycleStatus === 'pending'),
    first.value.workItems.map((item) => item.lifecycleStatus).join(',')
  );
  const abandonedCopy = await directIpc('transition_work_item', {
    input: { id: originalIds[0], action: 'abandon' }
  });
  check(
    'batch.copyAbandoned',
    abandonedCopy.ok === true && abandonedCopy.value.lifecycleStatus === 'abandoned',
    abandonedCopy.ok ? abandonedCopy.value.lifecycleStatus : abandonedCopy.error
  );
  const retried = await directIpc('create_work_item_copies', {
    input: { requestId, title: batchTitle, projectIds }
  });
  check(
    'batch.retryKeepsIdsAndStatus',
    retried.ok === true &&
      retried.value.groupId === requestId &&
      retried.value.workItems.map((item) => item.id).join(',') === originalIds.join(',') &&
      retried.value.workItems[0].lifecycleStatus === 'abandoned' &&
      retried.value.workItems[1].lifecycleStatus === 'pending',
    retried.ok
      ? retried.value.workItems.map((item) => `${item.id}:${item.lifecycleStatus}`).join(',')
      : retried.error
  );
  const batchHistory = await directIpc('list_work_item_history', { id: originalIds[0] });
  check(
    'batch.abandonHistoryKept',
    batchHistory.ok === true &&
      batchHistory.value.map((row) => row.eventType).join(',') === 'abandoned' &&
      batchHistory.value[0].oldStatus === 'pending' &&
      batchHistory.value[0].newStatus === 'abandoned'
  );

  writeGuardedJson('expected-final.json', {
    itemId,
    title: EDITED_TITLE,
    eventTypes: ['abandoned', 'restored', 'completed'],
    batch: { requestId, title: batchTitle, projectIds, ids: originalIds }
  });
  writeReport();
}

async function finalRestartRound() {
  await assertIsolatedDebugInstance();
  prepareEvidenceDirectory();
  const expected = JSON.parse(fs.readFileSync(expectedFinalPath, 'utf8'));
  const itemId = expected.itemId;

  const stored = await directIpc('get_work_item', { id: itemId });
  check(
    'final.status',
    stored.ok === true &&
      stored.value.lifecycleStatus === 'completed' &&
      stored.value.title === expected.title,
    stored.ok ? `${stored.value.lifecycleStatus} / ${stored.value.title}` : stored.error
  );
  const history = await directIpc('list_work_item_history', { id: itemId });
  const storedEvents = Array.isArray(history.value)
    ? history.value.map((row) => row.eventType).join(',')
    : history.error;
  check('final.history', history.ok === true && storedEvents === 'abandoned,restored,completed', storedEvents);
  const pendingItems = await directIpc('list_pending_work_items');
  check(
    'final.absentFromPending',
    pendingItems.ok === true && pendingItems.value.every((item) => item.id !== itemId)
  );

  await openPendingView();
  check('final.notInPendingList', (await rowPresent(itemId)) === false);
  await selectFilter('completed');
  await waitForRow(itemId);
  await openItem(itemId);
  const dialog = await readDialog();
  check(
    'final.completedFilterHistory',
    dialog?.open === true &&
      dialog.lifecycle === '已完成' &&
      dialog.events.join(',') === 'abandoned,restored,completed',
    `${dialog?.lifecycle} / ${dialog?.events?.join(',')}`
  );
  await screenshot('final-restart.png');
  await closeDialog();

  const retried = await directIpc('create_work_item_copies', {
    input: {
      requestId: expected.batch.requestId,
      title: expected.batch.title,
      projectIds: expected.batch.projectIds
    }
  });
  check(
    'final.batchRetry',
    retried.ok === true &&
      retried.value.groupId === expected.batch.requestId &&
      retried.value.workItems.map((item) => item.id).join(',') === expected.batch.ids.join(',') &&
      retried.value.workItems[0].lifecycleStatus === 'abandoned' &&
      retried.value.workItems[1].lifecycleStatus === 'pending',
    retried.ok
      ? retried.value.workItems.map((item) => `${item.id}:${item.lifecycleStatus}`).join(',')
      : retried.error
  );

  writeReport();
}

try {
  await send('Runtime.enable');
  await send('Page.enable');
  if (mode === 'first') {
    await firstPath();
  } else if (mode === 'restart') {
    await restartRound();
  } else {
    await finalRestartRound();
  }
} catch (error) {
  console.error(error);
  try {
    if (isolatedInstanceConfirmed) {
      await screenshot('failure.png');
    }
  } catch (shotError) {
    console.error(shotError);
  }
  if (isolatedInstanceConfirmed) {
    checks.push({ name: 'run.exception', pass: false, detail: String(error?.message || error) });
    writeReport();
  }
  process.exitCode = 1;
} finally {
  socket.close();
}
