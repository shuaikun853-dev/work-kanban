//! M1-01 工作事项查看与编辑（真实 SQLite + Rust Core）。
//!
//! 覆盖：单条创建和多项目副本都能读出完整字段；保存只改当前事项；
//! 生命周期、创建时间、创建组和其他项目副本保持不变；重启后读回新值；
//! 非法输入不改原记录。

mod support;

use rusqlite::params;
use support::TestDir;
use workmanager_core::{
    Database, ProjectService, WORK_ITEM_STATUS_PENDING, WorkItemService, WorkItemUpdate,
};

const REQUEST_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const IN_PROGRESS_ID: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

fn setup(label: &str) -> (TestDir, Database) {
    let dir = TestDir::new(label);
    let database = Database::initialize(&dir.release_paths()).expect("初始化数据库");
    (dir, database)
}

fn reopen(dir: &TestDir) -> Database {
    Database::initialize(&dir.release_paths()).expect("重新打开数据库")
}

fn count_work_items(database: &Database) -> i64 {
    database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_items", [], |row| row.get(0))
        .expect("工作事项数量")
}

fn stored_row(
    database: &Database,
    id: &str,
) -> (
    Option<String>,
    String,
    String,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
) {
    database
        .connection()
        .query_row(
            "SELECT project_id, title, lifecycle_status, importance, urgency, due_date, \
                    description, work_link, created_at, updated_at \
             FROM work_items WHERE id = ?1",
            params![id],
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
                ))
            },
        )
        .expect("读取工作事项")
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
fn reads_single_item_and_each_project_copy() {
    let (_dir, mut database) = setup("work-item-edit-read");
    let project_a = ProjectService::create(&mut database, "虚构项目甲").expect("项目甲");
    let project_b = ProjectService::create(&mut database, "虚构项目乙").expect("项目乙");
    let single =
        WorkItemService::create(&mut database, "单条工作", Some(&project_a.id)).expect("单条创建");
    let copies = WorkItemService::create_copies(
        &mut database,
        REQUEST_ID,
        "多项目工作",
        &[project_a.id.clone(), project_b.id.clone()],
    )
    .expect("多项目创建");

    let loaded_single = WorkItemService::get(&database, &single.id).expect("读取单条工作");
    assert_eq!(loaded_single, single);
    assert_eq!(loaded_single.lifecycle_status, WORK_ITEM_STATUS_PENDING);
    assert_eq!(loaded_single.importance, None);
    assert_eq!(loaded_single.urgency, None);
    assert_eq!(loaded_single.due_date, None);
    assert_eq!(loaded_single.description, None);
    assert_eq!(loaded_single.work_link, None);

    assert_eq!(copies.work_items.len(), 2);
    for created in &copies.work_items {
        let loaded = WorkItemService::get(&database, &created.id).expect("读取项目副本");
        assert_eq!(loaded, *created);
        assert_eq!(loaded.lifecycle_status, "pending");
        assert_eq!(loaded.work_link, None);
    }

    let missing = WorkItemService::get(&database, "missing-work-item").expect_err("不存在的工作");
    assert_eq!(missing.code(), "work-item-not-found");
    assert!(!missing.to_string().contains("missing-work-item"));
}

#[test]
fn saves_one_item_and_reads_the_new_values_after_restart() {
    let (dir, mut database) = setup("work-item-edit-save");
    let project_a = ProjectService::create(&mut database, "虚构项目甲").expect("项目甲");
    let project_b = ProjectService::create(&mut database, "虚构项目乙").expect("项目乙");
    let project_c = ProjectService::create(&mut database, "虚构项目丙").expect("项目丙");
    let historical =
        WorkItemService::create(&mut database, "历史关联工作", Some(&project_a.id)).expect("创建");
    ProjectService::archive(&mut database, &project_a.id).expect("归档项目甲");

    database
        .connection()
        .execute(
            "INSERT INTO work_items \
                 (id, project_id, title, lifecycle_status, importance, urgency, due_date, \
                  description, work_link, created_at, updated_at) \
             VALUES (?1, ?2, '进行中的工作', 'in_progress', 1, 1, NULL, NULL, NULL, ?3, ?3)",
            params![IN_PROGRESS_ID, project_b.id, "2026-11-20T01:02:03.000Z"],
        )
        .expect("写入进行中工作");

    let copies = WorkItemService::create_copies(
        &mut database,
        REQUEST_ID,
        "多项目工作",
        &[project_b.id.clone(), project_c.id.clone()],
    )
    .expect("多项目创建");
    let edited_copy = copies.work_items[0].clone();
    let untouched_copy = copies.work_items[1].clone();

    let saved = WorkItemService::update(
        &mut database,
        &historical.id,
        &WorkItemUpdate {
            title: "  修改后的历史工作  ".to_string(),
            project_id: Some(project_a.id.clone()),
            importance: Some(2),
            urgency: Some(5),
            due_date: Some(" 2026-12-31 ".to_string()),
            description: Some("  虚构进度说明  ".to_string()),
            work_link: Some("  https://example.com/work  ".to_string()),
        },
    )
    .expect("保留已归档项目并保存字段");
    assert_eq!(saved.title, "修改后的历史工作");
    assert_eq!(saved.project_id.as_deref(), Some(project_a.id.as_str()));
    assert_eq!(saved.lifecycle_status, "pending");
    assert_eq!(saved.created_at, historical.created_at);
    assert_ne!(saved.updated_at, historical.updated_at);
    assert_eq!(saved.importance, Some(2));
    assert_eq!(saved.urgency, Some(5));
    assert_eq!(saved.due_date.as_deref(), Some("2026-12-31"));
    assert_eq!(saved.description.as_deref(), Some("虚构进度说明"));
    assert_eq!(saved.work_link.as_deref(), Some("https://example.com/work"));

    let pending = WorkItemService::list_pending(&database).expect("待安排列表");
    assert!(
        pending
            .iter()
            .any(|item| item.id == saved.id && item.title == "修改后的历史工作")
    );
    assert!(
        pending.iter().all(|item| item.id != IN_PROGRESS_ID),
        "进行中工作不应进入待安排列表"
    );

    let saved_copy = WorkItemService::update(
        &mut database,
        &edited_copy.id,
        &WorkItemUpdate {
            title: "只改这一份副本".to_string(),
            project_id: Some(project_c.id.clone()),
            importance: Some(4),
            urgency: None,
            due_date: None,
            description: Some("副本说明".to_string()),
            work_link: None,
        },
    )
    .expect("编辑其中一个副本");
    assert_eq!(
        saved_copy.project_id.as_deref(),
        Some(project_c.id.as_str())
    );
    assert_eq!(saved_copy.lifecycle_status, "pending");
    assert_eq!(
        WorkItemService::get(&database, &untouched_copy.id).expect("另一份副本"),
        untouched_copy
    );

    let progressed = WorkItemService::update(
        &mut database,
        IN_PROGRESS_ID,
        &WorkItemUpdate {
            title: "仍在进行".to_string(),
            project_id: Some(project_b.id.clone()),
            importance: Some(1),
            urgency: Some(1),
            due_date: None,
            description: None,
            work_link: None,
        },
    )
    .expect("编辑进行中工作");
    assert_eq!(progressed.lifecycle_status, "in_progress");
    assert_eq!(progressed.created_at, "2026-11-20T01:02:03.000Z");

    let source_title: String = database
        .connection()
        .query_row(
            "SELECT source_title FROM work_item_creation_groups WHERE id = ?1",
            params![REQUEST_ID],
            |row| row.get(0),
        )
        .expect("创建组来源标题");
    assert_eq!(source_title, "多项目工作");
    let member_count: i64 = database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM work_item_creation_group_members WHERE group_id = ?1",
            params![REQUEST_ID],
            |row| row.get(0),
        )
        .expect("创建组成员数量");
    assert_eq!(member_count, 2);

    drop(database);
    let mut database = reopen(&dir);
    assert_eq!(
        WorkItemService::get(&database, &historical.id).expect("重启后读取"),
        saved
    );

    let cleared = WorkItemService::update(
        &mut database,
        &historical.id,
        &WorkItemUpdate {
            title: "清空可选字段".to_string(),
            project_id: None,
            importance: None,
            urgency: None,
            due_date: Some("   ".to_string()),
            description: Some(" \n ".to_string()),
            work_link: Some(String::new()),
        },
    )
    .expect("清空可空字段");
    assert_eq!(cleared.title, "清空可选字段");
    assert_eq!(cleared.project_id, None);
    assert_eq!(cleared.importance, None);
    assert_eq!(cleared.urgency, None);
    assert_eq!(cleared.due_date, None);
    assert_eq!(cleared.description, None);
    assert_eq!(cleared.work_link, None);
    assert_eq!(cleared.lifecycle_status, "pending");
    assert_eq!(cleared.created_at, historical.created_at);

    drop(database);
    let database = reopen(&dir);
    assert_eq!(
        WorkItemService::get(&database, &historical.id).expect("再次重启"),
        cleared
    );
    assert_eq!(
        WorkItemService::get(&database, &untouched_copy.id)
            .expect("重启后另一份副本")
            .title,
        untouched_copy.title
    );
    assert_eq!(
        WorkItemService::get(&database, IN_PROGRESS_ID)
            .expect("重启后进行中工作")
            .lifecycle_status,
        "in_progress"
    );
}

#[test]
fn rejected_update_leaves_the_stored_row_unchanged() {
    let (_dir, mut database) = setup("work-item-edit-reject");
    let project = ProjectService::create(&mut database, "虚构可选项目").expect("项目");
    let archived = ProjectService::create(&mut database, "虚构归档项目").expect("归档项目");
    ProjectService::archive(&mut database, &archived.id).expect("归档");
    let created =
        WorkItemService::create(&mut database, "待编辑工作", Some(&project.id)).expect("创建");
    let before = stored_row(&database, &created.id);
    let before_count = count_work_items(&database);

    let mut rejected: Vec<WorkItemUpdate> = vec![
        blank_update("   "),
        blank_update(""),
        WorkItemUpdate {
            importance: Some(0),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            importance: Some(6),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            urgency: Some(9),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            due_date: Some("2026-02-31".to_string()),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            due_date: Some("2026-02-29".to_string()),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            due_date: Some("2026/12/31".to_string()),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            project_id: Some("missing-project".to_string()),
            ..blank_update("待编辑工作")
        },
        WorkItemUpdate {
            project_id: Some(archived.id.clone()),
            ..blank_update("待编辑工作")
        },
    ];
    rejected[2].project_id = Some(project.id.clone());
    rejected[3].project_id = Some(project.id.clone());
    rejected[4].project_id = Some(project.id.clone());

    for input in &rejected {
        let error = WorkItemService::update(&mut database, &created.id, input)
            .expect_err("非法编辑必须失败");
        assert!(
            !error.to_string().contains("待编辑工作"),
            "错误消息不得回显标题：{error}"
        );
        assert_eq!(stored_row(&database, &created.id), before);
        assert_eq!(count_work_items(&database), before_count);
    }

    let missing = WorkItemService::update(
        &mut database,
        "missing-work-item",
        &blank_update("不会写入"),
    )
    .expect_err("不存在的工作不能被创建出来");
    assert_eq!(missing.code(), "work-item-not-found");
    assert_eq!(count_work_items(&database), before_count);
    assert_eq!(stored_row(&database, &created.id), before);
}
