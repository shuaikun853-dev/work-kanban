<script lang="ts">
  import { onMount } from 'svelte';

  import { isTauri } from '@tauri-apps/api/core';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';

  const currentWindow = getCurrentWindow();

  let desktopRuntime = $state(false);
  let maximized = $state(false);
  let actionError = $state('');

  async function refreshMaximizedState(): Promise<void> {
    if (!desktopRuntime) {
      return;
    }

    try {
      maximized = await currentWindow.isMaximized();
    } catch {
      actionError = '无法读取当前窗口状态。';
    }
  }

  async function runWindowAction(
    action: () => Promise<void>,
    refreshState = true
  ): Promise<void> {
    actionError = '';

    try {
      await action();
      if (refreshState) {
        await refreshMaximizedState();
      }
    } catch {
      actionError = '窗口操作失败，请重试或重新启动 WorkManager。';
    }
  }

  function closeWindow(): void {
    void runWindowAction(() => currentWindow.close(), false);
  }

  function minimizeWindow(): void {
    void runWindowAction(() => currentWindow.minimize(), false);
  }

  function toggleMaximize(): void {
    void runWindowAction(() => currentWindow.toggleMaximize());
  }

  /**
   * 无边框窗口使用 Tauri 原生拖动 API。
   * 双击非按钮区域时切换最大化；按钮自身不会触发拖动。
   */
  function handleTitlebarMouseDown(event: MouseEvent): void {
    if (!desktopRuntime || event.button !== 0) {
      return;
    }

    if (event.target instanceof Element && event.target.closest('button')) {
      return;
    }

    if (event.detail === 2) {
      toggleMaximize();
      return;
    }

    void currentWindow.startDragging().catch(() => {
      actionError = '无法拖动 WorkManager 窗口。';
    });
  }

  /** 工具栏内支持左右方向键在三个窗口控制按钮之间移动焦点。 */
  function handleTitlebarKeyDown(event: KeyboardEvent): void {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') {
      return;
    }

    const controls = Array.from(
      (event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>(
        '.window-control:not(:disabled)'
      )
    );
    const currentIndex = controls.findIndex((control) => control === document.activeElement);

    if (currentIndex < 0 || controls.length === 0) {
      return;
    }

    event.preventDefault();
    const direction = event.key === 'ArrowRight' ? 1 : -1;
    const nextIndex = (currentIndex + direction + controls.length) % controls.length;
    controls[nextIndex]?.focus();
  }

  onMount(() => {
    if (!isTauri()) {
      return;
    }

    desktopRuntime = true;

    let disposed = false;
    let unlistenResize: UnlistenFn | undefined;

    void (async () => {
      await refreshMaximizedState();

      try {
        const unlisten = await currentWindow.onResized(() => {
          void refreshMaximizedState();
        });

        if (disposed) {
          unlisten();
        } else {
          unlistenResize = unlisten;
        }
      } catch {
        // 窗口按钮仍会在每次操作后刷新状态；监听器仅用于同步系统级缩放。
      }
    })();

    return () => {
      disposed = true;
      unlistenResize?.();
    };
  });
</script>

<div
  class="window-titlebar"
  role="toolbar"
  aria-label="WorkManager 窗口标题栏"
  aria-orientation="horizontal"
  tabindex="-1"
  onmousedown={handleTitlebarMouseDown}
  onkeydown={handleTitlebarKeyDown}
>
  <span class="window-titlebar__app-name">WorkManager</span>

  <div class="window-titlebar__controls" role="group" aria-label="窗口控制">
    <button
      class="window-control window-control--minimize"
      type="button"
      aria-label="最小化窗口"
      title="最小化"
      data-window-control="minimize"
      disabled={!desktopRuntime}
      onclick={minimizeWindow}
    >
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
        <path
          d="M3.5 8.5h9"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
        ></path>
      </svg>
    </button>

    <button
      class="window-control window-control--maximize"
      type="button"
      aria-label={maximized ? '还原窗口' : '最大化窗口'}
      title={maximized ? '还原' : '最大化'}
      data-window-control="maximize"
      data-window-maximized={maximized ? 'true' : 'false'}
      disabled={!desktopRuntime}
      onclick={toggleMaximize}
    >
      {#if maximized}
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
          <rect
            x="2.75"
            y="5.25"
            width="8"
            height="8"
            rx="0.5"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
          ></rect>
          <path
            d="M5.25 5.25V3.25c0-.28.22-.5.5-.5h7c.28 0 .5.22.5.5v7c0 .28-.22.5-.5.5h-2"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
          ></path>
        </svg>
      {:else}
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
          <rect
            x="3.25"
            y="3.25"
            width="9.5"
            height="9.5"
            rx="0.75"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
          ></rect>
        </svg>
      {/if}
    </button>

    <button
      class="window-control window-control--close"
      type="button"
      aria-label="关闭 WorkManager"
      title="关闭"
      data-window-control="close"
      disabled={!desktopRuntime}
      onclick={closeWindow}
    >
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
        <path
          d="M4.25 4.25l7.5 7.5M11.75 4.25l-7.5 7.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
        ></path>
      </svg>
    </button>
  </div>

  <span class="visually-hidden" role="status" aria-live="polite">{actionError}</span>
</div>

<style>
  .window-titlebar {
    position: sticky;
    top: 0;
    z-index: 20;
    display: flex;
    align-items: center;
    flex: 0 0 60px;
    height: 60px;
    min-height: 60px;
    padding: 0 var(--space-2) 0 var(--space-4);
    border-bottom: 1px solid var(--color-border);
    background-color: var(--color-titlebar);
    user-select: none;
    -webkit-user-select: none;
  }

  .window-titlebar__app-name {
    min-width: 0;
    overflow: hidden;
    color: var(--color-text-primary);
    font-size: var(--font-size-titlebar-title);
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .window-titlebar__controls {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    margin-left: auto;
  }

  .window-control {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 42px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-titlebar-control);
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .window-control:hover:not(:disabled) {
    background-color: var(--color-titlebar-control-hover-bg);
    color: var(--color-titlebar-control-hover-text);
  }

  .window-control:active:not(:disabled) {
    background-color: var(--color-titlebar-control-active-bg);
  }

  .window-control--close:hover:not(:disabled) {
    background-color: var(--color-titlebar-control-close-hover-bg);
    color: var(--color-titlebar-control-close-hover-text);
  }

  .window-control--close:active:not(:disabled) {
    background-color: var(--color-titlebar-control-close-active-bg);
    color: var(--color-titlebar-control-close-hover-text);
  }

  .window-control:focus-visible {
    outline: var(--focus-ring);
    outline-offset: -2px;
  }

  .window-control:disabled {
    cursor: default;
    opacity: 0.58;
  }

  @media (max-width: 900px) {
    .window-titlebar {
      padding-left: var(--space-3);
    }

    .window-control {
      width: 40px;
    }
  }
</style>
