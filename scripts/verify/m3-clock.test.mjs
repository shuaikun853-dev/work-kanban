// R7 时钟写入回归：真实部分写入、零字节进度与 I/O 异常注入。
// 使用 node:test，不新增测试框架依赖；所有文件只创建在 D:\WorkManager-test-data 下。

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import {
  ClockRejectedError,
  createRoundClock,
  writeRoundClock
} from './m3-clock.mjs';

const TEST_ROOT = 'D:\\WorkManager-test-data';
const SCRIPT_PATH = fileURLToPath(new URL('./m3-clock.mjs', import.meta.url));

function makeRound(label) {
  fs.mkdirSync(TEST_ROOT, { recursive: true });
  const root = fs.mkdtempSync(path.join(TEST_ROOT, `m3-clock-${label}-`));
  const dataRoot = path.join(root, 'app', 'data');
  fs.mkdirSync(dataRoot, { recursive: true });
  return {
    root,
    dataRoot,
    clockFile: path.join(root, 'clock.txt'),
    cleanup() {
      fs.rmSync(root, { recursive: true, force: true });
    }
  };
}

function patchFs(method, makeReplacement) {
  const original = fs[method];
  fs[method] = makeReplacement(original);
  return () => {
    fs[method] = original;
  };
}

function eio() {
  const error = new Error('simulated EIO');
  error.code = 'EIO';
  return error;
}

function captureRejection(action, messagePattern) {
  let continued = false;
  let caught = null;
  try {
    action();
    continued = true;
  } catch (error) {
    caught = error;
  }
  assert.equal(continued, false, '时钟写入失败后不得返回成功');
  assert.ok(caught instanceof ClockRejectedError, `应抛出 ClockRejectedError，实际为 ${caught}`);
  assert.match(caught.message, messagePattern);
  return caught;
}

function runCliWithWriteFault(round, mode, value, create) {
  const preload = path.join(round.root, 'fs-fault.cjs');
  fs.writeFileSync(
    preload,
    `const fs = require('node:fs');
const original = fs.writeSync;
fs.writeSync = function (fd, buffer, offset, length, position) {
  if (process.env.M3_CLOCK_TEST_WRITE === 'zero') return 0;
  if (process.env.M3_CLOCK_TEST_WRITE === 'eio') {
    const error = new Error('simulated EIO');
    error.code = 'EIO';
    throw error;
  }
  return original.call(fs, fd, buffer, offset, length, position);
};
`,
    'utf8'
  );
  const args = [
    '--require',
    preload,
    SCRIPT_PATH,
    '--data-root',
    round.dataRoot,
    '--clock',
    round.clockFile,
    '--value',
    value
  ];
  if (create) args.push('--create');
  return spawnSync(process.execPath, args, {
    encoding: 'utf8',
    timeout: 10_000,
    env: { ...process.env, M3_CLOCK_TEST_WRITE: mode }
  });
}

test('R7-T01 首次创建遇真实部分写入时继续写完', (t) => {
  const round = makeRound('partial-create');
  t.after(() => round.cleanup());
  const value = '2026-12-07T09:01:00+08:00';
  let writes = 0;
  const restore = patchFs('writeSync', (original) => {
    return function (fd, buffer, offset, length, position) {
      writes += 1;
      return original.call(fs, fd, buffer, offset, Math.min(length, 5), position);
    };
  });
  t.after(restore);

  createRoundClock(round.clockFile, round.dataRoot, value);

  assert.ok(writes > 1, `应发生多次真实写入，实际 ${writes} 次`);
  assert.equal(fs.readFileSync(round.clockFile, 'utf8'), value);
  assert.equal(fs.statSync(round.clockFile).size, Buffer.byteLength(value));
});

test('R7-T02 后续更新遇真实部分写入时继续写完且无残留', (t) => {
  const round = makeRound('partial-update');
  t.after(() => round.cleanup());
  createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:00:00+08:00');
  const value = '2026-12-07T09:02:00+08:00';
  let writes = 0;
  const restore = patchFs('writeSync', (original) => {
    return function (fd, buffer, offset, length, position) {
      writes += 1;
      return original.call(fs, fd, buffer, offset, Math.min(length, 4), position);
    };
  });
  t.after(restore);

  writeRoundClock(round.clockFile, round.dataRoot, value);

  assert.ok(writes > 1, `应发生多次真实写入，实际 ${writes} 次`);
  assert.equal(fs.readFileSync(round.clockFile, 'utf8'), value);
  assert.equal(fs.statSync(round.clockFile).size, Buffer.byteLength(value));
  assert.equal(fs.lstatSync(round.clockFile).nlink, 1);
});

test('R7-T02 后续更新仍拒绝硬链接写穿', (t) => {
  const round = makeRound('hardlink-guard');
  t.after(() => round.cleanup());
  const target = path.join(round.root, 'other-round-clock.txt');
  const targetValue = '2026-12-07T10:30:00+08:00';
  fs.writeFileSync(target, targetValue, 'utf8');
  fs.linkSync(target, round.clockFile);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:05:00+08:00'),
    /hard link/
  );
  assert.equal(fs.readFileSync(target, 'utf8'), targetValue);
});

test('R7-T03 首次创建零字节写入拒绝且不返回成功', (t) => {
  const round = makeRound('zero-create');
  t.after(() => round.cleanup());
  const restore = patchFs('writeSync', () => () => 0);
  t.after(restore);

  captureRejection(
    () => createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:01:00+08:00'),
    /no valid progress/
  );
  assert.equal(fs.statSync(round.clockFile).size, 0);
});

test('R7-T03 后续更新零字节写入拒绝且不返回成功', (t) => {
  const round = makeRound('zero-update');
  t.after(() => round.cleanup());
  createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:00:00+08:00');
  const restore = patchFs('writeSync', () => () => 0);
  t.after(restore);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /no valid progress/
  );
  assert.equal(fs.statSync(round.clockFile).size, 0);
});

test('R7-T03 CLI 零字节写入不输出成功标记', (t) => {
  const round = makeRound('zero-cli');
  t.after(() => round.cleanup());
  const result = runCliWithWriteFault(
    round,
    'zero',
    '2026-12-07T09:01:00+08:00',
    true
  );

  assert.equal(result.status, 2, result.stderr || String(result.error));
  assert.match(result.stderr, /CLOCK_REJECTED/);
  assert.match(result.stderr, /writeSync/);
  assert.doesNotMatch(result.stdout, /M3_CLOCK_OK=/);
  assert.equal(fs.statSync(round.clockFile).size, 0);
});

test('R7-T04 首次创建 writeSync EIO 拒绝', (t) => {
  const round = makeRound('eio-create-write');
  t.after(() => round.cleanup());
  const restore = patchFs('writeSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:01:00+08:00'),
    /writeSync.*EIO/
  );
  assert.equal(fs.statSync(round.clockFile).size, 0);
});

test('R7-T04 首次创建 fsyncSync EIO 拒绝', (t) => {
  const round = makeRound('eio-create-fsync');
  t.after(() => round.cleanup());
  const restore = patchFs('fsyncSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:01:00+08:00'),
    /fsyncSync.*EIO/
  );
  assert.equal(
    fs.readFileSync(round.clockFile, 'utf8'),
    '2026-12-07T09:01:00+08:00'
  );
});

test('R7-T04 首次创建 closeSync EIO 拒绝且真实关闭描述符', (t) => {
  const round = makeRound('eio-create-close');
  t.after(() => round.cleanup());
  let closedFd = null;
  const restore = patchFs('closeSync', (original) => {
    return function (fd) {
      original.call(fs, fd);
      closedFd = fd;
      throw eio();
    };
  });
  t.after(restore);

  captureRejection(
    () => createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:01:00+08:00'),
    /closeSync.*EIO/
  );
  assert.notEqual(closedFd, null);
  assert.throws(() => fs.fstatSync(closedFd), (error) => error.code === 'EBADF');
  assert.equal(
    fs.readFileSync(round.clockFile, 'utf8'),
    '2026-12-07T09:01:00+08:00'
  );
});

test('R7-T04 后续更新 fstatSync EIO 拒绝且不截断不写入', (t) => {
  const round = makeRound('eio-update-fstat');
  t.after(() => round.cleanup());
  const originalValue = '2026-12-07T09:00:00+08:00';
  createRoundClock(round.clockFile, round.dataRoot, originalValue);
  const originals = {
    openSync: fs.openSync,
    fstatSync: fs.fstatSync,
    ftruncateSync: fs.ftruncateSync,
    writeSync: fs.writeSync
  };
  let openedFd = null;
  let truncateCalls = 0;
  let writeCalls = 0;
  const restores = [];
  const restoreAll = () => {
    while (restores.length > 0) restores.pop()();
  };
  t.after(restoreAll);

  restores.push(
    patchFs('openSync', (original) => {
      return function (...args) {
        const fd = original.apply(fs, args);
        openedFd = fd;
        return fd;
      };
    })
  );
  restores.push(
    patchFs('ftruncateSync', (original) => {
      return function (...args) {
        truncateCalls += 1;
        return original.apply(fs, args);
      };
    })
  );
  restores.push(
    patchFs('writeSync', (original) => {
      return function (...args) {
        writeCalls += 1;
        return original.apply(fs, args);
      };
    })
  );
  restores.push(patchFs('fstatSync', () => () => { throw eio(); }));

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /fstatSync.*EIO/
  );

  assert.notEqual(openedFd, null, '应已打开本轮时钟描述符');
  assert.equal(truncateCalls, 0, 'fstatSync 失败后不得继续 ftruncateSync');
  assert.equal(writeCalls, 0, 'fstatSync 失败后不得继续 writeSync');
  assert.equal(fs.readFileSync(round.clockFile, 'utf8'), originalValue);
  assert.equal(fs.lstatSync(round.clockFile).nlink, 1);
  assert.throws(
    () => originals.fstatSync.call(fs, openedFd),
    (error) => error.code === 'EBADF',
    '拒绝后必须关闭原始文件描述符'
  );

  restoreAll();
  for (const [method, original] of Object.entries(originals)) {
    assert.equal(fs[method], original, `${method} 替身未恢复`);
  }
});

test('R7-T04 后续更新 ftruncateSync EIO 拒绝且保留原内容', (t) => {
  const round = makeRound('eio-update-truncate');
  t.after(() => round.cleanup());
  const originalValue = '2026-12-07T09:00:00+08:00';
  createRoundClock(round.clockFile, round.dataRoot, originalValue);
  const restore = patchFs('ftruncateSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /ftruncateSync.*EIO/
  );
  assert.equal(fs.readFileSync(round.clockFile, 'utf8'), originalValue);
});

test('R7-T04 后续更新 writeSync EIO 拒绝', (t) => {
  const round = makeRound('eio-update-write');
  t.after(() => round.cleanup());
  createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:00:00+08:00');
  const restore = patchFs('writeSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /writeSync.*EIO/
  );
  assert.equal(fs.statSync(round.clockFile).size, 0);
});

test('R7-T04 后续更新 fsyncSync EIO 拒绝', (t) => {
  const round = makeRound('eio-update-fsync');
  t.after(() => round.cleanup());
  createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:00:00+08:00');
  const restore = patchFs('fsyncSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /fsyncSync.*EIO/
  );
  assert.equal(
    fs.readFileSync(round.clockFile, 'utf8'),
    '2026-12-07T09:02:00+08:00'
  );
});

test('R7-T04 后续更新 closeSync EIO 拒绝且真实关闭描述符', (t) => {
  const round = makeRound('eio-update-close');
  t.after(() => round.cleanup());
  createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:00:00+08:00');
  let closedFd = null;
  const restore = patchFs('closeSync', (original) => {
    return function (fd) {
      original.call(fs, fd);
      closedFd = fd;
      throw eio();
    };
  });
  t.after(restore);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /closeSync.*EIO/
  );
  assert.notEqual(closedFd, null);
  assert.throws(() => fs.fstatSync(closedFd), (error) => error.code === 'EBADF');
  assert.equal(
    fs.readFileSync(round.clockFile, 'utf8'),
    '2026-12-07T09:02:00+08:00'
  );
});

test('R7-T04 首次创建 openSync EIO 拒绝', (t) => {
  const round = makeRound('eio-create-open');
  t.after(() => round.cleanup());
  const restore = patchFs('openSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => createRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:01:00+08:00'),
    /openSync.*EIO/
  );
  assert.equal(fs.existsSync(round.clockFile), false);
});

test('R7-T04 后续更新 openSync EIO 拒绝且保留原内容', (t) => {
  const round = makeRound('eio-update-open');
  t.after(() => round.cleanup());
  const originalValue = '2026-12-07T09:00:00+08:00';
  createRoundClock(round.clockFile, round.dataRoot, originalValue);
  const restore = patchFs('openSync', () => () => { throw eio(); });
  t.after(restore);

  captureRejection(
    () => writeRoundClock(round.clockFile, round.dataRoot, '2026-12-07T09:02:00+08:00'),
    /openSync.*EIO/
  );
  assert.equal(fs.readFileSync(round.clockFile, 'utf8'), originalValue);
});
