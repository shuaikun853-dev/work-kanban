/**
 * 业务时区固定为 Asia/Shanghai：把 UTC RFC3339 时间格式化为 `HH:mm`。
 *
 * 与 `healthFormat.ts` 的完整日期时间不同，复盘面板只展示到岗/计划时刻；
 * 解析失败时退化为原始字符串，不让页面渲染失败。
 */

const BEIJING_CLOCK_FORMATTER = new Intl.DateTimeFormat('zh-CN', {
  timeZone: 'Asia/Shanghai',
  hour: '2-digit',
  minute: '2-digit',
  hour12: false
});

export function formatBeijingClockTime(value: string): string {
  const trimmed = value.trim();
  if (trimmed.length === 0) {
    return '未知';
  }
  const timestamp = Date.parse(trimmed);
  if (Number.isNaN(timestamp)) {
    return trimmed;
  }
  try {
    return BEIJING_CLOCK_FORMATTER.format(new Date(timestamp));
  } catch {
    return trimmed;
  }
}
