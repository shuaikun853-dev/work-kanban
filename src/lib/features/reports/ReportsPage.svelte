<script lang="ts">
  import { onMount } from 'svelte';

  import { ReportIpcError, getDailyReport, getPeriodReport } from '../../bridge/reports';
  import type {
    DailyReportDto,
    PeriodDayDto,
    PeriodItemDto,
    PeriodReportDto,
    ReportItemDto,
    ReportPeriod,
    ReportResult
  } from '../../contracts/reports';
  import {
    addBusinessDays,
    formatBusinessDateWithWeekday,
    todayBusinessDate
  } from '../../presentation/businessDate';
  import {
    reportResultLabel,
    reportResultTone,
    reportReviewReason,
    reportReviewStatusLabel
  } from '../../presentation/reportFormat';
  import Button from '../../ui/components/Button.svelte';
  import EmptyState from '../../ui/components/EmptyState.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';

  type Tab = 'daily' | 'week' | 'month';

  const today = todayBusinessDate();
  const currentMonth = today.slice(0, 7);

  let tab = $state<Tab>('daily');
  let dailyDate = $state(today);
  let weekAnchor = $state(today);
  let monthAnchor = $state(currentMonth);

  let daily = $state<DailyReportDto | null>(null);
  let period = $state<PeriodReportDto | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let loadedTab = $state<Tab | null>(null);

  /** 条目展示结果：复盘结果优先；没有复盘结果时按当天生命周期完成事实展示。 */
  function itemResult(item: ReportItemDto): ReportResult | null {
    return item.result ?? (item.lifecycleCompleted ? 'completed' : null);
  }

  const dailyGroups = $derived.by(() => {
    const items = daily?.items ?? [];
    const planned = items.filter((item) => item.source === 'planned');
    return [
      {
        key: 'completed',
        title: '已完成',
        rows: planned.filter((item) => itemResult(item) === 'completed')
      },
      {
        key: 'progressed',
        title: '有推进但未完成',
        rows: planned.filter((item) => item.result === 'progressed')
      },
      {
        key: 'not-executed',
        title: '未执行',
        rows: planned.filter((item) => item.result === 'not_executed')
      },
      {
        key: 'unconfirmed',
        title: '未确认',
        rows: planned.filter((item) => item.result === null && !item.lifecycleCompleted)
      },
      {
        key: 'unplanned',
        title: '计划外工作',
        rows: items.filter((item) => item.source === 'unplanned')
      }
    ];
  });

  /** 当天有完成事实、但没有对应日报条目的工作事项。 */
  const dailyCompletedOnly = $derived.by(() => {
    const entryIds = new Set(
      (daily?.items ?? [])
        .map((item) => item.workItemId)
        .filter((id): id is string => id !== null)
    );
    return (daily?.completedItems ?? []).filter((item) => !entryIds.has(item.workItemId));
  });

  const periodGroups = $derived.by(() => {
    const items = period?.items ?? [];
    return [
      {
        key: 'completed',
        title: '完成事项',
        rows: items.filter((item) => item.completed)
      },
      {
        key: 'progressed',
        title: '有推进未完成',
        rows: items.filter((item) => !item.completed && (item.progressed || item.executedCount > 0))
      },
      {
        key: 'not-executed',
        title: '未执行 / 未确认',
        rows: items.filter(
          (item) =>
            !item.completed &&
            !item.progressed &&
            item.executedCount === 0 &&
            (item.notExecutedCount > 0 || item.unconfirmedCount > 0)
        )
      }
    ];
  });

  const dailyEmpty = $derived(
    daily !== null &&
      daily.items.length === 0 &&
      daily.completedItems.length === 0 &&
      daily.reviewStatus === 'not_started'
  );

  const periodEmpty = $derived(period !== null && period.days.length === 0);

  function describeError(cause: unknown, fallback: string): string {
    if (cause instanceof ReportIpcError) {
      return `${cause.message}（${cause.code}）`;
    }
    return fallback;
  }

  function pad2(value: number): string {
    return String(value).padStart(2, '0');
  }

  function shiftMonthValue(value: string, delta: number): string {
    const [year, month] = value.split('-').map(Number);
    const date = new Date(Date.UTC(year, month - 1 + delta, 1));
    return `${date.getUTCFullYear()}-${pad2(date.getUTCMonth() + 1)}`;
  }

  function monthLabel(value: string): string {
    const [year, month] = value.split('-').map(Number);
    return `${year}年${month}月`;
  }

  function periodValue(): { period: ReportPeriod; anchorDate: string } {
    return tab === 'week'
      ? { period: 'week', anchorDate: weekAnchor }
      : { period: 'month', anchorDate: `${monthAnchor}-01` };
  }

  async function load(): Promise<void> {
    loading = true;
    error = null;
    try {
      if (tab === 'daily') {
        daily = await getDailyReport(dailyDate);
        loadedTab = 'daily';
      } else {
        const value = periodValue();
        period = await getPeriodReport(value.period, value.anchorDate);
        loadedTab = value.period;
      }
    } catch (cause: unknown) {
      error = describeError(cause, '读取报告失败。');
    } finally {
      loading = false;
    }
  }

  function selectTab(next: Tab): void {
    if (tab === next && loadedTab === next) {
      return;
    }
    tab = next;
    void load();
  }

  function shiftDaily(days: number): void {
    const next = addBusinessDays(dailyDate, days);
    if (next > today) {
      return;
    }
    dailyDate = next;
    void load();
  }

  function shiftWeek(weeks: number): void {
    weekAnchor = addBusinessDays(weekAnchor, weeks * 7);
    void load();
  }

  function shiftMonth(delta: number): void {
    monthAnchor = shiftMonthValue(monthAnchor, delta);
    void load();
  }

  function onDailyDateChange(): void {
    if (dailyDate > today) {
      dailyDate = today;
    }
    void load();
  }

  function onWeekAnchorChange(): void {
    if (weekAnchor > today) {
      weekAnchor = today;
    }
    void load();
  }

  function onMonthChange(): void {
    if (monthAnchor > currentMonth) {
      monthAnchor = currentMonth;
    }
    void load();
  }

  function dayReviewLabel(day: PeriodDayDto): string {
    return reportReviewStatusLabel(day.reviewStatus);
  }

  function periodItemMeta(item: PeriodItemDto): string {
    const parts = [`计划 ${item.plannedCount} 次`, `执行 ${item.executedCount} 次`];
    if (item.notExecutedCount > 0) {
      parts.push(`未执行 ${item.notExecutedCount} 次`);
    }
    if (item.unconfirmedCount > 0) {
      parts.push(`未确认 ${item.unconfirmedCount} 次`);
    }
    return parts.join(' · ');
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:head>
  <title>报告 · WorkManager</title>
</svelte:head>

<PageHeader
  title="报告"
  subtitle="日报按实际工作日期保存；周报按周一至周日，月报按自然月。四项统计口径分别计算。"
/>

<section class="reports-page" data-report-page>
  <div class="tabs" role="tablist" aria-label="报告类型">
    {#each [
      { key: 'daily', label: '日报' },
      { key: 'week', label: '周报' },
      { key: 'month', label: '月报' }
    ] as entry (entry.key)}
      <button
        type="button"
        role="tab"
        class="tab"
        class:tab--active={tab === entry.key}
        aria-selected={tab === entry.key}
        data-report-tab={entry.key}
        onclick={() => selectTab(entry.key as Tab)}
      >
        {entry.label}
      </button>
    {/each}
  </div>

  <div class="toolbar">
    {#if tab === 'daily'}
      <Button variant="secondary" size="sm" actionName="report-prev" onclick={() => shiftDaily(-1)}>
        ‹ 前一天
      </Button>
      <label class="date-field">
        <span>工作日期</span>
        <input
          type="date"
          max={today}
          bind:value={dailyDate}
          onchange={onDailyDateChange}
          data-report-date
        />
      </label>
      <Button
        variant="secondary"
        size="sm"
        actionName="report-next"
        disabled={dailyDate >= today}
        onclick={() => shiftDaily(1)}
      >
        后一天 ›
      </Button>
    {:else if tab === 'week'}
      <Button
        variant="secondary"
        size="sm"
        actionName="report-prev"
        onclick={() => shiftWeek(-1)}
      >
        ‹ 上一周
      </Button>
      <label class="date-field">
        <span>所在周</span>
        <input
          type="date"
          max={today}
          bind:value={weekAnchor}
          onchange={onWeekAnchorChange}
          data-report-anchor
        />
      </label>
      <Button
        variant="secondary"
        size="sm"
        actionName="report-next"
        onclick={() => shiftWeek(1)}
      >
        下一周 ›
      </Button>
    {:else}
      <Button
        variant="secondary"
        size="sm"
        actionName="report-prev"
        onclick={() => shiftMonth(-1)}
      >
        ‹ 上一月
      </Button>
      <label class="date-field">
        <span>所在月</span>
        <input
          type="month"
          max={currentMonth}
          bind:value={monthAnchor}
          onchange={onMonthChange}
          data-report-anchor
        />
      </label>
      <Button
        variant="secondary"
        size="sm"
        actionName="report-next"
        disabled={monthAnchor >= currentMonth}
        onclick={() => shiftMonth(1)}
      >
        下一月 ›
      </Button>
    {/if}
    <span class="toolbar-label" data-report-label>
      {#if tab === 'daily'}
        {formatBusinessDateWithWeekday(dailyDate)}
      {:else if tab === 'week'}
        {period?.label ?? `${weekAnchor} 所在自然周`}
      {:else}
        {monthLabel(monthAnchor)}
      {/if}
    </span>
    <span class="refresh-action">
      <Button variant="secondary" size="sm" actionName="report-refresh" loading={loading} onclick={() => void load()}>
        刷新
      </Button>
    </span>
  </div>

  {#if error !== null}
    <div class="error-panel" role="alert">
      <span>{error}</span>
      <Button variant="secondary" size="sm" onclick={() => void load()}>重新读取</Button>
    </div>
  {:else if loading && ((tab === 'daily' && daily === null) || (tab !== 'daily' && period === null))}
    <p class="loading" role="status">正在生成报告…</p>
  {/if}

  {#if tab === 'daily' && daily !== null}
    <section class="review-banner" class:review-banner--unconfirmed={!daily.reviewConfirmed} data-report-review={daily.reviewStatus}>
      <strong>{daily.reviewConfirmed ? '复盘已确认' : '复盘未确认'}</strong>
      <span>
        {#if daily.reviewConfirmed}
          {daily.noWorkConfirmed ? '这一天明确记录为没有工作。' : '日报只展示用户已确认的执行结果。'}
        {:else}
          {reportReviewReason(daily.reviewStatus)}
        {/if}
      </span>
    </section>

    {#if dailyEmpty}
      <EmptyState
        title="这一天没有计划或复盘记录"
        description="日报按真实工作日期生成；先安排工作并完成复盘后，这里会出现当天计划与执行结果。"
      />
    {:else}
      <div class="counts" aria-label="日报统计">
        {#each [
          { key: 'planned', label: '当日计划', value: daily.plannedCount },
          { key: 'completed', label: '已完成', value: daily.completedCount },
          { key: 'progressed', label: '有推进未完成', value: daily.progressedCount },
          { key: 'not-executed', label: '未执行', value: daily.notExecutedCount },
          { key: 'unplanned', label: '计划外', value: daily.unplannedCount },
          { key: 'unconfirmed', label: '未确认', value: daily.unconfirmedCount }
        ] as count (count.key)}
          <div class="count-card" class:count-card--warning={count.key === 'unconfirmed' && count.value > 0}>
            <span class="count-value" data-report-count={count.key}>{count.value}</span>
            <span class="count-label">{count.label}</span>
          </div>
        {/each}
      </div>

      <div class="report-columns">
        <div class="report-main">
          {#each dailyGroups as group (group.key)}
            {#if group.rows.length > 0}
              <section class="panel" data-report-group={group.key}>
                <div class="panel-heading">
                  <h2>{group.title}</h2>
                  <span class="panel-count">{group.rows.length}</span>
                </div>
                <ul class="report-list">
                  {#each group.rows as row, index (row.workItemId ?? `${row.title}-${index}`)}
                    <li
                      class="report-row"
                      data-report-item
                      data-result={row.result ?? 'unconfirmed'}
                      data-lifecycle-completed={row.lifecycleCompleted ? 'true' : 'false'}
                      data-source={row.source}
                      data-work-item-id={row.workItemId ?? ''}
                    >
                      <div class="row-main">
                        <span class="row-title" data-report-item-title>{row.title}</span>
                        <span class="row-meta">{row.projectName ?? '未归属项目'}</span>
                        {#if row.summary !== null}
                          <span class="row-summary">进度：{row.summary}</span>
                        {/if}
                      </div>
                      <span class="result-badge result-badge--{reportResultTone(itemResult(row), row.source)}">
                        {reportResultLabel(itemResult(row), row.source)}
                      </span>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
          {/each}

          {#if dailyCompletedOnly.length > 0}
            <section class="panel" data-report-completed-only>
              <div class="panel-heading">
                <h2>当天完成（无日报条目）</h2>
                <span class="panel-count">{dailyCompletedOnly.length}</span>
              </div>
              <ul class="report-list">
                {#each dailyCompletedOnly as row (row.workItemId)}
                  <li
                    class="report-row"
                    data-report-completed-item
                    data-work-item-id={row.workItemId}
                  >
                    <div class="row-main">
                      <span class="row-title" data-report-completed-title>{row.title}</span>
                      <span class="row-meta">{row.projectName ?? '未归属项目'}</span>
                    </div>
                    <span class="result-badge result-badge--completed">已完成</span>
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
        </div>

        <aside class="report-side">
          <section class="panel">
            <div class="panel-heading"><h2>项目分布</h2></div>
            {#if daily.projectDistribution.length === 0}
              <p class="empty-hint">没有可统计的项目分布。</p>
            {:else}
              <ul class="distribution-list">
                {#each daily.projectDistribution as row, index (`${row.projectId ?? 'none'}-${index}`)}
                  <li class="distribution-row" data-report-project>
                    <span class="distribution-name">{row.projectName ?? '未归属项目'}</span>
                    <span class="distribution-count">{row.itemCount} 条</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
          <section class="panel">
            <div class="panel-heading"><h2>报告说明</h2></div>
            <p class="empty-hint">
              日报保存当时的稳定事项 ID、标题、项目和执行结果。「已完成」统计当天所有完成事项：
              复盘确认完成和工作事项直接完成，同一事项只计一次。
            </p>
          </section>
        </aside>
      </div>
    {/if}
  {:else if tab !== 'daily' && period !== null}
    <div class="period-heading">
      <h2 data-period-label>{period.period === 'week' ? '自然周' : period.label}</h2>
      <span data-period-range>{period.fromDate} ~ {period.toDate}</span>
    </div>

    {#if periodEmpty}
      <EmptyState
        title="这一期间没有计划或复盘记录"
        description="周报和月报从每日快照派生；先完成当天计划和复盘，再回来查看统计。"
      />
    {:else}
      <div class="counts counts--period" aria-label="期间统计">
        {#each [
          { key: 'unique', label: '唯一工作事项', value: period.uniqueWorkItemCount },
          { key: 'plans', label: '每日计划次数', value: period.dailyPlanCount },
          { key: 'executions', label: '每日实际执行次数', value: period.dailyExecutionCount },
          { key: 'completed', label: '最终完成工作数量', value: period.completedWorkItemCount }
        ] as stat (stat.key)}
          <div class="count-card count-card--primary">
            <span class="count-value" data-period-stat={stat.key}>{stat.value}</span>
            <span class="count-label">{stat.label}</span>
          </div>
        {/each}
      </div>

      <p class="period-note">
        期间未执行 {period.unexecutedCount} 次 · 未确认 {period.unconfirmedCount} 次；
        同一事项跨多天只计一次唯一事项，每天的计划和执行分别计数。
      </p>

      <div class="report-columns">
        <div class="report-main">
          {#each periodGroups as group (group.key)}
            {#if group.rows.length > 0}
              <section class="panel" data-period-group={group.key}>
                <div class="panel-heading">
                  <h2>{group.title}</h2>
                  <span class="panel-count">{group.rows.length}</span>
                </div>
                <ul class="report-list">
                  {#each group.rows as item, index (item.workItemId ?? `${item.title}-${index}`)}
                    <li
                      class="report-row"
                      data-period-item
                      data-work-item-id={item.workItemId ?? ''}
                      data-completed={item.completed ? 'true' : 'false'}
                    >
                      <div class="row-main">
                        <span class="row-title" data-period-item-title>{item.title}</span>
                        <span class="row-meta">{item.projectName ?? '未归属项目'}</span>
                        <span class="row-summary">{periodItemMeta(item)}</span>
                      </div>
                      <span class="result-badge result-badge--{item.completed ? 'completed' : item.progressed ? 'progressed' : 'not_executed'}">
                        {item.completed ? '已完成' : item.progressed ? '有推进未完成' : '未执行未确认'}
                      </span>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
          {/each}

          <section class="panel" data-period-days>
            <div class="panel-heading">
              <h2>每日进度摘要</h2>
              <span class="panel-count">{period.days.length} 天</span>
            </div>
            <ul class="day-list">
              {#each period.days as day (day.workDate)}
                <li class="day-row" data-period-day={day.workDate} data-review-status={day.reviewStatus}>
                  <div class="day-heading">
                    <span class="day-date">{formatBusinessDateWithWeekday(day.workDate)}</span>
                    <span class="review-badge" class:review-badge--confirmed={day.reviewConfirmed}>
                      {dayReviewLabel(day)}
                    </span>
                  </div>
                  <span class="day-counts">
                    计划 {day.plannedCount} · 执行 {day.executedCount} · 完成 {day.completedCount} · 推进
                    {day.progressedCount} · 未执行 {day.notExecutedCount} · 未确认
                    {day.unconfirmedCount}
                  </span>
                </li>
              {/each}
            </ul>
          </section>
        </div>

        <aside class="report-side">
          <section class="panel">
            <div class="panel-heading"><h2>项目分布</h2></div>
            {#if period.projectDistribution.length === 0}
              <p class="empty-hint">没有可统计的项目分布。</p>
            {:else}
              <ul class="distribution-list">
                {#each period.projectDistribution as row, index (`${row.projectId ?? 'none'}-${index}`)}
                  <li class="distribution-row" data-report-project>
                    <span class="distribution-name">{row.projectName ?? '未归属项目'}</span>
                    <span class="distribution-count">{row.itemCount} 条</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>

          <section class="panel">
            <div class="panel-heading"><h2>已有后续计划</h2></div>
            {#if period.followUpPlans.length === 0}
              <p class="empty-hint">期间未完成事项没有填写后续计划。</p>
            {:else}
              <ul class="follow-up-list">
                {#each period.followUpPlans as plan, index (plan.workItemId ?? `${plan.title}-${index}`)}
                  <li class="follow-up-row" data-follow-up-plan>
                    <span class="row-title">{plan.title}</span>
                    <span class="row-meta">{plan.projectName ?? '未归属项目'} · {plan.workDate}</span>
                    <span class="row-summary">下一步：{plan.nextStep}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        </aside>
      </div>
    {/if}
  {/if}
</section>

<style>
  .reports-page {
    max-width: 1080px;
  }

  .tabs {
    display: flex;
    gap: var(--space-1);
    margin-bottom: var(--space-3);
    padding: 3px;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
    width: fit-content;
  }

  .tab {
    min-height: 32px;
    padding: 5px 16px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-text-secondary);
    font: inherit;
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
    cursor: pointer;
  }

  .tab--active {
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    box-shadow: var(--shadow-card);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .date-field {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .date-field span {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .date-field input {
    min-height: 34px;
    padding: 6px 9px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--font-size-auxiliary);
  }

  .toolbar-label {
    margin-left: var(--space-2);
    color: var(--color-text-secondary-strong);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .refresh-action {
    margin-left: auto;
  }

  .review-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-success-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-success-bg);
    color: var(--color-success-text);
    font-size: var(--font-size-auxiliary);
  }

  .review-banner strong {
    font-size: var(--font-size-body);
  }

  .review-banner--unconfirmed {
    border-color: var(--color-warning-border);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
  }

  .counts {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .counts--period {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }

  .count-card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface);
  }

  .count-card--primary {
    border-color: var(--color-accent-soft-border);
    background-color: var(--color-accent-soft);
  }

  .count-card--warning {
    border-color: var(--color-warning-border);
    background-color: var(--color-warning-bg);
  }

  .count-value {
    color: var(--color-text-primary);
    font-size: var(--font-size-section-title);
    font-weight: 700;
    line-height: 1.1;
  }

  .count-card--primary .count-value {
    color: var(--color-accent-strong);
  }

  .count-label {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .period-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .period-heading h2 {
    font-size: var(--font-size-section-title);
    font-weight: 700;
  }

  .period-heading span {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .period-note {
    margin-bottom: var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .report-columns {
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(240px, 0.9fr);
    gap: var(--space-4);
    align-items: start;
  }

  .report-main,
  .report-side {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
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
    margin-bottom: var(--space-2);
  }

  .panel-heading h2 {
    font-size: var(--font-size-item-title);
    font-weight: 600;
  }

  .panel-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .report-list,
  .distribution-list,
  .day-list,
  .follow-up-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .report-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .report-row:last-child {
    border-bottom: 0;
  }

  .row-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .row-title {
    font-size: var(--font-size-body);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .row-meta,
  .row-summary {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .row-summary {
    color: var(--color-text-secondary-strong);
  }

  .result-badge,
  .review-badge {
    flex: 0 0 auto;
    padding: 2px 8px;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }

  .result-badge--completed,
  .review-badge--confirmed {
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
  .result-badge--unplanned,
  .review-badge {
    border-color: var(--color-warning-border);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
  }

  .distribution-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) 0;
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .distribution-row:last-child {
    border-bottom: 0;
  }

  .distribution-name {
    min-width: 0;
    font-size: var(--font-size-auxiliary);
    overflow-wrap: anywhere;
  }

  .distribution-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    white-space: nowrap;
  }

  .day-row {
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .day-row:last-child {
    border-bottom: 0;
  }

  .day-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .day-date {
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .day-counts {
    display: block;
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .follow-up-row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--color-divider-subtle);
  }

  .follow-up-row:last-child {
    border-bottom: 0;
  }

  .empty-hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.5;
  }

  .loading {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .error-panel {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
  }

  @media (max-width: 980px) {
    .counts {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    .counts--period {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .report-columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (max-width: 640px) {
    .counts {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
