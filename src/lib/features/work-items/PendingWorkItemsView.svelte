<script lang="ts">
  import { onMount } from 'svelte';

  import { ProjectIpcError, listProjects } from '../../bridge/projects';
  import {
    DailyWorkIpcError,
    listWorkLogs,
    pinWorkItem,
    planWorkItem,
    reorderPinnedWorkItems,
    setFocusWorkItem,
    unpinWorkItem
  } from '../../bridge/dailyWork';
  import {
    WorkItemIpcError,
    createSubtask,
    createWorkItem,
    createWorkItemCopies,
    deleteSubtask,
    getWorkItem,
    listPendingWorkItems,
    listSubtasks,
    listWorkItemHistory,
    listWorkItemsByStatus,
    setSubtaskCompleted,
    transitionWorkItem,
    updateWorkItem
  } from '../../bridge/workItems';
  import {
    AttachmentIpcError,
    addAttachment,
    listAttachments,
    openAttachment,
    pickAttachmentFile,
    relinkAttachment,
    removeAttachment
  } from '../../bridge/attachments';
  import type { AttachmentDto } from '../../contracts/attachments';
  import type { WorkLogDto, WorkspaceSnapshotDto } from '../../contracts/dailyWork';
  import type { ProjectDto } from '../../contracts/projects';
  import { normalizeWorkItemTitle } from '../../contracts/workItemTitle';
  import {
    WORK_ITEM_LIFECYCLE_STATUSES
  } from '../../contracts/workItems';
  import type {
    PendingWorkItemDto,
    SubtaskDto,
    UpdateWorkItemInput,
    WorkItemActionName,
    WorkItemDto,
    WorkItemHistoryDto,
    WorkItemLifecycleStatus
  } from '../../contracts/workItems';
  import { todayBusinessDate } from '../../presentation/businessDate';
  import {
    workItemStatusLabel
  } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';
  import EmptyState from '../../ui/components/EmptyState.svelte';
  import { workspace } from '../daily-work/workspace.svelte';
  import PlanDateDialog from '../daily-work/PlanDateDialog.svelte';
  import EditWorkItemDialog from './EditWorkItemDialog.svelte';
  import GlobalPriorityList from './GlobalPriorityList.svelte';
  import PendingWorkItemList from './PendingWorkItemList.svelte';
  import QuickCreateWorkItemDialog from './QuickCreateWorkItemDialog.svelte';

  interface Props {
    /** 今天（Asia/Shanghai 业务日期），用于安排日期对话框的默认值与最早日期。 */
    businessDate?: string;
    /** 今日工作页点击「新增工作」进入待安排视图时直接打开创建对话框。 */
    openCreateOnMount?: boolean;
  }

  let { businessDate = todayBusinessDate(), openCreateOnMount = false }: Props = $props();

  interface ViewFailure {
    readonly code: string;
    readonly message: string;
  }

  /** 当前视图：待安排、全局优先级，或某个生命周期状态筛选。 */
  type PendingView = WorkItemLifecycleStatus | 'global_priority';

  /** 状态筛选视图（待安排与全局优先级单独渲染，不重复列出）。 */
  const STATUS_VIEWS: readonly WorkItemLifecycleStatus[] = WORK_ITEM_LIFECYCLE_STATUSES.filter(
    (status) => status !== 'pending'
  );

  /**
   * 一次逻辑批量创建操作的请求标识绑定。
   *
   * 请求标识与“规范化标题 + 项目顺序”绑定：
   * - IPC / Bridge 返回不确定结果时保留；
   * - 相同内容重试复用原标识（服务端据此返回原批次，不重复创建）；
   * - 标题或项目选择变化时生成新标识；
   * - 只有服务端成功响应通过 Bridge 校验后才清理。
   */
  interface PendingBatchRequest {
    readonly requestId: string;
    readonly title: string;
    readonly projectIds: readonly string[];
  }

  type CreateOutcome = {
    readonly kind: 'success' | 'warning';
    readonly text: string;
  };

  /** 当前视图。默认待安排；离开待安排的工作仍可在这里找到并查看历史。 */
  let pendingView = $state<PendingView>('pending');
  /** 当前视图的工作事项（`null` = 尚未成功加载；全局优先级视图改用共享快照）。 */
  let listedWorkItems = $state<PendingWorkItemDto[] | null>(null);
  let loading = $state(true);
  let refreshing = $state(false);
  let failure = $state<ViewFailure | null>(null);
  /** 全局优先级写命令（置顶/取消/排序/开始）进行中。 */
  let globalCommandBusy = $state(false);

  /** 快速创建对话框状态。 */
  let createOpen = $state(false);
  let creating = $state(false);
  let createError = $state<ViewFailure | null>(null);
  let createOutcome = $state<CreateOutcome | null>(null);
  /** 尚未确认成功的批量创建请求标识；与标题、项目顺序绑定。 */
  let pendingBatchRequest = $state<PendingBatchRequest | null>(null);

  /** 创建对话框的项目选项：只包含未归档项目；安全边界在 Rust Core 事务内，不依赖前端过滤。 */
  let projectOptions = $state<ProjectDto[]>([]);
  let projectsLoading = $state(false);
  let projectsError = $state<string | null>(null);

  /** 查看 / 编辑对话框。字段初值来自 get_work_item，保存走 update_work_item。 */
  let editOpen = $state(false);
  let editLoading = $state(false);
  let editSubmitting = $state(false);
  let editError = $state<ViewFailure | null>(null);
  let editingItem = $state<WorkItemDto | null>(null);
  let editHistory = $state<WorkItemHistoryDto[]>([]);
  let editHistoryLoading = $state(false);
  /** 状态动作已保存、但历史读取失败时单独显示；不把状态保存结果当成失败。 */
  let editHistoryError = $state<ViewFailure | null>(null);
  let statusBusy = $state(false);
  let editRequest = $state(0);
  let editOutcome = $state<CreateOutcome | null>(null);
  let editSubtasks = $state<SubtaskDto[]>([]);
  let editSubtasksLoading = $state(false);
  /** 子任务清单是否成功读回；失败时禁止新增，避免把空数组误当成“没有子任务”。 */
  let editSubtasksLoaded = $state(false);
  let editSubtasksError = $state<ViewFailure | null>(null);
  /** 子任务操作进行中；保存、状态动作和关闭都等它完成，避免交叉提交。 */
  let subtaskBusy = $state(false);
  let editProjects = $state<ProjectDto[]>([]);
  let editProjectsLoading = $state(false);
  let editProjectsError = $state<string | null>(null);
  /** 只读工作进度记录（M2）；读取失败只影响该区域。 */
  let editWorkLogs = $state<WorkLogDto[]>([]);
  let editWorkLogsLoading = $state(false);
  let editWorkLogsLoaded = $state(false);
  let editWorkLogsError = $state<ViewFailure | null>(null);
  /** 附件路径关联（M5）；读取失败只影响该区域。 */
  let editAttachments = $state<AttachmentDto[]>([]);
  let editAttachmentsLoading = $state(false);
  let editAttachmentsLoaded = $state(false);
  let editAttachmentsError = $state<ViewFailure | null>(null);
  let attachmentBusy = $state(false);

  /** 安排日期对话框状态。 */
  let planDateOpen = $state(false);
  let planDateTarget = $state<{ readonly id: string; readonly title: string } | null>(null);
  let planDateSubmitting = $state(false);
  let planDateError = $state<ViewFailure | null>(null);

  const editProjectOptions = $derived(
    editProjects.filter(
      (project) => !project.isArchived || project.id === editingItem?.projectId
    )
  );

  const isGlobalView = $derived(pendingView === 'global_priority');
  const statusLabel = $derived(isGlobalView ? '全局优先级' : workItemStatusLabel(pendingView));
  const listName = $derived(isGlobalView ? '全局优先级列表' : `${statusLabel}列表`);
  const globalPriorityItems = $derived(workspace.snapshot?.globalPriority ?? []);
  const countLabel = $derived(
    isGlobalView
      ? workspace.snapshot === null
        ? '正在读取'
        : `共 ${globalPriorityItems.length} 项`
      : listedWorkItems === null
        ? '正在读取'
        : `共 ${listedWorkItems.length} 项`
  );
  const isPendingFilter = $derived(pendingView === 'pending');

  function sameProjectIds(left: readonly string[], right: readonly string[]): boolean {
    return left.length === right.length && left.every((id, index) => id === right[index]);
  }

  /** 生成规范 UUID v4；优先使用 WebView2 的 crypto.randomUUID，缺失时用安全随机字节。 */
  function newRequestId(): string {
    const cryptoApi = globalThis.crypto;
    if (cryptoApi === undefined) {
      throw new Error('当前运行环境不支持安全随机 UUID，无法安全提交批量创建请求。');
    }
    if (typeof cryptoApi.randomUUID === 'function') {
      return cryptoApi.randomUUID();
    }
    const bytes = new Uint8Array(16);
    cryptoApi.getRandomValues(bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
  }

  /**
   * 返回一次批量创建操作的稳定请求标识。
   *
   * 只有标题与项目顺序完全一致的重试才复用原标识；任何内容变化都会生成新标识，
   * 防止不同创建操作意外共享同一请求标识。
   */
  function resolveBatchRequestId(title: string, projectIds: readonly string[]): string {
    // 与 Rust / Bridge 使用同一 Unicode White_Space 规则，确保同一逻辑请求的幂等绑定稳定。
    const normalizedTitle = normalizeWorkItemTitle(title);
    if (
      pendingBatchRequest !== null &&
      pendingBatchRequest.title === normalizedTitle &&
      sameProjectIds(pendingBatchRequest.projectIds, projectIds)
    ) {
      return pendingBatchRequest.requestId;
    }
    const requestId = newRequestId();
    pendingBatchRequest = {
      requestId,
      title: normalizedTitle,
      projectIds: [...projectIds]
    };
    return requestId;
  }

  function toFailure(cause: unknown): ViewFailure {
    if (cause instanceof WorkItemIpcError) {
      return { code: cause.code, message: cause.message };
    }
    if (cause instanceof DailyWorkIpcError) {
      return { code: cause.code, message: cause.message };
    }
    if (cause instanceof AttachmentIpcError) {
      return { code: cause.code, message: cause.message };
    }
    if (cause instanceof Error && cause.message.trim().length > 0) {
      return { code: 'frontend-unexpected-error', message: cause.message };
    }
    return {
      code: 'frontend-unexpected-error',
      message: '处理工作事项请求时发生未知异常，请重试。'
    };
  }

  /**
   * 权威读取当前视图：
   * - 待安排/状态筛选：读取对应工作事项列表；
   * - 全局优先级：刷新共享的只读工作区快照（Rust Core 返回的全局顺序）。
   *
   * 返回 true 表示读取成功；false 表示失败（具体错误写入 `failure` 或共享 store）。
   * 该返回值用于区分“写命令成功 + 列表刷新成功”与“写命令成功 + 列表刷新失败”，
   * 调用方不得在失败时显示“列表已更新”。
   */
  async function loadListed(showLoading: boolean): Promise<boolean> {
    failure = null;

    if (pendingView === 'global_priority') {
      const refreshed = await workspace.refresh();
      if (!refreshed) {
        failure = workspace.failure;
      }
      return refreshed;
    }

    if (showLoading) {
      loading = true;
    } else {
      refreshing = true;
    }

    try {
      listedWorkItems =
        pendingView === 'pending'
          ? await listPendingWorkItems()
          : await listWorkItemsByStatus(pendingView);
      return true;
    } catch (cause: unknown) {
      failure = toFailure(cause);
      return false;
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  /** 切换视图：先清空旧列表再读取，避免把上一个视图的行短暂显示成当前视图。 */
  async function selectView(view: PendingView): Promise<void> {
    if (
      view === pendingView ||
      loading ||
      refreshing ||
      globalCommandBusy ||
      creating ||
      createOpen ||
      editOpen ||
      editSubmitting ||
      statusBusy
    ) {
      return;
    }
    pendingView = view;
    listedWorkItems = null;
    failure = null;
    createOutcome = null;
    editOutcome = null;
    if (view === 'global_priority') {
      await workspace.load(workspace.snapshot === null);
      if (workspace.failure !== null) {
        failure = workspace.failure;
      }
      return;
    }
    await loadListed(true);
  }

  async function loadProjectOptions(): Promise<void> {
    projectsLoading = true;
    projectsError = null;
    try {
      const projects = await listProjects();
      // 项目选择器只展示未归档项目；已归档项目不得作为新工作的可选项。
      // 这不是安全边界：提交时 Rust Core 会在创建事务内再次校验（DEC-033）。
      projectOptions = projects.filter((project) => !project.isArchived);
    } catch (cause: unknown) {
      projectOptions = [];
      const code =
        cause instanceof ProjectIpcError ? cause.code : 'frontend-unexpected-error';
      projectsError = `项目列表加载失败（错误码：${code}），仍可创建未归属项目。`;
    } finally {
      projectsLoading = false;
    }
  }

  async function loadEditProjects(): Promise<void> {
    editProjectsLoading = true;
    editProjectsError = null;
    try {
      editProjects = await listProjects();
    } catch (cause: unknown) {
      editProjects = [];
      const code = cause instanceof ProjectIpcError ? cause.code : 'frontend-unexpected-error';
      editProjectsError = `项目列表加载失败（错误码：${code}）。仍可保存当前标题和其他字段。`;
    } finally {
      editProjectsLoading = false;
    }
  }

  function openCreateDialog(): void {
    if (creating || editOpen || editSubmitting) {
      return;
    }
    createError = null;
    createOpen = true;
    void loadProjectOptions();
  }

  async function openEdit(workItemId: string): Promise<void> {
    if (creating || createOpen || editSubmitting || editLoading || statusBusy) {
      return;
    }
    const request = editRequest + 1;
    editRequest = request;
    editError = null;
    editingItem = null;
    editHistory = [];
    editHistoryError = null;
    editSubtasks = [];
    editSubtasksError = null;
    editSubtasksLoaded = false;
    editWorkLogs = [];
    editWorkLogsError = null;
    editWorkLogsLoaded = false;
    editAttachments = [];
    editAttachmentsError = null;
    editAttachmentsLoaded = false;
    editOpen = true;
    editLoading = true;
    editHistoryLoading = true;
    editSubtasksLoading = true;
    editWorkLogsLoading = true;
    editAttachmentsLoading = true;
    const projectsPromise = loadEditProjects();

    // 子任务读取失败只影响子任务区域：字段和状态历史仍应可查看。
    let subtaskFailure: ViewFailure | null = null;
    const subtasksPromise = listSubtasks(workItemId).catch((cause: unknown) => {
      subtaskFailure = toFailure(cause);
      return [] as SubtaskDto[];
    });
    // 进度记录是只读区域，读取失败同样不阻塞事项字段与状态操作。
    let workLogFailure: ViewFailure | null = null;
    const workLogsPromise = listWorkLogs(workItemId).catch((cause: unknown) => {
      workLogFailure = toFailure(cause);
      return [] as WorkLogDto[];
    });
    // 附件读取失败只影响附件区域，不阻塞事项字段与状态操作。
    let attachmentFailure: ViewFailure | null = null;
    const attachmentsPromise = listAttachments(workItemId).catch((cause: unknown) => {
      attachmentFailure = toFailure(cause);
      return [] as AttachmentDto[];
    });

    try {
      const [item, history, subtasks, workLogs, attachments] = await Promise.all([
        getWorkItem(workItemId),
        listWorkItemHistory(workItemId),
        subtasksPromise,
        workLogsPromise,
        attachmentsPromise
      ]);
      await projectsPromise;
      if (request !== editRequest || !editOpen) {
        return;
      }
      editingItem = item;
      editHistory = history;
      editSubtasks = subtasks;
      editSubtasksError = subtaskFailure;
      editSubtasksLoaded = subtaskFailure === null;
      editWorkLogs = workLogs;
      editWorkLogsError = workLogFailure;
      editWorkLogsLoaded = workLogFailure === null;
      editAttachments = attachments;
      editAttachmentsError = attachmentFailure;
      editAttachmentsLoaded = attachmentFailure === null;
    } catch (cause: unknown) {
      await projectsPromise;
      if (request !== editRequest || !editOpen) {
        return;
      }
      editError = toFailure(cause);
    } finally {
      if (request === editRequest) {
        editLoading = false;
        editHistoryLoading = false;
        editSubtasksLoading = false;
        editWorkLogsLoading = false;
        editAttachmentsLoading = false;
      }
    }
  }

  function closeEditDialog(): void {
    if (editSubmitting || statusBusy || subtaskBusy || attachmentBusy) {
      return;
    }
    editRequest += 1;
    editOpen = false;
    editError = null;
    editingItem = null;
    editHistory = [];
    editHistoryError = null;
    editSubtasks = [];
    editSubtasksError = null;
    editSubtasksLoaded = false;
    editWorkLogs = [];
    editWorkLogsError = null;
    editWorkLogsLoaded = false;
    editAttachments = [];
    editAttachmentsError = null;
    editAttachmentsLoaded = false;
    editLoading = false;
    editHistoryLoading = false;
    editSubtasksLoading = false;
    editWorkLogsLoading = false;
    editAttachmentsLoading = false;
    attachmentBusy = false;
    subtaskBusy = false;
  }

  function closeCreateDialog(): void {
    if (!creating) {
      createOpen = false;
      createError = null;
    }
  }

  /**
   * 创建编排（T1-04）：
   * - 0 个项目：T1-03 未归属创建工作，调用单条接口；
   * - 1 个项目：T1-03 单项目创建工作，调用单条接口；
   * - 2 个及以上项目：调用批量接口，整批原子创建独立副本（DEC-034）。
   *
   * T104-02：批量创建必须先取得/复用与“标题 + 项目顺序”绑定的请求标识。
   * IPC 失败、Bridge 解析失败或结果不确定时保留该标识；只有服务端成功响应
   * 通过 Bridge 校验后才清理。相同内容重试由服务端识别为同一批次，不重复创建。
   *
   * 失败时保留对话框中的标题与全部原始选择（对话框组件自身状态），
   * 刷新项目列表让失效项目明确标出，但绝不自动移除后创建剩余项目。
   */
  async function submitCreate(title: string, projectIds: string[]): Promise<void> {
    // 同步守卫：同一个事件循环内的重复点击不会产生第二次创建请求。
    if (creating || !createOpen) {
      return;
    }
    creating = true;
    createError = null;

    try {
      let createdCount = 1;
      if (projectIds.length >= 2) {
        const requestId = resolveBatchRequestId(title, projectIds);
        const created = await createWorkItemCopies(requestId, title, projectIds);
        // 服务端已确认该请求标识对应一个已提交批次；从此刻起不得再复用它的新建语义。
        pendingBatchRequest = null;
        // 使用后端权威数量，而不是前端预计数量。
        createdCount = created.workItems.length;
      } else {
        await createWorkItem(title, projectIds.length === 1 ? projectIds[0] : null);
      }
      // 创建已成功：立即关闭创建弹窗，并明确告知“正在刷新”，不提前宣称列表已更新。
      createOpen = false;
      createOutcome = {
        kind: 'success',
        text: `已创建 ${createdCount} 项工作，正在从数据库刷新待安排列表…`
      };

      const refreshed = await loadListed(false);
      if (refreshed) {
        createOutcome = {
          kind: 'success',
          text: `已创建 ${createdCount} 项独立工作，待安排列表已从数据库更新。`
        };
      } else {
        // 创建成功但刷新失败：不得再次创建同一工作，只提示用户重试读取。
        createOutcome = {
          kind: 'warning',
          text: `已创建 ${createdCount} 项工作，但待安排列表刷新失败；请使用“重新加载”确认最新状态。`
        };
      }
    } catch (cause: unknown) {
      createError = toFailure(cause);
      // 项目在对话框打开后、提交前被归档/删除：整批已回滚；刷新项目选项，
      // 让失效项目在对话框中继续保留并标记为不可用，由用户主动移除或调整。
      if (createError.code === 'project-archived' || createError.code === 'project-not-found') {
        await loadProjectOptions();
        await loadListed(false);
      }
    } finally {
      creating = false;
    }
  }

  /**
   * 保存当前打开的这一项。失败时保留对话框里的输入，不改写已加载的原记录对象。
   */
  async function submitEdit(input: UpdateWorkItemInput): Promise<void> {
    if (
      editSubmitting ||
      subtaskBusy ||
      attachmentBusy ||
      !editOpen ||
      editingItem === null ||
      editingItem.id !== input.id
    ) {
      return;
    }
    editSubmitting = true;
    editError = null;
    try {
      await updateWorkItem(input);
      editOpen = false;
      editingItem = null;
      // 标题/项目/评分会影响其他页面展示，刷新共享快照（Rust 权威数据）。
      void workspace.refresh();
      editOutcome = {
        kind: 'success',
        text: '已保存这项工作，正在从数据库刷新待安排列表…'
      };
      const refreshed = await loadListed(false);
      if (refreshed) {
        editOutcome = {
          kind: 'success',
          text: '已保存这项工作，待安排列表已从数据库更新。'
        };
      } else {
        editOutcome = {
          kind: 'warning',
          text: '已保存这项工作，但待安排列表刷新失败；请使用“重新加载”确认最新状态。'
        };
      }
    } catch (cause: unknown) {
      editError = toFailure(cause);
      if (editError.code === 'project-archived' || editError.code === 'project-not-found') {
        await loadEditProjects();
      }
    } finally {
      editSubmitting = false;
    }
  }

  /**
   * 追加子任务。成功返回 true 供输入框清空；失败保留用户输入并单独提示。
   * 只改子任务表，不碰父事项状态或状态历史。
   */
  function subtaskMutationTarget(): string | null {
    if (
      subtaskBusy ||
      attachmentBusy ||
      editSubmitting ||
      statusBusy ||
      editHistoryLoading ||
      !editSubtasksLoaded ||
      !editOpen ||
      editingItem === null
    ) {
      return null;
    }
    return editingItem.id;
  }

  async function addSubtask(title: string): Promise<boolean> {
    const workItemId = subtaskMutationTarget();
    if (workItemId === null) {
      return false;
    }
    const request = editRequest;
    subtaskBusy = true;
    editSubtasksError = null;
    try {
      const created = await createSubtask(workItemId, title);
      if (request !== editRequest || !editOpen) {
        return false;
      }
      editSubtasks = [...editSubtasks, created];
      return true;
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editSubtasksError = toFailure(cause);
      }
      return false;
    } finally {
      if (request === editRequest) {
        subtaskBusy = false;
      }
    }
  }

  /** 勾选或取消勾选。先乐观更新勾选外观，失败时回退到操作前的清单。 */
  async function toggleSubtask(id: string, completed: boolean): Promise<void> {
    const workItemId = subtaskMutationTarget();
    if (workItemId === null) {
      return;
    }
    const request = editRequest;
    const previous = editSubtasks;
    subtaskBusy = true;
    editSubtasksError = null;
    editSubtasks = editSubtasks.map((row) =>
      row.id === id ? { ...row, isCompleted: completed } : row
    );
    try {
      const updated = await setSubtaskCompleted(workItemId, id, completed);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editSubtasks = editSubtasks.map((row) => (row.id === id ? updated : row));
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editSubtasks = previous;
        editSubtasksError = toFailure(cause);
      }
    } finally {
      if (request === editRequest) {
        subtaskBusy = false;
      }
    }
  }

  /** 删除一条子任务。成功后才从清单移除，失败保留原清单。 */
  async function removeSubtask(id: string): Promise<void> {
    const workItemId = subtaskMutationTarget();
    if (workItemId === null) {
      return;
    }
    const request = editRequest;
    subtaskBusy = true;
    editSubtasksError = null;
    try {
      await deleteSubtask(workItemId, id);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editSubtasks = editSubtasks.filter((row) => row.id !== id);
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editSubtasksError = toFailure(cause);
      }
    } finally {
      if (request === editRequest) {
        subtaskBusy = false;
      }
    }
  }

  /** 只重读子任务清单；失败时保留错误并允许再次重试，不伪造空清单。 */
  async function reloadSubtasks(): Promise<void> {
    if (!editOpen || editingItem === null || editSubtasksLoading || subtaskBusy) {
      return;
    }
    const request = editRequest;
    const workItemId = editingItem.id;
    editSubtasksLoading = true;
    editSubtasksError = null;
    try {
      const subtasks = await listSubtasks(workItemId);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editSubtasks = subtasks;
      editSubtasksLoaded = true;
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editSubtasks = [];
        editSubtasksLoaded = false;
        editSubtasksError = toFailure(cause);
      }
    } finally {
      if (request === editRequest) {
        editSubtasksLoading = false;
      }
    }
  }

  /**
   * 完成、放弃或恢复。动作成功后先用返回记录更新详情状态和可用按钮，再刷新当前
   * 筛选列表；历史单独读取，历史失败不影响状态结果，也不阻塞列表刷新。
   * 对话框保持打开，以便看到新状态和追加的历史。
   */
  async function submitStatus(action: WorkItemActionName): Promise<void> {
    // 历史读取期间入口同样拒绝：按钮 disabled 之前同一事件循环内的点击不能穿透，
    // 否则晚到的旧历史会盖掉刚显示的恢复记录。
    if (
      statusBusy ||
      subtaskBusy ||
      attachmentBusy ||
      editSubmitting ||
      editHistoryLoading ||
      !editOpen ||
      editingItem === null
    ) {
      return;
    }
    const request = editRequest;
    const id = editingItem.id;
    statusBusy = true;
    editError = null;
    const actionText =
      action === 'complete' ? '已完成这项工作' : action === 'abandon' ? '已放弃这项工作' : '已恢复为待安排';
    try {
      const updated = await transitionWorkItem({ id, action });
      if (request !== editRequest || !editOpen) {
        return;
      }
      // 状态已保存：立即以数据库返回记录更新详情和按钮，不等待历史查询。
      editingItem = updated;
      editHistory = [];
      editHistoryError = null;
      editHistoryLoading = true;
      // 完成/放弃会清当前工作、清置顶并解决待跟进事件：刷新共享快照保持各页面一致。
      void workspace.refresh();
      editOutcome = {
        kind: 'success',
        text: `${actionText}，正在从数据库刷新${listName}…`
      };

      // 列表刷新与历史读取互相独立；历史读失败时保留已保存的状态并允许单独重读。
      const listRefresh = loadListed(false);
      try {
        const history = await listWorkItemHistory(id);
        if (request === editRequest && editOpen) {
          editHistory = history;
        }
      } catch (cause: unknown) {
        if (request === editRequest && editOpen) {
          editHistoryError = toFailure(cause);
        }
      } finally {
        if (request === editRequest) {
          editHistoryLoading = false;
        }
      }

      const refreshed = await listRefresh;
      if (request !== editRequest || !editOpen) {
        return;
      }
      editOutcome = refreshed
        ? { kind: 'success', text: `${actionText}。${listName}已从数据库更新。` }
        : {
            kind: 'warning',
            text: `${actionText}，但${listName}刷新失败；请使用“重新加载”确认最新状态。`
          };
    } catch (cause: unknown) {
      if (request !== editRequest || !editOpen) {
        return;
      }
      editError = toFailure(cause);
    } finally {
      if (request === editRequest) {
        statusBusy = false;
      }
    }
  }

  /** 只重读状态历史；不重新读取事项、不刷新列表，也不改变已保存的状态。 */
  async function reloadHistory(): Promise<void> {
    if (!editOpen || editingItem === null || editHistoryLoading || statusBusy) {
      return;
    }
    const request = editRequest;
    const id = editingItem.id;
    editHistoryLoading = true;
    editHistoryError = null;
    try {
      const history = await listWorkItemHistory(id);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editHistory = history;
    } catch (cause: unknown) {
      if (request !== editRequest || !editOpen) {
        return;
      }
      editHistoryError = toFailure(cause);
    } finally {
      if (request === editRequest) {
        editHistoryLoading = false;
      }
    }
  }

  /** 只重读只读工作进度记录；不重新读取事项、不刷新列表，也不改变任何状态。 */
  async function reloadWorkLogs(): Promise<void> {
    if (!editOpen || editingItem === null || editWorkLogsLoading) {
      return;
    }
    const request = editRequest;
    const id = editingItem.id;
    editWorkLogsLoading = true;
    editWorkLogsError = null;
    try {
      const logs = await listWorkLogs(id);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editWorkLogs = logs;
      editWorkLogsLoaded = true;
    } catch (cause: unknown) {
      if (request !== editRequest || !editOpen) {
        return;
      }
      editWorkLogs = [];
      editWorkLogsLoaded = false;
      editWorkLogsError = toFailure(cause);
    } finally {
      if (request === editRequest) {
        editWorkLogsLoading = false;
      }
    }
  }

  /** 附件操作目标：读取成功、无并发提交且对话框仍打开时才允许改动。 */
  function attachmentMutationTarget(): string | null {
    if (
      attachmentBusy ||
      editSubmitting ||
      statusBusy ||
      !editAttachmentsLoaded ||
      !editOpen ||
      editingItem === null
    ) {
      return null;
    }
    return editingItem.id;
  }

  /** 选择原始文件并只保存路径记录；用户取消选择时不做任何改动。 */
  async function addAttachmentEntry(): Promise<boolean> {
    const workItemId = attachmentMutationTarget();
    if (workItemId === null) {
      return false;
    }
    const request = editRequest;
    attachmentBusy = true;
    editAttachmentsError = null;
    try {
      const chosen = await pickAttachmentFile();
      if (chosen === null || request !== editRequest || !editOpen) {
        return false;
      }
      const created = await addAttachment(workItemId, chosen);
      if (request !== editRequest || !editOpen) {
        return false;
      }
      editAttachments = [...editAttachments, created];
      return true;
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editAttachmentsError = toFailure(cause);
      }
      return false;
    } finally {
      if (request === editRequest) {
        attachmentBusy = false;
      }
    }
  }

  /** 路径失效后重新选择文件，更新同一关联记录，不删除旧文件。 */
  async function relinkAttachmentEntry(attachmentId: string): Promise<boolean> {
    if (attachmentMutationTarget() === null) {
      return false;
    }
    const request = editRequest;
    attachmentBusy = true;
    editAttachmentsError = null;
    try {
      const chosen = await pickAttachmentFile();
      if (chosen === null || request !== editRequest || !editOpen) {
        return false;
      }
      const updated = await relinkAttachment(attachmentId, chosen);
      if (request !== editRequest || !editOpen) {
        return false;
      }
      editAttachments = editAttachments.map((row) => (row.id === attachmentId ? updated : row));
      return true;
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editAttachmentsError = toFailure(cause);
      }
      return false;
    } finally {
      if (request === editRequest) {
        attachmentBusy = false;
      }
    }
  }

  /** 用系统默认程序打开原始文件；路径失效时显示稳定错误码并允许重新选择。 */
  async function openAttachmentEntry(attachmentId: string): Promise<void> {
    if (attachmentBusy || !editOpen) {
      return;
    }
    const request = editRequest;
    attachmentBusy = true;
    editAttachmentsError = null;
    try {
      await openAttachment(attachmentId);
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editAttachmentsError = toFailure(cause);
      }
    } finally {
      if (request === editRequest) {
        attachmentBusy = false;
      }
    }
  }

  /** 解除关联只删除数据库记录，绝不触碰磁盘原始文件。 */
  async function removeAttachmentEntry(attachmentId: string): Promise<void> {
    if (attachmentMutationTarget() === null) {
      return;
    }
    const request = editRequest;
    attachmentBusy = true;
    editAttachmentsError = null;
    try {
      await removeAttachment(attachmentId);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editAttachments = editAttachments.filter((row) => row.id !== attachmentId);
    } catch (cause: unknown) {
      if (request === editRequest && editOpen) {
        editAttachmentsError = toFailure(cause);
      }
    } finally {
      if (request === editRequest) {
        attachmentBusy = false;
      }
    }
  }

  /** 只重读附件路径；失败时保留错误并允许重试，不伪造空列表。 */
  async function reloadAttachments(): Promise<void> {
    if (!editOpen || editingItem === null || editAttachmentsLoading || attachmentBusy) {
      return;
    }
    const request = editRequest;
    const workItemId = editingItem.id;
    editAttachmentsLoading = true;
    editAttachmentsError = null;
    try {
      const attachments = await listAttachments(workItemId);
      if (request !== editRequest || !editOpen) {
        return;
      }
      editAttachments = attachments;
      editAttachmentsLoaded = true;
    } catch (cause: unknown) {
      if (request !== editRequest || !editOpen) {
        return;
      }
      editAttachments = [];
      editAttachmentsLoaded = false;
      editAttachmentsError = toFailure(cause);
    } finally {
      if (request === editRequest) {
        editAttachmentsLoading = false;
      }
    }
  }

  /**
   * 执行返回快照的每日工作写命令：成功后直接用 Rust 返回的快照刷新共享缓存；
   * 失败保留旧快照和稳定错误码，不前端伪造业务状态。
   */
  async function runGlobalMutation(
    action: () => Promise<WorkspaceSnapshotDto>
  ): Promise<boolean> {
    if (globalCommandBusy) {
      return false;
    }
    globalCommandBusy = true;
    createOutcome = null;
    editOutcome = null;
    try {
      return await workspace.runMutation(action);
    } finally {
      globalCommandBusy = false;
    }
  }

  function pinPriorityItem(id: string): void {
    void runGlobalMutation(() => pinWorkItem(id));
  }

  function unpinPriorityItem(id: string): void {
    void runGlobalMutation(() => unpinWorkItem(id));
  }

  function startPriorityItem(id: string): void {
    void runGlobalMutation(() => setFocusWorkItem(id));
  }

  function reorderPinnedPriority(ids: string[]): void {
    void runGlobalMutation(() => reorderPinnedWorkItems(ids));
  }

  /**
   * 打开「安排日期」对话框。
   *
   * 待安排事项可以安排到某一天；全局优先级中的未开始/进行中事项也可以再次安排到
   * 其他日期（同一工作允许出现在多个日期，Rust Core 校验日期与重复安排）。
   */
  function openPlanDate(workItemId: string): void {
    if (planDateSubmitting || creating || editOpen || statusBusy) {
      return;
    }
    const pendingTarget = listedWorkItems?.find((item) => item.id === workItemId) ?? null;
    if (pendingTarget !== null && pendingTarget.lifecycleStatus !== 'pending') {
      return;
    }
    const priorityTarget =
      pendingTarget === null
        ? (globalPriorityItems.find((item) => item.id === workItemId) ?? null)
        : null;
    const target = pendingTarget ?? priorityTarget;
    if (target === null) {
      return;
    }
    planDateError = null;
    planDateTarget = { id: target.id, title: target.title };
    planDateOpen = true;
  }

  function closePlanDateDialog(): void {
    if (planDateSubmitting) {
      return;
    }
    planDateOpen = false;
    planDateTarget = null;
    planDateError = null;
  }

  /**
   * 提交安排日期：成功返回权威快照，随后重新读取当前筛选列表；
   * 失败保留用户已选日期（对话框保持打开）并显示稳定错误码。
   */
  async function submitPlanDate(workDate: string): Promise<void> {
    const target = planDateTarget;
    if (!planDateOpen || target === null || planDateSubmitting) {
      return;
    }
    planDateSubmitting = true;
    planDateError = null;
    try {
      const result = await workspace.runCommand(() => planWorkItem(target.id, workDate));
      if (!result.ok) {
        planDateError = result.failure;
        return;
      }
      planDateOpen = false;
      planDateTarget = null;
      // 待安排列表是页面自己的读取结果，计划成功后按当前筛选重新读取，避免显示旧行。
      await loadListed(false);
    } finally {
      planDateSubmitting = false;
    }
  }

  /** 重新读取当前筛选列表；若此前是“创建成功但刷新失败”，成功后更新状态提示。 */
  async function retryLoad(): Promise<void> {
    const refreshed = await loadListed(listedWorkItems === null);
    if (!refreshed) {
      if (createOutcome?.kind === 'warning') {
        createOutcome = {
          kind: 'warning',
          text: `工作已创建，但${listName}刷新仍然失败；请稍后再次重新加载。`
        };
      }
      if (editOutcome?.kind === 'warning') {
        editOutcome = {
          kind: 'warning',
          text: `工作已保存，但${listName}刷新仍然失败；请稍后再次重新加载。`
        };
      }
      return;
    }
    if (createOutcome !== null) {
      createOutcome = {
        kind: 'success',
        text: `${listName}已从数据库重新读取。`
      };
    }
    if (editOutcome !== null) {
      editOutcome = {
        kind: 'success',
        text: `${listName}已从数据库重新读取。`
      };
    }
  }

  onMount(() => {
    void loadListed(true);
    if (openCreateOnMount) {
      openCreateDialog();
    }
  });
</script>

<section
  class="pending-view"
  aria-labelledby="pending-work-title"
  data-workspace-page="pending"
>
  <div class="pending-toolbar">
    <div class="pending-heading">
      <h2 id="pending-work-title">{statusLabel}</h2>
      <p class="pending-count">{countLabel}</p>
    </div>
    {#if isPendingFilter}
      <Button onclick={openCreateDialog} disabled={creating || editOpen}>新增工作</Button>
    {/if}
  </div>

  <div class="status-filter" role="group" aria-label="工作视图" data-pending-view-group>
    <button
      type="button"
      class="status-filter__option"
      data-pending-view="pending"
      data-status-filter="pending"
      aria-pressed={pendingView === 'pending'}
      disabled={loading || refreshing || globalCommandBusy}
      onclick={() => void selectView('pending')}
    >
      待安排
    </button>
    <button
      type="button"
      class="status-filter__option"
      data-pending-view="global_priority"
      aria-pressed={isGlobalView}
      disabled={loading || refreshing || globalCommandBusy}
      onclick={() => void selectView('global_priority')}
    >
      全局优先级
    </button>
    {#each STATUS_VIEWS as status (status)}
      <button
        type="button"
        class="status-filter__option"
        data-pending-view={status}
        data-status-filter={status}
        aria-pressed={pendingView === status}
        disabled={loading || refreshing || globalCommandBusy}
        onclick={() => void selectView(status)}
      >
        {workItemStatusLabel(status)}
      </button>
    {/each}
  </div>

  {#if editOutcome}
    <p
      class="created-notice"
      class:created-notice--warning={editOutcome.kind === 'warning'}
      role="status"
      data-edit-outcome={editOutcome.kind}
    >
      {editOutcome.text}
    </p>
  {/if}

  {#if createOutcome}
    <p
      class="created-notice"
      class:created-notice--warning={createOutcome.kind === 'warning'}
      role="status"
      data-create-outcome={createOutcome.kind}
    >
      {createOutcome.text}
    </p>
  {/if}

  {#if isGlobalView}
    {#if workspace.commandFailure !== null}
      <div class="error-panel error-panel--compact" role="alert" data-global-command-error>
        <div class="error-body">
          <p class="error-title">全局优先级操作失败</p>
          <p class="error-message">{workspace.commandFailure.message}</p>
          <p class="error-code">错误码：{workspace.commandFailure.code}</p>
        </div>
      </div>
    {/if}

    {#if failure !== null && workspace.snapshot === null}
      <div class="error-panel" role="alert">
        <div class="error-body">
          <p class="error-title">全局优先级加载失败</p>
          <p class="error-message">{failure.message}</p>
          <p class="error-code">错误码：{failure.code}</p>
        </div>
        <Button
          variant="secondary"
          onclick={() => void retryLoad()}
          disabled={loading || refreshing || workspace.loading}
          loading={loading || refreshing || workspace.loading}
        >
          重新加载
        </Button>
      </div>
    {:else if workspace.loading && workspace.snapshot === null}
      <div class="loading-panel" role="status" aria-live="polite">
        <span class="spinner" aria-hidden="true"></span>
        <span>正在读取全局优先级…</span>
      </div>
    {:else if workspace.snapshot !== null}
      <GlobalPriorityList
        items={globalPriorityItems}
        currentWorkId={workspace.snapshot?.currentWork?.id ?? null}
        busy={globalCommandBusy || workspace.loading}
        onPin={pinPriorityItem}
        onUnpin={unpinPriorityItem}
        onStart={startPriorityItem}
        onPlanDate={(workItemId) => openPlanDate(workItemId)}
        onOpen={(workItemId) => void openEdit(workItemId)}
        onReorderPinned={reorderPinnedPriority}
      />
      <p class="refresh-hint" role="note">
        置顶事项按手动顺序排列，其余按重要程度 + 紧急程度自动排序；调整某天计划顺序不会改变这里。
      </p>
      {#if workspace.loading}
        <p class="refresh-hint" role="status">正在同步全局优先级…</p>
      {/if}
    {/if}
  {:else if failure !== null}
    <div class="error-panel" role="alert">
      <div class="error-body">
        <p class="error-title">{statusLabel}工作加载失败</p>
        <p class="error-message">{failure.message}</p>
        <p class="error-code">错误码：{failure.code}</p>
      </div>
      <Button
        variant="secondary"
        onclick={() => void retryLoad()}
        disabled={loading || refreshing}
        loading={loading || refreshing}
      >
        重新加载
      </Button>
    </div>
  {:else if loading && listedWorkItems === null}
    <div class="loading-panel" role="status" aria-live="polite">
      <span class="spinner" aria-hidden="true"></span>
      <span>正在读取{statusLabel}工作…</span>
    </div>
  {:else if listedWorkItems !== null && listedWorkItems.length === 0}
    {#if isPendingFilter}
      <EmptyState
        title="暂无待安排工作"
        description="创建一项工作，它会立即进入待安排，直到你安排具体日期。"
      >
        {#snippet action()}
          <Button onclick={openCreateDialog}>创建第一项工作</Button>
        {/snippet}
      </EmptyState>
    {:else}
      <EmptyState
        title={`暂无${statusLabel}工作`}
        description={`当前没有${statusLabel}状态的工作。`}
      />
    {/if}
  {:else if listedWorkItems !== null}
    <PendingWorkItemList
      workItems={listedWorkItems}
      label={`${statusLabel}工作列表`}
      busy={refreshing ||
        creating ||
        editLoading ||
        editSubmitting ||
        statusBusy ||
        planDateSubmitting}
      onEdit={(workItemId) => void openEdit(workItemId)}
      onPlanDate={isPendingFilter ? (workItemId) => openPlanDate(workItemId) : undefined}
    />
    {#if refreshing}
      <p class="refresh-hint" role="status">正在同步{listName}…</p>
    {/if}
  {/if}
</section>

<QuickCreateWorkItemDialog
  open={createOpen}
  projects={projectOptions}
  projectsLoading={projectsLoading}
  projectsError={projectsError}
  submitting={creating}
  error={createError}
  onSubmit={(title, projectIds) => void submitCreate(title, projectIds)}
  onCancel={closeCreateDialog}
/>

<EditWorkItemDialog
  open={editOpen}
  item={editingItem}
  loading={editLoading}
  projects={editProjectOptions}
  projectsLoading={editProjectsLoading}
  projectsError={editProjectsError}
  submitting={editSubmitting}
  statusBusy={statusBusy}
  history={editHistory}
  historyLoading={editHistoryLoading}
  historyError={editHistoryError}
  subtasks={editSubtasks}
  subtasksLoading={editSubtasksLoading}
  subtasksLoaded={editSubtasksLoaded}
  subtasksBusy={subtaskBusy}
  subtasksError={editSubtasksError}
  workLogs={editWorkLogs}
  workLogsLoading={editWorkLogsLoading}
  workLogsLoaded={editWorkLogsLoaded}
  workLogsError={editWorkLogsError}
  attachments={editAttachments}
  attachmentsLoading={editAttachmentsLoading}
  attachmentsLoaded={editAttachmentsLoaded}
  attachmentsBusy={attachmentBusy}
  attachmentsError={editAttachmentsError}
  error={editError}
  onSubmit={(input) => void submitEdit(input)}
  onStatusAction={(action) => void submitStatus(action)}
  onReloadHistory={() => void reloadHistory()}
  onAddSubtask={(title) => addSubtask(title)}
  onToggleSubtask={(id, completed) => void toggleSubtask(id, completed)}
  onDeleteSubtask={(id) => void removeSubtask(id)}
  onReloadSubtasks={() => void reloadSubtasks()}
  onReloadWorkLogs={() => void reloadWorkLogs()}
  onAddAttachment={() => addAttachmentEntry()}
  onRelinkAttachment={(id) => relinkAttachmentEntry(id)}
  onOpenAttachment={(id) => void openAttachmentEntry(id)}
  onRemoveAttachment={(id) => void removeAttachmentEntry(id)}
  onReloadAttachments={() => void reloadAttachments()}
  onCancel={closeEditDialog}
/>

<PlanDateDialog
  open={planDateOpen}
  workItemId={planDateTarget?.id ?? null}
  workItemTitle={planDateTarget?.title ?? ''}
  {businessDate}
  submitting={planDateSubmitting}
  error={planDateError}
  onSubmit={(workDate) => void submitPlanDate(workDate)}
  onCancel={closePlanDateDialog}
/>

<style>
  .pending-view {
    min-width: 0;
  }

  .pending-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }

  .status-filter {
    display: inline-flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin-bottom: var(--space-3);
    padding: 3px;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-md);
    background-color: var(--color-surface-muted);
  }

  .status-filter__option {
    min-height: 30px;
    padding: 5px 14px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .status-filter__option:hover {
    color: var(--color-text-primary);
  }

  .status-filter__option[aria-pressed='true'] {
    background-color: var(--color-surface);
    color: var(--color-accent-strong);
  }

  .status-filter__option:focus-visible {
    outline: var(--focus-ring);
    outline-offset: var(--focus-ring-offset);
  }

  .pending-heading {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
  }

  h2 {
    color: var(--color-text-primary);
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .pending-count {
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .created-notice {
    margin-bottom: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-success-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-success-bg);
    color: var(--color-success-text);
    font-size: var(--font-size-auxiliary);
  }

  .created-notice--warning {
    border-color: var(--color-warning-border);
    background-color: var(--color-warning-bg);
    color: var(--color-warning-text);
  }

  .loading-panel {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-5) var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .spinner {
    width: 18px;
    height: 18px;
    border: 2px solid var(--color-border-strong);
    border-top-color: var(--color-accent);
    border-radius: 50%;
    animation: pending-spin 0.8s linear infinite;
  }

  @keyframes pending-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .error-panel {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-4);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-lg);
    background-color: var(--color-danger-bg);
  }

  .error-panel--compact {
    margin-bottom: var(--space-3);
  }

  .error-body {
    min-width: 0;
  }

  .error-title {
    color: var(--color-danger-text);
    font-size: var(--font-size-body);
    font-weight: 700;
  }

  .error-message {
    margin-top: 2px;
    color: var(--color-text-primary);
    font-size: var(--font-size-auxiliary);
    overflow-wrap: anywhere;
  }

  .error-code {
    margin-top: var(--space-1);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-caption);
  }

  .refresh-hint {
    margin-top: var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }
</style>
