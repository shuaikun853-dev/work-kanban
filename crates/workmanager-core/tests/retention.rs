//! M5-02 工作档案与历史数据清理测试。
//!
//! 覆盖：三个日历月到期边界（到期当天即到期）、未完成/进行中永不清理、预览与执行范围一致、
//! 事务内失败完整回滚、清理后保留一年内的日报快照仍能还原标题/项目/结果/事项标识，
//! 以及附件原始文件在整个清理过程中保持存在且内容不变。

mod support;

use std::fs;

use chrono::{Days, Months, NaiveDate};
use support::{
    TestDir, business_datetime_utc, business_noon_utc, count, file_sha256, insert_daily_plan,
    insert_daily_review, insert_focus_event, insert_plan_item, insert_review_item,
    insert_status_event, insert_work_item, insert_work_log,
};
use workmanager_core::{Database, PortablePaths, RetentionService};

const DUE_ITEM: &str = "9a000000-0000-4000-8000-000000000001";
const FRESH_ITEM: &str = "9a000000-0000-4000-8000-000000000002";
const OPEN_ITEM: &str = "9a000000-0000-4000-8000-000000000003";
const ABANDONED_ITEM: &str = "9a000000-0000-4000-8000-000000000004";
const RESTORED_ITEM: &str = "9a000000-0000-4000-8000-000000000005";

fn today() -> NaiveDate {
    workmanager_core::today()
}

fn months_before(months: u32) -> NaiveDate {
    today()
        .checked_sub_months(Months::new(months))
        .expect("日期可计算")
}

fn day_text(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn prepare(paths: &PortablePaths) -> Database {
    let database = Database::initialize(paths).expect("初始化测试数据库");
    database
}

/// 到期事项：完成于 3 个日历月前的同一业务日期，并带日志、子任务、附件和状态历史。
fn seed_due_item(database: &Database, attachment_path: &str) -> NaiveDate {
    let entered = months_before(3);
    let connection = database.connection();
    insert_work_item(
        connection,
        DUE_ITEM,
        None,
        "虚构到期已完成工作",
        "completed",
        &business_noon_utc(entered),
        &business_noon_utc(entered),
    );
    insert_status_event(
        connection,
        "9a000000-0000-4000-8000-0000000000a1",
        DUE_ITEM,
        "started",
        "not_started",
        "in_progress",
        &business_noon_utc(entered),
    );
    insert_status_event(
        connection,
        "9a000000-0000-4000-8000-0000000000a2",
        DUE_ITEM,
        "completed",
        "in_progress",
        "completed",
        &business_noon_utc(entered),
    );
    insert_work_log(
        connection,
        "9a000000-0000-4000-8000-0000000000b1",
        DUE_ITEM,
        &day_text(months_before(1)),
        "虚构到期前进度",
    );
    connection
        .execute(
            "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) \
             VALUES ('9a000000-0000-4000-8000-0000000000c1', ?1, '虚构到期子任务', 0, 1)",
            [DUE_ITEM],
        )
        .expect("写入子任务");
    connection
        .execute(
            "INSERT INTO attachments (id, work_item_id, original_path, display_name, added_at) \
             VALUES ('9a000000-0000-4000-8000-0000000000d1', ?1, ?2, '虚构到期附件.txt', \
                     '2026-01-01T00:00:00.000Z')",
            rusqlite::params![DUE_ITEM, attachment_path],
        )
        .expect("写入附件关联");
    entered
}

#[test]
fn preview_applies_calendar_month_boundary_and_keeps_open_work() {
    let dir = TestDir::new("m5-retention-preview");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);

    // 到期：正好 3 个日历月前完成，到期日当天即视为到期。
    let due_entered = seed_due_item(
        &database,
        &dir.join("虚构到期附件.txt").display().to_string(),
    );
    // 未到期：2 个日历月前完成。
    let fresh_entered = months_before(2);
    // 已放弃满 4 个日历月：到期。
    let abandoned_entered = months_before(4);
    {
        let connection = database.connection();
        insert_work_item(
            connection,
            FRESH_ITEM,
            None,
            "虚构尚未到期工作",
            "completed",
            &business_noon_utc(fresh_entered),
            &business_noon_utc(fresh_entered),
        );
        insert_status_event(
            connection,
            "9a000000-0000-4000-8000-0000000000a3",
            FRESH_ITEM,
            "completed",
            "in_progress",
            "completed",
            &business_noon_utc(fresh_entered),
        );
        insert_work_item(
            connection,
            OPEN_ITEM,
            None,
            "虚构长期保留进行中工作",
            "in_progress",
            "2025-01-01T00:00:00.000Z",
            "2025-01-01T00:00:00.000Z",
        );
        insert_work_item(
            connection,
            ABANDONED_ITEM,
            None,
            "虚构到期已放弃工作",
            "abandoned",
            &business_noon_utc(abandoned_entered),
            &business_noon_utc(abandoned_entered),
        );
        insert_status_event(
            connection,
            "9a000000-0000-4000-8000-0000000000a4",
            ABANDONED_ITEM,
            "abandoned",
            "pending",
            "abandoned",
            &business_noon_utc(abandoned_entered),
        );
    }

    let preview = RetentionService::preview(&mut database).expect("生成清理预览");
    assert_eq!(preview.retention_months, 3);
    assert_eq!(preview.previewed_on, day_text(today()));
    assert_eq!(preview.daily_cutoff, day_text(months_before(12)));

    let mut ids: Vec<&str> = preview
        .work_items
        .iter()
        .map(|item| item.id.as_str())
        .collect();
    ids.sort();
    assert_eq!(ids, vec![DUE_ITEM, ABANDONED_ITEM]);
    let due = preview
        .work_items
        .iter()
        .find(|item| item.id == DUE_ITEM)
        .expect("到期事项");
    assert_eq!(due.entered_on, day_text(due_entered));
    assert_eq!(due.due_on, day_text(today()), "到期日当天即视为到期");
    assert_eq!(due.lifecycle_status, "completed");
    assert_eq!(preview.counts.work_items, 2);
    assert_eq!(preview.counts.work_logs, 1);
    assert_eq!(preview.counts.attachments, 1);
    assert_eq!(preview.counts.subtasks, 1);
}

#[test]
fn execute_deletes_archive_and_expired_daily_data_but_keeps_original_files() {
    let dir = TestDir::new("m5-retention-execute");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);

    let attachment = dir.join("虚构到期附件.txt");
    fs::write(
        &attachment,
        b"fictional attachment that must survive cleanup",
    )
    .expect("写入虚构附件");
    let attachment_hash = file_sha256(&attachment).expect("附件哈希");
    seed_due_item(&database, &attachment.display().to_string());

    let plan_date = day_text(months_before(1));
    let old_date = day_text(months_before(12));
    let kept_date = day_text(
        months_before(12)
            .checked_add_days(chrono::Days::new(1))
            .expect("日期可计算"),
    );
    let open_plan_date = day_text(months_before(2));
    {
        let connection = database.connection();
        insert_work_item(
            connection,
            OPEN_ITEM,
            None,
            "虚构长期保留进行中工作",
            "in_progress",
            &business_noon_utc(months_before(6)),
            &business_noon_utc(months_before(6)),
        );
        insert_daily_plan(
            connection,
            "9a000000-0000-4000-8000-0000000000e1",
            &plan_date,
        );
        insert_plan_item(
            connection,
            "9a000000-0000-4000-8000-0000000000e2",
            "9a000000-0000-4000-8000-0000000000e1",
            DUE_ITEM,
            "虚构到期已完成工作（计划时标题）",
            1,
        );
        insert_daily_review(connection, &plan_date, "completed");
        insert_review_item(
            connection,
            "9a000000-0000-4000-8000-0000000000e3",
            &plan_date,
            DUE_ITEM,
            "虚构到期已完成工作（复盘时标题）",
            "completed",
            1,
        );
        insert_daily_plan(
            connection,
            "9a000000-0000-4000-8000-0000000000e4",
            &old_date,
        );
        insert_daily_plan(
            connection,
            "9a000000-0000-4000-8000-0000000000e5",
            &kept_date,
        );
        insert_daily_plan(
            connection,
            "9a000000-0000-4000-8000-0000000000e6",
            &open_plan_date,
        );
        insert_plan_item(
            connection,
            "9a000000-0000-4000-8000-0000000000e7",
            "9a000000-0000-4000-8000-0000000000e6",
            OPEN_ITEM,
            "虚构长期保留进行中工作（计划时标题）",
            1,
        );
        connection
            .execute(
                "INSERT INTO daily_report_snapshots \
                     (work_date, review_status, summary_json, generated_at, updated_at) \
                 VALUES (?1, 'completed', '{\"workDate\":\"旧快照\"}', \
                         '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [&old_date],
            )
            .expect("写入到期旧快照");
        connection
            .execute(
                "INSERT INTO daily_report_snapshots \
                     (work_date, review_status, summary_json, generated_at, updated_at) \
                 VALUES (?1, 'completed', '{\"workDate\":\"保留快照\"}', \
                         '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [&kept_date],
            )
            .expect("写入保留快照");
    }

    let preview = RetentionService::preview(&mut database).expect("生成清理预览");
    let ids: Vec<String> = preview
        .work_items
        .iter()
        .map(|item| item.id.clone())
        .collect();
    assert_eq!(ids, vec![DUE_ITEM.to_string()]);

    let result =
        RetentionService::execute(&mut database, &preview.previewed_on, &ids).expect("执行清理");
    assert_eq!(result.deleted.work_items, 1);
    assert_eq!(result.deleted.work_logs, 1);
    assert_eq!(result.deleted.attachments, 1);
    assert_eq!(result.deleted.subtasks, 1);
    assert_eq!(result.deleted.history_events, 2);
    assert!(
        result.deleted.daily_plans >= 1,
        "超过一年的每日计划必须清理"
    );
    assert!(result.deleted.report_snapshots >= 1);
    assert_eq!(result.daily_cutoff, day_text(months_before(12)));

    // 档案与详细日志删除；一年内的计划/复盘快照保留并已刷新。
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&DUE_ITEM],
        ),
        0
    );
    assert_eq!(
        count(database.connection(), "SELECT count(*) FROM work_logs", &[],),
        0
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM attachments",
            &[]
        ),
        0
    );
    assert_eq!(
        count(database.connection(), "SELECT count(*) FROM subtasks", &[]),
        0
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&OPEN_ITEM],
        ),
        1,
        "进行中工作必须长期保留"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_plan_items WHERE id = ?1",
            &[&"9a000000-0000-4000-8000-0000000000e2"],
        ),
        1,
        "一年内的计划行必须保留为历史快照"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_plan_items \
             WHERE id = '9a000000-0000-4000-8000-0000000000e2' \
               AND work_item_id IS NULL \
               AND work_title_snapshot = '虚构到期已完成工作（计划时标题）'",
            &[],
        ),
        1,
        "计划行必须保留标题快照且解除已删除事项的关联"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_plans WHERE work_date = ?1",
            &[&old_date],
        ),
        0,
        "超过一年的每日计划必须清理"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_report_snapshots WHERE work_date = ?1",
            &[&old_date],
        ),
        0,
        "超过一年的日报快照必须清理"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_plans WHERE work_date = ?1",
            &[&kept_date],
        ),
        1,
        "未到一年的每日计划必须保留"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_report_snapshots WHERE work_date = ?1",
            &[&kept_date],
        ),
        1,
        "未到一年的日报快照必须保留"
    );

    // 一年内的日报快照仍能还原事项标识、标题、项目和执行结果。
    let summary: String = database
        .connection()
        .query_row(
            "SELECT summary_json FROM daily_report_snapshots WHERE work_date = ?1",
            [&plan_date],
            |row| row.get(0),
        )
        .expect("读取刷新后的日报快照");
    assert!(summary.contains(DUE_ITEM), "快照必须保留稳定事项标识");
    assert!(
        summary.contains("虚构到期已完成工作"),
        "快照必须保留历史标题"
    );
    assert!(summary.contains("completed"), "快照必须保留执行结果");

    // 附件原始文件必须仍然存在且内容不变。
    assert!(attachment.is_file(), "清理不得删除磁盘原始附件");
    assert_eq!(
        file_sha256(&attachment).expect("清理后附件哈希"),
        attachment_hash
    );
}

#[test]
fn stale_preview_or_changed_scope_is_rejected_without_deleting_anything() {
    let dir = TestDir::new("m5-retention-scope");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    seed_due_item(
        &database,
        &dir.join("虚构到期附件.txt").display().to_string(),
    );

    let preview = RetentionService::preview(&mut database).expect("预览");
    let ids: Vec<String> = preview
        .work_items
        .iter()
        .map(|item| item.id.clone())
        .collect();

    let stale =
        RetentionService::execute(&mut database, "2000-01-01", &ids).expect_err("过期预览必须拒绝");
    assert_eq!(stale.code(), "cleanup-preview-stale");
    let mismatch = RetentionService::execute(&mut database, &preview.previewed_on, &[])
        .expect_err("范围不一致必须拒绝");
    assert_eq!(mismatch.code(), "cleanup-preview-mismatch");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&DUE_ITEM],
        ),
        1,
        "被拒绝的执行不得删除任何档案"
    );
    assert_eq!(
        count(database.connection(), "SELECT count(*) FROM work_logs", &[]),
        1
    );
}

#[test]
fn enforce_policy_removes_due_archives_without_a_manual_preview() {
    let dir = TestDir::new("m5-retention-policy");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    seed_due_item(
        &database,
        &dir.join("虚构到期附件.txt").display().to_string(),
    );

    let result = RetentionService::enforce_policy(&mut database).expect("按规则立即清理");
    assert_eq!(result.deleted.work_items, 1);
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&DUE_ITEM],
        ),
        0
    );
}

#[test]
fn expired_history_is_not_regenerated_after_cleanup() {
    let dir = TestDir::new("m5-retention-no-regenerate");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    seed_due_item(
        &database,
        &dir.join("虚构到期附件.txt").display().to_string(),
    );

    let old_date = day_text(months_before(12));
    let old_entered = months_before(13);
    {
        let connection = database.connection();
        // 一年前的计划、复盘与快照：到期后必须被清理。
        insert_daily_plan(
            connection,
            "9b000000-0000-4000-8000-0000000000e1",
            &old_date,
        );
        insert_plan_item(
            connection,
            "9b000000-0000-4000-8000-0000000000e2",
            "9b000000-0000-4000-8000-0000000000e1",
            DUE_ITEM,
            "虚构一年前计划标题",
            1,
        );
        insert_daily_review(connection, &old_date, "completed");
        insert_review_item(
            connection,
            "9b000000-0000-4000-8000-0000000000e3",
            &old_date,
            DUE_ITEM,
            "虚构一年前复盘标题",
            "completed",
            1,
        );
        connection
            .execute(
                "INSERT INTO daily_report_snapshots \
                     (work_date, review_status, summary_json, generated_at, updated_at) \
                 VALUES (?1, 'completed', '{\"workDate\":\"一年前旧快照\"}', \
                         '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [&old_date],
            )
            .expect("写入一年前快照");

        // 已恢复事项保留 13 个月前的完成历史；不能在过期日期重新生成日报。
        insert_work_item(
            connection,
            RESTORED_ITEM,
            None,
            "虚构已恢复事项",
            "pending",
            &business_noon_utc(old_entered),
            &business_noon_utc(old_entered),
        );
        insert_status_event(
            connection,
            "9b000000-0000-4000-8000-0000000000a1",
            RESTORED_ITEM,
            "completed",
            "in_progress",
            "completed",
            &business_noon_utc(old_entered),
        );
        insert_status_event(
            connection,
            "9b000000-0000-4000-8000-0000000000a2",
            RESTORED_ITEM,
            "restored",
            "completed",
            "pending",
            &business_noon_utc(months_before(12)),
        );
    }

    let preview = RetentionService::preview(&mut database).expect("预览");
    let ids: Vec<String> = preview
        .work_items
        .iter()
        .map(|item| item.id.clone())
        .collect();
    RetentionService::execute(&mut database, &preview.previewed_on, &ids).expect("清理");

    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_report_snapshots WHERE work_date = ?1",
            &[&old_date],
        ),
        0,
        "一年前的快照必须被清理"
    );

    // 重启/刷新会执行 backfill：过期日期不得因已恢复事项的完成历史重新生成日报。
    let generated = workmanager_core::ReportsService::backfill(&mut database).expect("补齐日报");
    assert_eq!(generated, 0, "过期日期不得重新生成日报");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM daily_report_snapshots WHERE work_date = ?1",
            &[&old_date],
        ),
        0,
        "过期日期清理后不得重新出现"
    );
    let report =
        workmanager_core::ReportsService::daily(&mut database, &old_date).expect("读取过期日报");
    assert!(report.items.is_empty());
    assert_eq!(report.planned_count, 0);
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&RESTORED_ITEM],
        ),
        1,
        "已恢复事项本身必须保留"
    );
}

#[test]
fn latest_status_entry_is_chosen_by_write_order_not_occurred_at() {
    let dir = TestDir::new("m5-retention-write-order");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);

    // 系统时钟回拨：第一次完成事件的 occurred_at 更晚，但第二次完成事件写入顺序更大。
    // 进入当前状态的时刻必须取写入顺序最新的事件（M5-A01）。
    let first_written_later = months_before(1);
    let second_written_earlier = months_before(4);
    {
        let connection = database.connection();
        insert_work_item(
            connection,
            DUE_ITEM,
            None,
            "虚构时钟回拨已完成工作",
            "completed",
            &business_noon_utc(second_written_earlier),
            &business_noon_utc(second_written_earlier),
        );
        insert_status_event(
            connection,
            "9a000000-0000-4000-8000-0000000000a5",
            DUE_ITEM,
            "completed",
            "in_progress",
            "completed",
            &business_noon_utc(first_written_later),
        );
        insert_status_event(
            connection,
            "9a000000-0000-4000-8000-0000000000a6",
            DUE_ITEM,
            "completed",
            "in_progress",
            "completed",
            &business_noon_utc(second_written_earlier),
        );
    }

    let preview = RetentionService::preview(&mut database).expect("生成清理预览");
    let due = preview
        .work_items
        .iter()
        .find(|item| item.id == DUE_ITEM)
        .expect("写入顺序最新的完成事件已到期，事项必须进入清理范围");
    assert_eq!(
        due.entered_on,
        day_text(second_written_earlier),
        "进入状态日期必须取 write_order 最大的完成事件，而不是 occurred_at 最大值"
    );
    assert_eq!(
        due.due_on,
        day_text(
            second_written_earlier
                .checked_add_months(Months::new(3))
                .expect("日期可计算")
        )
    );
}

#[test]
fn one_year_boundary_is_the_next_business_midnight_and_preview_matches_deletion() {
    let dir = TestDir::new("m5-retention-year-boundary");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    let cutoff = months_before(12);
    let day_before = cutoff.checked_sub_days(Days::new(1)).expect("日期可计算");
    let day_after = cutoff.checked_add_days(Days::new(1)).expect("日期可计算");
    {
        let connection = database.connection();
        insert_work_item(
            connection,
            OPEN_ITEM,
            None,
            "虚构长期保留进行中工作",
            "in_progress",
            &business_noon_utc(months_before(6)),
            &business_noon_utc(months_before(6)),
        );
        for (index, occurred_at) in [
            // 到期日前一天：同样早于一年保留期，必须删除。
            business_datetime_utc(day_before, 23, 59, 59, 999),
            // 到期业务日期当天：零点、中午、最后一刻都属于到期日。
            business_datetime_utc(cutoff, 0, 0, 0, 0),
            business_datetime_utc(cutoff, 12, 0, 0, 0),
            business_datetime_utc(cutoff, 23, 59, 59, 999),
            // 到期业务日期的次日零点：保留。
            business_datetime_utc(day_after, 0, 0, 0, 0),
        ]
        .into_iter()
        .enumerate()
        {
            insert_focus_event(
                connection,
                &format!("9a000000-0000-4000-8000-0000000001{index:02}"),
                "ended",
                Some(OPEN_ITEM),
                None,
                &occurred_at,
            );
        }
    }

    let preview = RetentionService::preview(&mut database).expect("生成清理预览");
    assert_eq!(preview.daily_cutoff, day_text(cutoff));
    assert_eq!(
        preview.counts.expired_focus_events, 4,
        "到期日次零点之前的执行事件全部到期"
    );

    let result =
        RetentionService::execute(&mut database, &preview.previewed_on, &[]).expect("执行清理");
    assert_eq!(
        result.deleted.expired_focus_events, preview.counts.expired_focus_events,
        "预览数量与实际删除数量必须使用同一个边界"
    );

    let remaining: Vec<String> = database
        .connection()
        .prepare("SELECT id FROM focus_switch_events ORDER BY id")
        .expect("准备读取剩余执行事件")
        .query_map([], |row| row.get(0))
        .expect("查询剩余执行事件")
        .collect::<Result<_, _>>()
        .expect("收集剩余执行事件");
    assert_eq!(
        remaining,
        vec!["9a000000-0000-4000-8000-000000000104".to_string()],
        "只有到期业务日期次日零点的执行事件保留"
    );
}

#[test]
fn abandoned_item_without_a_daily_snapshot_can_still_be_cleaned() {
    let dir = TestDir::new("m5-retention-abandoned");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    let entered = months_before(3);
    {
        let connection = database.connection();
        insert_work_item(
            connection,
            ABANDONED_ITEM,
            None,
            "虚构到期已放弃工作",
            "abandoned",
            &business_noon_utc(entered),
            &business_noon_utc(entered),
        );
        insert_status_event(
            connection,
            "9c000000-0000-4000-8000-0000000000a1",
            ABANDONED_ITEM,
            "abandoned",
            "pending",
            "abandoned",
            &business_noon_utc(entered),
        );
    }

    let preview = RetentionService::preview(&mut database).expect("预览");
    assert_eq!(
        preview
            .work_items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![ABANDONED_ITEM]
    );
    assert_eq!(
        preview.snapshot_dates, 0,
        "已放弃状态没有日报完成事实，不应要求该日期存在快照"
    );
    RetentionService::execute(
        &mut database,
        &preview.previewed_on,
        &[ABANDONED_ITEM.to_string()],
    )
    .expect("没有快照的已放弃档案也必须可以清理");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&ABANDONED_ITEM],
        ),
        0
    );
}

#[test]
fn execution_events_survive_archive_cleanup_and_follow_their_own_one_year_rule() {
    let dir = TestDir::new("m5-retention-focus-events");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    seed_due_item(
        &database,
        &dir.join("虚构到期附件.txt").display().to_string(),
    );

    let recent = business_noon_utc(today());
    let expired = business_noon_utc(months_before(13));
    let recent_ids = [
        "9a000000-0000-4000-8000-0000000000f1",
        "9a000000-0000-4000-8000-0000000000f2",
    ];
    let expired_id = "9a000000-0000-4000-8000-0000000000f3";
    let recent_write_orders: Vec<i64> = {
        let connection = database.connection();
        // 与到期档案关联、但未满一年的执行事件必须独立保留。
        insert_focus_event(
            connection,
            recent_ids[0],
            "started",
            None,
            Some(DUE_ITEM),
            &recent,
        );
        insert_focus_event(
            connection,
            recent_ids[1],
            "ended",
            Some(DUE_ITEM),
            None,
            &recent,
        );
        // 已满一年的执行事件按自己的保留规则删除。
        insert_focus_event(
            connection,
            expired_id,
            "ended",
            Some(DUE_ITEM),
            None,
            &expired,
        );
        recent_ids
            .iter()
            .map(|id| {
                connection
                    .query_row(
                        "SELECT write_order FROM focus_switch_events WHERE id = ?1",
                        [id],
                        |row| row.get(0),
                    )
                    .expect("读取执行事件写入顺序")
            })
            .collect()
    };

    let preview = RetentionService::preview(&mut database).expect("生成清理预览");
    assert_eq!(preview.counts.expired_focus_events, 1);
    let ids: Vec<String> = preview
        .work_items
        .iter()
        .map(|item| item.id.clone())
        .collect();
    assert_eq!(ids, vec![DUE_ITEM.to_string()]);

    let result =
        RetentionService::execute(&mut database, &preview.previewed_on, &ids).expect("执行清理");
    assert_eq!(result.deleted.work_items, 1);
    assert_eq!(
        result.deleted.expired_focus_events, 1,
        "一年前的执行事件仍按一年保留规则删除"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM focus_switch_events WHERE id = ?1",
            &[&expired_id],
        ),
        0,
        "超过一年的执行事件必须删除"
    );

    // 工作档案删除不得级联删除未满一年的执行事件，原始事项 ID 仍可追溯来源。
    for (index, id) in recent_ids.iter().enumerate() {
        let (event_type, from_id, to_id, occurred_at, write_order): (
            String,
            Option<String>,
            Option<String>,
            String,
            i64,
        ) = database
            .connection()
            .query_row(
                "SELECT event_type, from_work_item_id, to_work_item_id, occurred_at, write_order \
                 FROM focus_switch_events WHERE id = ?1",
                [id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .expect("未满一年的执行事件必须保留");
        assert_eq!(event_type, if index == 0 { "started" } else { "ended" });
        assert!(from_id.is_none() || from_id.as_deref() == Some(DUE_ITEM));
        assert!(to_id.is_none() || to_id.as_deref() == Some(DUE_ITEM));
        assert!(
            from_id.as_deref() == Some(DUE_ITEM) || to_id.as_deref() == Some(DUE_ITEM),
            "执行事件必须保留原始工作事项 ID"
        );
        assert_eq!(occurred_at, recent);
        assert_eq!(
            write_order, recent_write_orders[index],
            "执行事件的 write_order 不得因档案清理改变"
        );
    }

    database.check_foreign_keys().expect("清理后外键检查");
    let health = database.health_report().expect("清理后完整性");
    assert_eq!(health.integrity_check, "ok");
}

#[test]
fn failure_inside_the_transaction_rolls_back_the_whole_cleanup() {
    let dir = TestDir::new("m5-retention-rollback");
    let paths = dir.release_paths();
    let mut database = prepare(&paths);
    seed_due_item(
        &database,
        &dir.join("虚构到期附件.txt").display().to_string(),
    );

    // 用触发器注入删除失败：工作档案删除阶段报错，整个清理事务必须回滚。
    database
        .connection()
        .execute_batch(
            "CREATE TRIGGER m5_fail_delete BEFORE DELETE ON work_items \
             BEGIN SELECT RAISE(ABORT, 'injected cleanup failure'); END;",
        )
        .expect("创建故障注入触发器");

    let preview = RetentionService::preview(&mut database).expect("预览");
    let ids: Vec<String> = preview
        .work_items
        .iter()
        .map(|item| item.id.clone())
        .collect();
    let error = RetentionService::execute(&mut database, &preview.previewed_on, &ids)
        .expect_err("注入的删除失败必须让清理失败");
    assert_eq!(error.code(), "database-sqlite-error");

    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&DUE_ITEM],
        ),
        1,
        "失败后工作档案必须完整保留"
    );
    assert_eq!(
        count(database.connection(), "SELECT count(*) FROM work_logs", &[]),
        1,
        "失败后详细日志必须完整保留"
    );
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM attachments",
            &[]
        ),
        1,
        "失败后附件关联必须完整保留"
    );
    database.check_foreign_keys().expect("回滚后外键一致");
    let health = database.health_report().expect("回滚后完整");
    assert_eq!(health.integrity_check, "ok");

    // 移除故障注入后，同一预览范围可以完成清理。
    database
        .connection()
        .execute_batch("DROP TRIGGER m5_fail_delete")
        .expect("移除故障注入触发器");
    RetentionService::execute(&mut database, &preview.previewed_on, &ids).expect("重试清理成功");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM work_items WHERE id = ?1",
            &[&DUE_ITEM],
        ),
        0
    );
}
