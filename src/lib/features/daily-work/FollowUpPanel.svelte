<script lang="ts">
  import type { FollowUpItemDto } from '../../contracts/dailyWork';
  import { formatBeijingTime } from '../../presentation/healthFormat';
  import { isFinishedLifecycleStatus, workItemStatusLabel } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';

  interface Props {
    followUps: readonly FollowUpItemDto[];
    busy?: boolean;
    onBackfillProgress: (workItemId: string) => void;
    onResume: (workItemId: string) => void;
  }

  let { followUps, busy = false, onBackfillProgress, onResume }: Props = $props();
</script>

<section class="follow-ups" aria-labelledby="follow-up-heading" data-follow-up-list>
  <div class="follow-ups-header">
    <h2 id="follow-up-heading" class="follow-ups-title">待跟进</h2>
    <span class="follow-ups-count">共 {followUps.length} 项</span>
  </div>
  <p class="follow-ups-hint">这些工作被暂时跳过，需要补充当时处理结果；补录进度后会自动解决待补充记录。已完成或已放弃的工作仍保留在这里，可继续补录。</p>

  <ul class="follow-up-rows">
    {#each followUps as item (item.workItemId)}
      <li
        class="follow-up-row"
        data-follow-up-item-id={item.workItemId}
        aria-busy={busy}
      >
        <div class="follow-up-main">
          <p class="follow-up-title" title={item.title}>{item.title}</p>
          <p class="follow-up-meta">
            <span>{item.projectName ?? '未归属项目'}</span>
            <span class="status-chip">{workItemStatusLabel(item.lifecycleStatus)}</span>
            <span>最近跳过 {formatBeijingTime(item.lastSkippedAt)}</span>
            {#if item.pendingEventCount > 1}
              <span class="pending-chip">待补录 {item.pendingEventCount} 次</span>
            {/if}
          </p>
        </div>
        <div class="follow-up-actions">
          <Button
            variant="secondary"
            size="sm"
            disabled={busy}
            actionName="backfill-progress"
            onclick={() => onBackfillProgress(item.workItemId)}
          >
            补录进度
          </Button>
          {#if !isFinishedLifecycleStatus(item.lifecycleStatus)}
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              actionName="resume-work"
              onclick={() => onResume(item.workItemId)}
            >
              继续处理
            </Button>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
</section>

<style>
  .follow-ups {
    margin-top: var(--space-5);
  }

  .follow-ups-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
  }

  .follow-ups-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .follow-ups-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .follow-ups-hint {
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    line-height: 1.6;
  }

  .follow-up-rows {
    margin: var(--space-3) 0 0;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--color-warning-border);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    list-style: none;
  }

  .follow-up-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
  }

  .follow-up-row + .follow-up-row {
    border-top: 1px solid var(--color-divider-subtle);
  }

  .follow-up-main {
    min-width: 0;
  }

  .follow-up-title {
    overflow: hidden;
    color: var(--color-text-primary);
    font-size: var(--font-size-item-title);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .follow-up-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .status-chip {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .pending-chip {
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .follow-up-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
