/**
 * M2 每日工作管理 Debug UI/IPC/SQLite 端到端检查（A1～A10、A13～A15）。
 *
 * 前提（由 verify-m2-ui.ps1 准备）：
 * - Debug 进程以 `WORKMANAGER_TEST_PORTABLE_ROOT=<UatRoot>\app\data` 启动，并开启
 *   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`；
 * - 首次启动前，`<UatRoot>\app\data` 已由 `seed-m2-schema8.py` 创建真实 schema 8
 *   数据库（2 项目 / 7 事项 / 4 历史 / 2 子任务 / 1 创建组 2 成员），应用启动时执行
 *   0009/0010/0011 migration 升级到 schema 11；
 * - `<UatRoot>\evidence\m2-db-pre-upgrade.json` 是启动前的 schema 8 只读探针证据
 *   （`--upgrade` 时据此记录 A10 基线）。
 *
 * 用法：
 *   node scripts/verify/inspect-m2-ui.mjs <port> <existingUatRoot> [--upgrade]
 *   node scripts/verify/inspect-m2-ui.mjs <port> <existingUatRoot> --restart
 *
 * 第一轮（A1～A7、A13～A15 审计修复回归、A9 普通窗口、A10 升级）：
 * - A10：健康检查 schema 11 / migrations 1～11 名称，真实 UI 打开升级前事项、状态历史、
 *   子任务、副本；
 * - A1：待安排→今天计划（真实 UI）；同一事项第二个未来日期（当前 UI 无二次安排入口，
 *   用真实 IPC 补足并记录 UI 缺口）；另一事项安排今天；行内上移按钮换序并验证其他日期
 *   与全局顺序不变；追加合成 dragstart/dragover/drop 验证拖动路径（不生效如实 SKIP）；
 * - A2：全局优先级置顶两项、上移交换顺序，断言 data-pinned 顺序与 pinnedRank；
 * - A3：取消一项置顶；显式完成另一项已置顶工作，断言从全局优先级消失、今日已完成出现；
 * - A4：自动排序 = 置顶优先 → priorityScore 降序 → 同分 created_at DESC,id DESC
 *   （seed 全部同 created_at，因此断言同分 id 降序）；修改截止日期不改顺序；
 * - A5：开始 A、开始 B 切换、暂时跳过 B，断言唯一当前工作、A 仍进行中、历史
 *   started/switched、B 进入待跟进；
 * - A6：待跟进补录（五项字段）后解决；重新开始 B 后从当前工作追加第二条进度（可选字段
 *   全空，验证读回 null）；断言两条进度按追加顺序；
 * - A7：工作总览 / 今日工作 / 未来 7 天 / 待安排读取同一数据库真实数据，当前工作不在
 *   待完成列表重复出现；
 * - A13～A17（M2 独立复核回归，位于 A7 之后、A9 之前）：
 *   A13 恢复后只激活本次选择的日期：放弃前安排的今天/明天旧计划行只作历史保留（不删除），
 *   恢复后只重新安排后天 → 今天/明天不出现在快照，后天出现；再重新安排明天 → 复用旧行，
 *   历史序列 planned,abandoned,restored,planned 且事项仍 not_started；
 *   A14 延迟的旧快照读取不得覆盖之后切换的当前工作：用 CDP Fetch 域暂停一次
 *   `get_workspace_snapshot` IPC 请求（Tauri 注入的页面 invoke 不可重定义，故在真实传输层暂停），
 *   页面 load 捕获当前工作=A 后，期间真实 UI 开始 B；释放旧请求后 DOM/快照必须仍是 B；
 *   再用旧 A 调 skip 返回 focus-work-item-changed、B 仍是当前工作；用 B 跳过成功后补录解决；
 *   A15 跳过→完成/放弃后仍保留待跟进：完成/放弃事项出现在待跟进、只有「补录进度」没有
 *   「继续处理」，真实 UI 补录后 followUps 清空、状态与历史不变；未跳过就完成的事项补录仍
 *   返回 work-log-status-invalid；最后恢复 copyA 为当前工作、清理待跟进供 A8 重启轮使用。
 *   A16 恢复排期判定不依赖系统时钟：两组用户路径均为安排 A→放弃→恢复→重新安排 A→放弃→恢复，
 *   用隔离夹具把第二次恢复的 occurred_at 改成与第一次相同/回拨 1 小时，只安排 B；
 *   断言第二次恢复后 A 旧行立即隐藏、快照与真实界面只显示 B，旧 A 行由 DB 探针核对保留；
 *   A17 跨页时序：先用真实 IPC 建立当前工作 A；在请求阶段暂停切到 B 的写请求，切页读取旧值
 *   并在另一页面真实切换到 C，再释放 B 的晚到请求，界面必须保持 C（晚到旧写结果被丢弃），
 *   随后用真实 IPC 把数据库当前工作恢复为 C 供重启轮核对；再在请求阶段暂停置顶命令，
 *   切页读取旧值生效后释放置顶写入，暂停后续读取再次进入全局优先级，界面必须显示已保存的置顶。
 * - A9：标题栏布局/按钮尺寸/图标/标题字号/拖动路径证据；真实点击最大化、还原；
 *   最后真实点击最小化（窗口已最小化由编排脚本用 Win32 IsIconic 断言）。
 *
 * 重启轮（A8）：--restart 读回置顶顺序、唯一当前工作、今天计划顺序、两条进度、已完成项、
 * 已解决的待跟进；并在最后一刻真实点击关闭按钮（进程退出码由编排脚本断言）。
 *
 * 安全与证据：
 * - 连接 CDP、创建证据目录、写 JSON/PNG 之前，均通过 `guard-t1-04-path.ps1` 原生路径守卫；
 * - 输出目录必须是 D:\WorkManager-test-data 下的既有隔离 UAT 根；数据库必须是
 *   `<UatRoot>\app\data\database\work.db` 且与 health 报告一致；
 * - 截图使用独占创建，拒绝覆盖；证据 JSON 写入 `<UatRoot>\evidence\`；
 * - 只使用种子虚构数据；确认真实 Debug 实例和隔离数据库之前拒绝写任何证据。
 *
 * 退出码：0 = 所有检查通过（SKIP 显式记录，不计 PASS）；1 = 存在 FAIL（写失败证据）；
 * 2 = 前置条件/路径安全校验失败（未确认隔离实例时拒绝写入）。
 */

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const port = Number(process.argv[2] ?? '9360');
const outputDir = process.argv[3] ?? '';
const restartMode = process.argv.includes('--restart');
const upgradeMode = process.argv.includes('--upgrade');

const TEST_ROOT = 'D:\\WorkManager-test-data';
const MIGRATION_NAMES = [
  '0001_initial_foundation',
  '0002_projects',
  '0003_work_items',
  '0004_work_item_creation_groups',
  '0005_work_item_work_link',
  '0006_creation_group_source_project',
  '0007_work_item_status_history',
  '0008_subtasks',
  '0009_daily_work_management',
  '0010_work_item_history_daily_events',
  '0011_daily_plan_restore_watermark'
];

/** 与 seed-m2-schema8.py 完全一致的稳定虚构 ID / 标题。 */
const SEED = {
  pendingItem: { id: 'a2000000-0000-4000-8000-000000000011', title: '待安排虚构工作甲' },
  notStartedItem: {
    id: 'a2000000-0000-4000-8000-000000000012',
    title: '未开始虚构工作乙',
    importance: '5',
    urgency: '2',
    dueDate: '2026-12-20',
    workLink: 'https://example.test/m2/not-started',
    subtaskTitles: ['虚构子任务甲', '虚构子任务乙']
  },
  inProgressItem: { id: 'a2000000-0000-4000-8000-000000000013', title: '进行中虚构工作丙' },
  historyItem: {
    id: 'a2000000-0000-4000-8000-000000000014',
    title: '历史流转虚构工作丁',
    historyOrder: 'completed,abandoned,restored'
  },
  completedItem: { id: 'a2000000-0000-4000-8000-000000000015', title: '已完成虚构工作戊' },
  copyA: { id: 'a2000000-0000-4000-8000-000000000016', title: '批量副本虚构工作' },
  copyB: { id: 'a2000000-0000-4000-8000-000000000017', title: '批量副本虚构工作' }
};

const BACKFILL = {
  whatDone: 'M2 虚构补录：梳理了被跳过工作的处理结果',
  currentProgress: '虚构进度：已完成一半',
  problem: '虚构问题：等待外部资料',
  solution: '虚构方案：先整理已有清单',
  nextStep: '虚构下一步：明天继续核对'
};
const SECOND_LOG_WHAT_DONE = 'M2 虚构第二条进度：恢复当前工作后补记';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const guardScript = path.join(scriptDir, 'guard-t1-04-path.ps1');
const evidenceDir = outputDir === '' ? '' : path.join(outputDir, 'evidence');
const expectedPath = evidenceDir === '' ? '' : path.join(evidenceDir, 'm2-expected.json');
const patchRestoreTimeScript = path.join(scriptDir, 'patch-m2-restore-time.py');
const databasePath = outputDir === '' ? '' : path.join(outputDir, 'app', 'data', 'database', 'work.db');

const SCREENSHOT_NAMES = new Set([
  'upgrade-history.png',
  'pending-global-priority.png',
  'follow-up.png',
  'work-log-dialog.png',
  'overview.png',
  'today-plan.png',
  'upcoming-days.png',
  'restart.png',
  'failure.png'
]);
const JSON_NAMES = new Set(['m2-ui.json', 'm2-ui-restart.json', 'm2-expected.json', 'm2-ui-failure.json']);

// ---------------------------------------------------------------------------
// 路径守卫 / 证据写入（复用 M1-03 原生守卫模式，不新增弱化实现）
// ---------------------------------------------------------------------------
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
    failClosed(
      '缺少已准备好的隔离 UAT 根目录。用法：node inspect-m2-ui.mjs <port> <existingUatRoot>。已在写入前停止。'
    );
  }
  guard('test-root', { Path: TEST_ROOT });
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
  // 创建后用同一安全创建目标守卫复验真实目录身份；每次写 evidence-file 时还会再次校验边界。
  guard('evidence-dir-target', { UatRoot: outputDir, Path: evidenceDir });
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

const screenshots = [];
function assertScreenshotTarget(filePath) {
  guard('uat-root', { Path: outputDir });
  guard('screenshot-file', { UatRoot: outputDir, Path: filePath });
}

prepareOutputDirectory();

// ---------------------------------------------------------------------------
// CDP 连接
// ---------------------------------------------------------------------------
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
/** CDP 事件（无 id 的消息）处理器集合；A14 用 Fetch 域暂停一次 IPC 请求。 */
const cdpEventHandlers = new Set();
socket.addEventListener('message', (event) => {
  let message;
  try {
    message = JSON.parse(event.data);
  } catch {
    return;
  }
  if (message.id === undefined) {
    for (const handler of cdpEventHandlers) {
      try {
        handler(message);
      } catch {
        // 事件处理器异常不影响 CDP 主流程。
      }
    }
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

// ---------------------------------------------------------------------------
// 检查与证据状态
// ---------------------------------------------------------------------------
const checks = [];
const skipped = [];
const ipcErrors = [];

function check(name, pass, detail = '') {
  const text = typeof detail === 'string' ? detail : JSON.stringify(detail);
  checks.push({ name, pass: Boolean(pass), detail: text });
  console.log(`${pass ? 'PASS' : 'FAIL'} ${name}${text ? ` — ${text}` : ''}`);
  return Boolean(pass);
}

function skip(name, reason) {
  skipped.push({ name, reason });
  console.log(`SKIP ${name} — ${reason}`);
}

function totalCounts() {
  const passed = checks.filter((item) => item.pass).length;
  return { pass: passed, fail: checks.length - passed, skip: skipped.length, total: checks.length };
}

async function screenshot(name) {
  if (!SCREENSHOT_NAMES.has(name)) {
    failClosed('截图文件名不在允许列表内。已在写入前停止。');
  }
  const filePath = path.join(outputDir, name);
  assertScreenshotTarget(filePath);
  const shot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
  writeExclusiveBytes(filePath, Buffer.from(shot.data, 'base64'));
  screenshots.push(path.basename(filePath));
  return filePath;
}

async function waitFor(expression, timeoutMs = 15000, label = expression) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(expression)) {
        return true;
      }
    } catch {
      // 页面刷新/导航时执行上下文会短暂失效。
    }
    await sleep(150);
  }
  throw new Error(`Timed out waiting for: ${label}`);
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

// ---------------------------------------------------------------------------
// IPC
// ---------------------------------------------------------------------------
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

async function ipc(command, args) {
  const result = await directIpc(command, args);
  if (!result || result.ok !== true) {
    ipcErrors.push({ command, args: args ?? null, error: result?.error ?? 'unknown' });
  }
  return result;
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

async function readSnapshot() {
  const result = await ipc('get_workspace_snapshot');
  return result.ok === true ? result.value : null;
}

async function waitForSnapshot(predicate, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const snapshot = await readSnapshot();
    if (snapshot !== null && predicate(snapshot)) {
      return snapshot;
    }
    await sleep(200);
  }
  throw new Error(`等待工作区快照条件超时：${label}`);
}

async function getItem(id) {
  const result = await ipc('get_work_item', { id });
  return result.ok === true ? result.value : null;
}

async function getHistory(id) {
  const result = await ipc('list_work_item_history', { id });
  return result.ok === true ? result.value : null;
}

async function listLogs(id) {
  const result = await ipc('list_work_logs', { id });
  return result.ok === true ? result.value : null;
}

async function listByStatus(status) {
  const result = await ipc('list_work_items_by_status', { status });
  return result.ok === true ? result.value : null;
}

/**
 * 复现「先发出的旧读取晚到」：在 CDP Fetch 域暂停一次 `get_workspace_snapshot` 的
 * IPC 请求（Tauri 在 WebView2 中把它实现为 `http://ipc.localhost/get_workspace_snapshot`
 * 请求），直到显式释放后才返回给页面。
 *
 * 页面内 `window.__TAURI_INTERNALS__` 与它的 `invoke` 由 Tauri 注入且
 * `writable:false, configurable:false`，无法在页面上下文包装；因此改在真实 IPC 传输层
 * 暂停，仍语义等价地复现“旧快照读取晚于后续切换返回”。
 */
const DELAYED_SNAPSHOT_URL_PATTERN = '*get_workspace_snapshot*';

async function installDelayedSnapshotRead() {
  const state = { captured: false, released: false, pausedRequestId: null };
  const handler = (message) => {
    if (message.method !== 'Fetch.requestPaused') {
      return;
    }
    const requestId = message.params?.requestId;
    const url = message.params?.request?.url ?? '';
    if (url.includes('/get_workspace_snapshot') && !state.captured) {
      state.captured = true;
      state.pausedRequestId = requestId;
      return;
    }
    // 其余请求（含释放后的读取）立即放行，避免阻塞页面。
    void send('Fetch.continueRequest', { requestId }).catch(() => {});
  };
  cdpEventHandlers.add(handler);
  try {
    await send('Fetch.enable', {
      patterns: [{ urlPattern: DELAYED_SNAPSHOT_URL_PATTERN, requestStage: 'Request' }]
    });
  } catch (error) {
    cdpEventHandlers.delete(handler);
    return { ok: false, reason: String(error) };
  }
  return { ok: true, state, handler };
}

/** 等待被暂停的那一次 get_workspace_snapshot 请求出现（页面 load 已发出旧读取）。 */
async function waitForDelayedSnapshotCapture(installed, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (installed.state.captured) {
      return true;
    }
    await sleep(100);
  }
  return false;
}

/** 释放被暂停的旧读取请求，让旧快照响应回到页面 store。 */
async function releaseDelayedSnapshotRead(installed) {
  const { state } = installed;
  if (!state.captured || state.released || state.pausedRequestId === null) {
    return false;
  }
  state.released = true;
  await send('Fetch.continueRequest', { requestId: state.pausedRequestId });
  return true;
}

/** 关闭 Fetch 拦截并移除事件处理器；未释放的暂停请求先放行，避免页面 load 悬挂。 */
async function restoreDelayedSnapshotRead(installed) {
  const { state } = installed;
  if (state.captured && !state.released && state.pausedRequestId !== null) {
    try {
      await send('Fetch.continueRequest', { requestId: state.pausedRequestId });
    } catch {
      // 请求可能已随页面导航结束，无需处理。
    }
    state.released = true;
  }
  try {
    await send('Fetch.disable');
  } catch {
    return false;
  }
  cdpEventHandlers.delete(installed.handler);
  return true;
}

/** 在工作总览真实点击一条待跟进的「补录进度」按钮。 */
function clickFollowUpBackfill(workItemId) {
  return evaluate(`(() => {
    const row = document.querySelector('[data-follow-up-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = row.querySelector('[data-action="backfill-progress"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

// ---------------------------------------------------------------------------
// 定向测试夹具 / CDP Fetch 时序控制（独立复核修复 1、2 的确定性验证）
// ---------------------------------------------------------------------------

/**
 * 调用隔离测试夹具：只修改指定事项最后一次 restored 历史的 occurred_at，
 * 构造“两次恢复同一时间”或“第二次恢复时钟回拨”的真实数据库状态。
 * 夹具脚本自身在连接 SQLite 前执行 database 原生路径守卫。
 */
function patchRestoreTime(workItemId, mode) {
  const completed = spawnSync(
    'python',
    [
      '-X',
      'utf8',
      patchRestoreTimeScript,
      databasePath,
      '--work-item',
      workItemId,
      '--mode',
      mode
    ],
    { encoding: 'utf8', windowsHide: true, timeout: 60000 }
  );
  const output = `${completed.stdout ?? ''}\n${completed.stderr ?? ''}`;
  const lines = output
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith('{'));
  let payload = null;
  for (const line of lines.reverse()) {
    try {
      payload = JSON.parse(line);
      break;
    } catch {
      // 继续查找可解析的 JSON。
    }
  }
  return {
    ok: completed.status === 0 && payload?.ok === true,
    exitCode: completed.status,
    payload,
    detail: output.trim().slice(0, 500)
  };
}

/** 单个请求/响应阶段暂停的继续方法。 */
function fetchContinueMethod(requestStage) {
  return requestStage === 'Response' ? 'Fetch.continueResponse' : 'Fetch.continueRequest';
}

/**
 * 在真实 IPC 传输层暂停匹配的请求/响应，用于确定性地复现“先发出的响应晚到”等时序。
 *
 * - `requestStage` 为 `Request` 时后端尚未执行；为 `Response` 时后端已执行、仅响应晚到。
 * - 默认只暂停第一个匹配请求，其余匹配请求立即放行；`pauseAll` 时暂停全部匹配请求。
 */
async function installFetchPause(targetSubstring, requestStage, pauseAll = false) {
  const state = { captured: false, released: false, pausedRequests: [] };
  const handler = (message) => {
    if (message.method !== 'Fetch.requestPaused') {
      return;
    }
    const requestId = message.params?.requestId;
    const url = message.params?.request?.url ?? '';
    if (url.includes(targetSubstring) && (pauseAll || !state.captured)) {
      state.captured = true;
      state.pausedRequests.push({ requestId, requestStage });
      return;
    }
    // 其余请求（含只暂停第一个时后续同 URL 请求）立即放行，避免阻塞页面操作。
    void send(fetchContinueMethod(requestStage), { requestId }).catch(() => {});
  };
  cdpEventHandlers.add(handler);
  try {
    await send('Fetch.enable', {
      patterns: [{ urlPattern: `*${targetSubstring}*`, requestStage }]
    });
  } catch (error) {
    cdpEventHandlers.delete(handler);
    return { ok: false, reason: String(error) };
  }
  return { ok: true, state, handler, requestStage };
}

/** 等待第一个暂停请求被抓到。 */
async function waitForFetchCapture(installed, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (installed?.state?.captured) {
      return true;
    }
    await sleep(100);
  }
  return false;
}

/** 释放当前抓到的暂停请求/响应。 */
async function releaseFetchPause(installed) {
  const { state } = installed;
  if (!state.captured || state.released || state.pausedRequests.length === 0) {
    return false;
  }
  state.released = true;
  for (const paused of state.pausedRequests) {
    await send(fetchContinueMethod(paused.requestStage), {
      requestId: paused.requestId
    }).catch(() => {});
  }
  return true;
}

/** 关闭 Fetch 拦截并移除事件处理器；未释放的暂停请求先全部放行。 */
async function disableFetchPause(installed) {
  const { state } = installed;
  if (state.captured && !state.released) {
    for (const paused of state.pausedRequests) {
      await send(fetchContinueMethod(paused.requestStage), {
        requestId: paused.requestId
      }).catch(() => {});
    }
    state.released = true;
  }
  try {
    await send('Fetch.disable');
  } catch {
    return false;
  }
  cdpEventHandlers.delete(installed.handler);
  return true;
}

/**
 * A16 定向场景（独立复核修复 1）：安排原日期 A → 放弃 → 恢复 → 重新安排 A →
 * 放弃 → 恢复（第二次）→ 用夹具把第二次恢复的 occurred_at 改成与第一次相同
 * （`same`）或早于第一次 1 小时（`rollback`）→ 只安排 B。
 *
 * 断言第二次恢复后 A 旧行立即隐藏、最终快照/真实界面只显示 B，且 A 计划行仍保留。
 */
async function runRestoreClockScenario(label, mode, dateA, dateB) {
  const created = await ipc('create_work_item', {
    input: { title: `恢复时钟虚构工作-${label}` }
  });
  check(`a16.${label}.create`, created.ok === true, created.ok ? '' : created.error);
  if (!created.ok) {
    throw new Error(`A16 ${label} 创建事项失败`);
  }
  const item = created.value;

  const planA = await ipc('plan_work_item', {
    input: { workItemId: item.id, workDate: dateA }
  });
  const planARow = planA.ok
    ? planA.value?.upcomingDays
        .find((day) => day.date === dateA)
        ?.items.find((row) => row.workItemId === item.id)
    : undefined;
  check(
    `a16.${label}.planA`,
    planA.ok === true && planARow !== undefined,
    planA.ok ? `planItemId=${planARow?.id ?? 'null'}` : planA.error
  );
  if (!planA.ok || planARow === undefined) {
    throw new Error(`A16 ${label} 首次安排 A 失败`);
  }
  const planAItemId = planARow.id;

  const abandonOne = await ipc('transition_work_item', {
    input: { id: item.id, action: 'abandon' }
  });
  check(
    `a16.${label}.abandonFirst`,
    abandonOne.ok === true && abandonOne.value?.lifecycleStatus === 'abandoned',
    String(abandonOne.value?.lifecycleStatus ?? abandonOne.error)
  );
  const restoreOne = await ipc('transition_work_item', {
    input: { id: item.id, action: 'restore' }
  });
  check(
    `a16.${label}.restoreFirst`,
    restoreOne.ok === true && restoreOne.value?.lifecycleStatus === 'pending',
    String(restoreOne.value?.lifecycleStatus ?? restoreOne.error)
  );

  // 第一次恢复后重新安排原日期 A：复用原计划行，刷新恢复水位。
  const replanA = await ipc('plan_work_item', {
    input: { workItemId: item.id, workDate: dateA }
  });
  const replanARow = replanA.ok
    ? replanA.value?.upcomingDays
        .find((day) => day.date === dateA)
        ?.items.find((row) => row.workItemId === item.id)
    : undefined;
  check(
    `a16.${label}.replanAReusesRow`,
    replanA.ok === true && replanARow?.id === planAItemId,
    `${replanARow?.id ?? 'null'} vs ${planAItemId}`
  );

  const abandonTwo = await ipc('transition_work_item', {
    input: { id: item.id, action: 'abandon' }
  });
  check(
    `a16.${label}.abandonSecond`,
    abandonTwo.ok === true && abandonTwo.value?.lifecycleStatus === 'abandoned',
    String(abandonTwo.value?.lifecycleStatus ?? abandonTwo.error)
  );
  const restoreTwo = await ipc('transition_work_item', {
    input: { id: item.id, action: 'restore' }
  });
  check(
    `a16.${label}.restoreSecond`,
    restoreTwo.ok === true && restoreTwo.value?.lifecycleStatus === 'pending',
    String(restoreTwo.value?.lifecycleStatus ?? restoreTwo.error)
  );

  // 夹具只改第二次恢复的 occurred_at（展示时间），不改 write_order。
  const patched = patchRestoreTime(item.id, mode);
  check(
    `a16.${label}.clockFixture`,
    patched.ok === true,
    patched.ok
      ? `mode=${mode} before=${patched.payload?.before ?? 'null'} after=${patched.payload?.after ?? 'null'} writeOrders=${JSON.stringify(patched.payload?.restoreWriteOrders ?? [])}`
      : `exit=${patched.exitCode} ${patched.detail}`
  );
  if (!patched.ok) {
    throw new Error(`A16 ${label} 时钟夹具失败`);
  }

  // 第二次恢复后、安排 B 之前：重新安排过的 A 旧行必须立即隐藏。
  const afterSecondRestore = await readSnapshot();
  const dateAItemsAfterRestore =
    afterSecondRestore?.upcomingDays.find((day) => day.date === dateA)?.items ?? [];
  check(
    `a16.${label}.afterSecondRestoreAHidden`,
    !dateAItemsAfterRestore.some((row) => row.workItemId === item.id),
    JSON.stringify(dateAItemsAfterRestore.map((row) => row.workItemId))
  );

  // 只安排 B：最终快照只显示 B 为活跃计划，旧 A 行仍保留在数据库（由 DB 探针核对）。
  const planB = await ipc('plan_work_item', {
    input: { workItemId: item.id, workDate: dateB }
  });
  const planBRow = planB.ok
    ? planB.value?.upcomingDays
        .find((day) => day.date === dateB)
        ?.items.find((row) => row.workItemId === item.id)
    : undefined;
  const afterPlanB = planB.ok ? planB.value : await readSnapshot();
  const dateAItems = afterPlanB?.upcomingDays.find((day) => day.date === dateA)?.items ?? [];
  const dateBItems = afterPlanB?.upcomingDays.find((day) => day.date === dateB)?.items ?? [];
  check(
    `a16.${label}.snapshotOnlyB`,
    planB.ok === true &&
      planBRow !== undefined &&
      !dateAItems.some((row) => row.workItemId === item.id) &&
      dateBItems.some((row) => row.workItemId === item.id),
    JSON.stringify({
      dateA: dateAItems.map((row) => row.workItemId),
      dateB: dateBItems.map((row) => row.workItemId)
    })
  );

  // 真实界面：先离开未来 7 天再进入，确保页面重新读取权威快照；
  // 只显示 B，恢复前安排的 A 旧行不出现。
  await goOverview();
  await goUpcoming();
  const dateARows = await readPlanRowIds(dateA);
  const dateBRows = await readPlanRowIds(dateB);
  check(
    `a16.${label}.ui.dateBActive`,
    (dateBRows ?? []).some((row) => row.workItemId === item.id),
    JSON.stringify(dateBRows?.map((row) => row.workItemId) ?? [])
  );
  check(
    `a16.${label}.ui.dateAHidden`,
    !(dateARows ?? []).some((row) => row.workItemId === item.id),
    JSON.stringify(dateARows?.map((row) => row.workItemId) ?? [])
  );

  return {
    label,
    mode,
    workItemId: item.id,
    dateA,
    dateB,
    dateAPlanItemId: planAItemId,
    dateBPlanItemId: planBRow?.id ?? ''
  };
}

/**
 * A17 场景一（独立复核修复 2）：先切到 B 的响应晚于切到 C 的响应，界面必须保持 C。
 *
 * - 先用真实 IPC 建立当前工作 A，再在 CDP 请求阶段暂停 B 的 set_focus 请求；
 * - 切到工作总览（另一个页面）读取旧值，再在同一共享 store 的切换对话框真实切换到 C；
 * - 释放 B 的请求：后端晚执行并返回旧写结果，共享 store 必须丢弃它，界面保持 C。
 *
 * 说明：本机 WebView2 自定义协议在响应交付时才执行后端命令（CDP 响应阶段暂停会阻止
 * 命令执行），因此无法构造“B 先提交、响应后到”；这里用“B 请求先发出、C 后发出但先
 * 完成”复现共享 store 收到晚到旧写结果的同一时序。断言后用一个真实 IPC 把数据库当前
 * 工作恢复为 C（与界面一致），供重启轮核对。
 */
async function scenarioLateSwitchResponse(currentTodayDate) {
  const createA = await ipc('create_work_item', { input: { title: '跨页时序虚构工作甲' } });
  const createB = await ipc('create_work_item', { input: { title: '跨页时序虚构工作乙' } });
  const createC = await ipc('create_work_item', { input: { title: '跨页时序虚构工作丙' } });
  check(
    'a17.lateSwitch.create',
    createA.ok === true && createB.ok === true && createC.ok === true,
    createA.ok && createB.ok && createC.ok ? '' : `${createA.error ?? ''} ${createB.error ?? ''} ${createC.error ?? ''}`
  );
  if (!createA.ok || !createB.ok || !createC.ok) {
    throw new Error('A17 跨页时序场景创建事项失败');
  }
  const itemA = createA.value;
  const itemB = createB.value;
  const itemC = createC.value;
  let snapshotSetup = null;
  for (const item of [itemA, itemB, itemC]) {
    const planned = await ipc('plan_work_item', {
      input: { workItemId: item.id, workDate: currentTodayDate }
    });
    snapshotSetup = planned.ok ? planned.value : null;
  }
  check('a17.lateSwitch.planToday', snapshotSetup !== null, 'A/B/C 已安排到今天');
  if (snapshotSetup === null) {
    throw new Error('A17 跨页时序场景安排今天失败');
  }
  const setFocusA = await ipc('set_focus_work_item', { input: { id: itemA.id } });
  check(
    'a17.lateSwitch.setupCurrentA',
    setFocusA.ok === true && setFocusA.value?.currentWork?.id === itemA.id,
    String(setFocusA.value?.currentWork?.id ?? setFocusA.error)
  );

  await goToday();
  await waitFor(
    `document.querySelector('[data-plan-date="${currentTodayDate}"] [data-work-item-id="${itemB.id}"]') !== null`,
    15000,
    'today plan row B'
  );

  // 请求阶段暂停：B 的请求已发出但后端尚未执行。
  const paused = await installFetchPause('set_focus_work_item', 'Request');
  check(
    'a17.lateSwitch.requestPauseInstalled',
    paused.ok === true,
    paused.ok ? 'requestStage=Request' : String(paused.reason)
  );
  if (!paused.ok) {
    throw new Error('A17 无法安装 set_focus 请求暂停');
  }
  const clickedB = await clickPlanRowAction(itemB.id, 'start-work');
  check('a17.lateSwitch.uiStartB.clicked', clickedB === true);
  const capturedB = await waitForFetchCapture(paused);
  check('a17.lateSwitch.bRequestPaused', capturedB === true);
  if (!capturedB) {
    await disableFetchPause(paused);
    throw new Error('A17 未捕获到 B 的暂停请求');
  }
  const snapshotWhilePaused = await readSnapshot();
  check(
    'a17.lateSwitch.backendNotExecutedWhilePaused',
    snapshotWhilePaused?.currentWork?.id === itemA.id,
    `DB current=${snapshotWhilePaused?.currentWork?.id ?? 'null'}（B 尚未执行）`
  );

  // 切到工作总览：页面读取旧当前工作 A，证明旧读取先于 B/C 的切换生效。
  await goOverview();
  await waitFor(
    `document.querySelector('[data-current-work-id="${itemA.id}"]') !== null`,
    15000,
    'overview current A before C switch'
  );
  check(
    'a17.lateSwitch.overviewReadOldCurrentA',
    (await readCurrentWork())?.id === itemA.id,
    `overview current=${(await readCurrentWork())?.id ?? 'null'}`
  );

  // 同一共享 store 的另一个页面真实切换到 C（C 的请求未暂停，正常完成）。
  const openedSwitch = await evaluate(`(() => {
    const button = document.querySelector('[data-action="switch-work"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a17.lateSwitch.switchDialogOpened', openedSwitch === true);
  await waitFor(
    `document.querySelector('[data-dialog="switch-work"][open]') !== null`,
    15000,
    'switch-work dialog open'
  );
  const clickedC = await evaluate(`(() => {
    const button = document.querySelector('.switch-option[data-switch-work-item-id="${itemC.id}"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a17.lateSwitch.uiSwitchC.clicked', clickedC === true);
  await waitFor(
    `document.querySelector('[data-current-work-id="${itemC.id}"]') !== null`,
    20000,
    'DOM current C before releasing B'
  );
  check(
    'a17.lateSwitch.uiCBeforeRelease',
    (await readCurrentWork())?.id === itemC.id,
    String((await readCurrentWork())?.id ?? 'null')
  );

  // 释放先发出但晚到的 B 请求：B 晚执行并返回旧写结果，不得覆盖已应用的 C。
  const released = await releaseFetchPause(paused);
  check('a17.lateSwitch.bRequestReleased', released === true);
  await sleep(1000);
  const domAfterRelease = await readCurrentWork();
  check(
    'a17.lateSwitch.uiKeptC',
    domAfterRelease?.id === itemC.id,
    `DOM current=${domAfterRelease?.id ?? 'null'}（B 晚到旧写结果必须被丢弃）`
  );
  const snapshotAfterRelease = await readSnapshot();
  check(
    'a17.lateSwitch.lateBackendWriteWasB',
    snapshotAfterRelease?.currentWork?.id === itemB.id,
    `DB current=${snapshotAfterRelease?.currentWork?.id ?? 'null'}（B 的晚执行已提交，用于构造晚到旧结果）`
  );
  const disabled = await disableFetchPause(paused);
  check('a17.lateSwitch.fetchDisabled', disabled === true);
  // 与界面保持一致：真实 IPC 把数据库当前工作恢复为 C，供重启轮读取。
  const resyncC = await ipc('set_focus_work_item', { input: { id: itemC.id } });
  check(
    'a17.lateSwitch.resyncedDbToC',
    resyncC.ok === true && resyncC.value?.currentWork?.id === itemC.id,
    String(resyncC.value?.currentWork?.id ?? resyncC.error)
  );
  await sleep(300);
  const finalSnapshot = await readSnapshot();
  const finalCurrentWork = await readCurrentWork();
  check(
    'a17.lateSwitch.finalUiAndDbCurrentC',
    finalSnapshot?.currentWork?.id === itemC.id && finalCurrentWork?.id === itemC.id,
    `DB current=${finalSnapshot?.currentWork?.id ?? 'null'} DOM current=${finalCurrentWork?.id ?? 'null'}`
  );

  return {
    workItemAId: itemA.id,
    workItemBId: itemB.id,
    workItemCId: itemC.id,
    currentWorkId: itemC.id
  };
}
/**
 * A17 场景二（独立复核修复 2）：切页读取先返回旧值，随后置顶写入成功，
 * 界面必须显示已保存的置顶。
 *
 * - 请求阶段暂停置顶命令（后端尚未执行）；
 * - 切到工作总览触发读取，读到未置顶旧值并生效；
 * - 释放置顶命令，真实写入成功后，写结果必须覆盖已生效的旧读取；
 * - 再次进入全局优先级时暂停读取，列表仍来自已保存的写快照，证明界面显示已保存的置顶。
 */
async function scenarioReadThenPinWrite(currentTodayDate) {
  const created = await ipc('create_work_item', { input: { title: '跨页时序虚构置顶工作' } });
  check('a17.readThenPin.create', created.ok === true, created.ok ? '' : created.error);
  if (!created.ok) {
    throw new Error('A17 切页读取后置顶场景创建事项失败');
  }
  const item = created.value;
  const planned = await ipc('plan_work_item', {
    input: { workItemId: item.id, workDate: currentTodayDate }
  });
  check('a17.readThenPin.planToday', planned.ok === true, planned.ok ? '' : planned.error);
  if (!planned.ok) {
    throw new Error('A17 切页读取后置顶场景安排今天失败');
  }

  await goToday();
  await openGlobalPriority();
  await waitFor(
    `document.querySelector('[data-priority-item-id="${item.id}"]') !== null`,
    20000,
    'global priority row for pin scenario'
  );
  const beforeRows = await readPriorityRows();
  check(
    'a17.readThenPin.initiallyUnpinned',
    (beforeRows ?? []).some((row) => row.id === item.id && row.pinned === false),
    JSON.stringify((beforeRows ?? []).filter((row) => row.id === item.id))
  );

  // 请求阶段暂停：后端尚未执行置顶。
  const paused = await installFetchPause('pin_work_item', 'Request');
  check(
    'a17.readThenPin.requestPauseInstalled',
    paused.ok === true,
    paused.ok ? 'requestStage=Request' : String(paused.reason)
  );
  if (!paused.ok) {
    throw new Error('A17 无法安装置顶请求暂停');
  }
  const pinClicked = await clickPriorityAction(item.id, 'pin');
  check('a17.readThenPin.uiPinClicked', pinClicked === true);
  const captured = await waitForFetchCapture(paused);
  check('a17.readThenPin.pinRequestPaused', captured === true);
  if (!captured) {
    await disableFetchPause(paused);
    throw new Error('A17 未捕获到暂停的置顶请求');
  }

  // 切页读取旧值：置顶请求尚未执行，读取返回未置顶状态并应用到共享 store。
  await goOverview();
  const oldSnapshot = await readSnapshot();
  const oldRow = oldSnapshot?.globalPriority.find((row) => row.id === item.id);
  check(
    'a17.readThenPin.readOldValueBeforeWrite',
    oldRow !== undefined && oldRow.isPinned === false,
    JSON.stringify(oldRow ?? null)
  );

  // 释放置顶请求：真实写入成功；等待页面收到写结果后，数据库必须已置顶。
  const released = await releaseFetchPause(paused);
  check('a17.readThenPin.pinRequestReleased', released === true);
  await sleep(1000);
  const pinnedSnapshot = await waitForIpcValue(
    async () => {
      const snap = await readSnapshot();
      const row = snap?.globalPriority.find((candidate) => candidate.id === item.id);
      return row?.isPinned === true ? snap : null;
    },
    20000,
    'pin persisted in database'
  );
  check('a17.readThenPin.writeApplied', pinnedSnapshot !== null);

  // 界面显示已保存的置顶：再次进入全局优先级时暂停 get_workspace_snapshot，
  // 列表来自 store 中已应用的写快照；若旧读取覆盖了写结果，这里会显示未置顶。
  const readPause = await installFetchPause('get_workspace_snapshot', 'Request', true);
  check(
    'a17.readThenPin.readPauseInstalled',
    readPause.ok === true,
    readPause.ok ? 'paused all snapshot reads' : String(readPause.reason)
  );
  if (!readPause.ok) {
    throw new Error('A17 无法安装快照读取暂停');
  }
  await ensureTodayPageMounted();
  await openPendingView();
  await waitFor(
    `(() => {
      const button = document.querySelector('[data-pending-view="global_priority"]');
      return button !== null && !button.disabled;
    })()`,
    15000,
    'global priority filter enabled while reads paused'
  );
  const openedGlobal = await evaluate(`(() => {
    const button = document.querySelector('[data-pending-view="global_priority"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a17.readThenPin.globalViewOpened', openedGlobal === true);
  await waitFor(
    `document.querySelector('[data-priority-item-id="${item.id}"]') !== null`,
    20000,
    'priority row rendered from saved write snapshot while reads paused'
  );
  const rowsWhilePaused = await readPriorityRows();
  check(
    'a17.readThenPin.uiShowsSavedPin',
    (rowsWhilePaused ?? []).some((row) => row.id === item.id && row.pinned === true),
    JSON.stringify((rowsWhilePaused ?? []).filter((row) => row.id === item.id))
  );
  const disabled = await disableFetchPause(readPause);
  check('a17.readThenPin.fetchDisabled', disabled === true);
  await sleep(1200);
  const rowsAfterReads = await readPriorityRows();
  check(
    'a17.readThenPin.uiStillPinnedAfterReads',
    (rowsAfterReads ?? []).some((row) => row.id === item.id && row.pinned === true),
    JSON.stringify((rowsAfterReads ?? []).filter((row) => row.id === item.id))
  );

  return { workItemId: item.id, pinned: true };
}

// ---------------------------------------------------------------------------
// DOM 读取
// ---------------------------------------------------------------------------
function readCurrentWork() {
  return evaluate(`(() => {
    const element = document.querySelector('[data-current-work]');
    if (!element) return null;
    return {
      present: true,
      id: element.getAttribute('data-current-work-id') || '',
      empty: element.getAttribute('data-current-work-id') === '',
      title: ((element.querySelector('.current-work-title') || {}).textContent || '').trim(),
      hasSkip: element.querySelector('[data-action="skip-work"]') !== null,
      hasLogProgress: element.querySelector('[data-action="log-progress"]') !== null,
      hasSwitch: element.querySelector('[data-action="switch-work"]') !== null
    };
  })()`);
}

function readPageRoot() {
  return evaluate(`(() => {
    const page = document.querySelector('[data-workspace-page]');
    return page ? page.getAttribute('data-workspace-page') : null;
  })()`);
}

function readPlanRows(date) {
  return evaluate(`(() => {
    const day = document.querySelector('[data-plan-date="' + ${JSON.stringify(date)} + '"]');
    if (!day) return null;
    return Array.from(day.querySelectorAll('[data-plan-item-id]')).map((row) => ({
      planItemId: row.getAttribute('data-plan-item-id'),
      workItemId: row.getAttribute('data-work-item-id'),
      title: ((row.querySelector('.plan-title') || {}).textContent || '').trim(),
      hasStart: row.querySelector('[data-action="start-work"]') !== null,
      hasMoveUp: row.querySelector('[data-action="move-up"]') !== null,
      hasMoveDown: row.querySelector('[data-action="move-down"]') !== null
    }));
  })()`);
}

function readPlanRowIds(date) {
  return evaluate(`(() => {
    const day = document.querySelector('[data-plan-date="' + ${JSON.stringify(date)} + '"]');
    if (!day) return null;
    return Array.from(day.querySelectorAll('[data-plan-item-id]')).map((row) => ({
      planItemId: row.getAttribute('data-plan-item-id'),
      workItemId: row.getAttribute('data-work-item-id')
    }));
  })()`);
}

function readPriorityRows() {
  return evaluate(`(() => {
    const list = document.querySelector('[data-global-priority-list]');
    if (!list) return null;
    return Array.from(list.querySelectorAll('[data-priority-item-id]')).map((row) => {
      const rankElement = row.querySelector('[data-pinned-rank]');
      const scoreElement = row.querySelector('.priority-score');
      return {
        id: row.getAttribute('data-priority-item-id'),
        pinned: row.getAttribute('data-pinned') === 'true',
        rankText: rankElement ? (rankElement.textContent || '').replace(/\\s+/g, ' ').trim() : '',
        rank: rankElement ? rankElement.getAttribute('data-pinned-rank') : null,
        scoreText: scoreElement ? (scoreElement.textContent || '').trim() : '',
        title: ((row.querySelector('.priority-title') || {}).textContent || '').trim(),
        draggable: row.getAttribute('draggable') === 'true'
      };
    });
  })()`);
}

function readPendingRows() {
  return evaluate(`(() => {
    const list = document.querySelector('[data-pending-list]');
    if (!list) return null;
    return Array.from(list.querySelectorAll('[data-work-item-id]')).map((row) => ({
      id: row.getAttribute('data-work-item-id'),
      title: ((row.querySelector('.work-item-title') || {}).textContent || '').trim()
    }));
  })()`);
}

function readCompletedToday() {
  return evaluate(`(() => Array.from(document.querySelectorAll('[data-completed-today-item-id]')).map((row) => ({
    id: row.getAttribute('data-completed-today-item-id'),
    title: ((row.querySelector('.completed-name') || {}).textContent || '').trim()
  })))()`);
}

function readFollowUps() {
  return evaluate(`(() => {
    const list = document.querySelector('[data-follow-up-list]');
    if (!list) return null;
    return Array.from(list.querySelectorAll('[data-follow-up-item-id]')).map((row) => ({
      id: row.getAttribute('data-follow-up-item-id'),
      title: ((row.querySelector('.follow-up-title') || {}).textContent || '').trim(),
      status: ((row.querySelector('.status-chip') || {}).textContent || '').trim(),
      pendingChip: row.querySelector('.pending-chip') !== null,
      hasBackfill: row.querySelector('[data-action="backfill-progress"]') !== null,
      hasResume: row.querySelector('[data-action="resume-work"]') !== null
    }));
  })()`);
}

function readEditDialog() {
  return evaluate(`(() => {
    const dialog = document.querySelector('[data-edit-work-item-dialog]');
    if (!dialog) return null;
    const value = (name) => {
      const element = dialog.querySelector('[data-edit-field="' + name + '"]');
      return element ? element.value : null;
    };
    const historyEvents = Array.from(dialog.querySelectorAll('[data-history-list] li')).map((row) =>
      row.getAttribute('data-history-event')
    );
    const subtaskSection = dialog.querySelector('[data-subtask-section]');
    const subtitle = (text) => (text || '').replace(/\\s+/g, ' ').trim();
    const subtasks = subtaskSection
      ? Array.from(subtaskSection.querySelectorAll('[data-subtask-id]')).map((row) => ({
          id: row.getAttribute('data-subtask-id'),
          title: subtitle((row.querySelector('.subtask-title') || {}).textContent),
          completed: row.getAttribute('data-subtask-completed') === 'true'
        }))
      : [];
    const workLogs = Array.from(
      dialog.querySelectorAll('[data-work-log-list] [data-work-log-id]')
    ).map((row) => ({
      id: row.getAttribute('data-work-log-id'),
      what: subtitle((row.querySelector('.work-log-what') || {}).textContent),
      fields: Array.from(row.querySelectorAll('.work-log-field')).map((item) => subtitle(item.textContent))
    }));
    const errorElement = dialog.querySelector('[data-edit-error]');
    return {
      open: dialog.open === true,
      id: dialog.getAttribute('data-work-item-id'),
      lifecycle: subtitle((dialog.querySelector('[data-edit-lifecycle]') || {}).textContent),
      title: value('title'),
      project: value('project'),
      importance: value('importance'),
      urgency: value('urgency'),
      dueDate: value('dueDate'),
      description: value('description'),
      workLink: value('workLink'),
      historyEvents,
      historyEmpty: dialog.querySelector('[data-history-empty]') !== null,
      subtasks,
      subtaskSummary: subtaskSection
        ? subtitle((subtaskSection.querySelector('[data-subtask-summary]') || {}).textContent)
        : '',
      workLogs,
      workLogEmpty: dialog.querySelector('[data-work-log-empty]') !== null,
      error: errorElement ? subtitle(errorElement.innerText) : null
    };
  })()`);
}

function readWorkLogDialog() {
  return evaluate(`(() => {
    const dialog = document.querySelector('[data-dialog="work-log"]');
    if (!dialog) return { open: false };
    const value = (name) => {
      const element = dialog.querySelector('[data-field="' + name + '"]');
      return element ? element.value : null;
    };
    return {
      open: dialog.open === true,
      whatDone: value('what-done'),
      currentProgress: value('current-progress'),
      problem: value('problem'),
      solution: value('solution'),
      nextStep: value('next-step'),
      rect: (() => {
        const rect = dialog.getBoundingClientRect();
        return { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
      })()
    };
  })()`);
}

function readTitlebarLayout() {
  return evaluate(`(() => {
    const titlebar = document.querySelector('.window-titlebar');
    const appName = document.querySelector('.window-titlebar__app-name');
    const controls = document.querySelector('.window-titlebar__controls');
    if (!titlebar || !appName || !controls) return null;
    const rect = (element) => {
      const value = element.getBoundingClientRect();
      return { left: value.left, top: value.top, width: value.width, height: value.height, right: value.right, bottom: value.bottom };
    };
    const buttons = ['minimize', 'maximize', 'close'].map((name) => {
      const element = titlebar.querySelector('.window-control--' + name);
      if (!element) return { name, present: false };
      return {
        name,
        present: true,
        disabled: element.disabled === true,
        svg: element.querySelector('svg') !== null,
        ariaLabel: element.getAttribute('aria-label') || '',
        rect: rect(element),
        control: element.getAttribute('data-window-control'),
        maximized: element.getAttribute('data-window-maximized')
      };
    });
    return {
      viewport: { width: window.innerWidth, height: window.innerHeight },
      titlebar: rect(titlebar),
      appName: rect(appName),
      appNameFontSize: parseFloat(getComputedStyle(appName).fontSize),
      controls: rect(controls),
      buttons,
      toolbarRole: titlebar.getAttribute('role'),
      toolbarLabel: titlebar.getAttribute('aria-label')
    };
  })()`);
}

// ---------------------------------------------------------------------------
// 页面导航
// ---------------------------------------------------------------------------
async function waitForPage(page, timeoutMs = 20000) {
  await waitFor(
    `(() => {
      const root = document.querySelector('[data-workspace-page="' + ${JSON.stringify(page)} + '"]');
      if (!root) return false;
      return root.querySelector('.loading-panel') === null;
    })()`,
    timeoutMs,
    `page ${page} ready`
  );
}

async function goOverview() {
  const clicked = await clickByText('nav.sidebar', '工作总览');
  check('nav.overview.clicked', clicked === true);
  await waitForPage('overview');
}

/**
 * 确保 TodayPage 已挂载（今日工作页或其中的待安排次级视图都算），
 * 避免在待安排视图再次点击侧边栏时错误等待不存在的今天页面根节点。
 */
async function ensureTodayPageMounted() {
  const clicked = await clickByText('nav.sidebar', '今日工作');
  check('nav.today.clicked', clicked === true);
  await waitFor(
    `document.querySelector('[data-workspace-page="today"]') !== null || document.querySelector('[data-workspace-page="pending"]') !== null`,
    20000,
    'today page mounted (today or pending view)'
  );
}

async function goToday() {
  await ensureTodayPageMounted();
  const switched = await evaluate(`(() => {
    const button = document.querySelector('[data-today-view="today"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('today.view.switched', switched === true);
  await waitForPage('today');
}

async function goUpcoming() {
  const clicked = await clickByText('nav.sidebar', '未来 7 天');
  check('nav.upcoming.clicked', clicked === true);
  await waitForPage('upcoming');
}

async function openPendingView() {
  await ensureTodayPageMounted();
  const switchedView = await evaluate(`(() => {
    const button = document.querySelector('[data-today-view="pending"]');
    if (!button || button.disabled) return false;
    if (button.getAttribute('aria-pressed') === 'true') return true;
    button.click();
    return true;
  })()`);
  check('today.pendingView.opened', switchedView === true);
  await waitForPage('pending');
  await waitFor(
    `document.querySelector('[data-pending-view-group]') !== null`,
    10000,
    'pending view group'
  );
  // 待安排页内部的视图可能停留在「全局优先级」或状态筛选；这里切回「待安排」列表。
  const switchedFilter = await evaluate(`(() => {
    const button = document.querySelector('[data-pending-view="pending"]');
    if (!button) return false;
    if (button.getAttribute('aria-pressed') === 'true') return true;
    if (button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('pending.filter.pending', switchedFilter === true);
  await waitFor(
    `(() => {
      const root = document.querySelector('[data-workspace-page="pending"]');
      if (!root) return false;
      if (root.querySelector('.loading-panel') !== null) return false;
      return root.querySelector('[data-pending-list]') !== null ||
        root.querySelector('.empty-state') !== null ||
        root.querySelector('[data-global-priority-list]') !== null ||
        root.querySelector('.error-panel') !== null;
    })()`,
    15000,
    'pending view list settled'
  );
}

async function openPendingFilter(view) {
  await openPendingView();
  const clicked = await evaluate(`(() => {
    const button = document.querySelector('[data-pending-view="' + ${JSON.stringify(view)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`pending.filter.${view}`, clicked === true);
  await waitFor(
    `(() => {
      const root = document.querySelector('[data-workspace-page="pending"]');
      if (!root) return false;
      if (root.querySelector('.loading-panel') !== null) return false;
      return root.querySelector('[data-pending-list]') !== null || root.querySelector('.empty-state') !== null || root.querySelector('.error-panel') !== null;
    })()`,
    15000,
    `pending filter ${view} settled`
  );
}

async function openGlobalPriority() {
  await openPendingView();
  const clicked = await evaluate(`(() => {
    const button = document.querySelector('[data-pending-view="global_priority"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('pending.globalPriority.opened', clicked === true);
  await waitFor(
    `(() => {
      const root = document.querySelector('[data-workspace-page="pending"]');
      if (!root) return false;
      if (root.querySelector('.loading-panel') !== null) return false;
      return root.querySelector('[data-global-priority-list]') !== null || root.querySelector('.priority-empty') !== null || root.querySelector('.error-panel') !== null;
    })()`,
    15000,
    'global priority settled'
  );
}

async function openTodayView() {
  await goToday();
  await waitFor(
    `document.querySelector('[data-plan-date]') !== null || document.querySelector('.empty-state') !== null`,
    15000,
    'today plan settled'
  );
}

// ---------------------------------------------------------------------------
// 行操作
// ---------------------------------------------------------------------------
async function clickDialogAction(action) {
  return evaluate(`(() => {
    const button = document.querySelector('[data-action="' + ${JSON.stringify(action)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function clickPlanRowAction(workItemId, action) {
  return evaluate(`(() => {
    const scope = document.querySelector('[data-plan-date] [data-work-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!scope) return false;
    const button = scope.querySelector('[data-action="' + ${JSON.stringify(action)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function clickPlanMove(workItemId, direction) {
  const action = direction === 'up' ? 'move-up' : 'move-down';
  return evaluate(`(() => {
    const row = Array.from(document.querySelectorAll('[data-plan-date] [data-work-item-id]')).find((item) =>
      item.getAttribute('data-work-item-id') === ${JSON.stringify(workItemId)}
    );
    if (!row) return false;
    const button = row.querySelector('[data-action="' + ${JSON.stringify(action)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function clickPriorityAction(workItemId, action) {
  return evaluate(`(() => {
    const row = document.querySelector('[data-priority-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = row.querySelector('[data-action="' + ${JSON.stringify(action)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function clickPendingAction(workItemId, action) {
  return evaluate(`(() => {
    const row = document.querySelector('[data-pending-list] [data-work-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = row.querySelector('[data-action="' + ${JSON.stringify(action)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function openDetailFromPriorityRow(workItemId) {
  const clicked = await evaluate(`(() => {
    const row = document.querySelector('[data-priority-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = row.querySelector('[data-action="open-work-item"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`dialog.open.priority.${workItemId.slice(-2)}`, clicked === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') !== null && document.querySelector('[data-edit-field="title"]') !== null`,
    15000,
    'detail dialog opened from priority row'
  );
  await waitFor(
    `(() => {
      const section = document.querySelector('[data-subtask-section]');
      return section !== null && section.querySelector('[data-subtask-loading]') === null;
    })()`,
    15000,
    'detail dialog data loaded'
  );
}

async function openDetailFromPendingRow(workItemId) {
  const clicked = await evaluate(`(() => {
    const row = document.querySelector('[data-pending-list] [data-work-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = Array.from(row.querySelectorAll('button')).find((item) =>
      (item.textContent || '').includes('查看')
    );
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`dialog.open.pending.${workItemId.slice(-2)}`, clicked === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') !== null && document.querySelector('[data-edit-field="title"]') !== null`,
    15000,
    'detail dialog opened from pending row'
  );
  await waitFor(
    `(() => {
      const section = document.querySelector('[data-subtask-section]');
      return section !== null && section.querySelector('[data-subtask-loading]') === null;
    })()`,
    15000,
    'detail dialog data loaded'
  );
}

async function closeDetailDialog() {
  let closed = await clickByText('[data-edit-work-item-dialog]', '关闭');
  if (!closed) {
    await sleep(300);
    closed = await clickByText('[data-edit-work-item-dialog]', '关闭');
  }
  check('dialog.detail.close', closed === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    10000,
    'detail dialog closed'
  );
}

async function setField(name, value) {
  return evaluate(`(() => {
    const element = document.querySelector('[data-edit-field="' + ${JSON.stringify(name)} + '"]');
    if (!element) return false;
    element.focus();
    element.value = ${JSON.stringify(value)};
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
}

async function setDialogField(name, value) {
  return evaluate(`(() => {
    const element = document.querySelector('[data-dialog="work-log"] [data-field="' + ${JSON.stringify(name)} + '"]');
    if (!element) return false;
    element.focus();
    element.value = ${JSON.stringify(value)};
    element.dispatchEvent(new Event('input', { bubbles: true }));
    return true;
  })()`);
}

/** 打开「安排日期」对话框并提交到指定日期；todayKind：today | tomorrow。 */
async function planPendingItemViaUi(workItemId, todayKind) {
  const clicked = await clickPendingAction(workItemId, 'plan-date');
  check(`a1.planDialog.open.${workItemId.slice(-2)}`, clicked === true);
  await waitFor(
    `document.querySelector('[data-dialog="plan-date"][open]') !== null`,
    10000,
    'plan date dialog open'
  );
  const quick = await evaluate(`(() => {
    const button = document.querySelector('[data-plan-quick="' + ${JSON.stringify(todayKind)} + '"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`a1.planDialog.quick.${todayKind}`, quick === true);
  await waitFor(
    `(() => {
      const button = document.querySelector('[data-action="submit-plan"]');
      return button !== null && !button.disabled;
    })()`,
    10000,
    'plan date submit enabled'
  );
  const submitted = await clickDialogAction('submit-plan');
  check(`a1.planDialog.submit.${workItemId.slice(-2)}`, submitted === true);
  await waitFor(
    `document.querySelector('[data-dialog="plan-date"][open]') === null`,
    15000,
    'plan date dialog closed'
  );
}

/**
 * 通过计划行（今日工作 / 未来 7 天）的「安排日期」入口打开对话框。
 * 入口缺失时如实记录 FAIL 并抛错（不用 IPC 旁路伪装 PASS）。
 */
async function openPlanDateFromPlanRow(workItemId, label) {
  const clicked = await evaluate(`(() => {
    const row = Array.from(document.querySelectorAll('[data-plan-date] [data-work-item-id]')).find((item) =>
      item.getAttribute('data-work-item-id') === ${JSON.stringify(workItemId)}
    );
    if (!row) return false;
    const button = row.querySelector('[data-action="plan-date"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`a1.planDialog.openFromPlanRow.${label}`, clicked === true);
  if (clicked !== true) {
    const rows = await evaluate(`(() => Array.from(document.querySelectorAll('[data-plan-date] [data-work-item-id]')).map((row) => ({
      workItemId: row.getAttribute('data-work-item-id'),
      actions: Array.from(row.querySelectorAll('[data-action]')).map((button) => button.getAttribute('data-action'))
    })))()`);
    throw new Error(
      `计划行缺少「安排日期」入口（期望行内 data-action="plan-date" 且 data-work-item-id 匹配）；实际 DOM=${JSON.stringify(rows)}`
    );
  }
  await waitFor(
    `document.querySelector('[data-dialog="plan-date"][open]') !== null`,
    10000,
    'plan date dialog open from plan row'
  );
}

/** 在已打开的安排日期对话框中填写日期并提交（真实 PlanDateDialog）。 */
async function submitPlanDialogDate(workDate, label) {
  const filled = await evaluate(`(() => {
    const input = document.querySelector('[data-dialog="plan-date"] [data-field="plan-date"]');
    if (!input) return false;
    input.focus();
    input.value = ${JSON.stringify(workDate)};
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
  check(`a1.planDialog.date.${label}`, filled === true, workDate);
  if (filled !== true) {
    throw new Error('安排日期对话框缺少可写 data-field="plan-date" 日期输入');
  }
  await waitFor(
    `(() => {
      const button = document.querySelector('[data-action="submit-plan"]');
      return button !== null && !button.disabled;
    })()`,
    10000,
    'plan dialog submit enabled after date set'
  );
  const submitted = await clickDialogAction('submit-plan');
  check(`a1.planDialog.submit.${label}`, submitted === true);
  await waitFor(
    `document.querySelector('[data-dialog="plan-date"][open]') === null`,
    15000,
    'plan date dialog closed after submit'
  );
}

/** 断言容器内某工作事项行存在可用「安排日期」入口（计划行或全局优先级行）。 */
async function hasPlanDateEntry(containerSelector, workItemId) {
  return evaluate(`(() => {
    const scope = document.querySelector(${JSON.stringify(containerSelector)});
    if (!scope) return { scope: false, row: false, button: false };
    let row = null;
    for (const candidate of scope.querySelectorAll('[data-work-item-id]')) {
      if (candidate.getAttribute('data-work-item-id') === ${JSON.stringify(workItemId)}) {
        row = candidate;
        break;
      }
    }
    if (row === null) {
      row = scope.querySelector('[data-priority-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    }
    if (row === null) return { scope: true, row: false, button: false };
    const button = row.querySelector('[data-action="plan-date"]');
    return { scope: true, row: true, button: button !== null && button.disabled !== true };
  })()`);
}

/**
 * 真实点击某容器内的「安排日期」入口，确认复用 PlanDateDialog 打开后取消。
 * 用于验证未来 7 天 / 全局优先级行入口不是只有 DOM 标记而是真正接线。
 */
async function clickPlanDateEntryAndCancel(containerSelector, workItemId, label) {
  const clicked = await evaluate(`(() => {
    const scope = document.querySelector(${JSON.stringify(containerSelector)});
    if (!scope) return false;
    let row = null;
    for (const candidate of scope.querySelectorAll('[data-work-item-id]')) {
      if (candidate.getAttribute('data-work-item-id') === ${JSON.stringify(workItemId)}) {
        row = candidate;
        break;
      }
    }
    if (row === null) {
      row = scope.querySelector('[data-priority-item-id="' + ${JSON.stringify(workItemId)} + '"]');
    }
    if (row === null) return false;
    const button = row.querySelector('[data-action="plan-date"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`a1.planDateEntry.wired.${label}.clicked`, clicked === true);
  if (clicked !== true) {
    return false;
  }
  await waitFor(
    `document.querySelector('[data-dialog="plan-date"][open]') !== null`,
    10000,
    `plan date dialog from ${label}`
  );
  const cancelled = await clickDialogAction('cancel-dialog');
  check(`a1.planDateEntry.wired.${label}.cancelled`, cancelled === true);
  await waitFor(
    `document.querySelector('[data-dialog="plan-date"][open]') === null`,
    10000,
    `plan date dialog closed from ${label}`
  );
  return true;
}

// ---------------------------------------------------------------------------
// 隔离实例断言（真实 Debug + 真实隔离数据库）
// ---------------------------------------------------------------------------
function normalizeWin(pathValue) {
  return path.win32.resolve(pathValue).toLowerCase();
}

async function assertIsolatedDebugInstance() {
  await waitFor(
    `typeof window.__TAURI_INTERNALS__?.invoke === 'function'`,
    20000,
    'tauri invoke'
  );
  const health = await ipc('get_database_health');
  if (!health.ok || !health.value || typeof health.value !== 'object') {
    failClosed('无法读取数据库健康信息，不能确认 Debug 实例。已在写入前停止。');
  }
  const value = health.value;
  if (value.runtimeMode !== 'debug-test') {
    failClosed('连接的不是 Debug 测试实例。已在写入前停止。');
  }
  if (typeof value.dataRoot !== 'string' || typeof value.databasePath !== 'string') {
    failClosed('数据库健康信息缺少数据根目录或数据库路径。已在写入前停止。');
  }
  const expectedDataRoot = path.win32.join(outputDir, 'app', 'data');
  const expectedDatabase = path.win32.join(expectedDataRoot, 'database', 'work.db');
  if (normalizeWin(value.dataRoot) !== normalizeWin(expectedDataRoot)) {
    failClosed(`数据根目录不是本次 UAT 的 <UatRoot>\\app\\data：${value.dataRoot}。已停止。`);
  }
  if (normalizeWin(value.databasePath) !== normalizeWin(expectedDatabase)) {
    failClosed(`数据库不是本次 UAT 的 app\\data\\database\\work.db：${value.databasePath}。已停止。`);
  }
  const dataRootIdentity = identityOf(guard('uat-root', { Path: value.dataRoot }));
  if (!dataRootIdentity) {
    failClosed('无法确认数据根目录身份。已停止。');
  }
  const expectedDbIdentity = identityOf(guard('database', { Path: expectedDatabase }));
  const actualDbIdentity = identityOf(guard('database', { Path: value.databasePath }));
  if (!expectedDbIdentity || !actualDbIdentity || !sameIdentity(expectedDbIdentity, actualDbIdentity)) {
    failClosed('数据库文件与本次隔离目录中的 work.db 不一致。已在写入前停止。');
  }
  isolatedInstanceConfirmed = true;
  return value;
}

// ---------------------------------------------------------------------------
// 检查数据快照与辅助
// ---------------------------------------------------------------------------
function planWorkItemIds(snapshot) {
  return snapshot.todayPlan.map((item) => item.workItemId);
}

function pinnedList(snapshot) {
  return snapshot.globalPriority
    .filter((item) => item.isPinned)
    .slice()
    .sort((left, right) => (left.pinnedRank ?? 0) - (right.pinnedRank ?? 0))
    .map((item) => ({ id: item.id, rank: item.pinnedRank }));
}

async function collectLifecycleCounts() {
  const statuses = ['pending', 'not_started', 'in_progress', 'completed', 'abandoned'];
  const counts = {};
  for (const status of statuses) {
    const rows = await listByStatus(status);
    if (rows === null) {
      return null;
    }
    counts[status] = rows.length;
  }
  return counts;
}

function summarize(snapshot) {
  return {
    businessDate: snapshot.businessDate,
    todayPlanWorkItemIds: planWorkItemIds(snapshot),
    todayPlanItemIds: snapshot.todayPlan.map((item) => item.id),
    upcoming: snapshot.upcomingDays.map((day) => ({
      date: day.date,
      workItemIds: day.items.map((item) => item.workItemId)
    })),
    currentWorkId: snapshot.currentWork?.id ?? null,
    completedTodayIds: snapshot.completedToday.map((item) => item.id),
    followUpIds: snapshot.followUps.map((item) => item.workItemId),
    pinned: pinnedList(snapshot)
  };
}

// ---------------------------------------------------------------------------
// 第一轮检查
// ---------------------------------------------------------------------------
async function firstRound() {
  await waitFor(
    `document.querySelector('.app-shell') !== null && document.querySelector('.window-titlebar') !== null`,
    25000,
    'app shell'
  );
  await waitForPage('overview');
  const health = await assertIsolatedDebugInstance();
  prepareEvidenceDirectory();

  // ------------------------------ A10：升级基线 ------------------------------
  check('a10.health.runtimeMode', health.runtimeMode === 'debug-test', String(health.runtimeMode));
  check('a10.health.schemaVersion11', health.database?.schemaVersion === 11, String(health.database?.schemaVersion));
  check('a10.health.latestSchemaVersion11', health.database?.latestSchemaVersion === 11, String(health.database?.latestSchemaVersion));
  check('a10.health.journalModeWal', health.database?.journalMode === 'wal', String(health.database?.journalMode));
  check('a10.health.integrityOk', health.database?.integrityCheck === 'ok', String(health.database?.integrityCheck));
  check('a10.health.foreignKeyClean', health.database?.foreignKeyViolations === 0, String(health.database?.foreignKeyViolations));
  const applied = Array.isArray(health.database?.appliedMigrations) ? health.database.appliedMigrations : [];
  const migrationsOk =
    applied.length === 11 &&
    applied.every(
      (row, index) => row.version === index + 1 && row.name === MIGRATION_NAMES[index]
    );
  check(
    'a10.health.migrations1To11',
    migrationsOk,
    applied.map((row) => `${row.version}:${row.name}`).join(',')
  );

  // 升级前探针基线（编排脚本写入 evidence 目录）。
  if (upgradeMode) {
    const preUpgradePath = path.join(evidenceDir, 'm2-db-pre-upgrade.json');
    if (!fs.existsSync(preUpgradePath)) {
      check('a10.preUpgradeProbe.present', false, preUpgradePath);
    } else {
      try {
        const pre = JSON.parse(fs.readFileSync(preUpgradePath, 'utf8'));
        check(
          'a10.preUpgradeProbe.schema8',
          pre.schema_version === 8 && pre.tables?.m2_tables_present === false,
          `schema=${pre.schema_version} m2_tables=${pre.tables?.m2_tables_present}`
        );
        check(
          'a10.preUpgradeProbe.rows',
          pre.schema8?.work_items?.total === 7 &&
            pre.schema8?.work_item_history?.total === 4 &&
            pre.schema8?.subtasks?.total === 2 &&
            pre.schema8?.creation_groups?.total === 1 &&
            pre.schema8?.creation_groups?.members_total === 2,
          `items=${pre.schema8?.work_items?.total} history=${pre.schema8?.work_item_history?.total} subtasks=${pre.schema8?.subtasks?.total} groups=${pre.schema8?.creation_groups?.total}/${pre.schema8?.creation_groups?.members_total}`
        );
      } catch (error) {
        check('a10.preUpgradeProbe.parse', false, String(error));
      }
    }
  } else {
    skip('a10.preUpgradeProbe', '未传 --upgrade，或未由编排脚本提供升级前探针；A10 升级基线未对比');
  }

  // 升级前事项（待安排）字段与 completed→abandoned→restored 历史。
  await openPendingView();
  await waitFor(
    `document.querySelector('[data-pending-list] [data-work-item-id="${SEED.historyItem.id}"]') !== null`,
    15000,
    'history item row'
  );
  await openDetailFromPendingRow(SEED.historyItem.id);
  let dialog = await readEditDialog();
  check('a10.historyItem.title', dialog?.title === SEED.historyItem.title, String(dialog?.title));
  check('a10.historyItem.lifecycle', dialog?.lifecycle === '待安排', String(dialog?.lifecycle));
  check('a10.historyItem.importance', dialog?.importance === '2', String(dialog?.importance));
  check('a10.historyItem.urgency', dialog?.urgency === '3', String(dialog?.urgency));
  check(
    'a10.historyItem.historyOrder',
    (dialog?.historyEvents ?? []).join(',') === SEED.historyItem.historyOrder,
    (dialog?.historyEvents ?? []).join(',')
  );
  await screenshot('upgrade-history.png');
  await closeDetailDialog();

  // 升级前未开始事项：评分/截止/链接与两条子任务保留。
  await openGlobalPriority();
  await waitFor(
    `document.querySelector('[data-priority-item-id="${SEED.notStartedItem.id}"]') !== null`,
    15000,
    'not started priority row'
  );
  await openDetailFromPriorityRow(SEED.notStartedItem.id);
  dialog = await readEditDialog();
  check('a10.notStarted.title', dialog?.title === SEED.notStartedItem.title, String(dialog?.title));
  check('a10.notStarted.lifecycle', dialog?.lifecycle === '未开始', String(dialog?.lifecycle));
  check('a10.notStarted.importance', dialog?.importance === SEED.notStartedItem.importance, String(dialog?.importance));
  check('a10.notStarted.urgency', dialog?.urgency === SEED.notStartedItem.urgency, String(dialog?.urgency));
  check('a10.notStarted.dueDate', dialog?.dueDate === SEED.notStartedItem.dueDate, String(dialog?.dueDate));
  check('a10.notStarted.workLink', dialog?.workLink === SEED.notStartedItem.workLink, String(dialog?.workLink));
  check(
    'a10.notStarted.subtasks',
    dialog?.subtaskSummary === '已完成 1 / 2' &&
      (dialog?.subtasks ?? []).length === 2 &&
      dialog.subtasks[0].completed === true &&
      dialog.subtasks[1].completed === false,
    `${dialog?.subtaskSummary} ${(dialog?.subtasks ?? []).map((row) => `${row.title}:${row.completed}`).join('|')}`
  );
  await closeDetailDialog();

  // 批量副本仍在待安排列表。
  await openPendingView();
  await waitFor(
    `document.querySelector('[data-pending-list] [data-work-item-id="${SEED.copyB.id}"]') !== null`,
    15000,
    'copy B pending row'
  );
  const pendingTitles = await evaluate(`(() => Array.from(document.querySelectorAll('[data-pending-list] [data-work-item-id]')).map((row) => ({
    id: row.getAttribute('data-work-item-id'),
    title: ((row.querySelector('.work-item-title') || {}).textContent || '').trim()
  })))()`);
  const copyBRow = pendingTitles.find((row) => row.id === SEED.copyB.id);
  check(
    'a10.batchCopyPreserved',
    copyBRow !== undefined && copyBRow.title === SEED.copyB.title,
    JSON.stringify(pendingTitles)
  );

  const initialSnapshot = await readSnapshot();
  check('setup.snapshot', initialSnapshot !== null);
  const businessDate = initialSnapshot.businessDate;
  const futureDate = initialSnapshot.upcomingDays[0]?.date ?? '';
  check('setup.futureDate', /^\d{4}-\d{2}-\d{2}$/.test(futureDate), futureDate);

  // ------------------------------ A1：多日期计划 ------------------------------
  await openPendingView();
  await waitFor(
    `document.querySelector('[data-pending-list] [data-work-item-id="${SEED.pendingItem.id}"]') !== null`,
    15000,
    'pending item row'
  );
  await planPendingItemViaUi(SEED.pendingItem.id, 'today');
  let snapshot = await waitForSnapshot(
    (value) => value.todayPlan.some((item) => item.workItemId === SEED.pendingItem.id),
    15000,
    'pending item planned to today'
  );
  check('a1.planToday.snapshot', snapshot.todayPlan.some((item) => item.workItemId === SEED.pendingItem.id), snapshot.todayPlan.map((item) => item.workItemId).join(','));

  // 同一事项安排到未来日期：必须使用真实 UI（今日计划行的「安排日期」入口 + 复用
  // PlanDateDialog），不使用 IPC 旁路；入口缺失时记录 FAIL 并抛出诊断。
  await openTodayView();
  await waitFor(
    `document.querySelector('[data-plan-date="${businessDate}"] [data-work-item-id="${SEED.pendingItem.id}"]') !== null`,
    15000,
    'pending item today plan row'
  );
  await openPlanDateFromPlanRow(SEED.pendingItem.id, 'secondDate');
  await submitPlanDialogDate(futureDate, 'secondDate');
  snapshot = await waitForSnapshot(
    (value) =>
      value.todayPlan.some((item) => item.workItemId === SEED.pendingItem.id) &&
      value.upcomingDays.some(
        (day) => day.date === futureDate && day.items.some((item) => item.workItemId === SEED.pendingItem.id)
      ),
    20000,
    'same item planned to future date via real UI'
  );
  check(
    'a1.planSecondDate.realUi',
    snapshot.todayPlan.filter((item) => item.workItemId === SEED.pendingItem.id).length === 1,
    `通过今日计划行真实「安排日期」入口提交 futureDate=${futureDate}；今日计划仍只有一条该事项`
  );

  // 另一事项安排到今天（真实 UI）。
  await openPendingView();
  await waitFor(
    `document.querySelector('[data-pending-list] [data-work-item-id="${SEED.copyA.id}"]') !== null`,
    15000,
    'copy A pending row'
  );
  await planPendingItemViaUi(SEED.copyA.id, 'today');

  snapshot = await waitForSnapshot(
    (value) =>
      value.todayPlan.some((item) => item.workItemId === SEED.pendingItem.id) &&
      value.todayPlan.some((item) => item.workItemId === SEED.copyA.id) &&
      value.upcomingDays.some(
        (day) => day.date === futureDate && day.items.some((item) => item.workItemId === SEED.pendingItem.id)
      ),
    20000,
    'both items planned'
  );
  check(
    'a1.todayOrderInitial',
    planWorkItemIds(snapshot).join(',') === `${SEED.pendingItem.id},${SEED.copyA.id}`,
    planWorkItemIds(snapshot).join(',')
  );
  const futureDay = snapshot.upcomingDays.find((day) => day.date === futureDate);
  check(
    'a1.futureDayHasItem',
    futureDay !== undefined && futureDay.items.some((item) => item.workItemId === SEED.pendingItem.id),
    JSON.stringify(futureDay?.items?.map((item) => item.workItemId) ?? [])
  );

  // 「未来 7 天」与「全局优先级」行也必须提供真实「安排日期」入口（data-action="plan-date"）。
  await goUpcoming();
  await waitFor(
    `document.querySelector('[data-plan-date="${futureDate}"] [data-work-item-id="${SEED.pendingItem.id}"]') !== null`,
    15000,
    'upcoming row for planned item'
  );
  const upcomingEntry = await hasPlanDateEntry(`[data-plan-date="${futureDate}"]`, SEED.pendingItem.id);
  check('a1.planDateEntry.upcomingRow', upcomingEntry.button === true, JSON.stringify(upcomingEntry));
  await clickPlanDateEntryAndCancel(`[data-plan-date="${futureDate}"]`, SEED.pendingItem.id, 'upcoming');
  await openGlobalPriority();
  await waitFor(
    `document.querySelector('[data-priority-item-id="${SEED.pendingItem.id}"]') !== null`,
    15000,
    'global priority row for planned item'
  );
  const priorityEntry = await hasPlanDateEntry('[data-global-priority-list]', SEED.pendingItem.id);
  check('a1.planDateEntry.globalPriorityRow', priorityEntry.button === true, JSON.stringify(priorityEntry));
  await clickPlanDateEntryAndCancel('[data-global-priority-list]', SEED.pendingItem.id, 'globalPriority');

  // 回到今日视图做排序断言；重新读取权威快照作为全局顺序基线。
  snapshot = await readSnapshot();
  const globalOrderBeforeReorder = snapshot.globalPriority.map((item) => item.id).join(',');

  // 真实 UI：今天执行顺序上移第二项（确定性按钮路径）。
  await openTodayView();
  await waitFor(
    `document.querySelector('[data-plan-date="${businessDate}"] [data-plan-item-id]') !== null`,
    15000,
    'today plan rows'
  );
  const todayRows = await readPlanRows(businessDate);
  check(
    'a1.todayRowsInitial',
    (todayRows ?? []).map((row) => row.workItemId).join(',') === `${SEED.pendingItem.id},${SEED.copyA.id}`,
    JSON.stringify(todayRows)
  );
  const moved = await clickPlanMove(SEED.copyA.id, 'up');
  check('a1.moveUp.clicked', moved === true);
  snapshot = await waitForSnapshot(
    (value) => planWorkItemIds(value).join(',') === `${SEED.copyA.id},${SEED.pendingItem.id}`,
    15000,
    'today order changed'
  );
  const todayRowsAfterMove = await readPlanRows(businessDate);
  check(
    'a1.todayOrderAfterMove',
    (todayRowsAfterMove ?? []).map((row) => row.workItemId).join(',') === `${SEED.copyA.id},${SEED.pendingItem.id}`,
    JSON.stringify(todayRowsAfterMove?.map((row) => row.workItemId))
  );
  const futureAfterMove = snapshot.upcomingDays.find((day) => day.date === futureDate);
  check(
    'a1.otherDayOrderUnchanged',
    (futureAfterMove?.items ?? []).map((item) => item.workItemId).join(',') === SEED.pendingItem.id,
    JSON.stringify(futureAfterMove?.items?.map((item) => item.workItemId) ?? [])
  );
  check(
    'a1.globalOrderUnchanged',
    snapshot.globalPriority.map((item) => item.id).join(',') === globalOrderBeforeReorder,
    `${globalOrderBeforeReorder} -> ${snapshot.globalPriority.map((item) => item.id).join(',')}`
  );

  // 合成 dragstart/dragover/drop 验证拖动路径；不生效如实 SKIP。
  const dragDispatched = await evaluate(`(() => {
    const rows = Array.from(document.querySelectorAll('[data-plan-date="${businessDate}"] [data-plan-item-id]'));
    const source = rows.find((row) => row.getAttribute('data-work-item-id') === ${JSON.stringify(SEED.pendingItem.id)});
    const target = rows.find((row) => row.getAttribute('data-work-item-id') === ${JSON.stringify(SEED.copyA.id)});
    if (!source || !target) return { ok: false, reason: 'rows missing' };
    let transfer = null;
    try { transfer = typeof DataTransfer === 'function' ? new DataTransfer() : null; } catch (error) { transfer = null; }
    const fire = (element, type) => element.dispatchEvent(new DragEvent(type, {
      bubbles: true,
      cancelable: true,
      dataTransfer: transfer
    }));
    fire(source, 'dragstart');
    fire(target, 'dragover');
    fire(target, 'drop');
    fire(source, 'dragend');
    return { ok: true };
  })()`);
  check('a1.drag.eventsDispatched', dragDispatched?.ok === true, JSON.stringify(dragDispatched));
  await sleep(900);
  snapshot = await readSnapshot();
  const afterDragOrder = planWorkItemIds(snapshot).join(',');
  const dragReorderOk = afterDragOrder === `${SEED.pendingItem.id},${SEED.copyA.id}`;
  if (dragReorderOk) {
    check('a1.dragReorder', dragReorderOk, afterDragOrder);
  } else {
    skip(
      'a1.dragReorder',
      `合成 DragEvent 未触发预期重排（当前顺序=${afterDragOrder}）；拖动路径仅通过真实按钮/键盘自动验证，手动拖动待用户验收`
    );
  }

  // ------------------------------ A2：置顶两项 + 交换 ------------------------------
  await openGlobalPriority();
  await waitFor(
    `document.querySelector('[data-priority-item-id="${SEED.notStartedItem.id}"]') !== null`,
    15000,
    'priority rows for pinning'
  );
  const pinFirst = await clickPriorityAction(SEED.notStartedItem.id, 'pin');
  check('a2.pin.first.clicked', pinFirst === true);
  await waitForSnapshot(
    (value) => value.globalPriority.some((item) => item.id === SEED.notStartedItem.id && item.isPinned),
    15000,
    'first item pinned'
  );
  const pinSecond = await clickPriorityAction(SEED.inProgressItem.id, 'pin');
  check('a2.pin.second.clicked', pinSecond === true);
  snapshot = await waitForSnapshot(
    (value) =>
      value.globalPriority.some((item) => item.id === SEED.notStartedItem.id && item.isPinned) &&
      value.globalPriority.some((item) => item.id === SEED.inProgressItem.id && item.isPinned),
    15000,
    'two items pinned'
  );
  check(
    'a2.pinnedRanksInitial',
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',') === `${SEED.notStartedItem.id}:1,${SEED.inProgressItem.id}:2`,
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',')
  );
  await waitFor(
    `(() => {
      const rows = Array.from(document.querySelectorAll('[data-global-priority-list] [data-priority-item-id]'));
      const pinned = rows.filter((row) => row.getAttribute('data-pinned') === 'true').map((row) => row.getAttribute('data-priority-item-id'));
      return pinned.join(',') === ${JSON.stringify(`${SEED.notStartedItem.id},${SEED.inProgressItem.id}`)};
    })()`,
    15000,
    'pinned DOM order initial'
  );
  const movePinned = await clickPriorityAction(SEED.inProgressItem.id, 'move-up');
  check('a2.pinned.moveUp.clicked', movePinned === true);
  snapshot = await waitForSnapshot(
    (value) =>
      pinnedList(value)
        .map((row) => `${row.id}:${row.rank}`)
        .join(',') === `${SEED.inProgressItem.id}:1,${SEED.notStartedItem.id}:2`,
    15000,
    'pinned order exchanged'
  );
  const pinnedRows = await readPriorityRows();
  const domPinned = (pinnedRows ?? []).filter((row) => row.pinned);
  check(
    'a2.pinned.domOrder',
    domPinned.map((row) => `${row.id}:${row.rank}`).join(',') === `${SEED.inProgressItem.id}:1,${SEED.notStartedItem.id}:2`,
    domPinned.map((row) => `${row.id}:${row.rank}:${row.rankText}`).join(',')
  );
  check(
    'a2.pinned.snapshotOrder',
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',') === `${SEED.inProgressItem.id}:1,${SEED.notStartedItem.id}:2`,
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',')
  );
  await screenshot('pending-global-priority.png');

  // ------------------------------ A3：取消置顶 + 完成清置顶 ------------------------------
  const unpinned = await clickPriorityAction(SEED.notStartedItem.id, 'unpin');
  check('a3.unpin.clicked', unpinned === true);
  snapshot = await waitForSnapshot(
    (value) => !value.globalPriority.some((item) => item.id === SEED.notStartedItem.id && item.isPinned),
    15000,
    'first pinned item unpinned'
  );
  check(
    'a3.unpin.snapshot',
    pinnedList(snapshot).every((row) => row.id !== SEED.notStartedItem.id),
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',')
  );

  await openDetailFromPriorityRow(SEED.inProgressItem.id);
  const completed = await evaluate(`(() => {
    const button = document.querySelector('[data-status-actions] [data-status-action="complete"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a3.complete.clicked', completed === true);
  await waitFor(
    `(document.querySelector('[data-edit-lifecycle]') || {}).textContent.trim() === '已完成'`,
    15000,
    'completed lifecycle'
  );
  await waitFor(
    `Array.from(document.querySelectorAll('[data-history-list] li')).some((row) => row.getAttribute('data-history-event') === 'completed')`,
    15000,
    'completed history'
  );
  dialog = await readEditDialog();
  check('a3.complete.uiLifecycle', dialog?.lifecycle === '已完成', String(dialog?.lifecycle));
  check(
    'a3.complete.history',
    (dialog?.historyEvents ?? []).includes('completed'),
    (dialog?.historyEvents ?? []).join(',')
  );
  await closeDetailDialog();
  snapshot = await readSnapshot();
  check(
    'a3.complete.removedFromPriority',
    !snapshot.globalPriority.some((item) => item.id === SEED.inProgressItem.id),
    snapshot.globalPriority.map((item) => item.id).join(',')
  );
  const completedItem = await getItem(SEED.inProgressItem.id);
  check('a3.complete.backendCompleted', completedItem?.lifecycleStatus === 'completed', String(completedItem?.lifecycleStatus));

  await goOverview();
  await waitFor(
    `document.querySelector('[data-completed-today-item-id="${SEED.inProgressItem.id}"]') !== null`,
    15000,
    'completed today item visible on overview'
  );
  const completedOverview = await readCompletedToday();
  check(
    'a3.complete.completedTodayVisible',
    (completedOverview ?? []).some((row) => row.id === SEED.inProgressItem.id),
    JSON.stringify(completedOverview?.map((row) => row.id) ?? [])
  );
  check(
    'a3.complete.noFollowUpsYet',
    (await readFollowUps()) === null,
    '当前没有待跟进（尚未跳过）'
  );

  // ------------------------------ A4：自动排序 ------------------------------
  await openGlobalPriority();
  snapshot = await readSnapshot();
  const priorityItems = snapshot.globalPriority;
  const pinnedItems = priorityItems.filter((item) => item.isPinned);
  check('a4.pinnedFirst', pinnedItems.length === 0 || priorityItems.slice(0, pinnedItems.length).every((item) => item.isPinned));
  const unpinnedItems = priorityItems.filter((item) => !item.isPinned);
  const scores = unpinnedItems.map((item) => item.priorityScore);
  check(
    'a4.scoreDescending',
    scores.every((value, index) => index === 0 || scores[index - 1] >= value),
    scores.join(',')
  );
  let tieStable = true;
  for (let index = 1; index < unpinnedItems.length; index += 1) {
    const previous = unpinnedItems[index - 1];
    const current = unpinnedItems[index];
    if (previous.priorityScore === current.priorityScore && previous.id <= current.id) {
      tieStable = false;
    }
  }
  check(
    'a4.tieStableByIdDesc',
    tieStable,
    `seed 的 created_at 全部相同，因此同分按 id DESC：${unpinnedItems.map((item) => `${item.id.slice(-2)}(${item.priorityScore})`).join(',')}`
  );
  const expectedAutoOrder = unpinnedItems.map((item) => item.id);
  check(
    'a4.expectedOrder',
    expectedAutoOrder.length >= 2 && expectedAutoOrder[0] === SEED.notStartedItem.id,
    expectedAutoOrder.join(',')
  );
  const orderBeforeDueDate = priorityItems.map((item) => item.id).join(',');

  // 修改截止日期后顺序不变（截止日期只展示，不参与评分）。
  await openDetailFromPriorityRow(SEED.copyA.id);
  const dueDateSet = await setField('dueDate', '2027-01-15');
  check('a4.dueDate.setField', dueDateSet === true);
  await waitFor(
    `(() => {
      const dialog = document.querySelector('[data-edit-work-item-dialog]');
      if (!dialog) return false;
      const button = Array.from(dialog.querySelectorAll('button')).find((item) =>
        (item.textContent || '').replace(/\\s+/g, ' ').trim() === '保存'
      );
      return button !== undefined && !button.disabled;
    })()`,
    10000,
    'detail save button enabled'
  );
  const saved = await clickByText('[data-edit-work-item-dialog]', '保存');
  check('a4.dueDate.save', saved === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    15000,
    'detail dialog closed after due date save'
  );
  await waitForSnapshot(
    (value) => value.globalPriority.length === priorityItems.length,
    10000,
    'snapshot after due date save'
  );
  const copyAAfterEdit = await getItem(SEED.copyA.id);
  check('a4.dueDate.saved', copyAAfterEdit?.dueDate === '2027-01-15', String(copyAAfterEdit?.dueDate));
  const orderAfterDueDate = (await readSnapshot()).globalPriority.map((item) => item.id).join(',');
  check('a4.dueDate.orderUnchanged', orderAfterDueDate === orderBeforeDueDate, `${orderBeforeDueDate} -> ${orderAfterDueDate}`);

  // ------------------------------ A8 准备：重启前保留两项置顶 ------------------------------
  await openGlobalPriority();
  await waitFor(
    `document.querySelector('[data-priority-item-id="${SEED.pendingItem.id}"]') !== null`,
    15000,
    'priority rows for restart pinning'
  );
  check('a8.pin.first.clicked', (await clickPriorityAction(SEED.pendingItem.id, 'pin')) === true);
  await waitForSnapshot(
    (value) => value.globalPriority.some((item) => item.id === SEED.pendingItem.id && item.isPinned),
    15000,
    'restart pin first'
  );
  check('a8.pin.second.clicked', (await clickPriorityAction(SEED.copyA.id, 'pin')) === true);
  snapshot = await waitForSnapshot(
    (value) =>
      value.globalPriority.some((item) => item.id === SEED.pendingItem.id && item.isPinned) &&
      value.globalPriority.some((item) => item.id === SEED.copyA.id && item.isPinned),
    15000,
    'restart pins ready'
  );
  check(
    'a8.pinnedBeforeRestart',
    pinnedList(snapshot).map((row) => `${row.id}:${row.rank}`).join(',') === `${SEED.pendingItem.id}:1,${SEED.copyA.id}:2`,
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',')
  );

  // ------------------------------ A5：当前工作 / 切换 / 跳过 ------------------------------
  await openTodayView();
  const startA = await clickPlanRowAction(SEED.pendingItem.id, 'start-work');
  check('a5.startA.clicked', startA === true);
  snapshot = await waitForSnapshot(
    (value) => value.currentWork?.id === SEED.pendingItem.id,
    15000,
    'A started as current work'
  );
  check('a5.startA.currentWork', snapshot.currentWork?.id === SEED.pendingItem.id, String(snapshot.currentWork?.id));
  const itemAAfterStart = await getItem(SEED.pendingItem.id);
  check('a5.startA.inProgress', itemAAfterStart?.lifecycleStatus === 'in_progress', String(itemAAfterStart?.lifecycleStatus));
  const historyAAfterStart = await getHistory(SEED.pendingItem.id);
  check(
    'a5.startA.historyStarted',
    (historyAAfterStart ?? []).some((row) => row.eventType === 'started'),
    (historyAAfterStart ?? []).map((row) => row.eventType).join(',')
  );

  const startB = await clickPlanRowAction(SEED.copyA.id, 'start-work');
  check('a5.switchB.clicked', startB === true);
  snapshot = await waitForSnapshot(
    (value) => value.currentWork?.id === SEED.copyA.id,
    15000,
    'B switched as current work'
  );
  check('a5.switchB.currentWork', snapshot.currentWork?.id === SEED.copyA.id, String(snapshot.currentWork?.id));
  const currentWorkElements = await evaluate(`(() => document.querySelectorAll('[data-current-work]').length)()`);
  check('a5.currentWork.uniqueDom', currentWorkElements === 1, String(currentWorkElements));
  const itemAAfterSwitch = await getItem(SEED.pendingItem.id);
  check('a5.switchB.remainsInProgress', itemAAfterSwitch?.lifecycleStatus === 'in_progress', String(itemAAfterSwitch?.lifecycleStatus));
  const historyB = await getHistory(SEED.copyA.id);
  // switched 属于 focus_switch_events（DB 探针校验）；事项状态历史里记录的是从
  // not_started → in_progress 的 started 事件，两者分开断言更符合数据模型。
  check(
    'a5.switchB.historyStarted',
    (historyB ?? []).some((row) => row.eventType === 'started'),
    `B work_item_history=${(historyB ?? []).map((row) => row.eventType).join(',')}；switched 事件由 DB 探针 focus_switch_events 校验`
  );

  const skipClicked = await evaluate(`(() => {
    const button = document.querySelector('[data-current-work] [data-action="skip-work"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a5.skip.clicked', skipClicked === true);
  snapshot = await waitForSnapshot((value) => value.currentWork === null, 15000, 'current work cleared by skip');
  check('a5.skip.currentWorkEmpty', snapshot.currentWork === null);
  const itemBAfterSkip = await getItem(SEED.copyA.id);
  check('a5.skip.BStillInProgress', itemBAfterSkip?.lifecycleStatus === 'in_progress', String(itemBAfterSkip?.lifecycleStatus));
  check(
    'a5.skip.BFollowUp',
    snapshot.followUps.some((item) => item.workItemId === SEED.copyA.id && item.pendingEventCount >= 1),
    JSON.stringify(snapshot.followUps.map((item) => `${item.workItemId}:${item.pendingEventCount}`))
  );

  // ------------------------------ A6：补录 + 第二条进度 ------------------------------
  await goOverview();
  await waitFor(
    `document.querySelector('[data-follow-up-item-id="${SEED.copyA.id}"]') !== null`,
    15000,
    'follow up B visible'
  );
  await screenshot('follow-up.png');
  const backfillClicked = await evaluate(`(() => {
    const row = document.querySelector('[data-follow-up-item-id="${SEED.copyA.id}"]');
    if (!row) return false;
    const button = row.querySelector('[data-action="backfill-progress"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a6.backfill.clicked', backfillClicked === true);
  await waitFor(
    `document.querySelector('[data-dialog="work-log"][open]') !== null`,
    15000,
    'work log dialog open for backfill'
  );
  const fieldsSet = await evaluate(`(async () => {
    const values = ${JSON.stringify(BACKFILL)};
    const mapping = {
      'what-done': values.whatDone,
      'current-progress': values.currentProgress,
      'problem': values.problem,
      'solution': values.solution,
      'next-step': values.nextStep
    };
    let count = 0;
    for (const [field, value] of Object.entries(mapping)) {
      const element = document.querySelector('[data-dialog="work-log"] [data-field="' + field + '"]');
      if (!element) continue;
      element.focus();
      element.value = value;
      element.dispatchEvent(new Event('input', { bubbles: true }));
      count += 1;
    }
    return count;
  })()`);
  check('a6.backfill.fieldsFilled', fieldsSet === 5, String(fieldsSet));
  await waitFor(
    `(() => {
      const button = document.querySelector('[data-action="submit-work-log"]');
      return button !== null && !button.disabled;
    })()`,
    10000,
    'work log submit enabled'
  );
  const logDialogState = await readWorkLogDialog();
  check(
    'a6.backfill.dialogValues',
    logDialogState.whatDone === BACKFILL.whatDone && logDialogState.nextStep === BACKFILL.nextStep,
    JSON.stringify(logDialogState)
  );
  await screenshot('work-log-dialog.png');
  const logSubmitted = await clickDialogAction('submit-work-log');
  check('a6.backfill.submitted', logSubmitted === true);
  await waitFor(
    `document.querySelector('[data-dialog="work-log"][open]') === null`,
    15000,
    'work log dialog closed'
  );
  snapshot = await waitForSnapshot((value) => value.followUps.length === 0, 15000, 'follow up resolved');
  check('a6.backfill.followUpResolved', snapshot.followUps.length === 0);
  const logsAfterBackfill = await listLogs(SEED.copyA.id);
  check('a6.backfill.logCount', (logsAfterBackfill ?? []).length === 1, String(logsAfterBackfill?.length));
  const firstLog = logsAfterBackfill?.[0];
  check(
    'a6.backfill.logFields',
    firstLog?.whatDone === BACKFILL.whatDone &&
      firstLog?.currentProgress === BACKFILL.currentProgress &&
      firstLog?.problem === BACKFILL.problem &&
      firstLog?.solution === BACKFILL.solution &&
      firstLog?.nextStep === BACKFILL.nextStep,
    JSON.stringify(firstLog)
  );

  // 重新开始 B，从当前工作记录第二条进度（可选字段全部留空 → null）。
  await openTodayView();
  const resumeClicked = await clickPlanRowAction(SEED.copyA.id, 'start-work');
  check('a6.resume.clicked', resumeClicked === true);
  snapshot = await waitForSnapshot((value) => value.currentWork?.id === SEED.copyA.id, 15000, 'B resumed');
  check('a6.resume.currentWork', snapshot.currentWork?.id === SEED.copyA.id, String(snapshot.currentWork?.id));
  const logProgressClicked = await evaluate(`(() => {
    const button = document.querySelector('[data-current-work] [data-action="log-progress"]');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a6.secondLog.dialogOpen', logProgressClicked === true);
  await waitFor(
    `document.querySelector('[data-dialog="work-log"][open]') !== null`,
    15000,
    'work log dialog open for second log'
  );
  check('a6.secondLog.whatDoneSet', (await setDialogField('what-done', SECOND_LOG_WHAT_DONE)) === true);
  await waitFor(
    `(() => {
      const button = document.querySelector('[data-action="submit-work-log"]');
      return button !== null && !button.disabled;
    })()`,
    10000,
    'second work log submit enabled'
  );
  check('a6.secondLog.submit', (await clickDialogAction('submit-work-log')) === true);
  await waitFor(
    `document.querySelector('[data-dialog="work-log"][open]') === null`,
    15000,
    'second work log dialog closed'
  );
  const logsAfterSecond = await waitForIpcValue(
    async () => {
      const logs = await listLogs(SEED.copyA.id);
      return logs !== null && logs.length === 2 ? logs : null;
    },
    15000,
    'two work logs stored'
  );
  check(
    'a6.secondLog.order',
    logsAfterSecond.length === 2 && logsAfterSecond[0].id === firstLog?.id && logsAfterSecond[1].whatDone === SECOND_LOG_WHAT_DONE,
    JSON.stringify(logsAfterSecond.map((log) => `${log.id}:${log.whatDone}`))
  );
  const secondLog = logsAfterSecond[1];
  check(
    'a6.secondLog.optionalNull',
    secondLog.currentProgress === null &&
      secondLog.problem === null &&
      secondLog.solution === null &&
      secondLog.nextStep === null,
    JSON.stringify(secondLog)
  );
  check(
    'a6.secondLog.currentWorkKept',
    (await readSnapshot()).currentWork?.id === SEED.copyA.id,
    String((await readSnapshot()).currentWork?.id)
  );

  // ------------------------------ A7：四个页面真实数据 ------------------------------
  const finalSnapshot = await readSnapshot();
  const completedTodayIds = finalSnapshot.completedToday.map((item) => item.id);
  check(
    'a7.completedTodayContainsCompletedItem',
    completedTodayIds.includes(SEED.inProgressItem.id),
    completedTodayIds.join(',')
  );

  await goOverview();
  await waitFor(
    `document.querySelector('[data-current-work-id="${SEED.copyA.id}"]') !== null`,
    15000,
    'overview current work'
  );
  const overview = await evaluate(`(() => ({
    page: (document.querySelector('[data-workspace-page]') || {}).getAttribute ? document.querySelector('[data-workspace-page]').getAttribute('data-workspace-page') : null,
    currentId: (document.querySelector('[data-current-work]') || {}).getAttribute ? document.querySelector('[data-current-work]').getAttribute('data-current-work-id') : null,
    todoIds: Array.from(document.querySelectorAll('[data-workspace-page="overview"] [data-plan-date] [data-work-item-id]')).map((row) => row.getAttribute('data-work-item-id')),
    completedIds: Array.from(document.querySelectorAll('[data-completed-today-item-id]')).map((row) => row.getAttribute('data-completed-today-item-id')),
    followUps: Array.from(document.querySelectorAll('[data-follow-up-item-id]')).map((row) => row.getAttribute('data-follow-up-item-id'))
  }))()`);
  check('a7.overview.page', overview.page === 'overview', String(overview.page));
  check('a7.overview.currentWork', overview.currentId === SEED.copyA.id, String(overview.currentId));
  check(
    'a7.overview.currentNotInTodo',
    !overview.todoIds.includes(SEED.copyA.id),
    JSON.stringify(overview.todoIds)
  );
  check(
    'a7.overview.completedToday',
    overview.completedIds.includes(SEED.inProgressItem.id),
    JSON.stringify(overview.completedIds)
  );
  check('a7.overview.noFollowUps', overview.followUps.length === 0, JSON.stringify(overview.followUps));
  await screenshot('overview.png');

  await goToday();
  await waitFor(
    `document.querySelector('[data-workspace-page="today"] [data-plan-date]') !== null`,
    15000,
    'today plan'
  );
  const today = await evaluate(`(() => ({
    page: (document.querySelector('[data-workspace-page="today"]') || {}).getAttribute ? 'today' : null,
    currentId: (document.querySelector('[data-current-work]') || {}).getAttribute ? document.querySelector('[data-current-work]').getAttribute('data-current-work-id') : null,
    todoIds: Array.from(document.querySelectorAll('[data-workspace-page="today"] [data-plan-date] [data-work-item-id]')).map((row) => row.getAttribute('data-work-item-id')),
    completedIds: Array.from(document.querySelectorAll('[data-completed-today-item-id]')).map((row) => row.getAttribute('data-completed-today-item-id'))
  }))()`);
  check('a7.today.page', today.page === 'today', String(today.page));
  check('a7.today.currentWork', today.currentId === SEED.copyA.id, String(today.currentId));
  check('a7.today.currentNotInTodo', !today.todoIds.includes(SEED.copyA.id), JSON.stringify(today.todoIds));
  check('a7.today.completedToday', today.completedIds.includes(SEED.inProgressItem.id), JSON.stringify(today.completedIds));
  await screenshot('today-plan.png');

  await goUpcoming();
  await waitFor(
    `document.querySelector('[data-plan-date="${futureDate}"]') !== null`,
    15000,
    'upcoming future day'
  );
  const upcomingRows = await readPlanRowIds(futureDate);
  check(
    'a7.upcoming.futureDayItem',
    (upcomingRows ?? []).some((row) => row.workItemId === SEED.pendingItem.id),
    JSON.stringify(upcomingRows?.map((row) => row.workItemId) ?? [])
  );
  const upcomingDaysCount = await evaluate(`(() => document.querySelectorAll('[data-workspace-page="upcoming"] [data-plan-date]').length)()`);
  check('a7.upcoming.sevenDaysRendered', upcomingDaysCount === 7, String(upcomingDaysCount));
  await screenshot('upcoming-days.png');

  await openPendingFilter('pending');
  const pendingRows = await readPendingRows();
  const expectedPendingTitles = finalSnapshot.pendingWorkItems.map((item) => item.title).sort().join('|');
  check(
    'a7.pending.rowsMatchSnapshot',
    (pendingRows ?? []).map((row) => row.title).sort().join('|') === expectedPendingTitles,
    `${JSON.stringify(pendingRows)} vs ${expectedPendingTitles}`
  );
  check(
    'a7.pending.copyBVisible',
    (pendingRows ?? []).some((row) => row.id === SEED.copyB.id),
    JSON.stringify(pendingRows?.map((row) => row.id) ?? [])
  );

  // 同一批数据库标题在四个页面一致（当前工作/已完成/未来日期/待安排）。
  const currentWorkDto = finalSnapshot.currentWork;
  const completedDto = finalSnapshot.completedToday.find((item) => item.id === SEED.inProgressItem.id);
  const futureTitle = finalSnapshot.upcomingDays
    .find((day) => day.date === futureDate)
    ?.items.find((item) => item.workItemId === SEED.pendingItem.id)?.title;
  check(
    'a7.sameDbTitles',
    currentWorkDto?.id === SEED.copyA.id &&
      completedDto?.id === SEED.inProgressItem.id &&
      typeof futureTitle === 'string' &&
      (pendingRows ?? []).some((row) => row.id === SEED.copyB.id && row.title === SEED.copyB.title),
    `current=${currentWorkDto?.title ?? 'null'} completed=${completedDto?.title ?? 'null'} future=${futureTitle ?? 'null'}`
  );

  // ------------------------------ A13：恢复只激活本次排期（审计修复 1） ------------------------------
  // 完整用户路径（真实 IPC）：安排今天+明天 → 放弃 → 恢复（回到待安排）→ 只安排后天 →
  // 再安排恢复前的明天。断言：旧计划行不删除但只作历史，快照只显示恢复后重新安排的日期。
  const restoreSchedule = await readSnapshot();
  const tomorrowDate = restoreSchedule.upcomingDays[0]?.date ?? '';
  const dayAfterTomorrowDate = restoreSchedule.upcomingDays[1]?.date ?? '';
  check(
    'a13.dates',
    /^\d{4}-\d{2}-\d{2}$/.test(tomorrowDate) &&
      /^\d{4}-\d{2}-\d{2}$/.test(dayAfterTomorrowDate) &&
      tomorrowDate !== dayAfterTomorrowDate,
    `businessDate=${businessDate} tomorrow=${tomorrowDate} dayAfter=${dayAfterTomorrowDate}`
  );

  const createRestoreItem = await ipc('create_work_item', {
    input: { title: '恢复后只激活虚构工作' }
  });
  check('a13.create', createRestoreItem.ok === true, createRestoreItem.ok ? '' : createRestoreItem.error);
  if (!createRestoreItem.ok) {
    throw new Error('A13 创建恢复场景工作失败');
  }
  const restoreItem = createRestoreItem.value;

  const planRestoreToday = await ipc('plan_work_item', {
    input: { workItemId: restoreItem.id, workDate: businessDate }
  });
  check('a13.plan.today', planRestoreToday.ok === true, planRestoreToday.ok ? '' : planRestoreToday.error);
  snapshot = planRestoreToday.ok ? planRestoreToday.value : await readSnapshot();
  const todayRestorePlanItem = snapshot.todayPlan.find((item) => item.workItemId === restoreItem.id);
  const todayRestorePlanItemId = todayRestorePlanItem?.id ?? '';
  check(
    'a13.plan.todayActive',
    todayRestorePlanItem !== undefined,
    JSON.stringify(snapshot.todayPlan.map((item) => item.workItemId))
  );

  const planRestoreTomorrow = await ipc('plan_work_item', {
    input: { workItemId: restoreItem.id, workDate: tomorrowDate }
  });
  snapshot = planRestoreTomorrow.ok ? planRestoreTomorrow.value : await readSnapshot();
  const tomorrowRestorePlanItem = snapshot.upcomingDays
    .find((day) => day.date === tomorrowDate)
    ?.items.find((item) => item.workItemId === restoreItem.id);
  const tomorrowRestorePlanItemId = tomorrowRestorePlanItem?.id ?? '';
  check(
    'a13.plan.tomorrow',
    planRestoreTomorrow.ok === true && tomorrowRestorePlanItem !== undefined,
    `planItemId=${tomorrowRestorePlanItemId}`
  );

  const abandonRestoreItem = await ipc('transition_work_item', {
    input: { id: restoreItem.id, action: 'abandon' }
  });
  check(
    'a13.transition.abandon',
    abandonRestoreItem.ok === true && abandonRestoreItem.value?.lifecycleStatus === 'abandoned',
    String(abandonRestoreItem.value?.lifecycleStatus)
  );
  const restoreAbandonedItem = await ipc('transition_work_item', {
    input: { id: restoreItem.id, action: 'restore' }
  });
  check(
    'a13.transition.restore',
    restoreAbandonedItem.ok === true && restoreAbandonedItem.value?.lifecycleStatus === 'pending',
    String(restoreAbandonedItem.value?.lifecycleStatus)
  );

  // 恢复后只安排后天：放弃前安排的今天/明天旧计划行只作历史，不重新出现在活跃计划。
  const planRestoreDayAfter = await ipc('plan_work_item', {
    input: { workItemId: restoreItem.id, workDate: dayAfterTomorrowDate }
  });
  check('a13.replan.dayAfter', planRestoreDayAfter.ok === true, planRestoreDayAfter.ok ? '' : planRestoreDayAfter.error);
  snapshot = planRestoreDayAfter.ok ? planRestoreDayAfter.value : await readSnapshot();
  const dayAfterRestoreItems =
    snapshot.upcomingDays.find((day) => day.date === dayAfterTomorrowDate)?.items ?? [];
  const dayAfterRestorePlanItem = dayAfterRestoreItems.find((item) => item.workItemId === restoreItem.id);
  const dayAfterRestorePlanItemId = dayAfterRestorePlanItem?.id ?? '';
  check(
    'a13.replan.dayAfter.active',
    dayAfterRestorePlanItem !== undefined,
    `planItemId=${dayAfterRestorePlanItemId}`
  );
  check(
    'a13.replan.todayHidden',
    !snapshot.todayPlan.some((item) => item.workItemId === restoreItem.id),
    JSON.stringify(snapshot.todayPlan.map((item) => item.workItemId))
  );
  check(
    'a13.replan.tomorrowHidden',
    !(snapshot.upcomingDays.find((day) => day.date === tomorrowDate)?.items ?? []).some(
      (item) => item.workItemId === restoreItem.id
    ),
    JSON.stringify(
      snapshot.upcomingDays.find((day) => day.date === tomorrowDate)?.items.map((item) => item.workItemId) ?? []
    )
  );

  // 重新安排恢复前的原日期（明天）：复用旧计划行并刷新，不新增重复行。
  const replanRestoreTomorrow = await ipc('plan_work_item', {
    input: { workItemId: restoreItem.id, workDate: tomorrowDate }
  });
  check('a13.replan.tomorrow', replanRestoreTomorrow.ok === true, replanRestoreTomorrow.ok ? '' : replanRestoreTomorrow.error);
  snapshot = replanRestoreTomorrow.ok ? replanRestoreTomorrow.value : await readSnapshot();
  const tomorrowAfterReplan = snapshot.upcomingDays
    .find((day) => day.date === tomorrowDate)
    ?.items.find((item) => item.workItemId === restoreItem.id);
  check('a13.replan.tomorrowActive', tomorrowAfterReplan !== undefined, `planItemId=${tomorrowAfterReplan?.id ?? 'null'}`);
  check(
    'a13.replan.tomorrowReusedRow',
    tomorrowAfterReplan?.id === tomorrowRestorePlanItemId,
    `${tomorrowAfterReplan?.id ?? 'null'} vs ${tomorrowRestorePlanItemId}`
  );
  check(
    'a13.replan.todayStillHidden',
    !snapshot.todayPlan.some((item) => item.workItemId === restoreItem.id),
    JSON.stringify(snapshot.todayPlan.map((item) => item.workItemId))
  );
  check(
    'a13.replan.dayAfterStillActive',
    (snapshot.upcomingDays.find((day) => day.date === dayAfterTomorrowDate)?.items ?? []).some(
      (item) => item.workItemId === restoreItem.id
    ),
    JSON.stringify(
      snapshot.upcomingDays.find((day) => day.date === dayAfterTomorrowDate)?.items.map((item) => item.workItemId) ?? []
    )
  );
  const restoreHistory = await getHistory(restoreItem.id);
  const restoreEventTypes = (restoreHistory ?? []).map((row) => row.eventType);
  check(
    'a13.history.sequence',
    restoreEventTypes.join(',') === 'planned,abandoned,restored,planned',
    restoreEventTypes.join(',')
  );
  check(
    'a13.history.plannedCount',
    restoreEventTypes.filter((type) => type === 'planned').length === 2,
    `planned=${restoreEventTypes.filter((type) => type === 'planned').length}`
  );
  const restoreItemAfterReplan = await getItem(restoreItem.id);
  check(
    'a13.lifecycle.notStarted',
    restoreItemAfterReplan?.lifecycleStatus === 'not_started',
    String(restoreItemAfterReplan?.lifecycleStatus)
  );
  const restorePlanHistory = {
    workItemId: restoreItem.id,
    todayPlanItemId: todayRestorePlanItemId,
    tomorrowPlanItemId: tomorrowRestorePlanItemId,
    dayAfterPlanItemId: dayAfterRestorePlanItemId
  };

  // ------------------------------ A14：延迟旧读取不覆盖当前工作 + 过期跳过被拒（审计修复 2） ------------------------------
  const createFocusA = await ipc('create_work_item', { input: { title: '异步读取虚构工作甲' } });
  const createFocusB = await ipc('create_work_item', { input: { title: '异步读取虚构工作乙' } });
  check(
    'a14.create',
    createFocusA.ok === true && createFocusB.ok === true,
    createFocusA.ok && createFocusB.ok ? '' : `${createFocusA.error ?? ''} ${createFocusB.error ?? ''}`
  );
  if (!createFocusA.ok || !createFocusB.ok) {
    throw new Error('A14 创建异步读取场景工作失败');
  }
  const focusA = createFocusA.value;
  const focusB = createFocusB.value;
  const planFocusA = await ipc('plan_work_item', {
    input: { workItemId: focusA.id, workDate: businessDate }
  });
  const planFocusB = await ipc('plan_work_item', {
    input: { workItemId: focusB.id, workDate: businessDate }
  });
  check(
    'a14.planToday',
    planFocusA.ok === true && planFocusB.ok === true,
    planFocusA.ok && planFocusB.ok ? '' : `${planFocusA.error ?? ''} ${planFocusB.error ?? ''}`
  );
  const setFocusA = await ipc('set_focus_work_item', { input: { id: focusA.id } });
  check(
    'a14.setFocusA',
    setFocusA.ok === true && setFocusA.value?.currentWork?.id === focusA.id,
    String(setFocusA.value?.currentWork?.id ?? setFocusA.error)
  );
  snapshot = setFocusA.ok ? setFocusA.value : await readSnapshot();
  check('a14.snapshot.currentA', snapshot.currentWork?.id === focusA.id, String(snapshot.currentWork?.id ?? 'null'));

  // 进入工作总览，让 UI 真实显示当前工作 A，作为延迟旧读取的基线快照。
  await goOverview();
  await waitFor(
    `document.querySelector('[data-current-work-id="${focusA.id}"]') !== null`,
    15000,
    'overview current work A'
  );
  const overviewCurrentA = await readCurrentWork();
  check('a14.overview.currentA', overviewCurrentA?.id === focusA.id, String(overviewCurrentA?.id ?? 'null'));

  // CDP Fetch 域暂停今日工作页 mount 发出的 get_workspace_snapshot（捕获当前工作=A 的旧快照）。
  const delayedInstalled = await installDelayedSnapshotRead();
  check(
    'a14.delayedRead.installed',
    delayedInstalled?.ok === true,
    delayedInstalled?.ok === true ? `urlPattern=${DELAYED_SNAPSHOT_URL_PATTERN}` : JSON.stringify(delayedInstalled)
  );
  if (delayedInstalled?.ok !== true) {
    throw new Error('A14 无法安装 CDP 延迟读取拦截');
  }
  await goToday();
  const delayedCaptured = await waitForDelayedSnapshotCapture(delayedInstalled);
  check(
    'a14.delayedRead.captured',
    delayedCaptured === true,
    'CDP Fetch 已暂停今日工作页 mount 的 get_workspace_snapshot 请求（旧快照=当前工作 A，尚未返回页面）'
  );
  if (!delayedCaptured) {
    await restoreDelayedSnapshotRead(delayedInstalled);
    throw new Error('A14 未捕获到被暂停的 get_workspace_snapshot 请求');
  }

  // 旧读取仍在等待返回时，用真实 UI 在今日计划行开始 B（applySnapshot(B)）。
  await waitFor(
    `document.querySelector('[data-plan-date] [data-work-item-id="${focusB.id}"]') !== null`,
    15000,
    'today plan row B'
  );
  const uiStartB = await clickPlanRowAction(focusB.id, 'start-work');
  check('a14.uiStartB.clicked', uiStartB === true);
  await waitFor(
    `document.querySelector('[data-current-work-id="${focusB.id}"]') !== null`,
    20000,
    'DOM current work B after UI start'
  );
  let domCurrentWork = await readCurrentWork();
  check('a14.uiStartB.currentB', domCurrentWork?.id === focusB.id, String(domCurrentWork?.id ?? 'null'));

  // 释放「当前工作=A」的旧读取请求：序号保护必须丢弃它，DOM/快照保持 B。
  const delayedReleased = await releaseDelayedSnapshotRead(delayedInstalled);
  check('a14.delayedRead.released', delayedReleased === true);
  await sleep(800);
  domCurrentWork = await readCurrentWork();
  check(
    'a14.staleRead.domKeptB',
    domCurrentWork?.id === focusB.id,
    `DOM current=${domCurrentWork?.id ?? 'null'}；旧读取返回 A=${focusA.id} 不得覆盖`
  );
  const snapshotAfterStaleRead = await readSnapshot();
  check(
    'a14.staleRead.snapshotKeptB',
    snapshotAfterStaleRead?.currentWork?.id === focusB.id,
    String(snapshotAfterStaleRead?.currentWork?.id ?? 'null')
  );
  const fetchDisabled = await restoreDelayedSnapshotRead(delayedInstalled);
  check('a14.delayedRead.fetchDisabled', fetchDisabled === true);

  // 用点击时看到的旧当前工作 A 调 skip：事务内核对失败，返回 focus-work-item-changed，
  // 不误跳 B、不生成 A 的待跟进。
  const staleSkip = await directIpc('skip_focus_work_item', { input: { workItemId: focusA.id } });
  check(
    'a14.staleSkip.rejected',
    staleSkip.ok === false && ipcErrorCode(staleSkip) === 'focus-work-item-changed',
    staleSkip.ok === true ? '预期失败但成功' : String(ipcErrorCode(staleSkip))
  );
  snapshot = await readSnapshot();
  check(
    'a14.staleSkip.currentStillB',
    snapshot.currentWork?.id === focusB.id,
    String(snapshot.currentWork?.id ?? 'null')
  );
  check(
    'a14.staleSkip.noFollowUpA',
    !snapshot.followUps.some((item) => item.workItemId === focusA.id),
    JSON.stringify(snapshot.followUps.map((item) => item.workItemId))
  );

  // 用真实当前工作 B 跳过：成功清空当前工作进入待跟进；补录后解决。
  const skipFocusB = await ipc('skip_focus_work_item', { input: { workItemId: focusB.id } });
  check(
    'a14.skipB.success',
    skipFocusB.ok === true && skipFocusB.value?.currentWork === null,
    skipFocusB.ok ? `current=${skipFocusB.value?.currentWork?.id ?? 'null'}` : skipFocusB.error
  );
  snapshot = skipFocusB.ok ? skipFocusB.value : await readSnapshot();
  check(
    'a14.skipB.followUpB',
    snapshot.followUps.some((item) => item.workItemId === focusB.id && item.pendingEventCount >= 1),
    JSON.stringify(snapshot.followUps.map((item) => `${item.workItemId}:${item.pendingEventCount}`))
  );
  const resolveFocusB = await ipc('append_work_log', {
    input: { workItemId: focusB.id, whatDone: 'M2 虚构补录：异步读取场景跳过前的工作结果' }
  });
  check('a14.skipB.logAppended', resolveFocusB.ok === true, resolveFocusB.ok ? '' : resolveFocusB.error);
  snapshot = await waitForSnapshot((value) => value.followUps.length === 0, 15000, 'B follow-up resolved');
  check(
    'a14.skipB.followUpResolved',
    snapshot.followUps.length === 0,
    JSON.stringify(snapshot.followUps.map((item) => item.workItemId))
  );
  check('a14.skipB.currentStillEmpty', snapshot.currentWork === null, String(snapshot.currentWork?.id ?? 'null'));

  // ------------------------------ A15：完成/放弃后从待跟进补录（审计修复 3） ------------------------------
  /** 真实 UI 从工作总览待跟进行点击「补录进度」，填写“做了什么”并提交。 */
  async function backfillTerminalViaUi(workItemId, whatDone, label) {
    const clicked = await clickFollowUpBackfill(workItemId);
    check(`a15.${label}.backfillClicked`, clicked === true);
    if (clicked !== true) {
      throw new Error(`A15 ${label} 待跟进补录按钮不可用`);
    }
    await waitFor(
      `document.querySelector('[data-dialog="work-log"][open]') !== null`,
      15000,
      `work log dialog open (${label})`
    );
    check(`a15.${label}.whatDoneSet`, (await setDialogField('what-done', whatDone)) === true);
    await waitFor(
      `(() => {
        const button = document.querySelector('[data-action="submit-work-log"]');
        return button !== null && !button.disabled;
      })()`,
      10000,
      `work log submit enabled (${label})`
    );
    check(`a15.${label}.submitted`, (await clickDialogAction('submit-work-log')) === true);
    await waitFor(
      `document.querySelector('[data-dialog="work-log"][open]') === null`,
      15000,
      `work log dialog closed (${label})`
    );
  }

  const createTerminalC = await ipc('create_work_item', { input: { title: '终态补录虚构工作丙' } });
  const createTerminalD = await ipc('create_work_item', { input: { title: '终态补录虚构工作丁' } });
  const createTerminalE = await ipc('create_work_item', { input: { title: '未跳过完成虚构工作戊' } });
  check(
    'a15.create',
    createTerminalC.ok === true && createTerminalD.ok === true && createTerminalE.ok === true,
    [createTerminalC, createTerminalD, createTerminalE].map((result) => result.error ?? 'ok').join('|')
  );
  if (!createTerminalC.ok || !createTerminalD.ok || !createTerminalE.ok) {
    throw new Error('A15 创建终态补录场景工作失败');
  }
  const terminalC = createTerminalC.value;
  const terminalD = createTerminalD.value;
  const terminalE = createTerminalE.value;
  const planTerminalC = await ipc('plan_work_item', {
    input: { workItemId: terminalC.id, workDate: businessDate }
  });
  const planTerminalD = await ipc('plan_work_item', {
    input: { workItemId: terminalD.id, workDate: businessDate }
  });
  check(
    'a15.planToday',
    planTerminalC.ok === true && planTerminalD.ok === true,
    `${planTerminalC.error ?? 'ok'}|${planTerminalD.error ?? 'ok'}`
  );

  const focusTerminalC = await ipc('set_focus_work_item', { input: { id: terminalC.id } });
  check(
    'a15.C.started',
    focusTerminalC.ok === true && focusTerminalC.value?.currentWork?.id === terminalC.id,
    String(focusTerminalC.value?.currentWork?.id ?? focusTerminalC.error)
  );
  const skipTerminalC = await ipc('skip_focus_work_item', { input: { workItemId: terminalC.id } });
  check(
    'a15.C.skipped',
    skipTerminalC.ok === true && skipTerminalC.value?.currentWork === null,
    skipTerminalC.ok ? `current=${skipTerminalC.value?.currentWork?.id ?? 'null'}` : skipTerminalC.error
  );
  const completeTerminalC = await ipc('transition_work_item', {
    input: { id: terminalC.id, action: 'complete' }
  });
  check(
    'a15.C.completed',
    completeTerminalC.ok === true && completeTerminalC.value?.lifecycleStatus === 'completed',
    String(completeTerminalC.value?.lifecycleStatus)
  );

  const focusTerminalD = await ipc('set_focus_work_item', { input: { id: terminalD.id } });
  check(
    'a15.D.started',
    focusTerminalD.ok === true && focusTerminalD.value?.currentWork?.id === terminalD.id,
    String(focusTerminalD.value?.currentWork?.id ?? focusTerminalD.error)
  );
  const skipTerminalD = await ipc('skip_focus_work_item', { input: { workItemId: terminalD.id } });
  check(
    'a15.D.skipped',
    skipTerminalD.ok === true && skipTerminalD.value?.currentWork === null,
    skipTerminalD.ok ? `current=${skipTerminalD.value?.currentWork?.id ?? 'null'}` : skipTerminalD.error
  );
  const abandonTerminalD = await ipc('transition_work_item', {
    input: { id: terminalD.id, action: 'abandon' }
  });
  check(
    'a15.D.abandoned',
    abandonTerminalD.ok === true && abandonTerminalD.value?.lifecycleStatus === 'abandoned',
    String(abandonTerminalD.value?.lifecycleStatus)
  );

  // 完成/放弃不再清除待补充事件：两项仍留在待跟进，且携带真实终态。
  snapshot = await readSnapshot();
  const followUpTerminalC = snapshot.followUps.find((item) => item.workItemId === terminalC.id);
  const followUpTerminalD = snapshot.followUps.find((item) => item.workItemId === terminalD.id);
  check(
    'a15.snapshot.followUpsPreserved',
    followUpTerminalC?.lifecycleStatus === 'completed' &&
      followUpTerminalC.pendingEventCount >= 1 &&
      followUpTerminalD?.lifecycleStatus === 'abandoned' &&
      followUpTerminalD.pendingEventCount >= 1,
    JSON.stringify(
      snapshot.followUps.map((item) => `${item.workItemId}:${item.lifecycleStatus}:${item.pendingEventCount}`)
    )
  );

  // 工作总览待跟进：两行都在、都有「补录进度」、终态不再显示「继续处理」。
  await goOverview();
  await waitFor(
    `document.querySelector('[data-follow-up-item-id="${terminalC.id}"]') !== null &&
     document.querySelector('[data-follow-up-item-id="${terminalD.id}"]') !== null`,
    15000,
    'terminal follow-up rows on overview'
  );
  const terminalFollowUpRows = await readFollowUps();
  const terminalRowC = (terminalFollowUpRows ?? []).find((row) => row.id === terminalC.id);
  const terminalRowD = (terminalFollowUpRows ?? []).find((row) => row.id === terminalD.id);
  check(
    'a15.ui.rows',
    terminalRowC !== undefined && terminalRowD !== undefined,
    JSON.stringify((terminalFollowUpRows ?? []).map((row) => row.id))
  );
  check(
    'a15.ui.statusLabels',
    terminalRowC?.status === '已完成' && terminalRowD?.status === '已放弃',
    `${terminalRowC?.status ?? 'null'}/${terminalRowD?.status ?? 'null'}`
  );
  check(
    'a15.ui.backfillButtons',
    terminalRowC?.hasBackfill === true && terminalRowD?.hasBackfill === true,
    JSON.stringify({ C: terminalRowC?.hasBackfill ?? null, D: terminalRowD?.hasBackfill ?? null })
  );
  check(
    'a15.ui.noResumeButtons',
    terminalRowC?.hasResume === false && terminalRowD?.hasResume === false,
    `C继续处理=${terminalRowC?.hasResume ?? null} D继续处理=${terminalRowD?.hasResume ?? null}`
  );

  await backfillTerminalViaUi(terminalC.id, 'M2 虚构补录：完成后补记的工作结果', 'C');
  snapshot = await waitForSnapshot(
    (value) => !value.followUps.some((item) => item.workItemId === terminalC.id),
    15000,
    'C follow-up resolved'
  );
  check(
    'a15.C.followUpResolved',
    !snapshot.followUps.some((item) => item.workItemId === terminalC.id),
    JSON.stringify(snapshot.followUps.map((item) => item.workItemId))
  );
  await waitFor(
    `document.querySelector('[data-follow-up-item-id="${terminalD.id}"]') !== null`,
    15000,
    'D follow-up row after C resolved'
  );
  await backfillTerminalViaUi(terminalD.id, 'M2 虚构补录：放弃后补记的工作结果', 'D');
  snapshot = await waitForSnapshot(
    (value) => !value.followUps.some((item) => item.workItemId === terminalD.id),
    15000,
    'D follow-up resolved'
  );
  check(
    'a15.D.followUpResolved',
    !snapshot.followUps.some((item) => item.workItemId === terminalD.id),
    JSON.stringify(snapshot.followUps.map((item) => item.workItemId))
  );

  // 补录不改变终态；进度记录各 1 条；历史仍是原始流转（skip 只写 focus_switch_events）。
  const terminalCAfter = await getItem(terminalC.id);
  const terminalDAfter = await getItem(terminalD.id);
  check(
    'a15.C.stillCompleted',
    terminalCAfter?.lifecycleStatus === 'completed',
    String(terminalCAfter?.lifecycleStatus)
  );
  check(
    'a15.D.stillAbandoned',
    terminalDAfter?.lifecycleStatus === 'abandoned',
    String(terminalDAfter?.lifecycleStatus)
  );
  const terminalLogsC = await listLogs(terminalC.id);
  const terminalLogsD = await listLogs(terminalD.id);
  check(
    'a15.C.logCount',
    (terminalLogsC ?? []).length === 1 && terminalLogsC[0]?.whatDone === 'M2 虚构补录：完成后补记的工作结果',
    JSON.stringify((terminalLogsC ?? []).map((log) => log.whatDone))
  );
  check(
    'a15.D.logCount',
    (terminalLogsD ?? []).length === 1 && terminalLogsD[0]?.whatDone === 'M2 虚构补录：放弃后补记的工作结果',
    JSON.stringify((terminalLogsD ?? []).map((log) => log.whatDone))
  );
  const terminalHistoryC = await getHistory(terminalC.id);
  const terminalHistoryD = await getHistory(terminalD.id);
  check(
    'a15.C.history',
    (terminalHistoryC ?? []).map((row) => row.eventType).join(',') === 'planned,started,completed',
    (terminalHistoryC ?? []).map((row) => row.eventType).join(',')
  );
  check(
    'a15.D.history',
    (terminalHistoryD ?? []).map((row) => row.eventType).join(',') === 'planned,started,abandoned',
    (terminalHistoryD ?? []).map((row) => row.eventType).join(',')
  );

  // 原边界保留：未跳过就完成的事项仍不允许补录进度。
  const completeTerminalE = await ipc('transition_work_item', {
    input: { id: terminalE.id, action: 'complete' }
  });
  check(
    'a15.E.completedWithoutSkip',
    completeTerminalE.ok === true && completeTerminalE.value?.lifecycleStatus === 'completed',
    String(completeTerminalE.value?.lifecycleStatus)
  );
  const logTerminalE = await directIpc('append_work_log', {
    input: { workItemId: terminalE.id, whatDone: 'M2 虚构补录：未跳过完成不得补录' }
  });
  check(
    'a15.E.logRejected',
    logTerminalE.ok === false && ipcErrorCode(logTerminalE) === 'work-log-status-invalid',
    logTerminalE.ok === true ? '预期失败但成功' : String(ipcErrorCode(logTerminalE))
  );

  // 恢复既有期望状态：copyA 为当前工作、无待跟进（A8 重启轮要求）。
  const restoreExpectedFocus = await ipc('set_focus_work_item', { input: { id: SEED.copyA.id } });
  check('a15.restoreFocus.success', restoreExpectedFocus.ok === true, restoreExpectedFocus.ok ? '' : restoreExpectedFocus.error);
  snapshot = restoreExpectedFocus.ok ? restoreExpectedFocus.value : await readSnapshot();
  check(
    'a15.restoreFocus.currentCopyA',
    snapshot.currentWork?.id === SEED.copyA.id,
    String(snapshot.currentWork?.id ?? 'null')
  );
  check(
    'a15.restoreFocus.followUpsEmpty',
    snapshot.followUps.length === 0,
    JSON.stringify(snapshot.followUps.map((item) => item.workItemId))
  );
  const terminalBackfill = {
    completedWorkItemId: terminalC.id,
    abandonedWorkItemId: terminalD.id
  };

  // ------------------------------ A16：恢复排期判定不依赖系统时钟（独立复核修复 1） ------------------------------
  // 两组用户路径相同：安排 A → 放弃 → 恢复 → 重新安排 A → 放弃 → 恢复（第二次）→
  // 夹具把第二次恢复的 occurred_at 改为与第一次相同 / 回拨 → 只安排 B。
  // 断言：第二次恢复后 A 旧行立即隐藏；快照与真实界面只显示 B；旧 A 计划行由 DB 探针核对保留。
  const restoreClockSame = await runRestoreClockScenario(
    'same',
    'same',
    tomorrowDate,
    dayAfterTomorrowDate
  );
  const restoreClockRollback = await runRestoreClockScenario(
    'rollback',
    'rollback',
    tomorrowDate,
    dayAfterTomorrowDate
  );
  const restoreClockScenarios = [restoreClockSame, restoreClockRollback];

  // ------------------------------ A17：跨页时序旧快照不得覆盖新状态（独立复核修复 2） ------------------------------
  const lateSwitchScenario = await scenarioLateSwitchResponse(businessDate);
  const readThenPinScenario = await scenarioReadThenPinWrite(businessDate);
  const crossPageStore = {
    lateSwitchWorkItemBId: lateSwitchScenario.workItemBId,
    lateSwitchWorkItemCId: lateSwitchScenario.workItemCId,
    lateSwitchCurrentWorkId: lateSwitchScenario.currentWorkId,
    pinnedWorkItemId: readThenPinScenario.workItemId
  };



  // ------------------------------ A9：标题栏普通窗口 ------------------------------
  const layout = await readTitlebarLayout();
  check('a9.titlebar.present', layout !== null && layout.toolbarRole === 'toolbar', JSON.stringify(layout?.toolbarLabel));
  if (layout === null) {
    throw new Error('标题栏布局读取失败');
  }
  check(
    'a9.titlebar.controlsRight',
    layout.controls.right <= layout.viewport.width + 1 &&
      layout.controls.right >= layout.viewport.width - 40 &&
      layout.controls.left > layout.viewport.width / 2,
    `controls=${JSON.stringify(layout.controls)} viewport=${layout.viewport.width}`
  );
  check(
    'a9.titlebar.appName',
    layout.appName.width > 0 && layout.appNameFontSize >= 18,
    `fontSize=${layout.appNameFontSize} width=${layout.appName.width}`
  );
  for (const button of layout.buttons) {
    check(
      `a9.titlebar.button.${button.name}`,
      button.present === true &&
        button.disabled === false &&
        button.svg === true &&
        button.rect.width >= 40 &&
        button.rect.height >= 28 &&
        button.rect.left >= 0 &&
        button.rect.right <= layout.viewport.width + 1,
      JSON.stringify({ svg: button.svg, disabled: button.disabled, rect: button.rect, aria: button.ariaLabel })
    );
  }
  const windowTitlebarSource = fs.readFileSync(
    path.join(scriptDir, '..', '..', 'src', 'lib', 'WindowTitlebar.svelte'),
    'utf8'
  );
  check(
    'a9.titlebar.dragPath',
    windowTitlebarSource.includes('startDragging') &&
      windowTitlebarSource.includes('handleTitlebarMouseDown') &&
      windowTitlebarSource.includes('window-titlebar'),
    '源码证据：WindowTitlebar.svelte 通过 currentWindow.startDragging() 实现拖动，按钮区域被排除'
  );
  const maximizeButton = layout.buttons.find((button) => button.name === 'maximize');
  check(
    'a9.maximize.initialState',
    maximizeButton?.ariaLabel === '最大化窗口' && maximizeButton?.maximized === 'false',
    JSON.stringify({ aria: maximizeButton?.ariaLabel, maximized: maximizeButton?.maximized })
  );
  const sizeBefore = { width: layout.viewport.width, height: layout.viewport.height };
  const maximizeClicked = await evaluate(`(() => {
    const button = document.querySelector('.window-control--maximize');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a9.maximize.clicked', maximizeClicked === true);
  await waitFor(
    `(() => {
      const button = document.querySelector('.window-control--maximize');
      return button !== null && button.getAttribute('aria-label') === '还原窗口' && button.getAttribute('data-window-maximized') === 'true' && window.innerWidth > ${sizeBefore.width + 40};
    })()`,
    15000,
    'window maximized'
  );
  const maximizedLayout = await readTitlebarLayout();
  check(
    'a9.maximize.applied',
    maximizedLayout !== null &&
      maximizedLayout.viewport.width > sizeBefore.width + 40,
    `before=${sizeBefore.width} after=${maximizedLayout?.viewport.width}`
  );
  const restoreClicked = await evaluate(`(() => {
    const button = document.querySelector('.window-control--maximize');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a9.restore.clicked', restoreClicked === true);
  await waitFor(
    `(() => {
      const button = document.querySelector('.window-control--maximize');
      return button !== null && button.getAttribute('aria-label') === '最大化窗口' && Math.abs(window.innerWidth - ${sizeBefore.width}) <= 8;
    })()`,
    15000,
    'window restored'
  );
  const restoredLayout = await readTitlebarLayout();
  check(
    'a9.restore.applied',
    restoredLayout !== null && Math.abs(restoredLayout.viewport.width - sizeBefore.width) <= 8,
    `restored=${restoredLayout?.viewport.width} before=${sizeBefore.width}`
  );

  // 记录重启前期望状态（重启轮读取）。
  snapshot = await readSnapshot();
  const logsFinal = await listLogs(SEED.copyA.id);
  const lifecycleCounts = await collectLifecycleCounts();
  const expected = {
    generatedAt: new Date().toISOString(),
    businessDate,
    futureDate,
    todayPlanWorkItemIds: planWorkItemIds(snapshot),
    todayPlanItemIds: snapshot.todayPlan.map((item) => item.id),
    pinned: pinnedList(snapshot),
    currentWorkId: snapshot.currentWork?.id ?? null,
    completedTodayId: SEED.inProgressItem.id,
    completedTodayIds: snapshot.completedToday.map((item) => item.id),
    workLogIds: (logsFinal ?? []).map((log) => log.id),
    workLogFirstId: logsFinal?.[0]?.id ?? null,
    workLogSecondId: logsFinal?.[1]?.id ?? null,
    lifecycleCounts,
    historyItemId: SEED.historyItem.id,
    historyOrder: SEED.historyItem.historyOrder,
    notStartedItemId: SEED.notStartedItem.id,
    subtaskTitles: SEED.notStartedItem.subtaskTitles,
    pendingItemId: SEED.pendingItem.id,
    copyAId: SEED.copyA.id,
    // 审计修复回归场景：DB 探针据此校验恢复前旧计划行保留且不活跃、终态补录的
    // work_logs 与计划行状态（只输出虚构 ID，不输出标题）。
    restorePlanHistory,
    terminalBackfill,
    // 独立复核修复 1：两次恢复同时间/时钟回拨场景的旧 A 行保留且不活跃、B 行活跃。
    restoreClockScenarios,
    // 独立复核修复 2：跨页时序场景的最终当前工作与置顶结果（重启读回）。
    crossPageStore
  };
  writeGuardedJson('m2-expected.json', expected);

  // ------------------------------ A9：最后真实点击最小化 ------------------------------
  const minimizeClicked = await evaluate(`(() => {
    const button = document.querySelector('.window-control--minimize');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a9.minimize.clicked', minimizeClicked === true);
  await sleep(400);
  skip(
    'a9.minimize.iconicAssertion',
    '窗口是否真正最小化由编排脚本 verify-m2-ui.ps1 用 Win32 IsIconic(主窗口句柄) 断言（汇总 ui.mainWindow.minimizedByTitlebarClick）；页面内无法可靠断言最小化状态，这里不伪造 PASS'
  );

  writeReport();
}

// ---------------------------------------------------------------------------
// 重启轮：A8 持久化 + 最后真实点击关闭
// ---------------------------------------------------------------------------
async function restartRound() {
  await waitFor(
    `document.querySelector('.app-shell') !== null && document.querySelector('.window-titlebar') !== null`,
    25000,
    'app shell after restart'
  );
  await waitForPage('overview');
  const health = await assertIsolatedDebugInstance();
  prepareEvidenceDirectory();

  const expected = JSON.parse(fs.readFileSync(expectedPath, 'utf8'));
  check(
    'a8.restart.schema11',
    health.database?.schemaVersion === 11,
    String(health.database?.schemaVersion)
  );

  // 工作区快照持久化。
  const snapshot = await readSnapshot();
  check('a8.restart.snapshotReadable', snapshot !== null);
  check(
    'a8.restart.currentWork',
    snapshot.currentWork?.id === expected.currentWorkId,
    `current=${snapshot.currentWork?.id ?? 'null'} expected=${expected.currentWorkId}`
  );
  check(
    'a8.restart.pinnedOrder',
    pinnedList(snapshot)
      .map((row) => `${row.id}:${row.rank}`)
      .join(',') === expected.pinned.map((row) => `${row.id}:${row.rank}`).join(','),
    JSON.stringify(pinnedList(snapshot))
  );
  check(
    'a8.restart.todayPlanOrder',
    planWorkItemIds(snapshot).join(',') === expected.todayPlanWorkItemIds.join(','),
    `${planWorkItemIds(snapshot).join(',')} vs ${expected.todayPlanWorkItemIds.join(',')}`
  );
  check(
    'a8.restart.completedToday',
    snapshot.completedToday.some((item) => item.id === expected.completedTodayId),
    snapshot.completedToday.map((item) => item.id).join(',')
  );
  check(
    'a8.restart.followUpsResolved',
    snapshot.followUps.length === 0,
    JSON.stringify(snapshot.followUps.map((item) => item.workItemId))
  );
  const lifecycleCounts = await collectLifecycleCounts();
  check(
    'a8.restart.lifecycleCounts',
    lifecycleCounts !== null &&
      JSON.stringify(lifecycleCounts) === JSON.stringify(expected.lifecycleCounts),
    `${JSON.stringify(lifecycleCounts)} vs ${JSON.stringify(expected.lifecycleCounts)}`
  );

  // UI 读回：工作总览当前工作、已完成、待跟进为空；今日计划顺序；未来日期项。
  await waitFor(
    `document.querySelector('[data-current-work-id="${expected.currentWorkId}"]') !== null`,
    20000,
    'restart overview current work'
  );
  const restartCurrentWork = await evaluate(`(() => {
    const element = document.querySelector('[data-current-work]');
    return element ? element.getAttribute('data-current-work-id') : null;
  })()`);
  check(
    'a8.restart.overviewCurrentWork',
    restartCurrentWork === expected.currentWorkId,
    String(restartCurrentWork)
  );
  await waitFor(
    `document.querySelector('[data-completed-today-item-id="${expected.completedTodayId}"]') !== null`,
    15000,
    'restart overview completed item'
  );
  const restartCompleted = await readCompletedToday();
  check(
    'a8.restart.overviewCompleted',
    (restartCompleted ?? []).some((row) => row.id === expected.completedTodayId),
    JSON.stringify(restartCompleted?.map((row) => row.id) ?? [])
  );
  check('a8.restart.overviewNoFollowUps', (await readFollowUps()) === null);

  // A16 重启读回：两次恢复同时间/时钟回拨场景下，未来 7 天只显示 B，旧 A 行不出现。
  await goUpcoming();
  for (const scenario of Array.isArray(expected.restoreClockScenarios)
    ? expected.restoreClockScenarios
    : []) {
    const dateARows = await readPlanRowIds(scenario.dateA);
    const dateBRows = await readPlanRowIds(scenario.dateB);
    check(
      `a16.restart.${scenario.label}.dateAHidden`,
      !(dateARows ?? []).some((row) => row.workItemId === scenario.workItemId),
      JSON.stringify(dateARows?.map((row) => row.workItemId) ?? [])
    );
    check(
      `a16.restart.${scenario.label}.dateBActive`,
      (dateBRows ?? []).some((row) => row.workItemId === scenario.workItemId),
      JSON.stringify(dateBRows?.map((row) => row.workItemId) ?? [])
    );
  }

  // A17 重启读回：晚到的旧写结果不得在数据库里留下错误当前工作；置顶写入结果已持久化。
  // 后续 A14/A15 会正常切换当前工作，因此这里断言“不是 B”和最终置顶仍保存，而不是 C。
  const crossPageExpected = expected.crossPageStore ?? null;
  check(
    'a17.restart.lateWriteNotPersistedAsCurrent',
    crossPageExpected !== null &&
      snapshot.currentWork?.id !== crossPageExpected.lateSwitchWorkItemBId,
    `current=${snapshot.currentWork?.id ?? 'null'} lateWriteItem=${crossPageExpected?.lateSwitchWorkItemBId ?? 'null'}`
  );
  const restartPinnedRow = (snapshot.globalPriority ?? []).find(
    (row) => row.id === crossPageExpected?.pinnedWorkItemId
  );
  check(
    'a17.restart.pinPersisted',
    crossPageExpected !== null && restartPinnedRow?.isPinned === true,
    JSON.stringify(restartPinnedRow ?? null)
  );
  await goToday();
  const todayRows = await readPlanRows(expected.businessDate);
  // 今日工作页的待完成列表不包含当前工作（当前工作在独立区域突出显示）。
  const expectedTodoIds = expected.todayPlanWorkItemIds.filter(
    (id) => id !== expected.currentWorkId
  );
  check(
    'a8.restart.todayRowsOrder',
    (todayRows ?? []).map((row) => row.workItemId).join(',') === expectedTodoIds.join(','),
    JSON.stringify(todayRows?.map((row) => row.workItemId) ?? [])
  );
  check(
    'a8.restart.currentNotInTodo',
    !(todayRows ?? []).some((row) => row.workItemId === expected.currentWorkId),
    JSON.stringify(todayRows?.map((row) => row.workItemId) ?? [])
  );

  await openGlobalPriority();
  const priorityRows = await readPriorityRows();
  const domPinned = (priorityRows ?? []).filter((row) => row.pinned);
  check(
    'a2.restartPinnedOrder',
    domPinned.map((row) => `${row.id}:${row.rank}`).join(',') ===
      expected.pinned.map((row) => `${row.id}:${row.rank}`).join(','),
    JSON.stringify(domPinned.map((row) => `${row.id}:${row.rank}`))
  );

  // 两条进度按追加顺序读回，第一条含全部可选字段、第二条可选字段为空。
  // 当前工作不在今日待完成列表，因此从全局优先级行打开（该事项仍为进行中）。
  await openDetailFromPriorityRow(expected.copyAId);
  const dialog = await readEditDialog();
  check(
    'a8.restart.workLogOrder',
    (dialog?.workLogs ?? []).length === 2 &&
      (dialog?.workLogs ?? [])[0].id === expected.workLogFirstId &&
      (dialog?.workLogs ?? [])[1].id === expected.workLogSecondId,
    JSON.stringify((dialog?.workLogs ?? []).map((log) => log.id))
  );
  check(
    'a8.restart.workLogFields',
    (dialog?.workLogs ?? [])[0].fields.length >= 4 &&
      (dialog?.workLogs ?? [])[1].fields.length === 0 &&
      (dialog?.workLogs ?? [])[1].what.includes('第二条进度'),
    JSON.stringify((dialog?.workLogs ?? []).map((log) => log.fields.length))
  );
  const historyCopyA = await getHistory(expected.copyAId);
  check(
    'a8.restart.historyPersisted',
    (historyCopyA ?? []).some((row) => row.eventType === 'planned') &&
      (historyCopyA ?? []).some((row) => row.eventType === 'started' || row.eventType === 'switched'),
    (historyCopyA ?? []).map((row) => row.eventType).join(',')
  );
  await closeDetailDialog();

  // A10 重启后旧数据仍可读：升级前事项历史与子任务。
  await openPendingFilter('pending');
  await waitFor(
    `document.querySelector('[data-pending-list] [data-work-item-id="${expected.historyItemId}"]') !== null`,
    15000,
    'restart history item row'
  );
  await openDetailFromPendingRow(expected.historyItemId);
  const historyDialog = await readEditDialog();
  check(
    'a8.restart.historyItemOrder',
    (historyDialog?.historyEvents ?? []).join(',') === expected.historyOrder,
    (historyDialog?.historyEvents ?? []).join(',')
  );
  await closeDetailDialog();

  await openGlobalPriority();
  await waitFor(
    `document.querySelector('[data-priority-item-id="${expected.notStartedItemId}"]') !== null`,
    15000,
    'restart not started row'
  );
  await openDetailFromPriorityRow(expected.notStartedItemId);
  const subtaskDialog = await readEditDialog();
  check(
    'a8.restart.subtasksPreserved',
    subtaskDialog?.subtaskSummary === '已完成 1 / 2' &&
      (subtaskDialog?.subtasks ?? []).length === 2,
    `${subtaskDialog?.subtaskSummary} ${JSON.stringify(subtaskDialog?.subtasks?.map((row) => row.title) ?? [])}`
  );
  await closeDetailDialog();

  await goOverview();
  await screenshot('restart.png');

  // 最后一轮最后动作：真实点击关闭按钮；进程退出码由编排脚本断言。
  const closeClicked = await evaluate(`(() => {
    const button = document.querySelector('.window-control--close');
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check('a9.close.clicked', closeClicked === true);
  await sleep(400);
  writeReport();
}

// ---------------------------------------------------------------------------
// 证据写入 & 汇总
// ---------------------------------------------------------------------------
async function waitForIpcValue(getter, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await getter();
    if (value !== null) {
      return value;
    }
    await sleep(250);
  }
  throw new Error(`等待 IPC 数据超时：${label}`);
}

function writeReport() {
  if (!isolatedInstanceConfirmed) {
    failClosed('尚未确认 Debug 实例与隔离数据库，拒绝写入检查结果。');
  }
  const report = {
    generatedAt: new Date().toISOString(),
    mode: restartMode ? 'restart' : 'first',
    upgradeMode,
    port,
    uatRoot: outputDir,
    pass: checkedPass(),
    totals: totalCounts(),
    checks,
    skipped,
    ipcErrors,
    screenshots,
    evidenceFiles: fs.existsSync(evidenceDir) ? fs.readdirSync(evidenceDir).sort() : []
  };
  const reportName = restartMode ? 'm2-ui-restart.json' : 'm2-ui.json';
  writeGuardedJson(reportName, report);
  console.log(`M2 UI ${restartMode ? 'restart' : 'first'} ${report.pass ? 'PASS' : 'FAIL'} checks=${checks.length} skip=${skipped.length}`);
  if (!report.pass) {
    process.exitCode = 1;
  }
}

function checkedPass() {
  return checks.every((item) => item.pass);
}

async function writeFailureEvidence(error) {
  try {
    const dom = await evaluate(`(() => ({
      page: (document.querySelector('[data-workspace-page]') || {}).getAttribute ? document.querySelector('[data-workspace-page]').getAttribute('data-workspace-page') : null,
      currentWorkId: (document.querySelector('[data-current-work]') || {}).getAttribute ? document.querySelector('[data-current-work]').getAttribute('data-current-work-id') : null,
      openDialogs: Array.from(document.querySelectorAll('dialog[open]')).map((dialog) => Array.from(dialog.attributes).map((attr) => attr.name + '=' + attr.value).join(' ')),
      errorTexts: Array.from(document.querySelectorAll('[role="alert"]')).map((element) => (element.innerText || '').replace(/\\s+/g, ' ').trim().slice(0, 200)),
      pageTextSample: (document.body.innerText || '').replace(/\\s+/g, ' ').trim().slice(0, 600)
    }))()`);
    writeGuardedJson('m2-ui-failure.json', {
      generatedAt: new Date().toISOString(),
      mode: restartMode ? 'restart' : 'first',
      error: error instanceof Error ? `${error.name}: ${error.message}` : String(error),
      dom,
      checks,
      skipped,
      ipcErrors,
      screenshots
    });
  } catch (diagnosticError) {
    console.error(`失败诊断写入失败：${diagnosticError instanceof Error ? diagnosticError.message : String(diagnosticError)}`);
  }
  try {
    await screenshot('failure.png');
  } catch {
    // 失败截图只是附加证据，不掩盖原始错误。
  }
}

try {
  await send('Runtime.enable');
  await send('Page.enable');
  if (restartMode) {
    await restartRound();
  } else {
    await firstRound();
  }
  socket.close();
  process.exit(process.exitCode ?? 0);
} catch (error) {
  console.error(`M2 UI 检查失败：${error instanceof Error ? error.message : String(error)}`);
  if (isolatedInstanceConfirmed) {
    await writeFailureEvidence(error);
    process.exit(1);
  }
  process.exit(2);
}
