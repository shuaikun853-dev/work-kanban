//! M1-03 轻量子任务（真实 SQLite）。
//!
//! 覆盖：新增子任务按追加顺序读回；空标题和不存在的主事项被拒绝；
//! 勾选/取消勾选只改子任务，不改父事项状态、不写状态历史；删除只影响目标子任务；
//! 多项目独立副本的子任务互不可见；关闭后重新打开仍能读回勾选状态。

mod support;

use support::TestDir;
use workmanager_core::{Database, WorkItemService};

fn setup(label: &str) -> (TestDir, Database) {
    let dir = TestDir::new(label);
    let database = Database::initialize(&dir.release_paths()).expect("初始化数据库");
    (dir, database)
}

fn reopen(dir: &TestDir) -> Database {
    Database::initialize(&dir.release_paths()).expect("重新打开数据库")
}

#[test]
fn creates_ordered_subtasks_and_rejects_blank_or_missing_parent() {
    let (_dir, mut database) = setup("subtasks-create");
    let item =
        WorkItemService::create(&mut database, "虚构子任务主事项", None).expect("创建主事项");
    let other = WorkItemService::create(&mut database, "虚构另一项工作", None).expect("创建另一项");

    assert!(
        WorkItemService::list_subtasks(&database, &item.id)
            .expect("空清单")
            .is_empty()
    );

    let first = WorkItemService::create_subtask(&mut database, &item.id, "  核对虚构清单第一项  ")
        .expect("新增第一条子任务");
    assert_eq!(first.title, "核对虚构清单第一项");
    assert_eq!(first.work_item_id, item.id);
    assert!(!first.is_completed);
    assert!(!first.id.is_empty());

    let second = WorkItemService::create_subtask(&mut database, &item.id, "整理虚构清单第二项")
        .expect("新增第二条子任务");
    let duplicate_title =
        WorkItemService::create_subtask(&mut database, &item.id, "核对虚构清单第一项")
            .expect("相同标题允许新增");
    assert_ne!(duplicate_title.id, first.id);

    let listed = WorkItemService::list_subtasks(&database, &item.id).expect("读取清单");
    assert_eq!(
        listed.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        vec![
            first.id.as_str(),
            second.id.as_str(),
            duplicate_title.id.as_str()
        ],
        "子任务必须按新增顺序读回"
    );
    assert!(
        WorkItemService::list_subtasks(&database, &other.id)
            .expect("另一项清单")
            .is_empty(),
        "子任务不得出现在其他工作事项下"
    );

    for blank in ["", "   ", "\t", "\u{3000}"] {
        let error = WorkItemService::create_subtask(&mut database, &item.id, blank)
            .expect_err("空白子任务标题必须拒绝");
        assert_eq!(error.code(), "subtask-title-empty");
    }

    let missing_parent = WorkItemService::create_subtask(
        &mut database,
        "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a099",
        "不应写入的子任务",
    )
    .expect_err("不存在的主事项必须拒绝");
    assert_eq!(missing_parent.code(), "work-item-not-found");
    assert_eq!(
        WorkItemService::list_subtasks(&database, &item.id)
            .expect("失败后清单")
            .len(),
        3,
        "被拒绝的请求不得写入子任务"
    );

    let missing_list =
        WorkItemService::list_subtasks(&database, "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a099")
            .expect_err("不存在的主事项不能返回空清单冒充成功");
    assert_eq!(missing_list.code(), "work-item-not-found");
}

#[test]
fn completing_every_subtask_keeps_parent_status_and_history_untouched() {
    let (_dir, mut database) = setup("subtasks-completion");
    let item = WorkItemService::create(&mut database, "虚构勾选主事项", None).expect("创建主事项");
    let before = WorkItemService::get(&database, &item.id).expect("勾选前主事项");

    let first = WorkItemService::create_subtask(&mut database, &item.id, "第一条虚构子任务")
        .expect("第一条");
    let second = WorkItemService::create_subtask(&mut database, &item.id, "第二条虚构子任务")
        .expect("第二条");

    let checked = WorkItemService::set_subtask_completed(&mut database, &item.id, &first.id, true)
        .expect("勾选第一条");
    assert!(checked.is_completed);
    assert_eq!(checked.title, first.title);

    WorkItemService::set_subtask_completed(&mut database, &item.id, &second.id, true)
        .expect("勾选第二条");
    let listed = WorkItemService::list_subtasks(&database, &item.id).expect("全部勾选后清单");
    assert!(
        listed.iter().all(|row| row.is_completed),
        "两条子任务都必须显示为已完成"
    );
    assert_eq!(listed.len(), 2);

    // 子任务全部完成不等于父工作完成：状态、更新时间和状态历史都不得变化。
    let after = WorkItemService::get(&database, &item.id).expect("勾选后主事项");
    assert_eq!(after, before, "勾选子任务不得修改父工作事项的任何字段");
    assert!(
        WorkItemService::list_history(&database, &item.id)
            .expect("状态历史")
            .is_empty(),
        "勾选子任务不得写状态历史"
    );

    let unchecked =
        WorkItemService::set_subtask_completed(&mut database, &item.id, &first.id, false)
            .expect("取消勾选第一条");
    assert!(!unchecked.is_completed);
    let listed = WorkItemService::list_subtasks(&database, &item.id).expect("取消后清单");
    assert_eq!(
        listed
            .iter()
            .filter(|row| row.is_completed)
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        vec![second.id.as_str()],
        "完成情况必须与数据库一致"
    );
    assert_eq!(
        WorkItemService::get(&database, &item.id).expect("取消后主事项"),
        before
    );
}

#[test]
fn subtasks_of_one_batch_copy_do_not_touch_the_other_copy() {
    let (_dir, mut database) = setup("subtasks-copies");
    let project_a = workmanager_core::ProjectService::create(&mut database, "虚构子任务项目甲")
        .expect("项目甲");
    let project_b = workmanager_core::ProjectService::create(&mut database, "虚构子任务项目乙")
        .expect("项目乙");
    let copies = WorkItemService::create_copies(
        &mut database,
        "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a0c1",
        "虚构批量副本子任务",
        &[project_a.id.clone(), project_b.id.clone()],
    )
    .expect("批量创建两条副本");
    assert_eq!(copies.work_items.len(), 2);
    let left = &copies.work_items[0];
    let right = &copies.work_items[1];

    let only_left = WorkItemService::create_subtask(&mut database, &left.id, "只属于左侧副本")
        .expect("左侧子任务");
    WorkItemService::set_subtask_completed(&mut database, &left.id, &only_left.id, true)
        .expect("勾选左侧子任务");

    assert_eq!(
        WorkItemService::list_subtasks(&database, &left.id)
            .expect("左侧清单")
            .len(),
        1
    );
    assert!(
        WorkItemService::list_subtasks(&database, &right.id)
            .expect("右侧清单")
            .is_empty(),
        "另一条多项目副本不得共享子任务"
    );
    assert_eq!(
        WorkItemService::get(&database, &right.id).expect("右侧事项"),
        *right,
        "操作左侧子任务不得修改右侧副本"
    );
    assert_eq!(
        WorkItemService::get(&database, &left.id)
            .expect("左侧事项")
            .lifecycle_status,
        "pending",
        "子任务完成不得改变副本状态"
    );
}

#[test]
fn rejects_mutations_when_parent_id_does_not_match_and_keeps_both_copies() {
    let (_dir, mut database) = setup("subtasks-ownership");
    let project_a =
        workmanager_core::ProjectService::create(&mut database, "虚构归属项目甲").expect("项目甲");
    let project_b =
        workmanager_core::ProjectService::create(&mut database, "虚构归属项目乙").expect("项目乙");
    let copies = WorkItemService::create_copies(
        &mut database,
        "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a0c2",
        "虚构归属批量副本",
        &[project_a.id.clone(), project_b.id.clone()],
    )
    .expect("批量创建两条副本");
    let left = &copies.work_items[0];
    let right = &copies.work_items[1];
    let subtask = WorkItemService::create_subtask(&mut database, &right.id, "只属于乙副本的子任务")
        .expect("乙副本子任务");
    let left_before = WorkItemService::list_subtasks(&database, &left.id).expect("甲清单");
    let right_before = WorkItemService::list_subtasks(&database, &right.id).expect("乙清单");

    // 父事项 ID 来自甲副本，子任务 ID 来自乙副本：勾选和删除都必须拒绝。
    let wrong_toggle =
        WorkItemService::set_subtask_completed(&mut database, &left.id, &subtask.id, true)
            .expect_err("父事项不匹配时勾选必须失败");
    assert_eq!(wrong_toggle.code(), "subtask-not-found");
    let wrong_delete = WorkItemService::delete_subtask(&mut database, &left.id, &subtask.id)
        .expect_err("父事项不匹配时删除必须失败");
    assert_eq!(wrong_delete.code(), "subtask-not-found");

    assert_eq!(
        WorkItemService::list_subtasks(&database, &left.id).expect("拒绝后甲清单"),
        left_before,
        "拒绝的请求不得修改甲副本数据"
    );
    assert_eq!(
        WorkItemService::list_subtasks(&database, &right.id).expect("拒绝后乙清单"),
        right_before,
        "拒绝的请求不得修改乙副本数据"
    );

    // 正确的父事项 ID 下，勾选、取消勾选和删除都必须成功。
    let checked =
        WorkItemService::set_subtask_completed(&mut database, &right.id, &subtask.id, true)
            .expect("正确父事项勾选");
    assert!(checked.is_completed);
    let unchecked =
        WorkItemService::set_subtask_completed(&mut database, &right.id, &subtask.id, false)
            .expect("正确父事项取消勾选");
    assert!(!unchecked.is_completed);
    WorkItemService::delete_subtask(&mut database, &right.id, &subtask.id).expect("正确父事项删除");
    assert!(
        WorkItemService::list_subtasks(&database, &right.id)
            .expect("删除后乙清单")
            .is_empty(),
        "正确父事项删除后目标子任务必须消失"
    );
    assert_eq!(
        WorkItemService::list_subtasks(&database, &left.id).expect("删除后甲清单"),
        left_before,
        "正确操作乙副本不得影响甲副本"
    );
}

#[test]
fn deletes_only_the_target_subtask_and_survives_reopen() {
    let (dir, mut database) = setup("subtasks-delete");
    let item = WorkItemService::create(&mut database, "虚构删除主事项", None).expect("创建主事项");
    let first = WorkItemService::create_subtask(&mut database, &item.id, "待删除的虚构子任务")
        .expect("第一条");
    let second = WorkItemService::create_subtask(&mut database, &item.id, "保留的虚构子任务")
        .expect("第二条");
    let third = WorkItemService::create_subtask(&mut database, &item.id, "最后一条虚构子任务")
        .expect("第三条");
    WorkItemService::set_subtask_completed(&mut database, &item.id, &second.id, true)
        .expect("勾选保留项");

    WorkItemService::delete_subtask(&mut database, &item.id, &first.id).expect("删除第一条");
    let listed = WorkItemService::list_subtasks(&database, &item.id).expect("删除后清单");
    assert_eq!(
        listed
            .iter()
            .map(|row| (row.id.as_str(), row.is_completed))
            .collect::<Vec<_>>(),
        vec![(second.id.as_str(), true), (third.id.as_str(), false)],
        "只删除目标子任务，其他顺序和勾选状态不变"
    );

    let deleted_again = WorkItemService::delete_subtask(&mut database, &item.id, &first.id)
        .expect_err("重复删除必须失败");
    assert_eq!(deleted_again.code(), "subtask-not-found");
    let toggle_missing = WorkItemService::set_subtask_completed(
        &mut database,
        &item.id,
        "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a098",
        true,
    )
    .expect_err("不存在的子任务不能勾选");
    assert_eq!(toggle_missing.code(), "subtask-not-found");

    drop(database);
    let mut reopened = reopen(&dir);
    let after_restart = WorkItemService::list_subtasks(&reopened, &item.id).expect("重启后清单");
    assert_eq!(
        after_restart
            .iter()
            .map(|row| (row.id.as_str(), row.title.as_str(), row.is_completed))
            .collect::<Vec<_>>(),
        vec![
            (second.id.as_str(), "保留的虚构子任务", true),
            (third.id.as_str(), "最后一条虚构子任务", false),
        ],
        "退出重开后必须读回子任务、标题和勾选状态"
    );

    let appended = WorkItemService::create_subtask(&mut reopened, &item.id, "重启后新增子任务")
        .expect("重启后追加");
    let listed = WorkItemService::list_subtasks(&reopened, &item.id).expect("追加后清单");
    assert_eq!(
        listed.last().map(|row| row.id.as_str()),
        Some(appended.id.as_str()),
        "新增子任务必须排在现有清单之后"
    );
}
