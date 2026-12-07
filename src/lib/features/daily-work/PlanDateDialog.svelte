<script lang="ts">
  import {
    addBusinessDays,
    businessDateDiff,
    formatBusinessDateWithWeekday,
    isBusinessDate
  } from '../../presentation/businessDate';
  import Button from '../../ui/components/Button.svelte';

  interface DialogFailure {
    readonly code: string;
    readonly message: string;
  }

  interface Props {
    open: boolean;
    /** 被安排的工作事项；对话框仅用于已存在的待安排事项。 */
    workItemId: string | null;
    workItemTitle: string;
    /** 今天（Asia/Shanghai 业务日期），作为默认日期与最早可安排日期。 */
    businessDate: string;
    submitting?: boolean;
    /** 命令失败：保留已选日期并显示稳定错误码。 */
    error?: DialogFailure | null;
    onSubmit: (workDate: string) => void;
    onCancel: () => void;
  }

  let {
    open,
    workItemId,
    workItemTitle,
    businessDate,
    submitting = false,
    error = null,
    onSubmit,
    onCancel
  }: Props = $props();

  let dialogElement = $state<HTMLDialogElement | null>(null);
  let dateInput = $state<HTMLInputElement | null>(null);
  let selectedDate = $state('');
  let touched = $state(false);

  const tomorrowDate = $derived(addBusinessDays(businessDate, 1));
  const dateDiff = $derived(
    isBusinessDate(selectedDate) ? businessDateDiff(selectedDate, businessDate) : null
  );
  const dateInvalid = $derived(
    touched && (dateDiff === null || (dateDiff !== null && dateDiff < 0))
  );
  const canSubmit = $derived(
    workItemId !== null &&
      !submitting &&
      isBusinessDate(selectedDate) &&
      dateDiff !== null &&
      dateDiff >= 0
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
      selectedDate = businessDate;
      touched = false;
      dialog.showModal();
      queueMicrotask(() => dateInput?.focus());
    }
  });

  function requestCancel(): void {
    if (!submitting) {
      onCancel();
    }
  }

  function handleSubmit(event: SubmitEvent): void {
    event.preventDefault();
    touched = true;
    if (!canSubmit) {
      return;
    }
    onSubmit(selectedDate);
  }
</script>

<dialog
  bind:this={dialogElement}
  class="plan-date-dialog"
  aria-labelledby="plan-date-title"
  aria-describedby="plan-date-description"
  data-dialog="plan-date"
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
      <h2 id="plan-date-title" class="dialog-title">安排日期</h2>
      <p id="plan-date-description" class="dialog-description">
        为「{workItemTitle}」选择执行日期。只能安排今天或以后；同一工作同一天重复安排会被拒绝。
      </p>

      <label class="field" for="plan-date-input">
        <span class="field-label">执行日期</span>
        <input
          bind:this={dateInput}
          bind:value={selectedDate}
          id="plan-date-input"
          class="field-input"
          type="date"
          min={businessDate}
          data-field="plan-date"
          disabled={submitting}
          aria-invalid={dateInvalid}
          onblur={() => {
            touched = true;
          }}
        />
      </label>

      <div class="quick-dates" role="group" aria-label="快捷日期">
        <button
          type="button"
          class="quick-date"
          data-plan-quick="today"
          aria-pressed={selectedDate === businessDate}
          disabled={submitting}
          onclick={() => {
            selectedDate = businessDate;
          }}
        >
          今天（{formatBusinessDateWithWeekday(businessDate)}）
        </button>
        <button
          type="button"
          class="quick-date"
          data-plan-quick="tomorrow"
          aria-pressed={selectedDate === tomorrowDate}
          disabled={submitting}
          onclick={() => {
            selectedDate = tomorrowDate;
          }}
        >
          明天（{formatBusinessDateWithWeekday(tomorrowDate)}）
        </button>
      </div>

      {#if dateInvalid}
        <p class="field-hint field-hint--error" role="alert">请选择今天或以后的合法日期。</p>
      {/if}

      {#if error}
        <div class="dialog-error" role="alert" data-plan-date-error>
          <p>{error.message}</p>
          <p class="dialog-error-code">错误码：{error.code}</p>
        </div>
      {/if}
    </div>

    <div class="dialog-actions">
      <Button variant="secondary" actionName="cancel-dialog" disabled={submitting} onclick={requestCancel}>
        取消
      </Button>
      <Button type="submit" actionName="submit-plan" loading={submitting} disabled={!canSubmit}>
        安排到这一天
      </Button>
    </div>
  </form>
</dialog>

<style>
  .plan-date-dialog {
    width: min(92vw, 460px);
    margin: auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xl);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-dialog);
    color: var(--color-text-primary);
  }

  .plan-date-dialog::backdrop {
    background-color: var(--color-backdrop);
  }

  .dialog-form {
    display: flex;
    flex-direction: column;
  }

  .dialog-body {
    padding: var(--space-6) var(--space-6) var(--space-2);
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
    overflow-wrap: anywhere;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: var(--space-5);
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

  .field-input:focus {
    border-color: var(--color-accent);
    outline: var(--focus-ring);
    outline-offset: 1px;
  }

  .field-input[aria-invalid='true'] {
    border-color: var(--color-danger);
  }

  .quick-dates {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }

  .quick-date {
    min-height: 32px;
    padding: 5px 12px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-pill);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font-size: var(--font-size-caption);
    cursor: pointer;
  }

  .quick-date:hover:not(:disabled) {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-surface-muted);
  }

  .quick-date[aria-pressed='true'] {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
    font-weight: 600;
  }

  .quick-date:disabled {
    cursor: not-allowed;
    opacity: 0.58;
  }

  .quick-date:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
  }

  .field-hint {
    margin-top: var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .field-hint--error {
    color: var(--color-danger-text);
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
