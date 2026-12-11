<script lang="ts">
  import { onMount } from 'svelte';

  import {
    ReviewIpcError,
    getAppSettings,
    quitApp,
    setAutostart,
    setToastEnabled,
    setWorkStartTime
  } from '../../bridge/review';
  import type { AppSettingsDto } from '../../contracts/review';
  import Button from '../../ui/components/Button.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';
  import DataMaintenance from '../maintenance/DataMaintenance.svelte';
  import { review } from '../review/review.svelte';

  interface Props {
    onOpenProjects: () => void;
    onOpenDiagnostics: () => void;
    onOpenCalendar: () => void;
  }

  let { onOpenProjects, onOpenDiagnostics, onOpenCalendar }: Props = $props();

  let settings = $state<AppSettingsDto | null>(null);
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let actionMessage = $state<string | null>(null);
  let actionError = $state<string | null>(null);

  let timeInput = $state('');
  let savingTime = $state(false);
  let toastConfirmOpen = $state(false);
  let toastBusy = $state(false);
  let autostartBusy = $state(false);
  let quitBusy = $state(false);

  const timeInvalid = $derived(
    timeInput.trim().length > 0 && !/^(?:[01]\d|2[0-3]):[0-5]\d$/.test(timeInput.trim())
  );

  function describeFailure(cause: unknown): string {
    if (cause instanceof ReviewIpcError) {
      return `${cause.message}（错误码：${cause.code}）`;
    }
    return '操作失败，请重试。';
  }

  async function load(): Promise<void> {
    loading = true;
    loadError = null;
    try {
      settings = await getAppSettings();
      timeInput = settings.workStartTime ?? '';
    } catch (cause: unknown) {
      loadError = describeFailure(cause);
    } finally {
      loading = false;
    }
  }

  async function saveWorkStartTime(): Promise<void> {
    if (savingTime || timeInvalid) {
      return;
    }
    savingTime = true;
    actionError = null;
    actionMessage = null;
    try {
      const value = timeInput.trim();
      settings = await setWorkStartTime(value.length === 0 ? null : value);
      timeInput = settings.workStartTime ?? '';
      actionMessage =
        settings.workStartTime === null
          ? '已清除上班时间；复盘提醒不会启动。'
          : `已保存上班时间 ${settings.workStartTime}，复盘提醒从该时间开始。`;
      void review.refresh();
    } catch (cause: unknown) {
      actionError = describeFailure(cause);
    } finally {
      savingTime = false;
    }
  }

  async function clearWorkStartTime(): Promise<void> {
    if (savingTime) {
      return;
    }
    timeInput = '';
    await saveWorkStartTime();
  }

  async function enableToast(): Promise<void> {
    if (toastBusy) {
      return;
    }
    toastBusy = true;
    actionError = null;
    actionMessage = null;
    try {
      settings = await setToastEnabled(true);
      toastConfirmOpen = false;
      actionMessage = `已开启 Windows 系统通知；开始菜单快捷方式：${settings.toastShortcutPath}`;
    } catch (cause: unknown) {
      actionError = describeFailure(cause);
    } finally {
      toastBusy = false;
    }
  }

  async function disableToast(): Promise<void> {
    if (toastBusy) {
      return;
    }
    toastBusy = true;
    actionError = null;
    actionMessage = null;
    try {
      settings = await setToastEnabled(false);
      actionMessage = '已关闭 Windows 系统通知，并删除 WorkManager 创建的开始菜单快捷方式。';
    } catch (cause: unknown) {
      actionError = describeFailure(cause);
    } finally {
      toastBusy = false;
    }
  }

  async function toggleAutostart(): Promise<void> {
    if (autostartBusy || settings === null) {
      return;
    }
    autostartBusy = true;
    actionError = null;
    actionMessage = null;
    try {
      const target = !settings.autostartEnabled;
      settings = await setAutostart(target);
      actionMessage = target ? '已开启开机启动（仅当前用户）。' : '已关闭开机启动并清理注册项。';
    } catch (cause: unknown) {
      actionError = describeFailure(cause);
    } finally {
      autostartBusy = false;
    }
  }

  async function quitWorkManager(): Promise<void> {
    if (quitBusy) {
      return;
    }
    quitBusy = true;
    actionError = null;
    try {
      await quitApp();
    } catch (cause: unknown) {
      quitBusy = false;
      actionError = describeFailure(cause);
    }
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:head>
  <title>设置 · WorkManager</title>
</svelte:head>

<PageHeader title="设置" subtitle="复盘提醒、Windows 集成、工作日历、数据清理与备份" />

{#if loadError !== null}
  <div class="settings-error" role="alert">
    <span>{loadError}</span>
    <Button variant="secondary" size="sm" onclick={() => void load()}>重新加载</Button>
  </div>
{/if}

{#if actionError !== null}
  <div class="settings-error" role="alert">{actionError}</div>
{/if}
{#if actionMessage !== null}
  <div class="settings-message" role="status">{actionMessage}</div>
{/if}

<div class="settings-groups">
  <section class="settings-group" aria-labelledby="settings-review-heading">
    <h2 id="settings-review-heading" class="group-title">复盘与提醒</h2>

    <div class="setting-row">
      <div class="setting-copy">
        <p class="setting-name">上班时间</p>
        <p class="setting-description">
          复盘提醒从上班时间开始，每 5 分钟一次，18:30 截止。没有预填默认值；未设置时不会发送复盘提醒。
        </p>
      </div>
      <div class="setting-control">
        <input
          class="time-input"
          type="time"
          step="60"
          bind:value={timeInput}
          aria-label="上班时间"
          data-field="work-start-time"
        />
        <Button
          size="sm"
          actionName="save-work-start-time"
          loading={savingTime}
          disabled={timeInvalid || loading}
          onclick={() => void saveWorkStartTime()}
        >
          保存
        </Button>
        <Button
          variant="secondary"
          size="sm"
          actionName="clear-work-start-time"
          disabled={savingTime || loading || (settings?.workStartTime ?? null) === null}
          onclick={() => void clearWorkStartTime()}
        >
          清除
        </Button>
      </div>
    </div>
    {#if timeInvalid}
      <p class="inline-error" role="alert">上班时间格式无效，请使用 HH:mm（例如 09:00）。</p>
    {/if}
    <div class="setting-row setting-row--secondary">
      <div class="setting-copy">
        <p class="setting-name">提醒状态</p>
        <p class="setting-description">
          {#if settings?.workStartTime === null}
            当前未设置上班时间，复盘提醒不会启动。
          {:else if settings !== null}
            当前从 {settings.workStartTime} 开始提醒，18:30 停止；完成后立即停止。
          {:else}
            正在读取提醒设置…
          {/if}
        </p>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-copy">
        <p class="setting-name">Windows 系统通知（Toast）</p>
        <p class="setting-description">
          默认关闭，使用应用内提醒和托盘提示。开启前需确认将创建的开始菜单快捷方式路径与用途；
          开启后系统通知只显示通用提醒，不显示工作标题、项目或客户名称。
        </p>
        {#if settings?.toastEnabled === true}
          <p class="setting-path">快捷方式：{settings.toastShortcutPath}</p>
          <p class="setting-path">状态：已开启</p>
        {:else if toastConfirmOpen && settings !== null}
          <div class="toast-confirm" data-toast-disclosure>
            <p>开启后会创建以下开始菜单快捷方式：</p>
            <p class="setting-path">{settings.toastShortcutPath}</p>
            <p>
              用途：让 Windows 识别 WorkManager，并在复盘提醒时显示通用系统通知。关闭该设置时会删除此快捷方式。
            </p>
            <div class="confirm-actions">
              <Button size="sm" actionName="confirm-toast" loading={toastBusy} onclick={() => void enableToast()}>
                确认开启
              </Button>
              <Button
                variant="secondary"
                size="sm"
                actionName="cancel-toast"
                disabled={toastBusy}
                onclick={() => {
                  toastConfirmOpen = false;
                }}
              >
                取消
              </Button>
            </div>
          </div>
        {:else}
          <p class="setting-path">状态：关闭（未创建任何快捷方式）</p>
          <p class="setting-path">计划快捷方式路径：{settings?.toastShortcutPath ?? '读取中…'}</p>
        {/if}
      </div>
      <div class="setting-control">
        {#if settings?.toastEnabled === true}
          <Button
            variant="secondary"
            size="sm"
            actionName="disable-toast"
            loading={toastBusy}
            onclick={() => void disableToast()}
          >
            关闭并清理快捷方式
          </Button>
        {:else}
          <Button
            variant="secondary"
            size="sm"
            actionName="enable-toast"
            disabled={loading || settings === null}
            onclick={() => {
              toastConfirmOpen = true;
            }}
          >
            开启 Windows 系统通知
          </Button>
        {/if}
      </div>
    </div>
  </section>

  <section class="settings-group" aria-labelledby="settings-windows-heading">
    <h2 id="settings-windows-heading" class="group-title">Windows 集成</h2>
    <div class="setting-row">
      <div class="setting-copy">
        <p class="setting-name">开机启动</p>
        <p class="setting-description">
          仅写入当前用户启动项，不传任何业务参数；移动便携目录后，启动时会自动修复为当前 EXE 路径。
          默认关闭，由你手动开启。
        </p>
        {#if settings?.autostartCommand !== null && settings?.autostartCommand !== undefined}
          <p class="setting-path">当前启动项：{settings.autostartCommand}</p>
        {/if}
      </div>
      <div class="setting-control">
        <label class="switch-label">
          <input
            type="checkbox"
            checked={settings?.autostartEnabled ?? false}
            disabled={loading || autostartBusy || settings === null}
            data-field="autostart"
            onchange={() => void toggleAutostart()}
          />
          <span>{settings?.autostartEnabled === true ? '已开启开机启动' : '开机启动关闭'}</span>
        </label>
      </div>
    </div>
    <div class="setting-row" data-quit-row>
      <div class="setting-copy">
        <p class="setting-name">退出 WorkManager</p>
        <p class="setting-description">
          关闭窗口只会隐藏到托盘；这里会完全退出并停止后台提醒。下次启动后继续使用已保存数据。
        </p>
      </div>
      <Button
        variant="secondary"
        actionName="quit-app"
        disabled={quitBusy}
        loading={quitBusy}
        onclick={() => void quitWorkManager()}
      >
        退出 WorkManager
      </Button>
    </div>
  </section>

  <section class="settings-group" aria-labelledby="settings-calendar-heading">
    <h2 id="settings-calendar-heading" class="group-title">工作日历</h2>
    <div class="setting-row">
      <div class="setting-copy">
        <p class="setting-name">工作日历</p>
        <p class="setting-description">
          查看内置的法定节假日、官方调休和周末加班安排，并可为公司临时调整设置手动覆盖；
          手动覆盖优先级最高，清除后回到官方或默认推断。
        </p>
      </div>
      <Button variant="secondary" actionName="open-calendar" onclick={onOpenCalendar}>
        打开工作日历
      </Button>
    </div>
  </section>

  <section class="settings-group" aria-labelledby="settings-projects-heading">
    <h2 id="settings-projects-heading" class="group-title">项目管理</h2>
    <div class="setting-row">
      <div class="setting-copy">
        <p class="setting-name">项目</p>
        <p class="setting-description">
          创建、编辑和归档项目。归档只隐藏项目，不删除项目记录或已有工作历史。
        </p>
      </div>
      <Button variant="secondary" onclick={onOpenProjects}>打开项目管理</Button>
    </div>
  </section>

  <section class="settings-group" aria-labelledby="settings-diagnostics-heading">
    <h2 id="settings-diagnostics-heading" class="group-title">诊断</h2>
    <div class="setting-row">
      <div class="setting-copy">
        <p class="setting-name">数据库健康检查</p>
        <p class="setting-description">
          查看 SQLite 完整性、schema 版本、便携路径和已应用 migration；只读诊断，不修改业务数据。
        </p>
      </div>
      <Button variant="secondary" onclick={onOpenDiagnostics}>打开数据库诊断</Button>
    </div>
  </section>

  <DataMaintenance />
</div>

<style>
  .settings-groups {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    max-width: 820px;
  }

  .settings-group {
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    box-shadow: var(--shadow-card);
    overflow: hidden;
  }

  .group-title {
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--color-divider);
    background-color: var(--color-surface-muted);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 700;
    letter-spacing: 0.03em;
  }

  .setting-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-4);
  }

  .setting-row--secondary {
    padding-top: 0;
  }

  .setting-copy {
    flex: 1 1 360px;
    min-width: 0;
  }

  .setting-name {
    color: var(--color-text-primary);
    font-size: var(--font-size-item-title);
    font-weight: 600;
  }

  .setting-description {
    margin-top: 2px;
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .setting-path {
    margin-top: var(--space-1);
    color: var(--color-code-text);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
    overflow-wrap: anywhere;
  }

  .setting-control {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .time-input {
    min-height: 36px;
    padding: 6px 9px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--font-size-auxiliary);
  }

  .switch-label {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    cursor: pointer;
  }

  .switch-label input {
    width: 16px;
    height: 16px;
    accent-color: var(--color-accent);
  }

  .toast-confirm {
    margin-top: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--color-warning-border);
    border-radius: var(--radius-md);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
    font-size: var(--font-size-auxiliary);
    line-height: 1.6;
  }

  .toast-confirm .setting-path {
    color: var(--color-code-text);
  }

  .confirm-actions {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .inline-error {
    padding: 0 var(--space-4) var(--space-3);
    color: var(--color-danger-text);
    font-size: var(--font-size-caption);
  }

  .settings-error,
  .settings-message {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    max-width: 820px;
    margin-bottom: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    font-size: var(--font-size-auxiliary);
  }

  .settings-error {
    border: 1px solid var(--color-danger-border);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
  }

  .settings-message {
    border: 1px solid var(--color-success-border);
    background-color: var(--color-success-bg);
    color: var(--color-success-text);
  }
</style>
