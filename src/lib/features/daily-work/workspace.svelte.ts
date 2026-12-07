/**
 * 每日工作页面共享的只读工作区快照 store（Svelte 5 runes 模块）。
 *
 * 职责边界（AGENTS.md 3.1 / UI-DESIGN-SPEC 5.1）：
 * - 只缓存 Rust Core 通过 `get_workspace_snapshot` 或写命令返回的**只读快照**；
 * - 提供统一的 `load` / `refresh` / `runCommand`：成功后才替换快照，失败只记录稳定错误码，
 *   不构造、不推测、不伪造任何业务状态；
 * - 不写 localStorage / IndexedDB，不做前端业务状态持久化；
 * - 写命令成功时直接用 Rust 返回的新快照替换缓存（页面不得前端伪造状态）。
 *
 * 同一时刻只有一个页面挂载，因此使用模块级单例，让页面内多个区域（当前工作、
 * 待做、已完成、待跟进、待安排）读取同一份权威快照，避免各自维护副本。
 *
 * 异步时序规则（M2 独立复核修复 2）：
 * - 读取和写入在发出时都领取递增序号；写结果只在序号大于已应用写结果时生效，
 *   因此先发出但晚返回的旧写结果（例如先切到 B、后切到 C 时 B 的快照晚到）
 *   不会覆盖之后已应用的 C。
 * - 每次写结果生效都会推进写代际；早于该写结果发出的读取可能在写事务提交前读到旧值，
 *   其响应到达时写代际已变化，必须丢弃，不能再用“读取序号更大”覆盖已保存的写结果。
 * - 写命令按发出顺序串行执行：后发出的写命令等前一个写命令结束后才调用 IPC，保证数据库
 *   提交顺序与用户操作顺序一致；否则先发出的写请求若晚执行，会把数据库改回旧操作的值，
 *   而界面仍保留后一次操作，造成界面与数据库不一致。
 * - 读取之间仍按发出序号取新；任何页面都必须通过这些方法处理读写结果，不得直接套用响应。
 */

import { DailyWorkIpcError, getWorkspaceSnapshot } from '../../bridge/dailyWork';
import type { WorkspaceSnapshotDto } from '../../contracts/dailyWork';

/** 面向页面的稳定失败信息：稳定错误码 + 中文可读消息。 */
export interface WorkspaceFailure {
  readonly code: string;
  readonly message: string;
}

/** 返回快照的写命令执行结果。 */
export interface WorkspaceCommandResult {
  /** IPC 命令本身是否成功。 */
  readonly ok: boolean;
  /** 命令返回的权威快照是否被采纳为当前界面状态。 */
  readonly applied: boolean;
  /** 命令失败时的稳定错误信息；成功为 null。 */
  readonly failure: WorkspaceFailure | null;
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

  /** 所有读取/写入共用的发出序号；用于写结果之间的先后判断。 */
  let requestSequence = 0;
  /** 已应用读取结果的最大发出序号。 */
  let appliedReadSequence = 0;
  /** 已应用写结果的最大发出序号。 */
  let appliedWriteSequence = 0;
  /** 写代际：每次写结果生效加一；用于丢弃写生效前发出的旧读取响应。 */
  let writeGeneration = 0;
  /** 写命令串行链：后发命令等前一个写命令结束后才调用 IPC，保证提交顺序等于发出顺序。 */
  let writeChain: Promise<void> = Promise.resolve();

  function beginRequest(): number {
    requestSequence += 1;
    return requestSequence;
  }

  /**
   * 读取权威快照。
   *
   * `showLoading` 为 true 时显示整页加载态；已有快照的刷新保持旧内容可见，
   * 失败时只显示错误提示，不把旧数据当成最新数据。
   *
   * 读取发出后如果有写结果生效，该读取可能是在写事务提交前读到的旧值，必须丢弃；
   * 读取之间仍只采纳发出序号更大的结果。
   */
  async function load(showLoading: boolean = snapshot === null): Promise<boolean> {
    const sequence = beginRequest();
    const generation = writeGeneration;
    if (showLoading) {
      loading = true;
    }
    failure = null;
    try {
      const next = await getWorkspaceSnapshot();
      if (generation !== writeGeneration || sequence <= appliedReadSequence) {
        return false;
      }
      appliedReadSequence = sequence;
      snapshot = next;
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
   * 执行返回权威快照的写命令。
   *
   * - 序号在命令发出时领取，返回时只在序号大于已应用写结果时替换快照；
   *   先发出但晚返回的旧写结果不会覆盖之后已应用的写结果。
   * - 写命令严格按发出顺序串行执行：后发命令在前一个写命令结束后才调用 IPC，
   *   避免先发出的写请求晚执行后把数据库改回旧操作，导致界面与数据库不一致。
   * - 快照被采纳时推进写代际并清除上一次错误提示。
   * - 失败不修改快照，由调用方决定展示位置（`runMutation` 会写入页面级 `commandFailure`）。
   */
  async function runCommand(
    action: () => Promise<WorkspaceSnapshotDto>
  ): Promise<WorkspaceCommandResult> {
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
      return { ok: true, applied: true, failure: null };
    } catch (cause: unknown) {
      return { ok: false, applied: false, failure: toWorkspaceFailure(cause) };
    }
  }

  /**
   * 执行写命令并用页面级 `commandFailure` 展示失败（无独立错误区域的列表操作使用）。
   */
  async function runMutation(
    action: () => Promise<WorkspaceSnapshotDto>
  ): Promise<boolean> {
    const result = await runCommand(action);
    if (!result.ok) {
      commandFailure = result.failure;
      return false;
    }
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
    load,
    refresh,
    /** 语义化别名：状态动作（完成/放弃/恢复）成功后刷新权威快照。 */
    refreshWorkspace: refresh,
    runCommand,
    runMutation,
    clearCommandFailure
  };
}

export type WorkspaceStore = ReturnType<typeof createWorkspaceStore>;

/** 应用内共享的唯一工作区快照 store（Rust Core 是唯一权威来源）。 */
export const workspace = createWorkspaceStore();
