<script lang="ts">
  import type { DailyPlanItemDto } from '../../contracts/dailyWork';
  import { isActiveLifecycleStatus, isFinishedLifecycleStatus } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';

  interface Props {
    /** 业务日期 `YYYY-MM-DD`；作为 `data-plan-date` 稳定选择器。 */
    date: string;
    items: readonly DailyPlanItemDto[];
    /** 该日没有计划时的轻量占位文字。 */
    emptyText?: string;
    /** 写命令进行中：禁止拖动与重复提交。 */
    busy?: boolean;
    /** 是否允许调整该日顺序（鼠标拖动 / Alt+↑↓ / 上移下移按钮）。 */
    sortable?: boolean;
    /** 是否显示「开始」操作；已完成/已放弃或工作事项缺失时自动隐藏。 */
    showStart?: boolean;
    /** 查看/打开工作详情；未提供时标题为纯文本。 */
    onOpen?: (workItemId: string) => void;
    /** 设为当前工作（开始处理）。 */
    onStart?: (workItemId: string) => void;
    /**
     * 再次安排到其他日期（同一工作可以安排到多个日期）。
     * 仅在提供时显示「安排日期」；已完成/已放弃或事项缺失时自动隐藏。
     */
    onPlanDate?: (workItemId: string) => void;
    /** 拖动/键盘排序后的新每日顺序（稳定计划项 ID 数组）。 */
    onReorder?: (itemIds: string[]) => void;
    /**
     * 不在列表中展示、但仍属于该日计划的工作事项（例如当前工作已在页面上方单独展示）。
     * 排序命令要求传入该日**全部可见计划项**，因此排序时会保留它的相对位置并一起提交。
     */
    hiddenWorkItemId?: string | null;
  }

  let {
    date,
    items,
    emptyText = '暂无计划',
    busy = false,
    sortable = true,
    showStart = true,
    onOpen,
    onStart,
    onPlanDate,
    onReorder,
    hiddenWorkItemId = null
  }: Props = $props();

  let draggingId = $state<string | null>(null);
  let dragOverId = $state<string | null>(null);

  /** 实际渲染的行（当前工作不在待完成列表重复出现）。 */
  const visibleItems = $derived(
    hiddenWorkItemId === null
      ? items
      : items.filter((item) => item.workItemId !== hiddenWorkItemId)
  );
  const canReorder = $derived(
    sortable && onReorder !== undefined && !busy && visibleItems.length > 1
  );

  function canStart(item: DailyPlanItemDto): boolean {
    return (
      showStart &&
      onStart !== undefined &&
      item.workItemId !== null &&
      isActiveLifecycleStatus(item.lifecycleStatus)
    );
  }

  /** 已完成/已放弃或工作事项缺失的计划行不显示「安排日期」。 */
  function canPlanDate(item: DailyPlanItemDto): boolean {
    return (
      onPlanDate !== undefined &&
      item.workItemId !== null &&
      !isFinishedLifecycleStatus(item.lifecycleStatus)
    );
  }

  function requestPlanDate(item: DailyPlanItemDto): void {
    if (item.workItemId === null || onPlanDate === undefined) {
      return;
    }
    onPlanDate(item.workItemId);
  }

  function requestOpen(item: DailyPlanItemDto): void {
    if (item.workItemId === null || onOpen === undefined) {
      return;
    }
    onOpen(item.workItemId);
  }

  function requestStart(item: DailyPlanItemDto): void {
    if (item.workItemId === null || onStart === undefined) {
      return;
    }
    onStart(item.workItemId);
  }

  /** 按稳定计划项 ID 移动一项，返回新顺序；越界或未变化时返回 `null`。 */
  function movedIds(fromIndex: number, toIndex: number): string[] | null {
    if (toIndex < 0 || toIndex >= visibleItems.length || fromIndex === toIndex) {
      return null;
    }
    const ids = visibleItems.map((item) => item.id);
    const [moved] = ids.splice(fromIndex, 1);
    if (moved === undefined) {
      return null;
    }
    ids.splice(toIndex, 0, moved);
    return ids;
  }

  /**
   * 把可见行的新顺序合并回该日完整计划顺序：隐藏项（当前工作）保留原相对位置。
   * 后端要求 `itemIds` 恰好是该日全部可见计划项，缺一个都会被拒绝。
   */
  function fullOrder(nextVisibleIds: string[]): string[] {
    if (nextVisibleIds.length === items.length) {
      return nextVisibleIds;
    }
    const visibleIdSet = new Set(visibleItems.map((item) => item.id));
    let cursor = 0;
    return items.map((item) => {
      if (!visibleIdSet.has(item.id)) {
        return item.id;
      }
      const nextId = nextVisibleIds[cursor];
      cursor += 1;
      return nextId ?? item.id;
    });
  }

  function moveBy(index: number, offset: number): void {
    if (!canReorder) {
      return;
    }
    const ids = movedIds(index, index + offset);
    if (ids !== null) {
      onReorder?.(fullOrder(ids));
    }
  }

  function handleRowKeydown(event: KeyboardEvent, index: number): void {
    if (!canReorder || !event.altKey) {
      return;
    }
    if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') {
      return;
    }
    event.preventDefault();
    moveBy(index, event.key === 'ArrowUp' ? -1 : 1);
  }

  function handleDragStart(event: DragEvent, itemId: string): void {
    if (!canReorder) {
      event.preventDefault();
      return;
    }
    draggingId = itemId;
    dragOverId = null;
    if (event.dataTransfer !== null) {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', itemId);
    }
  }

  function handleDragOver(event: DragEvent, itemId: string): void {
    if (!canReorder || draggingId === null || draggingId === itemId) {
      return;
    }
    event.preventDefault();
    if (event.dataTransfer !== null) {
      event.dataTransfer.dropEffect = 'move';
    }
    dragOverId = itemId;
  }

  function handleDragLeave(itemId: string): void {
    if (dragOverId === itemId) {
      dragOverId = null;
    }
  }

  function handleDrop(event: DragEvent, targetId: string): void {
    event.preventDefault();
    const sourceId =
      draggingId ?? (event.dataTransfer === null ? null : event.dataTransfer.getData('text/plain'));
    clearDragState();
    if (!canReorder || sourceId === null || sourceId === targetId) {
      return;
    }
    const ids = visibleItems.map((item) => item.id);
    const fromIndex = ids.indexOf(sourceId);
    if (fromIndex < 0) {
      return;
    }
    ids.splice(fromIndex, 1);
    const targetIndex = ids.indexOf(targetId);
    if (targetIndex < 0) {
      return;
    }
    ids.splice(targetIndex, 0, sourceId);
    onReorder?.(fullOrder(ids));
  }

  function clearDragState(): void {
    draggingId = null;
    dragOverId = null;
  }
</script>

<section class="plan-day" data-plan-date={date} aria-label={`${date} 的计划`} aria-busy={busy}>
  {#if visibleItems.length === 0}
    <p class="plan-empty">{emptyText}</p>
  {:else}
    <ul class="plan-list">
      {#each visibleItems as item, index (item.id)}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <li
          class="plan-row"
          class:plan-row--dragging={draggingId === item.id}
          class:plan-row--over={dragOverId === item.id}
          data-plan-item-id={item.id}
          data-work-item-id={item.workItemId ?? ''}
          draggable={canReorder}
          ondragstart={(event) => handleDragStart(event, item.id)}
          ondragover={(event) => handleDragOver(event, item.id)}
          ondragleave={() => handleDragLeave(item.id)}
          ondrop={(event) => handleDrop(event, item.id)}
          ondragend={clearDragState}
          onkeydown={(event) => handleRowKeydown(event, index)}
        >
          <div class="plan-row-main">
            {#if canReorder}
              <span class="drag-handle" aria-hidden="true" title="拖动调整顺序">
                <svg viewBox="0 0 12 18" width="12" height="18" focusable="false">
                  {#each [3, 7, 11] as y (y)}
                    <circle cx="4" cy={y} r="1.4" fill="currentColor"></circle>
                    <circle cx="9" cy={y} r="1.4" fill="currentColor"></circle>
                  {/each}
                </svg>
              </span>
            {/if}
            <div class="plan-row-text">
              {#if onOpen !== undefined && item.workItemId !== null}
                <button
                  type="button"
                  class="plan-title plan-title--button"
                  title={item.title}
                  data-action="open-work-item"
                  onclick={() => requestOpen(item)}
                >
                  {item.title}
                </button>
              {:else}
                <p class="plan-title" title={item.title}>{item.title}</p>
              {/if}
              <p class="plan-meta">
                <span>{item.projectName ?? '未归属项目'}</span>
                {#if item.workItemId === null}
                  <span class="plan-chip plan-chip--muted">工作已删除</span>
                {:else if item.isPinned}
                  <span class="plan-chip">置顶</span>
                {/if}
                {#if item.lifecycleStatus === 'in_progress'}
                  <span class="plan-chip">进行中</span>
                {:else if item.lifecycleStatus === 'completed'}
                  <span class="plan-chip plan-chip--done">已完成</span>
                {:else if item.lifecycleStatus === 'abandoned'}
                  <span class="plan-chip plan-chip--muted">已放弃</span>
                {/if}
              </p>
            </div>
          </div>

          <div class="plan-actions">
            {#if canStart(item)}
              <Button
                variant="secondary"
                size="sm"
                disabled={busy}
                actionName="start-work"
                ariaLabel={`开始处理：${item.title}`}
                onclick={() => requestStart(item)}
              >
                开始
              </Button>
            {/if}
            {#if canPlanDate(item)}
              <Button
                variant="secondary"
                size="sm"
                disabled={busy}
                actionName="plan-date"
                ariaLabel={`安排日期：${item.title}`}
                onclick={() => requestPlanDate(item)}
              >
                安排日期
              </Button>
            {/if}
            {#if canReorder}
              <button
                type="button"
                class="icon-button"
                data-action="move-up"
                aria-label={`上移：${item.title}`}
                title="上移"
                disabled={busy || index === 0}
                onclick={() => moveBy(index, -1)}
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
                aria-label={`下移：${item.title}`}
                title="下移"
                disabled={busy || index === items.length - 1}
                onclick={() => moveBy(index, 1)}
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
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .plan-day {
    min-width: 0;
  }

  .plan-empty {
    padding: var(--space-3) var(--space-4);
    border: 1px dashed var(--color-border-strong);
    border-radius: var(--radius-md);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .plan-list {
    margin: 0;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    list-style: none;
  }

  .plan-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    transition: background-color var(--duration-fast) ease;
  }

  .plan-row + .plan-row {
    border-top: 1px solid var(--color-divider-subtle);
  }

  .plan-row:hover {
    background-color: var(--color-surface-hover);
  }

  .plan-row--dragging {
    opacity: 0.5;
  }

  .plan-row--over {
    background-color: var(--color-accent-soft);
  }

  .plan-row-main {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    flex: 1 1 320px;
  }

  .drag-handle {
    display: inline-flex;
    flex: none;
    align-items: center;
    color: var(--color-text-secondary);
    cursor: grab;
    opacity: 0.65;
  }

  .plan-row-text {
    min-width: 0;
  }

  .plan-title {
    display: block;
    max-width: 100%;
    overflow: hidden;
    color: var(--color-text-primary);
    font-size: var(--font-size-body);
    font-weight: 600;
    line-height: 1.4;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    overflow-wrap: anywhere;
  }

  .plan-title--button {
    padding: 0;
    border: 0;
    background-color: transparent;
    font-size: var(--font-size-body);
    font-family: inherit;
    cursor: pointer;
  }

  .plan-title--button:hover {
    color: var(--color-accent-strong);
    text-decoration: underline;
  }

  .plan-title--button:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
    border-radius: var(--radius-sm);
  }

  .plan-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .plan-chip {
    padding: 0 7px;
    border-radius: var(--radius-pill);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .plan-chip--muted {
    background-color: var(--color-surface-muted);
    color: var(--color-text-secondary);
  }

  .plan-chip--done {
    background-color: var(--color-success-bg);
    color: var(--color-success-text);
  }

  .plan-actions {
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
