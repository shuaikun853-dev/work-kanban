//! M3-01 中国大陆工作日历集成测试。
//!
//! 覆盖：内置 2025～2027 官方数据、周历默认推断、官方调休工作日、法定节假日、
//! 上一个工作日计算（周一复盘周五、节后回退）、手动覆盖优先级与持久化、月度视图来源。

mod support;

use support::TestDir;
use workmanager_core::{
    CalendarService, DAY_TYPE_RESTDAY, DAY_TYPE_WORKDAY, Database, PortablePaths, SOURCE_DEFAULT,
    SOURCE_MANUAL, SOURCE_OFFICIAL,
};

fn open(label: &str) -> (TestDir, PortablePaths, Database) {
    let dir = TestDir::new(label);
    let paths = dir.release_paths();
    let mut database = Database::initialize(&paths).expect("初始化测试数据库");
    CalendarService::import_builtin(&mut database).expect("导入内置官方日历");
    (dir, paths, database)
}

fn day_type(database: &Database, date: &str) -> String {
    CalendarService::day(database, date)
        .expect("读取日历")
        .day_type
}

fn source(database: &Database, date: &str) -> String {
    CalendarService::day(database, date)
        .expect("读取日历")
        .source
}

#[test]
fn builtin_calendar_covers_holidays_adjusted_workdays_and_previous_workday() {
    let (_dir, _paths, database) = open("calendar-builtin");

    // 法定节假日：2026 国庆 10-01 至 10-07 休息。
    assert_eq!(day_type(&database, "2026-10-01"), DAY_TYPE_RESTDAY);
    assert_eq!(source(&database, "2026-10-01"), SOURCE_OFFICIAL);
    // 官方调休：2026-09-20 周日上班。
    assert_eq!(day_type(&database, "2026-09-20"), DAY_TYPE_WORKDAY);
    assert_eq!(source(&database, "2026-09-20"), SOURCE_OFFICIAL);
    // 普通周末：无官方数据，按周历推断。
    assert_eq!(day_type(&database, "2026-12-05"), DAY_TYPE_RESTDAY);
    assert_eq!(source(&database, "2026-12-05"), SOURCE_DEFAULT);
    // 普通工作日：默认推断。
    assert_eq!(day_type(&database, "2026-12-07"), DAY_TYPE_WORKDAY);
    assert_eq!(source(&database, "2026-12-07"), SOURCE_DEFAULT);

    // 周一复盘周五。
    assert_eq!(
        CalendarService::previous_workday(&database, "2026-12-07").expect("上个工作日"),
        "2026-12-04"
    );
    // 国庆假期后第一个工作日回退到 09-30。
    assert_eq!(
        CalendarService::previous_workday(&database, "2026-10-08").expect("上个工作日"),
        "2026-09-30"
    );
    // 端午假期后回退到 06-18。
    assert_eq!(
        CalendarService::previous_workday(&database, "2026-06-22").expect("上个工作日"),
        "2026-06-18"
    );
    // 2027-02-14 是官方调休上班的周日，2027-02-15 的上个工作日是它。
    assert_eq!(
        CalendarService::previous_workday(&database, "2027-02-15").expect("上个工作日"),
        "2027-02-14"
    );
    // 2025 数据同样可用：2025-10-09 的上个工作日是 09-30。
    assert_eq!(
        CalendarService::previous_workday(&database, "2025-10-09").expect("上个工作日"),
        "2025-09-30"
    );
}

#[test]
fn manual_override_wins_over_official_and_default_and_is_persistent() {
    let (_dir, paths, mut database) = open("calendar-override");

    // 周末加班：把普通周六设为工作日，优先级最高。
    CalendarService::set_override(
        &mut database,
        "2026-12-05",
        DAY_TYPE_WORKDAY,
        Some("公司临时加班"),
    )
    .expect("设置手动工作日");
    let day = CalendarService::day(&database, "2026-12-05").expect("读取日历");
    assert_eq!(day.day_type, DAY_TYPE_WORKDAY);
    assert_eq!(day.source, SOURCE_MANUAL);
    assert_eq!(day.note.as_deref(), Some("公司临时加班"));
    assert_eq!(
        CalendarService::previous_workday(&database, "2026-12-07").expect("上个工作日"),
        "2026-12-05"
    );

    // 官方例外的反向覆盖：10-01 原本休息，手动改为工作日。
    CalendarService::set_override(&mut database, "2026-10-01", DAY_TYPE_WORKDAY, None)
        .expect("覆盖官方休息日");
    assert_eq!(day_type(&database, "2026-10-01"), DAY_TYPE_WORKDAY);
    assert_eq!(source(&database, "2026-10-01"), SOURCE_MANUAL);

    // 清除后回到官方休息日，而不是默认工作日。
    CalendarService::clear_override(&mut database, "2026-10-01").expect("清除覆盖");
    assert_eq!(day_type(&database, "2026-10-01"), DAY_TYPE_RESTDAY);
    assert_eq!(source(&database, "2026-10-01"), SOURCE_OFFICIAL);

    // 关闭重开后手动覆盖仍存在。
    drop(database);
    let database = Database::initialize(&paths).expect("重新打开数据库");
    assert_eq!(source(&database, "2026-12-05"), SOURCE_MANUAL);

    // 清除周末覆盖后回到默认休息日。
    let mut database = database;
    CalendarService::clear_override(&mut database, "2026-12-05").expect("清除覆盖");
    assert_eq!(day_type(&database, "2026-12-05"), DAY_TYPE_RESTDAY);
    assert_eq!(source(&database, "2026-12-05"), SOURCE_DEFAULT);
    // 清除不存在的覆盖保持幂等。
    CalendarService::clear_override(&mut database, "2026-12-06").expect("幂等清除");
}

#[test]
fn manual_rest_day_removes_workday_from_previous_workday_chain() {
    let (_dir, _paths, mut database) = open("calendar-rest-override");

    CalendarService::set_override(
        &mut database,
        "2026-12-04",
        DAY_TYPE_RESTDAY,
        Some("公司休假"),
    )
    .expect("设置休息日");
    assert_eq!(
        CalendarService::previous_workday(&database, "2026-12-07").expect("上个工作日"),
        "2026-12-03"
    );
}

#[test]
fn month_view_includes_default_and_official_sources() {
    let (_dir, _paths, database) = open("calendar-month");

    let month = CalendarService::month(&database, 2026, 10).expect("读取 2026 年 10 月");
    assert_eq!(month.days.len(), 31);
    let first = month.day("2026-10-01").expect("10-01");
    assert_eq!(first.day_type, DAY_TYPE_RESTDAY);
    assert_eq!(first.source, SOURCE_OFFICIAL);
    assert_eq!(first.note.as_deref(), Some("国庆节"));
    let eighth = month.day("2026-10-08").expect("10-08");
    assert_eq!(eighth.day_type, DAY_TYPE_WORKDAY);
    assert_eq!(eighth.source, SOURCE_DEFAULT);
    let tenth = month.day("2026-10-10").expect("10-10");
    assert_eq!(tenth.day_type, DAY_TYPE_WORKDAY);
    assert_eq!(tenth.source, SOURCE_OFFICIAL);

    assert!(CalendarService::month(&database, 2026, 13).is_err());
    assert!(CalendarService::month(&database, 2026, 0).is_err());
}

#[test]
fn invalid_dates_and_day_types_are_rejected() {
    let (_dir, _paths, mut database) = open("calendar-invalid");

    assert!(CalendarService::day(&database, "2026-2-1").is_err());
    assert!(CalendarService::is_workday(&database, "2026-02-30").is_err());
    assert!(
        CalendarService::set_override(&mut database, "2026-12-07", "holiday", None).is_err(),
        "未知日期类型必须拒绝"
    );
    assert!(
        CalendarService::set_override(
            &mut database,
            "2026-12-07",
            DAY_TYPE_WORKDAY,
            Some(&"注".repeat(201))
        )
        .is_err(),
        "超长备注必须拒绝"
    );
}
