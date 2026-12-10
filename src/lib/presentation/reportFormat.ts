/**
 * M4 日报/周报/月报的纯展示文案。
 *
 * 只把 Rust Core 返回的稳定枚举转换为中文标签，不推断执行结果、不修改业务状态。
 */

import type { ReportResult, ReportReviewStatus, ReportSource } from '../contracts/reports';

/** 每日执行结果标签；计划外补录单独标识，未确认不伪装成任何结果。 */
export function reportResultLabel(
  result: ReportResult | null,
  source: ReportSource
): string {
  if (source === 'unplanned') {
    return '计划外补录';
  }
  switch (result) {
    case 'completed':
      return '已完成';
    case 'progressed':
      return '有推进未完成';
    case 'not_executed':
      return '未执行';
    default:
      return '未确认';
  }
}

/** 复盘状态标签；只有 completed 视为已确认。 */
export function reportReviewStatusLabel(status: ReportReviewStatus): string {
  switch (status) {
    case 'completed':
      return '复盘已确认';
    case 'skipped':
      return '复盘未确认（已跳过）';
    case 'pending':
    case 'in_progress':
      return '复盘未确认（进行中）';
    default:
      return '复盘未确认';
  }
}

/** 复盘未完成时的原因说明，用于日报顶部提示。 */
export function reportReviewReason(status: ReportReviewStatus): string {
  switch (status) {
    case 'skipped':
      return '这一天被明确跳过复盘，执行结果未确认。';
    case 'pending':
    case 'in_progress':
      return '复盘尚未完成，未确认的条目保持未确认。';
    default:
      return '这一天还没有复盘记录，执行结果未确认。';
  }
}

/** 结果徽标的语义色名称（由页面映射到 Design Token）。 */
export function reportResultTone(
  result: ReportResult | null,
  source: ReportSource
): 'completed' | 'progressed' | 'not_executed' | 'unconfirmed' | 'unplanned' {
  if (source === 'unplanned') {
    return 'unplanned';
  }
  return result ?? 'unconfirmed';
}
