<script lang="ts">
  import { onMount } from 'svelte';

  import {
    appendWorkLog,
    setFocusWorkItem,
    skipFocusWorkItem
  } from '../../bridge/dailyWork';
  import {
    addUnplannedReviewItem,
    completeReview,
    confirmNoWork,
    confirmReviewItem,
    recordArrival,
    skipReview,
    startReview
  } from '../../bridge/review';
  import type { AppendWorkLogInput } from '../../contracts/dailyWork';
  import type { AddUnplannedReviewItemInput, ReviewResult } from '../../contracts/review';
  import { formatBusinessDateWithWeekday, todayBusinessDate } from '../../presentation/businessDate';
  import Button from '../../ui/components/Button.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';
  import CompletedTodayList from '../daily-work/CompletedTodayList.svelte';
  import CurrentWorkPanel from '../daily-work/CurrentWorkPanel.svelte';
  import FollowUpPanel from '../daily-work/FollowUpPanel.svelte';
  import PlanDayList from '../daily-work/PlanDayList.svelte';
  import SwitchWorkDialog from '../daily-work/SwitchWorkDialog.svelte';
  import WorkLogDialog from '../daily-work/WorkLogDialog.svelte';
  import {
    toWorkspaceFailure,
    workspace,
    type WorkspaceFailure
  } from '../daily-work/workspace.svelte';
  import ReviewDialog from '../review/ReviewDialog.svelte';
  import ReviewPanel from '../review/ReviewPanel.svelte';
  import { review, type ReviewFailure } from '../review/review.svelte';
  import WorkItemDetailDialog from '../work-items/WorkItemDetailDialog.svelte';

  interface Props {
    /** 进入今日工作页（UI 规范：今日列表可进入今日工作页）。 */
    onOpenToday?: () => void;
    /** 进入设置页（未设置上班时间时）。 */
    onOpenSettings?: () => void;
  }

  let { onOpenToday, onOpenSettings }: Props = $props();

  const snapshot = $derived(workspace.snapshot);
  const loading = $derived(workspace.loading);
  const failure = $derived(workspace.failure);
  const commandFailure = $derived(workspace.commandFailure);
  const businessDate = $derived(snapshot?.businessDate ?? todayBusinessDate());
  const currentWork = $derived(snapshot?.currentWork ?? null);
  /** 今日待完成 = 今日计划排除当前工作；后端只返回未开始/进行中的活跃计划项。 */
  const todayTodo = $derived(
    snapshot === null
      ? []
      : snapshot.todayPlan.filter((item) => item.workItemId !== currentWork?.id)
  );
  const completedToday = $derived(snapshot?.completedToday ?? []);
  const followUps = $derived(snapshot?.followUps ?? []);

  const reviewSnapshot = $derived(review.snapshot);
  const activeReview = $derived(reviewSnapshot?.activeReview ?? null);

  let actionBusy = $state(false);
  let actionError = $state<WorkspaceFailure | null>(null);

  let reviewDialogOpen = $state(false);
  let reviewBusy = $state(false);
  let reviewError = $state<ReviewFailure | null>(null);

  let switchOpen = $state(false);
  let switchSubmitting = $state(false);
  let switchError = $state<WorkspaceFailure | null>(null);

  let logOpen = $state(false);
  let logTarget = $state<{ readonly id: string; readonly title: string } | null>(null);
  let logSubmitting = $state(false);
  let logError = $state<WorkspaceFailure | null>(null);

  let detailOpen = $state(false);
  let detailWorkItemId = $state<string | null>(null);

  function reload(): void {
    void workspace.load(snapshot === null);
  }

  function openSwitch(): void {
    if (actionBusy || switchSubmitting) {
      return;
    }
    switchError = null;
    switchOpen = true;
  }

  async function chooseSwitch(workItemId: string): Promise<void> {
    if (switchSubmitting) {
      return;
    }
    switchSubmitting = true;
    switchError = null;
    try {
      const result = await workspace.runCommand(() => setFocusWorkItem(workItemId));
      if (result.ok) {
        switchOpen = false;
      } else {
        switchError = result.failure;
      }
    } finally {
      switchSubmitting = false;
    }
  }

  async function skipCurrent(): Promise<void> {
    // 携带点击当时的当前工作 ID：读取响应晚到时也不会误跳过其他工作。
    const target = currentWork;
    if (actionBusy || target === null) {
      return;
    }
    actionBusy = true;
    actionError = null;
    try {
      const result = await workspace.runCommand(() => skipFocusWorkItem(target.id));
      if (!result.ok) {
        actionError = result.failure;
        // 当前工作已变化：刷新权威快照，让页面显示真实当前工作。
        if (result.failure?.code === 'focus-work-item-changed') {
          await workspace.refreshWorkspace();
        }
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

  function openLog(workItemId: string, title: string): void {
    if (logSubmitting) {
      return;
    }
    logError = null;
    logTarget = { id: workItemId, title };
    logOpen = true;
  }

  function openFollowUpLog(workItemId: string): void {
    const target = followUps.find((row) => row.workItemId === workItemId);
    openLog(workItemId, target?.title ?? '');
  }

  async function submitLog(input: AppendWorkLogInput): Promise<void> {
    if (logSubmitting) {
      return;
    }
    logSubmitting = true;
    logError = null;
    try {
      await appendWorkLog(input);
      logOpen = false;
      logTarget = null;
      // 追加进度会解决待补充事件：用 Rust 权威快照刷新当前工作/待跟进。
      await workspace.refreshWorkspace();
    } catch (cause: unknown) {
      logError = toWorkspaceFailure(cause);
    } finally {
      logSubmitting = false;
    }
  }

  function closeLog(): void {
    if (logSubmitting) {
      return;
    }
    logOpen = false;
    logTarget = null;
    logError = null;
  }

  function openDetail(workItemId: string): void {
    detailWorkItemId = workItemId;
    detailOpen = true;
  }

  function closeDetail(): void {
    detailOpen = false;
    detailWorkItemId = null;
  }

  async function runReviewCommand(
    action: () => Promise<import('../../contracts/review').ReviewSnapshotDto>
  ): Promise<boolean> {
    if (reviewBusy) {
      return false;
    }
    reviewBusy = true;
    reviewError = null;
    try {
      const result = await review.runCommand(action);
      if (!result.ok) {
        reviewError = result.failure;
        return false;
      }
      return true;
    } finally {
      reviewBusy = false;
    }
  }

  async function recordArrivalNow(): Promise<void> {
    await runReviewCommand(() => recordArrival());
  }

  async function openActiveReview(workDate: string): Promise<void> {
    const ok = await runReviewCommand(() => startReview(workDate));
    if (ok) {
      reviewDialogOpen = true;
    }
  }

  async function confirmReviewResult(
    reviewItemId: string,
    result: ReviewResult
  ): Promise<void> {
    const ok = await runReviewCommand(() => confirmReviewItem(reviewItemId, result));
    if (ok) {
      // 已完成/有推进可能改变今日已完成与当前工作，刷新 M2 权威快照。
      await workspace.refreshWorkspace();
    }
  }

  async function addUnplannedItem(input: AddUnplannedReviewItemInput): Promise<boolean> {
    const ok = await runReviewCommand(() => addUnplannedReviewItem(input));
    if (ok) {
      await workspace.refreshWorkspace();
    }
    return ok;
  }

  async function completeActiveReview(): Promise<void> {
    const target = activeReview;
    if (target === null) {
      return;
    }
    const ok = await runReviewCommand(() => completeReview(target.workDate));
    if (ok) {
      reviewDialogOpen = false;
      await workspace.refreshWorkspace();
    }
  }

  async function confirmNoWorkToday(): Promise<void> {
    const target = activeReview;
    if (target === null) {
      return;
    }
    const ok = await runReviewCommand(() => confirmNoWork(target.workDate));
    if (ok) {
      reviewDialogOpen = false;
    }
  }

  async function skipActiveReview(): Promise<void> {
    const target = activeReview;
    if (target === null) {
      return;
    }
    const ok = await runReviewCommand(() => skipReview(target.workDate));
    if (ok) {
      reviewDialogOpen = false;
    }
  }

  function closeReviewDialog(): void {
    if (!reviewBusy) {
      reviewDialogOpen = false;
      reviewError = null;
    }
  }

  $effect(() => {
    if (!review.openRequested) {
      return;
    }
    review.consumeOpenReviewRequest();
    void (async () => {
      if (review.snapshot === null) {
        await review.load(false);
      }
      if (review.snapshot?.activeReview != null) {
        reviewDialogOpen = true;
      }
    })();
  });

  onMount(() => {
    void workspace.load(workspace.snapshot === null);
    void review.load(review.snapshot === null);
  });
</script>

<svelte:head>
  <title>工作总览 · WorkManager</title>
</svelte:head>

<section class="overview-page" data-workspace-page="overview">
  <PageHeader
    title="工作总览"
    subtitle={`${formatBusinessDateWithWeekday(businessDate)} · 今天要做、今天已完成和当前工作`}
  >
    {#snippet actions()}
      {#if onOpenToday}
        <Button variant="secondary" actionName="open-today" onclick={onOpenToday}>
          进入今日工作
        </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if loading && snapshot === null}
    <div class="loading-panel" role="status" aria-live="polite">
      <span class="spinner" aria-hidden="true"></span>
      <span>正在读取工作总览…</span>
    </div>
  {:else if snapshot === null}
    <div class="error-panel" role="alert">
      <div class="error-body">
        <p class="error-title">工作总览加载失败</p>
        <p class="error-message">{failure?.message ?? '暂时无法读取工作区数据，请重试。'}</p>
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
          <p class="error-title">当前工作操作失败</p>
          <p class="error-message">{actionError.message}</p>
          <p class="error-code">错误码：{actionError.code}</p>
        </div>
      </div>
    {/if}

    {#if commandFailure !== null}
      <div class="error-panel error-panel--compact" role="alert">
        <div class="error-body">
          <p class="error-message">{commandFailure.message}</p>
          <p class="error-code">错误码：{commandFailure.code}</p>
        </div>
      </div>
    {/if}

    <CurrentWorkPanel
      currentWork={currentWork}
      busy={actionBusy || switchSubmitting || logSubmitting}
      onSwitch={openSwitch}
      onSkip={() => void skipCurrent()}
      onLogProgress={(workItemId) => openLog(workItemId, currentWork?.title ?? '')}
    />

    <div class="overview-grid">
      <section class="overview-panel" aria-labelledby="overview-today-todo">
        <div class="panel-header">
          <h2 id="overview-today-todo">今天要做</h2>
          <span class="panel-count">共 {todayTodo.length} 项</span>
        </div>
        <PlanDayList
          date={businessDate}
          items={todayTodo}
          sortable={false}
          emptyText="今天没有待完成的工作。可以到「待安排」把工作安排到今天。"
          onOpen={openDetail}
        />
      </section>

      <div class="overview-panel">
        <CompletedTodayList
          items={completedToday}
          emptyText="今天还没有明确完成的工作。只有你确认完成后才会出现在这里。"
          onOpen={openDetail}
        />
      </div>
    </div>

    {#if review.commandFailure !== null}
      <div class="error-panel error-panel--compact" role="alert">
        <div class="error-body">
          <p class="error-message">{review.commandFailure.message}</p>
          <p class="error-code">错误码：{review.commandFailure.code}</p>
        </div>
      </div>
    {/if}

    <ReviewPanel
      snapshot={reviewSnapshot}
      busy={reviewBusy}
      error={reviewError}
      onStartReview={(workDate) => void openActiveReview(workDate)}
      onRecordArrival={() => void recordArrivalNow()}
      onOpenSettings={onOpenSettings}
    />

    {#if followUps.length > 0}
      <FollowUpPanel
        {followUps}
        busy={actionBusy}
        onBackfillProgress={openFollowUpLog}
        onResume={(workItemId) => void startWork(workItemId)}
      />
    {/if}
  {/if}
</section>

<SwitchWorkDialog
  open={switchOpen}
  items={snapshot?.todayPlan ?? []}
  currentWorkId={currentWork?.id ?? null}
  submitting={switchSubmitting}
  error={switchError}
  onSelect={(workItemId) => void chooseSwitch(workItemId)}
  onCancel={() => {
    if (!switchSubmitting) {
      switchOpen = false;
    }
  }}
/>

<WorkLogDialog
  open={logOpen}
  workItemId={logTarget?.id ?? null}
  workItemTitle={logTarget?.title ?? ''}
  submitting={logSubmitting}
  error={logError}
  onSubmit={(input) => void submitLog(input)}
  onCancel={closeLog}
/>

<WorkItemDetailDialog
  open={detailOpen}
  workItemId={detailWorkItemId}
  onCancel={closeDetail}
  onMutated={() => void workspace.refreshWorkspace()}
/>

<ReviewDialog
  open={reviewDialogOpen}
  review={activeReview}
  submitting={reviewBusy}
  error={reviewError}
  onConfirm={(reviewItemId, result) => void confirmReviewResult(reviewItemId, result)}
  onAddUnplanned={addUnplannedItem}
  onComplete={() => void completeActiveReview()}
  onNoWork={() => void confirmNoWorkToday()}
  onSkip={() => void skipActiveReview()}
  onClose={closeReviewDialog}
/>

<style>
  .overview-page {
    min-width: 0;
  }

  .overview-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
    gap: var(--space-5);
    align-items: start;
  }

  .overview-panel {
    min-width: 0;
    padding: var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
  }

  .panel-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  h2 {
    color: var(--color-text-primary);
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .panel-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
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
    animation: overview-spin 0.8s linear infinite;
  }

  @keyframes overview-spin {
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

  @media (max-width: 1100px) {
    .overview-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
