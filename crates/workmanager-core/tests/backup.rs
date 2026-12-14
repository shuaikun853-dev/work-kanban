//! M5-03 SQLite 一致性备份、轮转与恢复测试。
//!
//! 覆盖：在线备份包含 WAL 中已提交的数据、备份是普通 SQLite 文件、保留 5 份轮转、
//! 恢复前自动保留当前库、无效备份/迁移失败时当前库保持可用、恢复旧 schema 备份会迁移、
//! 恢复后立即执行保留规则（旧备份不能让到期数据回到正常使用的库中）。

mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use chrono::Months;
use support::{TestDir, business_noon_utc, count, insert_status_event, insert_work_item};
use workmanager_core::database::{apply_migrations, read_schema_version};
use workmanager_core::{
    BACKUP_KEEP_LIMIT, BackupService, Database, LATEST_SCHEMA_VERSION, MIGRATIONS, PortablePaths,
};

const ITEM_ID: &str = "aa000000-0000-4000-8000-000000000001";
const LATER_ITEM_ID: &str = "aa000000-0000-4000-8000-000000000002";
const DUE_ITEM_ID: &str = "aa000000-0000-4000-8000-000000000003";

fn seed_item(database: &Database, id: &str, title: &str) {
    insert_work_item(
        database.connection(),
        id,
        None,
        title,
        "in_progress",
        "2026-01-01T00:00:00.000Z",
        "2026-01-01T00:00:00.000Z",
    );
}

fn open_backup(path: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .expect("只读打开备份")
}

fn backup_path(paths: &PortablePaths, file_name: &str) -> std::path::PathBuf {
    paths.backups_dir.join(file_name)
}

fn copy_into_backups(paths: &PortablePaths, source: &std::path::Path, file_name: &str) {
    fs::copy(source, backup_path(paths, file_name)).expect("复制到备份目录");
}

#[test]
fn manual_backup_contains_wal_committed_data_and_is_plain_sqlite() {
    let dir = TestDir::new("m5-backup-create");
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化数据库");
    seed_item(&database, ITEM_ID, "虚构备份事项");

    let before = BackupService::list(&paths).expect("初始备份列表");
    assert!(before.entries.is_empty());
    assert_eq!(before.keep_limit, BACKUP_KEEP_LIMIT as u32);

    let list = BackupService::create(&database, &paths).expect("创建备份");
    assert_eq!(list.entries.len(), 1);
    let entry = &list.entries[0];
    assert!(entry.file_name.starts_with("workmanager-backup-"));
    assert!(entry.file_name.ends_with(".db"));
    assert!(!entry.is_pre_restore);
    assert!(entry.size_bytes > 0);

    let path = backup_path(&paths, &entry.file_name);
    assert!(path.is_file(), "备份必须是普通 SQLite 文件");
    let backup = open_backup(&path);
    let integrity: String = backup
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("备份完整性");
    assert_eq!(integrity, "ok");
    let schema: i64 = backup
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("备份 schema");
    assert_eq!(schema, LATEST_SCHEMA_VERSION);
    let items: i64 = backup
        .query_row("SELECT count(*) FROM work_items", [], |row| row.get(0))
        .expect("备份事项数");
    assert_eq!(items, 1, "备份必须包含 WAL 中已提交的数据");

    // 备份文件是独立的普通数据库，复制后仍可打开（不是隐藏格式或分片）。
    let copy = dir.join("备份副本.db");
    fs::copy(&path, &copy).expect("复制备份");
    let copied = open_backup(&copy);
    let copied_items: i64 = copied
        .query_row("SELECT count(*) FROM work_items", [], |row| row.get(0))
        .expect("副本事项数");
    assert_eq!(copied_items, 1);
}

#[test]
fn rotation_keeps_only_the_latest_manual_backups() {
    let dir = TestDir::new("m5-backup-rotation");
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化数据库");
    seed_item(&database, ITEM_ID, "虚构轮转事项");

    let mut names = Vec::new();
    for _ in 0..(BACKUP_KEEP_LIMIT + 1) {
        thread::sleep(Duration::from_millis(3));
        let list = BackupService::create(&database, &paths).expect("创建备份");
        names.push(list.entries[0].file_name.clone());
    }
    let list = BackupService::list(&paths).expect("轮转后列表");
    let manual: Vec<&str> = list
        .entries
        .iter()
        .filter(|entry| !entry.is_pre_restore)
        .map(|entry| entry.file_name.as_str())
        .collect();
    assert_eq!(manual.len(), BACKUP_KEEP_LIMIT);
    assert!(
        !manual.contains(&names[0].as_str()),
        "最旧的备份必须在轮转时删除"
    );
    assert!(!backup_path(&paths, &names[0]).exists());
    assert!(backup_path(&paths, &names[names.len() - 1]).is_file());
}

#[test]
fn restore_replaces_the_database_and_keeps_a_pre_restore_copy() {
    let dir = TestDir::new("m5-backup-restore");
    let paths = dir.release_paths();
    let mut slot = Some(Database::initialize(&paths).expect("初始化数据库"));
    seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构恢复前事项");
    let list = BackupService::create(slot.as_ref().unwrap(), &paths).expect("创建备份");
    let backup_name = list.entries[0].file_name.clone();

    // 备份之后新增的数据在恢复后必须消失，说明恢复真的替换了数据库。
    seed_item(slot.as_ref().unwrap(), LATER_ITEM_ID, "虚构备份后新增事项");
    assert_eq!(
        count(
            slot.as_ref().unwrap().connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        2
    );

    let result = BackupService::restore(&paths, &mut slot, &backup_name).expect("恢复备份");
    assert_eq!(result.file_name, backup_name);
    assert_eq!(result.schema_version, LATEST_SCHEMA_VERSION);
    assert!(!result.migrated);
    assert!(
        result
            .pre_restore_file
            .starts_with("workmanager-prerestore-")
    );
    assert!(backup_path(&paths, &result.pre_restore_file).is_file());
    assert!(
        !BackupService::restore_state_path(&paths).exists(),
        "正常恢复成功后必须清除恢复状态"
    );
    assert_eq!(result.cleanup.deleted.work_items, 0);

    let database = slot.as_ref().expect("恢复后数据库可用");
    assert_eq!(
        database.schema_version().expect("schema"),
        LATEST_SCHEMA_VERSION
    );
    let health = database.health_report().expect("恢复后完整性");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        1
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ITEM_ID],
        ),
        1
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&LATER_ITEM_ID],
        ),
        0
    );

    // 恢复前自动保留的当前库副本也能正常打开，并包含恢复前的数据。
    let pre_restore = open_backup(&backup_path(&paths, &result.pre_restore_file));
    let pre_restore_items: i64 = pre_restore
        .query_row("SELECT count(*) FROM work_items", [], |row| row.get(0))
        .expect("恢复前副本事项数");
    assert_eq!(pre_restore_items, 2);
}

#[test]
fn restoring_an_old_pre_restore_copy_is_not_deleted_by_rotation_mid_restore() {
    let dir = TestDir::new("m5-backup-restore-prerestore-candidate");
    let paths = dir.release_paths();
    let mut slot = Some(Database::initialize(&paths).expect("初始化数据库"));
    seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构候选备份事项");
    let list = BackupService::create(slot.as_ref().unwrap(), &paths).expect("创建备份");
    let manual_name = list.entries[0].file_name.clone();

    // 用户选择一份旧的恢复前副本；这份副本即将被新的恢复前副本轮转掉。
    let old_candidate = "workmanager-prerestore-20250101T000000000-abcd.db";
    copy_into_backups(&paths, &backup_path(&paths, &manual_name), old_candidate);
    copy_into_backups(
        &paths,
        &backup_path(&paths, &manual_name),
        "workmanager-prerestore-20240101T000000000-abcd.db",
    );
    // 候选备份之后新增的数据在恢复后必须消失，证明恢复确实使用了候选文件。
    seed_item(
        slot.as_ref().unwrap(),
        LATER_ITEM_ID,
        "虚构候选之后新增事项",
    );
    assert_eq!(
        count(
            slot.as_ref().unwrap().connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        2
    );

    let result = BackupService::restore(&paths, &mut slot, old_candidate)
        .expect("选择旧恢复前副本必须可以恢复");
    assert_eq!(result.file_name, old_candidate);
    let database = slot.as_ref().expect("恢复后数据库可用");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ITEM_ID],
        ),
        1
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&LATER_ITEM_ID],
        ),
        0,
        "恢复必须使用用户选择的候选备份"
    );

    // 恢复完成后才按既有轮转规则只保留最新的一份恢复前副本。
    let entries = BackupService::list(&paths).expect("恢复后备份列表");
    let pre_restore: Vec<&str> = entries
        .entries
        .iter()
        .filter(|entry| entry.is_pre_restore)
        .map(|entry| entry.file_name.as_str())
        .collect();
    assert_eq!(
        pre_restore,
        vec![result.pre_restore_file.as_str()],
        "恢复前副本必须保留一份，候选文件不得在恢复中途消失"
    );
    assert!(backup_path(&paths, &result.pre_restore_file).is_file());
    assert!(
        !backup_path(&paths, old_candidate).exists(),
        "恢复完成后的轮转同样遵守只保留最新一份的规则"
    );
    assert!(
        backup_path(&paths, &manual_name).is_file(),
        "候选来自恢复前副本时不得影响手动备份"
    );
}

#[test]
fn invalid_or_newer_backups_are_rejected_and_the_current_database_stays_usable() {
    let dir = TestDir::new("m5-backup-invalid");
    let paths = dir.release_paths();
    let mut slot = Some(Database::initialize(&paths).expect("初始化数据库"));
    seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构当前事项");

    let garbage_name = "workmanager-backup-20260101T010101001-abcd.db";
    fs::write(
        backup_path(&paths, garbage_name),
        b"this is not a sqlite database",
    )
    .expect("写入损坏备份");
    let error =
        BackupService::restore(&paths, &mut slot, garbage_name).expect_err("损坏备份必须被拒绝");
    assert_eq!(error.code(), "backup-invalid");
    assert!(slot.as_ref().is_some(), "无效备份不得关闭当前数据库");
    assert_eq!(
        count(
            slot.as_ref().unwrap().connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        1
    );

    // schema 高于当前应用的备份必须拒绝，且不得替换当前库。
    let newer_name = "workmanager-backup-20260102T010101001-abcd.db";
    fs::copy(&paths.database_file, backup_path(&paths, newer_name)).expect("复制当前库");
    {
        let connection =
            rusqlite::Connection::open(backup_path(&paths, newer_name)).expect("打开备份副本");
        connection
            .execute_batch("PRAGMA user_version = 99;")
            .expect("设置更高 schema");
    }
    let error =
        BackupService::restore(&paths, &mut slot, newer_name).expect_err("更高 schema 必须拒绝");
    assert_eq!(error.code(), "backup-schema-too-new");
    assert_eq!(
        slot.as_ref()
            .expect("当前库仍可用")
            .schema_version()
            .expect("schema"),
        LATEST_SCHEMA_VERSION
    );

    // 非法文件名（含路径分隔符）在接触文件系统前拒绝。
    let error =
        BackupService::restore(&paths, &mut slot, r"..\work.db").expect_err("非法文件名必须拒绝");
    assert_eq!(error.code(), "backup-name-invalid");
}

#[test]
fn restore_migrates_an_older_schema_backup() {
    let dir = TestDir::new("m5-backup-older-schema");
    let paths = dir.release_paths();
    let mut slot = Some(Database::initialize(&paths).expect("初始化数据库"));
    seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构当前事项");

    // 构造真实 schema 13 备份文件。
    let older_path = dir.join("schema13.db");
    {
        let mut connection =
            rusqlite::Connection::open(&older_path).expect("创建 schema 13 备份库");
        apply_migrations(&mut connection, &older_path, &MIGRATIONS[..13], 13)
            .expect("应用 0001～0013");
        assert_eq!(
            read_schema_version(&connection, &older_path).expect("版本"),
            13
        );
        connection
            .execute(
                "INSERT INTO work_items \
                     (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                      description, work_link, pinned_rank, created_at, updated_at) \
                 VALUES ('aa000000-0000-4000-8000-0000000000f1', NULL, '虚构旧备份事项', \
                         'in_progress', NULL, NULL, NULL, NULL, NULL, NULL, \
                         '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [],
            )
            .expect("写入旧备份事项");
    }
    let name = "workmanager-backup-20260103T010101001-abcd.db";
    copy_into_backups(&paths, &older_path, name);

    let result = BackupService::restore(&paths, &mut slot, name).expect("恢复旧 schema 备份");
    assert!(result.migrated, "旧 schema 备份必须显式报告已迁移");
    assert_eq!(result.schema_version, LATEST_SCHEMA_VERSION);
    let database = slot.as_ref().expect("恢复后数据库可用");
    assert_eq!(
        database.schema_version().expect("schema"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&"aa000000-0000-4000-8000-0000000000f1"],
        ),
        1
    );
    let attachments_exists: i64 = database
        .connection()
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'attachments'",
            [],
            |row| row.get(0),
        )
        .expect("检查附件表");
    assert_eq!(attachments_exists, 1, "恢复旧备份后必须完成 0014 迁移");
}

#[test]
fn failed_migration_during_restore_keeps_the_current_database_usable() {
    let dir = TestDir::new("m5-backup-restore-migration-failure");
    let paths = dir.release_paths();
    let mut slot = Some(Database::initialize(&paths).expect("初始化数据库"));
    seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构当前事项");

    // 构造 schema 13 但已存在同名 attachments 表的备份：0014 建表必然失败。
    let broken_path = dir.join("schema13-conflict.db");
    {
        let mut connection = rusqlite::Connection::open(&broken_path).expect("创建冲突备份库");
        apply_migrations(&mut connection, &broken_path, &MIGRATIONS[..13], 13)
            .expect("应用 0001～0013");
        connection
            .execute_batch("CREATE TABLE attachments (id TEXT PRIMARY KEY NOT NULL);")
            .expect("写入冲突表");
        connection
            .execute(
                "INSERT INTO work_items \
                     (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                      description, work_link, pinned_rank, created_at, updated_at) \
                 VALUES ('aa000000-0000-4000-8000-0000000000f2', NULL, '虚构冲突备份事项', \
                         'in_progress', NULL, NULL, NULL, NULL, NULL, NULL, \
                         '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [],
            )
            .expect("写入冲突备份事项");
    }
    let name = "workmanager-backup-20260104T010101001-abcd.db";
    copy_into_backups(&paths, &broken_path, name);

    let error = BackupService::restore(&paths, &mut slot, name).expect_err("迁移失败必须拒绝恢复");
    assert_eq!(error.code(), "backup-restore-failed");
    let database = slot.as_ref().expect("当前数据库必须仍然可用");
    assert_eq!(
        database.schema_version().expect("schema"),
        LATEST_SCHEMA_VERSION
    );
    let health = database.health_report().expect("当前库完整性");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ITEM_ID],
        ),
        1,
        "迁移失败后必须回到当前库，不能停留在不完整的备份库"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&"aa000000-0000-4000-8000-0000000000f2"],
        ),
        0
    );

    // 恢复失败后已装回恢复前副本：保留恢复状态供审计，但重启不得覆盖失败后新增的数据。
    let state_path = BackupService::restore_state_path(&paths);
    assert!(state_path.is_file(), "恢复失败必须保留恢复状态");
    let state: serde_json::Value =
        serde_json::from_slice(&fs::read(&state_path).expect("读取恢复状态")).expect("状态 JSON");
    assert_eq!(
        state["rolledBack"], true,
        "已装回恢复前副本必须记录在状态中"
    );
    seed_item(
        slot.as_ref().unwrap(),
        "aa000000-0000-4000-8000-0000000000f3",
        "虚构恢复失败后新增事项",
    );
    drop(slot.take());
    let recovered = BackupService::recover_interrupted_restore(&paths).expect("启动恢复检查");
    assert!(
        recovered.is_none(),
        "已回滚的恢复只清除状态，不再覆盖数据库"
    );
    assert!(!state_path.exists(), "启动检查后必须清除已回滚的恢复状态");
    let database = Database::initialize(&paths).expect("正常启动");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&"aa000000-0000-4000-8000-0000000000f3"],
        ),
        1,
        "恢复失败后新增的数据不得因过期恢复状态丢失"
    );
}

/// 回滚状态无法持久化时必须 fail-closed：恢复仍返回失败，但数据库连接被关闭，业务层不能
/// 继续写入；重新启动按仍然有效的状态装回恢复前副本，不会覆盖任何回滚后新增的数据。
///
/// 写入失败使用真实文件系统故障：Debug 构建的测试接缝把已写入的状态文件设为只读，让
/// `write_restore_state` 的原子替换按真实 `ERROR_ACCESS_DENIED` 失败（M5-A03）。
#[test]
fn restore_failure_that_cannot_persist_rolled_back_state_closes_the_database() {
    let dir = TestDir::new("m5-restore-rollback-state-failure");
    let data_root = dir.join("data-root");
    fs::create_dir_all(&data_root).expect("创建故障注入数据根目录");
    let paths = support::prepare_debug_paths(&data_root);

    // 恢复前副本包含 ITEM 与 LATER；候选备份是 schema 13 且已存在 attachments 表，
    // 0014 迁移必然失败，从而进入“装回恢复前副本”的分支。
    {
        let slot = Some(Database::initialize(&paths).expect("初始化数据库"));
        seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构恢复前事项");
        BackupService::create(slot.as_ref().unwrap(), &paths).expect("创建候选备份");
        seed_item(slot.as_ref().unwrap(), LATER_ITEM_ID, "虚构恢复前新增事项");
    }
    let candidate_name = "workmanager-backup-20260105T010101001-abcd.db";
    let broken_path = dir.join("schema13-conflict.db");
    {
        let mut connection = rusqlite::Connection::open(&broken_path).expect("创建冲突备份库");
        apply_migrations(&mut connection, &broken_path, &MIGRATIONS[..13], 13)
            .expect("应用 0001～0013");
        connection
            .execute_batch("CREATE TABLE attachments (id TEXT PRIMARY KEY NOT NULL);")
            .expect("写入冲突表");
        connection
            .execute(
                "INSERT INTO work_items \
                     (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                      description, work_link, pinned_rank, created_at, updated_at) \
                 VALUES ('aa000000-0000-4000-8000-0000000000f4', NULL, '虚构冲突备份事项', \
                         'in_progress', NULL, NULL, NULL, NULL, NULL, NULL, \
                         '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [],
            )
            .expect("写入冲突备份事项");
    }
    copy_into_backups(&paths, &broken_path, candidate_name);

    // 子进程执行真实恢复：迁移失败 → 装回恢复前副本 → 回滚状态写入失败。
    let status = run_child_restore_rollback_fault(&data_root, candidate_name);
    assert_eq!(
        status.code(),
        Some(0),
        "子进程必须确认恢复失败且数据库连接已关闭（连接未关闭时断言失败，退出码 101）"
    );

    // 回滚状态写入真实失败：状态文件保持 rolledBack=false，仍然指向恢复前副本。
    let state_path = BackupService::restore_state_path(&paths);
    assert!(
        state_path.is_file(),
        "状态写入失败必须保留原来的恢复状态文件"
    );
    let state: serde_json::Value =
        serde_json::from_slice(&fs::read(&state_path).expect("读取恢复状态")).expect("状态 JSON");
    assert_eq!(
        state["rolledBack"], false,
        "注入的只读故障必须让 rolledBack 状态真的写不进去"
    );
    assert!(
        fs::metadata(&state_path)
            .expect("状态文件元数据")
            .permissions()
            .readonly(),
        "状态文件必须处于注入的只读状态，证明写入失败来自真实文件系统"
    );

    // 解除注入条件，模拟写入失败的外部原因消失后重新启动。
    let mut permissions = fs::metadata(&state_path)
        .expect("状态文件元数据")
        .permissions();
    permissions.set_readonly(false);
    fs::set_permissions(&state_path, permissions).expect("解除只读属性");

    // 状态不明确期间没有任何可写连接（子进程断言 slot 已关闭），所以自动恢复装回恢复前
    // 副本不会覆盖任何新增数据；恢复后数据必须与恢复前完全一致。
    let recovered = BackupService::recover_interrupted_restore(&paths)
        .expect("重新启动必须能自动恢复")
        .expect("必须检测到未完成的恢复状态");
    assert_eq!(
        recovered.schema_version().expect("恢复后 schema"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(
        count(
            recovered.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ITEM_ID],
        ),
        1
    );
    assert_eq!(
        count(
            recovered.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&LATER_ITEM_ID],
        ),
        1,
        "恢复前新增的数据必须随恢复前副本保留"
    );
    assert!(
        !state_path.exists(),
        "自动恢复成功后必须清除恢复状态，保证后续正常启动"
    );
    drop(recovered);

    let database = Database::initialize(&paths).expect("自动恢复后正常启动");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        2,
        "状态不明确期间不可能写入，重启后不得出现数据丢失或重复"
    );
}

#[test]
fn restore_enforces_retention_so_an_old_backup_cannot_bring_back_expired_archives() {
    let dir = TestDir::new("m5-backup-retention");
    let paths = dir.release_paths();
    let mut slot = Some(Database::initialize(&paths).expect("初始化数据库"));
    seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构恢复保留事项");

    // 备份时数据库里仍有一项已经到期的已完成工作。
    let entered = workmanager_core::today()
        .checked_sub_months(Months::new(3))
        .expect("日期可计算");
    insert_work_item(
        slot.as_ref().unwrap().connection(),
        DUE_ITEM_ID,
        None,
        "虚构备份中的到期工作",
        "completed",
        &business_noon_utc(entered),
        &business_noon_utc(entered),
    );
    insert_status_event(
        slot.as_ref().unwrap().connection(),
        "aa000000-0000-4000-8000-0000000000a1",
        DUE_ITEM_ID,
        "completed",
        "in_progress",
        "completed",
        &business_noon_utc(entered),
    );
    let list = BackupService::create(slot.as_ref().unwrap(), &paths).expect("创建备份");
    let backup_name = list.entries[0].file_name.clone();
    assert_eq!(
        count(
            slot.as_ref().unwrap().connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        2
    );

    // 当前库删除该到期档案（模拟正常清理后），再从含到期档案的备份恢复。
    slot.as_ref()
        .unwrap()
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", [DUE_ITEM_ID])
        .expect("当前库清理到期档案");
    assert_eq!(
        count(
            slot.as_ref().unwrap().connection(),
            "SELECT count(*) FROM work_items",
            &[]
        ),
        1
    );

    let result = BackupService::restore(&paths, &mut slot, &backup_name).expect("恢复备份");
    assert_eq!(result.cleanup.deleted.work_items, 1);
    let database = slot.as_ref().expect("恢复后数据库");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&DUE_ITEM_ID],
        ),
        0,
        "旧备份不能让到期数据重新出现在正常使用的库中"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ITEM_ID],
        ),
        1,
        "未到期的工作必须保留"
    );
    assert_eq!(
        result.cleanup.daily_cutoff,
        workmanager_core::today()
            .checked_sub_months(Months::new(12))
            .expect("日期可计算")
            .format("%Y-%m-%d")
            .to_string()
    );
}

/// 子进程辅助：在真实进程中执行恢复，并由 Debug 构建的故障注入在指定阶段强制结束进程。
///
/// 父进程通过 `--exact child_interrupted_restore` 启动；普通测试运行（无环境变量）直接返回。
#[test]
fn child_interrupted_restore() {
    let Ok(root) = std::env::var(CHILD_ROOT_ENV) else {
        return;
    };
    let backup_name = std::env::var(CHILD_BACKUP_ENV).expect("child backup environment");
    let paths = support::prepare_debug_paths(Path::new(&root));
    let mut slot = Some(Database::initialize(&paths).expect("child open database"));
    let _ = BackupService::restore(&paths, &mut slot, &backup_name);
    std::process::exit(0);
}

const CHILD_ROOT_ENV: &str = "WM_M5_RESTORE_CHILD_ROOT";
const CHILD_BACKUP_ENV: &str = "WM_M5_RESTORE_CHILD_BACKUP";
/// 与 `maintenance::backup` 的 Debug 构建故障注入对应的中断阶段。
const RESTORE_FAULT_ENV: &str = "WORKMANAGER_TEST_RESTORE_FAULT";
const INTERRUPT_EXIT_CODE: i32 = 70;

fn run_child_restore(data_root: &Path, backup_name: &str, stage: &str) -> std::process::ExitStatus {
    Command::new(std::env::current_exe().expect("current test executable"))
        .args(["--exact", "child_interrupted_restore", "--nocapture"])
        .env(CHILD_ROOT_ENV, data_root)
        .env(CHILD_BACKUP_ENV, backup_name)
        .env(RESTORE_FAULT_ENV, stage)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("spawn interrupted restore child")
}

const CHILD_ROLLBACK_ROOT_ENV: &str = "WM_M5_RESTORE_ROLLBACK_ROOT";
const CHILD_ROLLBACK_BACKUP_ENV: &str = "WM_M5_RESTORE_ROLLBACK_BACKUP";
/// 与 `maintenance::backup` 的 Debug 构建回滚状态写入故障注入对应的环境变量。
const ROLLBACK_STATE_FAULT_ENV: &str = "WORKMANAGER_TEST_RESTORE_ROLLBACK_STATE_FAULT";

/// 子进程辅助：回滚状态无法持久化时恢复必须关闭数据库连接（fail-closed）。
#[test]
fn child_restore_rollback_fault() {
    let Ok(root) = std::env::var(CHILD_ROLLBACK_ROOT_ENV) else {
        return;
    };
    let backup_name =
        std::env::var(CHILD_ROLLBACK_BACKUP_ENV).expect("child rollback backup environment");
    let paths = support::prepare_debug_paths(Path::new(&root));
    let mut slot = Some(Database::initialize(&paths).expect("child open database"));
    let error = BackupService::restore(&paths, &mut slot, &backup_name)
        .expect_err("回滚状态无法持久化时恢复必须返回失败");
    assert_eq!(error.code(), "backup-restore-failed");
    assert!(
        slot.is_none(),
        "回滚状态无法持久化时必须关闭数据库连接，业务层不得继续写入"
    );
    std::process::exit(0);
}

fn run_child_restore_rollback_fault(
    data_root: &Path,
    backup_name: &str,
) -> std::process::ExitStatus {
    Command::new(std::env::current_exe().expect("current test executable"))
        .args(["--exact", "child_restore_rollback_fault", "--nocapture"])
        .env(CHILD_ROLLBACK_ROOT_ENV, data_root)
        .env(CHILD_ROLLBACK_BACKUP_ENV, backup_name)
        .env(ROLLBACK_STATE_FAULT_ENV, "1")
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .expect("spawn rollback state fault child")
}

/// 在真实子进程中于四个恢复阶段强制结束进程，模拟重新启动后的自动恢复：
/// 恢复状态必须在替换数据库前持久化；重新启动先装回恢复前副本，再清除状态。
#[test]
fn interrupted_restore_is_recovered_from_the_pre_restore_copy_on_restart() {
    for stage in [
        "pre-install",
        "post-install",
        "post-migration",
        "post-cleanup",
    ] {
        let dir = TestDir::new(&format!("m5-restore-interrupt-{stage}"));
        let data_root = dir.join("data-root");
        fs::create_dir_all(&data_root).expect("创建子进程数据根目录");
        let paths = support::prepare_debug_paths(&data_root);

        let slot = Some(Database::initialize(&paths).expect("初始化数据库"));
        seed_item(slot.as_ref().unwrap(), ITEM_ID, "虚构恢复前已有事项");
        let list = BackupService::create(slot.as_ref().unwrap(), &paths).expect("创建候选备份");
        let backup_name = list.entries[0].file_name.clone();
        seed_item(slot.as_ref().unwrap(), LATER_ITEM_ID, "虚构恢复前新增事项");
        drop(slot);

        let status = run_child_restore(&data_root, &backup_name, stage);
        assert_eq!(
            status.code(),
            Some(INTERRUPT_EXIT_CODE),
            "阶段 {stage} 必须在子进程中被强制结束"
        );

        // 正式数据库替换前恢复状态已持久化，并记录可验证的恢复前副本文件名。
        let state_path = BackupService::restore_state_path(&paths);
        assert!(state_path.is_file(), "阶段 {stage} 必须已持久化恢复状态");
        let state: serde_json::Value =
            serde_json::from_slice(&fs::read(&state_path).expect("读取恢复状态"))
                .expect("恢复状态必须是有效 JSON");
        let pre_restore_file = state["preRestoreFile"]
            .as_str()
            .expect("恢复状态必须包含恢复前副本文件名")
            .to_string();
        assert!(pre_restore_file.starts_with("workmanager-prerestore-"));
        assert!(
            backup_path(&paths, &pre_restore_file).is_file(),
            "恢复前副本必须存在"
        );

        // 模拟重新启动：必须在正常数据库初始化之前先恢复。
        let recovered = BackupService::recover_interrupted_restore(&paths)
            .expect("重新启动必须能自动恢复")
            .expect("必须检测到未完成的恢复状态");
        assert_eq!(
            recovered.schema_version().expect("恢复后 schema"),
            LATEST_SCHEMA_VERSION
        );
        let health = recovered.health_report().expect("恢复后完整性");
        assert_eq!(health.integrity_check, "ok");
        assert_eq!(
            count(
                recovered.connection(),
                "SELECT count(*) FROM work_items WHERE id = ?1",
                &[&ITEM_ID],
            ),
            1
        );
        assert_eq!(
            count(
                recovered.connection(),
                "SELECT count(*) FROM work_items WHERE id = ?1",
                &[&LATER_ITEM_ID],
            ),
            1,
            "重新启动必须回到恢复操作前的数据库状态"
        );
        drop(recovered);

        assert!(
            !state_path.exists(),
            "恢复成功后必须清除恢复状态，保证数据库正常启动"
        );
        assert!(
            backup_path(&paths, &pre_restore_file).is_file(),
            "恢复完成后保留恢复前副本"
        );
        // 恢复状态清除后，正常启动不再重复恢复。
        let database = Database::initialize(&paths).expect("恢复状态清除后正常启动");
        assert_eq!(
            database.schema_version().expect("正常启动 schema"),
            LATEST_SCHEMA_VERSION
        );
        assert_eq!(
            count(
                database.connection(),
                "SELECT count(*) FROM work_items WHERE id = ?1",
                &[&LATER_ITEM_ID],
            ),
            1
        );
    }
}

/// 恢复前副本缺失或无效时，自动恢复必须失败并保留状态，不得静默打开不完整的数据库。
#[test]
fn failed_automatic_recovery_keeps_state_and_database() {
    let dir = TestDir::new("m5-restore-recovery-failure");
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化数据库");
    seed_item(&database, ITEM_ID, "虚构恢复失败事项");
    drop(database);

    let state_path = BackupService::restore_state_path(&paths);
    fs::write(
        &state_path,
        br#"{"preRestoreFile":"workmanager-prerestore-20250101T000000000-abcd.db"}"#,
    )
    .expect("写入指向缺失副本的恢复状态");

    let error = BackupService::recover_interrupted_restore(&paths)
        .expect_err("缺失恢复前副本必须停止自动恢复");
    assert_eq!(error.code(), "backup-restore-recovery-failed");
    assert!(state_path.is_file(), "恢复失败必须保留恢复状态");

    let database = Database::initialize(&paths).expect("当前数据库仍可正常打开");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ITEM_ID],
        ),
        1
    );
}

/// 备份文件是普通 SQLite 文件：内容不做加密或私有封装，文件字节以 `SQLite format 3` 开头。
#[test]
fn backup_file_is_a_plain_sqlite_database() {
    let dir = TestDir::new("m5-backup-plain");
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化数据库");
    let list = BackupService::create(&database, &paths).expect("创建备份");
    let bytes = fs::read(backup_path(&paths, &list.entries[0].file_name)).expect("读取备份字节");
    assert!(bytes.starts_with(b"SQLite format 3\0"));
}
