/**
 * M5-02 / M5-03 清理与备份 Bridge 运行时契约测试。
 *
 * 直接加载 src/lib/bridge/maintenanceValidation.ts（纯 TypeScript，无 Tauri/DOM 依赖），
 * 验证：
 * - 清理数量的 `total` 必须等于各项之和，预览与结果逐字段校验；
 * - 到期档案状态只能是 completed / abandoned，日期必须是有效业务日期；
 * - 备份列表的手动备份数量不超过保留上限，文件名不能包含路径分隔符；
 * - 恢复结果包含恢复前副本和恢复后保留清理结果；
 * - 清理执行请求必须携带有效预览日期和非空事项 ID。
 *
 * 不新增前端测试框架依赖，使用 Node 内置 `node:test` / `node:assert`。
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import {
  MAINTENANCE_CONTRACT_VIOLATION_CODE,
  MAINTENANCE_INVALID_INPUT_CODE,
  MaintenanceIpcError,
  expectBackupFileName,
  expectPreviewedOn,
  expectWorkItemIdList,
  parseBackupList,
  parseCleanupCounts,
  parseCleanupPreview,
  parseCleanupResult,
  parseRestoreResult
} from '../../src/lib/bridge/maintenanceValidation.ts';

const WORK_ITEM_ID = '9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1c001';
const BACKUP_NAME = 'workmanager-backup-20261211T120000000-abcd.db';

function expectFailure(run, code) {
  assert.throws(run, (error) => {
    assert.ok(error instanceof MaintenanceIpcError, '必须抛出 MaintenanceIpcError');
    assert.equal(error.code, code);
    return true;
  });
}

function counts(overrides = {}) {
  const base = {
    workItems: 1,
    workLogs: 2,
    historyEvents: 3,
    attachments: 1,
    subtasks: 0,
    creationGroupMembers: 0,
    emptyCreationGroups: 0,
    dailyPlans: 4,
    dailyReviewItems: 2,
    expiredFocusEvents: 1,
    reportSnapshots: 3,
    total: 17
  };
  return { ...base, ...overrides };
}

function dueItem(overrides = {}) {
  return {
    id: WORK_ITEM_ID,
    title: '虚构到期已完成工作',
    projectName: '虚构客户项目',
    lifecycleStatus: 'completed',
    enteredOn: '2026-09-11',
    dueOn: '2026-12-11',
    ...overrides
  };
}

function preview(overrides = {}) {
  return {
    previewedOn: '2026-12-11',
    dailyCutoff: '2025-12-11',
    retentionMonths: 3,
    workItems: [dueItem()],
    counts: counts(),
    snapshotDates: 2,
    snapshotsToRefresh: 1,
    ...overrides
  };
}

function cleanupResult(overrides = {}) {
  return {
    dailyCutoff: '2025-12-11',
    deleted: counts(),
    refreshedSnapshots: 2,
    ...overrides
  };
}

test('清理数量必须一致且 total 等于各项之和', () => {
  const parsed = parseCleanupCounts(counts());
  assert.equal(parsed.total, 17);
  expectFailure(
    () => parseCleanupCounts(counts({ total: 16 })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseCleanupCounts(counts({ workItems: -1 })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseCleanupCounts(counts({ workItems: 1.5 })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  const { attachments, ...missing } = counts();
  expectFailure(() => parseCleanupCounts(missing), MAINTENANCE_CONTRACT_VIOLATION_CODE);
});

test('清理预览逐字段校验，到期状态和日期合法', () => {
  assert.deepEqual(parseCleanupPreview(preview()), preview());
  expectFailure(
    () => parseCleanupPreview(preview({ retentionMonths: 0 })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () =>
      parseCleanupPreview(
        preview({ workItems: [dueItem({ lifecycleStatus: 'in_progress' })] })
      ),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseCleanupPreview(preview({ workItems: [dueItem({ dueOn: '2026-02-30' })] })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseCleanupPreview(preview({ workItems: [dueItem({ projectName: 42 })] })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseCleanupPreview(preview({ workItems: {} })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
});

test('清理结果与恢复后的清理结果使用同一套数量契约', () => {
  assert.deepEqual(parseCleanupResult(cleanupResult()), cleanupResult());
  expectFailure(
    () => parseCleanupResult(cleanupResult({ dailyCutoff: '2025-13-01' })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseCleanupResult(cleanupResult({ refreshedSnapshots: -2 })),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
});

test('备份列表受限保留数量与文件名约束', () => {
  const list = {
    backupDir: 'D:\\WorkManager-test-data\\m5\\backups',
    keepLimit: 5,
    entries: [
      {
        fileName: BACKUP_NAME,
        sizeBytes: 40960,
        modifiedAt: '2026-12-11T04:00:00.000Z',
        isPreRestore: false
      },
      {
        fileName: 'workmanager-prerestore-20261211T130000000-abcd.db',
        sizeBytes: 40960,
        modifiedAt: '2026-12-11T05:00:00.000Z',
        isPreRestore: true
      }
    ]
  };
  assert.deepEqual(parseBackupList(list), list);
  const manualEntry = list.entries[0];
  const tooMany = {
    ...list,
    entries: Array.from({ length: 6 }, (_, index) => ({
      ...manualEntry,
      fileName: `workmanager-backup-2026121${index}T120000000-abcd.db`
    }))
  };
  expectFailure(
    () => parseBackupList(tooMany),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseBackupList({ ...list, keepLimit: 0 }),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () =>
      parseBackupList({
        ...list,
        entries: [
          {
            fileName: '..\\work.db',
            sizeBytes: 1,
            modifiedAt: '2026-12-11T04:00:00.000Z',
            isPreRestore: false
          }
        ]
      }),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
});

test('恢复结果包含迁移标记、恢复前副本和保留清理结果', () => {
  const result = {
    fileName: BACKUP_NAME,
    schemaVersion: 14,
    migrated: true,
    preRestoreFile: 'workmanager-prerestore-20261211T130000000-abcd.db',
    cleanup: cleanupResult()
  };
  assert.deepEqual(parseRestoreResult(result), result);
  expectFailure(
    () => parseRestoreResult({ ...result, migrated: 'yes' }),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
  expectFailure(
    () => parseRestoreResult({ ...result, cleanup: { ...cleanupResult(), deleted: counts({ total: 1 }) } }),
    MAINTENANCE_CONTRACT_VIOLATION_CODE
  );
});

test('清理执行请求校验预览日期、事项 ID 和备份文件名', () => {
  assert.equal(expectPreviewedOn('2026-12-11'), '2026-12-11');
  expectFailure(() => expectPreviewedOn('2026-2-1'), MAINTENANCE_INVALID_INPUT_CODE);
  assert.deepEqual(expectWorkItemIdList([` ${WORK_ITEM_ID} `]), [WORK_ITEM_ID]);
  expectFailure(() => expectWorkItemIdList(['']), MAINTENANCE_INVALID_INPUT_CODE);
  assert.equal(expectBackupFileName(` ${BACKUP_NAME} `), BACKUP_NAME);
  expectFailure(() => expectBackupFileName('..\\work.db'), MAINTENANCE_INVALID_INPUT_CODE);
  expectFailure(() => expectBackupFileName('sub/dir.db'), MAINTENANCE_INVALID_INPUT_CODE);
  expectFailure(() => expectBackupFileName(''), MAINTENANCE_INVALID_INPUT_CODE);
});

/**
 * 源级披露检查（不是渲染后的组件测试）：恢复确认必须明确数据覆盖、丢失风险、
 * 恢复前副本与恢复后仍生效的保留规则（M5-A06）。
 */
test('恢复确认必须披露数据覆盖、丢失风险与保留规则', () => {
  const source = readFileSync(
    new URL('../../src/lib/features/maintenance/DataMaintenance.svelte', import.meta.url),
    'utf8'
  );
  const match = /data-backup-confirm[\s\S]*?<p>([\s\S]*?)<\/p>/.exec(source);
  assert.ok(match, '恢复确认块必须存在');
  const text = match[1].replace(/\s+/g, ' ');
  for (const required of [
    '所选备份替换当前数据库',
    '备份生成之后新增或修改的数据可能丢失',
    '恢复前副本',
    '3 个月工作档案',
    '1 年每日数据'
  ]) {
    assert.ok(text.includes(required), `恢复确认缺少披露：${required}`);
  }
});
