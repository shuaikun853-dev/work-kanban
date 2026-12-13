//! SQLite 一致性备份、轮转与恢复（M5-03）。
//!
//! **已确认规则（用户 2026-12-11，DEC-041 / DEC-042）：**
//! - 只提供手动备份，保留最近 5 份（按文件名中的 UTC 时间戳轮转）。
//! - 备份使用 SQLite 在线备份 API，包含 WAL 中已提交的数据；先写临时文件，
//!   `integrity_check` 与 schema 校验通过后才发布到 `data/backups/`。
//! - 备份是普通 SQLite 文件，不加密（DEC-028）。
//! - 恢复前显式校验候选库并自动保留当前库；恢复成功后立即按保留规则清理，
//!   旧备份不能让到期数据重新出现在正常使用的库中。
//! - 恢复失败时装回恢复前副本；回滚状态必须可靠持久化，写不进去时关闭数据库连接
//!   （fail-closed），绝不让状态不明确的数据库继续被业务层写入。

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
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

/// 恢复操作进行中的持久化状态文件；位于数据库目录，替换正式库时不会被覆盖。
const RESTORE_STATE_FILE_NAME: &str = ".workmanager-restore-state.json";
/// Debug 构建专用的恢复中断注入环境变量（Release 不读取）。
#[cfg(debug_assertions)]
const RESTORE_FAULT_ENV: &str = "WORKMANAGER_TEST_RESTORE_FAULT";
/// Debug 构建专用的回滚状态写入失败注入环境变量（Release 不读取）。
#[cfg(debug_assertions)]
const ROLLBACK_STATE_FAULT_ENV: &str = "WORKMANAGER_TEST_RESTORE_ROLLBACK_STATE_FAULT";
/// 故障注入模拟进程被强制结束时的退出码。
#[cfg(debug_assertions)]
const RESTORE_INTERRUPT_EXIT_CODE: i32 = 70;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackupKind {
    Manual,
    PreRestore,
}

/// 未完成恢复的持久化状态：记录可验证的恢复前副本文件名。
///
/// `rolled_back` 表示恢复失败后已经成功装回恢复前副本；此时数据库是一致的，启动时只需
/// 清除状态，不能再覆盖恢复后新增的数据。进程中断时该字段保持 false，启动时必须装回。
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RestoreState {
    pre_restore_file: String,
    #[serde(default)]
    rolled_back: bool,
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
        Self::rotate(
            &paths.backups_dir,
            BackupKind::Manual,
            BACKUP_KEEP_LIMIT,
            &[],
        )?;
        Self::list(paths)
    }

    /// 从备份文件恢复数据库。
    ///
    /// `database_slot` 是应用持有的唯一数据库连接槽：恢复期间连接会被显式关闭并重新打开。
    /// 恢复失败时尽量把当前库放回槽位；调用方必须把返回的槽位状态视为权威。回滚状态无法
    /// 持久化时槽位保持为空，业务层不得再使用数据库，必须重启走启动阶段的自动恢复。
    ///
    /// 恢复前副本创建成功后先把恢复状态写入磁盘，再替换正式库；只有 schema、完整性检查与
    /// 保留期清理全部成功后才清除状态。进程在任一步被强制结束时，启动阶段由
    /// [`Self::recover_interrupted_restore`] 装回恢复前副本（M5-A03）。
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
        let pre_restore_path = paths.backups_dir.join(&pre_restore_file);

        // 2. 替换正式库之前先持久化恢复状态；写入失败时当前库尚未改动。
        if Self::write_restore_state(paths, &pre_restore_file, false).is_err() {
            let _ = fs::remove_file(&pre_restore_path);
            return Err(MaintenanceError::RestoreFailed);
        }

        // 3. 轮转旧的恢复前副本，但保护本次候选文件与刚生成的恢复前副本。
        if Self::rotate(
            &paths.backups_dir,
            BackupKind::PreRestore,
            PRE_RESTORE_KEEP_LIMIT,
            &[file_name, pre_restore_file.as_str()],
        )
        .is_err()
        {
            record_rolled_back(paths, database_slot, &pre_restore_file);
            return Err(MaintenanceError::RestoreFailed);
        }

        inject_restore_interruption("pre-install");

        // 4. 关闭当前连接（正常关闭会 checkpoint 并清理 -wal/-shm）。
        drop(database_slot.take());

        // 5. 安装候选库；失败时原库未被覆盖，直接重新打开原库。
        if install_candidate(paths, &candidate).is_err() {
            reopen_current(paths, database_slot);
            record_rolled_back(paths, database_slot, &pre_restore_file);
            return Err(MaintenanceError::RestoreFailed);
        }

        inject_restore_interruption("post-install");

        // 6. 重新打开、迁移并复核完整性。
        let reopened = match Database::initialize(paths) {
            Ok(database) => database,
            Err(_) => {
                return Err(rollback_and_record(
                    paths,
                    database_slot,
                    &pre_restore_path,
                    &pre_restore_file,
                ));
            }
        };
        let schema_version = match reopened.schema_version() {
            Ok(version) => version,
            Err(_) => {
                drop(reopened);
                return Err(rollback_and_record(
                    paths,
                    database_slot,
                    &pre_restore_path,
                    &pre_restore_file,
                ));
            }
        };
        if reopened.health_report().is_err() {
            drop(reopened);
            return Err(rollback_and_record(
                paths,
                database_slot,
                &pre_restore_path,
                &pre_restore_file,
            ));
        }
        *database_slot = Some(reopened);

        inject_restore_interruption("post-migration");

        // 7. 恢复后立即执行保留规则：旧备份不能让到期数据留在正常使用的库中。
        let cleanup = match database_slot
            .as_mut()
            .ok_or(MaintenanceError::RestoreFailed)
            .and_then(RetentionService::enforce_policy)
        {
            Ok(result) => result,
            Err(_) => {
                drop(database_slot.take());
                return Err(rollback_and_record(
                    paths,
                    database_slot,
                    &pre_restore_path,
                    &pre_restore_file,
                ));
            }
        };

        inject_restore_interruption("post-cleanup");

        // 8. 全部步骤成功后：先按轮转规则清理旧恢复前副本，再清除恢复状态。
        if Self::rotate(
            &paths.backups_dir,
            BackupKind::PreRestore,
            PRE_RESTORE_KEEP_LIMIT,
            &[pre_restore_file.as_str()],
        )
        .is_err()
        {
            drop(database_slot.take());
            return Err(rollback_and_record(
                paths,
                database_slot,
                &pre_restore_path,
                &pre_restore_file,
            ));
        }
        if Self::clear_restore_state(paths).is_err() {
            drop(database_slot.take());
            return Err(rollback_and_record(
                paths,
                database_slot,
                &pre_restore_path,
                &pre_restore_file,
            ));
        }

        Ok(RestoreResult {
            file_name: file_name.to_string(),
            schema_version,
            migrated: candidate_schema < schema_version,
            pre_restore_file,
            cleanup,
        })
    }

    /// 恢复状态文件路径（位于数据库目录，供启动恢复与测试读取）。
    pub fn restore_state_path(paths: &PortablePaths) -> PathBuf {
        paths.database_dir.join(RESTORE_STATE_FILE_NAME)
    }

    /// 启动时检查未完成的恢复，并用恢复前副本装回操作前的数据库状态。
    ///
    /// 必须在正常数据库初始化、migration 和日报补齐之前调用。返回 `Ok(Some(database))`
    /// 表示已完成自动恢复，调用方应直接使用该连接；返回 `Ok(None)` 表示没有待恢复状态。
    /// 恢复前副本缺失、无效或装回失败时返回错误并保留恢复状态，调用方必须停止启动，
    /// 不得静默打开可能不完整的数据库。
    pub fn recover_interrupted_restore(
        paths: &PortablePaths,
    ) -> Result<Option<Database>, MaintenanceError> {
        let Some(state) = Self::read_restore_state(paths)? else {
            return Ok(None);
        };
        // 恢复失败后已成功装回恢复前副本：数据库一致且可能已有新数据，只清除状态。
        if state.rolled_back {
            Self::clear_restore_state(paths)
                .map_err(|_| MaintenanceError::RestoreRecoveryFailed)?;
            return Ok(None);
        }
        if parse_kind(&state.pre_restore_file) != Some(BackupKind::PreRestore) {
            return Err(MaintenanceError::RestoreRecoveryFailed);
        }
        let pre_restore = Self::resolve(&paths.backups_dir, &state.pre_restore_file)
            .map_err(|_| MaintenanceError::RestoreRecoveryFailed)?;
        Self::validate(&pre_restore).map_err(|_| MaintenanceError::RestoreRecoveryFailed)?;
        install_candidate(paths, &pre_restore)
            .map_err(|_| MaintenanceError::RestoreRecoveryFailed)?;
        let database =
            Database::initialize(paths).map_err(|_| MaintenanceError::RestoreRecoveryFailed)?;
        if database.health_report().is_err() {
            return Err(MaintenanceError::RestoreRecoveryFailed);
        }
        Self::clear_restore_state(paths).map_err(|_| MaintenanceError::RestoreRecoveryFailed)?;
        Ok(Some(database))
    }

    /// 原子写入恢复状态；成功返回后状态文件已落盘。
    fn write_restore_state(
        paths: &PortablePaths,
        pre_restore_file: &str,
        rolled_back: bool,
    ) -> Result<(), MaintenanceError> {
        let state_path = Self::restore_state_path(paths);
        let temp_path = state_path.with_file_name(format!(
            ".workmanager-restore-state-{}.tmp",
            Uuid::new_v4().simple()
        ));
        let bytes = serde_json::to_vec(&RestoreState {
            pre_restore_file: pre_restore_file.to_string(),
            rolled_back,
        })
        .map_err(|_| MaintenanceError::RestoreFailed)?;
        let written = (|| -> io::Result<()> {
            let mut file = fs::File::create(&temp_path)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_path, &state_path)
        })();
        match written {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                Err(io_error("写入恢复状态", &state_path, error))
            }
        }
    }

    /// 读取恢复状态；文件不存在表示没有未完成的恢复。
    fn read_restore_state(paths: &PortablePaths) -> Result<Option<RestoreState>, MaintenanceError> {
        let state_path = Self::restore_state_path(paths);
        match fs::read(&state_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| MaintenanceError::RestoreRecoveryFailed),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(io_error("读取恢复状态", &state_path, error)),
        }
    }

    /// 记录恢复失败后已成功装回恢复前副本；启动时只清除状态，不再覆盖数据库。
    fn mark_restore_rolled_back(
        paths: &PortablePaths,
        pre_restore_file: &str,
    ) -> Result<(), MaintenanceError> {
        inject_rollback_state_write_failure(paths);
        Self::write_restore_state(paths, pre_restore_file, true)
    }

    /// 清除恢复状态；文件已不存在时视为成功。
    fn clear_restore_state(paths: &PortablePaths) -> Result<(), MaintenanceError> {
        let state_path = Self::restore_state_path(paths);
        match fs::remove_file(&state_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error("清除恢复状态", &state_path, error)),
        }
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
    ///
    /// `protected` 中的文件名在本次恢复完成前不能被轮转删除。
    fn rotate(
        backups_dir: &Path,
        kind: BackupKind,
        keep: usize,
        protected: &[&str],
    ) -> Result<usize, MaintenanceError> {
        let mut names: Vec<String> = Self::entries(backups_dir)?
            .into_iter()
            .filter(|entry| entry.is_pre_restore == (kind == BackupKind::PreRestore))
            .map(|entry| entry.file_name)
            .collect();
        names.sort_by(|left, right| right.cmp(left));
        let mut removed = 0;
        for name in names.into_iter().skip(keep) {
            if protected.contains(&name.as_str()) {
                continue;
            }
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

/// 数据库已确认可用时记录“已装回恢复前副本”，避免下次启动覆盖恢复失败后新增的数据。
///
/// 回滚状态写入失败时关闭数据库连接：状态不明确还继续提供可写连接，下次启动的自动恢复会
/// 用恢复前副本覆盖回滚后新增的数据（M5-A03）。关闭后业务层立即失去连接，只能重启由启动
/// 阶段按仍然有效的状态装回恢复前副本。
fn record_rolled_back(
    paths: &PortablePaths,
    database_slot: &mut Option<Database>,
    pre_restore_file: &str,
) {
    if database_slot.is_none() {
        return;
    }
    if BackupService::mark_restore_rolled_back(paths, pre_restore_file).is_err() {
        drop(database_slot.take());
    }
}

/// 装回恢复前副本并记录回滚结果；返回统一的恢复失败错误。
fn rollback_and_record(
    paths: &PortablePaths,
    database_slot: &mut Option<Database>,
    pre_restore: &Path,
    pre_restore_file: &str,
) -> MaintenanceError {
    rollback(paths, database_slot, pre_restore);
    record_rolled_back(paths, database_slot, pre_restore_file);
    MaintenanceError::RestoreFailed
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

/// Debug 构建专用：在恢复指定阶段模拟进程被强制结束。
///
/// 与附件测试接缝一致，只在 Debug 构建读取环境变量；Release 构建为空实现，不是 IPC，
/// 也不改变正常恢复语义。
fn inject_restore_interruption(stage: &str) {
    #[cfg(debug_assertions)]
    if std::env::var(RESTORE_FAULT_ENV).ok().as_deref() == Some(stage) {
        std::process::exit(RESTORE_INTERRUPT_EXIT_CODE);
    }
    #[cfg(not(debug_assertions))]
    let _ = stage;
}

/// Debug 构建专用：把已存在的恢复状态文件设为只读，让随后的原子替换按真实 I/O 失败。
///
/// 只用于验证“回滚状态无法持久化时数据库必须 fail-closed”；Release 构建为空实现，
/// 不是 IPC，也不改变正常恢复语义。
fn inject_rollback_state_write_failure(paths: &PortablePaths) {
    #[cfg(debug_assertions)]
    {
        if std::env::var(ROLLBACK_STATE_FAULT_ENV).is_err() {
            return;
        }
        let state_path = BackupService::restore_state_path(paths);
        if let Ok(metadata) = fs::metadata(&state_path) {
            let mut permissions = metadata.permissions();
            permissions.set_readonly(true);
            let _ = fs::set_permissions(&state_path, permissions);
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = paths;
}

fn io_error(context: &'static str, path: &Path, source: io::Error) -> MaintenanceError {
    MaintenanceError::Database(crate::error::DatabaseError::FileSystemFailed {
        context,
        path: path.to_path_buf(),
        source,
    })
}
