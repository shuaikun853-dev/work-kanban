/**
 * 工作事项状态和历史事件的展示文字。
 *
 * 只做 Asia/Shanghai 界面上的中文标签。状态码仍以 Rust Core 返回的值为准。
 * M2 起状态历史新增 `planned`（安排日期）与 `started`（开始处理）事件；
 * M3 起新增 `progressed`（复盘确认有推进）。
 */

const STATUS_LABELS: Record<string, string> = {
  pending: '待安排',
  not_started: '未开始',
  in_progress: '进行中',
  completed: '已完成',
  abandoned: '已放弃'
};

const EVENT_LABELS: Record<string, string> = {
  planned: '安排日期',
  started: '开始处理',
  progressed: '复盘确认有推进',
  completed: '确认完成',
  abandoned: '放弃',
  restored: '恢复'
};

export function workItemStatusLabel(status: string): string {
  return STATUS_LABELS[status] ?? status;
}

export function workItemEventLabel(eventType: string): string {
  return EVENT_LABELS[eventType] ?? eventType;
}

/** 完成和放弃只对仍可安排或正在处理的事项开放。已完成和已放弃不走这两个按钮。 */
export function canFinishOrAbandon(status: string): boolean {
  return status === 'pending' || status === 'not_started' || status === 'in_progress';
}

/** 只有未开始/进行中的事项可以作为当前工作或出现在待完成列表。 */
export function isActiveLifecycleStatus(status: string | null): boolean {
  return status === 'not_started' || status === 'in_progress';
}

/** 已完成或已放弃事项不再出现在待完成列表，也不显示开始操作。 */
export function isFinishedLifecycleStatus(status: string | null): boolean {
  return status === 'completed' || status === 'abandoned';
}
