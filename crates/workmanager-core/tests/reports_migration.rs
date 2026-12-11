//! M4 schema 12 → 13 migration 专项测试。
//!
//! 覆盖：既有项目、工作事项、状态历史、每日计划、每日复盘、复盘明细和进度记录原样保留；
//! `user_version` 前进到 13 并记录 0013；日报快照表初始为空；表约束拒绝非法状态和非 JSON
//! 摘要；0013 内任意语句失败时整个 migration 回滚，旧版本与既有数据不变。

mod support;

use rusqlite::{Connection, params};
use support::TestDir;
use workmanager_core::database::{Migration, apply_migrations, read_schema_version};
use workmanager_core::{Database, LATEST_SCHEMA_VERSION, MIGRATIONS};

const PROJECT_ID: &str = "71111111-1111-4111-8111-111111111111";
const ITEM_ID: &str = "72222222-2222-4222-8222-222222222222";
const PLAN_ID: &str = "73333333-3333-4333-8333-333333333333";
const PLAN_ITEM_ID: &str = "74444444-4444-4444-8444-444444444444";
const REVIEW_ITEM_ID: &str = "75555555-5555-4555-8555-555555555555";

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

/// 构造真实 schema 12 数据库：项目、已完成事项与历史、计划、已确认复盘、进度记录。
fn prepare_schema_twelve(paths: &workmanager_core::PortablePaths) {
    let mut connection =
        Connection::open(paths.database_file()).expect("打开 schema 12 测试数据库");
    apply_migrations(
        &mut connection,
        paths.database_file(),
        &MIGRATIONS[..12],
        12,
    )
    .expect("应用 0001～0012 migration");
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("schema version"),
        12
    );
    assert!(!table_exists(&connection, "daily_report_snapshots"));

    connection
        .execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
             VALUES (?1, '虚构 M4 升级项目', 0, '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z')",
            params![PROJECT_ID],
        )
        .expect("写入项目");
    connection
        .execute(
            "INSERT INTO work_items \
                 (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                  description, work_link, pinned_rank, created_at, updated_at) \
             VALUES (?1, ?2, '虚构 M4 升级事项', 'completed', 3, 4, NULL, NULL, NULL, NULL, \
                     '2026-12-01T00:00:00.000Z', '2026-12-04T00:00:00.000Z')",
            params![ITEM_ID, PROJECT_ID],
        )
        .expect("写入工作事项");
    connection
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('76666666-6666-4666-8666-666666666666', ?1, 'completed', 'in_progress', \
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
             VALUES (?1, ?2, ?3, ?4, '虚构 M4 升级事项（计划时标题）', '虚构 M4 升级项目', 1, \
                     '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z', 0)",
            params![PLAN_ITEM_ID, PLAN_ID, ITEM_ID, PROJECT_ID],
        )
        .expect("写入计划项");
    connection
        .execute(
            "INSERT INTO daily_reviews \
                 (work_date, status, no_work_confirmed, started_at, completed_at, updated_at) \
             VALUES ('2026-12-04', 'completed', 0, '2026-12-05T00:00:00.000Z', \
                     '2026-12-05T00:00:00.000Z', '2026-12-05T00:00:00.000Z')",
            [],
        )
        .expect("写入复盘");
    connection
        .execute(
            "INSERT INTO daily_review_items \
                 (id, work_date, plan_item_id, work_item_id, title_snapshot, \
                  project_name_snapshot, source, result, sort_order, created_at, updated_at) \
             VALUES (?1, '2026-12-04', ?2, ?3, '虚构 M4 升级事项（复盘时标题）', \
                     '虚构 M4 升级项目', 'planned', 'completed', 1, \
                     '2026-12-05T00:00:00.000Z', '2026-12-05T00:00:00.000Z')",
            params![REVIEW_ITEM_ID, PLAN_ITEM_ID, ITEM_ID],
        )
        .expect("写入复盘条目");
    connection
        .execute(
            "INSERT INTO work_logs \
                 (id, work_item_id, work_date, what_done, current_progress, problem, solution, \
                  next_step, created_at) \
             VALUES ('77777777-7777-4777-8777-777777777777', ?1, '2026-12-04', \
                     '虚构升级前进度', NULL, NULL, NULL, NULL, '2026-12-04T00:00:00.000Z')",
            params![ITEM_ID],
        )
        .expect("写入进度记录");
}

#[test]
fn schema_twelve_upgrades_to_thirteen_and_preserves_existing_data() {
    let dir = TestDir::new("m4-migration-schema-twelve");
    let paths = dir.release_paths();
    prepare_schema_twelve(&paths);

    let database = Database::initialize(&paths).expect("升级到 schema 13");
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(LATEST_SCHEMA_VERSION, 15);
    assert!(
        table_exists(database.connection(), "daily_report_snapshots"),
        "缺少日报快照表"
    );
    let snapshot_rows: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM daily_report_snapshots", [], |row| {
            row.get(0)
        })
        .expect("统计日报快照");
    assert_eq!(snapshot_rows, 0, "migration 不得伪造日报快照");

    // 既有数据原样保留，计划与复盘快照分别保留各自的标题。
    let (title, status, project_id): (String, String, Option<String>) = database
        .connection()
        .query_row(
            "SELECT title, lifecycle_status, project_id FROM work_items WHERE id = ?1",
            [ITEM_ID],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("读回工作事项");
    assert_eq!(title, "虚构 M4 升级事项");
    assert_eq!(status, "completed");
    assert_eq!(project_id.as_deref(), Some(PROJECT_ID));
    let plan_title: String = database
        .connection()
        .query_row(
            "SELECT work_title_snapshot FROM daily_plan_items WHERE id = ?1",
            [PLAN_ITEM_ID],
            |row| row.get(0),
        )
        .expect("读回计划项");
    assert_eq!(plan_title, "虚构 M4 升级事项（计划时标题）");
    let (review_result, review_title): (String, String) = database
        .connection()
        .query_row(
            "SELECT result, title_snapshot FROM daily_review_items WHERE id = ?1",
            [REVIEW_ITEM_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("读回复盘条目");
    assert_eq!(review_result, "completed");
    assert_eq!(review_title, "虚构 M4 升级事项（复盘时标题）");
    let log_what_done: String = database
        .connection()
        .query_row(
            "SELECT what_done FROM work_logs WHERE work_item_id = ?1",
            [ITEM_ID],
            |row| row.get(0),
        )
        .expect("读回进度记录");
    assert_eq!(log_what_done, "虚构升级前进度");

    // 快照表约束：合法行写入成功；非法状态、非法 JSON、重复日期均拒绝。
    database
        .connection()
        .execute(
            "INSERT INTO daily_report_snapshots \
                 (work_date, review_status, summary_json, generated_at, updated_at) \
             VALUES ('2026-12-04', 'completed', '{\"schemaVersion\":1,\"items\":[]}', \
                     '2026-12-05T00:00:00.000Z', '2026-12-05T00:00:00.000Z')",
            [],
        )
        .expect("写入合法日报快照");
    assert!(
        database
            .connection()
            .execute(
                "INSERT INTO daily_report_snapshots \
                     (work_date, review_status, summary_json, generated_at, updated_at) \
                 VALUES ('2026-12-05', 'unknown', '{}', '2026-12-05T00:00:00.000Z', \
                         '2026-12-05T00:00:00.000Z')",
                [],
            )
            .is_err(),
        "非法复盘状态必须拒绝"
    );
    assert!(
        database
            .connection()
            .execute(
                "INSERT INTO daily_report_snapshots \
                     (work_date, review_status, summary_json, generated_at, updated_at) \
                 VALUES ('2026-12-05', 'completed', 'not-json', '2026-12-05T00:00:00.000Z', \
                         '2026-12-05T00:00:00.000Z')",
                [],
            )
            .is_err(),
        "非 JSON 摘要必须拒绝"
    );
    assert!(
        database
            .connection()
            .execute(
                "INSERT INTO daily_report_snapshots \
                     (work_date, review_status, summary_json, generated_at, updated_at) \
                 VALUES ('2026-12-04', 'completed', '{}', '2026-12-05T00:00:00.000Z', \
                         '2026-12-05T00:00:00.000Z')",
                [],
            )
            .is_err(),
        "同一工作日只允许一份日报"
    );

    let names: Vec<String> = database
        .connection()
        .prepare("SELECT name FROM schema_migrations ORDER BY version")
        .expect("准备迁移名")
        .query_map([], |row| row.get(0))
        .expect("读取迁移名")
        .collect::<Result<_, _>>()
        .expect("收集迁移名");
    assert_eq!(names.len(), 15);
    assert_eq!(names[12], "0013_daily_report_snapshots");
    assert_eq!(names[14], "0015_focus_events_independent_retention");

    database.check_foreign_keys().expect("升级后外键");
    let health = database.health_report().expect("健康检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}

#[test]
fn failing_report_snapshot_migration_rolls_back_to_schema_twelve() {
    let dir = TestDir::new("m4-migration-rollback");
    let paths = dir.release_paths();
    prepare_schema_twelve(&paths);

    // 在真实 0013 SQL 后追加一条必然失败的语句：CREATE TABLE 已执行，仍须整体回滚。
    let broken_sql: &'static str = Box::leak(
        format!(
            "{}\nINSERT INTO daily_report_snapshots \
                 (work_date, review_status, summary_json, generated_at, updated_at) \
             VALUES ('2026-12-04', 'not-a-status', '{{}}', 'x', 'x');",
            MIGRATIONS[12].sql
        )
        .into_boxed_str(),
    );
    let mut migrations = MIGRATIONS[..12].to_vec();
    migrations.push(Migration {
        version: 13,
        name: "0013_daily_report_snapshots",
        sql: broken_sql,
    });

    let mut connection = Connection::open(paths.database_file()).expect("重新打开 schema 12 库");
    let error = apply_migrations(&mut connection, paths.database_file(), &migrations, 13)
        .expect_err("追加的失败语句必须让 0013 整体回滚");
    match error {
        workmanager_core::DatabaseError::MigrationFailed { version, .. } => {
            assert_eq!(version, 13)
        }
        other => panic!("期望 migration-failed，实际：{other:?}"),
    }
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("回滚后版本"),
        12
    );
    assert!(
        !table_exists(&connection, "daily_report_snapshots"),
        "失败 migration 创建的日报快照表必须回滚"
    );
    let item_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM work_items", [], |row| row.get(0))
        .expect("回滚后事项数");
    assert_eq!(item_count, 1, "既有数据必须保留");
    let review_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM daily_review_items", [], |row| {
            row.get(0)
        })
        .expect("回滚后复盘条目数");
    assert_eq!(review_count, 1);
}
