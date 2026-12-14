//! M5 schema 13 → 最新版本 migration 专项测试。
//!
//! 覆盖：既有项目、工作事项、状态历史、每日计划、复盘和进度记录原样保留；
//! `user_version` 前进到最新版本并记录 0014 / 0015；附件表初始为空；表约束拒绝空路径、
//! 未知事项和同一事项重复路径；0014 内任意语句失败时整个 migration 回滚，旧版本与既有数据
//! 不变。

mod support;

use rusqlite::{Connection, params};
use support::TestDir;
use workmanager_core::database::{Migration, apply_migrations, read_schema_version};
use workmanager_core::{Database, LATEST_SCHEMA_VERSION, MIGRATIONS};

const PROJECT_ID: &str = "7a111111-1111-4111-8111-111111111111";
const ITEM_ID: &str = "7a222222-2222-4222-8222-222222222222";
const PLAN_ID: &str = "7a333333-3333-4333-8333-333333333333";
const PLAN_ITEM_ID: &str = "7a444444-4444-4444-8444-444444444444";

fn table_exists(connection: &Connection, table: &str) -> bool {
    connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get::<_, i64>(0),
        )
        .expect("sqlite_master")
        > 0
}

/// 构造真实 schema 13 数据库：项目、已完成事项与历史、每日计划和进度记录。
fn prepare_schema_thirteen(paths: &workmanager_core::PortablePaths) {
    let mut connection = Connection::open(paths.database_file()).expect("打开 schema 13 数据库");
    apply_migrations(
        &mut connection,
        paths.database_file(),
        &MIGRATIONS[..13],
        13,
    )
    .expect("应用 0001～0013 migration");
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("schema version"),
        13
    );
    assert!(!table_exists(&connection, "attachments"));

    connection
        .execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
             VALUES (?1, '虚构 M5 升级项目', 0, '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z')",
            params![PROJECT_ID],
        )
        .expect("写入项目");
    connection
        .execute(
            "INSERT INTO work_items \
                 (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                  description, work_link, pinned_rank, created_at, updated_at) \
             VALUES (?1, ?2, '虚构 M5 升级事项', 'completed', 3, 4, NULL, NULL, NULL, NULL, \
                     '2026-12-01T00:00:00.000Z', '2026-12-04T00:00:00.000Z')",
            params![ITEM_ID, PROJECT_ID],
        )
        .expect("写入工作事项");
    connection
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('7a555555-5555-4555-8555-555555555555', ?1, 'completed', 'in_progress', \
                     'completed', '2026-12-04T00:00:00.000Z')",
            params![ITEM_ID],
        )
        .expect("写入状态历史");
    connection
        .execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) \
             VALUES (?1, '2026-12-04', '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z')",
            params![PLAN_ID],
        )
        .expect("写入计划");
    connection
        .execute(
            "INSERT INTO daily_plan_items \
                 (id, daily_plan_id, work_item_id, project_id, work_title_snapshot, \
                  project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) \
             VALUES (?1, ?2, ?3, ?4, '虚构 M5 升级事项（计划时标题）', '虚构 M5 升级项目', 1, \
                     '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z', 0)",
            params![PLAN_ITEM_ID, PLAN_ID, ITEM_ID, PROJECT_ID],
        )
        .expect("写入计划项");
    connection
        .execute(
            "INSERT INTO work_logs \
                 (id, work_item_id, work_date, what_done, current_progress, problem, solution, \
                  next_step, created_at) \
             VALUES ('7a666666-6666-4666-8666-666666666666', ?1, '2026-12-04', \
                     '虚构升级前进度', NULL, NULL, NULL, NULL, '2026-12-04T00:00:00.000Z')",
            params![ITEM_ID],
        )
        .expect("写入进度记录");
}

#[test]
fn schema_thirteen_upgrades_to_latest_and_preserves_existing_data() {
    let dir = TestDir::new("m5-migration-schema-thirteen");
    let paths = dir.release_paths();
    prepare_schema_thirteen(&paths);

    let database = Database::initialize(&paths).expect("升级到最新 schema");
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(LATEST_SCHEMA_VERSION, 15);
    assert!(
        table_exists(database.connection(), "attachments"),
        "缺少附件表"
    );
    let attachment_rows: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM attachments", [], |row| row.get(0))
        .expect("统计附件");
    assert_eq!(attachment_rows, 0, "migration 不得伪造附件记录");

    // 既有数据原样保留。
    let (title, status, project_id): (String, String, Option<String>) = database
        .connection()
        .query_row(
            "SELECT title, lifecycle_status, project_id FROM work_items WHERE id = ?1",
            [ITEM_ID],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("读回工作事项");
    assert_eq!(title, "虚构 M5 升级事项");
    assert_eq!(status, "completed");
    assert_eq!(project_id.as_deref(), Some(PROJECT_ID));
    let plan_title: String = database
        .connection()
        .query_row(
            "SELECT work_title_snapshot FROM daily_plan_items WHERE id = ?1",
            [PLAN_ITEM_ID],
            |row| row.get(0),
        )
        .expect("读回计划快照");
    assert_eq!(plan_title, "虚构 M5 升级事项（计划时标题）");
    let log_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_logs", [], |row| row.get(0))
        .expect("进度记录数");
    assert_eq!(log_count, 1);

    let names: Vec<String> = database
        .connection()
        .prepare("SELECT name FROM schema_migrations ORDER BY version")
        .expect("准备迁移名")
        .query_map([], |row| row.get(0))
        .expect("读取迁移名")
        .collect::<Result<_, _>>()
        .expect("收集迁移名");
    assert_eq!(names.len(), 15);
    assert_eq!(names[13], "0014_attachments");
    assert_eq!(names[14], "0015_focus_events_independent_retention");

    database.check_foreign_keys().expect("升级后外键");
    let health = database.health_report().expect("健康检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}

#[test]
fn failing_attachments_migration_rolls_back_to_schema_thirteen() {
    let dir = TestDir::new("m5-migration-rollback");
    let paths = dir.release_paths();
    prepare_schema_thirteen(&paths);

    // 在真实 0014 SQL 后追加一条违反 CHECK 的写入：CREATE TABLE 已执行，仍须整体回滚。
    let broken_sql: &'static str = Box::leak(
        format!(
            "{}\nINSERT INTO attachments (id, work_item_id, original_path, display_name, added_at) \
             VALUES ('7a777777-7777-4777-8777-777777777777', '{}', '', '空路径', \
                     '2026-12-04T00:00:00.000Z');",
            MIGRATIONS[13].sql, ITEM_ID
        )
        .into_boxed_str(),
    );
    let mut migrations = MIGRATIONS[..13].to_vec();
    migrations.push(Migration {
        version: 14,
        name: "0014_attachments",
        sql: broken_sql,
    });

    let mut connection = Connection::open(paths.database_file()).expect("重新打开 schema 13 库");
    let error = apply_migrations(&mut connection, paths.database_file(), &migrations, 14)
        .expect_err("追加的失败语句必须让 0014 整体回滚");
    match error {
        workmanager_core::DatabaseError::MigrationFailed { version, .. } => assert_eq!(version, 14),
        other => panic!("期望 migration-failed，实际：{other:?}"),
    }
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("回滚后版本"),
        13
    );
    assert!(
        !table_exists(&connection, "attachments"),
        "失败 migration 创建的附件表必须回滚"
    );
    let item_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM work_items", [], |row| row.get(0))
        .expect("回滚后事项数");
    assert_eq!(item_count, 1, "既有数据必须保留");
}

#[test]
fn attachments_table_enforces_constraints_and_cascades_with_the_archive() {
    let dir = TestDir::new("m5-migration-constraints");
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化 schema 14 数据库");
    let connection = database.connection();

    let insert = |id: &str, item: &str, path: &str| -> rusqlite::Result<usize> {
        connection.execute(
            "INSERT INTO attachments (id, work_item_id, original_path, display_name, added_at) \
             VALUES (?1, ?2, ?3, '虚构附件', '2026-12-04T00:00:00.000Z')",
            params![id, item, path],
        )
    };

    support::insert_work_item(
        connection,
        ITEM_ID,
        None,
        "虚构附件约束事项",
        "in_progress",
        "2026-12-01T00:00:00.000Z",
        "2026-12-01T00:00:00.000Z",
    );
    assert_eq!(
        insert(
            "7a888888-8888-4888-8888-888888888888",
            ITEM_ID,
            r"D:\虚构文件夹\附件.txt"
        )
        .expect("合法附件记录"),
        1
    );
    assert!(
        insert(
            "7a888888-8888-4888-8888-888888888889",
            ITEM_ID,
            r"D:\虚构文件夹\另一个.txt"
        )
        .is_ok(),
        "同一事项的不同文件路径允许关联"
    );
    assert!(
        insert(
            "7a888888-8888-4888-8888-88888888888a",
            ITEM_ID,
            r"D:\虚构文件夹\附件.txt"
        )
        .is_err(),
        "同一事项同一路径必须被唯一约束拒绝"
    );
    assert!(
        insert("7a888888-8888-4888-8888-88888888888b", ITEM_ID, "").is_err(),
        "空路径必须拒绝"
    );
    assert!(
        insert(
            "7a888888-8888-4888-8888-88888888888c",
            "7a000000-0000-4000-8000-00000000ffff",
            r"D:\虚构文件夹\孤儿.txt"
        )
        .is_err(),
        "未知工作事项必须被外键拒绝"
    );

    connection
        .execute("DELETE FROM work_items WHERE id = ?1", [ITEM_ID])
        .expect("删除工作事项");
    let remaining: i64 = connection
        .query_row("SELECT COUNT(*) FROM attachments", [], |row| row.get(0))
        .expect("统计附件");
    assert_eq!(remaining, 0, "附件关联必须随工作档案级联删除");
}
