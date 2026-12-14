<script lang="ts">
  import type { AttachmentDto } from '../../contracts/attachments';
  import type { WorkLogDto } from '../../contracts/dailyWork';
  import type { ProjectDto } from '../../contracts/projects';
  import { normalizeWorkItemTitle } from '../../contracts/workItemTitle';
  import type {
    SubtaskDto,
    UpdateWorkItemInput,
    WorkItemActionName,
    WorkItemDto,
    WorkItemHistoryDto
  } from '../../contracts/workItems';
  import { formatBusinessDate } from '../../presentation/businessDate';
  import { formatBeijingTime } from '../../presentation/healthFormat';
  import {
    canFinishOrAbandon,
    workItemEventLabel,
    workItemStatusLabel
  } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';
  import AttachmentList from './AttachmentList.svelte';
  import SubtaskList from './SubtaskList.svelte';

  interface EditFailure {
    readonly code: string;
    readonly message: string;
  }

  interface Props {
    open: boolean;
    /** 已从数据库读回的完整事项；读取中为 `null`。 */
    item: WorkItemDto | null;
    loading?: boolean;
    /** 未归档项目，加上当前事项仍关联的已归档项目。 */
    projects: readonly ProjectDto[];
    projectsLoading?: boolean;
    projectsError?: string | null;
    submitting?: boolean;
    /** 状态动作进行中。保存和状态按钮都要停住，避免同一次点击混用两条命令。 */
    statusBusy?: boolean;
    history?: readonly WorkItemHistoryDto[];
    historyLoading?: boolean;
    /** 状态已保存但历史读取失败；只影响历史区域，不回退状态显示。 */
    historyError?: EditFailure | null;
    /** 子任务清单。读取失败只影响子任务区域，不阻塞字段和状态操作。 */
    subtasks?: readonly SubtaskDto[];
    subtasksLoading?: boolean;
    subtasksLoaded?: boolean;
    subtasksBusy?: boolean;
    subtasksError?: EditFailure | null;
    /** 只读工作进度记录（list_work_logs）。读取失败只影响该区域。 */
    workLogs?: readonly WorkLogDto[];
    workLogsLoading?: boolean;
    workLogsLoaded?: boolean;
    workLogsError?: EditFailure | null;
    /** 附件路径关联。读取失败只影响该区域。 */
    attachments?: readonly AttachmentDto[];
    attachmentsLoading?: boolean;
    attachmentsLoaded?: boolean;
    attachmentsBusy?: boolean;
    attachmentsError?: EditFailure | null;
    error?: EditFailure | null;
    onSubmit: (input: UpdateWorkItemInput) => void;
    onStatusAction: (action: WorkItemActionName) => void;
    onReloadHistory: () => void;
    onAddSubtask: (title: string) => Promise<boolean>;
    onToggleSubtask: (id: string, completed: boolean) => void;
    onDeleteSubtask: (id: string) => void;
    onReloadSubtasks: () => void;
    onReloadWorkLogs: () => void;
    onAddAttachment: () => Promise<boolean>;
    onRelinkAttachment: (id: string) => Promise<boolean>;
    onOpenAttachment: (id: string) => void;
    onRemoveAttachment: (id: string) => void;
    onReloadAttachments: () => void;
    onCancel: () => void;
  }

  let {
    open,
    item,
    loading = false,
    projects,
    projectsLoading = false,
    projectsError = null,
    submitting = false,
    statusBusy = false,
    history = [],
    historyLoading = false,
    historyError = null,
    subtasks = [],
    subtasksLoading = false,
    subtasksLoaded = true,
    subtasksBusy = false,
    subtasksError = null,
    workLogs = [],
    workLogsLoading = false,
    workLogsLoaded = true,
    workLogsError = null,
    attachments = [],
    attachmentsLoading = false,
    attachmentsLoaded = true,
    attachmentsBusy = false,
    attachmentsError = null,
    error = null,
    onSubmit,
    onStatusAction,
    onReloadHistory,
    onAddSubtask,
    onToggleSubtask,
    onDeleteSubtask,
    onReloadSubtasks,
    onReloadWorkLogs,
    onAddAttachment,
    onRelinkAttachment,
    onOpenAttachment,
    onRemoveAttachment,
    onReloadAttachments,
    onCancel
  }: Props = $props();

  const SCORE_OPTIONS = ['1', '2', '3', '4', '5'] as const;

  let dialogElement = $state<HTMLDialogElement | null>(null);
  let titleInput = $state<HTMLInputElement | null>(null);
  let loadedItemId = $state<string | null>(null);
  let title = $state('');
  /** 空字符串表示未归属项目。 */
  let selectedProjectId = $state('');
  let importance = $state('');
  let urgency = $state('');
  let dueDate = $state('');
  let description = $state('');
  let workLink = $state('');
  let touched = $state(false);

  const normalizedTitle = $derived(normalizeWorkItemTitle(title));
  const availableProjectIds = $derived(new Set(projects.map((project) => project.id)));
  const projectSelectionMissing = $derived(
    selectedProjectId !== '' &&
      !projectsLoading &&
      projectsError === null &&
      !availableProjectIds.has(selectedProjectId)
  );
  const canSubmit = $derived(
    item !== null &&
      !loading &&
      normalizedTitle.length > 0 &&
      !submitting &&
      !statusBusy &&
      !subtasksBusy &&
      !attachmentsBusy &&
      !projectsLoading &&
      !projectSelectionMissing
  );
  const showRestoreHint = $derived(
    item?.lifecycleStatus === 'pending' && history.some((row) => row.eventType === 'restored')
  );
  const showEmptyHint = $derived(touched && item !== null && normalizedTitle.length === 0 && !submitting);

  $effect(() => {
    const dialog = dialogElement;
    if (dialog === null) {
      return;
    }

    if (!open) {
      if (dialog.open) {
        dialog.close();
      }
      loadedItemId = null;
      return;
    }

    if (!dialog.open) {
      dialog.showModal();
    }

    if (item !== null && loadedItemId !== item.id) {
      title = item.title;
      selectedProjectId = item.projectId ?? '';
      importance = item.importance === null ? '' : String(item.importance);
      urgency = item.urgency === null ? '' : String(item.urgency);
      dueDate = item.dueDate ?? '';
      description = item.description ?? '';
      workLink = item.workLink ?? '';
      touched = false;
      loadedItemId = item.id;
      queueMicrotask(() => titleInput?.focus());
    }
  });

  function optionalText(value: string): string | null {
    return value.trim() === '' ? null : value;
  }

  function optionalScore(value: string): number | null {
    if (value === '') {
      return null;
    }
    return Number(value);
  }

  function handleSubmit(event: SubmitEvent): void {
    event.preventDefault();
    touched = true;
    if (!canSubmit || item === null) {
      return;
    }
    onSubmit({
      id: item.id,
      title: normalizedTitle,
      projectId: selectedProjectId === '' ? null : selectedProjectId,
      importance: optionalScore(importance),
      urgency: optionalScore(urgency),
      dueDate: optionalText(dueDate),
      description: optionalText(description),
      workLink: optionalText(workLink)
    });
  }

  function requestCancel(): void {
    if (!submitting && !statusBusy && !subtasksBusy && !attachmentsBusy) {
      onCancel();
    }
  }

  function requestStatus(action: WorkItemActionName): void {
    if (submitting || statusBusy || subtasksBusy || attachmentsBusy || loading || item === null) {
      return;
    }
    onStatusAction(action);
  }
</script>

<dialog
  bind:this={dialogElement}
  class="edit-dialog"
  aria-labelledby="edit-work-item-title"
  data-edit-work-item-dialog
  data-work-item-id={item?.id ?? ''}
  oncancel={(event) => {
    event.preventDefault();
    requestCancel();
  }}
  onclick={(event) => {
    if (event.target === dialogElement) {
      requestCancel();
    }
  }}
>
  <form class="dialog-form" onsubmit={handleSubmit}>
    <div class="dialog-body">
      <h2 id="edit-work-item-title" class="dialog-title">查看 / 编辑工作</h2>
      <p class="dialog-description">
        保存只更新这一项的字段，不改变状态。完成、放弃和恢复是单独的明确操作。
      </p>

      {#if loading}
        <p class="field-hint" role="status">正在读取这项工作…</p>
      {:else if item === null}
        <p class="field-hint">还没有读到这项工作。</p>
      {:else}
        <p class="status-line">
          <span class="status-label">当前状态</span>
          <span class="status-value" data-edit-lifecycle>{workItemStatusLabel(item.lifecycleStatus)}</span>
        </p>
        {#if showRestoreHint}
          <p class="field-hint" data-restore-hint>已恢复为待安排。重新安排后才参与自动排序。</p>
        {/if}

        <div class="status-actions" data-status-actions>
          {#if canFinishOrAbandon(item.lifecycleStatus)}
            <Button
              type="button"
              variant="secondary"
              disabled={submitting || statusBusy || subtasksBusy || attachmentsBusy || historyLoading}
              onclick={() => requestStatus('complete')}
              statusAction="complete"
            >
              确认完成
            </Button>
            <Button
              type="button"
              variant="danger"
              disabled={submitting || statusBusy || subtasksBusy || attachmentsBusy || historyLoading}
              onclick={() => requestStatus('abandon')}
              statusAction="abandon"
            >
              放弃这项工作
            </Button>
          {:else if item.lifecycleStatus === 'abandoned'}
            <Button
              type="button"
              variant="secondary"
              disabled={submitting || statusBusy || subtasksBusy || attachmentsBusy || historyLoading}
              onclick={() => requestStatus('restore')}
              statusAction="restore"
            >
              恢复为待安排
            </Button>
          {/if}
        </div>

        <section class="history" aria-label="状态历史">
          <h3 class="history-title">状态历史</h3>
          {#if historyLoading}
            <p class="field-hint" role="status">正在读取状态历史…</p>
          {:else if historyError}
            <div class="history-error" role="alert" data-history-error>
              <p>状态已保存，但状态历史读取失败。可点击「重读历史」重新读取。</p>
              <p class="history-error-code">
                错误码：{historyError.code}；{historyError.message}
              </p>
              <Button type="button" variant="secondary" onclick={onReloadHistory}>
                重读历史
              </Button>
            </div>
          {:else if history.length === 0}
            <p class="field-hint" data-history-empty>还没有状态变化。</p>
          {:else}
            <ol class="history-list" data-history-list>
              {#each history as row (row.id)}
                <li data-history-event={row.eventType}>
                  <span>{workItemEventLabel(row.eventType)}：{workItemStatusLabel(row.oldStatus)} → {workItemStatusLabel(row.newStatus)}</span>
                  <time datetime={row.occurredAt}>{formatBeijingTime(row.occurredAt)}</time>
                </li>
              {/each}
            </ol>
          {/if}
        </section>

        <SubtaskList
          {subtasks}
          loading={subtasksLoading}
          loaded={subtasksLoaded}
          busy={subtasksBusy || submitting || statusBusy || historyLoading}
          error={subtasksError?.message ?? null}
          onAdd={onAddSubtask}
          onToggle={onToggleSubtask}
          onDelete={onDeleteSubtask}
          onReload={onReloadSubtasks}
        />

        <AttachmentList
          {attachments}
          loading={attachmentsLoading}
          loaded={attachmentsLoaded}
          busy={attachmentsBusy || submitting || statusBusy}
          error={attachmentsError}
          onAdd={onAddAttachment}
          onRelink={onRelinkAttachment}
          onOpen={onOpenAttachment}
          onRemove={onRemoveAttachment}
          onReload={onReloadAttachments}
        />

        <section class="work-logs" aria-labelledby="work-log-history-title" data-work-log-section>
          <div class="work-logs-header">
            <h3 id="work-log-history-title" class="work-logs-title">工作进度记录</h3>
            {#if !workLogsLoading && workLogsLoaded}
              <span class="work-logs-count">共 {workLogs.length} 条</span>
            {/if}
          </div>

          {#if workLogsLoading}
            <p class="field-hint" role="status" data-work-log-loading>正在读取工作进度记录…</p>
          {:else if workLogsError}
            <div class="work-logs-error" role="alert" data-work-log-error>
              <p>工作进度记录读取失败。可点击「重读进度记录」重新读取。</p>
              <p class="work-logs-error-code">
                错误码：{workLogsError.code}；{workLogsError.message}
              </p>
              <Button type="button" size="sm" variant="secondary" onclick={onReloadWorkLogs}>
                重读进度记录
              </Button>
            </div>
          {:else if !workLogsLoaded}
            <div class="work-logs-retry">
              <Button type="button" size="sm" variant="secondary" onclick={onReloadWorkLogs}>
                重读进度记录
              </Button>
            </div>
          {:else if workLogs.length === 0}
            <p class="field-hint" data-work-log-empty>还没有进度记录。可在当前工作或待跟进中记录进度。</p>
          {:else}
            <ol class="work-log-list" data-work-log-list>
              {#each workLogs as log, index (log.id)}
                <li class="work-log-item" data-work-log-id={log.id} data-work-date={log.workDate}>
                  <div class="work-log-head">
                    <span class="work-log-index">第 {index + 1} 条 · {formatBusinessDate(log.workDate)}</span>
                    <time datetime={log.createdAt}>{formatBeijingTime(log.createdAt)}</time>
                  </div>
                  <p class="work-log-what">{log.whatDone}</p>
                  {#if log.currentProgress}
                    <p class="work-log-field"><span class="work-log-label">当前进度</span>{log.currentProgress}</p>
                  {/if}
                  {#if log.problem}
                    <p class="work-log-field"><span class="work-log-label">问题</span>{log.problem}</p>
                  {/if}
                  {#if log.solution}
                    <p class="work-log-field"><span class="work-log-label">解决方案</span>{log.solution}</p>
                  {/if}
                  {#if log.nextStep}
                    <p class="work-log-field"><span class="work-log-label">下一步</span>{log.nextStep}</p>
                  {/if}
                </li>
              {/each}
            </ol>
            <div class="work-logs-retry">
              <Button type="button" size="sm" variant="secondary" onclick={onReloadWorkLogs}>
                重读进度记录
              </Button>
            </div>
          {/if}
        </section>

        <label class="field" for="edit-work-item-title-input">
          <span class="field-label">工作标题</span>
          <input
            bind:this={titleInput}
            bind:value={title}
            id="edit-work-item-title-input"
            class="field-input"
            type="text"
            autocomplete="off"
            spellcheck="false"
            data-edit-field="title"
            disabled={submitting}
            aria-invalid={showEmptyHint}
            onblur={() => {
              touched = true;
            }}
          />
        </label>
        {#if showEmptyHint}
          <p class="field-hint field-hint--error" id="edit-work-item-title-hint">工作标题不能为空。</p>
        {/if}

        <label class="field" for="edit-work-item-project">
          <span class="field-label">所属项目</span>
          <select
            bind:value={selectedProjectId}
            id="edit-work-item-project"
            class="field-input"
            data-edit-field="project"
            disabled={submitting || projectsLoading}
          >
            <option value="">未归属项目</option>
            {#each projects as project (project.id)}
              <option value={project.id}>
                {project.name}{project.isArchived ? '（已归档，保留当前关联）' : ''}
              </option>
            {/each}
            {#if projectSelectionMissing}
              <option value={selectedProjectId}>原所属项目已不可用</option>
            {/if}
          </select>
        </label>
        {#if projectsLoading}
          <p class="field-hint">正在读取可选项目…</p>
        {:else if projectsError}
          <p class="field-hint field-hint--warning">{projectsError}</p>
        {:else if projectSelectionMissing}
          <p class="field-hint field-hint--error" data-edit-project-missing>
            原所属项目已不可用。请改选其他项目或改为未归属后再保存。
          </p>
        {/if}

        <div class="score-row">
          <label class="field" for="edit-work-item-importance">
            <span class="field-label">重要程度</span>
            <select
              bind:value={importance}
              id="edit-work-item-importance"
              class="field-input"
              data-edit-field="importance"
              disabled={submitting}
            >
              <option value="">未设置</option>
              {#each SCORE_OPTIONS as score (score)}
                <option value={score}>{score}</option>
              {/each}
            </select>
          </label>
          <label class="field" for="edit-work-item-urgency">
            <span class="field-label">紧急程度</span>
            <select
              bind:value={urgency}
              id="edit-work-item-urgency"
              class="field-input"
              data-edit-field="urgency"
              disabled={submitting}
            >
              <option value="">未设置</option>
              {#each SCORE_OPTIONS as score (score)}
                <option value={score}>{score}</option>
              {/each}
            </select>
          </label>
        </div>
        <p class="field-hint">已填写时为 1～5。留空表示未设置。</p>

        <label class="field" for="edit-work-item-due-date">
          <span class="field-label">截止日期</span>
          <input
            bind:value={dueDate}
            id="edit-work-item-due-date"
            class="field-input"
            type="date"
            data-edit-field="dueDate"
            disabled={submitting}
          />
        </label>

        <label class="field" for="edit-work-item-description">
          <span class="field-label">描述</span>
          <textarea
            bind:value={description}
            id="edit-work-item-description"
            class="field-input field-text"
            rows="4"
            data-edit-field="description"
            disabled={submitting}
          ></textarea>
        </label>

        <label class="field" for="edit-work-item-link">
          <span class="field-label">工作链接</span>
          <input
            bind:value={workLink}
            id="edit-work-item-link"
            class="field-input"
            type="text"
            autocomplete="off"
            spellcheck="false"
            placeholder="只保存链接文本，不打开页面"
            data-edit-field="workLink"
            disabled={submitting}
          />
        </label>
      {/if}

      {#if error}
        <div class="dialog-error" role="alert" data-edit-error>
          <p>{error.message}</p>
          <p class="dialog-error-code">错误码：{error.code}</p>
        </div>
      {/if}
    </div>

    <div class="dialog-actions">
      <Button variant="secondary" onclick={requestCancel} disabled={submitting}>关闭</Button>
      <Button type="submit" loading={submitting} disabled={!canSubmit}>保存</Button>
    </div>
  </form>
</dialog>

<style>
  .edit-dialog {
    width: min(92vw, 560px);
    max-height: 90vh;
    margin: auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xl);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-dialog);
    color: var(--color-text-primary);
  }

  .edit-dialog::backdrop {
    background-color: var(--color-backdrop);
  }

  .dialog-form {
    display: flex;
    flex-direction: column;
  }

  .dialog-body {
    padding: var(--space-6) var(--space-6) var(--space-2);
    overflow-y: auto;
  }

  .dialog-title {
    font-size: var(--font-size-section-title);
    font-weight: 700;
    letter-spacing: -0.01em;
  }

  .dialog-description {
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .status-line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .status-label {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .status-value {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--color-surface-muted);
    color: var(--color-text-primary);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: var(--space-4);
    min-width: 0;
  }

  .score-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field-label {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .field-input {
    width: 100%;
    min-height: 38px;
    padding: 8px 12px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-md);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font-size: var(--font-size-body);
  }

  .field-text {
    min-height: 96px;
    resize: vertical;
    font-family: inherit;
  }

  .field-input:focus {
    border-color: var(--color-accent);
    outline: var(--focus-ring);
    outline-offset: 1px;
  }

  .field-input[aria-invalid='true'] {
    border-color: var(--color-danger);
  }

  .field-hint {
    margin-top: 6px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .field-hint--error {
    color: var(--color-danger-text);
  }

  .field-hint--warning {
    color: var(--color-warning-text);
  }

  .dialog-error {
    margin-top: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
    overflow-wrap: anywhere;
  }

  .dialog-error-code {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
  }

  .status-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }

  .history {
    margin-top: var(--space-4);
  }

  .history-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .history-list {
    margin-top: var(--space-2);
    padding-left: 1.2em;
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
  }

  .history-list li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-2);
    margin-top: var(--space-1);
  }

  .history-list time {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .history-error {
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-warning-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-auxiliary);
  }

  .history-error-code {
    margin: var(--space-1) 0 var(--space-2);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .work-logs {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-divider);
  }

  .work-logs-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .work-logs-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .work-logs-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .work-log-list {
    margin: var(--space-2) 0 0;
    padding: 0;
    list-style: none;
  }

  .work-log-item {
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .work-log-item + .work-log-item {
    margin-top: var(--space-2);
  }

  .work-log-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .work-log-what {
    margin-top: var(--space-1);
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .work-log-field {
    margin-top: var(--space-1);
    color: var(--color-text-primary);
    font-size: var(--font-size-caption);
    line-height: 1.6;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .work-log-label {
    margin-right: var(--space-1);
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background-color: var(--color-surface);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .work-logs-error {
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-warning-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
  }

  .work-logs-error-code {
    margin: var(--space-1) 0 var(--space-2);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .work-logs-retry {
    margin-top: var(--space-2);
  }

  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-6) var(--space-5);
  }
</style>
