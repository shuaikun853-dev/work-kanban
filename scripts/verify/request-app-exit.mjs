/**
 * 通过真实 IPC 触发“退出 WorkManager”（与设置页/托盘退出同一 `quit_app` 命令），
 * 用于验证关窗隐藏后“明确退出→进程结束”的独立路径。
 *
 * 调用前必须核对页面身份：
 * - 页面是 WorkManager 应用页且 Tauri IPC 可用；
 * - get_database_health 的 dataRoot/databasePath 与本轮 UAT 逐字一致；
 * - 可选 --runtime-mode 与健康检查的 runtimeMode 相等（Debug 用 debug-test）。
 *
 * 用法：
 *   node scripts/verify/request-app-exit.mjs <port> --data-root <dir> --database <file> [--pid <pid>] [--runtime-mode <mode>] [--verify-only]
 *
 * 退出码：
 *   0 = 身份已确认（`--verify-only`），或已调用退出命令（进程是否结束由调用方 WaitForExit 断言）；
 *   2 = CDP/页面/IPC 不可用；
 *   3 = 身份不匹配。
 */

import path from 'node:path';

const USAGE =
  'usage: node scripts/verify/request-app-exit.mjs <port> --data-root <dir> --database <file> [--pid <pid>] [--runtime-mode <mode>] [--verify-only]';

function fail(code, message) {
  console.error(message);
  process.exit(code);
}

function normalizeWinPath(value) {
  return path.win32.resolve(value).toLowerCase();
}

const args = process.argv.slice(2);
const port = Number(args[0] ?? '');
if (!Number.isInteger(port) || port <= 0 || port > 65535) {
  fail(2, `INVALID_ARGUMENT: invalid CDP port. ${USAGE}`);
}
const options = { dataRoot: '', database: '', pid: null, runtimeMode: '', verifyOnly: false };
for (let index = 1; index < args.length; index += 1) {
  const arg = args[index];
  if (arg === '--verify-only') {
    options.verifyOnly = true;
    continue;
  }
  const value = args[index + 1];
  if (!['--data-root', '--database', '--pid', '--runtime-mode'].includes(arg)) {
    fail(2, `INVALID_ARGUMENT: unknown argument "${arg}". ${USAGE}`);
  }
  if (typeof value !== 'string' || value.length === 0) {
    fail(2, `INVALID_ARGUMENT: ${arg} requires a value. ${USAGE}`);
  }
  index += 1;
  if (arg === '--data-root') options.dataRoot = value;
  else if (arg === '--database') options.database = value;
  else if (arg === '--pid') options.pid = Number(value);
  else options.runtimeMode = value;
}
if (options.dataRoot === '' || options.database === '') {
  fail(3, 'MISSING_EXPECTED_IDENTITY: --data-root and --database are required.');
}
if (!path.win32.isAbsolute(options.dataRoot) || !path.win32.isAbsolute(options.database)) {
  fail(3, 'MISSING_EXPECTED_IDENTITY: --data-root and --database must be absolute Windows paths.');
}
if (options.pid !== null && (!Number.isInteger(options.pid) || options.pid <= 0)) {
  fail(2, `INVALID_ARGUMENT: invalid --pid. ${USAGE}`);
}
if (options.pid !== null) {
  try {
    process.kill(options.pid, 0);
  } catch (error) {
    fail(2, `PROCESS_NOT_RUNNING: pid ${options.pid} (${error?.code ?? error})`);
  }
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  const deadline = Date.now() + 30_000;
  let lastError = 'no attempt';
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
        if (page) return page;
        lastError = 'no application page target';
      } else {
        lastError = `HTTP ${response.status}`;
      }
    } catch (error) {
      lastError = String(error);
    }
    await sleep(250);
  }
  fail(2, `CDP_UNAVAILABLE: ${lastError}`);
}

const target = await findPageTarget();
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', () => reject(new Error('CDP websocket error')), {
    once: true
  });
}).catch((error) => fail(2, `CDP_UNAVAILABLE: ${error.message}`));

let nextId = 0;
const pending = new Map();
socket.addEventListener('message', (event) => {
  let message;
  try {
    message = JSON.parse(event.data);
  } catch {
    return;
  }
  const waiter = pending.get(message.id);
  if (!waiter) return;
  pending.delete(message.id);
  if (message.error) waiter.reject(new Error(JSON.stringify(message.error)));
  else waiter.resolve(message.result);
});

function send(method, params = {}, timeoutMs = 10_000) {
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`CDP timeout: ${method}`));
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
    throw new Error(`Runtime.evaluate: ${JSON.stringify(result.exceptionDetails).slice(0, 300)}`);
  }
  return result.result?.value;
}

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
  fail(2, `CDP_UNAVAILABLE: ${error.message}`);
}
if (!healthResult || healthResult.ok !== true || typeof healthResult.value !== 'object') {
  fail(2, `HEALTH_UNAVAILABLE: ${JSON.stringify(healthResult)}`);
}
const health = healthResult.value;
if (
  typeof health.dataRoot !== 'string' ||
  normalizeWinPath(health.dataRoot) !== normalizeWinPath(options.dataRoot) ||
  typeof health.databasePath !== 'string' ||
  normalizeWinPath(health.databasePath) !== normalizeWinPath(options.database)
) {
  fail(
    3,
    `IDENTITY_MISMATCH: dataRoot/databasePath do not match this round UAT (${health.dataRoot}, ${health.databasePath}).`
  );
}
if (options.runtimeMode !== '' && health.runtimeMode !== options.runtimeMode) {
  fail(
    3,
    `IDENTITY_MISMATCH: runtimeMode=${JSON.stringify(health.runtimeMode)} expected ${JSON.stringify(
      options.runtimeMode
    )}.`
  );
}

if (options.verifyOnly) {
  console.log(
    `IDENTITY_VERIFIED=true runtimeMode=${health.runtimeMode} dataRoot=${health.dataRoot} databasePath=${health.databasePath}`
  );
  socket.close();
  process.exit(0);
}

let invokeResult;
try {
  invokeResult = await evaluate(`(async () => {
    try {
      await window.__TAURI_INTERNALS__.invoke('quit_app');
      return { ok: true };
    } catch (error) {
      return { ok: false, error: String(error) };
    }
  })()`);
} catch (error) {
  // 退出命令会立即结束进程并断开 CDP；此时 Runtime.evaluate 收不到响应是预期结果。
  let stillAlive = true;
  if (options.pid !== null) {
    try {
      process.kill(options.pid, 0);
    } catch {
      stillAlive = false;
    }
  }
  if (!stillAlive) {
    console.log('EXIT_COMMAND_INVOKED=true process_exited_during_invoke=true');
    process.exit(0);
  }
  fail(2, `EXIT_INVOKE_FAILED: ${error.message}`);
}
if (!invokeResult || invokeResult.ok !== true) {
  let stillAlive = true;
  if (options.pid !== null) {
    try {
      process.kill(options.pid, 0);
    } catch {
      stillAlive = false;
    }
  }
  if (!stillAlive) {
    console.log('EXIT_COMMAND_INVOKED=true process_exited_during_invoke=true');
    process.exit(0);
  }
  fail(2, `EXIT_INVOKE_FAILED: ${JSON.stringify(invokeResult)}`);
}
console.log('EXIT_COMMAND_INVOKED=true');
socket.close();
await sleep(300);
process.exit(0);
