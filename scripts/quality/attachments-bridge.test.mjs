/**
 * M5-01 附件 Bridge 运行时契约测试。
 *
 * 直接加载 src/lib/bridge/attachmentsValidation.ts（纯 TypeScript，无 Tauri/DOM 依赖），
 * 验证：
 * - 附件记录必须恰好包含 6 个字段且类型正确，多余/缺失/类型不符都视为契约违规；
 * - 附件列表必须是数组，任一条无效即整体拒绝；
 * - 原生文件选择器只接受非空路径或 null；
 * - 请求参数在发 IPC 前校验，不把空 ID 或空路径传给后端。
 *
 * 不新增前端测试框架依赖，使用 Node 内置 `node:test` / `node:assert`。
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  ATTACHMENT_CONTRACT_VIOLATION_CODE,
  ATTACHMENT_INVALID_INPUT_CODE,
  AttachmentIpcError,
  expectAttachmentId,
  expectAttachmentPath,
  expectWorkItemId,
  parseAttachment,
  parseAttachmentList,
  parseChosenPath
} from '../../src/lib/bridge/attachmentsValidation.ts';

const ATTACHMENT_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1b001';
const WORK_ITEM_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1b002';

function attachment(overrides = {}) {
  return {
    id: ATTACHMENT_ID,
    workItemId: WORK_ITEM_ID,
    originalPath: 'D:\\WorkManager-test-data\\m5\\虚构附件.txt',
    displayName: '虚构附件.txt',
    addedAt: '2026-12-11T04:00:00.000Z',
    exists: true,
    ...overrides
  };
}

function expectFailure(run, code) {
  assert.throws(run, (error) => {
    assert.ok(error instanceof AttachmentIpcError, '必须抛出 AttachmentIpcError');
    assert.equal(error.code, code);
    return true;
  });
}

test('合法附件记录被完整解析', () => {
  const parsed = parseAttachment(attachment());
  assert.deepEqual(parsed, attachment());
  assert.equal(parseAttachment(attachment({ exists: false })).exists, false);
});

test('附件记录字段集合、类型或空值不符合契约时拒绝', () => {
  const cases = [
    attachment({ extra: 'not allowed' }),
    (() => {
      const { displayName, ...rest } = attachment();
      return rest;
    })(),
    attachment({ id: '' }),
    attachment({ id: 42 }),
    attachment({ workItemId: null }),
    attachment({ originalPath: '   ' }),
    attachment({ displayName: null }),
    attachment({ addedAt: 20261211 }),
    attachment({ exists: 'yes' })
  ];
  for (const value of cases) {
    expectFailure(() => parseAttachment(value), ATTACHMENT_CONTRACT_VIOLATION_CODE);
  }
  expectFailure(() => parseAttachment(null), ATTACHMENT_CONTRACT_VIOLATION_CODE);
  expectFailure(() => parseAttachment([]), ATTACHMENT_CONTRACT_VIOLATION_CODE);
});

test('附件列表必须是数组且每条都有效', () => {
  assert.deepEqual(parseAttachmentList([attachment()]), [attachment()]);
  expectFailure(() => parseAttachmentList({ entries: [] }), ATTACHMENT_CONTRACT_VIOLATION_CODE);
  expectFailure(
    () => parseAttachmentList([attachment(), attachment({ id: '' })]),
    ATTACHMENT_CONTRACT_VIOLATION_CODE
  );
});

test('文件选择器返回值只接受非空路径或取消', () => {
  assert.equal(parseChosenPath(null), null);
  assert.equal(parseChosenPath(undefined), null);
  assert.equal(parseChosenPath('D:\\虚构\\附件.txt'), 'D:\\虚构\\附件.txt');
  expectFailure(() => parseChosenPath(''), ATTACHMENT_CONTRACT_VIOLATION_CODE);
  expectFailure(() => parseChosenPath('   '), ATTACHMENT_CONTRACT_VIOLATION_CODE);
  expectFailure(() => parseChosenPath(123), ATTACHMENT_CONTRACT_VIOLATION_CODE);
});

test('请求参数在发 IPC 前校验空值与空白', () => {
  assert.equal(expectWorkItemId(' id-1 '), 'id-1');
  assert.equal(expectAttachmentId(' attachment-1 '), 'attachment-1');
  assert.equal(expectAttachmentPath(' D:\\虚构\\附件.txt '), ' D:\\虚构\\附件.txt ');
  expectFailure(() => expectWorkItemId(''), ATTACHMENT_INVALID_INPUT_CODE);
  expectFailure(() => expectAttachmentId('   '), ATTACHMENT_INVALID_INPUT_CODE);
  expectFailure(() => expectAttachmentPath(''), ATTACHMENT_INVALID_INPUT_CODE);
  expectFailure(() => expectAttachmentPath('  '), ATTACHMENT_INVALID_INPUT_CODE);
});

test('契约错误信息不回显附件路径或工作内容', () => {
  try {
    parseAttachment(attachment({ exists: 'yes' }));
    assert.fail('必须抛出契约错误');
  } catch (error) {
    assert.ok(error instanceof AttachmentIpcError);
    assert.equal(error.code, ATTACHMENT_CONTRACT_VIOLATION_CODE);
    assert.ok(!error.message.includes('D:\\'), '错误信息不得回显本机路径');
    assert.ok(!error.message.includes('虚构附件'), '错误信息不得回显展示名');
  }
});
