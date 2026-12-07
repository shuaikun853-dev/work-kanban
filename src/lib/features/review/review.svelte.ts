/**
 * M3 复盘 store（Svelte 5 runes 模块）。
 *
 * - 只缓存 Rust Core 返回的只读快照；成功后才替换，失败保留旧快照并记录稳定错误码；
 * - 写命令按发出顺序串行执行，晚到的旧写结果不覆盖已应用的新结果；
 * - 不写 localStorage / IndexedDB；
 * - 提醒横幅只保存通用计数，不保存工作标题、项目或客户信息；
 * - 托盘“立即复盘”只设置一次性打开请求，由工作总览消费。
 */

import { ReviewIpcError, getReviewSnapshot } from '../../bridge/review';
import type { ReviewSnapshotDto } from '../../contracts/review';

/** 页面可展示的稳定失败信息。 */
export interface ReviewFailure {
  readonly code: string;
  readonly message: string;
}

export interface ReviewCommandResult {
  readonly ok: boolean;
  readonly applied: boolean;
  readonly failure: ReviewFailure | null;
}

export function toReviewFailure(cause: unknown): ReviewFailure {
  if (cause instanceof ReviewIpcError) {
    return { code: cause.code, message: cause.message };
  }
  if (cause instanceof Error && cause.message.trim().length > 0) {
    return { code: 'frontend-unexpected-error', message: cause.message };
  }
  return {
    code: 'frontend-unexpected-error',
    message: '处理复盘请求时发生未知异常，请重试。'
  };
}

export function createReviewStore() {
  let snapshot = $state<ReviewSnapshotDto | null>(null);
  let loading = $state(false);
  let failure = $state<ReviewFailure | null>(null);
  let commandFailure = $state<ReviewFailure | null>(null);
  let reminderVisible = $state(false);
  let reminderCount = $state(0);
  let openRequested = $state(false);
  /** 用户关闭横幅时对应的最后提醒时间；同一提醒不在刷新后重复弹出。 */
  let dismissedReminderAt: string | null = null;

  function applyReminderState(next: ReviewSnapshotDto): void {
    if (next.pendingReviewCount === 0) {
      reminderVisible = false;
      dismissedReminderAt = null;
      return;
    }
    if (next.reminderActive && next.reminderLastSentAt !== dismissedReminderAt) {
      reminderCount = next.pendingReviewCount;
      reminderVisible = true;
    }
  }

  let requestSequence = 0;
  let appliedReadSequence = 0;
  let appliedWriteSequence = 0;
  let writeGeneration = 0;
  let writeChain: Promise<void> = Promise.resolve();

  function beginRequest(): number {
    requestSequence += 1;
    return requestSequence;
  }

  async function load(showLoading: boolean = snapshot === null): Promise<boolean> {
    const sequence = beginRequest();
    const generation = writeGeneration;
    if (showLoading) {
      loading = true;
    }
    failure = null;
    try {
      const next = await getReviewSnapshot();
      if (generation !== writeGeneration || sequence <= appliedReadSequence) {
        return false;
      }
      appliedReadSequence = sequence;
      snapshot = next;
      commandFailure = null;
      applyReminderState(next);
      return true;
    } catch (cause: unknown) {
      failure = toReviewFailure(cause);
      return false;
    } finally {
      loading = false;
    }
  }

  async function refresh(): Promise<boolean> {
    return load(false);
  }

  async function runCommand(
    action: () => Promise<ReviewSnapshotDto>
  ): Promise<ReviewCommandResult> {
    const sequence = beginRequest();
    commandFailure = null;
    const execution = writeChain.then(() => action());
    writeChain = execution.then(
      () => undefined,
      () => undefined
    );
    try {
      const next = await execution;
      if (sequence <= appliedWriteSequence) {
        return { ok: true, applied: false, failure: null };
      }
      appliedWriteSequence = sequence;
      writeGeneration += 1;
      snapshot = next;
      failure = null;
      applyReminderState(next);
      return { ok: true, applied: true, failure: null };
    } catch (cause: unknown) {
      return { ok: false, applied: false, failure: toReviewFailure(cause) };
    }
  }

  async function runMutation(action: () => Promise<ReviewSnapshotDto>): Promise<boolean> {
    const result = await runCommand(action);
    if (!result.ok) {
      commandFailure = result.failure;
      return false;
    }
    return true;
  }

  function showReminder(pendingReviewCount: number): void {
    reminderCount = pendingReviewCount;
    reminderVisible = true;
  }

  function dismissReminder(): void {
    reminderVisible = false;
    dismissedReminderAt = snapshot?.reminderLastSentAt ?? null;
  }

  function requestOpenReview(): void {
    openRequested = true;
  }

  function consumeOpenReviewRequest(): boolean {
    if (!openRequested) {
      return false;
    }
    openRequested = false;
    return true;
  }

  function clearCommandFailure(): void {
    commandFailure = null;
  }

  return {
    get snapshot() {
      return snapshot;
    },
    get loading() {
      return loading;
    },
    get failure() {
      return failure;
    },
    get commandFailure() {
      return commandFailure;
    },
    get reminderVisible() {
      return reminderVisible;
    },
    get reminderCount() {
      return reminderCount;
    },
    get openRequested() {
      return openRequested;
    },
    load,
    refresh,
    runCommand,
    runMutation,
    showReminder,
    dismissReminder,
    requestOpenReview,
    consumeOpenReviewRequest,
    clearCommandFailure
  };
}

export type ReviewStore = ReturnType<typeof createReviewStore>;

/** 应用内共享的唯一复盘 store。 */
export const review = createReviewStore();
