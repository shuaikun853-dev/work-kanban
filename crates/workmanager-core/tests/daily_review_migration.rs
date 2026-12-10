//! M3 schema 11 → 12 migration 专项测试。
//!
//! 覆盖：既有项目、工作事项、状态历史、每日计划、进度记录和置顶数据原样保留；
//! `user_version` 前进到 12 并记录 0012；新表初始为空（官方日历在启动时导入，不由
//! migration 伪造）；reminder_state 固定单行；历史事件 CHECK 扩展 progressed。

mod support;

use rusqlite::{Connection, params};
use support::TestDir;
use workmanager_core::database::{apply_migrations, read_schema_version};
use workmanager_core::{Database, LATEST_SCHEMA_VERSION, MIGRATIONS};

const PROJECT_ID: &str = "61111111-1111-4111-8111-111111111111";
const ITEM_ID: &str = "62222222-2222-4222-8222-222222222222";
const PLAN_ID: &str = "63333333-3333-4333-8333-333333333333";
const PLAN_ITEM_ID: &str = "64444444-4444-4444-8444-444444444444";
const LOG_ID: &str = "65555555-5555-4555-8555-555555555555";
const HISTORY_ID: &str = "66666666-6666-4666-8666-666666666666";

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

/// 构造真实 schema 11 数据库：项目、带完成历史/置顶的工作事项、每日计划与进度记录。
fn prepare_schema_eleven(paths: &workmanager_core::PortablePaths) {
    let mut connection =
        Connection::open(paths.database_file()).expect("打开 schema 11 测试数据库");
    apply_migrations(
        &mut connection,
        paths.database_file(),
        &MIGRATIONS[..11],
        11,
    )
    .expect("应用 0001～0011 migration");
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("schema version"),
        11
    );
    assert!(!table_exists(&connection, "calendar_days"));
    assert!(!table_exists(&connection, "daily_reviews"));

    connection
        .execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
             VALUES (?1, '虚构 M3 升级项目', 0, '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z')",
            params![PROJECT_ID],
        )
        .expect("写入项目");
    connection
        .execute(
            "INSERT INTO work_items \
                 (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                  description, work_link, pinned_rank, created_at, updated_at) \
             VALUES (?1, ?2, '虚构 M3 升级事项', 'completed', 3, 4, NULL, NULL, NULL, NULL, \
                     '2026-12-01T00:00:00.000Z', '2026-12-04T00:00:00.000Z')",
            params![ITEM_ID, PROJECT_ID],
        )
        .expect("写入工作事项");
    connection
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES (?1, ?2, 'completed', 'in_progress', 'completed', '2026-12-04T00:00:00.000Z')",
            params![HISTORY_ID, ITEM_ID],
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
             VALUES (?1, ?2, ?3, ?4, '虚构 M3 升级事项', '虚构 M3 升级项目', 1, \
                     '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z', 0)",
            params![PLAN_ITEM_ID, PLAN_ID, ITEM_ID, PROJECT_ID],
        )
        .expect("写入计划项");
    connection
        .execute(
            "INSERT INTO work_logs \
                 (id, work_item_id, work_date, what_done, current_progress, problem, solution, \
                  next_step, created_at) \
             VALUES (?1, ?2, '2026-12-04', '虚构升级前进度', NULL, NULL, NULL, NULL, \
                     '2026-12-04T00:00:00.000Z')",
            params![LOG_ID, ITEM_ID],
        )
        .expect("写入进度记录");
}

#[test]
fn schema_eleven_upgrades_to_twelve_and_preserves_existing_data() {
    let dir = TestDir::new("m3-migration-schema-eleven");
    let paths = dir.release_paths();
    prepare_schema_eleven(&paths);

    let database = Database::initialize(&paths).expect("升级到 schema 13");
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(LATEST_SCHEMA_VERSION, 13);

    // 新表存在且为空；官方日历由启动导入，不由 migration 伪造。
    for table in [
        "calendar_days",
        "attendance_records",
        "daily_reviews",
        "daily_review_items",
        "reminder_state",
    ] {
        assert!(table_exists(database.connection(), table), "缺少表 {table}");
    }
    for table in [
        "calendar_days",
        "attendance_records",
        "daily_reviews",
        "daily_review_items",
    ] {
        let count: i64 = database
            .connection()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("统计新表");
        assert_eq!(count, 0, "{table} 在 migration 中必须为空");
    }
    let reminder_rows: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM reminder_state", [], |row| row.get(0))
        .expect("提醒状态行数");
    assert_eq!(reminder_rows, 1);

    // 既有数据原样保留。
    let (title, status, project_id): (String, String, Option<String>) = database
        .connection()
        .query_row(
            "SELECT title, lifecycle_status, project_id FROM work_items WHERE id = ?1",
            [ITEM_ID],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("读回工作事项");
    assert_eq!(title, "虚构 M3 升级事项");
    assert_eq!(status, "completed");
    assert_eq!(project_id.as_deref(), Some(PROJECT_ID));
    let history_count: i64 = database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM work_item_history WHERE work_item_id = ?1",
            [ITEM_ID],
            |row| row.get(0),
        )
        .expect("历史行数");
    assert_eq!(history_count, 1);
    let log_what_done: String = database
        .connection()
        .query_row(
            "SELECT what_done FROM work_logs WHERE id = ?1",
            [LOG_ID],
            |row| row.get(0),
        )
        .expect("读回进度记录");
    assert_eq!(log_what_done, "虚构升级前进度");
    let plan_item_count: i64 = database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM daily_plan_items WHERE id = ?1",
            [PLAN_ITEM_ID],
            |row| row.get(0),
        )
        .expect("计划项行数");
    assert_eq!(plan_item_count, 1);

    // 历史事件 CHECK 扩展 progressed，未知事件仍拒绝。
    database
        .connection()
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('67777777-7777-4777-8777-777777777777', ?1, 'progressed', \
                     'not_started', 'in_progress', '2026-12-05T00:00:00.000Z')",
            [ITEM_ID],
        )
        .expect("允许 progressed 历史");
    let unknown = database.connection().execute(
        "INSERT INTO work_item_history \
             (id, work_item_id, event_type, old_status, new_status, occurred_at) \
         VALUES ('68888888-8888-4888-8888-888888888888', ?1, 'not_a_real_event', \
                 'not_started', 'in_progress', '2026-12-05T00:00:00.000Z')",
        [ITEM_ID],
    );
    assert!(unknown.is_err(), "未知历史事件必须拒绝");

    // migration 名称与 version 记录一致。
    let names: Vec<String> = database
        .connection()
        .prepare("SELECT name FROM schema_migrations ORDER BY version")
        .expect("准备迁移名")
        .query_map([], |row| row.get(0))
        .expect("读取迁移名")
        .collect::<Result<_, _>>()
        .expect("收集迁移名");
    assert_eq!(names.len(), 13);
    assert_eq!(names[11], "0012_daily_review_and_calendar");
    assert_eq!(names[12], "0013_daily_report_snapshots");

    database.check_foreign_keys().expect("升级后外键");
    let health = database.health_report().expect("健康检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}

#[test]
fn calendar_rows_allow_official_and_manual_same_date_and_constraints_hold() {
    let dir = TestDir::new("m3-migration-calendar-constraints");
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化");

    database
        .connection()
        .execute(
            "INSERT INTO calendar_days (calendar_date, source, day_type, note, updated_at) \
             VALUES ('2026-12-04', 'official', 'workday', NULL, '2026-12-01T00:00:00.000Z')",
            [],
        )
        .expect("官方行");
    database
        .connection()
        .execute(
            "INSERT INTO calendar_days (calendar_date, source, day_type, note, updated_at) \
             VALUES ('2026-12-04', 'manual', 'restday', '公司休假', '2026-12-01T00:00:00.000Z')",
            [],
        )
        .expect("同日手动覆盖");
    let invalid_type = database.connection().execute(
        "INSERT INTO calendar_days (calendar_date, source, day_type, note, updated_at) \
         VALUES ('2026-12-05', 'manual', 'holiday', NULL, '2026-12-01T00:00:00.000Z')",
        [],
    );
    assert!(invalid_type.is_err(), "非法 day_type 必须拒绝");
    let invalid_source = database.connection().execute(
        "INSERT INTO calendar_days (calendar_date, source, day_type, note, updated_at) \
         VALUES ('2026-12-06', 'default', 'restday', NULL, '2026-12-01T00:00:00.000Z')",
        [],
    );
    assert!(
        invalid_source.is_err(),
        "default 不落库，非法 source 必须拒绝"
    );
}
