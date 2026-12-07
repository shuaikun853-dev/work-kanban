/**
 * 业务日期纯展示工具（WorkManager 业务时区固定 Asia/Shanghai，UTC+08:00）。
 *
 * 只做字符串与中文展示转换，不读取数据库、不修改业务状态、不写任何持久化存储。
 *
 * 时区口径（AGENTS.md / PRD / 技术设计）：
 * - 业务日期字符串固定为 `YYYY-MM-DD`，按 Asia/Shanghai 解释；
 * - 计算与格式化只用该固定偏移（`+08:00`），**不依赖浏览器本地时区**，
 *   也不依赖 `new Date().getFullYear()` 这类本地时间 API；
 * - Asia/Shanghai 自 1991 年起无夏令时，使用固定 +08:00 与后端业务日期口径一致。
 *
 * 解析失败时退化展示原始字符串，绝不因为日期格式问题让页面渲染失败。
 */

/** 业务时区固定 UTC 偏移（Asia/Shanghai，+08:00）。 */
export const BUSINESS_UTC_OFFSET_MINUTES = 8 * 60;
const BUSINESS_UTC_OFFSET_MS = BUSINESS_UTC_OFFSET_MINUTES * 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;

const BUSINESS_DATE_PATTERN = /^(\d{4})-(\d{2})-(\d{2})$/;
const WEEKDAY_LABELS = ['星期日', '星期一', '星期二', '星期三', '星期四', '星期五', '星期六'] as const;

interface BusinessDateParts {
  readonly year: number;
  readonly month: number;
  readonly day: number;
  /** 该日期在 UTC 日历上的毫秒时间戳（仅用于无时区的日期差/加天计算）。 */
  readonly utcMs: number;
}

/** 解析 `YYYY-MM-DD`；日期不存在（如 2026-02-30）或格式不符时返回 `null`。 */
function parseBusinessDate(value: string): BusinessDateParts | null {
  const match = BUSINESS_DATE_PATTERN.exec(value.trim());
  if (match === null) {
    return null;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const utcMs = Date.UTC(year, month - 1, day);
  const date = new Date(utcMs);
  if (
    date.getUTCFullYear() !== year ||
    date.getUTCMonth() !== month - 1 ||
    date.getUTCDate() !== day
  ) {
    return null;
  }
  return { year, month, day, utcMs };
}

/** 是否为合法的业务日期字符串 `YYYY-MM-DD`。 */
export function isBusinessDate(value: string): boolean {
  return parseBusinessDate(value) !== null;
}

function pad2(value: number): string {
  return String(value).padStart(2, '0');
}

function formatUtcMs(utcMs: number): string {
  const date = new Date(utcMs);
  return `${date.getUTCFullYear()}-${pad2(date.getUTCMonth() + 1)}-${pad2(date.getUTCDate())}`;
}

/**
 * 在业务日期上加减自然日，返回 `YYYY-MM-DD`。
 * 非法输入原样返回，便于界面退化展示而不崩溃。
 */
export function addBusinessDays(date: string, days: number): string {
  const parsed = parseBusinessDate(date);
  if (parsed === null || !Number.isInteger(days)) {
    return date;
  }
  return formatUtcMs(parsed.utcMs + days * DAY_MS);
}

/** 两个合法业务日期相差的自然日数（`left - right`）；非法输入返回 `null`。 */
export function businessDateDiff(left: string, right: string): number | null {
  const leftParts = parseBusinessDate(left);
  const rightParts = parseBusinessDate(right);
  if (leftParts === null || rightParts === null) {
    return null;
  }
  return Math.round((leftParts.utcMs - rightParts.utcMs) / DAY_MS);
}

/**
 * 当前业务日期（Asia/Shanghai，`YYYY-MM-DD`）。
 *
 * 只在界面需要默认日期（例如安排日期对话框的默认值）时作为兜底；
 * 权威业务日期始终来自后端快照的 `businessDate`。
 */
export function todayBusinessDate(now: Date = new Date()): string {
  return formatUtcMs(now.getTime() + BUSINESS_UTC_OFFSET_MS);
}

/** 展示为 `2026年12月3日`；非法输入原样返回。 */
export function formatBusinessDate(date: string): string {
  const parsed = parseBusinessDate(date);
  if (parsed === null) {
    return date;
  }
  return `${parsed.year}年${parsed.month}月${parsed.day}日`;
}

/** 展示为 `12月3日`；非法输入原样返回。 */
export function formatBusinessMonthDay(date: string): string {
  const parsed = parseBusinessDate(date);
  if (parsed === null) {
    return date;
  }
  return `${parsed.month}月${parsed.day}日`;
}

/** 展示为中文星期；非法输入返回空字符串。 */
export function formatBusinessWeekday(date: string): string {
  const parsed = parseBusinessDate(date);
  if (parsed === null) {
    return '';
  }
  return WEEKDAY_LABELS[new Date(parsed.utcMs).getUTCDay()] ?? '';
}

/** 展示为 `12月3日 星期四`；非法输入原样返回。 */
export function formatBusinessDateWithWeekday(date: string): string {
  const parsed = parseBusinessDate(date);
  if (parsed === null) {
    return date;
  }
  return `${formatBusinessMonthDay(date)} ${formatBusinessWeekday(date)}`;
}

/**
 * 相对业务日期展示：今天 / 明天 / 昨天，其余回退为 `12月5日`。
 * `referenceDate` 是业务日期基准（通常取快照的 `businessDate`）。
 */
export function formatRelativeBusinessDate(date: string, referenceDate: string): string {
  const diff = businessDateDiff(date, referenceDate);
  if (diff === 0) {
    return '今天';
  }
  if (diff === 1) {
    return '明天';
  }
  if (diff === -1) {
    return '昨天';
  }
  return formatBusinessMonthDay(date);
}

/**
 * 计划日期的简短组合标签：`明天 · 12月4日 星期五`。
 * 用于未来 7 天等需要同时表达相对日期与具体日期的区域标题；今天/明天才附相对词。
 */
export function formatPlanDateLabel(date: string, referenceDate: string): string {
  const relative = formatRelativeBusinessDate(date, referenceDate);
  const absolute = formatBusinessDateWithWeekday(date);
  if (relative === '今天' || relative === '明天' || relative === '昨天') {
    return `${relative} · ${absolute}`;
  }
  return absolute;
}
