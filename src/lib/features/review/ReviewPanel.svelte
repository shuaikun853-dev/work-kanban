<script lang="ts">
  import {
    formatBusinessDateWithWeekday,
    formatBusinessMonthDay
  } from '../../presentation/businessDate';
  import { formatBeijingClockTime } from '../../presentation/reminderTime';
  import type { ReviewSnapshotDto } from '../../contracts/review';
  import Button from '../../ui/components/Button.svelte';
  import type { ReviewFailure } from './review.svelte';

  interface Props {
    snapshot: ReviewSnapshotDto | null;
    busy?: boolean;
    error?: ReviewFailure | null;
    onStartReview: (workDate: string) => void;
    onRecordArrival: () => void;
    onOpenSettings?: () => void;
  }

  let {
    snapshot,
    busy = false,
    error = null,
    onStartReview,
    onRecordArrival,
    onOpenSettings
  }: Props = $props();

  const activeReview = $derived(snapshot?.activeReview ?? null);
  const attendance = $derived(snapshot?.todayAttendance ?? null);
  const workStartTime = $derived(snapshot?.workStartTime ?? null);
  const previousWorkday = $derived(snapshot?.previousWorkday ?? '');
  const pendingReviewCount = $derived(snapshot?.pendingReviewCount ?? 0);
  const progressText = $derived(
    activeReview === null
      ? ''
      : activeReview.planItemCount === 0
        ? '尚无计划项'
        : `已确认 ${activeReview.confirmedCount} / ${activeReview.planItemCount} 项`
  );
</script>

<section class="review-panel" data-review-panel data-review-status={activeReview?.status ?? 'none'}>
  <div class="review-heading">
    <div class="review-title">
      <h2>上个工作日复盘</h2>
      {#if previousWorkday !== ''}
        <span class="review-date">{formatBusinessDateWithWeekday(previousWorkday)}</span>
      {/if}
    </div>
    {#if activeReview !== null}
      <span class="review-badge" data-review-badge>
        {activeReview.status === 'pending' ? '待复盘' : '继续复盘'} · {progressText}
      </span>
    {/if}
  </div>

  <div class="attendance-row" data-attendance>
    <div class="attendance-copy">
      <span class="attendance-label">上班时间</span>
      {#if workStartTime === null}
        <span class="attendance-value attendance-value--muted">未设置（复盘提醒未启用）</span>
        {#if onOpenSettings}
          <button class="text-action" type="button" data-action="open-settings" onclick={onOpenSettings}>
            去设置
          </button>
        {/if}
      {:else}
        <span class="attendance-value">计划 {workStartTime}</span>
      {/if}
    </div>
    <div class="attendance-copy">
      <span class="attendance-label">到岗</span>
      {#if attendance === null}
        <span class="attendance-value attendance-value--muted">今日未记录</span>
        <Button
          variant="secondary"
          size="sm"
          actionName="record-arrival"
          disabled={busy}
          onclick={onRecordArrival}
        >
          我已到工位
        </Button>
      {:else}
        <span class="attendance-value" data-attendance-actual>
          实际 {formatBeijingClockTime(attendance.actualArrivalAt)}
        </span>
        {#if attendance.plannedStartAt !== null}
          <span class="attendance-note">
            计划 {formatBeijingClockTime(attendance.plannedStartAt)}
          </span>
        {:else}
          <span class="attendance-note">计划时间未设置</span>
        {/if}
      {/if}
    </div>
  </div>

  {#if error !== null}
    <div class="review-error" role="alert">
      <span>{error.message}</span>
      <span class="review-error-code">错误码：{error.code}</span>
    </div>
  {/if}

  <div class="review-body">
    {#if activeReview !== null}
      <p class="review-description">
        {#if activeReview.status === 'pending'}
          {#if activeReview.planItemCount === 0}
            上个工作日没有计划；可以补录计划外工作，或确认“昨天没有工作”。
          {:else}
            读取上个工作日的真实计划，逐项确认后完成复盘。
          {/if}
        {:else}
          上次确认的内容已保存，将从第一个未确认项继续。
        {/if}
      </p>
      {#if pendingReviewCount > 1}
        <p class="review-backlog">
          还有 {pendingReviewCount} 个工作日未复盘，优先处理最早的
          {formatBusinessMonthDay(activeReview.workDate)}。
        </p>
      {/if}
      <Button
        variant="primary"
        actionName="start-review"
        disabled={busy}
        onclick={() => onStartReview(activeReview.workDate)}
      >
        {activeReview.status === 'pending' ? '开始复盘' : '继续复盘'}
      </Button>
    {:else if snapshot?.todayIsWorkday === true}
      <p class="review-description">上个工作日没有需要复盘的计划。</p>
      {#if snapshot.canStartPreviousReview}
        <p class="review-backfill-hint">
          可以主动开始一次空复盘，补录计划外完成的工作，或确认“昨天没有工作”。
        </p>
        <Button
          variant="secondary"
          actionName="start-empty-review"
          disabled={busy}
          onclick={() => onStartReview(previousWorkday)}
        >
          开始空复盘
        </Button>
      {/if}
    {:else}
      <p class="review-description">今天是休息日，不生成复盘，也不发送复盘提醒。</p>
    {/if}
  </div>
</section>

<style>
  .review-panel {
    margin-top: var(--space-5);
    padding: var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
  }

  .review-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .review-title {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
  }

  h2 {
    color: var(--color-text-primary);
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .review-date {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .review-badge {
    padding: 3px 10px;
    border: 1px solid var(--color-accent-soft-border);
    border-radius: var(--radius-pill);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .attendance-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4) var(--space-6);
    padding: var(--space-3);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .attendance-copy {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .attendance-label {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .attendance-value {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .attendance-value--muted {
    color: var(--color-text-secondary);
    font-weight: 500;
  }

  .attendance-note {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .text-action {
    padding: 0;
    border: none;
    background: none;
    color: var(--color-accent);
    font-size: var(--font-size-caption);
    font-weight: 600;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .review-body {
    margin-top: var(--space-3);
  }

  .review-description {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .review-backlog {
    margin-top: var(--space-1);
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
  }

  .review-backfill-hint {
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    line-height: 1.6;
  }

  .review-body :global(.button) {
    margin-top: var(--space-3);
  }

  .review-error {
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

  .review-error-code {
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
  }
</style>
