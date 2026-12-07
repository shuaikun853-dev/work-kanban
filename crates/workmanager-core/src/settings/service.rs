//! 应用设置应用服务：上班时间与 Toast 授权。
//!
//! 只读写既有 `settings` 表；缺省值表示未设置（上班时间没有默认值，DEC-038）。

use chrono::NaiveTime;

use crate::business_time;
use crate::database::Database;

use super::error::SettingsError;
use super::model::{AppSettings, REMINDER_WINDOW_END, TOAST_ENABLED_KEY, WORK_START_TIME_KEY};
use super::repository;

/// 应用设置服务（无状态）。
pub struct SettingsService;

impl SettingsService {
    /// 读取业务设置；缺失项使用“未设置/关闭”语义。
    pub fn load(database: &Database) -> Result<AppSettings, SettingsError> {
        Ok(AppSettings {
            work_start_time: Self::work_start_time(
                database.connection(),
                database.database_path(),
            )?,
            reminder_window_end: REMINDER_WINDOW_END.to_string(),
            toast_enabled: Self::toast_enabled(database.connection(), database.database_path())?,
        })
    }

    /// 保存或清除上班时间。只接受严格的 `HH:mm`；`None` 表示清除。
    pub fn set_work_start_time(
        database: &mut Database,
        raw: Option<&str>,
    ) -> Result<AppSettings, SettingsError> {
        let normalized = match raw.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => Some(normalize_work_start_time(value)?),
            None => None,
        };
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            match normalized.as_deref() {
                Some(value) => repository::put_raw(
                    transaction,
                    &database_path,
                    WORK_START_TIME_KEY,
                    &serde_json::to_string(value).expect("字符串序列化不会失败"),
                    &timestamp,
                )?,
                None => {
                    repository::delete(transaction, &database_path, WORK_START_TIME_KEY)?;
                }
            }
            Ok::<(), SettingsError>(())
        })?;
        Self::load(database)
    }

    /// 保存 Windows Toast 授权状态（快捷方式由 Tauri 层在授权后创建/清理）。
    pub fn set_toast_enabled(
        database: &mut Database,
        enabled: bool,
    ) -> Result<AppSettings, SettingsError> {
        let timestamp = business_time::now_utc_string();
        let database_path = database.database_path().to_path_buf();
        database.write_transaction(move |transaction| {
            repository::put_raw(
                transaction,
                &database_path,
                TOAST_ENABLED_KEY,
                if enabled { "true" } else { "false" },
                &timestamp,
            )
        })?;
        Self::load(database)
    }

    /// 事务外读取上班时间；无设置或值损坏时按调用方语义处理。
    pub(crate) fn work_start_time(
        connection: &rusqlite::Connection,
        database_path: &std::path::Path,
    ) -> Result<Option<String>, SettingsError> {
        let Some(raw) = repository::get_raw(connection, database_path, WORK_START_TIME_KEY)? else {
            return Ok(None);
        };
        let value: String =
            serde_json::from_str(&raw).map_err(|_| SettingsError::InvalidStoredValue)?;
        Ok(Some(normalize_work_start_time(&value)?))
    }

    /// 事务外读取 Toast 授权；缺失表示关闭。
    pub(crate) fn toast_enabled(
        connection: &rusqlite::Connection,
        database_path: &std::path::Path,
    ) -> Result<bool, SettingsError> {
        let Some(raw) = repository::get_raw(connection, database_path, TOAST_ENABLED_KEY)? else {
            return Ok(false);
        };
        serde_json::from_str(&raw).map_err(|_| SettingsError::InvalidStoredValue)
    }
}

/// 严格 `HH:mm`：`09:00` 合法，`9:00`、`09:00:00`、空白或其他格式拒绝。
fn normalize_work_start_time(raw: &str) -> Result<String, SettingsError> {
    let time =
        NaiveTime::parse_from_str(raw, "%H:%M").map_err(|_| SettingsError::InvalidWorkStartTime)?;
    let normalized = time.format("%H:%M").to_string();
    if normalized != raw {
        return Err(SettingsError::InvalidWorkStartTime);
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::normalize_work_start_time;

    #[test]
    fn work_start_time_is_strict_hh_mm() {
        assert_eq!(normalize_work_start_time("09:00").expect("合法"), "09:00");
        assert_eq!(normalize_work_start_time("18:29").expect("合法"), "18:29");
        for invalid in ["9:00", "09:0", "09:00:00", " 09:00", "24:00", ""] {
            assert!(
                normalize_work_start_time(invalid).is_err(),
                "{invalid} 不应通过"
            );
        }
    }
}
