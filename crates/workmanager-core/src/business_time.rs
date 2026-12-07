//! 业务时区与可注入时钟。
//!
//! 业务时区固定为 `Asia/Shanghai`（UTC+8，无夏令时，DEC-025）。所有业务日期字符串为
//! `YYYY-MM-DD`，时间戳为 UTC RFC3339 毫秒。
//!
//! Debug 构建允许通过 `WORKMANAGER_TEST_CLOCK_FILE`（文件内容为 RFC3339 时刻，每次读取时
//! 重新读取文件）驱动隔离环境中的时间相关阶段联测；Release 构建不读取该变量。

use chrono::{DateTime, FixedOffset, NaiveDate, SecondsFormat, Utc};

/// 业务时区固定偏移（秒）。
pub const BUSINESS_UTC_OFFSET_SECONDS: i32 = 8 * 3600;

/// 业务时区固定偏移。
pub fn business_offset() -> FixedOffset {
    FixedOffset::east_opt(BUSINESS_UTC_OFFSET_SECONDS).expect("业务时区偏移固定有效")
}

/// 当前 UTC 时刻（毫秒精度）。
pub fn now_utc() -> DateTime<Utc> {
    #[cfg(debug_assertions)]
    if let Some(overridden) = debug_clock_override() {
        return overridden;
    }
    Utc::now()
}

/// 当前 UTC 时间戳，RFC3339 毫秒。
pub fn now_utc_string() -> String {
    now_utc().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// 当前业务时区时刻。
pub fn now_local() -> DateTime<FixedOffset> {
    now_utc().with_timezone(&business_offset())
}

/// 当前业务日期。
pub fn today() -> NaiveDate {
    now_local().date_naive()
}

/// 严格解析 `YYYY-MM-DD`；不接受补零缺失、前后空白或其他格式。
pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?;
    (date.format("%Y-%m-%d").to_string() == raw).then_some(date)
}

#[cfg(debug_assertions)]
fn debug_clock_override() -> Option<DateTime<Utc>> {
    let path = std::env::var_os("WORKMANAGER_TEST_CLOCK_FILE")?;
    let text = std::fs::read_to_string(path).ok()?;
    DateTime::parse_from_rfc3339(text.trim())
        .ok()
        .map(|value| value.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::parse_date;

    #[test]
    fn parse_date_is_strict() {
        assert!(parse_date("2026-12-07").is_some());
        assert!(parse_date("2026-2-7").is_none());
        assert!(parse_date(" 2026-12-07").is_none());
        assert!(parse_date("2026-02-30").is_none());
    }
}
