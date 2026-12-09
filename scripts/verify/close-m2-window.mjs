/**
 * 通过 CDP 核对本轮隔离 Debug 实例身份后，真实点击标题栏关闭按钮。
 *
 * 仅作为编排脚本的**最后兜底**：当本轮启动的 System.Diagnostics.Process 与其已验证主窗口
 * 句柄都无法让应用退出时，才允许调用本脚本。点击之前必须从页面内确认：
 * 1. CDP 目标页签仍是 WorkManager 应用页面（应用壳 + 标题栏 + 可点的关闭按钮 + Tauri IPC）；
 * 2. `get_database_health` 返回 `runtimeMode === 'debug-test'`；
 * 3. 返回的 `dataRoot` / `databasePath` 与本轮 UAT 隔离目录逐字（Windows 规范化后）一致；
 * 4. 可选 `--pid`：该进程仍存活。
 * 任一项无法确认或身份不匹配时返回非 0 且**绝不点击关闭按钮**，避免关闭同一机器上的
 * 其他 WorkManager 实例（例如旧的 UAT 目录或正式运行目录）。
 *
 * 用法：
 *   node scripts/verify/close-m2-window.mjs <port> --data-root <dir> --database <file> [--pid <pid>] [--verify-only]
 *
 * 退出码：
 *   0 = 身份已确认；`--verify-only` 时到此结束，否则已发生一次真实关闭按钮点击
 *       （进程是否真实退出由调用方 WaitForExit 断言）；
 *   2 = CDP/页面/IPC/按钮不可用（无法确认目标或无法优雅关闭）；
 *   3 = 身份不匹配（不是本轮隔离 Debug 实例，或缺少/非法身份参数）。
 *
 * 本脚本只做页面内身份核对与一次真实 UI 点击，不读写数据库、不写证据文件、不结束进程。
 */

import path from 'node:path';

const USAGE =
  'usage: node scripts/verify/close-m2-window.mjs <port> --data-root <dir> --database <file> [--pid <pid>] [--verify-only]';
const MAX_PAGE_TARGET_ATTEMPTS = 40; // 40 × 250ms = 10s；编排脚本调用前已等待过 CDP，这里只需短等。

function fail(exitCode, message) {
  console.error(message);
  process.exit(exitCode);
}

function normalizeWinPath(value) {
  return path.win32.resolve(value).toLowerCase();
}

const rawArgs = process.argv.slice(2);
const port = Number(rawArgs[0] ?? '');
if (!Number.isInteger(port) || port <= 0 || port > 65535) {
  fail(2, `INVALID_ARGUMENT: invalid CDP port. ${USAGE}`);
}

const options = { dataRoot: '', database: '', pid: null, verifyOnly: false };
for (let index = 1; index < rawArgs.length; index += 1) {
  const arg = rawArgs[index];
  if (arg === '--verify-only') {
    options.verifyOnly = true;
    continue;
  }
  if (arg === '--data-root' || arg === '--database' || arg === '--pid') {
    const value = rawArgs[index + 1];
    if (typeof value !== 'string' || value.length === 0) {
      fail(2, `INVALID_ARGUMENT: ${arg} requires a value. ${USAGE}`);
    }
    index += 1;
    if (arg === '--data-root') {
      options.dataRoot = value;
    } else if (arg === '--database') {
      options.database = value;
    } else {
      options.pid = Number(value);
    }
    continue;
  }
  fail(2, `INVALID_ARGUMENT: unknown argument "${arg}". ${USAGE}`);
}

// 身份目标缺失或不是绝对路径时无法核对身份：按 fail-closed 处理，绝不点击。
if (options.dataRoot === '' || options.database === '') {
  fail(
    3,
    'MISSING_EXPECTED_IDENTITY: --data-root/--database of this round UAT are required; refusing to click.'
  );
}
if (!path.win32.isAbsolute(options.dataRoot) || !path.win32.isAbsolute(options.database)) {
  fail(
    3,
    'MISSING_EXPECTED_IDENTITY: --data-root/--database must be absolute Windows paths; refusing to click.'
  );
}
if (options.pid !== null && (!Number.isInteger(options.pid) || options.pid <= 0)) {
  fail(2, `INVALID_ARGUMENT: invalid --pid value. ${USAGE}`);
}

// 可选 PID 交叉检查：进程已退出时无需再走 CDP 兜底；无法确认存活时 fail-closed。
if (options.pid !== null) {
  try {
    process.kill(options.pid, 0);
  } catch (error) {
    fail(
      2,
      `PROCESS_NOT_RUNNING: cannot confirm pid ${options.pid} is alive (${error?.code ?? error}); refusing to click.`
    );
  }
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  let lastError = 'no attempt made';
  for (let attempt = 0; attempt < MAX_PAGE_TARGET_ATTEMPTS; attempt += 1) {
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
        lastError = 'no application page target yet';
      } else {
        lastError = `HTTP ${response.status}`;
      }
    } catch (error) {
      lastError = String(error);
    }
    await sleep(250);
  }
  fail(2, `CDP_UNAVAILABLE: page target not found on port ${port} (${lastError}); refusing to click.`);
}

const target = await findPageTarget();
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  const timer = setTimeout(() => {
    reject(new Error('CDP WebSocket open timeout'));
  }, 10000);
  socket.addEventListener(
    'open',
    () => {
      clearTimeout(timer);
      resolve();
    },
    { once: true }
  );
  socket.addEventListener(
    'error',
    (event) => {
      clearTimeout(timer);
      reject(new Error(`CDP WebSocket error: ${event?.message ?? 'unknown'}`));
    },
    { once: true }
  );
}).catch((error) => {
  fail(2, `CDP_UNAVAILABLE: ${error.message}; refusing to click.`);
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

function send(method, params = {}, timeoutMs = 10000) {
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
    throw new Error(`Runtime.evaluate failed: ${JSON.stringify(result.exceptionDetails).slice(0, 400)}`);
  }
  return result.result.value;
}

// verify-only 身份核对时，WebView2 偶发停留在 about:blank；显式导航到应用入口后再核对，
// 不改变任何应用状态（页面本来就要加载同一入口）。正式点击关闭路径不做导航。
if (options.verifyOnly) {
  let currentUrl = '';
  try {
    currentUrl = String(await evaluate('location.href'));
  } catch {
    currentUrl = '';
  }
  if (!/^https?:\/\/(tauri\.localhost|localhost)(:|\/|$)/.test(currentUrl)) {
    try {
      await send('Page.navigate', { url: 'http://tauri.localhost/' }, 15000);
      await sleep(1500);
    } catch {
      // 导航失败由后续页面状态检查 fail-closed。
    }
  }
}

// 页面仍是 WorkManager 应用页面才允许继续：避免在刷新页/错误页/devtools 上误点击。
let pageState;
try {
  pageState = await evaluate(`(() => {
    const internals = window.__TAURI_INTERNALS__;
    const closeButton = document.querySelector('.window-control--close');
    return {
      href: String(location.href),
      hasInternals: typeof internals === 'object' && internals !== null && typeof internals.invoke === 'function',
      hasAppShell: document.querySelector('.app-shell') !== null,
      hasTitlebar: document.querySelector('.window-titlebar') !== null,
      hasCloseButton: closeButton !== null && !closeButton.disabled
    };
  })()`);
} catch (error) {
  fail(2, `CDP_UNAVAILABLE: page evaluation failed (${error.message}); refusing to click.`);
}
if (
  !pageState ||
  pageState.hasInternals !== true ||
  pageState.hasAppShell !== true ||
  pageState.hasTitlebar !== true ||
  pageState.hasCloseButton !== true
) {
  fail(
    2,
    `APP_PAGE_UNAVAILABLE: CDP target is not the WorkManager app page (${JSON.stringify(pageState)}); refusing to click.`
  );
}

// 从页面内读取真实运行时身份：runtimeMode + dataRoot + databasePath。
let healthResult;
try {
  healthResult = await evaluate(`(async () => {
    try {
      const value = await window.__TAURI_INTERNALS__.invoke('get_database_health');
      return { ok: true, value };
    } catch (error) {
      return { ok: false, error: String(error) };
    }
  })()`);
} catch (error) {
  fail(2, `CDP_UNAVAILABLE: get_database_health evaluation failed (${error.message}); refusing to click.`);
}
if (!healthResult || healthResult.ok !== true || typeof healthResult.value !== 'object' || healthResult.value === null) {
  const detail = healthResult && healthResult.ok === false ? String(healthResult.error).slice(0, 300) : 'empty payload';
  fail(2, `HEALTH_UNAVAILABLE: get_database_health failed (${detail}); refusing to click.`);
}

const health = healthResult.value;
if (health.runtimeMode !== 'debug-test') {
  fail(
    3,
    `IDENTITY_MISMATCH: runtimeMode=${JSON.stringify(health.runtimeMode)} expected "debug-test"; refusing to click.`
  );
}
if (typeof health.dataRoot !== 'string' || typeof health.databasePath !== 'string') {
  fail(3, 'IDENTITY_MISMATCH: health payload is missing dataRoot/databasePath; refusing to click.');
}
if (normalizeWinPath(options.dataRoot) !== normalizeWinPath(health.dataRoot)) {
  fail(
    3,
    `IDENTITY_MISMATCH: dataRoot ${JSON.stringify(health.dataRoot)} is not this round's UAT (${options.dataRoot}); refusing to click.`
  );
}
if (normalizeWinPath(options.database) !== normalizeWinPath(health.databasePath)) {
  fail(
    3,
    `IDENTITY_MISMATCH: databasePath ${JSON.stringify(health.databasePath)} is not this round's UAT (${options.database}); refusing to click.`
  );
}
console.log('IDENTITY_VERIFIED=true');

if (options.verifyOnly) {
  socket.close();
  console.log('VERIFY_ONLY=true');
  process.exit(0);
}

let clicked = false;
try {
  clicked = await evaluate(`(() => {
    const button = document.querySelector('.window-control--close');
    if (button === null || button.disabled) return false;
    button.click();
    return true;
  })()`);
} catch (error) {
  fail(2, `CDP_UNAVAILABLE: close button click failed (${error.message}); refusing fallback.`);
}

socket.close();
console.log(clicked === true ? 'CLOSE_BUTTON_CLICKED=true' : 'CLOSE_BUTTON_CLICKED=false');
process.exit(clicked === true ? 0 : 2);
