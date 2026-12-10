<script lang="ts">
  import { onMount } from 'svelte';

  import {
    ReportIpcError,
    listHistoryWorkItems,
    queryHistory
  } from '../../bridge/reports';
  import { listProjects } from '../../bridge/projects';
  import type {
    HistoryEntryDto,
    HistoryResultDto,
    HistoryWorkItemDto
  } from '../../contracts/reports';
  import type { ProjectDto } from '../../contracts/projects';
  import { addBusinessDays, formatBusinessDateWithWeekday, todayBusinessDate } from '../../presentation/businessDate';
  import { formatBeijingTime } from '../../presentation/healthFormat';
  import {
    reportResultLabel,
    reportResultTone,
    reportReviewStatusLabel
  } from '../../presentation/reportFormat';
  import {
    workItemEventLabel,
    workItemStatusLabel
  } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';
  import EmptyState from '../../ui/components/EmptyState.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';

  const today = todayBusinessDate();

  let itemOptions = $state<HistoryWorkItemDto[]>([]);
  let projectOptions = $state<ProjectDto[]>([]);
  let optionsError = $state<string | null>(null);

  let filterItem = $state('');
  let filterProject = $state('');
  let filterStatus = $state('');
  let filterFrom = $state(addBusinessDays(today, -30));
  let filterTo = $state(today);

  let result = $state<HistoryResultDto | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let queried = $state(false);

  const groupedEntries = $derived.by(() => {
    const groups = new Map<string, HistoryEntryDto[]>();
    for (const entry of result?.entries ?? []) {
      const rows = groups.get(entry.workDate) ?? [];
      rows.push(entry);
      groups.set(entry.workDate, rows);
    }
    return [...groups.entries()].map(([workDate, entries]) => ({ workDate, entries }));
  });

  const selectedItem = $derived(
    filterItem === ''
      ? null
      : (result?.workItems.find((item) => item.id === filterItem) ?? null)
  );
  const workLogs = $derived([...(result?.workLogs ?? [])].reverse());
  const statusHistory = $derived([...(result?.statusHistory ?? [])].reverse());

  const activeFilterCount = $derived(
    [filterItem, filterProject, filterStatus].filter((value) => value !== '').length
  );

  function describeError(cause: unknown, fallback: string): string {
    if (cause instanceof ReportIpcError) {
      return `${cause.message}（${cause.code}）`;
    }
    return fallback;
  }

  function resultLabel(entry: HistoryEntryDto): string {
    return reportResultLabel(entry.result, entry.source);
  }

  function resultTone(entry: HistoryEntryDto): string {
    return reportResultTone(entry.result, entry.source);
  }

  async function loadOptions(): Promise<void> {
    optionsError = null;
    const [itemsResult, projectsResult] = await Promise.allSettled([
      listHistoryWorkItems(),
      listProjects()
    ]);
    if (itemsResult.status === 'fulfilled') {
      itemOptions = itemsResult.value;
    } else {
      optionsError = describeError(itemsResult.reason, '读取工作事项筛选项失败。');
    }
    if (projectsResult.status === 'fulfilled') {
      projectOptions = projectsResult.value;
    } else if (optionsError === null) {
      optionsError = describeError(projectsResult.reason, '读取项目筛选项失败。');
    }
  }

  async function runQuery(): Promise<void> {
    loading = true;
    error = null;
    try {
      result = await queryHistory({
        workItemId: filterItem === '' ? null : filterItem,
        projectId: filterProject === '' ? null : filterProject,
        status: filterStatus === '' ? null : filterStatus,
        fromDate: filterFrom === '' ? null : filterFrom,
        toDate: filterTo === '' ? null : filterTo
      });
      queried = true;
    } catch (cause: unknown) {
      error = describeError(cause, '查询历史记录失败。');
    } finally {
      loading = false;
    }
  }

  function selectItem(itemId: string): void {
    filterItem = filterItem === itemId ? '' : itemId;
    void runQuery();
  }

  function reset(): void {
    filterItem = '';
    filterProject = '';
    filterStatus = '';
    filterFrom = addBusinessDays(today, -30);
    filterTo = today;
    void runQuery();
  }

  onMount(() => {
    void (async () => {
      await loadOptions();
      await runQuery();
    })();
  });
</script>

<svelte:head>
  <title>历史记录 · WorkManager</title>
</svelte:head>

<PageHeader
  title="历史记录"
  subtitle="按工作事项、项目、业务日期和生命周期状态查询真实执行记录；生命周期状态与某日执行结果分开显示。"
/>

<section class="history-page" data-history-page>
  <form
    class="filters"
    aria-label="历史查询条件"
    onsubmit={(event) => {
      event.preventDefault();
      void runQuery();
    }}
  >
    <label class="field">
      <span>工作事项</span>
      <select bind:value={filterItem} data-history-filter="item">
        <option value="">全部工作事项</option>
        {#each itemOptions as item (item.id)}
          <option value={item.id}>
            {item.title}{item.projectName !== null ? ` · ${item.projectName}` : ''}{item.lifecycleStatus === null
              ? '（档案已清理）'
              : ''}
          </option>
        {/each}
      </select>
    </label>
    <label class="field">
      <span>项目</span>
      <select bind:value={filterProject} data-history-filter="project">
        <option value="">全部项目</option>
        {#each projectOptions as project (project.id)}
          <option value={project.id}>
            {project.name}{project.isArchived ? '（已归档）' : ''}
          </option>
        {/each}
      </select>
    </label>
    <label class="field">
      <span>状态</span>
      <select bind:value={filterStatus} data-history-filter="status">
        <option value="">全部状态</option>
        <option value="pending">待安排</option>
        <option value="not_started">未开始</option>
        <option value="in_progress">进行中</option>
        <option value="completed">已完成</option>
        <option value="abandoned">已放弃</option>
      </select>
    </label>
    <label class="field">
      <span>起始日期</span>
      <input type="date" bind:value={filterFrom} max={today} data-history-filter="from" />
    </label>
    <label class="field">
      <span>结束日期</span>
      <input type="date" bind:value={filterTo} max={today} data-history-filter="to" />
    </label>
    <div class="filter-actions">
      <Button type="submit" actionName="history-query" loading={loading}>查询</Button>
      <Button variant="secondary" actionName="history-reset" disabled={loading} onclick={reset}>
        重置
      </Button>
    </div>
  </form>

  {#if optionsError !== null}
    <p class="options-warning" role="status">{optionsError}</p>
  {/if}

  {#if error !== null}
    <div class="error-panel" role="alert">
      <span>{error}</span>
      <Button variant="secondary" size="sm" onclick={() => void runQuery()}>重新查询</Button>
    </div>
  {:else if loading && !queried}
    <p class="loading" role="status">正在读取历史记录…</p>
  {/if}

  {#if result !== null}
    <p
      class="summary"
      data-history-summary
      data-history-items={result.workItems.length}
      data-history-entries={result.entries.length}
    >
      {result.workItems.length} 个事项 · {result.entries.length} 条执行记录
      {#if activeFilterCount > 0}
        <span class="summary-note">已启用 {activeFilterCount} 项筛选</span>
      {/if}
    </p>

    <div class="history-layout">
      <section class="panel" aria-labelledby="history-items-title">
        <div class="panel-heading">
          <h2 id="history-items-title">工作事项</h2>
          <span class="panel-hint">生命周期状态</span>
        </div>
        {#if result.workItems.length === 0}
          <p class="empty-hint">
            没有匹配的当前工作事项。已清理档案只在日期执行记录中保留当时的标题与 ID。
          </p>
        {:else}
          <ul class="item-list">
            {#each result.workItems as item (item.id)}
              <li>
                <button
                  type="button"
                  class="item-row"
                  class:item-row--active={filterItem === item.id}
                  data-history-item={item.id}
                  onclick={() => selectItem(item.id)}
                >
                  <span class="item-title">{item.title}</span>
                  <span class="item-meta">
                    {item.projectName ?? '未归属项目'} · {item.lifecycleStatus === null
                      ? '档案已清理'
                      : workItemStatusLabel(item.lifecycleStatus)}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <section class="panel" aria-labelledby="history-entries-title">
        <div class="panel-heading">
          <h2 id="history-entries-title">每日执行记录</h2>
          <span class="panel-hint">当时的标题、项目与结果</span>
        </div>
        {#if groupedEntries.length === 0}
          <EmptyState
            title="没有执行记录"
            description="调整工作事项、项目、日期或状态筛选后再查询；没有复盘的日期会显示“未确认”。"
          />
        {:else}
          {#each groupedEntries as group (group.workDate)}
            <section class="date-group" data-history-date={group.workDate}>
              <h3>{formatBusinessDateWithWeekday(group.workDate)}</h3>
              <ul class="entry-list">
                {#each group.entries as entry (group.workDate + entry.title + (entry.workItemId ?? '') + entry.source)}
                  <li
                    class="entry-row"
                    data-history-entry
                    data-work-item-id={entry.workItemId ?? ''}
                    data-result={entry.result ?? 'unconfirmed'}
                    data-source={entry.source}
                  >
                    <div class="entry-main">
                      <span class="entry-title">{entry.title}</span>
                      <span class="entry-meta">{entry.projectName ?? '未归属项目'}</span>
                    </div>
                    <div class="entry-side">
                      <span class="result-badge result-badge--{resultTone(entry)}">
                        {resultLabel(entry)}
                      </span>
                      <span
                        class="review-badge"
                        class:review-badge--confirmed={entry.reviewConfirmed}
                      >
                        {reportReviewStatusLabel(entry.reviewStatus)}
                      </span>
                    </div>
                    {#if entry.summary !== null}
                      <p class="entry-summary">进度：{entry.summary}</p>
                    {/if}
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        {/if}
      </section>
    </div>

    {#if selectedItem !== null}
      <section class="panel detail-panel" aria-labelledby="history-detail-title" data-history-detail={selectedItem.id}>
        <div class="panel-heading">
          <h2 id="history-detail-title">{selectedItem.title} · 进度与状态历史</h2>
          <Button variant="secondary" size="sm" onclick={() => selectItem(selectedItem.id)}>
            收起
          </Button>
        </div>
        <div class="detail-columns">
          <div>
            <h3>工作进度</h3>
            {#if workLogs.length === 0}
              <p class="empty-hint">还没有进度记录。进度只能追加，历史记录不会被覆盖。</p>
            {:else}
              <ul class="timeline">
                {#each workLogs as log (log.id)}
                  <li class="timeline-row">
                    <p class="timeline-title">
                      {formatBusinessDateWithWeekday(log.workDate)} · {log.whatDone}
                    </p>
                    {#if log.currentProgress !== null}
                      <p class="timeline-detail">当前进度：{log.currentProgress}</p>
                    {/if}
                    {#if log.problem !== null}
                      <p class="timeline-detail">问题：{log.problem}</p>
                    {/if}
                    {#if log.solution !== null}
                      <p class="timeline-detail">解决方案：{log.solution}</p>
                    {/if}
                    {#if log.nextStep !== null}
                      <p class="timeline-detail">下一步：{log.nextStep}</p>
                    {/if}
                    <time class="timeline-time" datetime={log.createdAt}>
                      {formatBeijingTime(log.createdAt)}
                    </time>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
          <div>
            <h3>生命周期状态历史</h3>
            {#if statusHistory.length === 0}
              <p class="empty-hint">还没有状态变化记录。</p>
            {:else}
              <ul class="timeline">
                {#each statusHistory as row (row.id)}
                  <li class="timeline-row">
                    <p class="timeline-title">{workItemEventLabel(row.eventType)}</p>
                    <p class="timeline-detail">
                      {workItemStatusLabel(row.oldStatus)} → {workItemStatusLabel(row.newStatus)}
                    </p>
                    <time class="timeline-time" datetime={row.occurredAt}>
                      {formatBeijingTime(row.occurredAt)}
                    </time>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </div>
      </section>
    {/if}
  {/if}
</section>

<style>
  .history-page {
    max-width: 1080px;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-3);
    padding: var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 150px;
  }

  .field span {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .field select,
  .field input {
    min-height: 34px;
    padding: 6px 9px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--font-size-auxiliary);
  }

  .filter-actions {
    display: flex;
    gap: var(--space-2);
    margin-left: auto;
  }

  .options-warning,
  .summary {
    margin-top: var(--space-3);
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
  }

  .summary {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .summary-note {
    margin-left: var(--space-2);
    color: var(--color-text-secondary-strong);
  }

  .loading {
    margin-top: var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .error-panel {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
  }

  .history-layout {
    display: grid;
    grid-template-columns: minmax(240px, 0.8fr) minmax(0, 1.6fr);
    gap: var(--space-4);
    margin-top: var(--space-4);
  }

  .panel {
    min-width: 0;
    padding: var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
  }

  .panel-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .panel-heading h2 {
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .detail-columns h3 {
    font-size: var(--font-size-item-title);
    font-weight: 600;
  }

  .panel-hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .item-list,
  .entry-list,
  .timeline {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .item-row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-text-primary);
    text-align: left;
    cursor: pointer;
  }

  .item-row:hover {
    background-color: var(--color-surface-muted);
  }

  .item-row--active {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-accent-soft);
  }

  .item-title {
    font-size: var(--font-size-body);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .item-meta,
  .entry-meta {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .date-group + .date-group {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-divider-subtle);
  }

  .date-group h3 {
    margin-bottom: var(--space-2);
    color: var(--color-text-secondary-strong);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .entry-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--space-1) var(--space-3);
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .entry-row:last-child {
    border-bottom: 0;
  }

  .entry-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .entry-title {
    font-size: var(--font-size-body);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .entry-side {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: flex-end;
    gap: var(--space-1);
  }

  .result-badge,
  .review-badge {
    padding: 2px 8px;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }

  .result-badge--completed {
    border-color: var(--color-success-border);
    background-color: var(--color-success-bg);
    color: var(--color-success-text);
  }

  .result-badge--progressed {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
  }

  .result-badge--not_executed,
  .result-badge--unconfirmed,
  .result-badge--unplanned {
    border-color: var(--color-warning-border);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
  }

  .review-badge {
    color: var(--color-warning-text);
  }

  .review-badge--confirmed {
    border-color: var(--color-success-border);
    color: var(--color-success-text);
  }

  .entry-summary {
    grid-column: 1 / -1;
    color: var(--color-text-secondary-strong);
    font-size: var(--font-size-auxiliary);
    overflow-wrap: anywhere;
  }

  .empty-hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.5;
  }

  .detail-panel {
    margin-top: var(--space-4);
  }

  .detail-columns {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-5);
  }

  .detail-columns h3 {
    margin-bottom: var(--space-2);
  }

  .timeline-row {
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .timeline-row:last-child {
    border-bottom: 0;
  }

  .timeline-title {
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .timeline-detail {
    margin-top: 2px;
    color: var(--color-text-secondary-strong);
    font-size: var(--font-size-auxiliary);
    overflow-wrap: anywhere;
  }

  .timeline-time {
    display: block;
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  @media (max-width: 980px) {
    .history-layout {
      grid-template-columns: minmax(0, 1fr);
    }

    .detail-columns {
      grid-template-columns: minmax(0, 1fr);
    }

    .filter-actions {
      margin-left: 0;
    }
  }
</style>
