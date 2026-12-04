<script lang="ts">
  import { onMount } from 'svelte';

  import { planWorkItem, reorderDailyPlan, setFocusWorkItem } from '../../bridge/dailyWork';
  import type { DailyPlanItemDto, UpcomingDayDto } from '../../contracts/dailyWork';
  import {
    formatBusinessDateWithWeekday,
    formatPlanDateLabel,
    todayBusinessDate
  } from '../../presentation/businessDate';
  import Button from '../../ui/components/Button.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';
  import PlanDateDialog from '../daily-work/PlanDateDialog.svelte';
  import PlanDayList from '../daily-work/PlanDayList.svelte';
  import { workspace, type WorkspaceFailure } from '../daily-work/workspace.svelte';
  import WorkItemDetailDialog from '../work-items/WorkItemDetailDialog.svelte';

  const snapshot = $derived(workspace.snapshot);
  const loading = $derived(workspace.loading);
  const failure = $derived(workspace.failure);
  const businessDate = $derived(snapshot?.businessDate ?? todayBusinessDate());
  const upcomingDays = $derived<readonly UpcomingDayDto[]>(snapshot?.upcomingDays ?? []);
  const subtitle = $derived(
    upcomingDays.length === 0
      ? '今天之后 7 个自然日的计划'
      : `${formatBusinessDateWithWeekday(upcomingDays[0].date)} 起 7 个自然日，每天独立排序`
  );

  let actionBusy = $state(false);
  let actionError = $state<WorkspaceFailure | null>(null);

  let detailOpen = $state(false);
  let detailWorkItemId = $state<string | null>(null);

  /** 安排日期对话框（未来计划行再次安排到其他日期）。 */
  let planDateOpen = $state(false);
  let planDateTarget = $state<{ readonly id: string; readonly title: string } | null>(null);
  let planDateSubmitting = $state(false);
  let planDateError = $state<WorkspaceFailure | null>(null);

  function reload(): void {
    void workspace.load(snapshot === null);
  }

  async function reorderDay(day: string, itemIds: string[]): Promise<void> {
    if (actionBusy) {
      return;
    }
    actionBusy = true;
    actionError = null;
    try {
      const result = await workspace.runCommand(() => reorderDailyPlan(day, itemIds));
      if (!result.ok) {
        actionError = result.failure;
      }
    } finally {
      actionBusy = false;
    }
  }

  async function startWork(workItemId: string): Promise<void> {
    if (actionBusy) {
      return;
    }
    actionBusy = true;
    actionError = null;
    try {
      const result = await workspace.runCommand(() => setFocusWorkItem(workItemId));
      if (!result.ok) {
        actionError = result.failure;
      }
    } finally {
      actionBusy = false;
    }
  }

  function openDetail(workItemId: string): void {
    detailWorkItemId = workItemId;
    detailOpen = true;
  }

  function closeDetail(): void {
    detailOpen = false;
    detailWorkItemId = null;
  }

  function openPlanDate(items: readonly DailyPlanItemDto[], workItemId: string): void {
    if (planDateSubmitting) {
      return;
    }
    const target = items.find((item) => item.workItemId === workItemId) ?? null;
    if (target === null) {
      return;
    }
    planDateError = null;
    planDateTarget = { id: workItemId, title: target.title };
    planDateOpen = true;
  }

  function closePlanDate(): void {
    if (planDateSubmitting) {
      return;
    }
    planDateOpen = false;
    planDateTarget = null;
    planDateError = null;
  }

  /** 再次安排日期：成功后用 Rust 返回的新快照刷新未来 7 天。 */
  async function submitPlanDate(workDate: string): Promise<void> {
    const target = planDateTarget;
    if (!planDateOpen || target === null || planDateSubmitting) {
      return;
    }
    planDateSubmitting = true;
    planDateError = null;
    try {
      const result = await workspace.runCommand(() => planWorkItem(target.id, workDate));
      if (result.ok) {
        planDateOpen = false;
        planDateTarget = null;
      } else {
        planDateError = result.failure;
      }
    } finally {
      planDateSubmitting = false;
    }
  }

  onMount(() => {
    void workspace.load(workspace.snapshot === null);
  });
</script>

<svelte:head>
  <title>未来 7 天 · WorkManager</title>
</svelte:head>

<section class="upcoming-page" data-workspace-page="upcoming">
  <PageHeader title="未来 7 天" {subtitle} />

  {#if loading && snapshot === null}
    <div class="loading-panel" role="status" aria-live="polite">
      <span class="spinner" aria-hidden="true"></span>
      <span>正在读取未来 7 天计划…</span>
    </div>
  {:else if snapshot === null}
    <div class="error-panel" role="alert">
      <div class="error-body">
        <p class="error-title">未来 7 天计划加载失败</p>
        <p class="error-message">{failure?.message ?? '暂时无法读取计划数据，请重试。'}</p>
        <p class="error-code">错误码：{failure?.code ?? 'ipc-unknown-error'}</p>
      </div>
      <Button variant="secondary" onclick={reload} loading={loading}>重新加载</Button>
    </div>
  {:else}
    {#if failure !== null}
      <div class="stale-notice" role="status">
        <span>刷新失败，当前显示的是上次读取的数据。</span>
        <span class="stale-code">错误码：{failure.code}</span>
        <Button variant="secondary" size="sm" onclick={reload} loading={loading}>重试</Button>
      </div>
    {/if}

    {#if actionError !== null}
      <div class="error-panel error-panel--compact" role="alert">
        <div class="error-body">
          <p class="error-title">操作失败，计划顺序未被修改</p>
          <p class="error-message">{actionError.message}</p>
          <p class="error-code">错误码：{actionError.code}</p>
        </div>
      </div>
    {/if}

    <div class="day-sections">
      {#each upcomingDays as day (day.date)}
        <section class="day-section" aria-labelledby={`upcoming-day-${day.date}`}>
          <div class="day-header">
            <h2 id={`upcoming-day-${day.date}`} class="day-title">
              {formatPlanDateLabel(day.date, businessDate)}
            </h2>
            <span class="day-count">共 {day.items.length} 项</span>
          </div>
          <PlanDayList
            date={day.date}
            items={day.items}
            busy={actionBusy}
            emptyText="暂无计划"
            onReorder={(itemIds) => void reorderDay(day.date, itemIds)}
            onStart={(workItemId) => void startWork(workItemId)}
            onPlanDate={(workItemId) => openPlanDate(day.items, workItemId)}
            onOpen={openDetail}
          />
        </section>
      {/each}
    </div>
  {/if}
</section>

<WorkItemDetailDialog
  open={detailOpen}
  workItemId={detailWorkItemId}
  onCancel={closeDetail}
  onMutated={() => void workspace.refreshWorkspace()}
/>

<PlanDateDialog
  open={planDateOpen}
  workItemId={planDateTarget?.id ?? null}
  workItemTitle={planDateTarget?.title ?? ''}
  {businessDate}
  submitting={planDateSubmitting}
  error={planDateError}
  onSubmit={(workDate) => void submitPlanDate(workDate)}
  onCancel={closePlanDate}
/>

<style>
  .upcoming-page {
    min-width: 0;
  }

  .day-sections {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    margin-top: var(--space-4);
  }

  .day-section {
    min-width: 0;
  }

  .day-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
  }

  .day-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-item-title);
    font-weight: 600;
  }

  .day-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .loading-panel {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-5) var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .spinner {
    width: 18px;
    height: 18px;
    border: 2px solid var(--color-border-strong);
    border-top-color: var(--color-accent);
    border-radius: 50%;
    animation: upcoming-spin 0.8s linear infinite;
  }

  @keyframes upcoming-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .error-panel {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-4);
    padding: var(--space-4);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-lg);
    background-color: var(--color-danger-bg);
  }

  .error-panel--compact {
    padding: var(--space-3) var(--space-4);
  }

  .error-body {
    min-width: 0;
  }

  .error-title {
    color: var(--color-danger-text);
    font-size: var(--font-size-body);
    font-weight: 700;
  }

  .error-message {
    margin-top: 2px;
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    overflow-wrap: anywhere;
  }

  .error-code {
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
  }

  .stale-notice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-warning-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-auxiliary);
  }

  .stale-code {
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
  }
</style>
