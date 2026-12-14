<script lang="ts">
  import type { AttachmentDto } from '../../contracts/attachments';
  import Button from '../../ui/components/Button.svelte';

  interface AttachmentFailure {
    readonly code: string;
    readonly message: string;
  }

  interface Props {
    attachments: readonly AttachmentDto[];
    loading: boolean;
    loaded: boolean;
    busy: boolean;
    error: AttachmentFailure | null;
    onAdd: () => Promise<boolean>;
    onRelink: (attachmentId: string) => Promise<boolean>;
    onOpen: (attachmentId: string) => void;
    onRemove: (attachmentId: string) => void;
    onReload: () => void;
  }

  let { attachments, loading, loaded, busy, error, onAdd, onRelink, onOpen, onRemove, onReload }: Props =
    $props();

  /** 正在等待原生文件选择器的附件 ID；`null` 表示新增。 */
  let picking = $state<string | null>(null);

  async function addAttachment(): Promise<void> {
    if (busy || picking !== null || !loaded) {
      return;
    }
    picking = '';
    try {
      await onAdd();
    } finally {
      picking = null;
    }
  }

  async function relink(attachmentId: string): Promise<void> {
    if (busy || picking !== null) {
      return;
    }
    picking = attachmentId;
    try {
      await onRelink(attachmentId);
    } finally {
      picking = null;
    }
  }
</script>

<section class="attachments" aria-labelledby="attachment-section-title" data-attachment-section>
  <div class="attachments-header">
    <h3 id="attachment-section-title" class="attachments-title">附件</h3>
    <Button
      type="button"
      size="sm"
      variant="secondary"
      actionName="add-attachment"
      loading={picking === ''}
      disabled={busy || !loaded}
      onclick={() => void addAttachment()}
    >
      添加附件
    </Button>
  </div>
  <p class="attachments-hint">
    只保存原始文件路径和展示名，不复制、不读取、不上传文件内容；解除关联和档案清理都不会删除磁盘文件。
  </p>

  {#if loading}
    <p class="field-hint" role="status" data-attachment-loading>正在读取附件路径…</p>
  {:else if error}
    <div class="attachments-error" role="alert" data-attachment-error>
      <p>{error.message}</p>
      <p class="attachments-error-code">错误码：{error.code}</p>
      <Button type="button" size="sm" variant="secondary" onclick={onReload}>重读附件</Button>
    </div>
  {:else if !loaded}
    <div class="attachments-retry">
      <Button type="button" size="sm" variant="secondary" onclick={onReload}>重读附件</Button>
    </div>
  {:else if attachments.length === 0}
    <p class="field-hint" data-attachment-empty>还没有关联附件。</p>
  {:else}
    <ul class="attachment-list" data-attachment-list>
      {#each attachments as attachment (attachment.id)}
        <li
          class="attachment-item"
          data-attachment-id={attachment.id}
          data-attachment-missing={attachment.exists ? 'false' : 'true'}
        >
          <div class="attachment-copy">
            <p class="attachment-name">
              {attachment.displayName}
              {#if !attachment.exists}
                <span class="attachment-badge" data-attachment-missing-badge>路径失效</span>
              {/if}
            </p>
            <p class="attachment-path">{attachment.originalPath}</p>
            {#if !attachment.exists}
              <p class="attachment-warning">原始文件已不存在。可重新选择文件更新关联；旧文件不会被删除或重建。</p>
            {/if}
          </div>
          <div class="attachment-actions">
            <Button
              type="button"
              size="sm"
              variant="secondary"
              actionName="open-attachment"
              disabled={busy || picking !== null}
              onclick={() => onOpen(attachment.id)}
            >
              打开
            </Button>
            <Button
              type="button"
              size="sm"
              variant="secondary"
              actionName="relink-attachment"
              loading={picking === attachment.id}
              disabled={busy || picking !== null}
              onclick={() => void relink(attachment.id)}
            >
              重新选择
            </Button>
            <Button
              type="button"
              size="sm"
              variant="danger"
              actionName="remove-attachment"
              disabled={busy || picking !== null}
              onclick={() => onRemove(attachment.id)}
            >
              解除关联
            </Button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .attachments {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-divider);
  }

  .attachments-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .attachments-title {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
  }

  .attachments-hint {
    margin-top: 4px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    line-height: 1.6;
  }

  .attachment-list {
    margin: var(--space-2) 0 0;
    padding: 0;
    list-style: none;
  }

  .attachment-item {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .attachment-item + .attachment-item {
    margin-top: var(--space-2);
  }

  .attachment-copy {
    flex: 1 1 260px;
    min-width: 0;
  }

  .attachment-name {
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .attachment-badge {
    margin-left: var(--space-1);
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .attachment-path {
    margin-top: 2px;
    color: var(--color-code-text);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .attachment-warning {
    margin-top: var(--space-1);
    color: var(--color-warning-text);
    font-size: var(--font-size-caption);
    line-height: 1.6;
  }

  .attachment-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .attachments-error {
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-caption);
  }

  .attachments-error-code {
    margin: var(--space-1) 0 var(--space-2);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .attachments-retry {
    margin-top: var(--space-2);
  }

  .field-hint {
    margin-top: 6px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }
</style>
