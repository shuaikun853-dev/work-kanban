/**
 * M3 复盘、到岗、工作日历与设置 IPC 契约（前端唯一契约来源）。
 *
 * 字段必须与 Rust `daily_review` / `settings` / `calendar` 读模型及
 * `src-tauri/src/commands/review.rs` 的 serde camelCase 输出逐字段一致。
 * 复盘结果是“某工作日的执行事实”，与工作事项生命周期分开保存；
 * 前端不得自行推断或伪造执行结果。
 */

export const GET_REVIEW_SNAPSHOT_COMMAND = 'get_review_snapshot' as const;
export const START_REVIEW_COMMAND = 'start_review' as const;
export const CONFIRM_REVIEW_ITEM_COMMAND = 'confirm_review_item' as const;
export const ADD_UNPLANNED_REVIEW_ITEM_COMMAND = 'add_unplanned_review_item' as const;
export const COMPLETE_REVIEW_COMMAND = 'complete_review' as const;
export const CONFIRM_NO_WORK_COMMAND = 'confirm_no_work' as const;
export const SKIP_REVIEW_COMMAND = 'skip_review' as const;
export const RECORD_ARRIVAL_COMMAND = 'record_arrival' as const;
export const GET_APP_SETTINGS_COMMAND = 'get_app_settings' as const;
export const SET_WORK_START_TIME_COMMAND = 'set_work_start_time' as const;
export const SET_TOAST_ENABLED_COMMAND = 'set_toast_enabled' as const;
export const SET_AUTOSTART_COMMAND = 'set_autostart' as const;
export const GET_CALENDAR_MONTH_COMMAND = 'get_calendar_month' as const;
export const SET_CALENDAR_OVERRIDE_COMMAND = 'set_calendar_override' as const;
export const CLEAR_CALENDAR_OVERRIDE_COMMAND = 'clear_calendar_override' as const;
/** 用户主动退出应用（与托盘“退出”同一路径，停止后台提醒）。 */
export const QUIT_APP_COMMAND = 'quit_app' as const;

/** 复盘主状态；与 `daily_reviews.status` 的 CHECK 约束一致。 */
export type ReviewStatus = 'pending' | 'in_progress' | 'completed' | 'skipped';

/** 逐项结果；与 `daily_review_items.result` 一致。 */
export type ReviewResult = 'completed' | 'progressed' | 'not_executed';

/** 补录结果只能是已完成或有推进。 */
export type BackfillResult = 'completed' | 'progressed';

/** 复盘条目来源。 */
export type ReviewItemSource = 'planned' | 'unplanned';

/** 工作日历日期类型。 */
export type CalendarDayType = 'workday' | 'restday';

/** 工作日历来源：手动覆盖最优先。 */
export type CalendarSource = 'official' | 'manual' | 'default';

/** 某工作日的到岗记录。 */
export interface AttendanceDto {
  readonly workDate: string;
  /** 到岗时快照的计划上班时间（UTC RFC3339）；未设置上班时间时为 null。 */
  readonly plannedStartAt: string | null;
  readonly actualArrivalAt: string;
}

/** 一条复盘条目。 */
export interface ReviewItemDto {
  readonly id: string;
  readonly workItemId: string | null;
  readonly title: string;
  readonly projectName: string | null;
  readonly source: ReviewItemSource;
  readonly result: ReviewResult | null;
  readonly sortOrder: number;
}

/** 一次复盘的完整读模型。 */
export interface ReviewDto {
  readonly workDate: string;
  readonly status: ReviewStatus;
  readonly noWorkConfirmed: boolean;
  readonly planItemCount: number;
  readonly confirmedCount: number;
  readonly items: readonly ReviewItemDto[];
}

/** 工作总览/复盘页共用的权威快照。 */
export interface ReviewSnapshotDto {
  readonly businessDate: string;
  readonly previousWorkday: string;
  readonly todayIsWorkday: boolean;
  readonly workStartTime: string | null;
  readonly reminderWindowEnd: string;
  readonly todayAttendance: AttendanceDto | null;
  readonly activeReview: ReviewDto | null;
  readonly pendingReviewCount: number;
  /** 当前是否处于有效提醒时段且存在待复盘；用于页面刷新/启动时恢复提醒横幅。 */
  readonly reminderActive: boolean;
  /** 最近一次实际发送提醒的 UTC 时间；用于区分已关闭的旧提醒。 */
  readonly reminderLastSentAt: string | null;
  /** 上个工作日没有任何复盘记录时，总览允许主动开始一次空复盘。 */
  readonly canStartPreviousReview: boolean;
}

/** 设置页所需的业务设置与 Windows 集成状态。 */
export interface AppSettingsDto {
  readonly workStartTime: string | null;
  readonly reminderWindowEnd: string;
  readonly toastEnabled: boolean;
  readonly toastShortcutPath: string;
  readonly autostartEnabled: boolean;
  readonly autostartCommand: string | null;
}

/** 一天的工作日历。 */
export interface CalendarDayDto {
  readonly date: string;
  readonly dayType: CalendarDayType;
  readonly source: CalendarSource;
  readonly note: string | null;
  readonly isToday: boolean;
}

/** 一个月的工作日历。 */
export interface CalendarMonthDto {
  readonly year: number;
  readonly month: number;
  readonly days: readonly CalendarDayDto[];
}

/** 补录计划外工作的请求。 */
export interface AddUnplannedReviewItemInput {
  readonly workDate: string;
  readonly title: string;
  readonly projectId: string | null;
  readonly whatDone: string;
  readonly result: BackfillResult;
}
