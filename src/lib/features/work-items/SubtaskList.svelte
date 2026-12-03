<script lang="ts">
  import { normalizeWorkItemTitle } from '../../contracts/workItemTitle';
  import type { SubtaskDto } from '../../contracts/workItems';
  import Button from '../../ui/components/Button.svelte';

  interface Props {
    subtasks: readonly SubtaskDto[];
    loading?: boolean;
    /** 子任务清单已成功从数据库读回；未读回时禁止新增，避免把空数组误当成“没有子任务”。 */
    loaded?: boolean;
    /** 勾选、删除或新增进行中；所有行操作都要停住，避免交叉修改。 */
    busy?: boolean;
    /** 读取或操作失败。列表仍展示已成功读取的内容。 */
    error?: string | null;
    /** 新增成功返回 true，输入框才清空；失败时保留用户输入以便重试。 */
    onAdd: (title: string) => Promise<boolean>;
    onToggle: (id: string, completed: boolean) => void;
    onDelete: (id: string) => void;
    onReload: () => void;
  }

  let {
    subtasks,
    loading = false,
    loaded = true,
    busy = false,
    error = null,
    onAdd,
    onToggle,
    onDelete,
    onReload
  }: Props = $props();

  let draft = $state('');
  let adding = $state(false);

  const normalizedDraft = $derived(normalizeWorkItemTitle(draft));
  const completedCount = $derived(subtasks.filter((row) => row.isCompleted).length);
  const canAdd = $derived(
    loaded && !loading && !busy && !adding && normalizedDraft.length > 0
  );

  async function submitAdd(): Promise<void> {
    if (!canAdd) {
      return;
    }
    adding = true;
    try {
      if (await onAdd(normalizedDraft)) {
        draft = '';
      }
    } finally {
      adding = false;
    }
  }

  function handleDraftKeydown(event: KeyboardEvent): void {
    // 中文输入法组字期间的回车属于选词，不触发添加，也不阻止输入法默认行为。
    if (event.key !== 'Enter' || event.isComposing) {
      return;
    }
    // 对话框本身是保存表单；子任务输入框的回车不能提交工作事项编辑。
    event.preventDefault();
    void submitAdd();
  }
</script>

<section class="subtasks" aria-labelledby="subtask-title" data-subtask-section>
  <div class="subtasks-header">
    <h3 id="subtask-title" class="subtasks-title">子任务</h3>
    {#if !loading && loaded}
      <span class="subtasks-summary" data-subtask-summary>
        已完成 {completedCount} / {subtasks.length}
      </span>
    {/if}
  </div>

  {#if loading}
    <p class="field-hint" role="status" data-subtask-loading>正在读取子任务…</p>
  {:else if !loaded}
    {#if error}
      <p class="subtasks-error" role="alert" data-subtask-error>{error}</p>
    {/if}
    <div class="subtasks-retry">
      <Button type="button" size="sm" variant="secondary" onclick={onReload}>
        重读子任务
      </Button>
    </div>
  {:else}
    {#if error}
      <p class="subtasks-error" role="alert" data-subtask-error>{error}</p>
    {/if}
    {#if subtasks.length === 0}
      <p class="field-hint" data-subtask-empty>还没有子任务。</p>
    {:else}
      <ul class="subtask-list" data-subtask-list>
        {#each subtasks as subtask (subtask.id)}
          <li
            class="subtask-row"
            data-subtask-id={subtask.id}
            data-subtask-completed={subtask.isCompleted}
          >
            <label class="subtask-check">
              <input
                type="checkbox"
                checked={subtask.isCompleted}
                disabled={busy || adding}
                onchange={(event) => {
                  if (event.currentTarget.checked !== subtask.isCompleted) {
                    onToggle(subtask.id, event.currentTarget.checked);
                  }
                }}
              />
              <span class="subtask-title" class:subtask-title--done={subtask.isCompleted}>
                {subtask.title}
              </span>
            </label>
            <button
              type="button"
              class="subtask-delete"
              disabled={busy || adding}
              aria-label={`删除子任务：${subtask.title}`}
              data-subtask-delete
              onclick={() => onDelete(subtask.id)}
            >
              删除
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <div class="subtask-add">
      <input
        bind:value={draft}
        class="subtask-input"
        type="text"
        autocomplete="off"
        spellcheck="false"
        placeholder="添加子任务"
        aria-label="新子任务标题"
        data-subtask-input
        disabled={loading || busy}
        onkeydown={handleDraftKeydown}
      />
      <Button
        type="button"
        size="sm"
        variant="secondary"
        disabled={!canAdd}
        loading={adding}
        onclick={() => void submitAdd()}
      >
        添加
      </Button>
    </div>
    <p class="field-hint">全部勾选不会自动完成主工作。</p>
  {/if}
</section>

<style>
  .subtasks {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-divider);
  }

  .subtasks-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .subtasks-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .subtasks-summary {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .subtasks-error {
    margin-top: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .subtask-list {
    margin-top: var(--space-2);
    list-style: none;
  }

  .subtasks-retry {
    margin-top: var(--space-2);
  }

  .subtask-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-height: 34px;
    border-bottom: 1px solid var(--color-divider);
  }

  .subtask-row:last-child {
    border-bottom: 0;
  }

  .subtask-check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    cursor: pointer;
  }

  .subtask-check input {
    width: 16px;
    height: 16px;
    accent-color: var(--color-accent);
  }

  .subtask-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-body);
    overflow-wrap: anywhere;
  }

  .subtask-title--done {
    color: var(--color-text-secondary);
    text-decoration: line-through;
  }

  .subtask-delete {
    flex: none;
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-danger-text);
    font-size: var(--font-size-caption);
    cursor: pointer;
  }

  .subtask-delete:hover:not(:disabled) {
    background-color: var(--color-danger-bg);
  }

  .subtask-delete:disabled {
    cursor: not-allowed;
    opacity: 0.58;
  }

  .subtask-delete:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
  }

  .subtask-add {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }

  .subtask-input {
    flex: 1;
    min-width: 0;
    min-height: 38px;
    padding: 8px 12px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-md);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
  }

  .subtask-input:focus {
    border-color: var(--color-accent);
    outline: var(--focus-ring);
    outline-offset: 1px;
  }

  .field-hint {
    margin-top: 6px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }
</style>
