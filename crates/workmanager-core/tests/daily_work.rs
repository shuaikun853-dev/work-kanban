//! M2 每日工作管理集成测试（M2-01 ～ M2-04）。
//!
//! 覆盖：全局优先级与置顶（多个、顺序、取消、完成/放弃清理、恢复后重新安排）、
//! 每日计划（多日期、独立顺序、快照、重复/过去日期拒绝）、当前工作唯一性/切换/暂时跳过、
//! 工作进度追加与顺序读回、完成/放弃联动、以及关闭重开后的持久化。

mod support;

use support::TestDir;
use workmanager_core::daily_work::WorkLogDraft;
use workmanager_core::{
    DailyWorkError, DailyWorkService, Database, PortablePaths, ProjectService,
    WORK_ITEM_EVENT_ABANDONED, WORK_ITEM_EVENT_COMPLETED, WORK_ITEM_EVENT_PLANNED,
    WORK_ITEM_EVENT_STARTED, WORK_ITEM_STATUS_ABANDONED, WORK_ITEM_STATUS_COMPLETED,
    WORK_ITEM_STATUS_IN_PROGRESS, WORK_ITEM_STATUS_NOT_STARTED, WORK_ITEM_STATUS_PENDING, WorkItem,
    WorkItemAction, WorkItemService, WorkItemUpdate, WorkspaceSnapshot,
};

fn open(label: &str) -> (TestDir, PortablePaths, Database) {
    let dir = TestDir::new(label);
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化测试数据库");
    (dir, paths, database)
}

fn create_item(database: &mut Database, title: &str) -> WorkItem {
    WorkItemService::create(database, title, None).expect("创建工作事项")
}

fn create_scored_item(
    database: &mut Database,
    title: &str,
    importance: Option<i64>,
    urgency: Option<i64>,
) -> WorkItem {
    let item = create_item(database, title);
    let input = WorkItemUpdate {
        title: item.title.clone(),
        project_id: None,
        importance,
        urgency,
        due_date: None,
        description: None,
        work_link: None,
    };
    WorkItemService::update(database, &item.id, &input).expect("设置评分")
}

fn today() -> String {
    DailyWorkService::business_today()
}

fn plan(database: &mut Database, work_item_id: &str, work_date: &str) -> WorkspaceSnapshot {
    DailyWorkService::plan_work_item(database, work_item_id, work_date).expect("安排日期")
}

fn snapshot(database: &Database) -> WorkspaceSnapshot {
    DailyWorkService::snapshot(database).expect("读取快照")
}

fn plan_titles(items: &[workmanager_core::DailyPlanItem]) -> Vec<String> {
    items.iter().map(|item| item.title.clone()).collect()
}

fn history_events(database: &Database, work_item_id: &str) -> Vec<String> {
    WorkItemService::list_history(database, work_item_id)
        .expect("读取状态历史")
        .into_iter()
        .map(|history| history.event_type)
        .collect()
}

fn focus_events(database: &Database) -> Vec<(String, Option<String>, Option<String>, i64)> {
    let mut statement = database
        .connection()
        .prepare(
            "SELECT event_type, from_work_item_id, to_work_item_id, pending_follow_up \
             FROM focus_switch_events ORDER BY write_order ASC",
        )
        .expect("准备切换事件查询");
    statement
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .expect("查询切换事件")
        .collect::<Result<Vec<_>, _>>()
        .expect("收集切换事件")
}

fn status_of(database: &Database, work_item_id: &str) -> String {
    WorkItemService::get(database, work_item_id)
        .expect("读取工作事项")
        .lifecycle_status
}

/// 某事项待补充进度事件数：`(全部 skipped 事件, 未解决数)`。
fn pending_follow_up_event_counts(database: &Database, work_item_id: &str) -> (i64, i64) {
    database
        .connection()
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN resolved_at IS NULL THEN 1 ELSE 0 END), 0) \
             FROM focus_switch_events \
             WHERE from_work_item_id = ?1 AND pending_follow_up = 1",
            [work_item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("统计待补充进度事件")
}

fn plan_item_row_count(database: &Database) -> i64 {
    database
        .connection()
        .query_row("SELECT COUNT(*) FROM daily_plan_items", [], |row| {
            row.get(0)
        })
        .expect("统计每日计划行")
}

/// 某事项全部 `restored` 历史的 write_order，按实际写入顺序升序。
fn restored_write_orders(database: &Database, work_item_id: &str) -> Vec<i64> {
    let mut statement = database
        .connection()
        .prepare(
            "SELECT write_order FROM work_item_history \
             WHERE work_item_id = ?1 AND event_type = 'restored' ORDER BY write_order ASC",
        )
        .expect("准备恢复写入顺序查询");
    statement
        .query_map([work_item_id], |row| row.get::<_, i64>(0))
        .expect("查询恢复写入顺序")
        .collect::<Result<Vec<_>, _>>()
        .expect("收集恢复写入顺序")
}

/// 第 `index` 次恢复历史的 occurred_at（仅用于构造时钟方向测试夹具）。
fn restore_occurred_at(database: &Database, work_item_id: &str, index: usize) -> String {
    let order = restored_write_orders(database, work_item_id)[index];
    database
        .connection()
        .query_row(
            "SELECT occurred_at FROM work_item_history WHERE write_order = ?1",
            [order],
            |row| row.get(0),
        )
        .expect("读取恢复 occurred_at")
}

/// 直接修改第 `index` 次恢复历史的 occurred_at，模拟两次恢复同时间或时钟回拨。
fn set_restore_occurred_at(
    database: &Database,
    work_item_id: &str,
    index: usize,
    occurred_at: &str,
) {
    let order = restored_write_orders(database, work_item_id)[index];
    let changed = database
        .connection()
        .execute(
            "UPDATE work_item_history SET occurred_at = ?2 WHERE write_order = ?1",
            rusqlite::params![order, occurred_at],
        )
        .expect("修改恢复 occurred_at");
    assert_eq!(changed, 1, "必须只更新一条恢复历史");
}

/// 某工作日期的计划行恢复水位（按每日顺序）。
fn plan_item_watermarks(database: &Database, work_date: &str) -> Vec<i64> {
    let mut statement = database
        .connection()
        .prepare(
            "SELECT dpi.restore_watermark FROM daily_plan_items dpi \
             JOIN daily_plans dp ON dp.id = dpi.daily_plan_id \
             WHERE dp.work_date = ?1 ORDER BY dpi.sort_order ASC, dpi.id ASC",
        )
        .expect("准备计划行恢复水位查询");
    statement
        .query_map([work_date], |row| row.get::<_, i64>(0))
        .expect("查询计划行恢复水位")
        .collect::<Result<Vec<_>, _>>()
        .expect("收集计划行恢复水位")
}

fn error_code<T: std::fmt::Debug>(result: Result<T, DailyWorkError>) -> &'static str {
    result.expect_err("预期返回错误").code()
}

// ---------------------------------------------------------------------------
// M2-01 全局优先级与手动置顶
// ---------------------------------------------------------------------------

#[test]
fn pins_multiple_items_reorders_and_persists_across_reopen() {
    let (_dir, paths, mut database) = open("m2-pin-order");
    let date = today();
    let first = create_scored_item(&mut database, "置顶虚构甲", Some(5), Some(5));
    let second = create_scored_item(&mut database, "置顶虚构乙", Some(3), Some(2));
    let third = create_scored_item(&mut database, "普通虚构丙", Some(1), Some(1));
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);
    plan(&mut database, &third.id, &date);

    let after_first_pin =
        DailyWorkService::pin_work_item(&mut database, &first.id).expect("置顶甲");
    let pinned: Vec<&str> = after_first_pin
        .global_priority
        .iter()
        .filter(|item| item.is_pinned)
        .map(|item| item.id.as_str())
        .collect();
    assert_eq!(pinned, vec![first.id.as_str()]);
    assert_eq!(after_first_pin.global_priority[0].id, first.id);

    let after_second_pin =
        DailyWorkService::pin_work_item(&mut database, &second.id).expect("置顶乙");
    assert_eq!(
        after_second_pin
            .global_priority
            .iter()
            .filter(|item| item.is_pinned)
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![first.id.as_str(), second.id.as_str()]
    );
    // 重复置顶保持原顺序（幂等）。
    let idempotent = DailyWorkService::pin_work_item(&mut database, &second.id).expect("重复置顶");
    assert_eq!(idempotent, after_second_pin);

    // 拖动交换顺序：乙在前、甲在后。
    let reordered = DailyWorkService::reorder_pinned_work_items(
        &mut database,
        &[second.id.clone(), first.id.clone()],
    )
    .expect("调整置顶顺序");
    let pinned_order: Vec<&str> = reordered
        .global_priority
        .iter()
        .filter(|item| item.is_pinned)
        .map(|item| item.id.as_str())
        .collect();
    assert_eq!(pinned_order, vec![second.id.as_str(), first.id.as_str()]);
    assert_eq!(reordered.global_priority[0].pinned_rank, Some(1));
    assert_eq!(reordered.global_priority[1].pinned_rank, Some(2));

    // 关闭重开后置顶顺序仍在。
    drop(database);
    let database = Database::initialize(&paths).expect("重开数据库");
    let reopened = snapshot(&database);
    let pinned_order: Vec<&str> = reopened
        .global_priority
        .iter()
        .filter(|item| item.is_pinned)
        .map(|item| item.id.as_str())
        .collect();
    assert_eq!(pinned_order, vec![second.id.as_str(), first.id.as_str()]);
    drop(database);

    // 手动取消置顶后回到自动排序；重复取消幂等。
    let mut database = Database::initialize(&paths).expect("再次重开数据库");
    let after_unpin =
        DailyWorkService::unpin_work_item(&mut database, &second.id).expect("取消置顶");
    assert_eq!(
        after_unpin
            .global_priority
            .iter()
            .filter(|item| item.is_pinned)
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![first.id.as_str()]
    );
    DailyWorkService::unpin_work_item(&mut database, &second.id).expect("重复取消置顶幂等");
}

#[test]
fn pin_rejects_pending_and_finished_items_and_invalid_reorder() {
    let (_dir, _paths, mut database) = open("m2-pin-validation");
    let date = today();
    let pending = create_item(&mut database, "待安排虚构置顶");
    assert_eq!(
        error_code(DailyWorkService::pin_work_item(&mut database, &pending.id)),
        "work-item-pin-status-invalid"
    );

    let first = create_item(&mut database, "可置顶虚构甲");
    let second = create_item(&mut database, "可置顶虚构乙");
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);
    DailyWorkService::pin_work_item(&mut database, &first.id).expect("置顶甲");
    DailyWorkService::pin_work_item(&mut database, &second.id).expect("置顶乙");

    // 顺序集合不完整、重复或包含未置顶项都必须拒绝。
    for ids in [
        vec![first.id.clone()],
        vec![first.id.clone(), first.id.clone()],
        vec![
            first.id.clone(),
            second.id.clone(),
            create_item(&mut database, "无关虚构").id,
        ],
    ] {
        assert_eq!(
            error_code(DailyWorkService::reorder_pinned_work_items(
                &mut database,
                &ids
            )),
            "work-item-pin-order-invalid"
        );
    }

    // 完成后不能置顶，且自动取消置顶。
    WorkItemService::transition(&mut database, &first.id, WorkItemAction::Complete)
        .expect("完成已置顶工作");
    assert_eq!(
        error_code(DailyWorkService::pin_work_item(&mut database, &first.id)),
        "work-item-pin-status-invalid"
    );
    let after_complete = snapshot(&database);
    assert!(
        after_complete
            .global_priority
            .iter()
            .all(|item| item.id != first.id)
    );
    assert_eq!(
        after_complete
            .global_priority
            .iter()
            .filter(|item| item.is_pinned)
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![second.id.as_str()]
    );
}

#[test]
fn automatic_priority_uses_scores_stable_ties_and_ignores_due_date() {
    let (_dir, _paths, mut database) = open("m2-priority-score");
    let date = today();
    let high = create_scored_item(&mut database, "高优先级虚构", Some(5), Some(5));
    let tie_first = create_scored_item(&mut database, "同分先创建虚构", Some(3), Some(4));
    let tie_second = create_scored_item(&mut database, "同分后创建虚构", Some(4), Some(3));
    let low = create_scored_item(&mut database, "低优先级虚构", Some(1), Some(1));
    for item in [&high, &tie_first, &tie_second, &low] {
        plan(&mut database, &item.id, &date);
    }

    // 同分稳定规则为 created_at DESC、id DESC；创建时间可能相同，按实际值推导期望顺序。
    let expected_tie = {
        let first_key = (tie_first.created_at.clone(), tie_first.id.clone());
        let second_key = (tie_second.created_at.clone(), tie_second.id.clone());
        if second_key > first_key {
            [tie_second.id.clone(), tie_first.id.clone()]
        } else {
            [tie_first.id.clone(), tie_second.id.clone()]
        }
    };
    let before = snapshot(&database);
    let order: Vec<String> = before
        .global_priority
        .iter()
        .map(|item| item.id.clone())
        .collect();
    assert_eq!(
        order,
        vec![
            high.id.clone(),
            expected_tie[0].clone(),
            expected_tie[1].clone(),
            low.id.clone()
        ]
    );
    let scores: Vec<i64> = before
        .global_priority
        .iter()
        .map(|item| item.priority_score)
        .collect();
    assert_eq!(scores, vec![10, 7, 7, 2]);

    // 截止日期只展示，不参与评分；修改后顺序不变。
    let low_update = WorkItemUpdate {
        title: low.title.clone(),
        project_id: None,
        importance: low.importance,
        urgency: low.urgency,
        due_date: Some("2026-12-31".to_string()),
        description: None,
        work_link: None,
    };
    WorkItemService::update(&mut database, &low.id, &low_update).expect("设置截止日期");
    let after = snapshot(&database);
    assert_eq!(
        after
            .global_priority
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>(),
        order
    );
}

#[test]
fn completing_or_abandoning_clears_pin_and_restore_needs_new_plan() {
    let (_dir, _paths, mut database) = open("m2-pin-clear");
    let date = today();
    let completed = create_scored_item(&mut database, "已完成虚构", Some(5), Some(5));
    let abandoned = create_scored_item(&mut database, "已放弃虚构", Some(2), Some(2));
    plan(&mut database, &completed.id, &date);
    plan(&mut database, &abandoned.id, &date);
    DailyWorkService::pin_work_item(&mut database, &completed.id).expect("置顶已完成项");
    DailyWorkService::pin_work_item(&mut database, &abandoned.id).expect("置顶已放弃项");

    WorkItemService::transition(&mut database, &completed.id, WorkItemAction::Complete)
        .expect("完成");
    let after_complete = snapshot(&database);
    assert_eq!(
        after_complete
            .global_priority
            .iter()
            .filter(|item| item.is_pinned)
            .map(|item| item.pinned_rank)
            .collect::<Vec<_>>(),
        vec![Some(2)],
        "完成项置顶清除，另一项保留原置顶顺序"
    );

    WorkItemService::transition(&mut database, &abandoned.id, WorkItemAction::Abandon)
        .expect("放弃");
    let after_abandon = snapshot(&database);
    assert!(after_abandon.global_priority.is_empty());

    // 恢复为待安排：不恢复置顶，也不参与自动排序；重新安排后才进入全局列表（未置顶）。
    WorkItemService::transition(&mut database, &abandoned.id, WorkItemAction::Restore)
        .expect("恢复");
    assert_eq!(
        status_of(&database, &abandoned.id),
        WORK_ITEM_STATUS_PENDING
    );
    let after_restore = snapshot(&database);
    assert!(after_restore.global_priority.is_empty());
    assert_eq!(
        error_code(DailyWorkService::pin_work_item(
            &mut database,
            &abandoned.id
        )),
        "work-item-pin-status-invalid"
    );

    plan(&mut database, &abandoned.id, &date);
    let after_replan = snapshot(&database);
    assert_eq!(after_replan.global_priority.len(), 1);
    assert_eq!(after_replan.global_priority[0].id, abandoned.id);
    assert!(!after_replan.global_priority[0].is_pinned);
    assert_eq!(
        history_events(&database, &abandoned.id),
        vec![
            WORK_ITEM_EVENT_PLANNED,
            "abandoned",
            "restored",
            WORK_ITEM_EVENT_PLANNED
        ]
    );
}

// ---------------------------------------------------------------------------
// M2-02 每日计划与未来 7 天
// ---------------------------------------------------------------------------

#[test]
fn same_item_can_be_planned_to_multiple_dates_with_independent_order() {
    let (_dir, _paths, mut database) = open("m2-daily-plan");
    let date = today();
    let date_after_tomorrow = snapshot(&database).upcoming_days[1].date.clone();
    let first = create_item(&mut database, "多日期虚构甲");
    let second = create_item(&mut database, "多日期虚构乙");
    let third = create_item(&mut database, "多日期虚构丙");

    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);
    plan(&mut database, &first.id, &date_after_tomorrow);
    plan(&mut database, &third.id, &date_after_tomorrow);

    let initial = snapshot(&database);
    assert_eq!(
        plan_titles(&initial.today_plan),
        vec!["多日期虚构甲", "多日期虚构乙"]
    );
    assert_eq!(
        plan_titles(&initial.plan_items_for_date(&date_after_tomorrow)),
        vec!["多日期虚构甲", "多日期虚构丙"]
    );
    let global_before: Vec<String> = initial
        .global_priority
        .iter()
        .map(|item| item.id.clone())
        .collect();
    assert_eq!(initial.upcoming_days.len(), 7);

    // 调整今天的执行顺序：只改变今天。
    let today_ids: Vec<String> = initial
        .today_plan
        .iter()
        .map(|item| item.id.clone())
        .collect();
    let reordered = DailyWorkService::reorder_daily_plan(
        &mut database,
        &date,
        &[today_ids[1].clone(), today_ids[0].clone()],
    )
    .expect("调整今天顺序");
    assert_eq!(
        plan_titles(&reordered.today_plan),
        vec!["多日期虚构乙", "多日期虚构甲"]
    );
    assert_eq!(
        plan_titles(&reordered.plan_items_for_date(&date_after_tomorrow)),
        vec!["多日期虚构甲", "多日期虚构丙"],
        "其他日期的顺序不变"
    );
    assert_eq!(
        reordered
            .global_priority
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>(),
        global_before,
        "全局顺序不变"
    );

    // 同一天重复安排同一事项被拒绝。
    assert_eq!(
        error_code(DailyWorkService::plan_work_item(
            &mut database,
            &first.id,
            &date
        )),
        "daily-plan-item-duplicate"
    );
    // 无效日期与过去日期被拒绝。
    assert_eq!(
        error_code(DailyWorkService::plan_work_item(
            &mut database,
            &first.id,
            "2026-13-40"
        )),
        "daily-work-date-invalid"
    );
    assert_eq!(
        error_code(DailyWorkService::plan_work_item(
            &mut database,
            &first.id,
            "2000-01-01"
        )),
        "daily-work-date-invalid"
    );
    // 不存在的计划日期调整顺序返回每日计划不存在。
    assert_eq!(
        error_code(DailyWorkService::reorder_daily_plan(
            &mut database,
            "2000-01-02",
            &[]
        )),
        "daily-plan-not-found"
    );
}

#[test]
fn planning_pending_item_sets_not_started_and_saves_snapshots() {
    let (_dir, _paths, mut database) = open("m2-plan-snapshot");
    let project = ProjectService::create(&mut database, "虚构计划项目").expect("创建项目");
    let item = WorkItemService::create(&mut database, "计划快照虚构工作", Some(&project.id))
        .expect("创建带项目事项");
    assert_eq!(item.lifecycle_status, WORK_ITEM_STATUS_PENDING);

    let date = today();
    let planned = plan(&mut database, &item.id, &date);
    assert_eq!(status_of(&database, &item.id), WORK_ITEM_STATUS_NOT_STARTED);
    assert_eq!(
        history_events(&database, &item.id),
        vec![WORK_ITEM_EVENT_PLANNED]
    );
    assert_eq!(planned.today_plan.len(), 1);
    assert_eq!(planned.today_plan[0].title, "计划快照虚构工作");
    assert_eq!(
        planned.today_plan[0].project_name.as_deref(),
        Some("虚构计划项目")
    );
    assert_eq!(
        planned.today_plan[0].lifecycle_status.as_deref(),
        Some(WORK_ITEM_STATUS_NOT_STARTED)
    );
    assert!(planned.pending_work_items.is_empty());

    // 修改标题后计划行展示当前标题；再安排到另一日期不重复追加 planned 历史。
    let input = WorkItemUpdate {
        title: "计划快照标题已改".to_string(),
        project_id: Some(project.id.clone()),
        importance: Some(2),
        urgency: Some(3),
        due_date: None,
        description: None,
        work_link: None,
    };
    WorkItemService::update(&mut database, &item.id, &input).expect("编辑标题");
    let second_date = snapshot(&database).upcoming_days[0].date.clone();
    let updated = plan(&mut database, &item.id, &second_date);
    assert_eq!(updated.today_plan[0].title, "计划快照标题已改");
    assert_eq!(
        history_events(&database, &item.id),
        vec![WORK_ITEM_EVENT_PLANNED],
        "已未开始事项再次安排不同日期不重复写历史"
    );
    assert_eq!(updated.plan_items_for_date(&second_date).len(), 1);
}

#[test]
fn reorder_rejects_partial_or_foreign_plan_items() {
    let (_dir, _paths, mut database) = open("m2-plan-reorder-validation");
    let date = today();
    let first = create_item(&mut database, "顺序虚构甲");
    let second = create_item(&mut database, "顺序虚构乙");
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);

    let items = snapshot(&database).today_plan;
    assert_eq!(
        error_code(DailyWorkService::reorder_daily_plan(
            &mut database,
            &date,
            &[items[0].id.clone()]
        )),
        "daily-plan-order-invalid",
        "缺少计划项必须拒绝"
    );
    assert_eq!(
        error_code(DailyWorkService::reorder_daily_plan(
            &mut database,
            &date,
            &[
                items[0].id.clone(),
                items[0].id.clone(),
                items[1].id.clone()
            ]
        )),
        "daily-plan-order-invalid",
        "重复计划项必须拒绝"
    );
}

#[test]
fn reorder_daily_plan_only_touches_visible_active_rows() {
    let (_dir, _paths, mut database) = open("m2-plan-reorder-finished");
    let date = today();
    let finished = create_item(&mut database, "已完成虚构计划行");
    let first = create_item(&mut database, "活跃虚构甲");
    let second = create_item(&mut database, "活跃虚构乙");
    plan(&mut database, &finished.id, &date);
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);
    WorkItemService::transition(&mut database, &finished.id, WorkItemAction::Complete)
        .expect("完成计划行");

    // 已完成计划行不进入可见列表，也不参与当天排序集合。
    let visible = snapshot(&database).today_plan;
    assert_eq!(plan_titles(&visible), vec!["活跃虚构甲", "活跃虚构乙"]);
    let reordered = DailyWorkService::reorder_daily_plan(
        &mut database,
        &date,
        &[visible[1].id.clone(), visible[0].id.clone()],
    )
    .expect("只调整可见计划项顺序");
    assert_eq!(
        plan_titles(&reordered.today_plan),
        vec!["活跃虚构乙", "活跃虚构甲"]
    );
}

#[test]
fn restore_only_activates_dates_planned_after_restore() {
    let (_dir, _paths, mut database) = open("m2-restore-plan-visibility");
    let date = today();
    let initial = snapshot(&database);
    let tomorrow = initial.upcoming_days[0].date.clone();
    let day_after_tomorrow = initial.upcoming_days[1].date.clone();
    let item = create_item(&mut database, "恢复后重新安排虚构工作");

    plan(&mut database, &item.id, &date);
    plan(&mut database, &item.id, &tomorrow);
    let before_abandon = snapshot(&database);
    assert_eq!(
        plan_titles(&before_abandon.today_plan),
        vec!["恢复后重新安排虚构工作"]
    );
    assert_eq!(
        plan_titles(&before_abandon.plan_items_for_date(&tomorrow)),
        vec!["恢复后重新安排虚构工作"]
    );

    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon)
        .expect("放弃工作");
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Restore)
        .expect("恢复工作");
    assert_eq!(status_of(&database, &item.id), WORK_ITEM_STATUS_PENDING);

    // 恢复后只安排后天：放弃前安排的今天/明天旧计划行只作历史，不重新出现在活跃计划。
    plan(&mut database, &item.id, &day_after_tomorrow);
    let after_replan = snapshot(&database);
    assert!(
        after_replan.today_plan.is_empty(),
        "今天旧计划行必须保持隐藏"
    );
    assert!(
        after_replan.plan_items_for_date(&tomorrow).is_empty(),
        "明天旧计划行必须保持隐藏"
    );
    assert_eq!(
        plan_titles(&after_replan.plan_items_for_date(&day_after_tomorrow)),
        vec!["恢复后重新安排虚构工作"]
    );
    assert_eq!(
        plan_item_row_count(&database),
        3,
        "旧计划行不删除，今天/明天/后天三条快照全部保留"
    );

    // 活跃计划行保存恢复水位（最新 restored 写入顺序）：重新安排后的行与最新恢复一致，
    // 恢复前的旧行保持写入时的旧水位，因此只作历史快照。
    let restored_orders = restored_write_orders(&database, &item.id);
    assert_eq!(restored_orders.len(), 1);
    let latest_restored_order = restored_orders[0];
    let active_watermarks = plan_item_watermarks(&database, &day_after_tomorrow);
    assert_eq!(
        active_watermarks,
        vec![latest_restored_order],
        "重新安排后的活跃计划行必须保存最新恢复写入顺序"
    );
    let hidden_watermarks = plan_item_watermarks(&database, &date)
        .into_iter()
        .chain(plan_item_watermarks(&database, &tomorrow))
        .collect::<Vec<_>>();
    assert_eq!(
        hidden_watermarks,
        vec![0, 0],
        "恢复前旧计划行保留写入时的水位（从未恢复时为 0），不重新激活"
    );

    // 重新安排恢复前的原日期（明天）：复用旧计划行并刷新，不新增重复行。
    plan(&mut database, &item.id, &tomorrow);
    let after_original_date = snapshot(&database);
    assert!(
        after_original_date.today_plan.is_empty(),
        "未重新安排的今天旧行仍隐藏"
    );
    assert_eq!(
        plan_titles(&after_original_date.plan_items_for_date(&tomorrow)),
        vec!["恢复后重新安排虚构工作"]
    );
    assert_eq!(
        plan_titles(&after_original_date.plan_items_for_date(&day_after_tomorrow)),
        vec!["恢复后重新安排虚构工作"]
    );
    assert_eq!(
        plan_item_row_count(&database),
        3,
        "重新安排原日期复用旧行，计划行数量不变"
    );
    assert_eq!(
        plan_item_watermarks(&database, &tomorrow),
        vec![latest_restored_order],
        "复用旧行后必须刷新为最新恢复写入顺序"
    );

    // 只有待安排 → 未开始的真实状态变化追加 planned 历史；重新安排已未开始事项不写历史。
    assert_eq!(
        history_events(&database, &item.id),
        vec![
            WORK_ITEM_EVENT_PLANNED,
            WORK_ITEM_EVENT_ABANDONED,
            "restored",
            WORK_ITEM_EVENT_PLANNED
        ]
    );
}

/// 两项恢复定向验证共用的用户路径：安排原日期 A → 放弃 → 恢复 → 重新安排 A →
/// 放弃 → 恢复（第二次）→ 只安排 B。两次恢复之间重新安排过原日期，因此第二次恢复后
/// 旧 A 计划行必须再次隐藏，不能因时间戳相同或时钟回拨而重新出现。
fn prepare_second_restore_with_replanned_original_date(
    label: &str,
) -> (
    TestDir,
    workmanager_core::PortablePaths,
    Database,
    WorkItem,
    String,
    String,
) {
    let (dir, paths, mut database) = open(label);
    let initial = snapshot(&database);
    let date_a = initial.upcoming_days[0].date.clone();
    let date_b = initial.upcoming_days[1].date.clone();
    let item = create_item(&mut database, "两次恢复时钟定向虚构工作");

    plan(&mut database, &item.id, &date_a);
    let first_plan_item_id = snapshot(&database)
        .plan_items_for_date(&date_a)
        .first()
        .map(|row| row.id.clone())
        .expect("首次安排 A 的计划行");
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon)
        .expect("第一次放弃");
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Restore)
        .expect("第一次恢复");
    // 第一次恢复后重新安排原日期 A：复用原计划行。
    plan(&mut database, &item.id, &date_a);
    assert_eq!(
        snapshot(&database)
            .plan_items_for_date(&date_a)
            .first()
            .map(|row| row.id.clone()),
        Some(first_plan_item_id),
        "重新安排原日期必须复用原计划行"
    );
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon)
        .expect("第二次放弃");
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Restore)
        .expect("第二次恢复");
    (dir, paths, database, item, date_a, date_b)
}

#[test]
fn restore_visibility_ignores_clock_when_two_restores_share_timestamp() {
    let (_dir, paths, mut database, item, date_a, date_b) =
        prepare_second_restore_with_replanned_original_date("m2-restore-same-clock");
    let restored_orders = restored_write_orders(&database, &item.id);
    assert_eq!(restored_orders.len(), 2);
    let first_restored_at = restore_occurred_at(&database, &item.id, 0);
    // 模拟两次恢复落在同一时间戳：第二次恢复的 occurred_at 与第一次完全相同。
    set_restore_occurred_at(&database, &item.id, 1, &first_restored_at);

    // 第二次恢复后、重新安排 B 之前：重新安排过的 A 旧行必须隐藏（旧实现按时间戳会误显示）。
    let after_second_restore = snapshot(&database);
    assert!(
        after_second_restore.plan_items_for_date(&date_a).is_empty(),
        "同一时间戳的第二次恢复后，重新安排过的 A 旧行必须隐藏"
    );
    assert!(
        plan_item_row_count(&database) == 1,
        "旧 A 计划行必须保留（不删除），当前只有一条快照行"
    );

    // 只安排 B：界面/快照只显示 B 为活跃计划，旧 A 行仍保留。
    plan(&mut database, &item.id, &date_b);
    let after_plan_b = snapshot(&database);
    assert!(
        after_plan_b.plan_items_for_date(&date_a).is_empty(),
        "旧 A 计划不得重新出现在活跃计划"
    );
    assert_eq!(
        plan_titles(&after_plan_b.plan_items_for_date(&date_b)),
        vec!["两次恢复时钟定向虚构工作"]
    );
    assert_eq!(plan_item_row_count(&database), 2, "旧 A 行保留 + 新 B 行");

    // 重启读回：重新打开数据库后活跃计划仍只有 B，旧 A 行仍保留。
    drop(database);
    let database = Database::initialize(&paths).expect("重启读回数据库");
    let after_reopen = snapshot(&database);
    assert!(
        after_reopen.plan_items_for_date(&date_a).is_empty(),
        "重启后旧 A 计划仍必须隐藏"
    );
    assert_eq!(
        plan_titles(&after_reopen.plan_items_for_date(&date_b)),
        vec!["两次恢复时钟定向虚构工作"]
    );
    assert_eq!(plan_item_row_count(&database), 2);
}

#[test]
fn restore_visibility_ignores_clock_when_second_restore_rolls_back() {
    let (_dir, paths, mut database, item, date_a, date_b) =
        prepare_second_restore_with_replanned_original_date("m2-restore-rollback-clock");
    // 模拟第二次恢复时系统时钟回拨：occurred_at 早于第一次恢复和 A 计划行的 updated_at。
    set_restore_occurred_at(&database, &item.id, 1, "2020-01-01T00:00:00.000Z");

    let after_second_restore = snapshot(&database);
    assert!(
        after_second_restore.plan_items_for_date(&date_a).is_empty(),
        "第二次恢复时钟回拨后，重新安排过的 A 旧行必须隐藏"
    );

    plan(&mut database, &item.id, &date_b);
    let after_plan_b = snapshot(&database);
    assert!(
        after_plan_b.plan_items_for_date(&date_a).is_empty(),
        "旧 A 计划不得重新出现在活跃计划"
    );
    assert_eq!(
        plan_titles(&after_plan_b.plan_items_for_date(&date_b)),
        vec!["两次恢复时钟定向虚构工作"]
    );
    assert_eq!(plan_item_row_count(&database), 2, "旧 A 行保留 + 新 B 行");

    drop(database);
    let database = Database::initialize(&paths).expect("重启读回数据库");
    let after_reopen = snapshot(&database);
    assert!(
        after_reopen.plan_items_for_date(&date_a).is_empty(),
        "重启后旧 A 计划仍必须隐藏"
    );
    assert_eq!(
        plan_titles(&after_reopen.plan_items_for_date(&date_b)),
        vec!["两次恢复时钟定向虚构工作"]
    );
    assert_eq!(plan_item_row_count(&database), 2);
}

// ---------------------------------------------------------------------------
// M2-03 当前工作、切换和暂时跳过
// ---------------------------------------------------------------------------

#[test]
fn focus_is_singleton_switch_records_events_and_completion_clears_pointer() {
    let (_dir, _paths, mut database) = open("m2-focus");
    let date = today();
    let first = create_item(&mut database, "当前工作虚构甲");
    let second = create_item(&mut database, "当前工作虚构乙");
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);

    let started = DailyWorkService::set_focus_work_item(&mut database, &first.id).expect("开始甲");
    assert_eq!(started.current_work_id(), Some(first.id.as_str()));
    assert!(
        started
            .current_work
            .as_ref()
            .expect("当前工作")
            .is_in_progress()
    );
    assert_eq!(
        status_of(&database, &first.id),
        WORK_ITEM_STATUS_IN_PROGRESS
    );
    assert_eq!(
        history_events(&database, &first.id),
        vec![WORK_ITEM_EVENT_PLANNED, WORK_ITEM_EVENT_STARTED]
    );
    assert_eq!(
        focus_events(&database),
        vec![("started".to_string(), None, Some(first.id.clone()), 0)]
    );

    // 重复设为当前工作幂等，不追加事件。
    let idempotent =
        DailyWorkService::set_focus_work_item(&mut database, &first.id).expect("重复开始");
    assert_eq!(idempotent.current_work_id(), Some(first.id.as_str()));
    assert_eq!(focus_events(&database).len(), 1);

    // 切换到乙：甲保持进行中，指针指向乙。
    let switched =
        DailyWorkService::set_focus_work_item(&mut database, &second.id).expect("切换乙");
    assert_eq!(switched.current_work_id(), Some(second.id.as_str()));
    assert_eq!(
        status_of(&database, &first.id),
        WORK_ITEM_STATUS_IN_PROGRESS
    );
    assert_eq!(
        status_of(&database, &second.id),
        WORK_ITEM_STATUS_IN_PROGRESS
    );
    assert_eq!(
        focus_events(&database),
        vec![
            ("started".to_string(), None, Some(first.id.clone()), 0),
            (
                "switched".to_string(),
                Some(first.id.clone()),
                Some(second.id.clone()),
                0
            )
        ]
    );
    assert!(switched.follow_ups.is_empty(), "切换不生成待跟进");

    // 完成当前工作：清空当前工作指针并追加结束事件。
    WorkItemService::transition(&mut database, &second.id, WorkItemAction::Complete)
        .expect("完成当前工作");
    let after_complete = snapshot(&database);
    assert!(after_complete.current_work.is_none());
    assert_eq!(status_of(&database, &second.id), WORK_ITEM_STATUS_COMPLETED);
    let events = focus_events(&database);
    assert_eq!(
        events.last(),
        Some(&("ended".to_string(), Some(second.id.clone()), None, 0))
    );

    // 没有当前工作时暂时跳过返回稳定错误。
    assert_eq!(
        error_code(DailyWorkService::skip_focus_work_item(
            &mut database,
            &first.id
        )),
        "focus-no-current"
    );
    // 已完成/已放弃工作不能设为当前工作。
    assert_eq!(
        error_code(DailyWorkService::set_focus_work_item(
            &mut database,
            &second.id
        )),
        "focus-item-invalid"
    );
}

#[test]
fn skip_keeps_in_progress_and_follow_up_accumulates() {
    let (_dir, _paths, mut database) = open("m2-skip");
    let date = today();
    let item = create_item(&mut database, "跳过虚构工作");
    plan(&mut database, &item.id, &date);
    DailyWorkService::set_focus_work_item(&mut database, &item.id).expect("开始");
    let skipped =
        DailyWorkService::skip_focus_work_item(&mut database, &item.id).expect("暂时跳过");
    assert!(skipped.current_work.is_none(), "跳过清空当前工作指针");
    assert_eq!(status_of(&database, &item.id), WORK_ITEM_STATUS_IN_PROGRESS);
    assert_eq!(
        history_events(&database, &item.id),
        vec![WORK_ITEM_EVENT_PLANNED, WORK_ITEM_EVENT_STARTED],
        "跳过不改变状态历史"
    );
    assert_eq!(skipped.follow_ups.len(), 1);
    assert_eq!(skipped.follow_ups[0].work_item_id, item.id);
    assert_eq!(skipped.follow_ups[0].pending_event_count, 1);

    // 再次开始并跳过：出现两条待补充事件，但待跟进按事项去重。
    DailyWorkService::set_focus_work_item(&mut database, &item.id).expect("再次开始");
    let skipped_again =
        DailyWorkService::skip_focus_work_item(&mut database, &item.id).expect("再次跳过");
    assert_eq!(skipped_again.follow_ups.len(), 1);
    assert_eq!(skipped_again.follow_ups[0].pending_event_count, 2);
    let events = focus_events(&database);
    assert_eq!(
        events.iter().filter(|event| event.0 == "skipped").count(),
        2
    );
}

#[test]
fn skip_rejects_stale_work_item_after_focus_switch() {
    let (_dir, _paths, mut database) = open("m2-skip-stale-focus");
    let date = today();
    let first = create_item(&mut database, "跳过时序虚构甲");
    let second = create_item(&mut database, "跳过时序虚构乙");
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);
    DailyWorkService::set_focus_work_item(&mut database, &first.id).expect("开始甲");
    DailyWorkService::set_focus_work_item(&mut database, &second.id).expect("切换到乙");
    assert_eq!(
        snapshot(&database).current_work_id(),
        Some(second.id.as_str())
    );
    assert_eq!(focus_events(&database).len(), 2);

    // 用已过期的当前工作（甲）跳过：事务内核对失败，不误跳乙、不追加事件。
    assert_eq!(
        error_code(DailyWorkService::skip_focus_work_item(
            &mut database,
            &first.id
        )),
        "focus-work-item-changed"
    );
    let after_rejected = snapshot(&database);
    assert_eq!(
        after_rejected.current_work_id(),
        Some(second.id.as_str()),
        "被拒绝的跳过不得改变当前工作"
    );
    assert!(
        after_rejected.follow_ups.is_empty(),
        "被拒绝的跳过不得生成待跟进"
    );
    assert_eq!(
        focus_events(&database).len(),
        2,
        "被拒绝的跳过不得追加 skipped 事件"
    );

    // 用事务内核对通过的当前工作（乙）跳过成功：乙进入待跟进，事件数 +1。
    let skipped =
        DailyWorkService::skip_focus_work_item(&mut database, &second.id).expect("用当前工作跳过");
    assert!(skipped.current_work.is_none());
    assert_eq!(skipped.follow_ups.len(), 1);
    assert_eq!(skipped.follow_ups[0].work_item_id, second.id);
    let events = focus_events(&database);
    assert_eq!(events.len(), 3);
    assert_eq!(
        events.last(),
        Some(&("skipped".to_string(), Some(second.id.clone()), None, 1))
    );
}

// ---------------------------------------------------------------------------
// M2-04 工作进度记录
// ---------------------------------------------------------------------------

#[test]
fn work_logs_append_in_order_resolve_follow_ups_and_persist() {
    let (_dir, paths, mut database) = open("m2-work-log");
    let date = today();
    let item = create_item(&mut database, "进度虚构工作");
    plan(&mut database, &item.id, &date);
    DailyWorkService::set_focus_work_item(&mut database, &item.id).expect("开始");
    DailyWorkService::skip_focus_work_item(&mut database, &item.id).expect("跳过");
    assert_eq!(snapshot(&database).follow_ups.len(), 1);

    let first = DailyWorkService::append_work_log(
        &mut database,
        &WorkLogDraft {
            work_item_id: item.id.clone(),
            what_done: "  核对虚构清单第一项  ".to_string(),
            current_progress: Some("完成一半".to_string()),
            problem: Some("   ".to_string()),
            solution: None,
            next_step: Some("明天继续".to_string()),
        },
    )
    .expect("追加第一条进度");
    assert_eq!(first.what_done, "核对虚构清单第一项");
    assert_eq!(first.current_progress.as_deref(), Some("完成一半"));
    assert_eq!(first.problem, None, "空白可选字段保存为 NULL");
    assert_eq!(first.work_date, date);
    let after_log = snapshot(&database);
    assert!(after_log.follow_ups.is_empty(), "补录后待补充事件解决");
    assert_eq!(status_of(&database, &item.id), WORK_ITEM_STATUS_IN_PROGRESS);

    let second = DailyWorkService::append_work_log(
        &mut database,
        &WorkLogDraft {
            work_item_id: item.id.clone(),
            what_done: "核对虚构清单第二项".to_string(),
            current_progress: None,
            problem: None,
            solution: None,
            next_step: None,
        },
    )
    .expect("追加第二条进度");

    // 关闭重开后按追加顺序读回两条。
    drop(database);
    let database = Database::initialize(&paths).expect("重开数据库");
    let logs = DailyWorkService::list_work_logs(&database, &item.id).expect("读取进度");
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0].id, first.id);
    assert_eq!(logs[1].id, second.id);
    assert_eq!(logs[0].what_done, "核对虚构清单第一项");
    assert_eq!(logs[1].what_done, "核对虚构清单第二项");
}

#[test]
fn work_log_validation_and_terminal_items() {
    let (_dir, _paths, mut database) = open("m2-work-log-validation");
    let date = today();
    let item = create_item(&mut database, "进度校验虚构工作");
    plan(&mut database, &item.id, &date);

    assert_eq!(
        error_code(DailyWorkService::append_work_log(
            &mut database,
            &WorkLogDraft {
                work_item_id: item.id.clone(),
                what_done: "   ".to_string(),
                current_progress: None,
                problem: None,
                solution: None,
                next_step: None,
            }
        )),
        "work-log-empty"
    );
    assert_eq!(
        error_code(DailyWorkService::append_work_log(
            &mut database,
            &WorkLogDraft {
                work_item_id: "missing-work-item".to_string(),
                what_done: "虚构内容".to_string(),
                current_progress: None,
                problem: None,
                solution: None,
                next_step: None,
            }
        )),
        "work-item-not-found"
    );

    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Complete)
        .expect("完成工作");
    assert_eq!(
        error_code(DailyWorkService::append_work_log(
            &mut database,
            &WorkLogDraft {
                work_item_id: item.id.clone(),
                what_done: "完成后不应记录".to_string(),
                current_progress: None,
                problem: None,
                solution: None,
                next_step: None,
            }
        )),
        "work-log-status-invalid"
    );
    assert!(
        DailyWorkService::list_work_logs(&database, &item.id)
            .expect("读取空进度")
            .is_empty()
    );
}

/// 完成/放弃后待跟进保留，且仅凭未解决的 skipped 事件仍可补录进度。
fn assert_terminal_item_keeps_follow_up_until_supplemented(
    label: &str,
    action: WorkItemAction,
    expected_status: &str,
    expected_history: &[&str],
) {
    let (_dir, _paths, mut database) = open(label);
    let date = today();
    let item = create_item(&mut database, "结束后补录虚构工作");
    plan(&mut database, &item.id, &date);
    DailyWorkService::set_focus_work_item(&mut database, &item.id).expect("开始");
    DailyWorkService::skip_focus_work_item(&mut database, &item.id).expect("第一次跳过");
    DailyWorkService::set_focus_work_item(&mut database, &item.id).expect("再次开始");
    DailyWorkService::skip_focus_work_item(&mut database, &item.id).expect("第二次跳过");
    assert_eq!(pending_follow_up_event_counts(&database, &item.id), (2, 2));

    WorkItemService::transition(&mut database, &item.id, action).expect("结束工作事项");
    assert_eq!(status_of(&database, &item.id), expected_status);
    let after_close = snapshot(&database);
    assert_eq!(after_close.follow_ups.len(), 1, "结束后待跟进必须保留");
    assert_eq!(after_close.follow_ups[0].work_item_id, item.id);
    assert_eq!(
        after_close.follow_ups[0].lifecycle_status, expected_status,
        "待跟进返回事项当前生命周期状态"
    );
    assert_eq!(after_close.follow_ups[0].pending_event_count, 2);

    // 结束后补录：仅因仍有未解决 skipped 事件被允许，并在同一事务内全部解决。
    let log = DailyWorkService::append_work_log(
        &mut database,
        &WorkLogDraft {
            work_item_id: item.id.clone(),
            what_done: "结束后补录虚构结果".to_string(),
            current_progress: Some("已完成".to_string()),
            problem: None,
            solution: None,
            next_step: None,
        },
    )
    .expect("结束后补录进度");
    assert_eq!(log.what_done, "结束后补录虚构结果");
    assert_eq!(
        status_of(&database, &item.id),
        expected_status,
        "补录不改变事项状态"
    );
    assert!(
        snapshot(&database).follow_ups.is_empty(),
        "补录后待跟进清空"
    );
    assert_eq!(
        pending_follow_up_event_counts(&database, &item.id),
        (2, 0),
        "同一事务解决全部待补充事件"
    );
    assert_eq!(
        DailyWorkService::list_work_logs(&database, &item.id)
            .expect("读取补录记录")
            .len(),
        1
    );
    assert!(
        focus_events(&database)
            .iter()
            .any(|event| event.0 == "skipped"),
        "skipped 事件保留为历史，不删除"
    );
    assert_eq!(
        history_events(&database, &item.id),
        expected_history
            .iter()
            .map(|event| (*event).to_string())
            .collect::<Vec<_>>(),
        "结束与补录都不改写原状态历史"
    );

    // 待补充事件全部解决后，终态事项重新回到“不能追加进度”的原有边界。
    assert_eq!(
        error_code(DailyWorkService::append_work_log(
            &mut database,
            &WorkLogDraft {
                work_item_id: item.id.clone(),
                what_done: "再次补录".to_string(),
                current_progress: None,
                problem: None,
                solution: None,
                next_step: None,
            }
        )),
        "work-log-status-invalid"
    );
}

#[test]
fn completed_item_stays_in_follow_up_until_supplemented() {
    assert_terminal_item_keeps_follow_up_until_supplemented(
        "m2-follow-up-completed",
        WorkItemAction::Complete,
        WORK_ITEM_STATUS_COMPLETED,
        &[
            WORK_ITEM_EVENT_PLANNED,
            WORK_ITEM_EVENT_STARTED,
            WORK_ITEM_EVENT_COMPLETED,
        ],
    );
}

#[test]
fn abandoned_item_stays_in_follow_up_until_supplemented() {
    assert_terminal_item_keeps_follow_up_until_supplemented(
        "m2-follow-up-abandoned",
        WorkItemAction::Abandon,
        WORK_ITEM_STATUS_ABANDONED,
        &[
            WORK_ITEM_EVENT_PLANNED,
            WORK_ITEM_EVENT_STARTED,
            WORK_ITEM_EVENT_ABANDONED,
        ],
    );
}

// ---------------------------------------------------------------------------
// 快照与持久化
// ---------------------------------------------------------------------------

#[test]
fn completed_today_uses_completion_history_and_excludes_plan_duplicates() {
    let (_dir, _paths, mut database) = open("m2-completed-today");
    let date = today();
    let planned = create_item(&mut database, "今日计划虚构工作");
    let completed_elsewhere = create_item(&mut database, "计划外完成虚构工作");
    plan(&mut database, &planned.id, &date);
    WorkItemService::transition(
        &mut database,
        &completed_elsewhere.id,
        WorkItemAction::Complete,
    )
    .expect("完成计划外工作");

    let current = snapshot(&database);
    assert_eq!(current.today_plan.len(), 1);
    assert_eq!(
        current
            .completed_today
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![completed_elsewhere.id.as_str()]
    );
    assert!(!current.completed_today[0].completed_at.is_empty());

    WorkItemService::transition(&mut database, &planned.id, WorkItemAction::Complete)
        .expect("完成计划内工作");
    let after = snapshot(&database);
    assert_eq!(after.completed_today.len(), 2);
    assert!(after.pending_work_items.is_empty());
}

#[test]
fn plans_pins_focus_and_logs_all_persist_across_reopen() {
    let (_dir, paths, mut database) = open("m2-persistence");
    let date = today();
    let first = create_scored_item(&mut database, "持久化虚构甲", Some(5), Some(4));
    let second = create_scored_item(&mut database, "持久化虚构乙", Some(3), Some(3));
    let upcoming_date = snapshot(&database).upcoming_days[2].date.clone();
    plan(&mut database, &first.id, &date);
    plan(&mut database, &second.id, &date);
    plan(&mut database, &first.id, &upcoming_date);
    DailyWorkService::pin_work_item(&mut database, &first.id).expect("置顶甲");
    DailyWorkService::pin_work_item(&mut database, &second.id).expect("置顶乙");
    DailyWorkService::reorder_pinned_work_items(
        &mut database,
        &[second.id.clone(), first.id.clone()],
    )
    .expect("交换置顶顺序");
    DailyWorkService::set_focus_work_item(&mut database, &second.id).expect("开始乙");
    let log = DailyWorkService::append_work_log(
        &mut database,
        &WorkLogDraft {
            work_item_id: second.id.clone(),
            what_done: "持久化虚构进度".to_string(),
            current_progress: Some("完成一半".to_string()),
            problem: None,
            solution: None,
            next_step: None,
        },
    )
    .expect("记录进度");

    drop(database);
    let database = Database::initialize(&paths).expect("重开数据库");
    let reopened = snapshot(&database);
    assert_eq!(reopened.business_date, date);
    assert_eq!(
        plan_titles(&reopened.today_plan),
        vec!["持久化虚构甲", "持久化虚构乙"]
    );
    assert_eq!(
        plan_titles(&reopened.plan_items_for_date(&upcoming_date)),
        vec!["持久化虚构甲"]
    );
    assert_eq!(
        reopened
            .global_priority
            .iter()
            .filter(|item| item.is_pinned)
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![second.id.as_str(), first.id.as_str()]
    );
    assert_eq!(reopened.current_work_id(), Some(second.id.as_str()));
    assert_eq!(
        reopened
            .current_work
            .as_ref()
            .expect("当前工作")
            .lifecycle_status,
        WORK_ITEM_STATUS_IN_PROGRESS
    );
    let logs = DailyWorkService::list_work_logs(&database, &second.id).expect("读取进度");
    assert_eq!(logs, vec![log.clone()]);
    assert_eq!(
        history_events(&database, &second.id),
        vec![WORK_ITEM_EVENT_PLANNED, WORK_ITEM_EVENT_STARTED]
    );
}
