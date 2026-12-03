<script lang="ts">
  import type { DailyPlanItemDto } from '../../contracts/dailyWork';
  import { isActiveLifecycleStatus, workItemStatusLabel } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';

  interface DialogFailure {
    readonly code: string;
    readonly message: string;
  }

  interface Props {
    open: boolean;
    /** 今日计划项（含当前工作也可传入；组件会排除当前工作与不可开始项）。 */
    items: readonly DailyPlanItemDto[];
    /** 当前工作 ID；无需再切换到它自己。 */
    currentWorkId: string | null;
    submitting?: boolean;
    /** 命令失败：保留列表并显示稳定错误码。 */
    error?: DialogFailure | null;
    onSelect: (workItemId: string) => void;
    onCancel: () => void;
  }

  let {
    open,
    items,
    currentWorkId,
    submitting = false,
    error = null,
    onSelect,
    onCancel
  }: Props = $props();

  let dialogElement = $state<HTMLDialogElement | null>(null);

  const switchableItems = $derived(
    items.filter(
      (item) =>
        item.workItemId !== null &&
        item.workItemId !== currentWorkId &&
        isActiveLifecycleStatus(item.lifecycleStatus)
    )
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
      queueMicrotask(() => {
        dialog.querySelector<HTMLButtonElement>('.switch-option')?.focus();
      });
    }
  });

  function requestCancel(): void {
    if (!submitting) {
      onCancel();
    }
  }

  function requestSelect(workItemId: string): void {
    if (submitting) {
      return;
    }
    onSelect(workItemId);
  }
</script>

<dialog
  bind:this={dialogElement}
  class="switch-work-dialog"
  aria-labelledby="switch-work-title"
  aria-describedby="switch-work-description"
  data-dialog="switch-work"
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
  <div class="dialog-body">
    <h2 id="switch-work-title" class="dialog-title">切换当前工作</h2>
    <p id="switch-work-description" class="dialog-description">
      选择今天待完成的一项工作作为当前工作。原当前工作保持进行中，不会被自动完成。
    </p>

    {#if switchableItems.length === 0}
      <p class="empty-hint" role="status" data-switch-work-empty>
        今天没有其他待完成的工作可以切换。可以先去「待安排」安排今天的工作。
      </p>
    {:else}
      <ul class="switch-options" data-switch-work-options>
        {#each switchableItems as item (item.id)}
          <li>
            <button
              type="button"
              class="switch-option"
              data-switch-work-item-id={item.workItemId}
              disabled={submitting}
              onclick={() => {
                if (item.workItemId !== null) {
                  requestSelect(item.workItemId);
                }
              }}
            >
              <span class="switch-option__title" title={item.title}>{item.title}</span>
              <span class="switch-option__meta">
                {item.projectName ?? '未归属项目'}
                <span class="status-chip">{workItemStatusLabel(item.lifecycleStatus ?? '')}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if error}
      <div class="dialog-error" role="alert" data-switch-work-error>
        <p>{error.message}</p>
        <p class="dialog-error-code">错误码：{error.code}</p>
      </div>
    {/if}
  </div>

  <div class="dialog-actions">
    <Button variant="secondary" actionName="cancel-dialog" disabled={submitting} onclick={requestCancel}>
      取消
    </Button>
  </div>
</dialog>

<style>
  .switch-work-dialog {
    width: min(92vw, 520px);
    max-height: 90vh;
    margin: auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xl);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-dialog);
    color: var(--color-text-primary);
  }

  .switch-work-dialog::backdrop {
    background-color: var(--color-backdrop);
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
    line-height: 1.6;
  }

  .empty-hint {
    margin-top: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border: 1px dashed var(--color-border-strong);
    border-radius: var(--radius-md);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .switch-options {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: var(--space-4) 0 0;
    padding: 0;
    list-style: none;
  }

  .switch-option {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-md);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    text-align: left;
    cursor: pointer;
  }

  .switch-option:hover:not(:disabled) {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-accent-soft);
  }

  .switch-option:disabled {
    cursor: not-allowed;
    opacity: 0.58;
  }

  .switch-option:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
  }

  .switch-option__title {
    overflow: hidden;
    font-size: var(--font-size-body);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .switch-option__meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .status-chip {
    padding: 0 7px;
    border-radius: var(--radius-pill);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
    font-size: var(--font-size-caption);
    font-weight: 600;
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

  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-6) var(--space-5);
  }
</style>
