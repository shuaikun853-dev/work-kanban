<script lang="ts">
  import { onMount } from 'svelte';

  import {
    appendWorkLog,
    planWorkItem,
    reorderDailyPlan,
    setFocusWorkItem,
    skipFocusWorkItem
  } from '../../bridge/dailyWork';
  import type { AppendWorkLogInput } from '../../contracts/dailyWork';
  import { formatBusinessDateWithWeekday, todayBusinessDate } from '../../presentation/businessDate';
  import Button from '../../ui/components/Button.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';
  import CompletedTodayList from '../daily-work/CompletedTodayList.svelte';
  import CurrentWorkPanel from '../daily-work/CurrentWorkPanel.svelte';
  import PlanDateDialog from '../daily-work/PlanDateDialog.svelte';
  import PlanDayList from '../daily-work/PlanDayList.svelte';
  import SwitchWorkDialog from '../daily-work/SwitchWorkDialog.svelte';
  import WorkLogDialog from '../daily-work/WorkLogDialog.svelte';
  import {
    toWorkspaceFailure,
    workspace,
    type WorkspaceFailure
  } from '../daily-work/workspace.svelte';
  import PendingWorkItemsView from '../work-items/PendingWorkItemsView.svelte';
  import WorkItemDetailDialog from '../work-items/WorkItemDetailDialog.svelte';

  /**
   * 今日工作页：保持 UI-DESIGN-SPEC V1.1 的单一页面入口。
   * “待安排”作为今日工作页面下的次级视图实现，不新增一级侧边栏导航；
   * 当天数据只来自共享的 Rust 权威快照。
   */
  type TodayView = 'today' | 'pending';

  let activeView = $state<TodayView>('today');
  /** 从「新增工作」进入待安排视图时自动打开创建对话框。 */
  let createRequested = $state(false);
  let sortHelpVisible = $state(false);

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
  const subtitle = $derived(
    activeView === 'today'
      ? `${formatBusinessDateWithWeekday(businessDate)} · 当前工作、待完成和已完成`
      : '创建工作后进入待安排；按状态找到离开待安排的工作并查看历史。'
  );

  let actionBusy = $state(false);
  let actionError = $state<WorkspaceFailure | null>(null);

  let switchOpen = $state(false);
  let switchSubmitting = $state(false);
  let switchError = $state<WorkspaceFailure | null>(null);

  let logOpen = $state(false);
  let logTarget = $state<{ readonly id: string; readonly title: string } | null>(null);
  let logSubmitting = $state(false);
  let logError = $state<WorkspaceFailure | null>(null);

  let detailOpen = $state(false);
  let detailWorkItemId = $state<string | null>(null);

  /** 安排日期对话框（计划行再次安排到其他日期）。 */
  let planDateOpen = $state(false);
  let planDateTarget = $state<{ readonly id: string; readonly title: string } | null>(null);
  let planDateSubmitting = $state(false);
  let planDateError = $state<WorkspaceFailure | null>(null);

  function reload(): void {
    void workspace.load(snapshot === null);
  }

  function selectView(view: TodayView): void {
    if (activeView === view) {
      return;
    }
    createRequested = false;
    activeView = view;
    if (view === 'today') {
      // 待安排视图可能刚创建/安排过工作，进入今日视图时刷新权威快照。
      void workspace.refresh();
    }
  }

  function openCreate(): void {
    createRequested = true;
    activeView = 'pending';
  }

  async function reorderToday(itemIds: string[]): Promise<void> {
    if (actionBusy) {
      return;
    }
    actionBusy = true;
    actionError = null;
    try {
      const result = await workspace.runCommand(() => reorderDailyPlan(businessDate, itemIds));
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

  function openLog(workItemId: string, title: string): void {
    if (logSubmitting) {
      return;
    }
    logError = null;
    logTarget = { id: workItemId, title };
    logOpen = true;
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

  function openPlanDate(workItemId: string): void {
    if (planDateSubmitting) {
      return;
    }
    const target = snapshot?.todayPlan.find((item) => item.workItemId === workItemId) ?? null;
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

  /** 再次安排日期：成功后用 Rust 返回的新快照刷新今日与未来 7 天。 */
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
  <title>今日工作 · WorkManager</title>
</svelte:head>

<section class="today-page" data-workspace-page={activeView === 'today' ? 'today' : undefined}>
  <PageHeader title="今日工作" {subtitle}>
    {#snippet actions()}
      {#if activeView === 'today'}
        <Button
          variant="secondary"
          actionName="toggle-reorder-help"
          onclick={() => {
            sortHelpVisible = !sortHelpVisible;
          }}
        >
          调整顺序
        </Button>
        <Button actionName="create-work-item" onclick={openCreate}>新增工作</Button>
      {/if}
    {/snippet}
  </PageHeader>

  <div class="view-switcher" role="group" aria-label="今日工作视图切换">
    <button
      type="button"
      class="view-option"
      data-today-view="today"
      aria-pressed={activeView === 'today'}
      onclick={() => selectView('today')}
    >
      今日工作
    </button>
    <button
      type="button"
      class="view-option"
      data-today-view="pending"
      aria-pressed={activeView === 'pending'}
      onclick={() => selectView('pending')}
    >
      待安排
    </button>
  </div>

  {#if activeView === 'pending'}
    <PendingWorkItemsView {businessDate} openCreateOnMount={createRequested} />
  {:else if loading && snapshot === null}
    <div class="loading-panel" role="status" aria-live="polite">
      <span class="spinner" aria-hidden="true"></span>
      <span>正在读取今日工作…</span>
    </div>
  {:else if snapshot === null}
    <div class="error-panel" role="alert">
      <div class="error-body">
        <p class="error-title">今日工作加载失败</p>
        <p class="error-message">{failure?.message ?? '暂时无法读取今日工作数据，请重试。'}</p>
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
          <p class="error-title">操作失败，今日顺序和当前工作未被修改</p>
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

    {#if sortHelpVisible}
      <p class="sort-help" role="note">
        鼠标拖动行首把手调整顺序；聚焦行内按钮后按 Alt+↑/↓，或使用「上移 / 下移」按钮。只调整今天的
        执行顺序，不影响其他日期和全局优先级。
      </p>
    {/if}

    <CurrentWorkPanel
      currentWork={currentWork}
      busy={actionBusy || switchSubmitting || logSubmitting}
      onSwitch={openSwitch}
      onSkip={() => void skipCurrent()}
      onLogProgress={(workItemId) => openLog(workItemId, currentWork?.title ?? '')}
    />

    <section class="today-section" aria-labelledby="today-todo-heading">
      <div class="section-header">
        <h2 id="today-todo-heading">待完成</h2>
        <span class="section-count">共 {todayTodo.length} 项</span>
      </div>
      <PlanDayList
        date={businessDate}
        items={snapshot?.todayPlan ?? []}
        hiddenWorkItemId={currentWork?.id ?? null}
        busy={actionBusy}
        emptyText="当前没有待完成的工作。可以在「待安排」中把工作安排到今天。"
        onReorder={(itemIds) => void reorderToday(itemIds)}
        onStart={(workItemId) => void startWork(workItemId)}
        onPlanDate={(workItemId) => openPlanDate(workItemId)}
        onOpen={openDetail}
      />
    </section>

    <div class="today-section">
      <CompletedTodayList
        items={completedToday}
        title="已完成"
        emptyText="今天还没有已完成的工作。"
        onOpen={openDetail}
      />
    </div>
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
  .today-page {
    min-width: 0;
  }

  .view-switcher {
    display: inline-flex;
    gap: var(--space-1);
    margin-bottom: var(--space-4);
    padding: 3px;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .view-option {
    min-height: 30px;
    padding: 5px 14px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .view-option:hover {
    color: var(--color-text-primary);
  }

  .view-option[aria-pressed='true'] {
    background-color: var(--color-surface);
    color: var(--color-accent-strong);
  }

  .view-option:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
  }

  .sort-help {
    margin-bottom: var(--space-4);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-accent-soft-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-accent-soft);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .today-section {
    margin-top: var(--space-5);
  }

  .section-header {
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

  .section-count {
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
    animation: today-spin 0.8s linear infinite;
  }

  @keyframes today-spin {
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
