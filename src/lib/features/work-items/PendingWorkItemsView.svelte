<script lang="ts">
  import { onMount } from 'svelte';

  import { ProjectIpcError, listProjects } from '../../bridge/projects';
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
  import {
    workItemStatusLabel
  } from '../../presentation/workItemLifecycle';
  import Button from '../../ui/components/Button.svelte';
  import EmptyState from '../../ui/components/EmptyState.svelte';
  import EditWorkItemDialog from './EditWorkItemDialog.svelte';
  import PendingWorkItemList from './PendingWorkItemList.svelte';
  import QuickCreateWorkItemDialog from './QuickCreateWorkItemDialog.svelte';

  interface ViewFailure {
    readonly code: string;
    readonly message: string;
  }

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

  /** 当前筛选的生命周期状态。默认待安排；离开待安排的工作仍可在这里找到并查看历史。 */
  let statusFilter = $state<WorkItemLifecycleStatus>('pending');
  /** 当前筛选状态的工作事项（`null` = 尚未成功加载）。 */
  let listedWorkItems = $state<PendingWorkItemDto[] | null>(null);
  let loading = $state(true);
  let refreshing = $state(false);
  let failure = $state<ViewFailure | null>(null);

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

  const editProjectOptions = $derived(
    editProjects.filter(
      (project) => !project.isArchived || project.id === editingItem?.projectId
    )
  );

  const statusLabel = $derived(workItemStatusLabel(statusFilter));
  const listName = $derived(`${statusLabel}列表`);
  const countLabel = $derived(
    listedWorkItems === null ? '正在读取' : `共 ${listedWorkItems.length} 项`
  );
  const isPendingFilter = $derived(statusFilter === 'pending');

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
    if (cause instanceof Error && cause.message.trim().length > 0) {
      return { code: 'frontend-unexpected-error', message: cause.message };
    }
    return {
      code: 'frontend-unexpected-error',
      message: '处理工作事项请求时发生未知异常，请重试。'
    };
  }

  /**
   * 权威读取：当前筛选状态的列表只来自 SQLite，前端不自行插入临时对象。
   *
   * 返回 true 表示读取成功；false 表示失败（具体错误写入 `failure`）。
   * 该返回值用于区分“创建成功 + 列表刷新成功”与“创建成功 + 列表刷新失败”，
   * 调用方不得在失败时显示“列表已更新”。
   */
  async function loadListed(showLoading: boolean): Promise<boolean> {
    if (showLoading) {
      loading = true;
    } else {
      refreshing = true;
    }
    failure = null;

    try {
      listedWorkItems =
        statusFilter === 'pending'
          ? await listPendingWorkItems()
          : await listWorkItemsByStatus(statusFilter);
      return true;
    } catch (cause: unknown) {
      failure = toFailure(cause);
      return false;
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  /** 切换状态筛选：先清空旧列表再读取，避免把上一个状态的行短暂显示成当前状态。 */
  async function selectStatus(status: WorkItemLifecycleStatus): Promise<void> {
    if (
      status === statusFilter ||
      loading ||
      refreshing ||
      creating ||
      createOpen ||
      editOpen ||
      editSubmitting ||
      statusBusy
    ) {
      return;
    }
    statusFilter = status;
    listedWorkItems = null;
    createOutcome = null;
    editOutcome = null;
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
    editOpen = true;
    editLoading = true;
    editHistoryLoading = true;
    editSubtasksLoading = true;
    const projectsPromise = loadEditProjects();

    // 子任务读取失败只影响子任务区域：字段和状态历史仍应可查看。
    let subtaskFailure: ViewFailure | null = null;
    const subtasksPromise = listSubtasks(workItemId).catch((cause: unknown) => {
      subtaskFailure = toFailure(cause);
      return [] as SubtaskDto[];
    });

    try {
      const [item, history, subtasks] = await Promise.all([
        getWorkItem(workItemId),
        listWorkItemHistory(workItemId),
        subtasksPromise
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
      }
    }
  }

  function closeEditDialog(): void {
    if (editSubmitting || statusBusy || subtaskBusy) {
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
    editLoading = false;
    editHistoryLoading = false;
    editSubtasksLoading = false;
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
      const updated = await setSubtaskCompleted(id, completed, workItemId);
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
      await deleteSubtask(id, workItemId);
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
  });
</script>

<section class="pending-view" aria-labelledby="pending-work-title">
  <div class="pending-toolbar">
    <div class="pending-heading">
      <h2 id="pending-work-title">{statusLabel}</h2>
      <p class="pending-count">{countLabel}</p>
    </div>
    {#if isPendingFilter}
      <Button onclick={openCreateDialog} disabled={creating || editOpen}>新增工作</Button>
    {/if}
  </div>

  <div class="status-filter" role="group" aria-label="按状态筛选工作" data-status-filter-group>
    {#each WORK_ITEM_LIFECYCLE_STATUSES as status (status)}
      <button
        type="button"
        class="status-filter__option"
        data-status-filter={status}
        aria-pressed={statusFilter === status}
        disabled={loading || refreshing}
        onclick={() => void selectStatus(status)}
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

  {#if failure !== null}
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
      busy={refreshing || creating || editLoading || editSubmitting || statusBusy}
      onEdit={(workItemId) => void openEdit(workItemId)}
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
  error={editError}
  onSubmit={(input) => void submitEdit(input)}
  onStatusAction={(action) => void submitStatus(action)}
  onReloadHistory={() => void reloadHistory()}
  onAddSubtask={(title) => addSubtask(title)}
  onToggleSubtask={(id, completed) => void toggleSubtask(id, completed)}
  onDeleteSubtask={(id) => void removeSubtask(id)}
  onReloadSubtasks={() => void reloadSubtasks()}
  onCancel={closeEditDialog}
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
