//! `settings` 表的参数化 SQL 访问。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::database::connection::map_sqlite_error;

use super::error::SettingsError;

/// 读取一个原始 JSON 值。
pub(crate) fn get_raw(
    connection: &Connection,
    database_path: &Path,
    key: &str,
) -> Result<Option<String>, SettingsError> {
    connection
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| map_error("读取应用设置", database_path, error))
}

/// 写入或更新一个 JSON 值。
pub(crate) fn put_raw(
    transaction: &Transaction<'_>,
    database_path: &Path,
    key: &str,
    value_json: &str,
    updated_at: &str,
) -> Result<(), SettingsError> {
    transaction
        .execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, \
               updated_at = excluded.updated_at",
            params![key, value_json, updated_at],
        )
        .map(|_| ())
        .map_err(|error| map_error("保存应用设置", database_path, error))
}

/// 删除一个设置项；返回是否确实删除。
pub(crate) fn delete(
    transaction: &Transaction<'_>,
    database_path: &Path,
    key: &str,
) -> Result<bool, SettingsError> {
    transaction
        .execute("DELETE FROM settings WHERE key = ?1", params![key])
        .map(|deleted| deleted > 0)
        .map_err(|error| map_error("删除应用设置", database_path, error))
}

fn map_error(context: &'static str, database_path: &Path, error: rusqlite::Error) -> SettingsError {
    SettingsError::Database(map_sqlite_error(context, database_path, error))
}
