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
    WorkItemService,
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
    assert_eq!(report.completed_count, 1);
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
    assert_eq!(pending_row.lifecycle_status, "pending");
    assert_eq!(pending_row.project_name.as_deref(), Some("虚构选项项目"));
    let in_progress_row = items
        .iter()
        .find(|item| item.id == in_progress.id)
        .expect("进行中项");
    assert_eq!(in_progress_row.lifecycle_status, "in_progress");
}
