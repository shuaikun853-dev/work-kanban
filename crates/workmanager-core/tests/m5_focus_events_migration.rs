//! M5 schema 14 → 15 migration 专项测试：执行事件独立保留（M5-A02）。
//!
//! 覆盖：全部既有执行事件、`write_order`、事项 ID、待补充进度和解决状态原样保留；
//! 表不再引用 `work_items`（只保留 work_logs 外键）；原 CHECK 约束继续生效；
//! 删除工作档案后事件仍保留原始事项 ID，且数据库完整性与外键检查正常。

mod support;

use rusqlite::params;
use support::{TestDir, count, insert_work_item, insert_work_log};
use workmanager_core::database::{apply_migrations, read_schema_version};
use workmanager_core::{Database, LATEST_SCHEMA_VERSION, MIGRATIONS};

const ITEM_A: &str = "7b111111-1111-4111-8111-111111111111";
const ITEM_B: &str = "7b222222-2222-4222-8222-222222222222";
const LOG_ID: &str = "7b333333-3333-4333-8333-333333333333";

type EventRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    i64,
    Option<String>,
    Option<String>,
);

fn read_events(connection: &rusqlite::Connection) -> Vec<EventRow> {
    connection
        .prepare(
            "SELECT write_order, id, event_type, from_work_item_id, to_work_item_id, \
                    occurred_at, pending_follow_up, resolved_at, resolved_by_work_log_id \
             FROM focus_switch_events ORDER BY write_order",
        )
        .expect("准备读取执行事件")
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
            ))
        })
        .expect("查询执行事件")
        .collect::<Result<_, _>>()
        .expect("收集执行事件")
}

/// 构造真实 schema 14 数据库：两项工作、进度记录和四类执行事件。
fn prepare_schema_fourteen(paths: &workmanager_core::PortablePaths) -> Vec<EventRow> {
    let mut connection =
        rusqlite::Connection::open(paths.database_file()).expect("打开 schema 14 库");
    apply_migrations(
        &mut connection,
        paths.database_file(),
        &MIGRATIONS[..14],
        14,
    )
    .expect("应用 0001～0014");
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("schema version"),
        14
    );

    insert_work_item(
        &connection,
        ITEM_A,
        None,
        "虚构执行事件事项 A",
        "in_progress",
        "2026-12-01T00:00:00.000Z",
        "2026-12-01T00:00:00.000Z",
    );
    insert_work_item(
        &connection,
        ITEM_B,
        None,
        "虚构执行事件事项 B",
        "in_progress",
        "2026-12-01T00:00:00.000Z",
        "2026-12-01T00:00:00.000Z",
    );
    insert_work_log(
        &connection,
        LOG_ID,
        ITEM_A,
        "2026-12-02",
        "虚构待补充进度的解决记录",
    );

    let insert = |id: &str,
                  event_type: &str,
                  from: Option<&str>,
                  to: Option<&str>,
                  occurred_at: &str,
                  pending: i64,
                  resolved_at: Option<&str>,
                  resolved_by: Option<&str>| {
        connection
            .execute(
                "INSERT INTO focus_switch_events \
                     (id, event_type, from_work_item_id, to_work_item_id, occurred_at, \
                      pending_follow_up, resolved_at, resolved_by_work_log_id) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    id,
                    event_type,
                    from,
                    to,
                    occurred_at,
                    pending,
                    resolved_at,
                    resolved_by
                ],
            )
            .expect("写入 schema 14 执行事件");
    };
    insert(
        "7b444444-4444-4444-8444-444444444444",
        "started",
        None,
        Some(ITEM_A),
        "2026-12-02T01:00:00.000Z",
        0,
        None,
        None,
    );
    insert(
        "7b555555-5555-4555-8555-555555555555",
        "switched",
        Some(ITEM_A),
        Some(ITEM_B),
        "2026-12-02T02:00:00.000Z",
        0,
        None,
        None,
    );
    insert(
        "7b666666-6666-4666-8666-666666666666",
        "skipped",
        Some(ITEM_B),
        None,
        "2026-12-02T03:00:00.000Z",
        1,
        None,
        None,
    );
    insert(
        "7b777777-7777-4777-8777-777777777777",
        "skipped",
        Some(ITEM_A),
        None,
        "2026-12-02T04:00:00.000Z",
        1,
        Some("2026-12-02T05:00:00.000Z"),
        Some(LOG_ID),
    );

    read_events(&connection)
}

#[test]
fn schema_fourteen_upgrades_to_fifteen_and_preserves_every_event_row() {
    let dir = TestDir::new("m5-focus-events-migration");
    let paths = dir.release_paths();
    let before = prepare_schema_fourteen(&paths);

    let database = Database::initialize(&paths).expect("升级到 schema 15");
    assert_eq!(LATEST_SCHEMA_VERSION, 15);
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(
        read_events(database.connection()),
        before,
        "执行事件必须原样保留"
    );
    let migration_name: String = database
        .connection()
        .query_row(
            "SELECT name FROM schema_migrations WHERE version = 15",
            [],
            |row| row.get(0),
        )
        .expect("读取 0015 migration 记录");
    assert_eq!(migration_name, "0015_focus_events_independent_retention");

    // 只保留 work_logs 外键；work_items 不再是执行事件的外键父表。
    let mut statement = database
        .connection()
        .prepare("PRAGMA foreign_key_list(focus_switch_events)")
        .expect("准备外键列表");
    let parent_tables: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(2))
        .expect("查询外键列表")
        .collect::<Result<_, _>>()
        .expect("收集外键父表");
    assert_eq!(parent_tables, vec!["work_logs".to_string()]);

    // 原 CHECK 约束仍然生效：started 必须有目标工作。
    let invalid_started = database.connection().execute(
        "INSERT INTO focus_switch_events \
             (id, event_type, from_work_item_id, to_work_item_id, occurred_at, pending_follow_up) \
         VALUES ('7b888888-8888-4888-8888-888888888888', 'started', NULL, NULL, \
                 '2026-12-03T00:00:00.000Z', 0)",
        [],
    );
    assert!(
        invalid_started.is_err(),
        "started 缺少目标工作必须被 CHECK 拒绝"
    );
    let invalid_ended = database.connection().execute(
        "INSERT INTO focus_switch_events \
             (id, event_type, from_work_item_id, to_work_item_id, occurred_at, pending_follow_up) \
         VALUES ('7b999999-9999-4999-8999-999999999999', 'ended', NULL, NULL, \
                 '2026-12-03T00:00:00.000Z', 0)",
        [],
    );
    assert!(
        invalid_ended.is_err(),
        "ended 缺少来源工作必须被 CHECK 拒绝"
    );

    // 删除工作档案：事件与原始事项 ID 保留，write_order 不变。
    database
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", [ITEM_A])
        .expect("删除工作档案");
    let after_delete = read_events(database.connection());
    assert_eq!(
        after_delete.len(),
        before.len(),
        "删除档案不得级联删除执行事件"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM focus_switch_events \
             WHERE from_work_item_id = ?1 OR to_work_item_id = ?1",
            &[&ITEM_A],
        ),
        3,
        "原始工作事项 ID 必须保留以便追溯来源"
    );
    assert_eq!(
        after_delete
            .iter()
            .map(|row| (row.0, row.3.clone(), row.4.clone()))
            .collect::<Vec<_>>(),
        before
            .iter()
            .map(|row| (row.0, row.3.clone(), row.4.clone()))
            .collect::<Vec<_>>(),
        "write_order 与事项 ID 不得改变"
    );

    database.check_foreign_keys().expect("升级与删除后外键检查");
    let health = database.health_report().expect("升级后完整性检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}
