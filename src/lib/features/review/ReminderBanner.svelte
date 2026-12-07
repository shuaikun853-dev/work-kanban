<script lang="ts">
  interface Props {
    visible: boolean;
    pendingCount: number;
    onOpen: () => void;
    onDismiss: () => void;
  }

  let { visible, pendingCount, onOpen, onDismiss }: Props = $props();
</script>

{#if visible}
  <aside class="reminder-banner" role="status" aria-live="polite" data-reminder-banner>
    <div class="reminder-copy">
      <p class="reminder-title">有一项上一工作日复盘待处理</p>
      <p class="reminder-detail">
        {#if pendingCount > 1}
          共有 {pendingCount} 个工作日未复盘，优先处理最早的一个。
        {:else}
          从工作总览进入复盘，逐项确认即可停止提醒。
        {/if}
      </p>
    </div>
    <div class="reminder-actions">
      <button class="reminder-open" type="button" data-action="open-reminder-review" onclick={onOpen}>
        去复盘
      </button>
      <button class="reminder-dismiss" type="button" aria-label="关闭提醒横幅" onclick={onDismiss}>
        ×
      </button>
    </div>
  </aside>
{/if}

<style>
  .reminder-banner {
    position: fixed;
    right: var(--space-5);
    bottom: var(--space-5);
    z-index: 40;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    width: min(420px, calc(100vw - 32px));
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--color-accent-soft-border);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-dialog);
  }

  .reminder-copy {
    flex: 1 1 240px;
    min-width: 0;
  }

  .reminder-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-item-title);
    font-weight: 600;
  }

  .reminder-detail {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    line-height: 1.5;
  }

  .reminder-actions {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .reminder-open {
    min-height: 32px;
    padding: 5px 12px;
    border: 1px solid var(--color-accent);
    border-radius: var(--radius-md);
    background-color: var(--color-accent);
    color: var(--color-text-inverse);
    font-size: var(--font-size-caption);
    font-weight: 600;
    cursor: pointer;
  }

  .reminder-open:hover {
    border-color: var(--color-accent-strong);
    background-color: var(--color-accent-strong);
  }

  .reminder-dismiss {
    width: 30px;
    height: 30px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 18px;
    line-height: 1;
    cursor: pointer;
  }

  .reminder-dismiss:hover {
    background-color: var(--color-surface-muted);
    color: var(--color-text-primary);
  }
</style>
