//! M4 历史查询、日报、周报与月报集成测试。
//!
//! 覆盖：日报逐项结果与复盘状态、重复生成只保留一份、改名/档案清理后仍按原记录展示、
//! 周报/月报四项口径分开统计、自然周与自然月边界、同名不同 ID 分别计数、四种历史查询维度、
//! 以及 schema 12 旧库按真实计划和复盘数据补齐历史日报。

mod support;

use rusqlite::params;
use support::TestDir;
use uuid::Uuid;
use workmanager_core::daily_review::DailyReviewService;
use workmanager_core::reports::{HistoryQuery, PERIOD_MONTH, PERIOD_WEEK, ReportsService};
use workmanager_core::{
    CalendarService, Database, PortablePaths, Project, ProjectService, ReviewSnapshot, WorkItem,
    WorkItemAction, WorkItemService,
};

fn open(label: &str) -> (TestDir, PortablePaths, Database) {
    let dir = TestDir::new(label);
    let paths = dir.release_paths();
    let mut database = Database::initialize(&paths).expect("初始化测试数据库");
    CalendarService::import_builtin(&mut database).expect("导入内置官方日历");
    (dir, paths, database)
}

fn date(raw: &str) -> chrono::NaiveDate {
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").expect("测试日期")
}

fn create_item(database: &mut Database, title: &str, project_id: Option<&str>) -> WorkItem {
    WorkItemService::create(database, title, project_id).expect("创建工作事项")
}

fn create_project(database: &mut Database, name: &str) -> Project {
    ProjectService::create(database, name).expect("创建项目")
}

/// 直接写入某日计划行（历史日期不能通过 M2 服务安排）。
fn seed_plan(database: &Database, work_date: &str, items: &[(&WorkItem, &str)]) {
    let plan_id = Uuid::new_v4().to_string();
    let timestamp = "2026-11-01T00:00:00.000Z";
    database
        .connection()
        .execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![plan_id, work_date, timestamp],
        )
        .expect("写入计划");
    for (index, (item, title)) in items.iter().enumerate() {
        database
            .connection()
            .execute(
                "INSERT INTO daily_plan_items \
                     (id, daily_plan_id, work_item_id, project_id, work_title_snapshot, \
                      project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) \
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?7, 0)",
                params![
                    Uuid::new_v4().to_string(),
                    plan_id,
                    item.id,
                    item.project_id,
                    title,
                    (index + 1) as i64,
                    timestamp
                ],
            )
            .expect("写入计划项");
    }
}

fn seed_work_log(
    database: &Database,
    work_item_id: &str,
    work_date: &str,
    what_done: &str,
    current_progress: Option<&str>,
    next_step: Option<&str>,
) {
    database
        .connection()
        .execute(
            "INSERT INTO work_logs \
                 (id, work_item_id, work_date, what_done, current_progress, problem, solution, \
                  next_step, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, ?6, ?7)",
            params![
                Uuid::new_v4().to_string(),
                work_item_id,
                work_date,
                what_done,
                current_progress,
                next_step,
                "2026-11-01T00:00:00.000Z"
            ],
        )
        .expect("写入进度记录");
}

fn snapshot_as_of(database: &Database, today: &str) -> ReviewSnapshot {
    DailyReviewService::snapshot_as_of(database, date(today)).expect("读取复盘快照")
}

/// 走真实复盘服务：自动创建待复盘、开始、逐项确认并完成。
fn review_and_confirm(
    database: &mut Database,
    work_date: &str,
    today: &str,
    results: &[(&str, &str)],
) {
    assert!(
        DailyReviewService::ensure_due_review_as_of(database, date(today)).expect("创建待复盘")
    );
    DailyReviewService::start_review_as_of(database, work_date, date(today)).expect("开始复盘");
    let snapshot = snapshot_as_of(database, today);
    let review = snapshot.active_review.expect("存在进行中的复盘");
    assert_eq!(review.work_date, work_date);
    for (title, result) in results {
        let item = review
            .items
            .iter()
            .find(|item| item.title == *title)
            .unwrap_or_else(|| panic!("复盘缺少计划项：{title}"));
        DailyReviewService::confirm_item(database, &item.id, result).expect("确认复盘结果");
    }
    DailyReviewService::complete_review(database, work_date).expect("完成复盘");
}

fn daily_report(
    database: &mut Database,
    work_date: &str,
) -> workmanager_core::reports::DailyReport {
    ReportsService::daily(database, work_date).expect("读取日报")
}

#[test]
fn daily_report_separates_outcomes_and_keeps_a_single_snapshot() {
    let (_dir, _paths, mut database) = open("m4-daily-outcomes");
    let project = create_project(&mut database, "虚构报表项目");
    let item_a = create_item(&mut database, "虚构完成事项", Some(&project.id));
    let item_b = create_item(&mut database, "虚构推进事项", Some(&project.id));
    let item_c = create_item(&mut database, "虚构未执行事项", None);
    let work_date = "2026-11-24";
    seed_plan(
        &database,
        work_date,
        &[
            (&item_a, "虚构完成事项"),
            (&item_b, "虚构推进事项"),
            (&item_c, "虚构未执行事项"),
        ],
    );
    seed_work_log(
        &database,
        &item_a.id,
        work_date,
        "虚构做了什么",
        Some("虚构当前进度"),
        Some("虚构下一步"),
    );

    assert!(
        DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-11-25"))
            .expect("创建待复盘")
    );
    DailyReviewService::start_review_as_of(&mut database, work_date, date("2026-11-25"))
        .expect("开始复盘");
    let snapshot = snapshot_as_of(&database, "2026-11-25");
    let review = snapshot.active_review.expect("进行中的复盘");
    for (title, result) in [
        ("虚构完成事项", "completed"),
        ("虚构推进事项", "progressed"),
        ("虚构未执行事项", "not_executed"),
    ] {
        let item = review
            .items
            .iter()
            .find(|item| item.title == title)
            .expect("计划项");
        DailyReviewService::confirm_item(&mut database, &item.id, result).expect("确认结果");
    }
    DailyReviewService::add_unplanned_item(
        &mut database,
        work_date,
        "虚构计划外事项",
        Some(&project.id),
        "虚构补录进度",
        "completed",
    )
    .expect("补录计划外工作");
    DailyReviewService::complete_review(&mut database, work_date).expect("完成复盘");

    let report = daily_report(&mut database, work_date);
    assert_eq!(report.review_status, "completed");
    assert!(report.review_confirmed);
    assert!(!report.no_work_confirmed);
    assert_eq!(report.planned_count, 3);
    assert_eq!(
        report.completed_count, 2,
        "日报完成数量统计当天全部完成事项：计划内 1 项 + 计划外补录 1 项"
    );
    assert_eq!(report.progressed_count, 1);
    assert_eq!(report.not_executed_count, 1);
    assert_eq!(report.unplanned_count, 1);
    assert_eq!(report.unconfirmed_count, 0);
    assert_eq!(report.items.len(), 4);

    let completed = report
        .items
        .iter()
        .find(|item| item.title == "虚构完成事项")
        .expect("完成事项条目");
    assert_eq!(completed.result.as_deref(), Some("completed"));
    assert_eq!(completed.summary.as_deref(), Some("虚构当前进度"));
    assert_eq!(completed.next_step.as_deref(), Some("虚构下一步"));
    assert_eq!(completed.work_item_id.as_deref(), Some(item_a.id.as_str()));
    assert_eq!(completed.project_name.as_deref(), Some("虚构报表项目"));
    assert!(completed.lifecycle_completed);
    assert_eq!(
        report.completed_items.len(),
        2,
        "计划内与计划外完成事项都进入当天完成事实"
    );
    assert!(
        report
            .completed_items
            .iter()
            .any(|item| item.work_item_id == item_a.id)
    );

    let unplanned = report
        .items
        .iter()
        .find(|item| item.source == "unplanned")
        .expect("计划外条目");
    assert_eq!(unplanned.title, "虚构计划外事项");
    assert_eq!(unplanned.project_id.as_deref(), Some(project.id.as_str()));

    // 项目分布按快照项目分组，未归属项目单独一组。
    assert_eq!(report.project_distribution.len(), 2);
    let project_row = report
        .project_distribution
        .iter()
        .find(|row| row.project_id.as_deref() == Some(project.id.as_str()))
        .expect("项目分布行");
    assert_eq!(project_row.item_count, 3);

    // 同日重复生成只保留一份，条目内容与首次生成一致。
    let first_json: Vec<_> = report
        .items
        .iter()
        .map(|item| {
            (
                item.work_item_id.clone(),
                item.title.clone(),
                item.result.clone(),
                item.summary.clone(),
            )
        })
        .collect();
    let first_generated_at = report.generated_at.clone();
    let second = daily_report(&mut database, work_date);
    assert_eq!(second.generated_at, first_generated_at);
    let second_json: Vec<_> = second
        .items
        .iter()
        .map(|item| {
            (
                item.work_item_id.clone(),
                item.title.clone(),
                item.result.clone(),
                item.summary.clone(),
            )
        })
        .collect();
    assert_eq!(first_json, second_json);
    let rows: i64 = database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM daily_report_snapshots WHERE work_date = ?1",
            [work_date],
            |row| row.get(0),
        )
        .expect("日报行数");
    assert_eq!(rows, 1, "同一工作日只允许一份日报");

    // 计划外补录的完成事项也计入期间“最终完成工作数量”，且条目 completed 标记一致。
    let week = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("周报");
    assert_eq!(week.completed_work_item_count, 2);
    assert_eq!(
        week.items.iter().filter(|item| item.completed).count(),
        2,
        "计划内和计划外的完成事项都必须标记 completed"
    );
}

#[test]
fn unconfirmed_or_skipped_reviews_stay_unconfirmed_in_daily_report() {
    let (_dir, _paths, mut database) = open("m4-daily-unconfirmed");
    let item = create_item(&mut database, "虚构未确认事项", None);

    // 1. 只有计划、没有复盘：not_started。
    seed_plan(&database, "2026-11-23", &[(&item, "虚构未确认事项")]);
    let no_review = daily_report(&mut database, "2026-11-23");
    assert_eq!(no_review.review_status, "not_started");
    assert!(!no_review.review_confirmed);
    assert_eq!(no_review.completed_count, 0);
    assert!(no_review.completed_items.is_empty());
    assert!(!no_review.items[0].lifecycle_completed);
    assert_eq!(no_review.unconfirmed_count, 1);
    assert_eq!(no_review.items[0].result, None);

    // 2. 已创建待复盘但未开始：pending。
    assert!(
        DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-11-24"))
            .expect("创建待复盘")
    );
    let pending = daily_report(&mut database, "2026-11-23");
    assert_eq!(pending.review_status, "pending");
    assert!(!pending.review_confirmed);
    assert_eq!(pending.unconfirmed_count, 1);

    // 3. 整日跳过：skipped，结果仍未确认。
    DailyReviewService::skip_review(&mut database, "2026-11-23").expect("跳过复盘");
    let skipped = daily_report(&mut database, "2026-11-23");
    assert_eq!(skipped.review_status, "skipped");
    assert!(!skipped.review_confirmed);
    assert_eq!(skipped.unconfirmed_count, 1);

    // 4. “昨天没有工作”：完成复盘，计划项保留未执行结果。
    seed_plan(&database, "2026-11-24", &[(&item, "虚构未确认事项")]);
    assert!(
        DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-11-25"))
            .expect("创建待复盘")
    );
    DailyReviewService::start_review_as_of(&mut database, "2026-11-24", date("2026-11-25"))
        .expect("开始复盘");
    DailyReviewService::confirm_no_work(&mut database, "2026-11-24").expect("昨天没有工作");
    let no_work = daily_report(&mut database, "2026-11-24");
    assert_eq!(no_work.review_status, "completed");
    assert!(no_work.review_confirmed);
    assert!(no_work.no_work_confirmed);
    assert_eq!(no_work.not_executed_count, 1);
    assert_eq!(no_work.unconfirmed_count, 0);
}

#[test]
fn daily_report_freezes_titles_and_stable_ids_after_rename_and_archive_cleanup() {
    let (_dir, _paths, mut database) = open("m4-daily-freeze");
    let item = create_item(&mut database, "虚构旧标题", None);
    let work_date = "2026-11-24";
    seed_plan(&database, work_date, &[(&item, "虚构旧标题")]);
    assert!(
        DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-11-25"))
            .expect("创建待复盘")
    );
    DailyReviewService::start_review_as_of(&mut database, work_date, date("2026-11-25"))
        .expect("开始复盘");
    let snapshot = snapshot_as_of(&database, "2026-11-25");
    let review_item = snapshot.active_review.expect("复盘").items[0].id.clone();
    DailyReviewService::confirm_item(&mut database, &review_item, "progressed").expect("确认推进");
    DailyReviewService::complete_review(&mut database, work_date).expect("完成复盘");

    // 首次生成快照后才改名：历史记录仍使用当时标题。
    let first = daily_report(&mut database, work_date);
    assert_eq!(first.items[0].title, "虚构旧标题");
    WorkItemService::update(
        &mut database,
        &item.id,
        &workmanager_core::WorkItemUpdate {
            title: "虚构新标题".to_string(),
            project_id: None,
            importance: None,
            urgency: None,
            due_date: None,
            description: None,
            work_link: None,
        },
    )
    .expect("改名");
    let renamed = daily_report(&mut database, work_date);
    assert_eq!(
        renamed.items[0].title, "虚构旧标题",
        "历史标题不得被后续改名覆盖"
    );
    assert_eq!(
        renamed.items[0].work_item_id.as_deref(),
        Some(item.id.as_str()),
        "稳定事项 ID 必须保留"
    );

    // 写入进度后再次生成，摘要被快照保留。
    seed_work_log(
        &database,
        &item.id,
        work_date,
        "虚构清理前进度",
        Some("虚构清理前当前进度"),
        Some("虚构清理前下一步"),
    );
    let with_summary = daily_report(&mut database, work_date);
    assert_eq!(
        with_summary.items[0].summary.as_deref(),
        Some("虚构清理前当前进度")
    );

    // 模拟 M5 工作档案清理：删除 work_items 行，计划/复盘的外键变为 NULL。
    database
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", [&item.id])
        .expect("清理工作档案");
    let cleaned = daily_report(&mut database, work_date);
    assert_eq!(cleaned.items.len(), 1);
    assert_eq!(cleaned.items[0].title, "虚构旧标题");
    assert_eq!(
        cleaned.items[0].work_item_id.as_deref(),
        Some(item.id.as_str()),
        "清理后日报仍保留稳定事项 ID"
    );
    assert_eq!(
        cleaned.items[0].summary.as_deref(),
        Some("虚构清理前当前进度"),
        "清理后保留已生成的简要进度"
    );

    let history = ReportsService::history(
        &mut database,
        &HistoryQuery {
            from_date: Some(work_date.to_string()),
            to_date: Some(work_date.to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("清理后历史查询");
    assert_eq!(history.entries.len(), 1);
    assert_eq!(history.entries[0].title, "虚构旧标题");
    assert_eq!(
        history.entries[0].work_item_id.as_deref(),
        Some(item.id.as_str())
    );
}

#[test]
fn week_and_month_reports_publish_four_separate_counts() {
    let (_dir, _paths, mut database) = open("m4-period-four-counts");
    let item = create_item(&mut database, "虚构连续五天工作", None);
    let days = [
        "2026-11-23",
        "2026-11-24",
        "2026-11-25",
        "2026-11-26",
        "2026-11-27",
    ];
    let next_days = [
        "2026-11-24",
        "2026-11-25",
        "2026-11-26",
        "2026-11-27",
        "2026-11-30",
    ];
    for (index, (work_date, today)) in days.iter().zip(next_days.iter()).enumerate() {
        seed_plan(&database, work_date, &[(&item, "虚构连续五天工作")]);
        let result = if index == 4 {
            "completed"
        } else {
            "progressed"
        };
        review_and_confirm(
            &mut database,
            work_date,
            today,
            &[("虚构连续五天工作", result)],
        );
    }

    let week = ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-25").expect("周报");
    assert_eq!(week.from_date, "2026-11-23");
    assert_eq!(week.to_date, "2026-11-29");
    assert_eq!(week.unique_work_item_count, 1);
    assert_eq!(week.daily_plan_count, 5);
    assert_eq!(week.daily_execution_count, 5);
    assert_eq!(week.completed_work_item_count, 1);
    assert_eq!(week.days.len(), 5);
    assert_eq!(week.items.len(), 1);
    assert!(week.items[0].completed);
    assert_eq!(week.items[0].executed_count, 5);

    let month = ReportsService::period(&mut database, PERIOD_MONTH, "2026-11-10").expect("月报");
    assert_eq!(month.from_date, "2026-11-01");
    assert_eq!(month.to_date, "2026-11-30");
    assert_eq!(month.unique_work_item_count, 1);
    assert_eq!(month.daily_plan_count, 5);
    assert_eq!(month.daily_execution_count, 5);
    assert_eq!(month.completed_work_item_count, 1);
}

#[test]
fn natural_week_boundary_counts_each_day_once() {
    let (_dir, _paths, mut database) = open("m4-period-week-boundary");
    let item = create_item(&mut database, "虚构跨周工作", None);
    seed_plan(&database, "2026-11-27", &[(&item, "虚构跨周工作")]);
    review_and_confirm(
        &mut database,
        "2026-11-27",
        "2026-11-30",
        &[("虚构跨周工作", "progressed")],
    );
    seed_plan(&database, "2026-11-30", &[(&item, "虚构跨周工作")]);
    review_and_confirm(
        &mut database,
        "2026-11-30",
        "2026-12-01",
        &[("虚构跨周工作", "progressed")],
    );

    let first_week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-27").expect("上周");
    assert_eq!(first_week.from_date, "2026-11-23");
    assert_eq!(first_week.to_date, "2026-11-29");
    assert_eq!(first_week.unique_work_item_count, 1);
    assert_eq!(first_week.daily_plan_count, 1);
    assert_eq!(first_week.daily_execution_count, 1);
    assert_eq!(first_week.completed_work_item_count, 0);

    let second_week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-30").expect("本周");
    assert_eq!(second_week.from_date, "2026-11-30");
    assert_eq!(second_week.to_date, "2026-12-06");
    assert_eq!(second_week.unique_work_item_count, 1);
    assert_eq!(second_week.daily_plan_count, 1);
    assert_eq!(second_week.daily_execution_count, 1);
    assert_eq!(second_week.completed_work_item_count, 0);
}

#[test]
fn natural_month_boundary_counts_each_day_once() {
    let (_dir, _paths, mut database) = open("m4-period-month-boundary");
    let item = create_item(&mut database, "虚构跨月工作", None);
    seed_plan(&database, "2026-11-30", &[(&item, "虚构跨月工作")]);
    review_and_confirm(
        &mut database,
        "2026-11-30",
        "2026-12-01",
        &[("虚构跨月工作", "progressed")],
    );
    seed_plan(&database, "2026-12-01", &[(&item, "虚构跨月工作")]);
    review_and_confirm(
        &mut database,
        "2026-12-01",
        "2026-12-02",
        &[("虚构跨月工作", "progressed")],
    );

    let november =
        ReportsService::period(&mut database, PERIOD_MONTH, "2026-11-15").expect("11 月");
    assert_eq!(november.from_date, "2026-11-01");
    assert_eq!(november.to_date, "2026-11-30");
    assert_eq!(november.unique_work_item_count, 1);
    assert_eq!(november.daily_plan_count, 1);
    assert_eq!(november.daily_execution_count, 1);

    let december =
        ReportsService::period(&mut database, PERIOD_MONTH, "2026-12-15").expect("12 月");
    assert_eq!(december.from_date, "2026-12-01");
    assert_eq!(december.to_date, "2026-12-31");
    assert_eq!(december.unique_work_item_count, 1);
    assert_eq!(december.daily_plan_count, 1);
    assert_eq!(december.daily_execution_count, 1);
}

#[test]
fn same_title_with_different_ids_is_counted_separately() {
    let (_dir, _paths, mut database) = open("m4-period-same-title");
    let first = create_item(&mut database, "同名虚构工作", None);
    let second = create_item(&mut database, "同名虚构工作", None);
    assert_ne!(first.id, second.id);

    seed_plan(&database, "2026-12-02", &[(&first, "同名虚构工作")]);
    review_and_confirm(
        &mut database,
        "2026-12-02",
        "2026-12-03",
        &[("同名虚构工作", "completed")],
    );
    seed_plan(&database, "2026-12-03", &[(&second, "同名虚构工作")]);
    review_and_confirm(
        &mut database,
        "2026-12-03",
        "2026-12-04",
        &[("同名虚构工作", "completed")],
    );

    let week = ReportsService::period(&mut database, PERIOD_WEEK, "2026-12-03").expect("周报");
    assert_eq!(week.from_date, "2026-11-30");
    assert_eq!(week.to_date, "2026-12-06");
    assert_eq!(week.unique_work_item_count, 2, "同名不同 ID 必须分别计数");
    assert_eq!(week.daily_plan_count, 2);
    assert_eq!(week.daily_execution_count, 2);
    assert_eq!(week.completed_work_item_count, 2);
    assert_eq!(week.items.len(), 2);
    assert_ne!(week.items[0].work_item_id, week.items[1].work_item_id);
}

#[test]
fn history_query_supports_item_project_date_and_status_dimensions() {
    let (_dir, _paths, mut database) = open("m4-history-dimensions");
    let project_a = create_project(&mut database, "虚构历史项目甲");
    let project_b = create_project(&mut database, "虚构历史项目乙");
    let item_a = create_item(&mut database, "虚构历史事项甲", Some(&project_a.id));
    let item_b = create_item(&mut database, "虚构历史事项乙", Some(&project_a.id));
    let item_c = create_item(&mut database, "虚构历史事项丙", Some(&project_b.id));

    seed_plan(
        &database,
        "2026-11-24",
        &[(&item_a, "虚构历史事项甲"), (&item_b, "虚构历史事项乙")],
    );
    review_and_confirm(
        &mut database,
        "2026-11-24",
        "2026-11-25",
        &[
            ("虚构历史事项甲", "progressed"),
            ("虚构历史事项乙", "not_executed"),
        ],
    );
    seed_plan(&database, "2026-11-25", &[(&item_a, "虚构历史事项甲")]);
    review_and_confirm(
        &mut database,
        "2026-11-25",
        "2026-11-26",
        &[("虚构历史事项甲", "completed")],
    );
    seed_plan(&database, "2026-11-26", &[(&item_c, "虚构历史事项丙")]);
    review_and_confirm(
        &mut database,
        "2026-11-26",
        "2026-11-27",
        &[("虚构历史事项丙", "completed")],
    );
    seed_work_log(
        &database,
        &item_a.id,
        "2026-11-25",
        "虚构历史进度",
        Some("虚构历史当前进度"),
        None,
    );

    // 按事项：两条执行记录 + 该事项进度与状态历史。
    let by_item = ReportsService::history(
        &mut database,
        &HistoryQuery {
            work_item_id: Some(item_a.id.clone()),
            ..HistoryQuery::default()
        },
    )
    .expect("按事项查询");
    assert_eq!(by_item.work_items.len(), 1);
    assert_eq!(by_item.work_items[0].id, item_a.id);
    assert_eq!(by_item.entries.len(), 2);
    assert!(
        by_item
            .entries
            .iter()
            .all(|entry| entry.work_item_id.as_deref() == Some(&item_a.id))
    );
    assert!(
        by_item
            .entries
            .iter()
            .any(|entry| entry.result.as_deref() == Some("completed"))
    );
    assert_eq!(by_item.work_logs.len(), 1);
    assert_eq!(by_item.work_logs[0].what_done, "虚构历史进度");
    assert!(!by_item.status_history.is_empty());

    // 按项目：项目甲两项，项目乙一项。
    let by_project = ReportsService::history(
        &mut database,
        &HistoryQuery {
            project_id: Some(project_a.id.clone()),
            ..HistoryQuery::default()
        },
    )
    .expect("按项目查询");
    let project_item_ids: std::collections::HashSet<_> = by_project
        .work_items
        .iter()
        .map(|item| item.id.as_str())
        .collect();
    assert_eq!(project_item_ids.len(), 2);
    assert!(project_item_ids.contains(item_a.id.as_str()));
    assert!(project_item_ids.contains(item_b.id.as_str()));
    assert!(
        by_project
            .entries
            .iter()
            .all(|entry| entry.project_id.as_deref() == Some(&project_a.id))
    );

    // 按日期：只返回该日条目。
    let by_date = ReportsService::history(
        &mut database,
        &HistoryQuery {
            from_date: Some("2026-11-24".to_string()),
            to_date: Some("2026-11-24".to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("按日期查询");
    assert_eq!(by_date.entries.len(), 2);
    assert!(
        by_date
            .entries
            .iter()
            .all(|entry| entry.work_date == "2026-11-24")
    );

    // 按状态：已完成事项只有甲和丙，条目也只包含这两个 ID。
    let by_status = ReportsService::history(
        &mut database,
        &HistoryQuery {
            status: Some("completed".to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("按状态查询");
    assert_eq!(by_status.work_items.len(), 2);
    let status_ids: std::collections::HashSet<_> = by_status
        .work_items
        .iter()
        .map(|item| item.id.as_str())
        .collect();
    assert!(by_status.entries.iter().all(|entry| {
        entry
            .work_item_id
            .as_deref()
            .is_some_and(|id| status_ids.contains(id))
    }));
    assert!(
        by_status
            .entries
            .iter()
            .any(|entry| entry.result.as_deref() == Some("completed"))
    );
    assert!(
        by_status
            .entries
            .iter()
            .any(|entry| entry.result.as_deref() == Some("progressed")),
        "状态筛选返回的是该事项的完整执行历史，不按结果过滤"
    );

    // 日期范围颠倒时拒绝。
    let error = ReportsService::history(
        &mut database,
        &HistoryQuery {
            from_date: Some("2026-11-26".to_string()),
            to_date: Some("2026-11-24".to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect_err("倒置日期范围必须拒绝");
    assert_eq!(error.code(), "report-date-range-invalid");
}

#[test]
fn backfill_generates_missing_daily_reports_from_real_plan_and_review_rows() {
    let (_dir, _paths, mut database) = open("m4-backfill");
    let item = create_item(&mut database, "虚构补齐事项", None);
    seed_plan(&database, "2026-11-23", &[(&item, "虚构补齐事项")]);
    seed_plan(&database, "2026-11-24", &[(&item, "虚构补齐事项")]);
    // 通过真实复盘服务生成 11-23 的完整复盘；11-24 只有计划。
    review_and_confirm(
        &mut database,
        "2026-11-23",
        "2026-11-24",
        &[("虚构补齐事项", "progressed")],
    );

    let generated = ReportsService::backfill(&mut database).expect("补齐历史日报");
    assert_eq!(generated, 2, "两个有真实计划的日期都应补齐");
    let rows: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM daily_report_snapshots", [], |row| {
            row.get(0)
        })
        .expect("日报行数");
    assert_eq!(rows, 2);

    let first = daily_report(&mut database, "2026-11-23");
    assert_eq!(first.review_status, "completed");
    assert_eq!(first.progressed_count, 1);
    let second = daily_report(&mut database, "2026-11-24");
    assert_eq!(second.review_status, "not_started");
    assert_eq!(second.unconfirmed_count, 1);

    // 再次补齐不会重复写入或改写首次生成时间。
    let first_generated_at = first.generated_at.clone();
    let generated_again = ReportsService::backfill(&mut database).expect("再次补齐");
    assert_eq!(generated_again, 0);
    assert_eq!(
        daily_report(&mut database, "2026-11-23").generated_at,
        first_generated_at
    );
}

#[test]
fn history_work_items_lists_every_lifecycle_status() {
    let (_dir, _paths, mut database) = open("m4-history-options");
    let project = create_project(&mut database, "虚构选项项目");
    let pending = create_item(&mut database, "虚构待安排选项", Some(&project.id));
    let in_progress = create_item(&mut database, "虚构进行中选项", None);
    seed_plan(&database, "2026-11-24", &[(&in_progress, "虚构进行中选项")]);
    review_and_confirm(
        &mut database,
        "2026-11-24",
        "2026-11-25",
        &[("虚构进行中选项", "progressed")],
    );

    let items = ReportsService::history_work_items(&database).expect("历史筛选项");
    assert_eq!(items.len(), 2);
    let pending_row = items
        .iter()
        .find(|item| item.id == pending.id)
        .expect("待安排项");
    assert_eq!(pending_row.lifecycle_status.as_deref(), Some("pending"));
    assert_eq!(pending_row.project_name.as_deref(), Some("虚构选项项目"));
    let in_progress_row = items
        .iter()
        .find(|item| item.id == in_progress.id)
        .expect("进行中项");
    assert_eq!(
        in_progress_row.lifecycle_status.as_deref(),
        Some("in_progress")
    );
}

/// 直接写入一条 M1 生命周期完成事件，并同步当前状态（用于固定完成时刻的回归测试）。
fn seed_completion_event(database: &Database, work_item_id: &str, occurred_at: &str) {
    database
        .connection()
        .execute(
            "INSERT INTO work_item_history \
                 (id, work_item_id, event_type, old_status, new_status, occurred_at) \
             VALUES (?1, ?2, 'completed', 'pending', 'completed', ?3)",
            params![Uuid::new_v4().to_string(), work_item_id, occurred_at],
        )
        .expect("写入完成事件");
    database
        .connection()
        .execute(
            "UPDATE work_items SET lifecycle_status = 'completed', updated_at = ?2 WHERE id = ?1",
            params![work_item_id, occurred_at],
        )
        .expect("同步完成状态");
}

#[test]
fn period_and_history_refresh_after_review_without_opening_daily_page() {
    let (_dir, paths, mut database) = open("m4-refresh-review");
    let project = create_project(&mut database, "虚构刷新项目");
    let item = create_item(&mut database, "虚构刷新事项", Some(&project.id));
    let work_date = "2026-11-24";
    seed_plan(&database, work_date, &[(&item, "虚构刷新事项")]);

    // 先生成一份“复盘未确认”的日报快照。
    let first = daily_report(&mut database, work_date);
    assert_eq!(first.review_status, "not_started");
    assert_eq!(first.unconfirmed_count, 1);
    let first_generated_at = first.generated_at.clone();

    review_and_confirm(
        &mut database,
        work_date,
        "2026-11-25",
        &[("虚构刷新事项", "completed")],
    );

    // 不读取日报页面，直接查询周报和历史记录。
    let week = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("周报");
    assert_eq!(week.days.len(), 1);
    assert_eq!(week.days[0].review_status, "completed");
    assert!(week.days[0].review_confirmed);
    assert_eq!(week.days[0].completed_count, 1);
    assert_eq!(week.days[0].unconfirmed_count, 0);
    assert_eq!(week.daily_execution_count, 1);
    assert_eq!(week.completed_work_item_count, 1);
    assert_eq!(week.items.len(), 1);
    assert!(week.items[0].completed);

    // 日报与周报每日摘要使用同一完成口径。
    let report = daily_report(&mut database, work_date);
    assert_eq!(report.completed_count, 1);
    assert_eq!(report.unconfirmed_count, 0);
    assert!(report.items[0].lifecycle_completed);

    let history = ReportsService::history(
        &mut database,
        &HistoryQuery {
            from_date: Some(work_date.to_string()),
            to_date: Some(work_date.to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("历史查询");
    assert_eq!(history.entries.len(), 1);
    assert_eq!(history.entries[0].result.as_deref(), Some("completed"));
    assert_eq!(history.entries[0].review_status, "completed");
    assert!(history.entries[0].review_confirmed);

    // 重复查询和重启后结果保持一致，首次生成时间不被刷新改写。
    let repeated = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("重复周报");
    assert_eq!(repeated.completed_work_item_count, 1);
    assert_eq!(repeated.days[0].review_status, "completed");
    drop(database);
    let mut reopened = Database::initialize(&paths).expect("重新打开测试数据库");
    let restarted =
        ReportsService::period(&mut reopened, PERIOD_WEEK, work_date).expect("重启周报");
    assert_eq!(restarted.completed_work_item_count, 1);
    assert_eq!(restarted.days[0].review_status, "completed");
    assert_eq!(
        daily_report(&mut reopened, work_date).generated_at,
        first_generated_at
    );
}

#[test]
fn skipped_review_and_unplanned_backfill_refresh_period_and_history() {
    let (_dir, _paths, mut database) = open("m4-refresh-skip-unplanned");
    let project = create_project(&mut database, "虚构补录项目");
    let item = create_item(&mut database, "虚构待确认事项", None);
    let work_date = "2026-11-25";
    seed_plan(&database, work_date, &[(&item, "虚构待确认事项")]);
    let first = daily_report(&mut database, work_date);
    assert_eq!(first.review_status, "not_started");

    assert!(
        DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-11-26"))
            .expect("创建待复盘")
    );
    DailyReviewService::start_review_as_of(&mut database, work_date, date("2026-11-26"))
        .expect("开始复盘");
    DailyReviewService::add_unplanned_item(
        &mut database,
        work_date,
        "虚构计划外补录",
        Some(&project.id),
        "虚构补录进度",
        "completed",
    )
    .expect("补录计划外工作");
    DailyReviewService::skip_review(&mut database, work_date).expect("跳过复盘");

    let week = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("周报");
    assert_eq!(week.days[0].review_status, "skipped");
    assert!(!week.days[0].review_confirmed);
    assert_eq!(week.daily_execution_count, 1);
    assert_eq!(week.completed_work_item_count, 1);
    let unplanned = week
        .items
        .iter()
        .find(|row| row.title == "虚构计划外补录")
        .expect("补录条目");
    assert!(unplanned.completed);
    let planned = week
        .items
        .iter()
        .find(|row| row.title == "虚构待确认事项")
        .expect("计划条目");
    assert!(!planned.completed);

    let history = ReportsService::history(
        &mut database,
        &HistoryQuery {
            from_date: Some(work_date.to_string()),
            to_date: Some(work_date.to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("历史查询");
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.entries[0].review_status, "skipped");
    assert!(!history.entries[0].review_confirmed);
    let unplanned_entry = history
        .entries
        .iter()
        .find(|entry| entry.source == "unplanned")
        .expect("补录历史条目");
    assert_eq!(
        unplanned_entry.result.as_deref(),
        Some("completed"),
        "跳过复盘不得抹掉已补录的确认结果"
    );

    let repeated = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("重复周报");
    assert_eq!(repeated.daily_execution_count, 1);
    assert_eq!(repeated.days[0].review_status, "skipped");
}

#[test]
fn refreshed_snapshot_keeps_confirmed_review_when_review_rows_are_removed() {
    let (_dir, _paths, mut database) = open("m4-refresh-review-cleanup");
    let item = create_item(&mut database, "虚构已确认清理事项", None);
    let work_date = "2026-11-18";
    seed_plan(&database, work_date, &[(&item, "虚构已确认清理事项")]);
    review_and_confirm(
        &mut database,
        work_date,
        "2026-11-19",
        &[("虚构已确认清理事项", "completed")],
    );
    assert_eq!(
        daily_report(&mut database, work_date).review_status,
        "completed"
    );

    // 模拟后续数据清理：复盘行及其明细被删除，计划行和已生成日报快照仍在。
    database
        .connection()
        .execute(
            "DELETE FROM daily_reviews WHERE work_date = ?1",
            [work_date],
        )
        .expect("清理复盘来源");

    let week = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("清理后周报");
    assert_eq!(week.days[0].review_status, "completed");
    assert!(week.days[0].review_confirmed);
    assert_eq!(week.daily_execution_count, 1);
    assert_eq!(week.completed_work_item_count, 1);
    let history = ReportsService::history(
        &mut database,
        &HistoryQuery {
            from_date: Some(work_date.to_string()),
            to_date: Some(work_date.to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("清理后历史查询");
    assert_eq!(history.entries.len(), 1);
    assert_eq!(history.entries[0].review_status, "completed");
    assert_eq!(history.entries[0].result.as_deref(), Some("completed"));
}

#[test]
fn restored_item_plan_survives_first_history_backfill() {
    let (_dir, _paths, mut database) = open("m4-restored-plan");
    let item = create_item(&mut database, "虚构恢复事项", None);
    seed_plan(&database, "2026-11-19", &[(&item, "虚构恢复事项")]);
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon)
        .expect("放弃事项");
    let restored = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Restore)
        .expect("恢复事项");
    assert_eq!(restored.lifecycle_status, "pending");

    // 首次历史补齐：恢复前的旧计划仍然真实存在过，不得按 M2 当前可见性过滤。
    let generated = ReportsService::backfill(&mut database).expect("首次补齐历史日报");
    assert_eq!(generated, 1);
    let report = daily_report(&mut database, "2026-11-19");
    assert_eq!(report.planned_count, 1, "恢复前的历史计划必须保留");
    assert_eq!(report.items.len(), 1);
    assert_eq!(
        report.items[0].work_item_id.as_deref(),
        Some(item.id.as_str())
    );
    assert_eq!(report.items[0].title, "虚构恢复事项");
}

#[test]
fn m1_direct_completion_counts_in_daily_and_period_without_review_result() {
    let (_dir, _paths, mut database) = open("m4-m1-completion-count");
    let item = create_item(&mut database, "虚构 M1 直接完成", None);
    let today = workmanager_core::business_time::today()
        .format("%Y-%m-%d")
        .to_string();
    seed_plan(&database, &today, &[(&item, "虚构 M1 直接完成")]);
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Complete)
        .expect("M1 确认完成");

    // 日报：M1 直接完成也是当天真实的完成事实，不能继续显示为「未确认」。
    let daily = daily_report(&mut database, &today);
    assert_eq!(daily.planned_count, 1);
    assert_eq!(daily.completed_count, 1, "M1 直接完成必须计入日报完成数量");
    assert_eq!(daily.unconfirmed_count, 0, "已完成事项不得再算未确认");
    assert_eq!(daily.progressed_count, 0);
    assert_eq!(daily.not_executed_count, 0);
    assert_eq!(
        daily.items[0].result, None,
        "复盘结果本身仍是未确认，不得篡改"
    );
    assert!(
        daily.items[0].lifecycle_completed,
        "计划条目必须带上当天的生命周期完成事实"
    );
    assert_eq!(daily.completed_items.len(), 1);
    assert_eq!(daily.completed_items[0].work_item_id, item.id);
    assert_eq!(daily.completed_items[0].title, "虚构 M1 直接完成");

    let week = ReportsService::period(&mut database, PERIOD_WEEK, &today).expect("周报");
    assert_eq!(
        week.daily_execution_count, 0,
        "没有复盘结果时不得伪造每日执行次数"
    );
    assert_eq!(
        week.days[0].completed_count, 1,
        "周报每日摘要必须与日报完成口径一致"
    );
    assert_eq!(week.days[0].unconfirmed_count, 0);
    assert_eq!(
        week.completed_work_item_count, 1,
        "M1 手动完成必须计入生命周期完成数量"
    );
    assert_eq!(week.items.len(), 1);
    assert!(week.items[0].completed);

    let month = ReportsService::period(&mut database, PERIOD_MONTH, &today).expect("月报");
    assert_eq!(month.completed_work_item_count, 1);
    assert_eq!(
        month
            .days
            .iter()
            .find(|day| day.work_date == today)
            .expect("月报当天摘要")
            .completed_count,
        1
    );
}

#[test]
fn m1_direct_completion_without_daily_plan_still_counts_for_that_day() {
    let (_dir, _paths, mut database) = open("m4-m1-completion-no-plan");
    let item = create_item(&mut database, "虚构无计划直接完成", None);
    // UTC 02:00 = Asia/Shanghai 10:00，完成事实只存在于生命周期事件。
    seed_completion_event(&database, &item.id, "2026-11-10T02:00:00.000Z");

    let daily = daily_report(&mut database, "2026-11-10");
    assert_eq!(daily.planned_count, 0);
    assert_eq!(daily.unplanned_count, 0);
    assert_eq!(
        daily.completed_count, 1,
        "没有日报计划条目的完成事件也必须计入当天完成数量"
    );
    assert_eq!(daily.unconfirmed_count, 0);
    assert!(daily.items.is_empty(), "完成事实不得伪造计划条目");
    assert_eq!(daily.completed_items.len(), 1);
    assert_eq!(daily.completed_items[0].work_item_id, item.id);
    assert_eq!(daily.completed_items[0].title, "虚构无计划直接完成");

    let week = ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-10").expect("周报");
    assert_eq!(week.days.len(), 1);
    assert_eq!(week.days[0].work_date, "2026-11-10");
    assert_eq!(week.days[0].planned_count, 0);
    assert_eq!(week.days[0].completed_count, 1);
    assert_eq!(week.completed_work_item_count, 1);
    assert_eq!(week.unique_work_item_count, 1);
}

#[test]
fn m1_and_m3_completion_of_same_item_is_counted_once() {
    let (_dir, _paths, mut database) = open("m4-m1-m3-dedup");
    let item = create_item(&mut database, "虚构双完成事实事项", None);
    let work_date = "2026-11-12";
    seed_plan(&database, work_date, &[(&item, "虚构双完成事实事项")]);
    // M1 先直接完成；随后 M3 复盘对同一事项确认 completed。
    seed_completion_event(&database, &item.id, "2026-11-12T02:00:00.000Z");
    review_and_confirm(
        &mut database,
        work_date,
        "2026-11-13",
        &[("虚构双完成事实事项", "completed")],
    );

    let daily = daily_report(&mut database, work_date);
    assert_eq!(
        daily.completed_count, 1,
        "同一事项的复盘完成与生命周期完成只能计一次"
    );
    assert_eq!(daily.completed_items.len(), 1, "去重后只保留一条完成事实");
    assert_eq!(daily.unconfirmed_count, 0);
    assert_eq!(daily.planned_count, 1);
    assert_eq!(daily.items[0].result.as_deref(), Some("completed"));

    let week = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("周报");
    assert_eq!(week.days[0].completed_count, 1);
    assert_eq!(week.completed_work_item_count, 1);
}

#[test]
fn review_confirmed_completion_of_abandoned_item_is_not_lifecycle_completion() {
    let (_dir, _paths, mut database) = open("m4-review-completed-abandoned");
    let item = create_item(&mut database, "虚构放弃后复盘完成", None);
    let work_date = "2026-11-24";
    seed_plan(&database, work_date, &[(&item, "虚构放弃后复盘完成")]);

    // 先走真实 M1 服务放弃事项：生命周期没有 completed 事件。
    let abandoned = WorkItemService::transition(&mut database, &item.id, WorkItemAction::Abandon)
        .expect("放弃工作事项");
    assert_eq!(abandoned.lifecycle_status, "abandoned");

    // 真实 M3 复盘：放弃事项仍进入复盘，确认结果为 completed，但不会产生生命周期完成事件。
    review_and_confirm(
        &mut database,
        work_date,
        "2026-11-25",
        &[("虚构放弃后复盘完成", "completed")],
    );
    let lifecycle_completed_events: i64 = database
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM work_item_history \
             WHERE work_item_id = ?1 AND event_type = 'completed'",
            [&item.id],
            |row| row.get(0),
        )
        .expect("统计生命周期完成事件");
    assert_eq!(
        lifecycle_completed_events, 0,
        "复盘确认完成不得伪造生命周期 completed 事件"
    );

    // 日报与每日摘要继续使用「生命周期完成 + 复盘确认完成」的完成事实口径。
    let daily = daily_report(&mut database, work_date);
    assert_eq!(daily.review_status, "completed");
    assert_eq!(daily.completed_count, 1);
    assert_eq!(daily.items.len(), 1);
    assert_eq!(daily.items[0].result.as_deref(), Some("completed"));
    assert_eq!(daily.completed_items.len(), 1);

    // 周报：每日摘要完成 1，但生命周期最终完成 0；事项仍保留在期间事项列表。
    let week = ReportsService::period(&mut database, PERIOD_WEEK, work_date).expect("周报");
    let week_day = week
        .days
        .iter()
        .find(|day| day.work_date == work_date)
        .expect("周报日期摘要");
    assert_eq!(week_day.completed_count, 1);
    assert_eq!(week.completed_work_item_count, 0);
    assert_eq!(week.items.len(), 1, "复盘完成事项不得从期间事项列表丢失");
    assert_eq!(
        week.items[0].work_item_id.as_deref(),
        Some(item.id.as_str())
    );
    assert_eq!(week.items[0].title, "虚构放弃后复盘完成");
    assert!(!week.items[0].completed);

    // 月报口径与周报一致。
    let month = ReportsService::period(&mut database, PERIOD_MONTH, "2026-11-10").expect("月报");
    let month_day = month
        .days
        .iter()
        .find(|day| day.work_date == work_date)
        .expect("月报日期摘要");
    assert_eq!(month_day.completed_count, 1);
    assert_eq!(month.completed_work_item_count, 0);
    assert_eq!(month.items.len(), 1, "复盘完成事项不得从期间事项列表丢失");
    assert_eq!(
        month.items[0].work_item_id.as_deref(),
        Some(item.id.as_str())
    );
    assert!(!month.items[0].completed);
}

#[test]
fn completion_after_shanghai_midnight_is_not_backfilled_to_previous_day() {
    let (_dir, _paths, mut database) = open("m4-completion-midnight");
    let item = create_item(&mut database, "虚构跨日完成事项", None);
    // UTC 16:30 已是 Asia/Shanghai 次日 00:30，属于 11-14，不属于 11-13。
    seed_completion_event(&database, &item.id, "2026-11-13T16:30:00.000Z");
    seed_plan(&database, "2026-11-13", &[(&item, "虚构跨日完成事项")]);

    let previous_day = daily_report(&mut database, "2026-11-13");
    assert_eq!(
        previous_day.completed_count, 0,
        "次日完成事件不得回填到前一天"
    );
    assert_eq!(previous_day.unconfirmed_count, 1);
    assert!(previous_day.completed_items.is_empty());
    assert!(!previous_day.items[0].lifecycle_completed);

    let completion_day = daily_report(&mut database, "2026-11-14");
    assert_eq!(completion_day.completed_count, 1);
    assert_eq!(completion_day.unconfirmed_count, 0);
    assert_eq!(completion_day.completed_items.len(), 1);

    let week = ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-14").expect("周报");
    let day_13 = week
        .days
        .iter()
        .find(|day| day.work_date == "2026-11-13")
        .expect("11-13 日报摘要");
    assert_eq!(day_13.completed_count, 0);
    let day_14 = week
        .days
        .iter()
        .find(|day| day.work_date == "2026-11-14")
        .expect("11-14 日报摘要");
    assert_eq!(day_14.completed_count, 1);
}

#[test]
fn completion_events_use_business_date_across_week_and_month_boundaries() {
    let (_dir, _paths, mut database) = open("m4-completion-timezone");
    let first = create_item(&mut database, "虚构周界完成事项", None);
    let second = create_item(&mut database, "虚构月界完成事项", None);
    // UTC 16:30 已是 Asia/Shanghai 次日 00:30：11-29 的事件属于 11-30 这一周。
    seed_completion_event(&database, &first.id, "2026-11-29T16:30:00.000Z");
    seed_completion_event(&database, &second.id, "2026-11-30T16:30:00.000Z");

    let previous_week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-25").expect("上周");
    assert_eq!(previous_week.completed_work_item_count, 0);

    let boundary_week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-12-02").expect("跨周边界周");
    assert_eq!(boundary_week.from_date, "2026-11-30");
    assert_eq!(boundary_week.to_date, "2026-12-06");
    assert_eq!(boundary_week.completed_work_item_count, 2);
    assert_eq!(boundary_week.unique_work_item_count, 2);
    // 每一条完成事件只出现在它归属日期的那一天摘要里。
    assert_eq!(
        boundary_week
            .days
            .iter()
            .map(|day| (day.work_date.as_str(), day.completed_count))
            .collect::<Vec<_>>(),
        vec![("2026-11-30", 1), ("2026-12-01", 1)]
    );

    let november =
        ReportsService::period(&mut database, PERIOD_MONTH, "2026-11-15").expect("11 月");
    assert_eq!(november.completed_work_item_count, 1);
    assert_eq!(
        november
            .days
            .iter()
            .map(|day| (day.work_date.as_str(), day.completed_count))
            .collect::<Vec<_>>(),
        vec![("2026-11-30", 1)],
        "11-30 UTC 16:30 的完成事件属于 12-01，不得计入 11 月"
    );
    let december =
        ReportsService::period(&mut database, PERIOD_MONTH, "2026-12-15").expect("12 月");
    assert_eq!(december.completed_work_item_count, 1);
    assert_eq!(
        december
            .days
            .iter()
            .map(|day| (day.work_date.as_str(), day.completed_count))
            .collect::<Vec<_>>(),
        vec![("2026-12-01", 1)]
    );
}

#[test]
fn m3_review_completion_follows_review_work_date_across_weeks() {
    let (_dir, _paths, mut database) = open("m4-m3-completion-week");
    let friday_item = create_item(&mut database, "虚构周五完成事项", None);
    seed_plan(
        &database,
        "2026-11-27",
        &[(&friday_item, "虚构周五完成事项")],
    );
    review_and_confirm(
        &mut database,
        "2026-11-27",
        "2026-11-30",
        &[("虚构周五完成事项", "completed")],
    );

    let monday_item = create_item(&mut database, "虚构周一完成事项", None);
    seed_plan(
        &database,
        "2026-11-30",
        &[(&monday_item, "虚构周一完成事项")],
    );
    review_and_confirm(
        &mut database,
        "2026-11-30",
        "2026-12-01",
        &[("虚构周一完成事项", "completed")],
    );

    let first_week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-27").expect("第一周");
    assert_eq!(first_week.completed_work_item_count, 1);
    assert_eq!(first_week.days[0].completed_count, 1);
    let first_daily = daily_report(&mut database, "2026-11-27");
    assert_eq!(first_daily.completed_count, 1);
    assert_eq!(first_daily.unconfirmed_count, 0);
    let second_week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-30").expect("第二周");
    assert_eq!(second_week.completed_work_item_count, 1);
    assert_eq!(second_week.days[0].completed_count, 1);

    let november =
        ReportsService::period(&mut database, PERIOD_MONTH, "2026-11-15").expect("11 月");
    assert_eq!(november.completed_work_item_count, 2);
    let december =
        ReportsService::period(&mut database, PERIOD_MONTH, "2026-12-15").expect("12 月");
    assert_eq!(december.completed_work_item_count, 0);
}

#[test]
fn history_combines_historical_project_with_current_lifecycle_status() {
    let (_dir, _paths, mut database) = open("m4-history-project-status");
    let project_a = create_project(&mut database, "虚构历史项目 A");
    let project_b = create_project(&mut database, "虚构历史项目 B");
    let item = create_item(&mut database, "虚构改派事项", Some(&project_a.id));
    seed_plan(&database, "2026-11-19", &[(&item, "虚构改派事项")]);

    // 计划快照属于项目 A；之后改派项目 B，再确认完成。
    WorkItemService::update(
        &mut database,
        &item.id,
        &workmanager_core::WorkItemUpdate {
            title: "虚构改派事项".to_string(),
            project_id: Some(project_b.id.clone()),
            importance: None,
            urgency: None,
            due_date: None,
            description: None,
            work_link: None,
        },
    )
    .expect("改派项目");
    WorkItemService::transition(&mut database, &item.id, WorkItemAction::Complete)
        .expect("确认完成");

    let by_project = ReportsService::history(
        &mut database,
        &HistoryQuery {
            project_id: Some(project_a.id.clone()),
            from_date: Some("2026-11-19".to_string()),
            to_date: Some("2026-11-19".to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("按历史项目查询");
    assert_eq!(by_project.entries.len(), 1);
    assert_eq!(
        by_project.work_items.len(),
        1,
        "历史项目筛选不得使用当前项目"
    );
    assert_eq!(by_project.work_items[0].id, item.id);
    assert_eq!(
        by_project.entries[0].project_id.as_deref(),
        Some(project_a.id.as_str())
    );

    let combined = ReportsService::history(
        &mut database,
        &HistoryQuery {
            project_id: Some(project_a.id.clone()),
            status: Some("completed".to_string()),
            from_date: Some("2026-11-19".to_string()),
            to_date: Some("2026-11-19".to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("历史项目 + 当前状态组合查询");
    assert_eq!(combined.work_items.len(), 1);
    assert_eq!(combined.entries.len(), 1);
    assert_eq!(combined.entries[0].title, "虚构改派事项");
    assert_eq!(
        combined.entries[0].work_item_id.as_deref(),
        Some(item.id.as_str())
    );
}

#[test]
fn cleaned_item_remains_selectable_and_queryable_by_stable_id() {
    let (_dir, _paths, mut database) = open("m4-cleaned-history-query");
    let project = create_project(&mut database, "虚构清理项目");
    let item = create_item(&mut database, "虚构清理前标题", Some(&project.id));
    seed_plan(&database, "2026-11-24", &[(&item, "虚构清理前标题")]);
    review_and_confirm(
        &mut database,
        "2026-11-24",
        "2026-11-25",
        &[("虚构清理前标题", "completed")],
    );
    daily_report(&mut database, "2026-11-24");

    // 模拟 M5 工作档案清理：删除 work_items；日报快照必须保留稳定 ID 与历史事实。
    database
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", [&item.id])
        .expect("清理工作档案");

    let options = ReportsService::history_work_items(&database).expect("历史事项选项");
    let cleaned = options
        .iter()
        .find(|row| row.id == item.id)
        .expect("已清理事项必须仍出现在历史筛选项");
    assert_eq!(cleaned.title, "虚构清理前标题");
    assert_eq!(cleaned.project_name.as_deref(), Some("虚构清理项目"));
    assert_eq!(
        cleaned.lifecycle_status, None,
        "已清理事项不得虚构当前生命周期状态"
    );

    let history = ReportsService::history(
        &mut database,
        &HistoryQuery {
            work_item_id: Some(item.id.clone()),
            from_date: Some("2026-11-24".to_string()),
            to_date: Some("2026-11-24".to_string()),
            ..HistoryQuery::default()
        },
    )
    .expect("按稳定 ID 查询已清理事项");
    assert_eq!(history.entries.len(), 1);
    assert_eq!(
        history.entries[0].work_item_id.as_deref(),
        Some(item.id.as_str())
    );
    assert_eq!(history.entries[0].title, "虚构清理前标题");
    assert_eq!(
        history.entries[0].project_name.as_deref(),
        Some("虚构清理项目")
    );
    assert_eq!(history.entries[0].result.as_deref(), Some("completed"));
    assert_eq!(history.entries[0].work_date, "2026-11-24");
    assert!(history.work_logs.is_empty());
    assert!(history.status_history.is_empty());

    // 清理后刷新快照仍保留生命周期完成事实，日报与周报每日摘要完成数量不变。
    let cleaned_daily = daily_report(&mut database, "2026-11-24");
    assert_eq!(cleaned_daily.completed_count, 1);
    assert_eq!(cleaned_daily.unconfirmed_count, 0);
    assert_eq!(
        cleaned_daily.completed_items.len(),
        1,
        "工作档案清理后已完成事实仍保留在日报"
    );
    assert!(cleaned_daily.items[0].lifecycle_completed);
    let week =
        ReportsService::period(&mut database, PERIOD_WEEK, "2026-11-24").expect("清理后周报");
    assert_eq!(week.completed_work_item_count, 1);
    assert_eq!(week.days[0].completed_count, 1);
    assert_eq!(week.days[0].review_status, "completed");
}
