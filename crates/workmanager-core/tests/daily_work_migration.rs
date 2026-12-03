//! M2 schema 8 → 10 migration 专项测试。
//!
//! 重点验证：
//! - 从已有 schema 8 升级到 10 时，既有工作事项、状态历史、子任务、创建组和批量副本原样保留；
//! - `user_version` 前进到 10，`schema_migrations` 追加 0009 / 0010；
//! - 新增的置顶列、每日计划、当前工作、切换事件和进度记录表为空/默认值，不伪造业务数据；
//! - 状态历史 event_type CHECK 扩展为 planned/started，旧历史行顺序不变，非法事件仍拒绝；
//! - 升级后 M2 服务可直接在旧数据上安排日期和置顶；
//! - 外键与完整性检查通过。

mod support;

use rusqlite::{Connection, params};
use support::TestDir;
use workmanager_core::database::{apply_migrations, read_schema_version};
use workmanager_core::{
    DailyWorkService, Database, LATEST_SCHEMA_VERSION, MIGRATIONS, WorkItemService,
};

const PROJECT_ID: &str = "11111111-1111-4111-8111-111111111111";
const CLOSED_ITEM_ID: &str = "22222222-2222-4222-8222-222222222222";
const PENDING_ITEM_ID: &str = "33333333-3333-4333-8333-333333333333";
const GROUP_ID: &str = "44444444-4444-4444-8444-444444444444";
const SUBTASK_ID: &str = "55555555-5555-4555-8555-555555555555";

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

/// 构造真实 schema 8 数据库：项目、两条工作事项（一条带完成/放弃/恢复历史与子任务）、
/// 一个创建组和成员关系；待安排事项带评分、截止日期和工作链接。
fn prepare_schema_eight(paths: &workmanager_core::PortablePaths) {
    let mut connection = Connection::open(paths.database_file()).expect("打开 schema 8 测试数据库");
    apply_migrations(&mut connection, paths.database_file(), &MIGRATIONS[..8], 8)
        .expect("应用 0001～0008 migration");
    assert_eq!(
        read_schema_version(&connection, paths.database_file()).expect("schema version"),
        8
    );
    assert!(!table_exists(&connection, "daily_plans"));
    assert!(!table_exists(&connection, "work_logs"));

    connection
        .execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
             VALUES (?1, '虚构升级项目', 0, '2026-12-02T00:00:00.000Z', '2026-12-02T00:00:00.000Z')",
            params![PROJECT_ID],
        )
        .expect("写入项目");
    connection
        .execute(
            "INSERT INTO work_items (\
                 id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                 description, work_link, created_at, updated_at\
             ) VALUES (?1, ?2, '升级前已完成虚构工作', 'abandoned', 4, 2, '2026-12-31', \
                 '升级前虚构描述', 'https://example.test/work', \
                 '2026-12-02T01:00:00.000Z', '2026-12-02T06:00:00.000Z')",
            params![CLOSED_ITEM_ID, PROJECT_ID],
        )
        .expect("写入已结束工作事项");
    connection
        .execute(
            "INSERT INTO work_items (\
                 id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                 description, work_link, created_at, updated_at\
             ) VALUES (?1, NULL, '升级前待安排虚构工作', 'pending', 5, 3, NULL, NULL, NULL, \
                 '2026-12-02T02:00:00.000Z', '2026-12-02T02:00:00.000Z')",
            params![PENDING_ITEM_ID],
        )
        .expect("写入待安排工作事项");

    for (id, event_type, old_status, new_status, occurred_at) in [
        (
            "history-abandoned",
            "abandoned",
            "pending",
            "abandoned",
            "2026-12-02T02:00:00.000Z",
        ),
        (
            "history-restored",
            "restored",
            "abandoned",
            "pending",
            "2026-12-02T03:00:00.000Z",
        ),
        (
            "history-abandoned-again",
            "abandoned",
            "pending",
            "abandoned",
            "2026-12-02T04:00:00.000Z",
        ),
    ] {
        connection
            .execute(
                "INSERT INTO work_item_history \
                     (id, work_item_id, event_type, old_status, new_status, occurred_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    CLOSED_ITEM_ID,
                    event_type,
                    old_status,
                    new_status,
                    occurred_at
                ],
            )
            .expect("写入升级前状态历史");
    }
    connection
        .execute(
            "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) \
             VALUES (?1, ?2, '升级前虚构子任务', 1, 1)",
            params![SUBTASK_ID, CLOSED_ITEM_ID],
        )
        .expect("写入升级前子任务");
    connection
        .execute(
            "INSERT INTO work_item_creation_groups (id, source_title, created_at) \
             VALUES (?1, '升级前虚构批量标题', '2026-12-02T05:00:00.000Z')",
            params![GROUP_ID],
        )
        .expect("写入升级前创建组");
    connection
        .execute(
            "INSERT INTO work_item_creation_group_members \
                 (group_id, work_item_id, source_project_id) \
             VALUES (?1, ?2, ?3)",
            params![GROUP_ID, CLOSED_ITEM_ID, PROJECT_ID],
        )
        .expect("写入升级前成员关系");
}

#[test]
fn upgrades_schema_eight_and_preserves_existing_business_data() {
    let dir = TestDir::new("daily-work-migration");
    let paths = dir.release_paths();
    prepare_schema_eight(&paths);

    let database = Database::initialize(&paths).expect("升级到 schema 10");
    assert_eq!(LATEST_SCHEMA_VERSION, 10);
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );

    // 既有工作事项字段原样保留，新 pinned_rank 列为 NULL。
    let item_row: (
        String,
        String,
        String,
        Option<i64>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        String,
        Option<i64>,
    ) = database
        .connection()
        .query_row(
            "SELECT project_id, title, lifecycle_status, importance, urgency, due_date, \
                    description, work_link, created_at, updated_at, pinned_rank \
             FROM work_items WHERE id = ?1",
            params![CLOSED_ITEM_ID],
            |row| {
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
                    row.get(9)?,
                    row.get(10)?,
                ))
            },
        )
        .expect("读取升级前工作事项");
    assert_eq!(
        item_row,
        (
            PROJECT_ID.to_string(),
            "升级前已完成虚构工作".to_string(),
            "abandoned".to_string(),
            Some(4),
            Some(2),
            Some("2026-12-31".to_string()),
            Some("升级前虚构描述".to_string()),
            Some("https://example.test/work".to_string()),
            "2026-12-02T01:00:00.000Z".to_string(),
            "2026-12-02T06:00:00.000Z".to_string(),
            None,
        )
    );

    // 状态历史按原写入顺序保留。
    let histories: Vec<(String, String, String, String)> = {
        let mut statement = database
            .connection()
            .prepare(
                "SELECT id, event_type, old_status, new_status FROM work_item_history \
                 WHERE work_item_id = ?1 ORDER BY write_order ASC",
            )
            .expect("准备历史查询");
        statement
            .query_map(params![CLOSED_ITEM_ID], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .expect("读取历史")
            .collect::<Result<_, _>>()
            .expect("收集历史")
    };
    assert_eq!(
        histories,
        vec![
            (
                "history-abandoned".to_string(),
                "abandoned".to_string(),
                "pending".to_string(),
                "abandoned".to_string()
            ),
            (
                "history-restored".to_string(),
                "restored".to_string(),
                "abandoned".to_string(),
                "pending".to_string()
            ),
            (
                "history-abandoned-again".to_string(),
                "abandoned".to_string(),
                "pending".to_string(),
                "abandoned".to_string()
            ),
        ]
    );

    // 子任务、创建组与成员关系保留。
    let subtask: (String, i64, i64) = database
        .connection()
        .query_row(
            "SELECT title, is_completed, sort_order FROM subtasks WHERE id = ?1",
            params![SUBTASK_ID],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("读取升级前子任务");
    assert_eq!(subtask, ("升级前虚构子任务".to_string(), 1, 1));
    let member: (String, String) = database
        .connection()
        .query_row(
            "SELECT group_id, source_project_id FROM work_item_creation_group_members \
             WHERE work_item_id = ?1",
            params![CLOSED_ITEM_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("读取升级前成员关系");
    assert_eq!(member, (GROUP_ID.to_string(), PROJECT_ID.to_string()));

    // 新表存在且不伪造 M2 业务数据。
    for table in [
        "daily_plans",
        "daily_plan_items",
        "work_logs",
        "focus_state",
        "focus_switch_events",
    ] {
        assert!(
            table_exists(database.connection(), table),
            "缺少新表 {table}"
        );
    }
    let daily_plan_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM daily_plans", [], |row| row.get(0))
        .expect("统计每日计划");
    assert_eq!(daily_plan_count, 0);
    let log_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_logs", [], |row| row.get(0))
        .expect("统计进度记录");
    assert_eq!(log_count, 0);
    let event_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM focus_switch_events", [], |row| {
            row.get(0)
        })
        .expect("统计切换事件");
    assert_eq!(event_count, 0);
    let focus_row: (i64, Option<String>) = database
        .connection()
        .query_row(
            "SELECT singleton_id, current_work_item_id FROM focus_state",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("读取当前工作指针初始行");
    assert_eq!(focus_row, (1, None));

    // 迁移记录版本与名称。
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
    assert_eq!(names.len(), 10);
    assert_eq!(names[8], "0009_daily_work_management");
    assert_eq!(names[9], "0010_work_item_history_daily_events");
}

#[test]
fn upgraded_history_accepts_new_event_types_and_rejects_unknown_ones() {
    let dir = TestDir::new("daily-work-migration-history-check");
    let paths = dir.release_paths();
    prepare_schema_eight(&paths);
    let database = Database::initialize(&paths).expect("升级到 schema 10");

    database
        .connection()
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('history-planned-new', ?1, 'planned', 'pending', 'not_started', \
                 '2026-12-03T00:00:00.000Z')",
            params![PENDING_ITEM_ID],
        )
        .expect("升级后应允许 planned 事件");
    database
        .connection()
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES ('history-started-new', ?1, 'started', 'not_started', 'in_progress', \
                 '2026-12-03T00:01:00.000Z')",
            params![PENDING_ITEM_ID],
        )
        .expect("升级后应允许 started 事件");
    let rejected = database.connection().execute(
        "INSERT INTO work_item_history \
             (id, work_item_id, event_type, old_status, new_status, occurred_at) \
         VALUES ('history-illegal', ?1, 'skip', 'pending', 'pending', \
             '2026-12-03T00:02:00.000Z')",
        params![PENDING_ITEM_ID],
    );
    assert!(rejected.is_err(), "非法事件类型必须继续被 CHECK 拒绝");
    drop(database);

    // M2 服务可以在升级后的旧数据上安排日期与置顶。
    let mut database = Database::initialize(&paths).expect("重开升级后的数据库");
    let date = DailyWorkService::business_today();
    let planned = DailyWorkService::plan_work_item(&mut database, PENDING_ITEM_ID, &date)
        .expect("升级后安排旧待安排事项");
    assert_eq!(planned.today_plan.len(), 1);
    assert_eq!(
        planned.today_plan[0].work_item_id.as_deref(),
        Some(PENDING_ITEM_ID)
    );
    let planned_item_id = planned.today_plan[0]
        .work_item_id
        .clone()
        .expect("工作事项 ID");
    let pinned =
        DailyWorkService::pin_work_item(&mut database, &planned_item_id).expect("升级后置顶");
    assert_eq!(pinned.global_priority.len(), 1);
    assert!(pinned.global_priority[0].is_pinned);
    assert_eq!(
        WorkItemService::get(&database, PENDING_ITEM_ID)
            .expect("读取升级后事项")
            .lifecycle_status,
        "not_started"
    );
    database.check_foreign_keys().expect("升级后外键");
    let health = database.health_report().expect("升级后健康检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}
