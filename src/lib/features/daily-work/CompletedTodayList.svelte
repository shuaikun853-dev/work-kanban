<script lang="ts">
  import type { CompletedTodayItemDto } from '../../contracts/dailyWork';
  import { formatBeijingTime } from '../../presentation/healthFormat';

  interface Props {
    items: readonly CompletedTodayItemDto[];
    /** 区域标题；默认“今天已完成”。 */
    title?: string;
    /** 没有完成项时的轻量提示。 */
    emptyText?: string;
    /** 点击事项标题打开详情；未提供时标题为纯文本。 */
    onOpen?: (workItemId: string) => void;
  }

  let {
    items,
    title = '今天已完成',
    emptyText = '今天还没有明确完成的工作。',
    onOpen
  }: Props = $props();
</script>

<section class="completed-today" aria-labelledby="completed-today-heading" data-completed-today>
  <div class="completed-header">
    <h2 id="completed-today-heading" class="completed-title">{title}</h2>
    <span class="completed-count">共 {items.length} 项</span>
  </div>

  {#if items.length === 0}
    <p class="completed-empty">{emptyText}</p>
  {:else}
    <ul class="completed-list" aria-label={title} data-completed-today-list>
      {#each items as item (item.id)}
        <li class="completed-row" data-completed-today-item-id={item.id}>
          <svg class="completed-check" viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" focusable="false">
            <circle cx="8" cy="8" r="7" fill="var(--color-success-bg)"></circle>
            <path
              d="M4.6 8.2l2.2 2.2 4.6-4.8"
              fill="none"
              stroke="var(--color-success)"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            ></path>
          </svg>
          <div class="completed-main">
            {#if onOpen}
              <button
                type="button"
                class="completed-name completed-name--button"
                title={item.title}
                data-action="open-work-item"
                onclick={() => onOpen(item.id)}
              >
                {item.title}
              </button>
            {:else}
              <span class="completed-name" title={item.title}>{item.title}</span>
            {/if}
            <span class="completed-meta">
              <span>{item.projectName ?? '未归属项目'}</span>
              <span>完成于 {formatBeijingTime(item.completedAt)}</span>
            </span>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .completed-today {
    min-width: 0;
  }

  .completed-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
  }

  .completed-title {
    color: var(--color-text-secondary);
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .completed-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .completed-empty {
    padding: var(--space-3) var(--space-4);
    border: 1px dashed var(--color-border-strong);
    border-radius: var(--radius-md);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .completed-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .completed-row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .completed-row:last-child {
    border-bottom: 0;
  }

  .completed-check {
    flex: none;
    margin-top: 2px;
  }

  .completed-main {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .completed-name {
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-body);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .completed-name--button {
    padding: 0;
    border: 0;
    background-color: transparent;
    font-family: inherit;
    text-align: left;
    cursor: pointer;
  }

  .completed-name--button:hover {
    color: var(--color-text-primary);
    text-decoration: underline;
  }

  .completed-name--button:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
    border-radius: var(--radius-sm);
  }

  .completed-meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }
</style>
