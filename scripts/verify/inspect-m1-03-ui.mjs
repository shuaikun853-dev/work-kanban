/**
 * M1-03 轻量子任务检查（真实 Debug 界面 + 真实 IPC + 真实 SQLite）。
 *
 * 前提：
 * - Debug 进程已用 `WORKMANAGER_TEST_PORTABLE_ROOT=<D 盘隔离目录>` 启动，且
 *   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`；
 * - 首次启动前，同一隔离目录已由 `seed-m1-03-schema7.py` 创建 schema 7 数据库，
 *   其中包含一条带两条状态历史的旧工作事项和多项目批量副本。应用启动时按顺序执行
 *   0008～0015 migration（0008 为子任务 migration），本脚本先验证旧事项升级后仍能打开和历史可读。
 *
 * 用法：
 *   node scripts/verify/inspect-m1-03-ui.mjs <port> <existingOutputDir>
 *   node scripts/verify/inspect-m1-03-ui.mjs <port> <existingOutputDir> --restart
 *
 * `<existingOutputDir>` 必须是已准备好的隔离 UAT 目录，且已由
 * `seed-m1-03-schema7.py` 创建 schema 7 数据库。本脚本不创建输出目录：先通过
 * `guard-t1-04-path.ps1` 的 test-root / uat-root 原生校验，再进入 CDP、IPC 和写入步骤。
 * 目录缺失、越出测试根或身份不符时退出码 2，且不产生任何写入。
 *
 * 第一轮：A1 新增/勾选/取消/删除子任务并查看完成情况；A1 归属校验用同一批量创建的
 * 两份副本传错父事项 ID，确认勾选和删除均被拒绝且两份副本读回不变；A2 全部勾选不改变
 * 父事项状态且不写历史，多项目副本的子任务互相隔离；A3 组字期间回车不新增，选词完成
 * 后普通回车只新增一条中文子任务；A4 同一事项查看编辑字段、放弃、恢复，状态历史按
 * 顺序显示。`--restart`：退出重开后读回子任务、勾选状态、完成情况、字段、历史和多项目
 * 副本独立性。
 *
 * 创建证据目录、写截图和写 JSON 之前，必须通过 `guard-t1-04-path.ps1`。
 * 截图使用独占创建。路径越界或实例不符时退出码 2。
 */

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const port = Number(process.argv[2] ?? '9348');
const outputDir = process.argv[3] ?? '';
const restartMode = process.argv.includes('--restart');
const TEST_ROOT = 'D:\\WorkManager-test-data';
const OLD_ITEM_ID = '33333333-3333-4333-8333-333333333333';
const COPY_A_ID = '55555555-5555-4555-8555-555555555555';
const COPY_B_ID = '66666666-6666-4666-8666-666666666666';
const OLD_ITEM_TITLE = '旧版虚构工作（升级前）';
const SINGLE_TITLE = 'M1-03 虚构子任务验收事项';
const EDITED_DESCRIPTION = 'M1-03 虚构编辑描述';
const EDITED_LINK = 'https://example.test/m1-03';
const SUBTASK_ONE = '核对虚构子任务甲';
const SUBTASK_TWO = '核对虚构子任务乙';
const IME_SUBTASK = '确认后的中文子任务';
const COPY_SUBTASK = '只属于甲副本的虚构子任务';
const OWNERSHIP_SUBTASK = '只属于乙副本的虚构子任务';
const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const guardScript = path.join(scriptDir, 'guard-t1-04-path.ps1');
const evidenceDir = path.join(outputDir, 'evidence');
const expectedPath = path.join(evidenceDir, 'expected.json');
const SCREENSHOT_NAMES = new Set([
  'old-item-upgraded.png',
  'subtasks-added.png',
  'subtasks-all-complete.png',
  'subtasks-after-delete.png',
  'stage-path-history.png',
  'copies-independent.png',
  'a3-ime-subtask.png',
  'after-restart.png',
  'failure.png'
]);
const JSON_NAMES = new Set(['m1-03-ui.json', 'm1-03-ui-restart.json', 'expected.json']);

function failClosed(message) {
  console.error(message);
  process.exit(2);
}

function decodeGuardText(value) {
  if (typeof value !== 'string' || !value.includes('\u0000')) {
    return value ?? '';
  }
  return Buffer.from(value, 'utf8').toString('utf16le');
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
  if (!outputDir) {
    failClosed('缺少已准备好的隔离输出目录。用法：node inspect-m1-03-ui.mjs <port> <existingOutputDir>。已在写入前停止。');
  }
  guard('test-root', { Path: TEST_ROOT });
  // uat-root 同时要求目录已存在、位于测试根内且身份可核验；这里不再创建目录。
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

function assertScreenshotTarget(filePath) {
  guard('uat-root', { Path: outputDir });
  guard('screenshot-file', { UatRoot: outputDir, Path: filePath });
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
socket.addEventListener('message', (event) => {
  let message;
  try {
    message = JSON.parse(event.data);
  } catch {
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
  assertScreenshotTarget(filePath);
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

async function openPending() {
  await waitFor(
    `document.querySelector('.app-shell') !== null && document.querySelector('nav.sidebar') !== null`,
    20000,
    'app shell'
  );
  check('nav.today', (await clickByText('nav.sidebar', '今日工作')) === true);
  await waitFor(`(document.querySelector('h1') || {}).textContent === '今日工作'`, 8000, 'today page');
  check('view.pending', (await clickByText('.view-switcher', '待安排')) === true);
  await waitFor(
    `document.querySelector('[data-pending-list]') !== null || document.querySelector('.empty-state, [role="status"]') !== null`,
    15000,
    'pending settled'
  );
}

async function readDialog() {
  return evaluate(`(() => {
    const dialog = document.querySelector('[data-edit-work-item-dialog]');
    if (!dialog) return null;
    const value = (name) => {
      const element = dialog.querySelector('[data-edit-field="' + name + '"]');
      return element ? element.value : null;
    };
    const error = dialog.querySelector('[data-edit-error]');
    return {
      open: dialog.open === true,
      id: dialog.getAttribute('data-work-item-id'),
      title: value('title'),
      project: value('project'),
      importance: value('importance'),
      urgency: value('urgency'),
      dueDate: value('dueDate'),
      description: value('description'),
      workLink: value('workLink'),
      lifecycle: ((dialog.querySelector('[data-edit-lifecycle]') || {}).textContent || '').trim(),
      error: error ? error.innerText.replace(/\\s+/g, ' ').trim() : null
    };
  })()`);
}

async function readSubtasks() {
  return evaluate(`(() => {
    const section = document.querySelector('[data-subtask-section]');
    if (!section) return null;
    const summary = (section.querySelector('[data-subtask-summary]') || {}).textContent || '';
    const error = section.querySelector('[data-subtask-error]');
    const rows = Array.from(section.querySelectorAll('[data-subtask-id]')).map((row) => {
      const box = row.querySelector('input[type="checkbox"]');
      return {
        id: row.getAttribute('data-subtask-id'),
        title: ((row.querySelector('.subtask-title') || {}).textContent || '').trim(),
        completed: row.getAttribute('data-subtask-completed') === 'true',
        checked: box ? box.checked === true : null
      };
    });
    return {
      summary: summary.replace(/\\s+/g, ' ').trim(),
      rows,
      empty: section.querySelector('[data-subtask-empty]') !== null,
      loading: section.querySelector('[data-subtask-loading]') !== null,
      error: error ? error.innerText.replace(/\\s+/g, ' ').trim() : null
    };
  })()`);
}

async function readHistory() {
  return evaluate(`(() => {
    const list = document.querySelector('[data-history-list]');
    const empty = document.querySelector('[data-history-empty]');
    const error = document.querySelector('[data-history-error]');
    return {
      events: list
        ? Array.from(list.querySelectorAll('li')).map((row) => ({
            event: row.getAttribute('data-history-event'),
            text: (row.textContent || '').replace(/\\s+/g, ' ').trim()
          }))
        : [],
      empty: empty !== null,
      error: error ? error.innerText.replace(/\\s+/g, ' ').trim() : null
    };
  })()`);
}

async function openEdit(workItemId) {
  const opened = await evaluate(`(() => {
    const row = document.querySelector('[data-edit-work-item="' + ${JSON.stringify(workItemId)} + '"]');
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
    `document.querySelector('[data-edit-work-item-dialog][open]') !== null && document.querySelector('[data-edit-field="title"]') !== null`,
    12000,
    'edit dialog fields'
  );
  await waitFor(
    `(() => {
      const section = document.querySelector('[data-subtask-section]');
      return section !== null && section.querySelector('[data-subtask-loading]') === null;
    })()`,
    12000,
    'subtasks loaded'
  );
}

async function closeDialog() {
  let closed = await clickByText('[data-edit-work-item-dialog]', '关闭');
  if (!closed) {
    // 子任务操作后的同一渲染帧可能仍处于 busy；短暂等待后重试一次。
    await sleep(250);
    closed = await clickByText('[data-edit-work-item-dialog]', '关闭');
  }
  check('dialog.close', closed === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    8000,
    'dialog closed'
  );
}

/** 等待子任务行操作解除 busy，避免连续点击时命中 disabled 控件。 */
async function waitForSubtaskIdle() {
  await waitFor(
    `(() => {
      const rows = Array.from(document.querySelectorAll('[data-subtask-id]'));
      if (rows.length === 0) {
        const input = document.querySelector('[data-subtask-input]');
        return input !== null && !input.disabled;
      }
      return rows.every((row) => {
        const box = row.querySelector('input[type="checkbox"]');
        const remove = row.querySelector('[data-subtask-delete]');
        return box !== null && !box.disabled && remove !== null && !remove.disabled;
      });
    })()`,
    10000,
    'subtask rows idle'
  );
}

async function setField(name, value) {
  await evaluate(`(() => {
    const element = document.querySelector('[data-edit-field="' + ${JSON.stringify(name)} + '"]');
    if (!element) return false;
    element.focus();
    element.value = ${JSON.stringify(value)};
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
}

async function addSubtask(title) {
  await evaluate(`(() => {
    const input = document.querySelector('[data-subtask-input]');
    if (!input) return false;
    input.focus();
    input.value = ${JSON.stringify(title)};
    input.dispatchEvent(new Event('input', { bubbles: true }));
    return true;
  })()`);
  await waitFor(
    `(() => {
      const section = document.querySelector('[data-subtask-section]');
      if (!section) return false;
      const button = Array.from(section.querySelectorAll('button')).find((item) =>
        (item.textContent || '').trim() === '添加'
      );
      return button !== undefined && !button.disabled;
    })()`,
    6000,
    'add subtask enabled'
  );
  return clickByText('[data-subtask-section]', '添加');
}

async function toggleSubtask(id, completed) {
  return evaluate(`(() => {
    const row = document.querySelector('[data-subtask-id="' + ${JSON.stringify(id)} + '"]');
    if (!row) return false;
    const box = row.querySelector('input[type="checkbox"]');
    if (!box || box.disabled) return false;
    if (box.checked !== ${completed}) {
      box.click();
    }
    return true;
  })()`);
}

async function deleteSubtask(id) {
  return evaluate(`(() => {
    const row = document.querySelector('[data-subtask-id="' + ${JSON.stringify(id)} + '"]');
    if (!row) return false;
    const button = row.querySelector('[data-subtask-delete]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

function ipcErrorCode(result) {
  if (!result || result.ok !== false || typeof result.error !== 'string') {
    return null;
  }
  try {
    const payload = JSON.parse(result.error);
    return payload && typeof payload.code === 'string' ? payload.code : null;
  } catch {
    return null;
  }
}

/**
 * 在子任务输入框上派发回车。isComposing=true 时模拟中文输入法组字中的回车：
 * 派发 isComposing=true 的合成 keydown，期望 handler 不添加，随后触发 compositionend
 * 完成选词。合成事件没有真实输入法的候选词默认动作，因此这里只证明 handler 未调用
 * preventDefault，不能替代真实物理输入法验收。
 */
async function dispatchSubtaskEnter(title, isComposing) {
  return evaluate(`(() => {
    const input = document.querySelector('[data-subtask-input]');
    if (!input) return null;
    input.focus();
    if (${isComposing}) {
      input.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, data: '' }));
    }
    input.value = ${JSON.stringify(title)};
    input.dispatchEvent(new Event('input', { bubbles: true }));
    const event = new KeyboardEvent('keydown', {
      key: 'Enter',
      code: 'Enter',
      keyCode: 13,
      which: 13,
      bubbles: true,
      cancelable: true,
      composed: true,
      isComposing: ${isComposing}
    });
    input.dispatchEvent(event);
    if (${isComposing}) {
      input.dispatchEvent(new CompositionEvent('compositionend', {
        bubbles: true,
        data: ${JSON.stringify(title)}
      }));
    }
    return { defaultPrevented: event.defaultPrevented };
  })()`);
}

async function assertIsolatedDebugInstance() {
  await waitFor(
    `typeof window.__TAURI_INTERNALS__?.invoke === 'function'`,
    20000,
    'tauri invoke'
  );
  const health = await directIpc('get_database_health');
  if (!health || health.ok !== true || !health.value || typeof health.value !== 'object') {
    failClosed('无法读取数据库健康信息，不能确认 Debug 实例。已在创建测试数据和写入前停止。');
  }
  if (health.value.runtimeMode !== 'debug-test') {
    failClosed('连接的不是 Debug 测试实例。已在创建测试数据和写入前停止。');
  }
  if (typeof health.value.dataRoot !== 'string' || typeof health.value.databasePath !== 'string') {
    failClosed('数据库健康信息缺少数据根目录或数据库路径。已在创建测试数据和写入前停止。');
  }
  if (health.value.database?.schemaVersion !== 15) {
    failClosed(`数据库不是 schema 15：${health.value.database?.schemaVersion}。已停止。`);
  }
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
}

function writeReport() {
  if (!isolatedInstanceConfirmed) {
    failClosed('尚未确认 Debug 实例与隔离数据库，拒绝写入检查结果。');
  }
  const report = {
    generatedAt: new Date().toISOString(),
    restartMode,
    port,
    pass: checks.every((item) => item.pass),
    checks
  };
  const reportName = restartMode ? 'm1-03-ui-restart.json' : 'm1-03-ui.json';
  writeGuardedJson(reportName, report);
  console.log(`M1-03 UI ${report.pass ? 'PASS' : 'FAIL'} checks=${checks.length}`);
  if (!report.pass) {
    process.exitCode = 1;
  }
}

async function firstRound() {
  await openPending();
  await waitFor(
    `document.querySelector(${JSON.stringify(`[data-edit-work-item="${OLD_ITEM_ID}"]`)}) !== null`,
    15000,
    'old upgraded row visible'
  );

  // A3 升级部分：schema 7 旧事项在 migration 8 后仍可打开，历史可读，子任务为空。
  await openEdit(OLD_ITEM_ID);
  let dialog = await readDialog();
  check('a3.old.title', dialog.title === OLD_ITEM_TITLE, dialog.title);
  check('a3.old.lifecycle', dialog.lifecycle === '待安排', dialog.lifecycle);
  check('a3.old.importance', dialog.importance === '3', dialog.importance);
  check('a3.old.urgency', dialog.urgency === '2', dialog.urgency);
  check('a3.old.dueDate', dialog.dueDate === '2026-12-31', dialog.dueDate);
  check('a3.old.description', dialog.description === '升级前的虚构描述', dialog.description);
  check('a3.old.workLink', dialog.workLink === 'https://example.test/upgrade', dialog.workLink);
  let subtasks = await readSubtasks();
  check('a3.old.subtasksEmpty', subtasks.rows.length === 0 && subtasks.summary === '已完成 0 / 0', subtasks.summary);
  let history = await readHistory();
  check(
    'a3.old.historyOrder',
    history.events.map((row) => row.event).join(',') === 'abandoned,restored',
    history.events.map((row) => row.event).join(',')
  );
  await screenshot('old-item-upgraded.png');
  await closeDialog();

  // 新建一条普通事项，用于 A1 / A2 / A4。
  const single = await directIpc('create_work_item', {
    input: { title: SINGLE_TITLE, projectId: null }
  });
  check('setup.single', single.ok === true && single.value.title === SINGLE_TITLE, single.ok ? '' : single.error);
  if (!single.ok) {
    throw new Error('单条事项创建失败');
  }
  await evaluate('location.reload()');
  await openPending();
  await waitFor(
    `document.querySelector(${JSON.stringify(`[data-edit-work-item="${single.value.id}"]`)}) !== null`,
    15000,
    'single row visible'
  );

  await openEdit(single.value.id);
  subtasks = await readSubtasks();
  check('a1.empty', subtasks.rows.length === 0 && subtasks.summary === '已完成 0 / 0', subtasks.summary);

  check('a1.addFirst', (await addSubtask(SUBTASK_ONE)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 1`,
    10000,
    'first subtask row'
  );
  await waitForSubtaskIdle();
  check('a1.addSecond', (await addSubtask(SUBTASK_TWO)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 2`,
    10000,
    'second subtask row'
  );
  await waitForSubtaskIdle();

  subtasks = await readSubtasks();
  check(
    'a1.order',
    subtasks.rows.map((row) => row.title).join('|') === `${SUBTASK_ONE}|${SUBTASK_TWO}`,
    subtasks.rows.map((row) => row.title).join('|')
  );
  check('a1.summaryInitial', subtasks.summary === '已完成 0 / 2', subtasks.summary);
  const firstId = subtasks.rows[0]?.id;
  const secondId = subtasks.rows[1]?.id;
  await screenshot('subtasks-added.png');

  check('a1.checkFirst', (await toggleSubtask(firstId, true)) === true);
  await waitFor(
    `(document.querySelector('[data-subtask-summary]') || {}).textContent.replace(/\\s+/g, ' ').trim() === '已完成 1 / 2'`,
    10000,
    'summary one of two'
  );
  await waitForSubtaskIdle();
  check('a1.checkSecond', (await toggleSubtask(secondId, true)) === true);
  await waitFor(
    `(document.querySelector('[data-subtask-summary]') || {}).textContent.replace(/\\s+/g, ' ').trim() === '已完成 2 / 2'`,
    10000,
    'summary two of two'
  );
  await waitForSubtaskIdle();
  await screenshot('subtasks-all-complete.png');

  // A2：全部勾选时父事项仍是待安排，状态历史不新增。
  dialog = await readDialog();
  check('a2.parentStatus', dialog.lifecycle === '待安排', dialog.lifecycle);
  history = await readHistory();
  check('a2.noHistory', history.events.length === 0 && history.empty, String(history.events.length));

  // A1：取消勾选第一条，再删除它，留下已勾选的第二条供重启读回。
  check('a1.uncheckFirst', (await toggleSubtask(firstId, false)) === true);
  await waitFor(
    `(document.querySelector('[data-subtask-summary]') || {}).textContent.replace(/\\s+/g, ' ').trim() === '已完成 1 / 2'`,
    10000,
    'summary after uncheck'
  );
  await waitForSubtaskIdle();
  check('a1.deleteFirst', (await deleteSubtask(firstId)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 1`,
    10000,
    'one subtask after delete'
  );
  await waitForSubtaskIdle();
  subtasks = await readSubtasks();
  check(
    'a1.afterDelete',
    subtasks.rows.length === 1 &&
      subtasks.rows[0].title === SUBTASK_TWO &&
      subtasks.rows[0].completed === true &&
      subtasks.rows[0].checked === true &&
      subtasks.summary === '已完成 1 / 1',
    `${subtasks.summary} ${JSON.stringify(subtasks.rows.map((row) => [row.title, row.completed]))}`
  );
  await screenshot('subtasks-after-delete.png');

  // A3：组字期间的回车不添加；选词完成后的普通回车只新增一条中文子任务。
  // Tauri 的 __TAURI_INTERNALS__.invoke 在 WebView2 中不可写，无法安全包裹计数；
  // 这里用后端清单读写和事件默认行为共同证明“组字回车未新增，普通回车只新增一条”。
  const composingEnter = await dispatchSubtaskEnter(IME_SUBTASK, true);
  await sleep(500);
  const composingBackend = await directIpc('list_subtasks', { id: single.value.id });
  subtasks = await readSubtasks();
  check(
    'a3.composingDefaultNotPrevented',
    composingEnter !== null && composingEnter.defaultPrevented === false,
    JSON.stringify(composingEnter)
  );
  check(
    'a3.composingNoBackendWrite',
    composingBackend.ok === true &&
      Array.isArray(composingBackend.value) &&
      composingBackend.value.length === 1 &&
      !composingBackend.value.some((row) => row.title === IME_SUBTASK),
    JSON.stringify(composingBackend)
  );
  check(
    'a3.composingRowsUnchanged',
    subtasks.rows.length === 1 && subtasks.summary === '已完成 1 / 1',
    `${subtasks.summary} rows=${subtasks.rows.length}`
  );

  const normalEnter = await dispatchSubtaskEnter(IME_SUBTASK, false);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 2`,
    10000,
    'IME confirmed subtask row'
  );
  await waitForSubtaskIdle();
  const normalBackend = await directIpc('list_subtasks', { id: single.value.id });
  subtasks = await readSubtasks();
  check(
    'a3.normalDefaultPrevented',
    normalEnter !== null && normalEnter.defaultPrevented === true,
    JSON.stringify(normalEnter)
  );
  check(
    'a3.normalSingleBackendWrite',
    normalBackend.ok === true &&
      Array.isArray(normalBackend.value) &&
      normalBackend.value.length === 2 &&
      normalBackend.value.filter((row) => row.title === IME_SUBTASK).length === 1,
    JSON.stringify(normalBackend)
  );
  check(
    'a3.normalChineseTitle',
    subtasks.rows.length === 2 && subtasks.rows[1].title === IME_SUBTASK,
    JSON.stringify(subtasks.rows.map((row) => row.title))
  );
  await screenshot('a3-ime-subtask.png');
  const imeSubtaskId = subtasks.rows[1]?.id;
  check('a3.cleanupDelete', (await deleteSubtask(imeSubtaskId)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 1`,
    10000,
    'one subtask after IME cleanup'
  );
  await waitForSubtaskIdle();

  // A4：查看并编辑字段，再放弃、恢复为待安排，确认历史顺序。
  await setField('importance', '4');
  await setField('urgency', '2');
  await setField('dueDate', '2026-12-31');
  await setField('description', EDITED_DESCRIPTION);
  await setField('workLink', EDITED_LINK);
  check('a4.save', (await clickByText('[data-edit-work-item-dialog]', '保存')) === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    12000,
    'dialog closed after save'
  );
  await waitFor(
    `document.querySelector(${JSON.stringify(`[data-edit-work-item="${single.value.id}"]`)}) !== null`,
    12000,
    'row after save'
  );

  await openEdit(single.value.id);
  dialog = await readDialog();
  check('a4.importance', dialog.importance === '4', dialog.importance);
  check('a4.urgency', dialog.urgency === '2', dialog.urgency);
  check('a4.dueDate', dialog.dueDate === '2026-12-31', dialog.dueDate);
  check('a4.description', dialog.description === EDITED_DESCRIPTION, dialog.description);
  check('a4.workLink', dialog.workLink === EDITED_LINK, dialog.workLink);
  check('a4.statusBefore', dialog.lifecycle === '待安排', dialog.lifecycle);

  check('a4.abandon', (await clickByText('[data-status-actions]', '放弃这项工作')) === true);
  await waitFor(
    `(document.querySelector('[data-edit-lifecycle]') || {}).textContent.trim() === '已放弃'`,
    12000,
    'abandoned status'
  );
  await waitFor(
    `document.querySelectorAll('[data-history-list] li').length === 1`,
    12000,
    'abandon history'
  );
  check('a4.restore', (await clickByText('[data-status-actions]', '恢复为待安排')) === true);
  await waitFor(
    `(document.querySelector('[data-edit-lifecycle]') || {}).textContent.trim() === '待安排'`,
    12000,
    'restored status'
  );
  await waitFor(
    `document.querySelectorAll('[data-history-list] li').length === 2`,
    12000,
    'restore history'
  );
  history = await readHistory();
  check(
    'a4.historyOrder',
    history.events.map((row) => row.event).join(',') === 'abandoned,restored',
    history.events.map((row) => row.event).join(',')
  );
  subtasks = await readSubtasks();
  check(
    'a4.subtasksKept',
    subtasks.rows.length === 1 &&
      subtasks.rows[0].title === SUBTASK_TWO &&
      subtasks.rows[0].completed === true,
    JSON.stringify(subtasks.rows.map((row) => [row.title, row.completed]))
  );
  await screenshot('stage-path-history.png');
  await closeDialog();

  // A1：同一批次两份虚构副本。子任务在乙副本，传甲副本的父事项 ID 必须被拒绝。
  await openEdit(COPY_B_ID);
  subtasks = await readSubtasks();
  check('a2.copyB.emptyBefore', subtasks.rows.length === 0, String(subtasks.rows.length));
  check('a1.copyB.add', (await addSubtask(OWNERSHIP_SUBTASK)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 1`,
    10000,
    'copy B ownership subtask row'
  );
  await waitForSubtaskIdle();
  subtasks = await readSubtasks();
  const ownershipSubtaskId = subtasks.rows[0]?.id;
  const copyAListBefore = await directIpc('list_subtasks', { id: COPY_A_ID });
  const copyBListBefore = await directIpc('list_subtasks', { id: COPY_B_ID });
  const wrongParentToggle = await directIpc('set_subtask_completed', {
    input: { workItemId: COPY_A_ID, id: ownershipSubtaskId, completed: true }
  });
  check(
    'a1.wrongParentToggleRejected',
    ipcErrorCode(wrongParentToggle) === 'subtask-not-found',
    wrongParentToggle.ok ? 'unexpected success' : wrongParentToggle.error
  );
  const wrongParentDelete = await directIpc('delete_subtask', {
    input: { workItemId: COPY_A_ID, id: ownershipSubtaskId }
  });
  check(
    'a1.wrongParentDeleteRejected',
    ipcErrorCode(wrongParentDelete) === 'subtask-not-found',
    wrongParentDelete.ok ? 'unexpected success' : wrongParentDelete.error
  );
  const copyAListAfter = await directIpc('list_subtasks', { id: COPY_A_ID });
  const copyBListAfter = await directIpc('list_subtasks', { id: COPY_B_ID });
  check(
    'a1.wrongParentReadbackUnchanged',
    copyAListBefore.ok === true &&
      copyBListBefore.ok === true &&
      copyAListAfter.ok === true &&
      copyBListAfter.ok === true &&
      JSON.stringify(copyAListAfter.value) === JSON.stringify(copyAListBefore.value) &&
      JSON.stringify(copyBListAfter.value) === JSON.stringify(copyBListBefore.value),
    `${JSON.stringify(copyAListAfter)} ${JSON.stringify(copyBListAfter)}`
  );

  check('a1.correctParentCheck', (await toggleSubtask(ownershipSubtaskId, true)) === true);
  await waitFor(
    `(document.querySelector('[data-subtask-summary]') || {}).textContent.replace(/\\s+/g, ' ').trim() === '已完成 1 / 1'`,
    10000,
    'copy B checked with correct parent'
  );
  await waitForSubtaskIdle();
  const copyBChecked = await directIpc('list_subtasks', { id: COPY_B_ID });
  check(
    'a1.correctParentCheckBackend',
    copyBChecked.ok === true &&
      Array.isArray(copyBChecked.value) &&
      copyBChecked.value.length === 1 &&
      copyBChecked.value[0].isCompleted === true,
    JSON.stringify(copyBChecked)
  );

  check('a1.correctParentUncheck', (await toggleSubtask(ownershipSubtaskId, false)) === true);
  await waitFor(
    `(document.querySelector('[data-subtask-summary]') || {}).textContent.replace(/\\s+/g, ' ').trim() === '已完成 0 / 1'`,
    10000,
    'copy B unchecked with correct parent'
  );
  await waitForSubtaskIdle();
  const copyBUnchecked = await directIpc('list_subtasks', { id: COPY_B_ID });
  check(
    'a1.correctParentUncheckBackend',
    copyBUnchecked.ok === true &&
      Array.isArray(copyBUnchecked.value) &&
      copyBUnchecked.value.length === 1 &&
      copyBUnchecked.value[0].isCompleted === false,
    JSON.stringify(copyBUnchecked)
  );

  check('a1.correctParentDelete', (await deleteSubtask(ownershipSubtaskId)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 0`,
    10000,
    'copy B deleted with correct parent'
  );
  await waitForSubtaskIdle();
  const copyBDeleted = await directIpc('list_subtasks', { id: COPY_B_ID });
  const copyAStillEmpty = await directIpc('list_subtasks', { id: COPY_A_ID });
  check(
    'a1.correctParentDeleteBackend',
    copyBDeleted.ok === true &&
      Array.isArray(copyBDeleted.value) &&
      copyBDeleted.value.length === 0 &&
      copyAStillEmpty.ok === true &&
      Array.isArray(copyAStillEmpty.value) &&
      copyAStillEmpty.value.length === 0,
    `${JSON.stringify(copyBDeleted)} ${JSON.stringify(copyAStillEmpty)}`
  );
  await closeDialog();

  // A2：多项目副本的子任务互相独立。
  await openEdit(COPY_A_ID);
  subtasks = await readSubtasks();
  check('a2.copyA.emptyBefore', subtasks.rows.length === 0, String(subtasks.rows.length));
  check('a2.copyA.add', (await addSubtask(COPY_SUBTASK)) === true);
  await waitFor(
    `document.querySelectorAll('[data-subtask-id]').length === 1`,
    10000,
    'copy A subtask row'
  );
  await waitForSubtaskIdle();
  subtasks = await readSubtasks();
  const copySubtaskId = subtasks.rows[0]?.id;
  check('a2.copyA.check', (await toggleSubtask(copySubtaskId, true)) === true);
  await waitFor(
    `(document.querySelector('[data-subtask-summary]') || {}).textContent.replace(/\\s+/g, ' ').trim() === '已完成 1 / 1'`,
    10000,
    'copy A summary'
  );
  await waitForSubtaskIdle();
  dialog = await readDialog();
  check('a2.copyA.parentStatus', dialog.lifecycle === '待安排', dialog.lifecycle);
  await closeDialog();

  await openEdit(COPY_B_ID);
  subtasks = await readSubtasks();
  check(
    'a2.copyB.independent',
    subtasks.rows.length === 0 && subtasks.summary === '已完成 0 / 0',
    `${subtasks.summary} rows=${subtasks.rows.length}`
  );
  dialog = await readDialog();
  check('a2.copyB.parentStatus', dialog.lifecycle === '待安排', dialog.lifecycle);
  await screenshot('copies-independent.png');
  await closeDialog();

  writeGuardedJson('expected.json', {
    single: {
      id: single.value.id,
      title: SINGLE_TITLE,
      importance: '4',
      urgency: '2',
      dueDate: '2026-12-31',
      description: EDITED_DESCRIPTION,
      workLink: EDITED_LINK,
      subtask: { title: SUBTASK_TWO, completed: true }
    },
    oldItem: { id: OLD_ITEM_ID, title: OLD_ITEM_TITLE },
    copyA: { id: COPY_A_ID, subtask: COPY_SUBTASK },
    copyB: { id: COPY_B_ID }
  });
  writeReport();
}

async function restartRound() {
  const expected = JSON.parse(fs.readFileSync(expectedPath, 'utf8'));
  await openPending();
  await waitFor(
    `document.querySelector(${JSON.stringify(`[data-edit-work-item="${expected.single.id}"]`)}) !== null`,
    15000,
    'saved row visible after restart'
  );

  await openEdit(expected.single.id);
  const dialog = await readDialog();
  check('restart.title', dialog.title === expected.single.title, dialog.title);
  check('restart.importance', dialog.importance === expected.single.importance, dialog.importance);
  check('restart.urgency', dialog.urgency === expected.single.urgency, dialog.urgency);
  check('restart.dueDate', dialog.dueDate === expected.single.dueDate, dialog.dueDate);
  check('restart.description', dialog.description === expected.single.description, dialog.description);
  check('restart.workLink', dialog.workLink === expected.single.workLink, dialog.workLink);
  check('restart.lifecycle', dialog.lifecycle === '待安排', dialog.lifecycle);

  const subtasks = await readSubtasks();
  check(
    'restart.subtaskReadBack',
    subtasks.rows.length === 1 &&
      subtasks.rows[0].title === expected.single.subtask.title &&
      subtasks.rows[0].completed === true &&
      subtasks.rows[0].checked === true &&
      subtasks.summary === '已完成 1 / 1',
    `${subtasks.summary} ${JSON.stringify(subtasks.rows.map((row) => [row.title, row.completed]))}`
  );
  const history = await readHistory();
  check(
    'restart.history',
    history.events.map((row) => row.event).join(',') === 'abandoned,restored',
    history.events.map((row) => row.event).join(',')
  );
  await screenshot('after-restart.png');
  await closeDialog();

  // 旧事项升级后重启仍可打开，历史仍可读。
  await openEdit(expected.oldItem.id);
  const oldDialog = await readDialog();
  check('restart.old.title', oldDialog.title === expected.oldItem.title, oldDialog.title);
  const oldHistory = await readHistory();
  check(
    'restart.old.history',
    oldHistory.events.map((row) => row.event).join(',') === 'abandoned,restored',
    oldHistory.events.map((row) => row.event).join(',')
  );
  await closeDialog();

  // 多项目副本各自持久化，互不共享子任务。
  await openEdit(expected.copyA.id);
  const copyA = await readSubtasks();
  check(
    'restart.copyA',
    copyA.rows.length === 1 &&
      copyA.rows[0].title === expected.copyA.subtask &&
      copyA.rows[0].completed === true,
    JSON.stringify(copyA.rows.map((row) => [row.title, row.completed]))
  );
  await closeDialog();

  await openEdit(expected.copyB.id);
  const copyB = await readSubtasks();
  check(
    'restart.copyB.stillIndependent',
    copyB.rows.length === 0 && copyB.summary === '已完成 0 / 0',
    `${copyB.summary} rows=${copyB.rows.length}`
  );
  await closeDialog();

  writeReport();
}

try {
  await send('Runtime.enable');
  await send('Page.enable');
  await assertIsolatedDebugInstance();
  prepareEvidenceDirectory();

  if (restartMode) {
    await restartRound();
  } else {
    await firstRound();
  }
  socket.close();
  process.exit(process.exitCode ?? 0);
} catch (error) {
  console.error(`M1-03 UI 检查失败：${error instanceof Error ? error.message : String(error)}`);
  try {
    if (isolatedInstanceConfirmed) {
      await screenshot('failure.png').catch(() => {});
    }
  } catch {
    // 失败截图只是附加证据，不掩盖原始错误。
  }
  process.exit(1);
}
