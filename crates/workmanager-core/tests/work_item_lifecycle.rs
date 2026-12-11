//! M1-02 工作事项状态动作与历史（真实 SQLite）。
//!
//! 覆盖：完成和放弃必须由明确动作触发；跳过、没做和字段编辑保留原状态；
//! 恢复已放弃事项回到待安排并追加历史；状态与历史同一事务，失败后重启仍是原样；
//! 批量创建重试在副本已流转后仍返回原批次和原 ID；schema 6 旧库升级不补写历史。

mod support;

use rusqlite::params;
use support::TestDir;
use workmanager_core::database::{apply_migrations, read_schema_version};
use workmanager_core::{
    Database, LATEST_SCHEMA_VERSION, MIGRATIONS, ProjectService, StatusNeutralEvent,
    WORK_ITEM_STATUS_ABANDONED, WORK_ITEM_STATUS_COMPLETED, WORK_ITEM_STATUS_IN_PROGRESS,
    WORK_ITEM_STATUS_NOT_STARTED, WorkItemAction, WorkItemService, WorkItemUpdate,
    participates_in_automatic_order,
};

const REQUEST_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

fn setup(label: &str) -> (TestDir, Database) {
    let dir = TestDir::new(label);
    let database = Database::initialize(&dir.release_paths()).expect("初始化数据库");
    (dir, database)
}

fn reopen(dir: &TestDir) -> Database {
    Database::initialize(&dir.release_paths()).expect("重新打开数据库")
}

fn history_count(database: &Database, work_item_id: &str) -> i64 {
    database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM work_item_history WHERE work_item_id = ?1",
            params![work_item_id],
            |row| row.get(0),
        )
        .expect("历史条数")
}

fn set_status(database: &Database, work_item_id: &str, status: &str) {
    let changed = database
        .connection()
        .execute(
            "UPDATE work_items SET lifecycle_status = ?2 WHERE id = ?1",
            params![work_item_id, status],
        )
        .expect("测试夹具写入状态");
    assert_eq!(changed, 1);
}

fn blank_update(title: &str) -> WorkItemUpdate {
    WorkItemUpdate {
        title: title.to_string(),
        project_id: None,
        importance: None,
        urgency: None,
        due_date: None,
        description: None,
        work_link: None,
    }
}

#[test]
fn explicit_complete_and_abandon_record_old_and_new_status() {
    let (_dir, mut database) = setup("lifecycle-explicit");
    let kept = WorkItemService::create(&mut database, "保持不动的虚构工作", None).expect("另一项");
    let item = WorkItemService::create(&mut database, "准备完成的虚构工作", None).expect("创建");

    let completed = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Complete)
        .expect("完成");
    assert_eq!(completed.lifecycle_status, "completed");
    assert_eq!(completed.title, item.title);
    assert_eq!(completed.created_at, item.created_at);
    assert_ne!(completed.updated_at, item.updated_at);
    assert!(!participates_in_automatic_order(
        &completed.lifecycle_status
    ));

    let history = WorkItemService::list_history(&database, &item.id).expect("完成历史");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].event_type, "completed");
    assert_eq!(history[0].old_status, "pending");
    assert_eq!(history[0].new_status, "completed");
    assert_eq!(history[0].occurred_at, completed.updated_at);
    assert_eq!(history[0].work_item_id, item.id);

    let untouched = WorkItemService::get(&database, &kept.id).expect("另一项仍在");
    assert_eq!(untouched.lifecycle_status, "pending");
    assert_eq!(history_count(&database, &kept.id), 0);

    let rejected = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon)
        .expect_err("已完成不能再放弃");
    assert_eq!(rejected.code(), "work-item-status-transition-invalid");
    assert_eq!(history_count(&database, &item.id), 1);

    let open = WorkItemService::create(&mut database, "准备放弃的虚构工作", None).expect("创建");
    set_status(&database, &open.id, WORK_ITEM_STATUS_IN_PROGRESS);
    let abandoned = WorkItemService::transition(&mut database, &open.id, WorkItemAction::Abandon)
        .expect("放弃");
    assert_eq!(abandoned.lifecycle_status, "abandoned");
    let abandon_history = WorkItemService::list_history(&database, &open.id).expect("放弃历史");
    assert_eq!(abandon_history.len(), 1);
    assert_eq!(abandon_history[0].event_type, "abandoned");
    assert_eq!(abandon_history[0].old_status, "in_progress");
    assert_eq!(abandon_history[0].new_status, "abandoned");

    set_status(&database, &kept.id, WORK_ITEM_STATUS_NOT_STARTED);
    let from_not_started =
        WorkItemService::transition(&mut database, &kept.id, WorkItemAction::Complete)
            .expect("从未开始完成");
    assert_eq!(from_not_started.lifecycle_status, "completed");
    let started_history = WorkItemService::list_history(&database, &kept.id).expect("历史");
    assert_eq!(started_history[0].old_status, "not_started");
    assert_eq!(started_history[0].new_status, "completed");
}

#[test]
fn edit_skip_and_not_done_keep_the_saved_status() {
    let (_dir, mut database) = setup("lifecycle-neutral");
    let item = WorkItemService::create(&mut database, "仍在进行的虚构工作", None).expect("创建");
    set_status(&database, &item.id, WORK_ITEM_STATUS_IN_PROGRESS);
    let before = WorkItemService::get(&database, &item.id).expect("读取");

    let edited = WorkItemService::update(
        &mut database,
        &item.id,
        &WorkItemUpdate {
            title: "改过标题的虚构工作".to_string(),
            description: Some("只改描述".to_string()),
            ..blank_update("改过标题的虚构工作")
        },
    )
    .expect("编辑");
    assert_eq!(edited.lifecycle_status, "in_progress");
    assert_eq!(edited.title, "改过标题的虚构工作");
    assert_eq!(history_count(&database, &item.id), 0);

    let skipped = WorkItemService::record_status_neutral_event(
        &database,
        &item.id,
        StatusNeutralEvent::Skipped,
    )
    .expect("跳过");
    assert_eq!(skipped.lifecycle_status, "in_progress");
    assert_eq!(skipped.updated_at, edited.updated_at);

    let not_done = WorkItemService::record_status_neutral_event(
        &database,
        &item.id,
        StatusNeutralEvent::NotExecuted,
    )
    .expect("没做");
    assert_eq!(not_done.lifecycle_status, before.lifecycle_status);
    assert_eq!(history_count(&database, &item.id), 0);

    for raw in ["skip", "not_executed", "not_done", ""] {
        let error = WorkItemAction::parse(raw).expect_err("不是状态动作");
        assert_eq!(error.code(), "work-item-status-transition-invalid");
    }
    assert_eq!(
        WorkItemService::get(&database, &item.id)
            .expect("动作被拒绝后")
            .lifecycle_status,
        "in_progress"
    );
}

#[test]
fn restore_returns_to_pending_and_keeps_the_abandon_record() {
    let (_dir, mut database) = setup("lifecycle-restore");
    let item = WorkItemService::create(&mut database, "可恢复的虚构工作", None).expect("创建");
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon).expect("放弃");
    let restored = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Restore)
        .expect("恢复");

    assert_eq!(restored.lifecycle_status, "pending");
    assert!(!participates_in_automatic_order(&restored.lifecycle_status));
    assert!(participates_in_automatic_order("not_started"));
    assert!(participates_in_automatic_order("in_progress"));
    assert!(!participates_in_automatic_order("completed"));
    assert!(!participates_in_automatic_order("abandoned"));

    let pending = WorkItemService::list_pending(&database).expect("待安排");
    assert!(pending.iter().any(|row| row.id == item.id));

    let history = WorkItemService::list_history(&database, &item.id).expect("历史");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].event_type, "abandoned");
    assert_eq!(history[0].old_status, "pending");
    assert_eq!(history[0].new_status, "abandoned");
    assert_eq!(history[1].event_type, "restored");
    assert_eq!(history[1].old_status, "abandoned");
    assert_eq!(history[1].new_status, "pending");
    assert_ne!(history[0].id, history[1].id);

    let again = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Restore)
        .expect_err("待安排不能恢复");
    assert_eq!(again.code(), "work-item-status-transition-invalid");
    assert_eq!(history_count(&database, &item.id), 2);
}

#[test]
fn history_reads_back_in_persisted_write_order_when_time_and_uuid_order_conflict() {
    let (dir, mut database) = setup("lifecycle-history-order");
    let item = WorkItemService::create(&mut database, "同一毫秒虚构工作", None).expect("创建");
    let same_time = "2026-12-02T00:00:00.000Z";
    // 放弃先写入，但它的 UUID 排序在恢复之后；只按 occurred_at + id 排序会读成相反顺序。
    let abandoned_id = "ffffffff-ffff-4fff-8fff-ffffffffffff";
    let restored_id = "00000000-0000-4000-8000-000000000000";
    for (id, event_type, old_status, new_status) in [
        (abandoned_id, "abandoned", "pending", "abandoned"),
        (restored_id, "restored", "abandoned", "pending"),
    ] {
        database
            .connection()
            .execute(
                "INSERT INTO work_item_history \
                     (id, work_item_id, event_type, old_status, new_status, occurred_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, item.id, event_type, old_status, new_status, same_time],
            )
            .expect("写入同毫秒历史");
    }

    let first_read = WorkItemService::list_history(&database, &item.id).expect("首次读回");
    assert_eq!(
        first_read
            .iter()
            .map(|row| row.event_type.as_str())
            .collect::<Vec<_>>(),
        vec!["abandoned", "restored"],
        "首次读回必须按实际写入顺序，而不是 UUID 顺序"
    );
    assert!(first_read.iter().all(|row| row.occurred_at == same_time));
    drop(database);

    let reopened = reopen(&dir);
    let after_restart = WorkItemService::list_history(&reopened, &item.id).expect("重启后读回");
    assert_eq!(
        after_restart
            .iter()
            .map(|row| row.event_type.as_str())
            .collect::<Vec<_>>(),
        vec!["abandoned", "restored"],
        "重启后仍必须按持久化的写入顺序读回"
    );
    assert!(after_restart.iter().all(|row| row.occurred_at == same_time));
}

#[test]
fn failed_history_insert_keeps_the_old_status_after_restart() {
    let (dir, mut database) = setup("lifecycle-rollback");
    let item = WorkItemService::create(&mut database, "失败时保留的虚构工作", None).expect("创建");
    let before = WorkItemService::get(&database, &item.id).expect("原记录");

    database
        .connection()
        .execute_batch(
            "CREATE TRIGGER fail_work_item_history_insert \
             BEFORE INSERT ON work_item_history \
             BEGIN \
                 SELECT RAISE(ABORT, 'injected history failure'); \
             END;",
        )
        .expect("注入历史写入失败");

    let error = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Complete)
        .expect_err("历史写入失败必须回滚");
    assert_eq!(error.code(), "database-sqlite-error");
    let rolled_back = WorkItemService::get(&database, &item.id).expect("回滚后");
    assert_eq!(rolled_back.lifecycle_status, "pending");
    assert_eq!(rolled_back.updated_at, before.updated_at);
    assert_eq!(history_count(&database, &item.id), 0);

    database
        .connection()
        .execute_batch("DROP TRIGGER fail_work_item_history_insert;")
        .expect("移除触发器");
    drop(database);

    let mut database = reopen(&dir);
    let after_restart = WorkItemService::get(&database, &item.id).expect("重启后");
    assert_eq!(after_restart.lifecycle_status, "pending");
    assert_eq!(after_restart.updated_at, before.updated_at);
    assert!(
        WorkItemService::list_history(&database, &item.id)
            .expect("重启后历史")
            .is_empty()
    );

    let completed = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Complete)
        .expect("再次完成");
    drop(database);
    let database = reopen(&dir);
    let stored = WorkItemService::get(&database, &item.id).expect("成功后重启");
    assert_eq!(stored.lifecycle_status, "completed");
    assert_eq!(stored.updated_at, completed.updated_at);
    let history = WorkItemService::list_history(&database, &item.id).expect("成功历史");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].old_status, "pending");
    assert_eq!(history[0].new_status, "completed");
    assert_eq!(history[0].event_type, "completed");
    assert_eq!(history[0].occurred_at, stored.updated_at);
}

#[test]
fn batch_retry_returns_original_ids_after_a_copy_changes_status() {
    let (_dir, mut database) = setup("lifecycle-batch-retry");
    let project_a = ProjectService::create(&mut database, "虚构项目甲").expect("项目甲");
    let project_b = ProjectService::create(&mut database, "虚构项目乙").expect("项目乙");
    let created = WorkItemService::create_copies(
        &mut database,
        REQUEST_ID,
        "批量虚构工作",
        &[project_a.id.clone(), project_b.id.clone()],
    )
    .expect("首次批量创建");
    let first_id = created.work_items[0].id.clone();
    let second_id = created.work_items[1].id.clone();

    WorkItemService::transition(&mut database, &first_id, WorkItemAction::Abandon)
        .expect("放弃其中一个");
    let retried = WorkItemService::create_copies(
        &mut database,
        REQUEST_ID,
        "批量虚构工作",
        &[project_a.id, project_b.id],
    )
    .expect("原请求重试");

    assert_eq!(retried.group_id, REQUEST_ID);
    assert_eq!(retried.work_items.len(), 2);
    assert_eq!(retried.work_items[0].id, first_id);
    assert_eq!(retried.work_items[0].lifecycle_status, "abandoned");
    assert_eq!(retried.work_items[1].id, second_id);
    assert_eq!(retried.work_items[1].lifecycle_status, "pending");
    let total: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_items", [], |row| row.get(0))
        .expect("副本数量");
    assert_eq!(total, 2);
    assert_eq!(history_count(&database, &first_id), 1);
    assert_eq!(history_count(&database, &second_id), 0);
}

#[test]
fn lists_one_lifecycle_status_at_a_time_and_rejects_unknown_status() {
    let (_dir, mut database) = setup("lifecycle-list-status");
    let pending = WorkItemService::create(&mut database, "虚构待安排事项", None).expect("待安排");
    let not_started =
        WorkItemService::create(&mut database, "虚构未开始事项", None).expect("未开始");
    let in_progress =
        WorkItemService::create(&mut database, "虚构进行中事项", None).expect("进行中");
    let completed = WorkItemService::create(&mut database, "虚构已完成事项", None).expect("已完成");
    let abandoned = WorkItemService::create(&mut database, "虚构已放弃事项", None).expect("已放弃");
    set_status(&database, &not_started.id, WORK_ITEM_STATUS_NOT_STARTED);
    set_status(&database, &in_progress.id, WORK_ITEM_STATUS_IN_PROGRESS);
    set_status(&database, &completed.id, WORK_ITEM_STATUS_COMPLETED);
    set_status(&database, &abandoned.id, WORK_ITEM_STATUS_ABANDONED);

    for (status, expected_id) in [
        ("pending", &pending.id),
        ("not_started", &not_started.id),
        ("in_progress", &in_progress.id),
        ("completed", &completed.id),
        ("abandoned", &abandoned.id),
    ] {
        let rows = WorkItemService::list_by_status(&database, status).expect("按状态查询");
        assert_eq!(rows.len(), 1, "status={status}");
        assert_eq!(rows[0].id, *expected_id, "status={status}");
        assert_eq!(rows[0].lifecycle_status, status, "status={status}");
    }

    let pending_only = WorkItemService::list_pending(&database).expect("待安排");
    assert_eq!(pending_only.len(), 1);
    assert_eq!(pending_only[0].id, pending.id);

    for invalid in ["skip", "", "PENDING", "deleted"] {
        let error = WorkItemService::list_by_status(&database, invalid).expect_err("非法状态");
        assert_eq!(error.code(), "work-item-status-invalid", "status={invalid}");
    }
}

#[test]
fn deleting_a_work_item_removes_its_history_only() {
    let (_dir, mut database) = setup("lifecycle-cascade");
    let kept = WorkItemService::create(&mut database, "保留历史的虚构工作", None).expect("保留");
    let removed = WorkItemService::create(&mut database, "删除夹具的虚构工作", None).expect("删除");
    WorkItemService::transition(&mut database, &kept.id, WorkItemAction::Abandon)
        .expect("放弃保留项");
    WorkItemService::transition(&mut database, &removed.id, WorkItemAction::Abandon)
        .expect("放弃删除项");

    database
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", params![removed.id])
        .expect("夹具删除");
    assert_eq!(history_count(&database, &removed.id), 0);
    assert_eq!(history_count(&database, &kept.id), 1);
    database.check_foreign_keys().expect("外键检查");
}

#[test]
fn schema_six_rows_upgrade_without_invented_history() {
    let dir = TestDir::new("lifecycle-schema-six");
    let paths = dir.release_paths();
    let work_item_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let project_id = "11111111-1111-4111-8111-111111111111";
    let group_id = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    {
        let mut connection =
            rusqlite::Connection::open(paths.database_file()).expect("打开 schema 6");
        apply_migrations(&mut connection, paths.database_file(), &MIGRATIONS[..6], 6)
            .expect("应用到 schema 6");
        assert_eq!(
            read_schema_version(&connection, paths.database_file()).expect("版本"),
            6
        );
        connection
            .execute(
                "INSERT INTO projects (id, name, is_archived, created_at, updated_at) \
                 VALUES (?1, '虚构升级项目', 0, '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:00.000Z')",
                params![project_id],
            )
            .expect("项目");
        connection
            .execute(
                "INSERT INTO work_items (\
                     id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                     description, work_link, created_at, updated_at\
                 ) VALUES (?1, ?2, '升级前虚构工作', 'abandoned', 3, 1, '2026-12-31', \
                    '升级前描述', 'https://example.test/work', \
                    '2026-12-01T01:00:00.000Z', '2026-12-01T02:00:00.000Z')",
                params![work_item_id, project_id],
            )
            .expect("工作事项");
        connection
            .execute(
                "INSERT INTO work_item_creation_groups (id, source_title, created_at) \
                 VALUES (?1, '升级前虚构工作', '2026-12-01T01:00:00.000Z')",
                params![group_id],
            )
            .expect("创建组");
        connection
            .execute(
                "INSERT INTO work_item_creation_group_members \
                     (group_id, work_item_id, source_project_id) \
                 VALUES (?1, ?2, ?3)",
                params![group_id, work_item_id, project_id],
            )
            .expect("成员");
    }

    let database = Database::initialize(&paths).expect("升级到最新 schema");
    assert_eq!(LATEST_SCHEMA_VERSION, 15);
    assert_eq!(
        database.schema_version().expect("升级后版本"),
        LATEST_SCHEMA_VERSION
    );
    let row: (String, String, Option<i64>, Option<String>, String, String) = database
        .connection()
        .query_row(
            "SELECT lifecycle_status, title, importance, work_link, created_at, updated_at \
             FROM work_items WHERE id = ?1",
            params![work_item_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .expect("原事项");
    assert_eq!(
        row,
        (
            "abandoned".to_string(),
            "升级前虚构工作".to_string(),
            Some(3),
            Some("https://example.test/work".to_string()),
            "2026-12-01T01:00:00.000Z".to_string(),
            "2026-12-01T02:00:00.000Z".to_string(),
        )
    );
    let source_project: String = database
        .connection()
        .query_row(
            "SELECT source_project_id FROM work_item_creation_group_members WHERE work_item_id = ?1",
            params![work_item_id],
            |row| row.get(0),
        )
        .expect("原创建项目");
    assert_eq!(source_project, project_id);
    assert_eq!(history_count(&database, work_item_id), 0);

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
    assert_eq!(
        names,
        vec![
            "0001_initial_foundation".to_string(),
            "0002_projects".to_string(),
            "0003_work_items".to_string(),
            "0004_work_item_creation_groups".to_string(),
            "0005_work_item_work_link".to_string(),
            "0006_creation_group_source_project".to_string(),
            "0007_work_item_status_history".to_string(),
            "0008_subtasks".to_string(),
            "0009_daily_work_management".to_string(),
            "0010_work_item_history_daily_events".to_string(),
            "0011_daily_plan_restore_watermark".to_string(),
            "0012_daily_review_and_calendar".to_string(),
            "0013_daily_report_snapshots".to_string(),
            "0014_attachments".to_string(),
            "0015_focus_events_independent_retention".to_string(),
        ]
    );
    let rejected = database.connection().execute(
        "INSERT INTO work_item_history \
             (id, work_item_id, event_type, old_status, new_status, occurred_at) \
         VALUES ('bad', ?1, 'skip', 'pending', 'pending', '2026-12-02T00:00:00.000Z')",
        params![work_item_id],
    );
    assert!(rejected.is_err(), "非法事件类型必须被 CHECK 拒绝");
    assert_eq!(history_count(&database, work_item_id), 0);
    database.check_foreign_keys().expect("升级后外键");
    let health = database.health_report().expect("健康检查");
    assert_eq!(health.integrity_check, "ok");
    assert_eq!(health.schema_version, LATEST_SCHEMA_VERSION);
}
