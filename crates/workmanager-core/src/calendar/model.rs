//! 工作日历领域模型。
//!
//! 只表达“工作日/休息日”和“来源”。普通日期不落库，由周历规则推断并标记 `default`；
//! 官方数据与用户手动覆盖分别存储，手动覆盖优先级最高（DEC-037）。

use chrono::{Datelike, NaiveDate, Weekday};
use serde::Serialize;

/// 工作日。
pub const DAY_TYPE_WORKDAY: &str = "workday";
/// 休息日。
pub const DAY_TYPE_RESTDAY: &str = "restday";

/// 国务院办公厅年度通知导入的官方数据。
pub const SOURCE_OFFICIAL: &str = "official";
/// 用户手动覆盖（含公司临时调整、周末加班）。
pub const SOURCE_MANUAL: &str = "manual";
/// 没有官方/手动数据时按周历推断。
pub const SOURCE_DEFAULT: &str = "default";

/// 解析日期类型；只接受工作日/休息日。
pub fn parse_day_type(raw: &str) -> Option<&'static str> {
    match raw {
        DAY_TYPE_WORKDAY => Some(DAY_TYPE_WORKDAY),
        DAY_TYPE_RESTDAY => Some(DAY_TYPE_RESTDAY),
        _ => None,
    }
}

/// 无官方/手动数据时的周历推断：周一至周五工作日，周六周日休息日。
pub fn default_day_type(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Sat | Weekday::Sun => DAY_TYPE_RESTDAY,
        _ => DAY_TYPE_WORKDAY,
    }
}

/// 某业务日期的有效日历信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarDay {
    /// `YYYY-MM-DD`。
    pub date: String,
    pub day_type: String,
    pub source: String,
    pub note: Option<String>,
    /// 是否为当前业务日期（Asia/Shanghai）。
    pub is_today: bool,
}

/// 一个月的工作日历视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarMonth {
    pub year: i32,
    pub month: u32,
    pub days: Vec<CalendarDay>,
}

/// 数据库中实际存的一行（官方或手动）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredDay {
    pub day_type: String,
    pub source: String,
    pub note: Option<String>,
}

impl CalendarMonth {
    /// 便于测试断言：按日期查一天。
    pub fn day(&self, date: &str) -> Option<&CalendarDay> {
        self.days.iter().find(|day| day.date == date)
    }
}
