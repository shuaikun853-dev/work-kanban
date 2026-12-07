<script lang="ts">
  import type { CurrentWorkDto } from '../../contracts/dailyWork';
  import { formatBeijingTime } from '../../presentation/healthFormat';
  import { workItemStatusLabel } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';

  interface Props {
    /** 唯一当前工作；`null` = 没有设置当前工作。 */
    currentWork: CurrentWorkDto | null;
    /** 开始/跳过/记录进度任一命令进行中。 */
    busy?: boolean;
    onSwitch: () => void;
    onSkip: () => void;
    onLogProgress: (workItemId: string) => void;
  }

  let { currentWork, busy = false, onSwitch, onSkip, onLogProgress }: Props = $props();

  const projectLabel = $derived(currentWork?.projectName ?? '未归属项目');
</script>

<section
  class="current-work"
  class:current-work--empty={currentWork === null}
  aria-labelledby="current-work-heading"
  data-current-work
  data-current-work-id={currentWork?.id ?? ''}
  aria-busy={busy}
>
  <div class="current-work-main">
    <p class="current-work-label" id="current-work-heading">当前工作</p>
    {#if currentWork}
      <h2 class="current-work-title" title={currentWork.title}>{currentWork.title}</h2>
      <p class="current-work-meta">
        <span>{projectLabel}</span>
        <span class="status-chip">{workItemStatusLabel(currentWork.lifecycleStatus)}</span>
        <span class="current-work-time">切换于 {formatBeijingTime(currentWork.changedAt)}</span>
      </p>
    {:else}
      <p class="current-work-empty">
        还没有当前工作。可以从今天待完成列表开始一项，或点「切换工作」选择一项。
      </p>
    {/if}
  </div>

  <div class="current-work-actions">
    <Button variant="secondary" size="sm" disabled={busy} actionName="switch-work" onclick={onSwitch}>
      切换工作
    </Button>
    {#if currentWork}
      <Button variant="secondary" size="sm" disabled={busy} actionName="skip-work" onclick={onSkip}>
        暂时跳过
      </Button>
      <Button
        size="sm"
        disabled={busy}
        actionName="log-progress"
        onclick={() => onLogProgress(currentWork.id)}
      >
        记录进度
      </Button>
    {/if}
  </div>
</section>

<style>
  .current-work {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-5);
    padding: var(--space-5);
    border: 1px solid var(--color-accent-soft-border);
    border-radius: var(--radius-xl);
    background-color: var(--color-accent-soft);
  }

  .current-work--empty {
    border-color: var(--color-divider);
    background-color: var(--color-surface);
  }

  .current-work-main {
    min-width: 0;
  }

  .current-work-label {
    color: var(--color-accent-strong);
    font-size: var(--font-size-caption);
    font-weight: 700;
    letter-spacing: 0.04em;
  }

  .current-work-title {
    margin-top: var(--space-1);
    overflow: hidden;
    color: var(--color-text-primary);
    font-size: var(--font-size-section-title);
    font-weight: 700;
    line-height: 1.35;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .current-work-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .current-work-time {
    color: var(--color-text-secondary);
  }

  .status-chip {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--color-surface);
    color: var(--color-accent-strong);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .current-work-empty {
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .current-work-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
</style>
