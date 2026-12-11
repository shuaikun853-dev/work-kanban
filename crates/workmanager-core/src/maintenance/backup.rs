//! SQLite 一致性备份、轮转与恢复（M5-03）。
//!
//! **已确认规则（用户 2026-12-11，DEC-041 / DEC-042）：**
//! - 只提供手动备份，保留最近 5 份（按文件名中的 UTC 时间戳轮转）。
//! - 备份使用 SQLite 在线备份 API，包含 WAL 中已提交的数据；先写临时文件，
//!   `integrity_check` 与 schema 校验通过后才发布到 `data/backups/`。
//! - 备份是普通 SQLite 文件，不加密（DEC-028）。
//! - 恢复前显式校验候选库并自动保留当前库；恢复成功后立即按保留规则清理，
//!   旧备份不能让到期数据重新出现在正常使用的库中。
//! - 任一失败都保留/恢复当前库，绝不让应用失去可用数据库。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags, params};
use uuid::Uuid;

use crate::business_time;
use crate::database::{Database, LATEST_SCHEMA_VERSION};
use crate::portable_paths::PortablePaths;

use super::error::MaintenanceError;
use super::model::{BackupEntry, BackupList, RestoreResult};
use super::retention::RetentionService;

/// 手动备份保留份数（用户 2026-12-11 确认）。
pub const BACKUP_KEEP_LIMIT: usize = 5;
/// 恢复前自动保留的当前库副本份数。
const PRE_RESTORE_KEEP_LIMIT: usize = 1;

const BACKUP_PREFIX: &str = "workmanager-backup-";
const PRE_RESTORE_PREFIX: &str = "workmanager-prerestore-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackupKind {
    Manual,
    PreRestore,
}

/// SQLite 备份服务（无状态）。
pub struct BackupService;

impl BackupService {
    /// 列出备份目录中的手动备份和恢复前副本（按时间倒序）。
    pub fn list(paths: &PortablePaths) -> Result<BackupList, MaintenanceError> {
        let entries = Self::entries(&paths.backups_dir)?;
        Ok(BackupList {
            backup_dir: paths.backups_dir.display().to_string(),
            keep_limit: BACKUP_KEEP_LIMIT as u32,
            entries,
        })
    }

    /// 立即创建一份手动备份，并按保留数量轮转。
    pub fn create(
        database: &Database,
        paths: &PortablePaths,
    ) -> Result<BackupList, MaintenanceError> {
        Self::write_snapshot(database, &paths.backups_dir, BackupKind::Manual)?;
        Self::rotate(&paths.backups_dir, BackupKind::Manual, BACKUP_KEEP_LIMIT)?;
        Self::list(paths)
    }

    /// 从备份文件恢复数据库。
    ///
    /// `database_slot` 是应用持有的唯一数据库连接槽：恢复期间连接会被显式关闭并重新打开。
    /// 恢复失败时尽量把当前库放回槽位；调用方必须把返回的槽位状态视为权威。
    pub fn restore(
        paths: &PortablePaths,
        database_slot: &mut Option<Database>,
        file_name: &str,
    ) -> Result<RestoreResult, MaintenanceError> {
        if database_slot.is_none() {
            return Err(MaintenanceError::RestoreFailed);
        }
        let candidate = Self::resolve(&paths.backups_dir, file_name)?;
        let candidate_schema = Self::validate(&candidate)?;

        // 1. 一致性保留当前库（SQLite 备份 API，包含 WAL 中已提交的数据）。
        let pre_restore_file = {
            let current = database_slot
                .as_ref()
                .ok_or(MaintenanceError::RestoreFailed)?;
            Self::write_snapshot(current, &paths.backups_dir, BackupKind::PreRestore)?
        };
        Self::rotate(
            &paths.backups_dir,
            BackupKind::PreRestore,
            PRE_RESTORE_KEEP_LIMIT,
        )?;
        let pre_restore_path = paths.backups_dir.join(&pre_restore_file);

        // 2. 关闭当前连接（正常关闭会 checkpoint 并清理 -wal/-shm）。
        drop(database_slot.take());

        // 3. 安装候选库；失败时原库未被覆盖，直接重新打开原库。
        if install_candidate(paths, &candidate).is_err() {
            reopen_current(paths, database_slot);
            return Err(MaintenanceError::RestoreFailed);
        }

        // 4. 重新打开、迁移并复核完整性。
        let reopened = match Database::initialize(paths) {
            Ok(database) => database,
            Err(_) => {
                rollback(paths, database_slot, &pre_restore_path);
                return Err(MaintenanceError::RestoreFailed);
            }
        };
        let schema_version = match reopened.schema_version() {
            Ok(version) => version,
            Err(_) => {
                drop(reopened);
                rollback(paths, database_slot, &pre_restore_path);
                return Err(MaintenanceError::RestoreFailed);
            }
        };
        if reopened.health_report().is_err() {
            drop(reopened);
            rollback(paths, database_slot, &pre_restore_path);
            return Err(MaintenanceError::RestoreFailed);
        }
        *database_slot = Some(reopened);

        // 5. 恢复后立即执行保留规则：旧备份不能让到期数据留在正常使用的库中。
        let cleanup = match database_slot
            .as_mut()
            .ok_or(MaintenanceError::RestoreFailed)
            .and_then(RetentionService::enforce_policy)
        {
            Ok(result) => result,
            Err(_) => {
                drop(database_slot.take());
                rollback(paths, database_slot, &pre_restore_path);
                return Err(MaintenanceError::RestoreFailed);
            }
        };

        Ok(RestoreResult {
            file_name: file_name.to_string(),
            schema_version,
            migrated: candidate_schema < schema_version,
            pre_restore_file,
            cleanup,
        })
    }

    /// 备份目录中的文件条目；不打开备份、不读取内容。
    fn entries(backups_dir: &Path) -> Result<Vec<BackupEntry>, MaintenanceError> {
        let read_dir = fs::read_dir(backups_dir)
            .map_err(|error| io_error("读取备份目录", backups_dir, error))?;
        let mut entries = Vec::new();
        for entry in read_dir {
            let entry = entry.map_err(|error| io_error("读取备份目录条目", backups_dir, error))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(kind) = parse_kind(name) else {
                continue;
            };
            let metadata = match fs::symlink_metadata(entry.path()) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                continue;
            }
            let modified = metadata
                .modified()
                .map(DateTime::<Utc>::from)
                .map(|value| value.to_rfc3339_opts(SecondsFormat::Millis, true))
                .unwrap_or_else(|_| "1970-01-01T00:00:00.000Z".to_string());
            entries.push(BackupEntry {
                file_name: name.to_string(),
                size_bytes: metadata.len(),
                modified_at: modified,
                is_pre_restore: kind == BackupKind::PreRestore,
            });
        }
        entries.sort_by(|left, right| right.file_name.cmp(&left.file_name));
        Ok(entries)
    }

    /// 通过 SQLite 在线备份 API 写临时文件，校验通过后再原子发布。
    fn write_snapshot(
        database: &Database,
        backups_dir: &Path,
        kind: BackupKind,
    ) -> Result<String, MaintenanceError> {
        let file_name = format!("{}{}.db", kind_prefix(kind), file_token());
        let final_path = backups_dir.join(&file_name);
        let temp_path = backups_dir.join(format!(
            ".workmanager-{}-{}.tmp",
            kind_label(kind),
            Uuid::new_v4().simple()
        ));

        let written = (|| -> Result<i64, MaintenanceError> {
            let mut destination = Connection::open_with_flags(
                &temp_path,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
            )
            .map_err(|_| MaintenanceError::BackupCreateFailed)?;
            {
                let backup = rusqlite::backup::Backup::new(database.connection(), &mut destination)
                    .map_err(|_| MaintenanceError::BackupCreateFailed)?;
                backup
                    .run_to_completion(64, Duration::from_millis(5), None)
                    .map_err(|_| MaintenanceError::BackupCreateFailed)?;
            }
            let integrity: String = destination
                .query_row("PRAGMA integrity_check", [], |row| row.get(0))
                .map_err(|_| MaintenanceError::BackupCreateFailed)?;
            let version: i64 = destination
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(|_| MaintenanceError::BackupCreateFailed)?;
            drop(destination);
            if integrity != "ok" {
                return Err(MaintenanceError::BackupCreateFailed);
            }
            Ok(version)
        })();

        match written {
            Ok(version) => {
                if database.schema_version().ok() != Some(version) {
                    let _ = fs::remove_file(&temp_path);
                    return Err(MaintenanceError::BackupCreateFailed);
                }
                if fs::rename(&temp_path, &final_path).is_err() {
                    let _ = fs::remove_file(&temp_path);
                    return Err(MaintenanceError::BackupCreateFailed);
                }
                Ok(file_name)
            }
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                Err(error)
            }
        }
    }

    /// 按保留数量删除最旧的同类备份；删除失败的文件保留（不影响新备份）。
    fn rotate(
        backups_dir: &Path,
        kind: BackupKind,
        keep: usize,
    ) -> Result<usize, MaintenanceError> {
        let mut names: Vec<String> = Self::entries(backups_dir)?
            .into_iter()
            .filter(|entry| entry.is_pre_restore == (kind == BackupKind::PreRestore))
            .map(|entry| entry.file_name)
            .collect();
        names.sort_by(|left, right| right.cmp(left));
        let mut removed = 0;
        for name in names.into_iter().skip(keep) {
            let path = backups_dir.join(&name);
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// 校验备份文件名并解析为目录内的绝对路径。
    fn resolve(backups_dir: &Path, file_name: &str) -> Result<PathBuf, MaintenanceError> {
        if parse_kind(file_name).is_none() {
            return Err(MaintenanceError::InvalidBackupName);
        }
        let path = backups_dir.join(file_name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(path),
            Ok(_) => Err(MaintenanceError::BackupInvalid),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(MaintenanceError::BackupMissing)
            }
            Err(_) => Err(MaintenanceError::BackupInvalid),
        }
    }

    /// 只读校验候选库：完整性检查 + schema 版本范围。
    fn validate(path: &Path) -> Result<i64, MaintenanceError> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| MaintenanceError::BackupInvalid)?;
        let integrity: String = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|_| MaintenanceError::BackupInvalid)?;
        if integrity != "ok" {
            return Err(MaintenanceError::BackupInvalid);
        }
        let version: i64 = connection
            .query_row("PRAGMA user_version", params![], |row| row.get(0))
            .map_err(|_| MaintenanceError::BackupInvalid)?;
        if version > LATEST_SCHEMA_VERSION {
            return Err(MaintenanceError::BackupSchemaTooNew {
                found: version,
                supported: LATEST_SCHEMA_VERSION,
            });
        }
        if version < 1 {
            return Err(MaintenanceError::BackupInvalid);
        }
        Ok(version)
    }
}

/// 把候选库安装为正式数据库：先清理 WAL/SHM，再写临时副本并原子替换。
fn install_candidate(paths: &PortablePaths, candidate: &Path) -> Result<(), MaintenanceError> {
    let database_path = &paths.database_file;
    remove_sidecar(&sidecar_path(database_path, "-wal"))?;
    remove_sidecar(&sidecar_path(database_path, "-shm"))?;

    let temp_path =
        database_path.with_file_name(format!(".work.db.restore-{}.tmp", Uuid::new_v4().simple()));
    if let Err(error) = fs::copy(candidate, &temp_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error("复制备份文件", candidate, error));
    }
    if let Err(error) = fs::rename(&temp_path, database_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error("安装备份文件", database_path, error));
    }
    Ok(())
}

fn remove_sidecar(path: &Path) -> Result<(), MaintenanceError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            fs::remove_file(path).map_err(|error| io_error("清理数据库附属文件", path, error))
        }
        Ok(_) => Err(MaintenanceError::RestoreFailed),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error("检查数据库附属文件", path, error)),
    }
}

fn sidecar_path(database_path: &Path, suffix: &str) -> PathBuf {
    let mut value = database_path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn reopened(paths: &PortablePaths) -> Option<Database> {
    Database::initialize(paths).ok()
}

fn reopen_current(paths: &PortablePaths, database_slot: &mut Option<Database>) {
    *database_slot = reopened(paths);
}

/// 恢复失败时把恢复前副本装回正式库；即使装回失败也保留副本文件供手动恢复。
fn rollback(paths: &PortablePaths, database_slot: &mut Option<Database>, pre_restore: &Path) {
    if install_candidate(paths, pre_restore).is_ok() {
        reopen_current(paths, database_slot);
    }
}

fn kind_prefix(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Manual => BACKUP_PREFIX,
        BackupKind::PreRestore => PRE_RESTORE_PREFIX,
    }
}

fn kind_label(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Manual => "backup",
        BackupKind::PreRestore => "prerestore",
    }
}

fn parse_kind(name: &str) -> Option<BackupKind> {
    let (kind, rest) = if let Some(rest) = name.strip_prefix(BACKUP_PREFIX) {
        (BackupKind::Manual, rest)
    } else if let Some(rest) = name.strip_prefix(PRE_RESTORE_PREFIX) {
        (BackupKind::PreRestore, rest)
    } else {
        return None;
    };
    let stem = rest.strip_suffix(".db")?;
    if !stem.is_ascii() {
        return None;
    }
    let bytes = stem.as_bytes();
    if bytes.len() != 18 + 1 + 4 || bytes[8] != b'T' || bytes[18] != b'-' {
        return None;
    }
    let stamp_valid = bytes[..18]
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 8 || byte.is_ascii_digit());
    let suffix_valid = bytes[19..].iter().all(|byte| byte.is_ascii_hexdigit());
    (stamp_valid && suffix_valid).then_some(kind)
}

/// `YYYYMMDDTHHMMSSmmm-XXXX`：时间戳保证排序，随机后缀避免同毫秒覆盖。
fn file_token() -> String {
    let now = business_time::now_utc();
    let suffix = Uuid::new_v4().simple().to_string();
    format!(
        "{}{:03}-{}",
        now.format("%Y%m%dT%H%M%S"),
        now.timestamp_subsec_millis(),
        &suffix[..4]
    )
}

fn io_error(context: &'static str, path: &Path, source: io::Error) -> MaintenanceError {
    MaintenanceError::Database(crate::error::DatabaseError::FileSystemFailed {
        context,
        path: path.to_path_buf(),
        source,
    })
}
