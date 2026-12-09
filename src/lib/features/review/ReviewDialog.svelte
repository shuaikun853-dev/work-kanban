<script lang="ts">
  import { tick } from 'svelte';

  import { listProjects } from '../../bridge/projects';
  import type { ProjectDto } from '../../contracts/projects';
  import type {
    AddUnplannedReviewItemInput,
    BackfillResult,
    ReviewDto,
    ReviewItemDto,
    ReviewResult
  } from '../../contracts/review';
  import { formatBusinessDateWithWeekday } from '../../presentation/businessDate';
  import Button from '../../ui/components/Button.svelte';
  import type { ReviewFailure } from './review.svelte';

  interface Props {
    open: boolean;
    review: ReviewDto | null;
    submitting?: boolean;
    error?: ReviewFailure | null;
    onConfirm: (reviewItemId: string, result: ReviewResult) => void;
    onAddUnplanned: (input: AddUnplannedReviewItemInput) => Promise<boolean>;
    onComplete: () => void;
    onNoWork: () => void;
    onSkip: () => void;
    onClose: () => void;
  }

  let {
    open,
    review,
    submitting = false,
    error = null,
    onConfirm,
    onAddUnplanned,
    onComplete,
    onNoWork,
    onSkip,
    onClose
  }: Props = $props();

  const RESULT_LABELS: ReadonlyArray<{ readonly value: ReviewResult; readonly label: string }> = [
    { value: 'completed', label: '已完成' },
    { value: 'progressed', label: '有推进，未完成' },
    { value: 'not_executed', label: '没做' }
  ];

  let dialogElement = $state<HTMLDialogElement | null>(null);
  let listElement = $state<HTMLDivElement | null>(null);

  let backfillOpen = $state(false);
  let backfillTitle = $state('');
  let backfillProjectId = $state('');
  let backfillWhatDone = $state('');
  let backfillResult = $state<BackfillResult>('progressed');
  let backfillSubmitting = $state(false);
  let backfillError = $state<string | null>(null);

  let projects = $state<ProjectDto[]>([]);
  let projectsLoaded = $state(false);
  let projectsError = $state<string | null>(null);

  const activeProjects = $derived(projects.filter((project) => !project.isArchived));
  const hasProtectedResults = $derived(
    review !== null &&
      review.items.some(
        (item) =>
          item.source === 'unplanned' ||
          item.result === 'completed' ||
          item.result === 'progressed'
      )
  );
  const canComplete = $derived(
    review !== null &&
      review.confirmedCount === review.planItemCount &&
      (review.planItemCount > 0 ||
        review.items.some((item) => item.source === 'unplanned')) &&
      !submitting
  );
  const canBackfill = $derived(
    backfillTitle.trim().length > 0 &&
      backfillWhatDone.trim().length > 0 &&
      !submitting &&
      !backfillSubmitting
  );

  $effect(() => {
    const dialog = dialogElement;
    if (dialog === null) {
      return;
    }
    if (!open) {
      if (dialog.open) {
        dialog.close();
      }
      return;
    }
    if (!dialog.open) {
      dialog.showModal();
      backfillOpen = false;
      backfillError = null;
      void loadProjects();
      void focusFirstUnconfirmed();
    }
  });

  $effect(() => {
    // 逐项保存后自动滚动到下一个未确认项；review 变化时触发。
    if (open && review !== null) {
      void focusFirstUnconfirmed();
    }
  });

  async function loadProjects(): Promise<void> {
    if (projectsLoaded) {
      return;
    }
    try {
      projects = await listProjects();
      projectsError = null;
    } catch {
      projectsError = '项目列表读取失败；补录时可以不关联项目。';
      projects = [];
    } finally {
      projectsLoaded = true;
    }
  }

  async function focusFirstUnconfirmed(): Promise<void> {
    await tick();
    const first = listElement?.querySelector<HTMLElement>('[data-unconfirmed="true"]');
    first?.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }

  function requestClose(): void {
    if (!submitting && !backfillSubmitting) {
      onClose();
    }
  }

  function toggleBackfill(): void {
    if (submitting) {
      return;
    }
    backfillOpen = !backfillOpen;
    backfillError = null;
  }

  async function submitBackfill(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (review === null || !canBackfill) {
      return;
    }
    backfillSubmitting = true;
    backfillError = null;
    try {
      const ok = await onAddUnplanned({
        workDate: review.workDate,
        title: backfillTitle,
        projectId: backfillProjectId === '' ? null : backfillProjectId,
        whatDone: backfillWhatDone,
        result: backfillResult
      });
      if (ok) {
        backfillTitle = '';
        backfillProjectId = '';
        backfillWhatDone = '';
        backfillResult = 'progressed';
        backfillOpen = false;
      }
    } finally {
      backfillSubmitting = false;
    }
  }

  function resultClass(item: ReviewItemDto, value: ReviewResult): string {
    return item.result === value ? 'result-button result-button--selected' : 'result-button';
  }
</script>

<dialog
  bind:this={dialogElement}
  class="review-dialog"
  aria-labelledby="review-dialog-title"
  data-dialog="review"
  oncancel={(event) => {
    event.preventDefault();
    requestClose();
  }}
  onclick={(event) => {
    if (event.target === dialogElement) {
      requestClose();
    }
  }}
>
  <div class="dialog-body">
    <header class="dialog-header">
      <div>
        <h2 id="review-dialog-title">逐项复盘</h2>
        {#if review !== null}
          <p class="dialog-subtitle">
            {formatBusinessDateWithWeekday(review.workDate)} · 已确认 {review.confirmedCount} /
            {review.planItemCount} 项
          </p>
        {/if}
      </div>
      <button
        class="close-button"
        type="button"
        aria-label="关闭复盘"
        data-action="cancel-dialog"
        disabled={submitting || backfillSubmitting}
        onclick={requestClose}
      >
        ×
      </button>
    </header>

    {#if review !== null}
      <p class="save-hint">每项结果会立即保存；关闭后再次打开会从第一个未确认项继续。</p>

      <div class="review-items" bind:this={listElement}>
        {#each review.items as item (item.id)}
          <div
            class="review-item"
            data-review-item-id={item.id}
            data-unconfirmed={item.result === null ? 'true' : 'false'}
          >
            <div class="item-copy">
              <p class="item-title">{item.title}</p>
              <p class="item-meta">
                {item.projectName ?? '未归属项目'}
                {#if item.source === 'unplanned'} · 计划外补录{/if}
              </p>
            </div>
            <div class="result-actions" role="group" aria-label={`${item.title} 的执行结果`}>
              {#each RESULT_LABELS as option (option.value)}
                <button
                  type="button"
                  class={resultClass(item, option.value)}
                  data-result={option.value}
                  aria-pressed={item.result === option.value}
                  aria-disabled={item.result !== null}
                  title={item.result !== null ? '已确认结果只读' : undefined}
                  disabled={submitting || item.result !== null}
                  onclick={() => onConfirm(item.id, option.value)}
                >
                  {option.label}
                </button>
              {/each}
            </div>
          </div>
        {/each}
      </div>

      {#if review.planItemCount === 0 && review.items.length === 0}
        <p class="empty-hint">当天没有计划项。可以补录计划外工作，或确认“昨天没有工作”。</p>
      {/if}

      {#if hasProtectedResults}
        <p class="empty-hint" data-no-work-blocked>
          已有确认结果或计划外补录，不能把这一天改判为“昨天没有工作”。
        </p>
      {/if}

      {#if backfillOpen}
        <form class="backfill-form" data-backfill-form onsubmit={submitBackfill}>
          <h3>补录计划外工作</h3>
          <p class="backfill-hint">
            会创建工作事项，并把进度记录归属到 {review.workDate}；结果只可选已完成或有推进。
          </p>
          <label class="field">
            <span>工作标题</span>
            <input
              type="text"
              bind:value={backfillTitle}
              maxlength="200"
              placeholder="例如：临时处理客户样品"
              data-field="unplanned-title"
            />
          </label>
          <label class="field">
            <span>关联项目（可选）</span>
            <select bind:value={backfillProjectId} data-field="unplanned-project">
              <option value="">不关联项目</option>
              {#each activeProjects as project (project.id)}
                <option value={project.id}>{project.name}</option>
              {/each}
            </select>
          </label>
          <label class="field">
            <span>做了什么</span>
            <textarea
              bind:value={backfillWhatDone}
              rows="3"
              maxlength="2000"
              placeholder="简要说明实际做了什么"
              data-field="unplanned-what-done"
            ></textarea>
          </label>
          <label class="field">
            <span>结果</span>
            <select bind:value={backfillResult} data-field="unplanned-result">
              <option value="progressed">有推进，未完成</option>
              <option value="completed">已完成</option>
            </select>
          </label>
          {#if projectsError !== null}
            <p class="field-error">{projectsError}</p>
          {/if}
          {#if backfillError !== null}
            <p class="field-error" role="alert">{backfillError}</p>
          {/if}
          <div class="backfill-actions">
            <Button type="submit" actionName="submit-unplanned" disabled={!canBackfill} loading={backfillSubmitting}>
              添加补录
            </Button>
            <Button variant="secondary" onclick={toggleBackfill} disabled={backfillSubmitting}>
              取消补录
            </Button>
          </div>
        </form>
      {/if}

      {#if error !== null}
        <div class="dialog-error" role="alert">
          <span>{error.message}</span>
          <span class="error-code">错误码：{error.code}</span>
        </div>
      {/if}

      <footer class="dialog-footer">
        <div class="footer-secondary">
          <Button variant="secondary" size="sm" actionName="toggle-unplanned" disabled={submitting} onclick={toggleBackfill}>
            {backfillOpen ? '收起补录' : '补录计划外工作'}
          </Button>
          <Button variant="secondary" size="sm" actionName="no-work" disabled={submitting || hasProtectedResults} onclick={onNoWork}>
            昨天没有工作
          </Button>
          <Button variant="danger" size="sm" actionName="skip-review" disabled={submitting} onclick={onSkip}>
            整日跳过
          </Button>
        </div>
        <div class="footer-primary">
          <Button variant="secondary" onclick={requestClose} disabled={submitting || backfillSubmitting}>
            关闭
          </Button>
          <Button
            actionName="complete-review"
            disabled={!canComplete}
            loading={submitting}
            onclick={onComplete}
          >
            完成复盘
          </Button>
        </div>
      </footer>
    {:else}
      <p class="empty-hint">没有正在进行的复盘。</p>
      <div class="dialog-footer">
        <div class="footer-primary">
          <Button variant="secondary" onclick={requestClose}>关闭</Button>
        </div>
      </div>
    {/if}
  </div>
</dialog>

<style>
  .review-dialog {
    width: min(760px, calc(100vw - 48px));
    max-height: min(86vh, 760px);
    padding: 0;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-xl);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-dialog);
    color: var(--color-text-primary);
  }

  .review-dialog::backdrop {
    background-color: var(--color-backdrop);
  }

  .dialog-body {
    display: flex;
    flex-direction: column;
    max-height: min(86vh, 760px);
    padding: var(--space-5);
    gap: var(--space-3);
    overflow: auto;
  }

  .dialog-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
  }

  h2 {
    font-size: var(--font-size-section-title);
    font-weight: 700;
  }

  .dialog-subtitle {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .close-button {
    width: 32px;
    height: 32px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 20px;
    line-height: 1;
    cursor: pointer;
  }

  .close-button:hover:not(:disabled) {
    background-color: var(--color-surface-muted);
    color: var(--color-text-primary);
  }

  .save-hint,
  .empty-hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    line-height: 1.6;
  }

  .review-items {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-height: 120px;
    max-height: 42vh;
    overflow: auto;
    padding-right: 2px;
  }

  .review-item {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface);
  }

  .review-item[data-unconfirmed='true'] {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-accent-soft);
  }

  .item-copy {
    flex: 1 1 240px;
    min-width: 0;
  }

  .item-title {
    font-size: var(--font-size-body);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .item-meta {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .result-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .result-button {
    min-height: 32px;
    padding: 5px 10px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
    cursor: pointer;
  }

  .result-button:hover:not(:disabled) {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-surface-muted);
  }

  .result-button--selected {
    border-color: var(--color-accent);
    background-color: var(--color-accent);
    color: var(--color-text-inverse);
  }

  .result-button:disabled {
    cursor: not-allowed;
    opacity: 0.6;
  }

  .backfill-form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .backfill-form h3 {
    font-size: var(--font-size-item-title);
    font-weight: 600;
  }

  .backfill-hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    line-height: 1.5;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .field span {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .field input,
  .field select,
  .field textarea {
    width: 100%;
    padding: 7px 9px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--font-size-auxiliary);
  }

  .field textarea {
    resize: vertical;
  }

  .field-error {
    color: var(--color-danger-text);
    font-size: var(--font-size-caption);
  }

  .backfill-actions {
    display: flex;
    gap: var(--space-2);
  }

  .dialog-error {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
  }

  .error-code {
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
  }

  .dialog-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-divider);
  }

  .footer-secondary,
  .footer-primary {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  @media (max-width: 720px) {
    .review-dialog {
      width: calc(100vw - 24px);
    }
  }
</style>
