//! M3-02 ～ M3-04 到岗、复盘与提醒集成测试。
//!
//! 覆盖：上个工作日待复盘、逐项三态与生命周期分离、断点续接、补录、无工作、整日跳过、
//! 到岗时间分别保存、提醒时段/5 分钟节奏/启动与睡眠补发、最早未完成优先与跨日续接。
//!
//! 时间通过 `snapshot_as_of` / `ensure_due_review_as_of` / `start_review_as_of` /
//! `reminder_tick` 注入固定业务时刻，不依赖测试运行当天的真实日期。

mod support;

use chrono::{DateTime, Utc};
use rusqlite::params;
use support::TestDir;
use uuid::Uuid;
use workmanager_core::daily_review::DailyReviewService;
use workmanager_core::{
    CalendarService, DAY_TYPE_RESTDAY, Database, PortablePaths, ProjectService, ReminderMode,
    ReminderReason, ReviewError, SettingsService, WORK_ITEM_EVENT_COMPLETED,
    WORK_ITEM_EVENT_PROGRESSED, WORK_ITEM_STATUS_COMPLETED, WORK_ITEM_STATUS_IN_PROGRESS, WorkItem,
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

fn at(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .expect("测试时刻")
        .with_timezone(&Utc)
}

fn create_item(database: &mut Database, title: &str) -> WorkItem {
    WorkItemService::create(database, title, None).expect("创建工作事项")
}

/// 直接写入某日计划行（历史日期不能通过 M2 服务安排）。
fn seed_plan(database: &Database, work_date: &str, items: &[(&WorkItem, &str)]) {
    let plan_id = Uuid::new_v4().to_string();
    let timestamp = "2026-12-01T00:00:00.000Z";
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
                 VALUES (?1, ?2, ?3, NULL, ?4, NULL, ?5, ?6, ?6, 0)",
                params![
                    Uuid::new_v4().to_string(),
                    plan_id,
                    item.id,
                    title,
                    (index + 1) as i64,
                    timestamp
                ],
            )
            .expect("写入计划项");
    }
}

fn status_of(database: &Database, item: &WorkItem) -> String {
    WorkItemService::get(database, &item.id)
        .expect("读取事项")
        .lifecycle_status
}

fn history_types(database: &Database, item: &WorkItem) -> Vec<String> {
    WorkItemService::list_history(database, &item.id)
        .expect("读取历史")
        .into_iter()
        .map(|row| row.event_type)
        .collect()
}

fn review_status(database: &Database, work_date: &str) -> (String, i64) {
    database
        .connection()
        .query_row(
            "SELECT status, no_work_confirmed FROM daily_reviews WHERE work_date = ?1",
            [work_date],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("读取复盘状态")
}

fn review_item_result(database: &Database, work_date: &str, title: &str) -> Option<String> {
    database
        .connection()
        .query_row(
            "SELECT result FROM daily_review_items WHERE work_date = ?1 AND title_snapshot = ?2",
            params![work_date, title],
            |row| row.get(0),
        )
        .expect("读取复盘条目结果")
}

fn snapshot(database: &Database, today: &str) -> workmanager_core::ReviewSnapshot {
    DailyReviewService::snapshot_as_of(database, date(today)).expect("读取复盘快照")
}

#[test]
fn due_review_reads_real_plan_and_three_results_keep_lifecycle_separate() {
    let (_dir, _paths, mut database) = open("review-results");
    let first = create_item(&mut database, "虚构整理商品资料");
    let second = create_item(&mut database, "虚构核对库存明细");
    seed_plan(
        &database,
        "2026-12-04",
        &[(&first, "虚构整理商品资料"), (&second, "虚构核对库存明细")],
    );

    assert!(
        DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07"))
            .expect("创建待复盘")
    );
    let before = snapshot(&database, "2026-12-07");
    assert_eq!(before.previous_workday, "2026-12-04");
    assert!(before.today_is_workday);
    assert_eq!(before.pending_review_count, 1);
    let active = before.active_review.as_ref().expect("待复盘");
    assert_eq!(active.work_date, "2026-12-04");
    assert_eq!(active.status, "pending");
    assert_eq!(active.plan_item_count, 2);
    assert_eq!(active.confirmed_count, 0);
    assert_eq!(active.items[0].title, "虚构整理商品资料");
    assert_eq!(active.items[1].title, "虚构核对库存明细");

    let started =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect("开始复盘");
    assert_eq!(
        started.active_review.as_ref().expect("进行中").status,
        "in_progress"
    );

    // 有推进：未开始 → 进行中 + progressed 历史，结果单独保存。
    let first_item_id = started.active_review.as_ref().unwrap().items[0].id.clone();
    let after_progress =
        DailyReviewService::confirm_item(&mut database, &first_item_id, "progressed")
            .expect("保存有推进");
    assert_eq!(status_of(&database, &first), WORK_ITEM_STATUS_IN_PROGRESS);
    assert_eq!(
        history_types(&database, &first),
        vec![WORK_ITEM_EVENT_PROGRESSED.to_string()]
    );
    assert_eq!(
        after_progress
            .active_review
            .as_ref()
            .unwrap()
            .confirmed_count,
        1
    );

    // 已完成：复用完成逻辑与 completed 历史。
    let second_item_id = after_progress.active_review.as_ref().unwrap().items[1]
        .id
        .clone();
    let after_complete =
        DailyReviewService::confirm_item(&mut database, &second_item_id, "completed")
            .expect("保存已完成");
    assert_eq!(status_of(&database, &second), WORK_ITEM_STATUS_COMPLETED);
    assert_eq!(
        history_types(&database, &second),
        vec![WORK_ITEM_EVENT_COMPLETED.to_string()]
    );
    assert_eq!(
        after_complete
            .active_review
            .as_ref()
            .unwrap()
            .confirmed_count,
        2
    );
    assert_eq!(
        review_item_result(&database, "2026-12-04", "虚构核对库存明细").as_deref(),
        Some("completed")
    );

    let finished =
        DailyReviewService::complete_review(&mut database, "2026-12-04").expect("完成复盘");
    assert!(finished.active_review.is_none());
    assert_eq!(finished.pending_review_count, 0);
    assert_eq!(
        review_status(&database, "2026-12-04"),
        ("completed".to_string(), 0)
    );

    // 结束后不能再改。
    let error = DailyReviewService::confirm_item(&mut database, &second_item_id, "not_executed")
        .expect_err("结束后拒绝修改");
    assert_eq!(error.code(), "review-not-open");
}

#[test]
fn incomplete_results_block_completion_and_restart_resumes_at_first_unconfirmed() {
    let (_dir, paths, mut database) = open("review-resume");
    let first = create_item(&mut database, "虚构第一项");
    let second = create_item(&mut database, "虚构第二项");
    seed_plan(
        &database,
        "2026-12-04",
        &[(&first, "虚构第一项"), (&second, "虚构第二项")],
    );
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07")).expect("待复盘");
    let started =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect("开始复盘");
    let second_item_id = started.active_review.as_ref().unwrap().items[1].id.clone();
    let first_status_before = status_of(&database, &first);
    DailyReviewService::confirm_item(&mut database, &second_item_id, "not_executed")
        .expect("保存没做");

    let error = DailyReviewService::complete_review(&mut database, "2026-12-04")
        .expect_err("未全部确认不能完成");
    assert_eq!(error.code(), "review-items-pending");
    // 没做不改变生命周期、不写历史。
    assert_eq!(status_of(&database, &first), first_status_before);
    assert!(history_types(&database, &first).is_empty());

    // 关闭重开后从已确认位置继续：只剩第一项未确认。
    drop(database);
    let mut database = Database::initialize(&paths).expect("重启数据库");
    let resumed = snapshot(&database, "2026-12-07");
    let active = resumed.active_review.as_ref().expect("未完成复盘");
    assert_eq!(active.status, "in_progress");
    assert_eq!(active.confirmed_count, 1);
    assert!(active.items[0].result.is_none());
    assert_eq!(active.items[1].result.as_deref(), Some("not_executed"));

    let first_item_id = active.items[0].id.clone();
    DailyReviewService::confirm_item(&mut database, &first_item_id, "progressed")
        .expect("续接第一项");
    DailyReviewService::complete_review(&mut database, "2026-12-04").expect("完成复盘");
    assert_eq!(snapshot(&database, "2026-12-07").pending_review_count, 0);
}

#[test]
fn no_work_keeps_unexecuted_snapshot_without_touching_lifecycle_or_logs() {
    let (_dir, _paths, mut database) = open("review-no-work");
    let item = create_item(&mut database, "虚构昨天计划");
    seed_plan(&database, "2026-12-03", &[(&item, "虚构昨天计划")]);
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-04")).expect("待复盘");
    DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
        .expect("开始复盘");
    let before_status = status_of(&database, &item);
    let before_history = history_types(&database, &item);

    let snapshot =
        DailyReviewService::confirm_no_work(&mut database, "2026-12-03").expect("无工作");
    assert!(snapshot.active_review.is_none());
    assert_eq!(
        review_status(&database, "2026-12-03"),
        ("completed".to_string(), 1)
    );
    assert_eq!(
        review_item_result(&database, "2026-12-03", "虚构昨天计划").as_deref(),
        Some("not_executed")
    );
    assert_eq!(status_of(&database, &item), before_status);
    assert_eq!(history_types(&database, &item), before_history);
    let log_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_logs", [], |row| row.get(0))
        .expect("统计进度记录");
    assert_eq!(log_count, 0);
}

#[test]
fn skip_review_only_changes_review_status() {
    let (_dir, _paths, mut database) = open("review-skip");
    let item = create_item(&mut database, "虚构已确认完成");
    seed_plan(&database, "2026-12-03", &[(&item, "虚构已确认完成")]);
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-04")).expect("待复盘");
    let started =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
            .expect("开始复盘");
    let item_id = started.active_review.as_ref().unwrap().items[0].id.clone();
    DailyReviewService::confirm_item(&mut database, &item_id, "completed").expect("逐项完成");
    let status_before_skip = status_of(&database, &item);

    let snapshot = DailyReviewService::skip_review(&mut database, "2026-12-03").expect("整日跳过");
    assert!(snapshot.active_review.is_none());
    assert_eq!(review_status(&database, "2026-12-03").0, "skipped");
    assert_eq!(status_of(&database, &item), status_before_skip);
    assert_eq!(
        review_item_result(&database, "2026-12-03", "虚构已确认完成").as_deref(),
        Some("completed")
    );
    let error = DailyReviewService::confirm_item(&mut database, &item_id, "not_executed")
        .expect_err("跳过后拒绝修改");
    assert_eq!(error.code(), "review-not-open");
}

#[test]
fn unplanned_backfill_creates_item_and_log_on_actual_work_date() {
    let (_dir, _paths, mut database) = open("review-backfill");
    let project = ProjectService::create(&mut database, "虚构客户项目").expect("创建项目");
    let planned = create_item(&mut database, "虚构原计划");
    seed_plan(&database, "2026-12-03", &[(&planned, "虚构原计划")]);
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-04")).expect("待复盘");
    DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
        .expect("开始复盘");

    let snapshot = DailyReviewService::add_unplanned_item(
        &mut database,
        "2026-12-03",
        "虚构临时处理样品",
        Some(&project.id),
        "整理了样品清单并回复客户",
        "progressed",
    )
    .expect("补录计划外工作");
    let active = snapshot.active_review.as_ref().expect("待复盘");
    assert_eq!(active.plan_item_count, 1);
    assert_eq!(active.items.len(), 2);
    let backfilled = &active.items[1];
    assert_eq!(backfilled.source, "unplanned");
    assert_eq!(backfilled.result.as_deref(), Some("progressed"));
    assert_eq!(backfilled.project_name.as_deref(), Some("虚构客户项目"));
    let created_id = backfilled.work_item_id.clone().expect("新事项 ID");
    let created = WorkItemService::get(&database, &created_id).expect("读取新事项");
    assert_eq!(created.lifecycle_status, WORK_ITEM_STATUS_IN_PROGRESS);
    assert_eq!(created.project_id.as_deref(), Some(project.id.as_str()));
    assert!(history_types(&database, &created).contains(&WORK_ITEM_EVENT_PROGRESSED.to_string()));

    let (log_date, what_done): (String, String) = database
        .connection()
        .query_row(
            "SELECT work_date, what_done FROM work_logs WHERE work_item_id = ?1",
            [&created_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("补录进度记录");
    assert_eq!(log_date, "2026-12-03");
    assert_eq!(what_done, "整理了样品清单并回复客户");

    // 补录结果只允许已完成/有推进。
    let error = DailyReviewService::add_unplanned_item(
        &mut database,
        "2026-12-03",
        "虚构无效补录",
        None,
        "无效",
        "not_executed",
    )
    .expect_err("没做不能补录");
    assert_eq!(error.code(), "review-backfill-result-invalid");
    let error = DailyReviewService::add_unplanned_item(
        &mut database,
        "2026-12-03",
        "虚构无效补录",
        None,
        "   ",
        "progressed",
    )
    .expect_err("空进度拒绝");
    assert_eq!(error.code(), "review-unplanned-invalid");
}

#[test]
fn attendance_snapshots_planned_and_actual_separately_and_never_overwrites() {
    let (_dir, _paths, mut database) = open("review-attendance");
    SettingsService::set_work_start_time(&mut database, Some("09:00")).expect("设置上班时间");
    let first = DailyReviewService::record_arrival(&mut database).expect("到岗");
    let attendance = first.today_attendance.as_ref().expect("到岗记录");
    assert_eq!(
        attendance.work_date,
        workmanager_core::DailyWorkService::business_today()
    );
    assert_eq!(
        attendance.planned_start_at.as_deref(),
        Some(
            format!(
                "{}T01:00:00.000Z",
                workmanager_core::DailyWorkService::business_today()
            )
            .as_str()
        )
    );
    let first_actual = attendance.actual_arrival_at.clone();

    let second = DailyReviewService::record_arrival(&mut database).expect("重复到岗");
    assert_eq!(
        second.today_attendance.as_ref().unwrap().actual_arrival_at,
        first_actual,
        "重复点击不覆盖首次到岗时间"
    );

    // 修改设置只影响之后的到岗快照，不改写已保存记录。
    SettingsService::set_work_start_time(&mut database, Some("10:30")).expect("修改上班时间");
    let third = DailyReviewService::record_arrival(&mut database).expect("再次到岗");
    assert_eq!(
        third.today_attendance.as_ref().unwrap().planned_start_at,
        first.today_attendance.as_ref().unwrap().planned_start_at
    );
}

#[test]
fn attendance_without_work_start_time_stores_null_planned_time() {
    let (_dir, _paths, mut database) = open("review-attendance-unset");
    let snapshot = DailyReviewService::record_arrival(&mut database).expect("到岗");
    let attendance = snapshot.today_attendance.as_ref().expect("到岗记录");
    assert!(attendance.planned_start_at.is_none());
    assert!(!attendance.actual_arrival_at.is_empty());
    assert!(snapshot.work_start_time.is_none());
}

#[test]
fn reminder_policy_covers_window_cadence_startup_resume_and_completion() {
    let (_dir, _paths, mut database) = open("review-reminder");
    let item = create_item(&mut database, "虚构待复盘计划");
    seed_plan(&database, "2026-12-04", &[(&item, "虚构待复盘计划")]);
    SettingsService::set_work_start_time(&mut database, Some("09:00")).expect("设置上班时间");

    let tick = |database: &mut Database, raw: &str, mode| {
        DailyReviewService::reminder_tick(database, at(raw), mode).expect("提醒检查")
    };

    let before = tick(
        &mut database,
        "2026-12-07T08:59:00+08:00",
        ReminderMode::Regular,
    );
    assert!(!before.notify);
    assert_eq!(before.reason, ReminderReason::BeforeStart);

    let first = tick(
        &mut database,
        "2026-12-07T09:00:00+08:00",
        ReminderMode::Regular,
    );
    assert!(first.notify);
    assert_eq!(first.reason, ReminderReason::Sent);
    assert_eq!(first.pending_review_count, 1);

    let too_soon = tick(
        &mut database,
        "2026-12-07T09:03:00+08:00",
        ReminderMode::Regular,
    );
    assert!(!too_soon.notify);
    assert_eq!(too_soon.reason, ReminderReason::NotDue);

    let five_minutes = tick(
        &mut database,
        "2026-12-07T09:05:00+08:00",
        ReminderMode::Regular,
    );
    assert!(five_minutes.notify, "常规提醒每 5 分钟一次");

    // 启动补偿不受 5 分钟限制。
    let startup = tick(
        &mut database,
        "2026-12-07T09:06:00+08:00",
        ReminderMode::Startup,
    );
    assert!(startup.notify, "启动后补发一次");
    // 睡眠恢复同样只补发一次。
    let resume = tick(
        &mut database,
        "2026-12-07T09:07:00+08:00",
        ReminderMode::Resume,
    );
    assert!(resume.notify, "睡眠恢复补发一次");
    let after_resume = tick(
        &mut database,
        "2026-12-07T09:08:00+08:00",
        ReminderMode::Regular,
    );
    assert!(!after_resume.notify);

    let evening = tick(
        &mut database,
        "2026-12-07T18:29:00+08:00",
        ReminderMode::Regular,
    );
    assert!(evening.notify);
    let closed = tick(
        &mut database,
        "2026-12-07T18:30:00+08:00",
        ReminderMode::Regular,
    );
    assert!(!closed.notify);
    assert_eq!(closed.reason, ReminderReason::AfterWindow);

    // 普通周末不提醒（未完成复盘仍在）。
    let weekend = tick(
        &mut database,
        "2026-12-05T10:00:00+08:00",
        ReminderMode::Startup,
    );
    assert!(!weekend.notify);
    assert_eq!(weekend.reason, ReminderReason::RestDay);

    // 未设置上班时间不提醒。
    SettingsService::set_work_start_time(&mut database, None).expect("清除上班时间");
    let no_start = tick(
        &mut database,
        "2026-12-07T09:10:00+08:00",
        ReminderMode::Startup,
    );
    assert!(!no_start.notify);
    assert_eq!(no_start.reason, ReminderReason::NoStartTime);

    // 完成后立即停止。
    SettingsService::set_work_start_time(&mut database, Some("09:00")).expect("恢复上班时间");
    let started =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect("开始复盘");
    let review_item = started.active_review.unwrap().items[0].id.clone();
    DailyReviewService::confirm_item(&mut database, &review_item, "not_executed").expect("没做");
    DailyReviewService::complete_review(&mut database, "2026-12-04").expect("完成复盘");
    let completed = tick(
        &mut database,
        "2026-12-07T09:10:00+08:00",
        ReminderMode::Regular,
    );
    assert!(!completed.notify);
    assert_eq!(completed.reason, ReminderReason::NoPending);

    // 无计划的上个工作日不自动生成待复盘，也不提醒。
    let empty = DailyReviewService::reminder_tick(
        &mut database,
        at("2026-12-09T09:30:00+08:00"),
        ReminderMode::Startup,
    )
    .expect("提醒检查");
    assert!(!empty.notify);
    assert_eq!(empty.reason, ReminderReason::NoPending);
}

#[test]
fn reminder_state_persists_across_restart() {
    let (_dir, paths, mut database) = open("review-reminder-restart");
    let item = create_item(&mut database, "虚构提醒持久化");
    seed_plan(&database, "2026-12-04", &[(&item, "虚构提醒持久化")]);
    SettingsService::set_work_start_time(&mut database, Some("09:00")).expect("设置上班时间");
    assert!(
        DailyReviewService::reminder_tick(
            &mut database,
            at("2026-12-07T09:00:00+08:00"),
            ReminderMode::Regular
        )
        .expect("首次提醒")
        .notify
    );
    drop(database);

    let mut database = Database::initialize(&paths).expect("重启数据库");
    let tick = DailyReviewService::reminder_tick(
        &mut database,
        at("2026-12-07T09:03:00+08:00"),
        ReminderMode::Startup,
    )
    .expect("启动补发");
    assert!(tick.notify, "启动后仍补发一次");
    let regular = DailyReviewService::reminder_tick(
        &mut database,
        at("2026-12-07T09:04:00+08:00"),
        ReminderMode::Regular,
    )
    .expect("常规提醒");
    assert!(!regular.notify);
    assert_eq!(regular.reason, ReminderReason::NotDue);
}

#[test]
fn earliest_unfinished_review_wins_and_completion_advances_queue() {
    let (_dir, _paths, mut database) = open("review-queue");
    let early = create_item(&mut database, "虚构最早未完成");
    let late = create_item(&mut database, "虚构稍后未完成");
    seed_plan(&database, "2026-12-03", &[(&early, "虚构最早未完成")]);
    seed_plan(&database, "2026-12-04", &[(&late, "虚构稍后未完成")]);

    // 12-04 当天生成 12-03 的待复盘并开始，但未完成。
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-04")).expect("待复盘");
    DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
        .expect("开始最早复盘");

    // 12-07 又生成 12-04 的待复盘；队首仍是最早的 12-03。
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07"))
        .expect("新待复盘");
    let queue = snapshot(&database, "2026-12-07");
    assert_eq!(queue.pending_review_count, 2);
    assert_eq!(queue.active_work_date(), Some("2026-12-03"));

    let active = queue.active_review.as_ref().unwrap();
    let item_id = active.items[0].id.clone();
    DailyReviewService::confirm_item(&mut database, &item_id, "completed").expect("完成最早项");
    DailyReviewService::complete_review(&mut database, "2026-12-03").expect("完成最早复盘");
    let next = snapshot(&database, "2026-12-07");
    assert_eq!(next.active_work_date(), Some("2026-12-04"));

    // 非上个工作日且没有未完成复盘时不能开始。
    let error =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-01", date("2026-12-07"))
            .expect_err("不能复盘任意历史日期");
    assert_eq!(error.code(), "review-date-not-due");
    let error =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-05", date("2026-12-07"))
            .expect_err("周末不能复盘");
    assert_eq!(error.code(), "review-date-not-workday");
}

#[test]
fn rest_day_does_not_create_review() {
    let (_dir, _paths, mut database) = open("review-rest-day");
    let item = create_item(&mut database, "虚构周六计划");
    seed_plan(&database, "2026-12-04", &[(&item, "虚构周六计划")]);
    assert!(
        !DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-05"))
            .expect("休息日检查")
    );
    let count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM daily_reviews", [], |row| row.get(0))
        .expect("统计复盘");
    assert_eq!(count, 0);
}

#[test]
fn confirmed_results_are_read_only_and_block_no_work() {
    let (_dir, _paths, mut database) = open("review-protected-results");
    let first = create_item(&mut database, "虚构已完成工作");
    let second = create_item(&mut database, "虚构有推进工作");
    seed_plan(
        &database,
        "2026-12-03",
        &[(&first, "虚构已完成工作"), (&second, "虚构有推进工作")],
    );
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-04")).expect("待复盘");
    let started =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
            .expect("开始复盘");
    let items = started.active_review.as_ref().unwrap().items.clone();
    DailyReviewService::confirm_item(&mut database, &items[0].id, "completed").expect("已完成");
    DailyReviewService::confirm_item(&mut database, &items[1].id, "progressed").expect("有推进");

    let error = DailyReviewService::confirm_no_work(&mut database, "2026-12-03")
        .expect_err("已有确认结果不能改判无工作");
    assert_eq!(error.code(), "review-no-work-blocked");
    assert_eq!(
        review_status(&database, "2026-12-03"),
        ("in_progress".to_string(), 0)
    );
    assert_eq!(
        review_item_result(&database, "2026-12-03", "虚构已完成工作").as_deref(),
        Some("completed")
    );
    assert_eq!(
        review_item_result(&database, "2026-12-03", "虚构有推进工作").as_deref(),
        Some("progressed")
    );
    assert_eq!(status_of(&database, &first), WORK_ITEM_STATUS_COMPLETED);
    assert_eq!(status_of(&database, &second), WORK_ITEM_STATUS_IN_PROGRESS);
    assert_eq!(
        history_types(&database, &first),
        vec![WORK_ITEM_EVENT_COMPLETED.to_string()]
    );
    assert_eq!(
        history_types(&database, &second),
        vec![WORK_ITEM_EVENT_PROGRESSED.to_string()]
    );
    let log_count: i64 = database
        .connection()
        .query_row("SELECT COUNT(*) FROM work_logs", [], |row| row.get(0))
        .expect("统计进度记录");
    assert_eq!(log_count, 0);

    let error = DailyReviewService::confirm_item(&mut database, &items[0].id, "not_executed")
        .expect_err("已确认结果只读");
    assert_eq!(error.code(), "review-item-already-confirmed");
    assert_eq!(
        review_item_result(&database, "2026-12-03", "虚构已完成工作").as_deref(),
        Some("completed")
    );
    assert_eq!(status_of(&database, &first), WORK_ITEM_STATUS_COMPLETED);
}

#[test]
fn unplanned_backfill_blocks_no_work_and_cannot_be_changed_to_not_executed() {
    let (_dir, _paths, mut database) = open("review-protected-backfill");
    let planned = create_item(&mut database, "虚构原计划");
    seed_plan(&database, "2026-12-03", &[(&planned, "虚构原计划")]);
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-04")).expect("待复盘");
    DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
        .expect("开始复盘");
    let with_backfill = DailyReviewService::add_unplanned_item(
        &mut database,
        "2026-12-03",
        "虚构临时补录",
        None,
        "整理了临时样品",
        "progressed",
    )
    .expect("补录");
    let unplanned = with_backfill
        .active_review
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|item| item.source == "unplanned")
        .expect("补录条目")
        .clone();

    let error = DailyReviewService::confirm_no_work(&mut database, "2026-12-03")
        .expect_err("计划外补录存在时不能改判无工作");
    assert_eq!(error.code(), "review-no-work-blocked");
    assert_eq!(
        review_item_result(&database, "2026-12-03", "虚构临时补录").as_deref(),
        Some("progressed")
    );
    assert_eq!(status_of(&database, &planned), "pending");

    let error = DailyReviewService::confirm_item(&mut database, &unplanned.id, "not_executed")
        .expect_err("补录结果不能通过通用入口改为没做");
    assert_eq!(error.code(), "review-item-already-confirmed");
    let backfilled_item_id = unplanned.work_item_id.expect("补录事项 ID");
    let backfilled = WorkItemService::get(&database, &backfilled_item_id).expect("读取补录事项");
    assert_eq!(backfilled.lifecycle_status, WORK_ITEM_STATUS_IN_PROGRESS);
    let (log_date, what_done): (String, String) = database
        .connection()
        .query_row(
            "SELECT work_date, what_done FROM work_logs WHERE work_item_id = ?1",
            [&backfilled_item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("补录进度记录");
    assert_eq!(log_date, "2026-12-03");
    assert_eq!(what_done, "整理了临时样品");
}

#[test]
fn no_plan_previous_workday_can_start_empty_review_or_confirm_no_work() {
    let (_dir, _paths, mut database) = open("review-empty-manual");
    assert!(
        !DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07"))
            .expect("无计划不自动生成待复盘")
    );
    let before = snapshot(&database, "2026-12-07");
    assert_eq!(before.previous_workday, "2026-12-04");
    assert_eq!(before.pending_review_count, 0);
    assert!(!before.reminder_active);
    assert!(before.can_start_previous_review);

    let empty =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect("手动开始空复盘");
    let active = empty.active_review.as_ref().expect("空复盘进行中");
    assert_eq!(active.plan_item_count, 0);
    assert!(active.items.is_empty());
    assert!(!snapshot(&database, "2026-12-07").can_start_previous_review);
    let error = DailyReviewService::complete_review(&mut database, "2026-12-04")
        .expect_err("空复盘不能直接完成");
    assert_eq!(error.code(), "review-empty");

    let with_backfill = DailyReviewService::add_unplanned_item(
        &mut database,
        "2026-12-04",
        "虚构临时上门",
        None,
        "临时处理现场问题",
        "completed",
    )
    .expect("空复盘补录");
    assert_eq!(with_backfill.active_review.as_ref().unwrap().items.len(), 1);
    let finished =
        DailyReviewService::complete_review(&mut database, "2026-12-04").expect("补录后完成空复盘");
    assert!(finished.active_review.is_none());
    assert_eq!(
        review_status(&database, "2026-12-04"),
        ("completed".to_string(), 0)
    );
    assert!(!snapshot(&database, "2026-12-07").can_start_previous_review);

    // 已完成的日期不再重复创建，也不能再次开始。
    assert!(
        !DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07"))
            .expect("已完成不重复创建")
    );
    let error =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect_err("已完成不能重新开始");
    assert_eq!(error.code(), "review-not-open");

    // 另一天：空复盘也可以直接确认“昨天没有工作”。
    let no_work_review =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-03", date("2026-12-04"))
            .expect("开始空复盘");
    assert_eq!(
        no_work_review.active_review.as_ref().unwrap().work_date,
        "2026-12-03"
    );
    DailyReviewService::confirm_no_work(&mut database, "2026-12-03").expect("确认无工作");
    assert_eq!(
        review_status(&database, "2026-12-03"),
        ("completed".to_string(), 1)
    );
}

#[test]
fn open_review_remains_resumable_after_calendar_change_to_rest_day() {
    let (_dir, paths, mut database) = open("review-calendar-change");
    let first = create_item(&mut database, "虚构上午工作");
    let second = create_item(&mut database, "虚构下午工作");
    seed_plan(
        &database,
        "2026-12-04",
        &[(&first, "虚构上午工作"), (&second, "虚构下午工作")],
    );
    DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07")).expect("待复盘");
    let started =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect("开始复盘");
    let first_item_id = started.active_review.as_ref().unwrap().items[0].id.clone();
    DailyReviewService::confirm_item(&mut database, &first_item_id, "progressed")
        .expect("保存第一项");

    // 日期后来被改为休息日，已确认的复盘仍必须可以续接。
    CalendarService::set_override(
        &mut database,
        "2026-12-04",
        DAY_TYPE_RESTDAY,
        Some("公司临时调整"),
    )
    .expect("改为休息日");
    drop(database);
    let mut database = Database::initialize(&paths).expect("重启数据库");

    let resumed = snapshot(&database, "2026-12-07");
    assert_eq!(resumed.previous_workday, "2026-12-03");
    assert_eq!(resumed.active_work_date(), Some("2026-12-04"));
    assert_eq!(resumed.active_review.as_ref().unwrap().confirmed_count, 1);
    let continued =
        DailyReviewService::start_review_as_of(&mut database, "2026-12-04", date("2026-12-07"))
            .expect("休息日仍可续接已有复盘");
    let active = continued.active_review.as_ref().expect("续接后的复盘");
    assert_eq!(active.status, "in_progress");
    assert_eq!(active.items[0].result.as_deref(), Some("progressed"));
    assert_eq!(status_of(&database, &first), WORK_ITEM_STATUS_IN_PROGRESS);

    let second_item_id = active.items[1].id.clone();
    DailyReviewService::confirm_item(&mut database, &second_item_id, "completed")
        .expect("保存第二项");
    DailyReviewService::complete_review(&mut database, "2026-12-04").expect("完成复盘");
    assert_eq!(
        review_status(&database, "2026-12-04"),
        ("completed".to_string(), 0)
    );
    assert_eq!(
        review_item_result(&database, "2026-12-04", "虚构上午工作").as_deref(),
        Some("progressed")
    );
    assert_eq!(status_of(&database, &second), WORK_ITEM_STATUS_COMPLETED);

    // 新的上个工作日（12-03）没有计划，不自动生成待复盘。
    assert!(
        !DailyReviewService::ensure_due_review_as_of(&mut database, date("2026-12-07"))
            .expect("无计划不自动生成")
    );
}

/// 编译期检查：错误码稳定（避免测试与 IPC 契约漂移）。
#[test]
fn stable_error_codes_are_exposed() {
    assert_eq!(ReviewError::ItemsPending.code(), "review-items-pending");
    assert_eq!(ReviewError::NotOpen.code(), "review-not-open");
}
