//! 工作日历应用服务：官方数据导入、有效日期类型、上一个工作日、手动覆盖与月度视图。
//!
//! 优先级固定为：用户手动覆盖 > 官方年度数据 > 普通周历推断（DEC-037）。
//! 全部日期按 `Asia/Shanghai` 业务日期处理；写操作在 `IMMEDIATE` 事务内完成。

use std::collections::HashMap;

use chrono::{Days, NaiveDate};
use rusqlite::Connection;

use crate::business_time;
use crate::database::Database;

use super::data;
use super::error::CalendarError;
use super::model::{
    CalendarDay, CalendarMonth, DAY_TYPE_WORKDAY, SOURCE_DEFAULT, StoredDay, default_day_type,
    parse_day_type,
};
use super::repository;

/// 向前查找工作日的上限（约一年）；超过说明日历数据异常。
const MAX_WORKDAY_LOOKBACK_DAYS: u64 = 400;
/// 手动覆盖备注的最大长度。
const MAX_NOTE_CHARS: usize = 200;

/// 工作日历应用服务（无状态）。
pub struct CalendarService;

impl CalendarService {
    /// 用内置官方年度数据替换数据库中的官方行；手动覆盖不受影响。
    ///
    /// 启动时调用；幂等，任何失败整体回滚。
    pub fn import_builtin(database: &mut Database) -> Result<usize, CalendarError> {
        let days = data::load_builtin()?;
        let total = days.len();
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            repository::replace_official(transaction, &database_path, &days, &timestamp)
        })?;
        Ok(total)
    }

    /// 读取某日的有效日历信息。
    pub fn day(database: &Database, date: &str) -> Result<CalendarDay, CalendarError> {
        let date = parse_required_date(date)?;
        Self::day_for(database.connection(), database.database_path(), date)
    }

    /// 某日是否为工作日。
    pub fn is_workday(database: &Database, date: &str) -> Result<bool, CalendarError> {
        let date = parse_required_date(date)?;
        Ok(
            Self::effective_day(database.connection(), database.database_path(), date)?.day_type
                == DAY_TYPE_WORKDAY,
        )
    }

    /// 从给定日期向前取最近的工作日（不包含给定日期）。
    pub fn previous_workday(database: &Database, date: &str) -> Result<String, CalendarError> {
        let date = parse_required_date(date)?;
        let previous =
            Self::previous_workday_in(database.connection(), database.database_path(), date)?;
        Ok(previous.format("%Y-%m-%d").to_string())
    }

    /// 保存用户手动覆盖（工作日或休息日），返回保存后的有效日历。
    pub fn set_override(
        database: &mut Database,
        date: &str,
        day_type: &str,
        note: Option<&str>,
    ) -> Result<CalendarDay, CalendarError> {
        let parsed = parse_required_date(date)?;
        let day_type = parse_day_type(day_type).ok_or(CalendarError::InvalidDayType)?;
        let note = normalize_note(note)?;
        let date_text = parsed.format("%Y-%m-%d").to_string();
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        let stored_date = date_text.clone();
        let stored_type = day_type.to_string();

        database.write_transaction(move |transaction| {
            repository::upsert_manual(
                transaction,
                &database_path,
                &stored_date,
                &stored_type,
                note.as_deref(),
                &timestamp,
            )?;
            let stored = repository::find(transaction, &database_path, &stored_date)?
                .ok_or_else(|| CalendarError::DataInvalid("手动覆盖写入后无法读回".to_string()))?;
            Ok::<StoredDay, CalendarError>(stored)
        })?;

        Self::day(database, &date_text)
    }

    /// 清除手动覆盖；没有覆盖时按官方/默认返回，保持幂等。
    pub fn clear_override(
        database: &mut Database,
        date: &str,
    ) -> Result<CalendarDay, CalendarError> {
        let parsed = parse_required_date(date)?;
        let date_text = parsed.format("%Y-%m-%d").to_string();
        let database_path = database.database_path().to_path_buf();
        let stored_date = date_text.clone();
        database.write_transaction(move |transaction| {
            repository::delete_manual(transaction, &database_path, &stored_date)?;
            Ok::<(), CalendarError>(())
        })?;
        Self::day(database, &date_text)
    }

    /// 读取一个自然月的有效日历（含默认推断与来源）。
    pub fn month(
        database: &Database,
        year: i32,
        month: u32,
    ) -> Result<CalendarMonth, CalendarError> {
        let first = NaiveDate::from_ymd_opt(year, month, 1).ok_or(CalendarError::InvalidMonth)?;
        let next_month = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1)
        }
        .ok_or(CalendarError::InvalidMonth)?;
        let last = next_month.pred_opt().ok_or(CalendarError::InvalidMonth)?;
        let today = business_time::today();

        let start_text = first.format("%Y-%m-%d").to_string();
        let end_text = last.format("%Y-%m-%d").to_string();
        let rows = repository::list_range(
            database.connection(),
            database.database_path(),
            &start_text,
            &end_text,
        )?;

        // 手动覆盖先出现；同一日期保留第一行。
        let mut stored: HashMap<String, StoredDay> = HashMap::new();
        for (date, row) in rows {
            stored.entry(date).or_insert(row);
        }

        let mut days = Vec::new();
        let mut cursor = first;
        while cursor <= last {
            days.push(day_from(
                cursor,
                stored.get(&cursor.format("%Y-%m-%d").to_string()),
                today,
            ));
            cursor = cursor.succ_opt().ok_or(CalendarError::InvalidMonth)?;
        }

        Ok(CalendarMonth { year, month, days })
    }

    /// 事务内读取有效日期类型；供复盘等服务在同一事务中校验工作日期。
    pub(crate) fn effective_day(
        connection: &Connection,
        database_path: &std::path::Path,
        date: NaiveDate,
    ) -> Result<StoredDay, CalendarError> {
        let date_text = date.format("%Y-%m-%d").to_string();
        match repository::find(connection, database_path, &date_text)? {
            Some(row) => Ok(row),
            None => Ok(StoredDay {
                day_type: default_day_type(date).to_string(),
                source: SOURCE_DEFAULT.to_string(),
                note: None,
            }),
        }
    }

    /// 事务内取最近工作日（不包含给定日期）。
    pub(crate) fn previous_workday_in(
        connection: &Connection,
        database_path: &std::path::Path,
        date: NaiveDate,
    ) -> Result<NaiveDate, CalendarError> {
        let mut cursor = date;
        for _ in 0..MAX_WORKDAY_LOOKBACK_DAYS {
            cursor = cursor
                .checked_sub_days(Days::new(1))
                .ok_or(CalendarError::WorkdayNotFound)?;
            let day = Self::effective_day(connection, database_path, cursor)?;
            if day.day_type == DAY_TYPE_WORKDAY {
                return Ok(cursor);
            }
        }
        Err(CalendarError::WorkdayNotFound)
    }

    fn day_for(
        connection: &Connection,
        database_path: &std::path::Path,
        date: NaiveDate,
    ) -> Result<CalendarDay, CalendarError> {
        let stored = Self::effective_day(connection, database_path, date)?;
        Ok(day_from(date, Some(&stored), business_time::today()))
    }
}

fn day_from(date: NaiveDate, stored: Option<&StoredDay>, today: NaiveDate) -> CalendarDay {
    let (day_type, source, note) = match stored {
        Some(row) => (row.day_type.clone(), row.source.clone(), row.note.clone()),
        None => (
            default_day_type(date).to_string(),
            SOURCE_DEFAULT.to_string(),
            None,
        ),
    };
    CalendarDay {
        date: date.format("%Y-%m-%d").to_string(),
        day_type,
        source,
        note,
        is_today: date == today,
    }
}

fn parse_required_date(raw: &str) -> Result<NaiveDate, CalendarError> {
    business_time::parse_date(raw).ok_or(CalendarError::InvalidDate)
}

fn normalize_note(note: Option<&str>) -> Result<Option<String>, CalendarError> {
    let Some(note) = note else {
        return Ok(None);
    };
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_NOTE_CHARS {
        return Err(CalendarError::InvalidNote);
    }
    if trimmed.chars().any(|character| character.is_control()) {
        return Err(CalendarError::InvalidNote);
    }
    Ok(Some(trimmed.to_string()))
}
