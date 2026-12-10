/**
 * M4 历史查询、日报、周报和月报 IPC 契约（前端唯一契约来源）。
 *
 * 字段必须与 Rust `reports` 读模型及 `src-tauri/src/commands/reports.rs` 的
 * serde camelCase 输出逐字段一致。日报是已保存的历史快照；前端不得自行推断
 * 某日执行结果，也不得把生命周期状态与每日执行结果混为一谈。
 */

import type { WorkLogDto } from './dailyWork';
import type { WorkItemHistoryDto } from './workItems';

export const GET_DAILY_REPORT_COMMAND = 'get_daily_report' as const;
export const GET_PERIOD_REPORT_COMMAND = 'get_period_report' as const;
export const QUERY_HISTORY_COMMAND = 'query_history' as const;
export const LIST_HISTORY_WORK_ITEMS_COMMAND = 'list_history_work_items' as const;

/** `weekly` 与 `monthly` 报告周期。 */
export type ReportPeriod = 'week' | 'month';

/** 日报条目来源。 */
export type ReportSource = 'planned' | 'unplanned';

/** 每日执行结果；未确认时为 null。 */
export type ReportResult = 'completed' | 'progressed' | 'not_executed';

/** 日报复盘状态；not_started 表示该日没有复盘记录。 */
export type ReportReviewStatus =
  | 'not_started'
  | 'pending'
  | 'in_progress'
  | 'completed'
  | 'skipped';

/** 一条日报条目。 */
export interface ReportItemDto {
  /** 稳定工作事项 ID；档案清理后仍来自已保存快照。 */
  readonly workItemId: string | null;
  /** 生成当时的标题快照。 */
  readonly title: string;
  readonly projectId: string | null;
  readonly projectName: string | null;
  readonly source: ReportSource;
  readonly result: ReportResult | null;
  /** 当天存在生命周期完成事实（M1 直接完成或 M3 复盘确认完成）。 */
  readonly lifecycleCompleted: boolean;
  readonly summary: string | null;
  readonly nextStep: string | null;
  readonly sortOrder: number;
}

/** 当天有完成事实的唯一事项；没有日报计划条目的完成事项也在这里。 */
export interface DailyCompletedItemDto {
  readonly workItemId: string;
  readonly title: string;
  readonly projectName: string | null;
}

/** 项目分布。 */
export interface ProjectDistributionDto {
  readonly projectId: string | null;
  readonly projectName: string | null;
  readonly itemCount: number;
}

/** 某个工作日期的日报。 */
export interface DailyReportDto {
  readonly workDate: string;
  readonly reviewStatus: ReportReviewStatus;
  readonly reviewConfirmed: boolean;
  readonly noWorkConfirmed: boolean;
  readonly plannedCount: number;
  /** 当天完成事项数：M3 复盘确认完成 + 生命周期完成事件，按事项去重。 */
  readonly completedCount: number;
  readonly progressedCount: number;
  readonly notExecutedCount: number;
  readonly unplannedCount: number;
  /** 尚未确认结果、且当天没有完成事实的计划项数。 */
  readonly unconfirmedCount: number;
  readonly items: readonly ReportItemDto[];
  readonly completedItems: readonly DailyCompletedItemDto[];
  readonly projectDistribution: readonly ProjectDistributionDto[];
  readonly generatedAt: string;
}

/** 周报/月报聚合的事项。 */
export interface PeriodItemDto {
  readonly workItemId: string | null;
  readonly title: string;
  readonly projectName: string | null;
  readonly plannedCount: number;
  readonly executedCount: number;
  readonly completed: boolean;
  readonly progressed: boolean;
  readonly notExecutedCount: number;
  readonly unconfirmedCount: number;
}

/** 周报/月报中的一天执行摘要。 */
export interface PeriodDayDto {
  readonly workDate: string;
  readonly reviewStatus: ReportReviewStatus;
  readonly reviewConfirmed: boolean;
  readonly plannedCount: number;
  readonly executedCount: number;
  readonly completedCount: number;
  readonly progressedCount: number;
  readonly notExecutedCount: number;
  readonly unconfirmedCount: number;
}

/** 未完成事项已有的后续计划。 */
export interface FollowUpPlanDto {
  readonly workItemId: string | null;
  readonly title: string;
  readonly projectName: string | null;
  readonly nextStep: string;
  readonly workDate: string;
}

/** 周报/月报；四项统计分别展示，不合并为完成率。 */
export interface PeriodReportDto {
  readonly period: ReportPeriod;
  readonly label: string;
  readonly fromDate: string;
  readonly toDate: string;
  readonly uniqueWorkItemCount: number;
  readonly dailyPlanCount: number;
  readonly dailyExecutionCount: number;
  readonly completedWorkItemCount: number;
  readonly unexecutedCount: number;
  readonly unconfirmedCount: number;
  readonly items: readonly PeriodItemDto[];
  readonly projectDistribution: readonly ProjectDistributionDto[];
  readonly days: readonly PeriodDayDto[];
  readonly followUpPlans: readonly FollowUpPlanDto[];
}

/** 历史筛选项中的工作事项；仅存在于日报快照的已清理事项状态为 null。 */
export interface HistoryWorkItemDto {
  readonly id: string;
  readonly title: string;
  readonly projectId: string | null;
  readonly projectName: string | null;
  readonly lifecycleStatus: string | null;
}

/** 一条历史执行记录。 */
export interface HistoryEntryDto {
  readonly workDate: string;
  readonly workItemId: string | null;
  readonly title: string;
  readonly projectId: string | null;
  readonly projectName: string | null;
  readonly source: ReportSource;
  readonly result: ReportResult | null;
  readonly summary: string | null;
  readonly reviewStatus: ReportReviewStatus;
  readonly reviewConfirmed: boolean;
}

/** 历史查询结果。 */
export interface HistoryResultDto {
  readonly workItems: readonly HistoryWorkItemDto[];
  readonly entries: readonly HistoryEntryDto[];
  readonly workLogs: readonly WorkLogDto[];
  readonly statusHistory: readonly WorkItemHistoryDto[];
}

/** 历史查询条件；字段为空表示不限定。 */
export interface HistoryQueryInput {
  readonly workItemId?: string | null;
  readonly projectId?: string | null;
  readonly status?: string | null;
  readonly fromDate?: string | null;
  readonly toDate?: string | null;
}
