//! 工作日历 SQL 访问（只允许由 Rust Core 调用）。
//!
//! 所有 SQL 使用参数绑定；事务边界由 [`super::service::CalendarService`] 通过
//! [`crate::database::Database::write_transaction`] 建立。官方数据与手动覆盖分别存储，
//! 读取时手动覆盖优先。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::database::connection::map_sqlite_error;

use super::data::OfficialDay;
use super::error::CalendarError;
use super::model::StoredDay;

/// 读取某日的有效存储行：手动覆盖优先于官方数据。
pub(crate) fn find(
    connection: &Connection,
    database_path: &Path,
    date: &str,
) -> Result<Option<StoredDay>, CalendarError> {
    connection
        .query_row(
            "SELECT day_type, source, note \
             FROM calendar_days \
             WHERE calendar_date = ?1 \
             ORDER BY CASE source WHEN 'manual' THEN 0 ELSE 1 END \
             LIMIT 1",
            params![date],
            |row| {
                Ok(StoredDay {
                    day_type: row.get(0)?,
                    source: row.get(1)?,
                    note: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(|error| map_error("查询工作日历", database_path, error))
}

/// 读取日期范围 [start, end] 内全部存储行；同一日期手动覆盖排在官方数据之前。
pub(crate) fn list_range(
    connection: &Connection,
    database_path: &Path,
    start: &str,
    end: &str,
) -> Result<Vec<(String, StoredDay)>, CalendarError> {
    let mut statement = connection
        .prepare(
            "SELECT calendar_date, day_type, source, note \
             FROM calendar_days \
             WHERE calendar_date BETWEEN ?1 AND ?2 \
             ORDER BY calendar_date ASC, CASE source WHEN 'manual' THEN 0 ELSE 1 END",
        )
        .map_err(|error| map_error("准备查询工作日历", database_path, error))?;
    let rows = statement
        .query_map(params![start, end], |row| {
            Ok((
                row.get::<_, String>(0)?,
                StoredDay {
                    day_type: row.get(1)?,
                    source: row.get(2)?,
                    note: row.get(3)?,
                },
            ))
        })
        .map_err(|error| map_error("读取工作日历", database_path, error))?;

    let mut days = Vec::new();
    for row in rows {
        days.push(row.map_err(|error| map_error("解析工作日历", database_path, error))?);
    }
    Ok(days)
}

/// 用内置年度数据整体替换官方行；手动覆盖行不受影响。
pub(crate) fn replace_official(
    transaction: &Transaction<'_>,
    database_path: &Path,
    days: &[OfficialDay],
    updated_at: &str,
) -> Result<(), CalendarError> {
    transaction
        .execute("DELETE FROM calendar_days WHERE source = 'official'", [])
        .map_err(|error| map_error("清理旧官方日历", database_path, error))?;
    let mut statement = transaction
        .prepare(
            "INSERT INTO calendar_days (calendar_date, source, day_type, note, updated_at) \
             VALUES (?1, 'official', ?2, ?3, ?4) \
             ON CONFLICT(calendar_date, source) DO UPDATE SET \
               day_type = excluded.day_type, \
               note = excluded.note, \
               updated_at = excluded.updated_at",
        )
        .map_err(|error| map_error("准备写入官方日历", database_path, error))?;
    for day in days {
        statement
            .execute(params![day.date, day.day_type, day.note, updated_at])
            .map_err(|error| map_error("写入官方日历", database_path, error))?;
    }
    Ok(())
}

/// 写入或更新某日的手动覆盖。
pub(crate) fn upsert_manual(
    transaction: &Transaction<'_>,
    database_path: &Path,
    date: &str,
    day_type: &str,
    note: Option<&str>,
    updated_at: &str,
) -> Result<(), CalendarError> {
    transaction
        .execute(
            "INSERT INTO calendar_days (calendar_date, source, day_type, note, updated_at) \
             VALUES (?1, 'manual', ?2, ?3, ?4) \
             ON CONFLICT(calendar_date, source) DO UPDATE SET \
               day_type = excluded.day_type, \
               note = excluded.note, \
               updated_at = excluded.updated_at",
            params![date, day_type, note, updated_at],
        )
        .map(|_| ())
        .map_err(|error| map_error("保存工作日历手动覆盖", database_path, error))
}

/// 删除某日的手动覆盖；返回是否确实删除了一行。
pub(crate) fn delete_manual(
    transaction: &Transaction<'_>,
    database_path: &Path,
    date: &str,
) -> Result<bool, CalendarError> {
    transaction
        .execute(
            "DELETE FROM calendar_days WHERE calendar_date = ?1 AND source = 'manual'",
            params![date],
        )
        .map(|deleted| deleted > 0)
        .map_err(|error| map_error("清除工作日历手动覆盖", database_path, error))
}

fn map_error(context: &'static str, database_path: &Path, error: rusqlite::Error) -> CalendarError {
    CalendarError::Database(map_sqlite_error(context, database_path, error))
}
