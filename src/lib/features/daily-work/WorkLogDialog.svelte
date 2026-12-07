<script lang="ts">
  import { normalizeWorkItemTitle } from '../../contracts/workItemTitle';
  import type { AppendWorkLogInput } from '../../contracts/dailyWork';
  import Button from '../../ui/components/Button.svelte';

  interface DialogFailure {
    readonly code: string;
    readonly message: string;
  }

  interface Props {
    open: boolean;
    workItemId: string | null;
    workItemTitle: string;
    submitting?: boolean;
    /** 命令失败：保留已填写的全部内容并显示稳定错误码。 */
    error?: DialogFailure | null;
    onSubmit: (input: AppendWorkLogInput) => void;
    onCancel: () => void;
  }

  let {
    open,
    workItemId,
    workItemTitle,
    submitting = false,
    error = null,
    onSubmit,
    onCancel
  }: Props = $props();

  let dialogElement = $state<HTMLDialogElement | null>(null);
  let whatDoneInput = $state<HTMLTextAreaElement | null>(null);
  let whatDone = $state('');
  let currentProgress = $state('');
  let problem = $state('');
  let solution = $state('');
  let nextStep = $state('');
  let touched = $state(false);

  const normalizedWhatDone = $derived(normalizeWorkItemTitle(whatDone));
  const canSubmit = $derived(
    workItemId !== null && !submitting && normalizedWhatDone.length > 0
  );
  const showEmptyHint = $derived(touched && normalizedWhatDone.length === 0 && !submitting);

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
      whatDone = '';
      currentProgress = '';
      problem = '';
      solution = '';
      nextStep = '';
      touched = false;
      dialog.showModal();
      queueMicrotask(() => whatDoneInput?.focus());
    }
  });

  function optionalText(value: string): string | null {
    const normalized = normalizeWorkItemTitle(value);
    return normalized.length === 0 ? null : normalized;
  }

  function requestCancel(): void {
    if (!submitting) {
      onCancel();
    }
  }

  function handleSubmit(event: SubmitEvent): void {
    event.preventDefault();
    touched = true;
    if (!canSubmit || workItemId === null) {
      return;
    }
    onSubmit({
      workItemId,
      whatDone: normalizedWhatDone,
      currentProgress: optionalText(currentProgress),
      problem: optionalText(problem),
      solution: optionalText(solution),
      nextStep: optionalText(nextStep)
    });
  }
</script>

<dialog
  bind:this={dialogElement}
  class="work-log-dialog"
  aria-labelledby="work-log-title"
  aria-describedby="work-log-description"
  data-dialog="work-log"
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
      <h2 id="work-log-title" class="dialog-title">记录工作进度</h2>
      <p id="work-log-description" class="dialog-description">
        为「{workItemTitle}」追加一条进度记录。记录只追加、不覆盖，且不会改变工作事项的状态。
      </p>

      <label class="field" for="work-log-what-done">
        <span class="field-label">做了什么 <span class="field-required">必填</span></span>
        <textarea
          bind:this={whatDoneInput}
          bind:value={whatDone}
          id="work-log-what-done"
          class="field-input field-text"
          rows="3"
          data-field="what-done"
          disabled={submitting}
          aria-invalid={showEmptyHint}
          placeholder="例如：核对了三月份商品数据差异"
          onblur={() => {
            touched = true;
          }}
        ></textarea>
      </label>
      {#if showEmptyHint}
        <p class="field-hint field-hint--error" role="alert">「做了什么」不能为空。</p>
      {/if}

      <label class="field" for="work-log-current-progress">
        <span class="field-label">当前进度</span>
        <textarea
          bind:value={currentProgress}
          id="work-log-current-progress"
          class="field-input field-text"
          rows="2"
          data-field="current-progress"
          disabled={submitting}
        ></textarea>
      </label>

      <label class="field" for="work-log-problem">
        <span class="field-label">遇到的问题</span>
        <textarea
          bind:value={problem}
          id="work-log-problem"
          class="field-input field-text"
          rows="2"
          data-field="problem"
          disabled={submitting}
        ></textarea>
      </label>

      <label class="field" for="work-log-solution">
        <span class="field-label">解决方案</span>
        <textarea
          bind:value={solution}
          id="work-log-solution"
          class="field-input field-text"
          rows="2"
          data-field="solution"
          disabled={submitting}
        ></textarea>
      </label>

      <label class="field" for="work-log-next-step">
        <span class="field-label">下一步</span>
        <textarea
          bind:value={nextStep}
          id="work-log-next-step"
          class="field-input field-text"
          rows="2"
          data-field="next-step"
          disabled={submitting}
        ></textarea>
      </label>

      {#if error}
        <div class="dialog-error" role="alert" data-work-log-error>
          <p>{error.message}</p>
          <p class="dialog-error-code">错误码：{error.code}</p>
        </div>
      {/if}
    </div>

    <div class="dialog-actions">
      <Button variant="secondary" actionName="cancel-dialog" disabled={submitting} onclick={requestCancel}>
        取消
      </Button>
      <Button type="submit" actionName="submit-work-log" loading={submitting} disabled={!canSubmit}>
        保存记录
      </Button>
    </div>
  </form>
</dialog>

<style>
  .work-log-dialog {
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

  .work-log-dialog::backdrop {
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
    line-height: 1.6;
    overflow-wrap: anywhere;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: var(--space-4);
  }

  .field-label {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .field-required {
    margin-left: var(--space-1);
    color: var(--color-danger-text);
    font-size: var(--font-size-caption);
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
    min-height: 62px;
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
