/**
 * 每日工作页面共享的只读工作区快照 store（Svelte 5 runes 模块）。
 *
 * 职责边界（AGENTS.md 3.1 / UI-DESIGN-SPEC 5.1）：
 * - 只缓存 Rust Core 通过 `get_workspace_snapshot` 或写命令返回的**只读快照**；
 * - 提供统一的 `load` / `refresh`：成功后才替换快照，失败只记录稳定错误码，
 *   不构造、不推测、不伪造任何业务状态；
 * - 不写 localStorage / IndexedDB，不做前端业务状态持久化；
 * - 写命令成功时直接用 Rust 返回的新快照替换缓存（页面不得前端伪造状态）。
 *
 * 同一时刻只有一个页面挂载，因此使用模块级单例，让页面内多个区域（当前工作、
 * 待做、已完成、待跟进、待安排）读取同一份权威快照，避免各自维护副本。
 */

import { DailyWorkIpcError, getWorkspaceSnapshot } from '../../bridge/dailyWork';
import type { WorkspaceSnapshotDto } from '../../contracts/dailyWork';

/** 面向页面的稳定失败信息：稳定错误码 + 中文可读消息。 */
export interface WorkspaceFailure {
  readonly code: string;
  readonly message: string;
}

/** 把任意异常收敛为页面可展示的稳定错误码。 */
export function toWorkspaceFailure(cause: unknown): WorkspaceFailure {
  if (cause instanceof DailyWorkIpcError) {
    return { code: cause.code, message: cause.message };
  }
  if (cause instanceof Error && cause.message.trim().length > 0) {
    return { code: 'frontend-unexpected-error', message: cause.message };
  }
  return {
    code: 'frontend-unexpected-error',
    message: '处理每日工作请求时发生未知异常，请重试。'
  };
}

export function createWorkspaceStore() {
  let snapshot = $state<WorkspaceSnapshotDto | null>(null);
  let loading = $state(false);
  let failure = $state<WorkspaceFailure | null>(null);
  /** 非对话框写命令（开始、跳过、置顶、排序）失败时的页面级提示。 */
  let commandFailure = $state<WorkspaceFailure | null>(null);

  /**
   * 最小异步时序保护：每次读取/写入在发出时领取递增序号，只有序号大于已应用序号的
   * 结果才能替换快照。这样先发出但晚返回的旧读取不会覆盖之后已应用的切换/写命令结果
   * （例如延迟的“当前工作 A”读取响应不能在已切换到 B 后把 A 写回界面）。
   */
  let requestSequence = 0;
  let appliedSequence = 0;

  function beginRequest(): number {
    requestSequence += 1;
    return requestSequence;
  }

  /** 序号过期（已有更新的权威结果先到）时丢弃旧响应，保持当前快照。 */
  function applyIfNewest(sequence: number, next: WorkspaceSnapshotDto): boolean {
    if (sequence <= appliedSequence) {
      return false;
    }
    appliedSequence = sequence;
    snapshot = next;
    return true;
  }

  /**
   * 读取权威快照。
   *
   * `showLoading` 为 true 时显示整页加载态；已有快照的刷新保持旧内容可见，
   * 失败时只显示错误提示，不把旧数据当成最新数据。读取响应晚于更新的权威结果返回时丢弃。
   */
  async function load(showLoading: boolean = snapshot === null): Promise<boolean> {
    const sequence = beginRequest();
    if (showLoading) {
      loading = true;
    }
    failure = null;
    try {
      const next = await getWorkspaceSnapshot();
      if (!applyIfNewest(sequence, next)) {
        return false;
      }
      // 一次成功的权威读取视为已恢复一致：清掉上一次写命令遗留的页面级错误提示。
      commandFailure = null;
      return true;
    } catch (cause: unknown) {
      failure = toWorkspaceFailure(cause);
      return false;
    } finally {
      loading = false;
    }
  }

  /** 静默刷新：保留已有内容，仅在成功后替换快照。 */
  async function refresh(): Promise<boolean> {
    return load(false);
  }

  /**
   * 执行返回快照的写命令：成功后才用 Rust 返回的快照刷新缓存；
   * 失败时保留旧快照并记录稳定错误码。
   */
  async function runMutation(
    action: () => Promise<WorkspaceSnapshotDto>
  ): Promise<boolean> {
    const sequence = beginRequest();
    commandFailure = null;
    try {
      const next = await action();
      if (applyIfNewest(sequence, next)) {
        failure = null;
      }
      return true;
    } catch (cause: unknown) {
      commandFailure = toWorkspaceFailure(cause);
      return false;
    }
  }

  /** 直接采纳命令返回的权威快照（例如安排日期命令），并让进行中的旧读取失效。 */
  function applySnapshot(next: WorkspaceSnapshotDto): void {
    appliedSequence = beginRequest();
    snapshot = next;
    failure = null;
    commandFailure = null;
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
    load,
    refresh,
    /** 语义化别名：状态动作（完成/放弃/恢复）成功后刷新权威快照。 */
    refreshWorkspace: refresh,
    runMutation,
    applySnapshot,
    clearCommandFailure
  };
}

export type WorkspaceStore = ReturnType<typeof createWorkspaceStore>;

/** 应用内共享的唯一工作区快照 store（Rust Core 是唯一权威来源）。 */
export const workspace = createWorkspaceStore();
