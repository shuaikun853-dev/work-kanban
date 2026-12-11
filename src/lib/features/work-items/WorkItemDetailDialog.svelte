<script lang="ts">
  import type { AttachmentDto } from '../../contracts/attachments';
  import type { WorkLogDto } from '../../contracts/dailyWork';
  import type { ProjectDto } from '../../contracts/projects';
  import type {
    SubtaskDto,
    UpdateWorkItemInput,
    WorkItemActionName,
    WorkItemDto,
    WorkItemHistoryDto
  } from '../../contracts/workItems';
  import { ProjectIpcError, listProjects } from '../../bridge/projects';
  import {
    AttachmentIpcError,
    addAttachment,
    listAttachments,
    openAttachment,
    pickAttachmentFile,
    relinkAttachment,
    removeAttachment
  } from '../../bridge/attachments';
  import { listWorkLogs } from '../../bridge/dailyWork';
  import {
    WorkItemIpcError,
    createSubtask,
    deleteSubtask,
    getWorkItem,
    listSubtasks,
    listWorkItemHistory,
    setSubtaskCompleted,
    transitionWorkItem,
    updateWorkItem
  } from '../../bridge/workItems';
  import EditWorkItemDialog from './EditWorkItemDialog.svelte';

  interface DetailFailure {
    readonly code: string;
    readonly message: string;
  }

  interface Props {
    open: boolean;
    /** 要查看/编辑的工作事项 ID；切换 ID 时重新读取。 */
    workItemId: string | null;
    /** 关闭对话框（保存成功后也会调用）。 */
    onCancel: () => void;
    /** 保存或状态动作已提交成功；页面据此刷新权威快照。 */
    onMutated: () => void;
  }

  let { open, workItemId, onCancel, onMutated }: Props = $props();

  let request = $state(0);
  let loadedId = $state<string | null>(null);

  let item = $state<WorkItemDto | null>(null);
  let loading = $state(false);
  let error = $state<DetailFailure | null>(null);

  let submitting = $state(false);
  let statusBusy = $state(false);
  let subtaskBusy = $state(false);

  let projects = $state<ProjectDto[]>([]);
  let projectsLoading = $state(false);
  let projectsError = $state<string | null>(null);

  let history = $state<WorkItemHistoryDto[]>([]);
  let historyLoading = $state(false);
  let historyError = $state<DetailFailure | null>(null);

  let subtasks = $state<SubtaskDto[]>([]);
  let subtasksLoading = $state(false);
  let subtasksLoaded = $state(false);
  let subtasksError = $state<DetailFailure | null>(null);

  let workLogs = $state<WorkLogDto[]>([]);
  let workLogsLoading = $state(false);
  let workLogsLoaded = $state(false);
  let workLogsError = $state<DetailFailure | null>(null);

  let attachments = $state<AttachmentDto[]>([]);
  let attachmentsLoading = $state(false);
  let attachmentsLoaded = $state(false);
  let attachmentsError = $state<DetailFailure | null>(null);
  let attachmentBusy = $state(false);

  const projectOptions = $derived(
    projects.filter((project) => !project.isArchived || project.id === item?.projectId)
  );

  function toFailure(cause: unknown): DetailFailure {
    if (cause instanceof WorkItemIpcError) {
      return { code: cause.code, message: cause.message };
    }
    if (cause instanceof AttachmentIpcError) {
      return { code: cause.code, message: cause.message };
    }
    if (cause instanceof Error && cause.message.trim().length > 0) {
      return { code: 'frontend-unexpected-error', message: cause.message };
    }
    return { code: 'frontend-unexpected-error', message: '读取工作详情时发生未知异常，请重试。' };
  }

  function resetDetail(): void {
    item = null;
    error = null;
    loading = false;
    submitting = false;
    statusBusy = false;
    subtaskBusy = false;
    projects = [];
    projectsLoading = false;
    projectsError = null;
    history = [];
    historyLoading = false;
    historyError = null;
    subtasks = [];
    subtasksLoading = false;
    subtasksLoaded = false;
    subtasksError = null;
    workLogs = [];
    workLogsLoading = false;
    workLogsLoaded = false;
    workLogsError = null;
    attachments = [];
    attachmentsLoading = false;
    attachmentsLoaded = false;
    attachmentsError = null;
    attachmentBusy = false;
  }

  async function loadProjects(): Promise<void> {
    projectsLoading = true;
    projectsError = null;
    try {
      projects = await listProjects();
    } catch (cause: unknown) {
      projects = [];
      const code = cause instanceof ProjectIpcError ? cause.code : 'frontend-unexpected-error';
      projectsError = `项目列表加载失败（错误码：${code}）。仍可保存当前标题和其他字段。`;
    } finally {
      projectsLoading = false;
    }
  }

  async function load(id: string): Promise<void> {
    const current = request + 1;
    request = current;
    resetDetail();
    loading = true;
    historyLoading = true;
    subtasksLoading = true;
    workLogsLoading = true;
    attachmentsLoading = true;
    const projectsPromise = loadProjects();

    let subtaskFailure: DetailFailure | null = null;
    const subtasksPromise = listSubtasks(id).catch((cause: unknown) => {
      subtaskFailure = toFailure(cause);
      return [] as SubtaskDto[];
    });
    let workLogFailure: DetailFailure | null = null;
    const workLogsPromise = listWorkLogs(id).catch((cause: unknown) => {
      workLogFailure = toFailure(cause);
      return [] as WorkLogDto[];
    });
    let attachmentFailure: DetailFailure | null = null;
    const attachmentsPromise = listAttachments(id).catch((cause: unknown) => {
      attachmentFailure = toFailure(cause);
      return [] as AttachmentDto[];
    });

    try {
      const [loadedItem, loadedHistory, loadedSubtasks, loadedWorkLogs, loadedAttachments] =
        await Promise.all([
          getWorkItem(id),
          listWorkItemHistory(id),
          subtasksPromise,
          workLogsPromise,
          attachmentsPromise
        ]);
      await projectsPromise;
      if (current !== request) {
        return;
      }
      item = loadedItem;
      history = loadedHistory;
      subtasks = loadedSubtasks;
      subtasksError = subtaskFailure;
      subtasksLoaded = subtaskFailure === null;
      workLogs = loadedWorkLogs;
      workLogsError = workLogFailure;
      workLogsLoaded = workLogFailure === null;
      attachments = loadedAttachments;
      attachmentsError = attachmentFailure;
      attachmentsLoaded = attachmentFailure === null;
    } catch (cause: unknown) {
      await projectsPromise;
      if (current !== request) {
        return;
      }
      error = toFailure(cause);
    } finally {
      if (current === request) {
        loading = false;
        historyLoading = false;
        subtasksLoading = false;
        workLogsLoading = false;
        attachmentsLoading = false;
      }
    }
  }

  $effect(() => {
    const id = open ? workItemId : null;
    if (id === null) {
      if (loadedId !== null) {
        loadedId = null;
        request += 1;
        resetDetail();
      }
      return;
    }
    if (loadedId === id) {
      return;
    }
    loadedId = id;
    void load(id);
  });

  function closeIfIdle(): void {
    if (submitting || statusBusy || subtaskBusy) {
      return;
    }
    onCancel();
  }

  async function submitEdit(input: UpdateWorkItemInput): Promise<void> {
    if (
      submitting ||
      subtaskBusy ||
      !open ||
      item === null ||
      item.id !== input.id
    ) {
      return;
    }
    submitting = true;
    error = null;
    try {
      await updateWorkItem(input);
      submitting = false;
      onMutated();
      onCancel();
    } catch (cause: unknown) {
      error = toFailure(cause);
    } finally {
      submitting = false;
    }
  }

  async function submitStatus(action: WorkItemActionName): Promise<void> {
    if (statusBusy || submitting || subtaskBusy || historyLoading || !open || item === null) {
      return;
    }
    const current = request;
    statusBusy = true;
    error = null;
    try {
      const updated = await transitionWorkItem({ id: item.id, action });
      if (current !== request || !open) {
        return;
      }
      item = updated;
      history = [];
      historyError = null;
      historyLoading = true;
      onMutated();
      try {
        const refreshedHistory = await listWorkItemHistory(updated.id);
        if (current === request && open) {
          history = refreshedHistory;
        }
      } catch (cause: unknown) {
        if (current === request && open) {
          historyError = toFailure(cause);
        }
      } finally {
        if (current === request) {
          historyLoading = false;
        }
      }
    } catch (cause: unknown) {
      if (current === request) {
        error = toFailure(cause);
      }
    } finally {
      if (current === request) {
        statusBusy = false;
      }
    }
  }

  async function reloadHistory(): Promise<void> {
    if (!open || item === null || historyLoading || statusBusy) {
      return;
    }
    const current = request;
    historyLoading = true;
    historyError = null;
    try {
      const refreshed = await listWorkItemHistory(item.id);
      if (current === request && open) {
        history = refreshed;
      }
    } catch (cause: unknown) {
      if (current === request && open) {
        historyError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        historyLoading = false;
      }
    }
  }

  function canMutateSubtasks(): string | null {
    if (
      subtaskBusy ||
      submitting ||
      statusBusy ||
      historyLoading ||
      !subtasksLoaded ||
      !open ||
      item === null
    ) {
      return null;
    }
    return item.id;
  }

  async function addSubtask(title: string): Promise<boolean> {
    const workItemIdForMutation = canMutateSubtasks();
    if (workItemIdForMutation === null) {
      return false;
    }
    const current = request;
    subtaskBusy = true;
    subtasksError = null;
    try {
      const created = await createSubtask(workItemIdForMutation, title);
      if (current !== request || !open) {
        return false;
      }
      subtasks = [...subtasks, created];
      return true;
    } catch (cause: unknown) {
      if (current === request && open) {
        subtasksError = toFailure(cause);
      }
      return false;
    } finally {
      if (current === request) {
        subtaskBusy = false;
      }
    }
  }

  async function toggleSubtask(id: string, completed: boolean): Promise<void> {
    const workItemIdForMutation = canMutateSubtasks();
    if (workItemIdForMutation === null) {
      return;
    }
    const current = request;
    const previous = subtasks;
    subtaskBusy = true;
    subtasksError = null;
    subtasks = subtasks.map((row) => (row.id === id ? { ...row, isCompleted: completed } : row));
    try {
      const updated = await setSubtaskCompleted(workItemIdForMutation, id, completed);
      if (current !== request || !open) {
        return;
      }
      subtasks = subtasks.map((row) => (row.id === id ? updated : row));
    } catch (cause: unknown) {
      if (current === request && open) {
        subtasks = previous;
        subtasksError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        subtaskBusy = false;
      }
    }
  }

  async function removeSubtask(id: string): Promise<void> {
    const workItemIdForMutation = canMutateSubtasks();
    if (workItemIdForMutation === null) {
      return;
    }
    const current = request;
    subtaskBusy = true;
    subtasksError = null;
    try {
      await deleteSubtask(workItemIdForMutation, id);
      if (current !== request || !open) {
        return;
      }
      subtasks = subtasks.filter((row) => row.id !== id);
    } catch (cause: unknown) {
      if (current === request && open) {
        subtasksError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        subtaskBusy = false;
      }
    }
  }

  async function reloadSubtasks(): Promise<void> {
    if (!open || item === null || subtasksLoading || subtaskBusy) {
      return;
    }
    const current = request;
    subtasksLoading = true;
    subtasksError = null;
    try {
      const refreshed = await listSubtasks(item.id);
      if (current === request && open) {
        subtasks = refreshed;
        subtasksLoaded = true;
      }
    } catch (cause: unknown) {
      if (current === request && open) {
        subtasks = [];
        subtasksLoaded = false;
        subtasksError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        subtasksLoading = false;
      }
    }
  }

  async function reloadWorkLogs(): Promise<void> {
    if (!open || item === null || workLogsLoading) {
      return;
    }
    const current = request;
    workLogsLoading = true;
    workLogsError = null;
    try {
      const refreshed = await listWorkLogs(item.id);
      if (current === request && open) {
        workLogs = refreshed;
        workLogsLoaded = true;
      }
    } catch (cause: unknown) {
      if (current === request && open) {
        workLogs = [];
        workLogsLoaded = false;
        workLogsError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        workLogsLoading = false;
      }
    }
  }
  function canMutateAttachments(): string | null {
    if (attachmentBusy || submitting || !attachmentsLoaded || !open || item === null) {
      return null;
    }
    return item.id;
  }

  async function addAttachmentFlow(): Promise<boolean> {
    const workItemIdForMutation = canMutateAttachments();
    if (workItemIdForMutation === null) {
      return false;
    }
    const current = request;
    attachmentBusy = true;
    attachmentsError = null;
    try {
      const chosen = await pickAttachmentFile();
      if (chosen === null || current !== request || !open) {
        return false;
      }
      const created = await addAttachment(workItemIdForMutation, chosen);
      if (current !== request || !open) {
        return false;
      }
      attachments = [...attachments, created];
      return true;
    } catch (cause: unknown) {
      if (current === request && open) {
        attachmentsError = toFailure(cause);
      }
      return false;
    } finally {
      if (current === request) {
        attachmentBusy = false;
      }
    }
  }

  async function relinkAttachmentFlow(attachmentId: string): Promise<boolean> {
    if (canMutateAttachments() === null) {
      return false;
    }
    const current = request;
    attachmentBusy = true;
    attachmentsError = null;
    try {
      const chosen = await pickAttachmentFile();
      if (chosen === null || current !== request || !open) {
        return false;
      }
      const updated = await relinkAttachment(attachmentId, chosen);
      if (current !== request || !open) {
        return false;
      }
      attachments = attachments.map((row) => (row.id === attachmentId ? updated : row));
      return true;
    } catch (cause: unknown) {
      if (current === request && open) {
        attachmentsError = toFailure(cause);
      }
      return false;
    } finally {
      if (current === request) {
        attachmentBusy = false;
      }
    }
  }

  async function openAttachmentFile(attachmentId: string): Promise<void> {
    if (attachmentBusy || !open) {
      return;
    }
    const current = request;
    attachmentBusy = true;
    attachmentsError = null;
    try {
      await openAttachment(attachmentId);
    } catch (cause: unknown) {
      if (current === request && open) {
        attachmentsError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        attachmentBusy = false;
      }
    }
  }

  async function removeAttachmentRow(attachmentId: string): Promise<void> {
    if (canMutateAttachments() === null) {
      return;
    }
    const current = request;
    attachmentBusy = true;
    attachmentsError = null;
    try {
      await removeAttachment(attachmentId);
      if (current !== request || !open) {
        return;
      }
      attachments = attachments.filter((row) => row.id !== attachmentId);
    } catch (cause: unknown) {
      if (current === request && open) {
        attachmentsError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        attachmentBusy = false;
      }
    }
  }

  async function reloadAttachments(): Promise<void> {
    if (!open || item === null || attachmentsLoading || attachmentBusy) {
      return;
    }
    const current = request;
    attachmentsLoading = true;
    attachmentsError = null;
    try {
      const refreshed = await listAttachments(item.id);
      if (current === request && open) {
        attachments = refreshed;
        attachmentsLoaded = true;
      }
    } catch (cause: unknown) {
      if (current === request && open) {
        attachments = [];
        attachmentsLoaded = false;
        attachmentsError = toFailure(cause);
      }
    } finally {
      if (current === request) {
        attachmentsLoading = false;
      }
    }
  }
</script>

<EditWorkItemDialog
  open={open}
  item={item}
  {loading}
  projects={projectOptions}
  {projectsLoading}
  {projectsError}
  {submitting}
  {statusBusy}
  {history}
  {historyLoading}
  {historyError}
  subtasks={subtasks}
  {subtasksLoading}
  {subtasksLoaded}
  subtasksBusy={subtaskBusy}
  {subtasksError}
  workLogs={workLogs}
  {workLogsLoading}
  {workLogsLoaded}
  {workLogsError}
  attachments={attachments}
  {attachmentsLoading}
  {attachmentsLoaded}
  attachmentsBusy={attachmentBusy}
  {attachmentsError}
  error={error}
  onSubmit={(input) => void submitEdit(input)}
  onStatusAction={(action) => void submitStatus(action)}
  onReloadHistory={() => void reloadHistory()}
  onAddSubtask={(title) => addSubtask(title)}
  onToggleSubtask={(id, completed) => void toggleSubtask(id, completed)}
  onDeleteSubtask={(id) => void removeSubtask(id)}
  onReloadSubtasks={() => void reloadSubtasks()}
  onReloadWorkLogs={() => void reloadWorkLogs()}
  onAddAttachment={() => addAttachmentFlow()}
  onRelinkAttachment={(id) => relinkAttachmentFlow(id)}
  onOpenAttachment={(id) => void openAttachmentFile(id)}
  onRemoveAttachment={(id) => void removeAttachmentRow(id)}
  onReloadAttachments={() => void reloadAttachments()}
  onCancel={closeIfIdle}
/>
