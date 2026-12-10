/**
 * WorkManager Release 窗口数据库诊断页 UI/IPC 端到端检查（T1-01 检查脚本，T1-02 适配新应用壳）。
 *
 * 前提：Release 进程已用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`
 * 启动，且 WebView2 已加载页面。
 *
 * 做法：通过 Chromium DevTools Protocol 连接真实 WebView2 页面：
 * 1. 从默认“工作总览”页移动到“设置 → 数据库诊断”；
 * 2. 读取渲染后的 DOM 文本（证明前端真实渲染，而非仅启动进程）；
 * 3. 直接调用 window.__TAURI_INTERNALS__.invoke('get_database_health')，
 *    证明受限 Rust IPC 命令在 Release 中真实可用并返回数据库状态；
 * 4. 截图保存视觉证据；
 * 5. 所有断言写入 evidence JSON，任一失败退出码 1。
 *
 * 用法：node scripts/verify/inspect-release-ui.mjs <port> <outputDir>
 */

import fs from 'node:fs';
import path from 'node:path';

const port = Number(process.argv[2] ?? '9333');
const outputDir = process.argv[3] ?? `D:\\WorkManager-test-data\\ui-check-${Date.now()}`;
fs.mkdirSync(outputDir, { recursive: true });

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  let lastError = null;
  for (let attempt = 0; attempt < 120; attempt += 1) {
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
  if (!message.id || !pending.has(message.id)) {
    return;
  }
  const handlers = pending.get(message.id);
  pending.delete(message.id);
  if (message.error) {
    handlers.reject(new Error(JSON.stringify(message.error)));
  } else {
    handlers.resolve(message.result);
  }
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

await send('Runtime.enable');
await send('Page.enable');

// CSP 回归验证（审计可选安全加固）：注入安全策略违规收集器后重新加载页面，
// 确认生产 CSP 不会破坏 Svelte 资源加载、Tauri IPC 注入与 WebView2 渲染。
await send('Page.addScriptToEvaluateOnNewDocument', {
  source: `window.__wmCspViolations = [];
document.addEventListener('securitypolicyviolation', (event) => {
  window.__wmCspViolations.push({
    blockedURI: event.blockedURI,
    violatedDirective: event.violatedDirective,
    sourceFile: event.sourceFile,
    sample: event.sample
  });
});`
});
await send('Page.reload', { ignoreCache: true });
await sleep(500);

// T1-02：数据库诊断页位于“设置 → 数据库诊断”。先等待应用壳渲染，再导航。
for (let attempt = 0; attempt < 80; attempt += 1) {
  const ready = await evaluate(
    `document.querySelector('.app-shell') !== null && document.querySelectorAll('nav button').length >= 6`
  ).catch(() => false);
  if (ready) {
    break;
  }
  await sleep(250);
}

const clickedSettings = await evaluate(`(() => {
  const button = Array.from(document.querySelectorAll('nav button')).find((item) =>
    (item.textContent || '').includes('设置')
  );
  if (!button) return false;
  button.click();
  return true;
})()`);
await sleep(250);

const clickedDiagnostics = await evaluate(`(() => {
  const button = Array.from(document.querySelectorAll('main button')).find((item) =>
    (item.textContent || '').includes('打开数据库诊断')
  );
  if (!button) return false;
  button.click();
  return true;
})()`);
await sleep(400);

const readUiState = () =>
  evaluate(`(() => {
    const text = (selector) => {
      const element = document.querySelector(selector);
      return element ? element.innerText.replace(/\\s+/g, ' ').trim() : null;
    };
    return {
      title: document.title,
      href: location.href,
      readyState: document.readyState,
      titlebarAppName: text('.window-titlebar__app-name'),
      windowControlCount: document.querySelectorAll('.window-control').length,
      heading: text('h1'),
      navLabels: Array.from(document.querySelectorAll('nav button')).map((element) =>
        (element.textContent || '').replace(/\\s+/g, ' ').trim()
      ),
      badges: Array.from(document.querySelectorAll('.badge')).map((element) =>
        element.innerText.replace(/\\s+/g, ' ').trim()
      ),
      pathValues: Array.from(document.querySelectorAll('.path-value')).map((element) =>
        element.innerText.trim()
      ),
      migrationRows: Array.from(document.querySelectorAll('table tbody tr')).map((row) =>
        Array.from(row.querySelectorAll('td')).map((cell) => cell.innerText.trim())
      ),
      footerScope: text('.diagnostic-note'),
      hasErrorAlert: document.querySelector('[role="alert"]') !== null,
      bodyText: document.body ? document.body.innerText.replace(/\\s+/g, ' ').trim().slice(0, 3000) : ''
    };
  })()`);

// 等待真实渲染完成（成功徽标或错误卡片出现）。
let uiState = null;
for (let attempt = 0; attempt < 120; attempt += 1) {
  try {
    uiState = await readUiState();
  } catch {
    // 页面重新加载期间执行上下文可能短暂失效，重试即可。
    await sleep(250);
    continue;
  }
  const rendered =
    uiState.readyState === 'complete' &&
    uiState.badges.some((badge) => badge.includes('正常（ok）')) &&
    uiState.pathValues.length >= 3;
  if (rendered || uiState.hasErrorAlert) {
    break;
  }
  await sleep(250);
}

// 直接调用受限 IPC 命令，验证 Release 构建中的真实命令返回。
let ipcResult = null;
let ipcError = null;
try {
  const raw = await evaluate(`(async () => {
    const response = await window.__TAURI_INTERNALS__.invoke('get_database_health');
    return JSON.stringify(response);
  })()`);
  ipcResult = JSON.parse(raw);
} catch (error) {
  ipcError = String(error);
}

const screenshot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
const screenshotPath = path.join(outputDir, 'release-window.png');
fs.writeFileSync(screenshotPath, Buffer.from(screenshot.data, 'base64'));

// 收集页面重新加载期间发生的 CSP 违规（应为 0）。
let cspViolations = [];
try {
  cspViolations = await evaluate(
    'Array.isArray(window.__wmCspViolations) ? window.__wmCspViolations : []'
  );
} catch (error) {
  cspViolations = [{ error: String(error) }];
}

const database = ipcResult && ipcResult.database ? ipcResult.database : null;

const assertions = {
  pageLoaded: uiState !== null && uiState.readyState === 'complete',
  navigationReachedDiagnostics:
    clickedSettings === true && clickedDiagnostics === true,
  cspCollectorInstalled: Array.isArray(cspViolations),
  noCspViolations: Array.isArray(cspViolations) && cspViolations.length === 0,
  uiRenderedHealth: uiState !== null && uiState.badges.some((badge) => badge.includes('正常（ok）')),
  noErrorAlert: uiState !== null && uiState.hasErrorAlert === false,
  appNameRendered: uiState !== null && uiState.titlebarAppName === 'WorkManager',
  windowControlsRendered: uiState !== null && uiState.windowControlCount === 3,
  sidebarNavigationRendered:
    uiState !== null &&
    uiState.navLabels.length === 6 &&
    uiState.navLabels.some((label) => label.includes('工作总览')) &&
    uiState.navLabels.some((label) => label.includes('今日工作')) &&
    uiState.navLabels.some((label) => label.includes('设置')),
  diagnosticsHeadingRendered: uiState !== null && uiState.heading === '数据库诊断',
  diagnosticsNoteRendered:
    uiState !== null && (uiState.footerScope ?? '').includes('未加密'),
  ipcCommandSucceeded: ipcError === null && database !== null,
  ipcAppName: ipcResult !== null && ipcResult.appName === 'WorkManager',
  ipcAppVersion: ipcResult !== null && ipcResult.appVersion === '0.1.0',
  ipcRuntimeModeRelease: ipcResult !== null && ipcResult.runtimeMode === 'release',
  ipcSchemaVersion: database !== null && database.schemaVersion === 13,
  ipcIntegrityOk: database !== null && database.integrityCheck === 'ok',
  ipcJournalModeWal: database !== null && String(database.journalMode).toLowerCase() === 'wal',
  ipcForeignKeysEnabled: database !== null && database.foreignKeys === true,
  ipcBusyTimeout: database !== null && database.busyTimeoutMs === 5000,
  ipcSynchronousFull: database !== null && database.synchronous === 2,
  ipcMigrationRecorded:
    database !== null &&
    Array.isArray(database.appliedMigrations) &&
    database.appliedMigrations.length === 13 &&
    database.appliedMigrations[0].version === 1 &&
    database.appliedMigrations[0].name === '0001_initial_foundation' &&
    database.appliedMigrations[1].version === 2 &&
    database.appliedMigrations[1].name === '0002_projects' &&
    database.appliedMigrations[2].version === 3 &&
    database.appliedMigrations[2].name === '0003_work_items' &&
    database.appliedMigrations[3].version === 4 &&
    database.appliedMigrations[3].name === '0004_work_item_creation_groups' &&
    database.appliedMigrations[4].version === 5 &&
    database.appliedMigrations[4].name === '0005_work_item_work_link' &&
    database.appliedMigrations[5].version === 6 &&
    database.appliedMigrations[5].name === '0006_creation_group_source_project' &&
    database.appliedMigrations[6].version === 7 &&
    database.appliedMigrations[6].name === '0007_work_item_status_history' &&
    database.appliedMigrations[7].version === 8 &&
    database.appliedMigrations[7].name === '0008_subtasks' &&
    database.appliedMigrations[8].version === 9 &&
    database.appliedMigrations[8].name === '0009_daily_work_management' &&
    database.appliedMigrations[9].version === 10 &&
    database.appliedMigrations[9].name === '0010_work_item_history_daily_events' &&
    database.appliedMigrations[10].version === 11 &&
    database.appliedMigrations[10].name === '0011_daily_plan_restore_watermark' &&
    database.appliedMigrations[11].version === 12 &&
    database.appliedMigrations[11].name === '0012_daily_review_and_calendar' &&
    database.appliedMigrations[12].version === 13 &&
    database.appliedMigrations[12].name === '0013_daily_report_snapshots',
  ipcDatabasePathPortable:
    database !== null &&
    String(database.databasePath).toLowerCase().endsWith('\\app\\data\\database\\work.db'),
  ipcWebview2DirPortable:
    ipcResult !== null &&
    String(ipcResult.webview2DataDir).toLowerCase().endsWith('\\app\\data\\cache\\webview2')
};

const evidence = {
  generatedAt: new Date().toISOString(),
  method:
    'CDP Runtime.evaluate against real Release WebView2 (DOM state + direct Tauri IPC invoke + CSP violation capture after reload + screenshot)',
  port,
  target: {
    id: pageTarget.id,
    title: pageTarget.title,
    url: pageTarget.url,
    type: pageTarget.type
  },
  uiState,
  csp: {
    checkedAfterReload: true,
    violations: cspViolations
  },
  ipc: { ok: ipcError === null, error: ipcError, result: ipcResult },
  assertions,
  screenshotPath
};

const evidencePath = path.join(outputDir, 'release-ui-ipc-evidence.json');
fs.writeFileSync(evidencePath, JSON.stringify(evidence, null, 2), 'utf8');
console.log(JSON.stringify({ evidencePath, screenshotPath, assertions }, null, 2));

socket.close();

const failed = Object.entries(assertions)
  .filter(([, value]) => !value)
  .map(([key]) => key);
if (failed.length > 0) {
  console.error(`ASSERTION_FAILED: ${failed.join(', ')}`);
  process.exit(1);
}
console.log('T1_01_RELEASE_UI_IPC_CHECK=PASS');
