<script lang="ts">
  import { onMount } from 'svelte';

  import {
    MaintenanceIpcError,
    createBackup,
    executeCleanup,
    listBackups,
    previewCleanup,
    restoreBackup
  } from '../../bridge/maintenance';
  import type {
    BackupEntryDto,
    BackupListDto,
    CleanupPreviewDto,
    CleanupResultDto,
    RestoreResultDto
  } from '../../contracts/maintenance';
  import { formatBeijingTime } from '../../presentation/healthFormat';
  import Button from '../../ui/components/Button.svelte';

  interface Failure {
    readonly code: string;
    readonly message: string;
  }

  let preview = $state<CleanupPreviewDto | null>(null);
  let previewLoading = $state(false);
  let previewError = $state<Failure | null>(null);
  let confirmingCleanup = $state(false);
  let cleaning = $state(false);
  let cleanupResult = $state<CleanupResultDto | null>(null);

  let backups = $state<BackupListDto | null>(null);
  let backupsLoading = $state(false);
  let backupsError = $state<Failure | null>(null);
  let creatingBackup = $state(false);
  let backupMessage = $state<string | null>(null);
  let restoreTarget = $state<BackupEntryDto | null>(null);
  let restoring = $state(false);
  let restoreResult = $state<RestoreResultDto | null>(null);
  let restoreError = $state<Failure | null>(null);

  const cleanupTotal = $derived(preview?.counts.total ?? 0);
  const dueItems = $derived(preview?.workItems ?? []);
  const manualBackupCount = $derived(
    backups?.entries.filter((entry) => !entry.isPreRestore).length ?? 0
  );

  function toFailure(cause: unknown, fallback: string): Failure {
    if (cause instanceof MaintenanceIpcError) {
      return { code: cause.code, message: cause.message };
    }
    if (cause instanceof Error && cause.message.trim().length > 0) {
      return { code: 'frontend-unexpected-error', message: cause.message };
    }
    return { code: 'frontend-unexpected-error', message: fallback };
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) {
      return `${bytes} B`;
    }
    if (bytes < 1024 * 1024) {
      return `${(bytes / 1024).toFixed(1)} KB`;
    }
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function statusLabel(status: string): string {
    return status === 'completed' ? '已完成' : '已放弃';
  }

  async function loadPreview(): Promise<void> {
    if (previewLoading || cleaning) {
      return;
    }
    previewLoading = true;
    previewError = null;
    confirmingCleanup = false;
    try {
      preview = await previewCleanup();
      cleanupResult = null;
    } catch (cause: unknown) {
      preview = null;
      previewError = toFailure(cause, '生成清理预览失败，请重试。');
    } finally {
      previewLoading = false;
    }
  }

  async function runCleanup(): Promise<void> {
    if (preview === null || cleaning || previewLoading) {
      return;
    }
    cleaning = true;
    previewError = null;
    try {
      const result = await executeCleanup(
        preview.previewedOn,
        preview.workItems.map((item) => item.id)
      );
      cleanupResult = result;
      preview = null;
      confirmingCleanup = false;
    } catch (cause: unknown) {
      const failure = toFailure(cause, '执行清理失败，请重试。');
      previewError = failure;
      confirmingCleanup = false;
      // 范围或日期变化时先刷新预览，再让用户确认。
      if (
        failure.code === 'cleanup-preview-stale' ||
        failure.code === 'cleanup-preview-mismatch' ||
        failure.code === 'cleanup-snapshot-missing'
      ) {
        preview = null;
        await loadPreview();
      }
    } finally {
      cleaning = false;
    }
  }

  async function loadBackups(): Promise<void> {
    if (backupsLoading) {
      return;
    }
    backupsLoading = true;
    backupsError = null;
    try {
      backups = await listBackups();
    } catch (cause: unknown) {
      backupsError = toFailure(cause, '读取备份列表失败，请重试。');
    } finally {
      backupsLoading = false;
    }
  }

  async function runBackup(): Promise<void> {
    if (creatingBackup || restoring) {
      return;
    }
    creatingBackup = true;
    backupsError = null;
    backupMessage = null;
    try {
      backups = await createBackup();
      backupMessage = `已创建备份；当前保留最近 ${backups.keepLimit} 份手动备份。`;
    } catch (cause: unknown) {
      backupsError = toFailure(cause, '创建备份失败，请重试。');
    } finally {
      creatingBackup = false;
    }
  }

  async function runRestore(): Promise<void> {
    if (restoreTarget === null || restoring) {
      return;
    }
    const target = restoreTarget;
    restoring = true;
    restoreError = null;
    restoreResult = null;
    try {
      const result = await restoreBackup(target.fileName);
      restoreResult = result;
      restoreTarget = null;
      backupMessage = null;
      await loadBackups();
    } catch (cause: unknown) {
      restoreError = toFailure(cause, '恢复备份失败；当前数据库已保留。');
      restoreTarget = null;
    } finally {
      restoring = false;
    }
  }

  onMount(() => {
    void loadBackups();
  });
</script>

<section class="maintenance-section" aria-labelledby="maintenance-cleanup-title" data-maintenance-cleanup>
  <h2 id="maintenance-cleanup-title" class="group-title">数据清理（工作档案与历史）</h2>
  <div class="maintenance-body">
    <p class="maintenance-description">
      已完成和已放弃的工作档案保留 3 个日历月：进入该状态的业务日期 + 3 个日历月为到期日，到期日当天即视为到期。
      未完成和进行中的工作长期保留。每日计划、复盘明细、执行日志和日报快照独立保留 1 年。
      清理只删除数据库记录，<strong>绝不删除、移动、覆盖或重命名磁盘上的原始附件文件</strong>。
    </p>

    <div class="maintenance-actions">
      <Button
        type="button"
        size="sm"
        variant="secondary"
        actionName="preview-cleanup"
        loading={previewLoading}
        disabled={cleaning}
        onclick={() => void loadPreview()}
      >
        生成清理预览
      </Button>
      {#if cleanupTotal === 0 && preview !== null}
        <span class="hint" data-cleanup-none>当前没有到期数据。</span>
      {/if}
    </div>

    {#if previewError}
      <div class="maintenance-error" role="alert" data-cleanup-error>
        <p>{previewError.message}</p>
        <p class="maintenance-code">错误码：{previewError.code}</p>
      </div>
    {/if}

    {#if preview !== null}
      <div class="preview" data-cleanup-preview-result>
        <p class="preview-line">
          预览日期 {preview.previewedOn}；每日数据保留截止 {preview.dailyCutoff}；
          到期工作档案 {dueItems.length} 项，合计 {cleanupTotal} 条记录。
        </p>
        {#if preview.snapshotsToRefresh > 0}
          <p class="preview-line preview-line--warning" data-cleanup-snapshots-pending>
            执行前会先补齐/刷新 {preview.snapshotsToRefresh} 个日期的历史日报快照，
            确认清理后仍可还原标题、项目、执行结果和事项标识。
          </p>
        {/if}

        {#if dueItems.length > 0}
          <ul class="due-list" data-cleanup-due-list>
            {#each dueItems as item (item.id)}
              <li class="due-item" data-cleanup-due-id={item.id}>
                <span class="due-title">{item.title}</span>
                <span class="due-meta">
                  {item.projectName ?? '未归属项目'} · {statusLabel(item.lifecycleStatus)} ·
                  {item.enteredOn} 到期 {item.dueOn}
                </span>
              </li>
            {/each}
          </ul>
        {/if}

        <dl class="count-grid" data-cleanup-counts>
          <div><dt>工作档案</dt><dd>{preview.counts.workItems}</dd></div>
          <div><dt>详细日志</dt><dd>{preview.counts.workLogs}</dd></div>
          <div><dt>状态历史</dt><dd>{preview.counts.historyEvents}</dd></div>
          <div><dt>附件路径</dt><dd>{preview.counts.attachments}</dd></div>
          <div><dt>子任务</dt><dd>{preview.counts.subtasks}</dd></div>
          <div><dt>每日计划</dt><dd>{preview.counts.dailyPlans}</dd></div>
          <div><dt>复盘明细</dt><dd>{preview.counts.dailyReviewItems}</dd></div>
          <div><dt>日报快照</dt><dd>{preview.counts.reportSnapshots}</dd></div>
          <div><dt>执行日志</dt><dd>{preview.counts.expiredFocusEvents}</dd></div>
          <div><dt>合计</dt><dd>{preview.counts.total}</dd></div>
        </dl>

        {#if confirmingCleanup}
          <div class="confirm" role="alertdialog" data-cleanup-confirm>
            <p>
              确认按上述范围执行清理？会删除 {dueItems.length} 项到期工作档案及 {cleanupTotal} 条关联记录；
              执行前会在同一事务内复核到期条件和当前状态，任一失败完整回滚。磁盘原始附件不会被删除。
            </p>
            <div class="confirm-actions">
              <Button
                type="button"
                size="sm"
                variant="danger"
                actionName="confirm-cleanup"
                loading={cleaning}
                onclick={() => void runCleanup()}
              >
                确认执行清理
              </Button>
              <Button
                type="button"
                size="sm"
                variant="secondary"
                disabled={cleaning}
                onclick={() => {
                  confirmingCleanup = false;
                }}
              >
                取消
              </Button>
            </div>
          </div>
        {:else}
          <div class="maintenance-actions">
            <Button
              type="button"
              size="sm"
              variant="secondary"
              actionName="execute-cleanup"
              disabled={cleaning}
              onclick={() => {
                confirmingCleanup = true;
              }}
            >
              执行清理
            </Button>
          </div>
        {/if}
      </div>
    {/if}

    {#if cleanupResult !== null}
      <div class="result" role="status" data-cleanup-result>
        <p>
          清理完成：删除工作档案 {cleanupResult.deleted.workItems} 项、详细日志
          {cleanupResult.deleted.workLogs} 条、状态历史 {cleanupResult.deleted.historyEvents} 条、附件路径
          {cleanupResult.deleted.attachments} 条、子任务 {cleanupResult.deleted.subtasks} 条。
        </p>
        <p>
          每日数据清理到 {cleanupResult.dailyCutoff}：每日计划 {cleanupResult.deleted.dailyPlans} 条、复盘明细
          {cleanupResult.deleted.dailyReviewItems} 条、日报快照 {cleanupResult.deleted.reportSnapshots} 条、执行日志
          {cleanupResult.deleted.expiredFocusEvents} 条；执行前刷新快照
          {cleanupResult.refreshedSnapshots} 个日期。
        </p>
      </div>
    {/if}
  </div>
</section>

<section class="maintenance-section" aria-labelledby="maintenance-backup-title" data-backup-section>
  <h2 id="maintenance-backup-title" class="group-title">数据备份与恢复</h2>
  <div class="maintenance-body">
    <p class="maintenance-description">
      手动备份使用 SQLite 在线备份 API，包含 WAL 中已提交的数据；先写临时文件，完整性检查通过后才发布到便携备份目录。
      备份是普通 SQLite 文件，不加密，按保留数量自动轮转；恢复前会先保留当前库，恢复成功后立即按保留规则清理，
      旧备份不会让到期数据留在正常使用的库中。
    </p>

    <div class="maintenance-actions">
      <Button
        type="button"
        size="sm"
        actionName="create-backup"
        loading={creatingBackup}
        disabled={restoring}
        onclick={() => void runBackup()}
      >
        立即备份
      </Button>
      <Button
        type="button"
        size="sm"
        variant="secondary"
        actionName="reload-backups"
        loading={backupsLoading}
        disabled={restoring || creatingBackup}
        onclick={() => void loadBackups()}
      >
        刷新列表
      </Button>
      {#if backups !== null}
        <span class="hint" data-backup-keep-limit>
          手动备份 {manualBackupCount}/{backups.keepLimit} 份；目录 {backups.backupDir}
        </span>
      {/if}
    </div>

    {#if backupMessage}
      <p class="maintenance-message" role="status" data-backup-message>{backupMessage}</p>
    {/if}
    {#if backupsError}
      <div class="maintenance-error" role="alert" data-backup-error>
        <p>{backupsError.message}</p>
        <p class="maintenance-code">错误码：{backupsError.code}</p>
      </div>
    {/if}

    {#if backups !== null && backups.entries.length === 0}
      <p class="hint" data-backup-empty>还没有备份文件。点击「立即备份」创建第一份。</p>
    {:else if backups !== null}
      <ul class="backup-list" data-backup-list>
        {#each backups.entries as entry (entry.fileName)}
          <li class="backup-item" data-backup-entry data-backup-file={entry.fileName}>
            <div class="backup-copy">
              <p class="backup-name">
                {entry.fileName}
                {#if entry.isPreRestore}
                  <span class="backup-badge">恢复前自动保留</span>
                {/if}
              </p>
              <p class="backup-meta">
                {formatBytes(entry.sizeBytes)} · {formatBeijingTime(entry.modifiedAt)}
              </p>
            </div>
            {#if restoreTarget?.fileName === entry.fileName}
              <div class="confirm" role="alertdialog" data-backup-confirm>
                <p>
                  确认用所选备份替换当前数据库？备份生成之后新增或修改的数据可能丢失。
                  恢复前会自动生成当前库的恢复前副本；恢复成功后仍会执行 3 个月工作档案和
                  1 年每日数据的保留规则。无效备份或恢复失败时，当前库保持可用。
                </p>
                <div class="confirm-actions">
                  <Button
                    type="button"
                    size="sm"
                    variant="danger"
                    actionName="confirm-restore"
                    loading={restoring}
                    onclick={() => void runRestore()}
                  >
                    确认恢复
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="secondary"
                    disabled={restoring}
                    onclick={() => {
                      restoreTarget = null;
                    }}
                  >
                    取消
                  </Button>
                </div>
              </div>
            {:else}
              <Button
                type="button"
                size="sm"
                variant="secondary"
                actionName="restore-backup"
                disabled={restoring || creatingBackup}
                onclick={() => {
                  restoreTarget = entry;
                  restoreError = null;
                  restoreResult = null;
                }}
              >
                恢复
              </Button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}

    {#if restoreError}
      <div class="maintenance-error" role="alert" data-restore-error>
        <p>{restoreError.message}</p>
        <p class="maintenance-code">错误码：{restoreError.code}</p>
      </div>
    {/if}

    {#if restoreResult !== null}
      <div class="result" role="status" data-restore-result>
        <p>
          已恢复 {restoreResult.fileName}：schema {restoreResult.schemaVersion}
          {restoreResult.migrated ? '（已从旧版本迁移）' : ''}；恢复前当前库已保留为
          {restoreResult.preRestoreFile}。
        </p>
        <p>
          恢复后立即按保留规则清理：到期工作档案 {restoreResult.cleanup.deleted.workItems} 项、每日计划
          {restoreResult.cleanup.deleted.dailyPlans} 条、日报快照
          {restoreResult.cleanup.deleted.reportSnapshots} 条。
        </p>
        <p class="hint">其他页面会在重新进入时读取恢复后的数据库。</p>
      </div>
    {/if}
  </div>
</section>

<style>
  .maintenance-section {
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-card);
    overflow: hidden;
  }

  .group-title {
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--color-divider);
    background-color: var(--color-surface-muted);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 700;
    letter-spacing: 0.03em;
  }

  .maintenance-body {
    padding: var(--space-4);
  }

  .maintenance-description {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.7;
  }

  .maintenance-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .preview {
    margin-top: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .preview-line {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .preview-line--warning {
    margin-top: var(--space-1);
    color: var(--color-warning-text);
  }

  .due-list {
    margin: var(--space-2) 0 0;
    padding: 0;
    list-style: none;
  }

  .due-item {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) 0;
    border-bottom: 1px dashed var(--color-divider);
    font-size: var(--font-size-caption);
  }

  .due-title {
    color: var(--color-text-primary);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .due-meta {
    color: var(--color-text-secondary);
  }

  .count-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: var(--space-2);
    margin: var(--space-3) 0 0;
  }

  .count-grid div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    font-size: var(--font-size-caption);
  }

  .count-grid dt {
    color: var(--color-text-secondary);
  }

  .count-grid dd {
    margin: 0;
    color: var(--color-text-primary);
    font-weight: 700;
  }

  .confirm {
    margin-top: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--color-warning-border);
    border-radius: var(--radius-md);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .confirm-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .result {
    margin-top: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--color-success-border);
    border-radius: var(--radius-md);
    background-color: var(--color-success-bg);
    color: var(--color-success-text);
    font-size: var(--font-size-auxiliary);
    line-height: 1.7;
  }

  .maintenance-error {
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
  }

  .maintenance-code {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .maintenance-message {
    margin-top: var(--space-2);
    color: var(--color-success-text);
    font-size: var(--font-size-auxiliary);
  }

  .backup-list {
    margin: var(--space-3) 0 0;
    padding: 0;
    list-style: none;
  }

  .backup-item {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .backup-item + .backup-item {
    margin-top: var(--space-2);
  }

  .backup-copy {
    flex: 1 1 320px;
    min-width: 0;
  }

  .backup-name {
    color: var(--color-text-primary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .backup-badge {
    margin-left: var(--space-1);
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background-color: var(--color-surface);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .backup-meta {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .backup-item .confirm {
    flex-basis: 100%;
  }
</style>
