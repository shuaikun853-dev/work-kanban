<script lang="ts">
  import type { GlobalPriorityItemDto } from '../../contracts/dailyWork';
  import { workItemStatusLabel } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';

  interface Props {
    items: readonly GlobalPriorityItemDto[];
    /** 当前工作 ID：已在进行中的当前工作不再重复显示「开始」。 */
    currentWorkId?: string | null;
    busy?: boolean;
    onPin: (id: string) => void;
    onUnpin: (id: string) => void;
    onStart: (id: string) => void;
    /** 再次安排到其他日期（同一工作可安排到多个日期）。 */
    onPlanDate: (id: string) => void;
    onOpen: (id: string) => void;
    /** 拖动/键盘调整置顶顺序后的全部已置顶 ID（新顺序）。 */
    onReorderPinned: (ids: string[]) => void;
  }

  let {
    items,
    currentWorkId = null,
    busy = false,
    onPin,
    onUnpin,
    onStart,
    onPlanDate,
    onOpen,
    onReorderPinned
  }: Props = $props();

  let draggingId = $state<string | null>(null);
  let dragOverId = $state<string | null>(null);

  const pinnedIds = $derived(
    items
      .filter((item) => item.isPinned)
      .slice()
      .sort((left, right) => (left.pinnedRank ?? 0) - (right.pinnedRank ?? 0))
      .map((item) => item.id)
  );
  const canReorder = $derived(!busy && pinnedIds.length > 1);

  function pinnedIndex(itemId: string): number {
    return pinnedIds.indexOf(itemId);
  }

  function movePinned(itemId: string, offset: number): void {
    if (!canReorder) {
      return;
    }
    const index = pinnedIndex(itemId);
    const target = index + offset;
    if (index < 0 || target < 0 || target >= pinnedIds.length) {
      return;
    }
    const ids = [...pinnedIds];
    const [moved] = ids.splice(index, 1);
    if (moved === undefined) {
      return;
    }
    ids.splice(target, 0, moved);
    onReorderPinned(ids);
  }

  function handleRowKeydown(event: KeyboardEvent, item: GlobalPriorityItemDto): void {
    if (busy || !item.isPinned || !event.altKey) {
      return;
    }
    if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') {
      return;
    }
    event.preventDefault();
    movePinned(item.id, event.key === 'ArrowUp' ? -1 : 1);
  }

  function handleDragStart(event: DragEvent, item: GlobalPriorityItemDto): void {
    if (!canReorder || !item.isPinned) {
      event.preventDefault();
      return;
    }
    draggingId = item.id;
    dragOverId = null;
    if (event.dataTransfer !== null) {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', item.id);
    }
  }

  function handleDragOver(event: DragEvent, item: GlobalPriorityItemDto): void {
    if (!canReorder || !item.isPinned || draggingId === null || draggingId === item.id) {
      return;
    }
    event.preventDefault();
    if (event.dataTransfer !== null) {
      event.dataTransfer.dropEffect = 'move';
    }
    dragOverId = item.id;
  }

  function handleDragLeave(itemId: string): void {
    if (dragOverId === itemId) {
      dragOverId = null;
    }
  }

  function handleDrop(event: DragEvent, target: GlobalPriorityItemDto): void {
    event.preventDefault();
    const sourceId =
      draggingId ?? (event.dataTransfer === null ? null : event.dataTransfer.getData('text/plain'));
    clearDragState();
    if (!canReorder || !target.isPinned || sourceId === null || sourceId === target.id) {
      return;
    }
    const ids = [...pinnedIds];
    const fromIndex = ids.indexOf(sourceId);
    if (fromIndex < 0) {
      return;
    }
    ids.splice(fromIndex, 1);
    const targetIndex = ids.indexOf(target.id);
    if (targetIndex < 0) {
      return;
    }
    ids.splice(targetIndex, 0, sourceId);
    onReorderPinned(ids);
  }

  function clearDragState(): void {
    draggingId = null;
    dragOverId = null;
  }
</script>

{#if items.length === 0}
  <p class="priority-empty" role="status">
    当前没有未开始或进行中的工作。安排日期或开始处理一项工作后会出现在这里。
  </p>
{:else}
  <ul class="priority-list" aria-label="全局优先级列表" data-global-priority-list>
    {#each items as item (item.id)}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <li
        class="priority-row"
        class:priority-row--dragging={draggingId === item.id}
        class:priority-row--over={dragOverId === item.id}
        data-priority-item-id={item.id}
        data-work-item-id={item.id}
        data-pinned={item.isPinned ? 'true' : 'false'}
        draggable={canReorder && item.isPinned}
        ondragstart={(event) => handleDragStart(event, item)}
        ondragover={(event) => handleDragOver(event, item)}
        ondragleave={() => handleDragLeave(item.id)}
        ondrop={(event) => handleDrop(event, item)}
        ondragend={clearDragState}
        onkeydown={(event) => handleRowKeydown(event, item)}
      >
        <div class="priority-main">
          {#if item.isPinned}
            <span class="pinned-rank" title="置顶顺序" data-pinned-rank={item.pinnedRank ?? ''}>
              置顶 {item.pinnedRank}
            </span>
          {/if}
          <button
            type="button"
            class="priority-title"
            title={item.title}
            data-action="open-work-item"
            onclick={() => onOpen(item.id)}
          >
            {item.title}
          </button>
          <p class="priority-meta">
            <span>{item.projectName ?? '未归属项目'}</span>
            <span class="priority-score">评分 {item.priorityScore}</span>
            <span class="status-chip">{workItemStatusLabel(item.lifecycleStatus)}</span>
            {#if item.id === currentWorkId}
              <span class="status-chip status-chip--current">当前工作</span>
            {/if}
          </p>
        </div>

        <div class="priority-actions">
          {#if item.isPinned}
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              actionName="unpin"
              ariaLabel={`取消置顶：${item.title}`}
              onclick={() => onUnpin(item.id)}
            >
              取消置顶
            </Button>
            <button
              type="button"
              class="icon-button"
              data-action="move-up"
              aria-label={`置顶上移：${item.title}`}
              title="置顶上移"
              disabled={busy || pinnedIndex(item.id) <= 0}
              onclick={() => movePinned(item.id, -1)}
            >
              <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                <path
                  d="M8 12V4M8 4L4.5 7.5M8 4l3.5 3.5"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                ></path>
              </svg>
            </button>
            <button
              type="button"
              class="icon-button"
              data-action="move-down"
              aria-label={`置顶下移：${item.title}`}
              title="置顶下移"
              disabled={busy || pinnedIndex(item.id) < 0 || pinnedIndex(item.id) >= pinnedIds.length - 1}
              onclick={() => movePinned(item.id, 1)}
            >
              <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                <path
                  d="M8 4v8M8 12l-3.5-3.5M8 12l3.5-3.5"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                ></path>
              </svg>
            </button>
          {:else}
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              actionName="pin"
              ariaLabel={`置顶：${item.title}`}
              onclick={() => onPin(item.id)}
            >
              置顶
            </Button>
          {/if}
          {#if item.id !== currentWorkId}
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              actionName="start-work"
              ariaLabel={`开始处理：${item.title}`}
              onclick={() => onStart(item.id)}
            >
              开始
            </Button>
          {/if}
          <Button
            variant="secondary"
            size="sm"
            disabled={busy}
            actionName="plan-date"
            ariaLabel={`安排日期：${item.title}`}
            onclick={() => onPlanDate(item.id)}
          >
            安排日期
          </Button>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .priority-empty {
    padding: var(--space-5) var(--space-4);
    border: 1px dashed var(--color-border-strong);
    border-radius: var(--radius-lg);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .priority-list {
    margin: 0;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    list-style: none;
  }

  .priority-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    transition: background-color var(--duration-fast) ease;
  }

  .priority-row + .priority-row {
    border-top: 1px solid var(--color-divider-subtle);
  }

  .priority-row:hover {
    background-color: var(--color-surface-hover);
  }

  .priority-row--dragging {
    opacity: 0.5;
  }

  .priority-row--over {
    background-color: var(--color-accent-soft);
  }

  .priority-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    flex: 1 1 320px;
  }

  .pinned-rank {
    flex: none;
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .priority-title {
    max-width: 100%;
    padding: 0;
    overflow: hidden;
    border: 0;
    background-color: transparent;
    color: var(--color-text-primary);
    font-family: inherit;
    font-size: var(--font-size-body);
    font-weight: 600;
    line-height: 1.4;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .priority-title:hover {
    color: var(--color-accent-strong);
    text-decoration: underline;
  }

  .priority-title:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
    border-radius: var(--radius-sm);
  }

  .priority-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .priority-score {
    color: var(--color-text-secondary);
  }

  .status-chip {
    padding: 0 7px;
    border-radius: var(--radius-pill);
    background-color: var(--color-surface-muted);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .status-chip--current {
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
  }

  .priority-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
  }

  .icon-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }

  .icon-button:hover:not(:disabled) {
    border-color: var(--color-border-strong);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
  }

  .icon-button:disabled {
    cursor: not-allowed;
    opacity: 0.35;
  }

  .icon-button:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
  }
</style>
