//! M1-03 schema 7 → 8 子任务 migration 专项测试。
//!
//! 重点验证：
//! - 从已有 schema 7 升级到 8 时，既有工作事项、状态历史、创建组和批量副本原样保留；
//! - `user_version` 前进到 8，`schema_migrations` 追加 0008；
//! - 新 `subtasks` 表为空，旧事项可直接新增子任务且不补写父事项状态历史；
//! - 外键与 STRICT 约束真实生效，删除工作事项时子任务级联删除。

mod support;

use rusqlite::{Connection, params};
use support::TestDir;
use workmanager_core::database::{apply_migrations, read_schema_version};
use workmanager_core::{Database, LATEST_SCHEMA_VERSION, MIGRATIONS, WorkItemService};

const PROJECT_ID: &str = "11111111-1111-4111-8111-111111111111";
const PROJECT_B_ID: &str = "55555555-5555-4555-8555-555555555555";
const WORK_ITEM_ID: &str = "22222222-2222-4222-8222-222222222222";
const SECOND_COPY_ID: &str = "66666666-6666-4666-8666-666666666666";
const GROUP_ID: &str = "33333333-3333-4333-8333-333333333333";

fn table_exists(connection: &Connection, table: &str) -> bool {
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get(0),
        )
        .expect("sqlite_master 查询");
    count > 0
}

/// 构造真实 schema 7 数据库：两条多项目批量副本（其中一条带两条状态历史）、
/// 一个创建组和两条成员关系。
fn prepare_schema_seven(paths: &workmanager_core::PortablePaths) {
    let mut connection = Connection::open(paths.database_file()).expect("打开 schema 7 测试数据库");
    apply_migrations(&mut connection, paths.database_file(), &MIGRATIONS[..7], 7)
        .expect("应用 0001～0007 migration");
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("schema version"),
        7
    );
    assert!(!table_exists(&connection, "subtasks"));

    connection
        .execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
             VALUES (?1, '虚构升级项目', 0, '2026-12-02T00:00:00.000Z', '2026-12-02T00:00:00.000Z')",
            params![PROJECT_ID],
        )
        .expect("写入项目甲");
    connection
        .execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
             VALUES (?1, '虚构升级项目乙', 0, '2026-12-02T00:00:00.000Z', '2026-12-02T00:00:00.000Z')",
            params![PROJECT_B_ID],
        )
        .expect("写入项目乙");
    connection
        .execute(
            "INSERT INTO work_items (\
                 id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                 description, work_link, created_at, updated_at\
             ) VALUES (?1, ?2, '升级前虚构工作', 'abandoned', 4, 2, '2026-12-31', \
                 '升级前虚构描述', 'https://example.test/work', \
                 '2026-12-02T01:00:00.000Z', '2026-12-02T03:00:00.000Z')",
            params![WORK_ITEM_ID, PROJECT_ID],
        )
        .expect("写入工作事项甲");
    connection
        .execute(
            "INSERT INTO work_items (\
                 id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                 description, work_link, created_at, updated_at\
             ) VALUES (?1, ?2, '升级前虚构工作', 'pending', NULL, NULL, NULL, NULL, NULL, \
                 '2026-12-02T01:00:00.000Z', '2026-12-02T01:00:00.000Z')",
            params![SECOND_COPY_ID, PROJECT_B_ID],
        )
        .expect("写入工作事项乙");
    connection
        .execute(
            "INSERT INTO work_item_creation_groups (id, source_title, created_at) \
             VALUES (?1, '升级前虚构工作', '2026-12-02T01:00:00.000Z')",
            params![GROUP_ID],
        )
        .expect("写入创建组");
    connection
        .execute(
            "INSERT INTO work_item_creation_group_members \
                 (group_id, work_item_id, source_project_id) \
             VALUES (?1, ?2, ?3)",
            params![GROUP_ID, WORK_ITEM_ID, PROJECT_ID],
        )
        .expect("写入成员关系甲");
    connection
        .execute(
            "INSERT INTO work_item_creation_group_members \
                 (group_id, work_item_id, source_project_id) \
             VALUES (?1, ?2, ?3)",
            params![GROUP_ID, SECOND_COPY_ID, PROJECT_B_ID],
        )
        .expect("写入成员关系乙");
    connection
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('history-abandoned', ?1, 'abandoned', 'pending', 'abandoned', \
                 '2026-12-02T02:00:00.000Z')",
            params![WORK_ITEM_ID],
        )
        .expect("写入放弃历史");
    connection
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('history-restored', ?1, 'restored', 'abandoned', 'pending', \
                 '2026-12-02T03:00:00.000Z')",
            params![WORK_ITEM_ID],
        )
        .expect("写入恢复历史");
    drop(connection);
}

#[test]
fn upgrades_schema_seven_and_preserves_work_items_history_and_copies() {
    let dir = TestDir::new("subtasks-migration");
    let paths = dir.release_paths();
    prepare_schema_seven(&paths);

    let mut database = Database::initialize(&paths).expect("升级到 schema 8");
    assert_eq!(LATEST_SCHEMA_VERSION, 15);
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );
    assert!(table_exists(database.connection(), "subtasks"));

    // 旧工作事项全部字段原样保留。
    let row: (String, String, String, Option<i64>, Option<i64>, Option<String>, String) = database
        .connection()
        .query_row(
            "SELECT project_id, title, lifecycle_status, importance, urgency, work_link, updated_at \
             FROM work_items WHERE id = ?1",
            params![WORK_ITEM_ID],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .expect("原工作事项");
    assert_eq!(
        row,
        (
            PROJECT_ID.to_string(),
            "升级前虚构工作".to_string(),
            "abandoned".to_string(),
            Some(4),
            Some(2),
            Some("https://example.test/work".to_string()),
            "2026-12-02T03:00:00.000Z".to_string(),
        )
    );

    // 状态历史按原写入顺序完整保留。
    let history = WorkItemService::list_history(&database, WORK_ITEM_ID).expect("升级后历史");
    assert_eq!(
        history
            .iter()
            .map(|row| (
                row.event_type.as_str(),
                row.old_status.as_str(),
                row.new_status.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            ("abandoned", "pending", "abandoned"),
            ("restored", "abandoned", "pending")
        ],
        "升级不得改写或重排状态历史"
    );

    // 创建组与两条批量副本成员关系保留。
    let members: Vec<(String, String, String)> = {
        let mut statement = database
            .connection()
            .prepare(
                "SELECT work_item_id, group_id, source_project_id \
                 FROM work_item_creation_group_members ORDER BY work_item_id",
            )
            .expect("查询成员关系");
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .expect("读取成员关系")
            .collect::<Result<_, _>>()
            .expect("收集成员关系")
    };
    assert_eq!(
        members,
        vec![
            (
                WORK_ITEM_ID.to_string(),
                GROUP_ID.to_string(),
                PROJECT_ID.to_string()
            ),
            (
                SECOND_COPY_ID.to_string(),
                GROUP_ID.to_string(),
                PROJECT_B_ID.to_string()
            ),
        ],
        "升级不得丢失或改写批量副本与创建时的项目集合"
    );
    let copy_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_items", [], |row| row.get(0))
        .expect("升级后工作事项数");
    assert_eq!(copy_count, 2, "升级不得丢失或复制批量副本");

    // 旧事项可直接新增子任务；新增不改变原放弃状态，也不追加状态历史。
    let subtask = WorkItemService::create_subtask(&mut database, WORK_ITEM_ID, "升级后新增子任务")
        .expect("旧事项新增子任务");
    assert_eq!(subtask.work_item_id, WORK_ITEM_ID);
    let after = database
        .connection()
        .query_row(
            "SELECT lifecycle_status, updated_at FROM work_items WHERE id = ?1",
            params![WORK_ITEM_ID],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .expect("新增子任务后的工作事项");
    assert_eq!(
        after,
        (
            "abandoned".to_string(),
            "2026-12-02T03:00:00.000Z".to_string()
        ),
        "新增子任务不得改父事项状态或更新时间"
    );
    assert_eq!(
        WorkItemService::list_history(&database, WORK_ITEM_ID)
            .expect("新增子任务后的历史")
            .len(),
        2,
        "新增子任务不得追加状态历史"
    );

    let names: Vec<String> = {
        let mut statement = database
            .connection()
            .prepare("SELECT name FROM schema_migrations ORDER BY version")
            .expect("迁移名");
        statement
            .query_map([], |row| row.get(0))
            .expect("读取迁移")
            .collect::<Result<_, _>>()
            .expect("收集迁移")
    };
    assert_eq!(names.len(), 15);
    assert_eq!(names[7], "0008_subtasks");
    assert_eq!(names[12], "0013_daily_report_snapshots");

    database.check_foreign_keys().expect("升级后外键");
    let health = database.health_report().expect("健康检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}

#[test]
fn subtasks_enforce_foreign_key_strict_types_and_cascade_delete() {
    let dir = TestDir::new("subtasks-constraints");
    let paths = dir.release_paths();
    let mut database = Database::initialize(&paths).expect("初始化最新 schema");
    let item = WorkItemService::create(&mut database, "虚构约束主事项", None).expect("创建事项");

    // 不存在的工作事项不得写入子任务。
    let orphan = database.connection().execute(
        "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) \
         VALUES ('orphan', 'missing-work-item', '孤儿子任务', 0, 1)",
        [],
    );
    assert!(orphan.is_err(), "子任务外键必须拒绝不存在的工作事项");

    // STRICT 表：勾选标记不接受文本。
    let wrong_type = database.connection().execute(
        "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) \
         VALUES ('wrong-type', ?1, '类型错误子任务', 'yes', 1)",
        params![item.id],
    );
    assert!(wrong_type.is_err(), "STRICT 表必须拒绝文本型勾选标记");

    // CHECK 约束：勾选标记只允许 0/1。
    let out_of_range = database.connection().execute(
        "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) \
         VALUES ('out-of-range', ?1, '越界子任务', 2, 1)",
        params![item.id],
    );
    assert!(out_of_range.is_err(), "勾选标记必须是 0 或 1");

    // 用真实外键数据验证级联删除：删除工作事项后子任务不残留。
    let subtask =
        WorkItemService::create_subtask(&mut database, &item.id, "级联删除子任务").expect("子任务");
    database
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", params![item.id])
        .expect("删除工作事项");
    let remaining: i64 = database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM subtasks WHERE id = ?1",
            params![subtask.id],
            |row| row.get(0),
        )
        .expect("统计残留子任务");
    assert_eq!(remaining, 0, "删除工作事项必须级联删除子任务");
}
