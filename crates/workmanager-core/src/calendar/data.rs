//! 内置中国大陆工作日历数据。
//!
//! 每个年度 JSON 对应国务院办公厅的一份年度通知，记录公告标题、发文字号、发布日期和
//! 来源 URL，便于追溯；数据文件随版本维护，更新方式为新增/更新年度文件并登记到
//! [`BUILTIN_DATA`]。不联网获取数据，也不虚构官方安排（DEC-037）。

use std::collections::HashSet;

use chrono::Datelike;
use serde::Deserialize;

use crate::business_time;

use super::error::CalendarError;
use super::model::parse_day_type;

/// 编译期内置的年度数据文件。新增年度时在此登记并加入对应 JSON 文件。
const BUILTIN_DATA: [&str; 3] = [
    include_str!("../../data/calendar-cn-2025.json"),
    include_str!("../../data/calendar-cn-2026.json"),
    include_str!("../../data/calendar-cn-2027.json"),
];

/// 已校验的官方日历条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OfficialDay {
    pub date: String,
    pub day_type: String,
    pub note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CalendarDataFile {
    year: i32,
    announcement: Announcement,
    days: Vec<CalendarDataDay>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Announcement {
    title: String,
    document: String,
    published_on: String,
    url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CalendarDataDay {
    date: String,
    day_type: String,
    name: String,
}

/// 解析并校验全部内置年度数据。任何不一致都返回错误，由启动流程 fail-closed。
pub(crate) fn load_builtin() -> Result<Vec<OfficialDay>, CalendarError> {
    let mut all = Vec::new();
    let mut seen_dates = HashSet::new();
    let mut seen_years = HashSet::new();

    for raw in BUILTIN_DATA {
        let file: CalendarDataFile = serde_json::from_str(raw)
            .map_err(|error| CalendarError::DataInvalid(format!("JSON 解析失败：{error}")))?;
        if !(2000..=2100).contains(&file.year) {
            return Err(CalendarError::DataInvalid(format!(
                "年度超出支持范围：{}",
                file.year
            )));
        }
        if !seen_years.insert(file.year) {
            return Err(CalendarError::DataInvalid(format!(
                "年度数据重复：{}",
                file.year
            )));
        }
        let announcement = &file.announcement;
        if announcement.title.trim().is_empty()
            || announcement.document.trim().is_empty()
            || !announcement.published_on.starts_with("20")
            || !announcement.url.starts_with("https://www.gov.cn/")
        {
            return Err(CalendarError::DataInvalid(format!(
                "年度 {} 的公告元数据不完整",
                file.year
            )));
        }

        for day in file.days {
            let date = business_time::parse_date(&day.date)
                .ok_or_else(|| CalendarError::DataInvalid(format!("日期格式无效：{}", day.date)))?;
            if date.year() != file.year {
                return Err(CalendarError::DataInvalid(format!(
                    "日期 {} 不在年度 {} 内",
                    day.date, file.year
                )));
            }
            let day_type = parse_day_type(&day.day_type).ok_or_else(|| {
                CalendarError::DataInvalid(format!("日期 {} 的类型无效", day.date))
            })?;
            let name = day.name.trim();
            if name.is_empty() || name.chars().count() > 40 {
                return Err(CalendarError::DataInvalid(format!(
                    "日期 {} 的名称无效",
                    day.date
                )));
            }
            if !seen_dates.insert(day.date.clone()) {
                return Err(CalendarError::DataInvalid(format!(
                    "日期重复：{}",
                    day.date
                )));
            }
            all.push(OfficialDay {
                date: day.date,
                day_type: day_type.to_string(),
                note: name.to_string(),
            });
        }
    }

    all.sort_by(|left, right| left.date.cmp(&right.date));
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::load_builtin;

    #[test]
    fn builtin_data_is_valid_and_ordered() {
        let days = load_builtin().expect("内置日历数据有效");
        assert!(days.len() > 80);
        assert!(days.windows(2).all(|pair| pair[0].date < pair[1].date));
        assert!(
            days.iter()
                .any(|day| day.date == "2026-10-01" && day.day_type == "restday")
        );
        assert!(
            days.iter()
                .any(|day| day.date == "2026-09-20" && day.day_type == "workday")
        );
    }
}
