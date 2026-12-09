<script lang="ts">
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';

  import AppShell from './app/AppShell.svelte';
  import type { PageId, PrimaryPageId } from './app/navigation';
  import CalendarPage from './lib/features/calendar/CalendarPage.svelte';
  import DiagnosticsPage from './lib/features/diagnostics/DiagnosticsPage.svelte';
  import OverviewPage from './lib/features/overview/OverviewPage.svelte';
  import PlaceholderPage from './lib/features/placeholder/PlaceholderPage.svelte';
  import ProjectsPage from './lib/features/projects/ProjectsPage.svelte';
  import ReminderBanner from './lib/features/review/ReminderBanner.svelte';
  import { review } from './lib/features/review/review.svelte';
  import SettingsPage from './lib/features/settings/SettingsPage.svelte';
  import TodayPage from './lib/features/today/TodayPage.svelte';
  import UpcomingPage from './lib/features/upcoming/UpcomingPage.svelte';

  /**
   * 应用级组合入口：只负责当前页面切换与托盘/提醒事件的全局接线。
   * 页面业务状态、数据加载与命令调用属于各 Feature 页面容器；
   * Rust Core 是业务状态的唯一权威来源。
   */
  let activePage = $state<PageId>('overview');

  function navigate(page: PrimaryPageId): void {
    activePage = page;
  }

  function openReviewFromNotice(): void {
    activePage = 'overview';
    review.dismissReminder();
    review.requestOpenReview();
  }

  onMount(() => {
    if (!isTauri()) {
      return;
    }
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    void (async () => {
      try {
        const reminder = await listen<{ pendingReviewCount: number }>(
          'review-reminder',
          (event) => {
            const count = event.payload?.pendingReviewCount;
            review.showReminder(typeof count === 'number' ? count : 1);
            void review.refresh();
          }
        );
        if (disposed) {
          reminder();
        } else {
          unlisteners.push(reminder);
        }

        const openReview = await listen('open-review', () => {
          activePage = 'overview';
          void review.refresh();
          review.requestOpenReview();
        });
        if (disposed) {
          openReview();
        } else {
          unlisteners.push(openReview);
        }

        const updated = await listen('review-updated', () => {
          void review.refresh();
        });
        if (disposed) {
          updated();
        } else {
          unlisteners.push(updated);
        }
      } catch {
        // 事件通道不可用时仍可手动操作；不伪造提醒状态。
      }
    })();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  });
</script>

<svelte:head>
  <title>WorkManager</title>
</svelte:head>

<AppShell {activePage} onNavigate={navigate}>
  {#if activePage === 'overview'}
    <OverviewPage
      onOpenToday={() => {
        activePage = 'today';
      }}
      onOpenSettings={() => {
        activePage = 'settings';
      }}
    />
  {:else if activePage === 'today'}
    <TodayPage />
  {:else if activePage === 'upcoming'}
    <UpcomingPage />
  {:else if activePage === 'history'}
    <PlaceholderPage title="历史记录" description="历史工作、每日执行情况和进度" />
  {:else if activePage === 'reports'}
    <PlaceholderPage title="报告" description="日报、周报和月报" />
  {:else if activePage === 'settings'}
    <SettingsPage
      onOpenProjects={() => {
        activePage = 'projects';
      }}
      onOpenDiagnostics={() => {
        activePage = 'diagnostics';
      }}
      onOpenCalendar={() => {
        activePage = 'calendar';
      }}
    />
  {:else if activePage === 'projects'}
    <ProjectsPage />
  {:else if activePage === 'diagnostics'}
    <DiagnosticsPage />
  {:else if activePage === 'calendar'}
    <CalendarPage
      onBack={() => {
        activePage = 'settings';
      }}
    />
  {/if}
</AppShell>

<ReminderBanner
  visible={review.reminderVisible}
  pendingCount={review.reminderCount}
  onOpen={openReviewFromNotice}
  onDismiss={() => review.dismissReminder()}
/>
