/**
 * M3 可控时钟写入守卫（inspect-m3-ui.mjs 与 verify-m3-ui.ps1 / verify-m3-toast.ps1 编排共用）。
 *
 * 规则：
 * - 只允许写 <test-root>\<uat-root>\clock.txt，本轮根目录由 --data-root 明确传入并核对；
 * - 首次创建用独占创建（已存在即拒绝），绝不覆盖旧时钟；
 * - 后续写入先核对实际路径、重解析点、硬链接数，再以 r+ 打开并核对打开后的文件身份，
 *   最后才截断写入。
 *
 * 命令行：node m3-clock.mjs --data-root <round>\app\data --clock <round>\clock.txt --value <RFC3339> [--create]
 * 成功 stdout 输出 M3_CLOCK_OK=<value> 并退出 0；拒绝时 stderr 输出 CLOCK_REJECTED <原因> 并退出 2。
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const TEST_ROOT = 'D:\\WorkManager-test-data';

export class ClockRejectedError extends Error {
  constructor(message) {
    super(message);
    this.name = 'ClockRejectedError';
  }
}

function reject(message) {
  throw new ClockRejectedError(message);
}

function ioRejected(operation, target, error) {
  const detail = error?.code ?? error?.message ?? String(error);
  return new ClockRejectedError(`clock ${operation} failed for ${target}: ${detail}`);
}

function runClockIo(operation, target, action) {
  try {
    return action();
  } catch (error) {
    if (error instanceof ClockRejectedError) throw error;
    throw ioRejected(operation, target, error);
  }
}

// 部分写入是合法结果；只有每一次都取得有效进展，才允许报告完整写入成功。
function writeAllSync(fd, buffer, target) {
  let offset = 0;
  while (offset < buffer.length) {
    const remaining = buffer.length - offset;
    let written;
    try {
      written = fs.writeSync(fd, buffer, offset, remaining, offset);
    } catch (error) {
      throw ioRejected('writeSync', target, error);
    }
    if (!Number.isInteger(written) || written <= 0 || written > remaining) {
      throw new ClockRejectedError(
        `clock writeSync made no valid progress for ${target}: offset=${offset} remaining=${remaining} written=${String(written)}`
      );
    }
    offset += written;
  }
}

// 关闭失败不能吞掉，也不能覆盖已经发生的主错误。
function closeClockFd(fd, target, primaryError) {
  try {
    fs.closeSync(fd);
  } catch (error) {
    const closeError = ioRejected('closeSync', target, error);
    if (primaryError) {
      primaryError.message = `${primaryError.message}; ${closeError.message}`;
      return;
    }
    throw closeError;
  }
}

export function normalizeWinPath(value) {
  return path.win32.resolve(value).toLowerCase();
}

function assertUnderTestRoot(target, label) {
  const resolved = path.resolve(target);
  const root = path.resolve(TEST_ROOT);
  if (
    normalizeWinPath(resolved) !== normalizeWinPath(root) &&
    !normalizeWinPath(resolved).startsWith(`${normalizeWinPath(root)}${path.sep}`)
  ) {
    reject(`${label} is outside test root: ${resolved}`);
  }
}

function assertRoundDirectory(round) {
  let info;
  try {
    info = fs.lstatSync(round.uatRoot);
  } catch {
    reject(`clock round root is missing: ${round.uatRoot}`);
  }
  if (!info.isDirectory() || info.isSymbolicLink()) {
    reject(`clock round root is not a regular directory: ${round.uatRoot}`);
  }
  let realRoot;
  try {
    realRoot = fs.realpathSync.native(round.uatRoot);
  } catch {
    reject(`clock round root cannot be resolved: ${round.uatRoot}`);
  }
  if (normalizeWinPath(realRoot) !== normalizeWinPath(round.uatRoot)) {
    reject(`clock round root resolves outside this round: ${realRoot}`);
  }
}

// 由编排明确传入 dataRoot 和 clock，推导并核对唯一的本轮 clock.txt。
export function resolveRoundClockTarget(clockFile, dataRoot) {
  const roundClock = path.resolve(clockFile);
  const roundDataRoot = path.resolve(dataRoot);
  const uatRoot = path.resolve(roundDataRoot, '..', '..');
  const expectedDataRoot = path.join(uatRoot, 'app', 'data');
  const expectedClockFile = path.join(uatRoot, 'clock.txt');
  if (normalizeWinPath(roundDataRoot) !== normalizeWinPath(expectedDataRoot)) {
    reject(`--data-root must be this round's <uat-root>\\app\\data: ${roundDataRoot}`);
  }
  if (normalizeWinPath(roundClock) !== normalizeWinPath(expectedClockFile)) {
    reject(`clock path is not this round's <uat-root>\\clock.txt: ${roundClock}`);
  }
  assertUnderTestRoot(uatRoot, 'clock round root');
  assertUnderTestRoot(roundDataRoot, 'clock data root');
  assertUnderTestRoot(roundClock, 'clock file');
  return { uatRoot, dataRoot: roundDataRoot, clockFile: roundClock };
}

export function assertRoundClockFile(clockFile, dataRoot) {
  const round = resolveRoundClockTarget(clockFile, dataRoot);
  assertRoundDirectory(round);
  let info;
  try {
    info = fs.lstatSync(round.clockFile);
  } catch {
    reject(`clock file is missing: ${round.clockFile}`);
  }
  if (!info.isFile() || info.isSymbolicLink()) {
    reject(`clock target is not a regular file: ${round.clockFile}`);
  }
  if (info.nlink !== 1) {
    reject(`clock target has ${info.nlink} hard links: ${round.clockFile}`);
  }
  let real;
  try {
    real = fs.realpathSync.native(round.clockFile);
  } catch {
    reject(`clock target cannot be resolved: ${round.clockFile}`);
  }
  if (normalizeWinPath(real) !== normalizeWinPath(round.clockFile)) {
    reject(`clock target resolves outside this round: ${real}`);
  }
}

// 首次创建：独占创建，已存在即拒绝。
export function createRoundClock(clockFile, dataRoot, value) {
  const round = resolveRoundClockTarget(clockFile, dataRoot);
  assertRoundDirectory(round);
  try {
    fs.lstatSync(round.clockFile);
    reject(`clock file already exists; first creation must be exclusive: ${round.clockFile}`);
  } catch (error) {
    if (error instanceof ClockRejectedError) throw error;
    if (error.code !== 'ENOENT') {
      reject(`clock target cannot be inspected before creation: ${round.clockFile}`);
    }
  }
  let fd;
  try {
    fd = fs.openSync(round.clockFile, 'wx');
  } catch (error) {
    throw ioRejected('openSync', round.clockFile, error);
  }
  let failure = null;
  try {
    writeAllSync(fd, Buffer.from(value, 'utf8'), round.clockFile);
    runClockIo('fsyncSync', round.clockFile, () => fs.fsyncSync(fd));
  } catch (error) {
    failure = error;
    throw error;
  } finally {
    closeClockFd(fd, round.clockFile, failure);
  }
}

// 后续写入：绑定本轮 clock.txt，通过路径/重解析点/链接数/打开后文件身份检查才写入。
export function writeRoundClock(clockFile, dataRoot, value) {
  assertRoundClockFile(clockFile, dataRoot);
  const expectedClockFile = path.resolve(clockFile);
  let before;
  try {
    before = fs.lstatSync(expectedClockFile);
  } catch {
    reject(`clock file disappeared before write: ${expectedClockFile}`);
  }
  let fd;
  try {
    fd = fs.openSync(expectedClockFile, 'r+');
  } catch (error) {
    throw ioRejected('openSync', expectedClockFile, error);
  }
  let failure = null;
  try {
    const opened = runClockIo('fstatSync', expectedClockFile, () => fs.fstatSync(fd));
    if (
      !opened.isFile() ||
      opened.nlink !== 1 ||
      opened.ino !== before.ino ||
      opened.dev !== before.dev
    ) {
      reject('clock target changed, gained a hard link, or was replaced before write');
    }
    let realAfterOpen;
    try {
      realAfterOpen = fs.realpathSync.native(expectedClockFile);
    } catch {
      reject(`clock target cannot be resolved after open: ${expectedClockFile}`);
    }
    if (normalizeWinPath(realAfterOpen) !== normalizeWinPath(expectedClockFile)) {
      reject(`clock target real path changed after open: ${realAfterOpen}`);
    }
    runClockIo('ftruncateSync', expectedClockFile, () => fs.ftruncateSync(fd, 0));
    writeAllSync(fd, Buffer.from(value, 'utf8'), expectedClockFile);
    runClockIo('fsyncSync', expectedClockFile, () => fs.fsyncSync(fd));
  } catch (error) {
    failure = error;
    throw error;
  } finally {
    closeClockFd(fd, expectedClockFile, failure);
  }
}

function runCli() {
  const args = process.argv.slice(2);
  function arg(name, fallback = '') {
    const index = args.indexOf(`--${name}`);
    return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
  }
  const clockFile = arg('clock');
  const dataRoot = arg('data-root');
  const value = arg('value');
  const exclusive = args.includes('--create');
  if (!clockFile || !dataRoot || !value) {
    console.error('CLOCK_REJECTED --clock/--data-root/--value are required');
    process.exit(2);
  }
  try {
    if (exclusive) {
      createRoundClock(clockFile, dataRoot, value);
    } else {
      writeRoundClock(clockFile, dataRoot, value);
    }
  } catch (error) {
    console.error(`CLOCK_REJECTED ${error.message}`);
    process.exit(2);
  }
  console.log(`M3_CLOCK_OK=${value}`);
  process.exit(0);
}

const invokedPath = process.argv[1] ? path.resolve(process.argv[1]) : '';
const modulePath = fileURLToPath(import.meta.url);
if (invokedPath && normalizeWinPath(invokedPath) === normalizeWinPath(modulePath)) {
  runCli();
}
