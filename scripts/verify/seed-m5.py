#!/usr/bin/env python3
"""M5 阶段联测种子：在隔离目录创建 schema 13 数据库并写入全部虚构夹具。

设计目标（与本轮 M5 UI 联测一一对应）：
- 自己执行仓库真实 migration 0001～0013（`crates/workmanager-core/migrations/*.sql`），
  写入 `schema_migrations` 并设置 `PRAGMA user_version=13`；应用首次启动后由真实
  migration 引擎升级到 schema 15（0014_attachments → 0015_focus_events_independent_retention）。
  schema 13 没有 attachments 表，
  因此本种子绝不写附件行；附件只能由 UI 启动后通过真实命令新增。
- 日期全部相对“今天”的 Asia/Shanghai 业务日期计算，任意运行日都成立：
  * DUE      已完成，进入完成状态 = 今天 - 3 个日历月（到期日 = 进入日 + 3 月，当天即到期）；
  * FRESH    已完成，进入完成状态 = 今天 - 2 个日历月（未到期）；
  * ABANDONED 已放弃，进入放弃状态 = 今天 - 4 个日历月（到期）；
  * OPEN     进行中，updated_at = 今天 - 2 年（永不清理）；
  * ATTACH   进行中，供 UI 附件关联/失效/重选场景使用；
  * W = 今天 - 1 个日历月（每日计划 + 复盘 + 日报快照，保留期内）；
  * O = 今天 - 12 个日历月（正好一年，每日数据到期）；
  * K = 今天 - 11 个日历月（未到期，快照必须含 DUE 的稳定 ID 与标题）。
- 备份目录写入两份“手工备份”：损坏文件（b"not a sqlite database"）与合法 schema 13
  旧库（含一条进行中事项）；文件名的 stamp/后缀符合 Rust 端 `workmanager-backup-*` 约定。
- 附件测试文件、pick-path.txt 都由种子生成并输出 SHA-256；pick-path.txt 是
  WORKMANAGER_TEST_ATTACHMENT_PATH=@<file> 接缝的“下一次选择路径”。

安全：
- 目标根目录、数据库目标、文件目录、备份目录全部先经原生路径守卫
  （guard-t1-04-path.ps1），拒绝测试根之外、正式目录、已存在数据库/重解析点；
- 只在 D:\\WorkManager-test-data 下的本轮隔离目录写入，绝不触碰 D:\\WorkManager；
- 只写虚构数据；不输出标题/路径以外的业务正文。

运行：
  python scripts/verify/seed-m5.py --root <root> --database <root>\\app\\data\\database\\work.db \\
      --files-dir <root>\\files --backups-dir <root>\\app\\data\\backups
"""

from __future__ import annotations

import argparse
import calendar
import hashlib
import json
import sqlite3
import sys
from datetime import date, datetime, time, timedelta, timezone
from pathlib import Path
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from t1_04_path_guard import PathGuardError, assert_guarded_path  # noqa: E402

TEST_ROOT = Path(r"D:\WorkManager-test-data")
REPO_ROOT = Path(__file__).resolve().parents[2]
MIGRATIONS_DIR = REPO_ROOT / "crates" / "workmanager-core" / "migrations"
SCHEMA_VERSION = 13

MIGRATION_NAMES = [
    "0001_initial_foundation",
    "0002_projects",
    "0003_work_items",
    "0004_work_item_creation_groups",
    "0005_work_item_work_link",
    "0006_creation_group_source_project",
    "0007_work_item_status_history",
    "0008_subtasks",
    "0009_daily_work_management",
    "0010_work_item_history_daily_events",
    "0011_daily_plan_restore_watermark",
    "0012_daily_review_and_calendar",
    "0013_daily_report_snapshots",
]

PROJECT_ID = "m5-project-fixture"
PROJECT_NAME = "虚构 M5 项目"
DUE_ID = "m5-item-due"
FRESH_ID = "m5-item-fresh"
ABANDONED_ID = "m5-item-abandoned"
OPEN_ID = "m5-item-open"
ATTACH_ID = "m5-item-attach"
OLD_BACKUP_ITEM_ID = "m5-old-backup-item"

DUE_TITLE = "虚构到期已完成工作"
FRESH_TITLE = "虚构未到期已完成工作"
ABANDONED_TITLE = "虚构到期已放弃工作"
OPEN_TITLE = "虚构长期进行中工作"
ATTACH_TITLE = "虚构附件关联工作"
OLD_BACKUP_TITLE = "虚构旧备份事项"

W_PLAN_TITLE = "虚构到期已完成工作（计划时标题）"
W_REVIEW_TITLE = "虚构到期已完成工作（复盘时标题）"
O_ITEM_TITLE = "虚构一年前计划事项"

CORRUPT_BACKUP = "workmanager-backup-20260101T010101123-dead.db"
OLD_SCHEMA_BACKUP = "workmanager-backup-20260102T020202456-beef.db"

ORIGINAL_ATTACHMENT_NAME = "虚构附件-原始.txt"
REPLACEMENT_ATTACHMENT_NAME = "虚构附件-重选.txt"
PICK_PATH_NAME = "pick-path.txt"
CREATED_ITEM_TITLE = "虚构恢复验证工作"

BUSINESS_TZ = ZoneInfo("Asia/Shanghai")


def fail(code: str, message: str) -> None:
    print(f"SEED_M5_ERROR={code} {message}", file=sys.stderr)
    raise SystemExit(2)


def add_months(value: date, months: int) -> date:
    """按日历月加减；目标月没有对应日时取该月最后一天（Rust checked_add_months 同义）。"""
    total = value.year * 12 + (value.month - 1) + months
    year, month_index = divmod(total, 12)
    month = month_index + 1
    day = min(value.day, calendar.monthrange(year, month)[1])
    return date(year, month, day)


def business_noon_utc(value: date) -> str:
    """业务日 12:00+08 → UTC RFC3339 毫秒（例如 2026-09-11T04:00:00.000Z）。"""
    stamp = datetime.combine(value, time(12, 0, 0), tzinfo=BUSINESS_TZ)
    return stamp.astimezone(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def utc_stamp(moment: datetime) -> str:
    return moment.astimezone(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def business_month_text(value: date) -> str:
    return value.strftime("%Y-%m")


def natural_week(value: date) -> tuple[date, date]:
    start = value - timedelta(days=value.weekday())
    return start, start + timedelta(days=6)


def sha256_bytes(payload: bytes) -> str:
    return hashlib.sha256(payload).hexdigest()


def guarded_directory(kind: str, path: Path, label: str) -> None:
    try:
        assert_guarded_path(kind, path)
    except PathGuardError as error:
        fail("native-path-guard", f"{label}: {error}")
    try:
        path.resolve(strict=True).relative_to(TEST_ROOT.resolve())
    except (FileNotFoundError, ValueError):
        fail("outside-test-root", f"{label} 不存在或不在 {TEST_ROOT} 下")


def apply_schema(connection: sqlite3.Connection) -> None:
    """按顺序执行仓库真实 0001～0013 SQL，并写入与 Rust 引擎一致的审计行。"""
    for index, name in enumerate(MIGRATION_NAMES, start=1):
        migration_path = MIGRATIONS_DIR / f"{name}.sql"
        if not migration_path.is_file():
            fail("missing-migration", str(migration_path))
        connection.executescript(migration_path.read_text(encoding="utf-8"))
        connection.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?, ?, ?)",
            (index, name, "2026-01-01T00:00:00.000Z"),
        )
    connection.execute(f"PRAGMA user_version={SCHEMA_VERSION}")


def insert_history(
    connection: sqlite3.Connection,
    history_id: str,
    work_item_id: str,
    event_type: str,
    old_status: str,
    new_status: str,
    occurred_at: str,
) -> None:
    connection.execute(
        "INSERT INTO work_item_history "
        "(id, work_item_id, event_type, old_status, new_status, occurred_at) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        (history_id, work_item_id, event_type, old_status, new_status, occurred_at),
    )


def insert_work_item(
    connection: sqlite3.Connection,
    item_id: str,
    title: str,
    status: str,
    project_id: str | None,
    updated_at: str,
) -> None:
    connection.execute(
        "INSERT INTO work_items "
        "(id, project_id, title, lifecycle_status, importance, urgency, due_date, "
        "description, work_link, pinned_rank, created_at, updated_at) "
        "VALUES (?, ?, ?, ?, NULL, NULL, NULL, NULL, NULL, NULL, ?, ?)",
        (item_id, project_id, title, status, updated_at, updated_at),
    )


def snapshot_body(
    work_date: str,
    review_status: str,
    items: list[dict],
    completed_items: list[dict] | None = None,
) -> str:
    body = {
        "schemaVersion": 1,
        "workDate": work_date,
        "reviewStatus": review_status,
        "noWorkConfirmed": False,
        "items": items,
        "completedItems": completed_items or [],
    }
    return json.dumps(body, ensure_ascii=False)


def create_backup_database(path: Path, created_at: str) -> None:
    """创建一份合法 schema 13 旧备份数据库；只含一条固定 ID 的进行中事项。"""
    connection = sqlite3.connect(path)
    try:
        connection.execute("PRAGMA foreign_keys=ON")
        apply_schema(connection)
        insert_work_item(
            connection,
            OLD_BACKUP_ITEM_ID,
            OLD_BACKUP_TITLE,
            "in_progress",
            None,
            created_at,
        )
        insert_history(
            connection,
            "m5-history-old-backup-started",
            OLD_BACKUP_ITEM_ID,
            "started",
            "not_started",
            "in_progress",
            created_at,
        )
        connection.commit()
        integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
        if integrity != "ok":
            fail("backup-integrity", str(integrity))
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version != SCHEMA_VERSION:
            fail("backup-schema", f"期望 {SCHEMA_VERSION}，实际 {version}")
        connection.execute("PRAGMA journal_mode=DELETE")
    finally:
        connection.close()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", required=True)
    parser.add_argument("--database", required=True)
    parser.add_argument("--files-dir", required=True)
    parser.add_argument("--backups-dir", required=True)
    args = parser.parse_args()

    root = Path(args.root)
    database = Path(args.database)
    files_dir = Path(args.files_dir)
    backups_dir = Path(args.backups_dir)
    if not database.is_absolute() or not files_dir.is_absolute() or not backups_dir.is_absolute():
        fail("relative-path", "所有路径必须是绝对路径")
    expected_database = (root / "app" / "data" / "database" / "work.db").resolve()
    expected_files = (root / "files").resolve()
    expected_backups = (root / "app" / "data" / "backups").resolve()
    if database.resolve() != expected_database:
        fail("unexpected-database", str(database))
    if files_dir.resolve() != expected_files or backups_dir.resolve() != expected_backups:
        fail("unexpected-directory", "文件/备份目录必须是本轮根目录下的固定子目录")
    if database.exists():
        fail("database-exists", "目标数据库已存在；拒绝覆盖旧数据库")

    # 1. 原生路径守卫：所有写入目标先于任何文件/数据库操作确认身份。
    try:
        assert_guarded_path("test-root", TEST_ROOT)
        assert_guarded_path("uat-root", root)
        assert_guarded_path("database-target", database)
        assert_guarded_path("uat-root", files_dir)
        assert_guarded_path("uat-root", backups_dir)
    except PathGuardError as error:
        fail("native-path-guard", str(error))
    guarded_directory("uat-root", root, "本轮根目录")
    guarded_directory("uat-root", files_dir, "附件文件目录")
    guarded_directory("uat-root", backups_dir, "备份目录")
    if not database.parent.is_dir():
        fail("missing-database-parent", "数据库父目录必须由编排脚本预先创建")

    # 2. 相对今天的 Asia/Shanghai 业务日期。
    today = datetime.now(BUSINESS_TZ).date()
    due_entered = add_months(today, -3)
    fresh_entered = add_months(today, -2)
    abandoned_entered = add_months(today, -4)
    open_updated = add_months(today, -24)
    attach_updated = today
    w_date = add_months(today, -1)
    o_date = add_months(today, -12)
    k_date = add_months(today, -11)
    w_week_start, w_week_end = natural_week(w_date)
    due_on = add_months(due_entered, 3)

    due_entered_at = business_noon_utc(due_entered)
    fresh_entered_at = business_noon_utc(fresh_entered)
    abandoned_entered_at = business_noon_utc(abandoned_entered)
    open_updated_at = business_noon_utc(open_updated)
    attach_updated_at = business_noon_utc(attach_updated)
    old_backup_created_at = business_noon_utc(add_months(today, -6))

    due_log_date = add_months(today, -1)
    now_stamp = utc_stamp(datetime.now(timezone.utc))
    connection = sqlite3.connect(database)
    try:
        connection.execute("PRAGMA foreign_keys=ON")
        apply_schema(connection)

        # 3. 项目与五个生命周期事项。
        connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, ?, 0, ?, ?)",
            (PROJECT_ID, PROJECT_NAME, now_stamp, now_stamp),
        )

        insert_work_item(connection, DUE_ID, DUE_TITLE, "completed", PROJECT_ID, due_entered_at)
        # 同一天两条历史：started 与 completed 都在该业务日 12:00+08，write_order 决定顺序。
        insert_history(
            connection,
            "m5-history-due-started",
            DUE_ID,
            "started",
            "not_started",
            "in_progress",
            due_entered_at,
        )
        insert_history(
            connection,
            "m5-history-due-completed",
            DUE_ID,
            "completed",
            "in_progress",
            "completed",
            due_entered_at,
        )

        insert_work_item(connection, FRESH_ID, FRESH_TITLE, "completed", PROJECT_ID, fresh_entered_at)
        insert_history(
            connection,
            "m5-history-fresh-completed",
            FRESH_ID,
            "completed",
            "in_progress",
            "completed",
            fresh_entered_at,
        )

        insert_work_item(
            connection, ABANDONED_ID, ABANDONED_TITLE, "abandoned", PROJECT_ID, abandoned_entered_at
        )
        insert_history(
            connection,
            "m5-history-abandoned-started",
            ABANDONED_ID,
            "started",
            "not_started",
            "in_progress",
            abandoned_entered_at,
        )
        insert_history(
            connection,
            "m5-history-abandoned-abandoned",
            ABANDONED_ID,
            "abandoned",
            "in_progress",
            "abandoned",
            abandoned_entered_at,
        )

        insert_work_item(connection, OPEN_ID, OPEN_TITLE, "in_progress", PROJECT_ID, open_updated_at)
        insert_history(
            connection,
            "m5-history-open-started",
            OPEN_ID,
            "started",
            "not_started",
            "in_progress",
            open_updated_at,
        )

        insert_work_item(
            connection, ATTACH_ID, ATTACH_TITLE, "in_progress", PROJECT_ID, attach_updated_at
        )
        insert_history(
            connection,
            "m5-history-attach-started",
            ATTACH_ID,
            "started",
            "not_started",
            "in_progress",
            attach_updated_at,
        )

        # DUE 的进度记录与子任务：清理时应随档案级联删除。
        connection.execute(
            "INSERT INTO work_logs "
            "(id, work_item_id, work_date, what_done, current_progress, problem, solution, "
            "next_step, created_at) "
            "VALUES (?, ?, ?, ?, ?, NULL, NULL, ?, ?)",
            (
                "m5-log-due",
                DUE_ID,
                due_log_date.isoformat(),
                "虚构到期工作进度",
                "虚构进度一半",
                "虚构下一步",
                business_noon_utc(due_log_date),
            ),
        )
        connection.execute(
            "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) "
            "VALUES (?, ?, ?, 0, 1)",
            ("m5-subtask-due", DUE_ID, "虚构到期子任务"),
        )

        # 4. W：今天 - 1 个日历月；计划、复盘、日报快照都指向 DUE 的稳定 ID。
        w_plan_id = f"m5-plan-{w_date.isoformat()}"
        w_plan_item_id = f"m5-plan-item-{w_date.isoformat()}"
        connection.execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) VALUES (?, ?, ?, ?)",
            (w_plan_id, w_date.isoformat(), now_stamp, now_stamp),
        )
        connection.execute(
            "INSERT INTO daily_plan_items "
            "(id, daily_plan_id, work_item_id, project_id, work_title_snapshot, "
            "project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) "
            "VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?, 0)",
            (
                w_plan_item_id,
                w_plan_id,
                DUE_ID,
                PROJECT_ID,
                W_PLAN_TITLE,
                PROJECT_NAME,
                now_stamp,
                now_stamp,
            ),
        )
        connection.execute(
            "INSERT INTO daily_reviews "
            "(work_date, status, no_work_confirmed, started_at, completed_at, skipped_at, updated_at) "
            "VALUES (?, 'completed', 0, ?, ?, NULL, ?)",
            (
                w_date.isoformat(),
                f"{w_date.isoformat()}T01:00:00.000Z",
                f"{w_date.isoformat()}T02:00:00.000Z",
                f"{w_date.isoformat()}T02:00:00.000Z",
            ),
        )
        connection.execute(
            "INSERT INTO daily_review_items "
            "(id, work_date, plan_item_id, work_item_id, title_snapshot, project_name_snapshot, "
            "source, result, sort_order, created_at, updated_at) "
            "VALUES (?, ?, ?, ?, ?, ?, 'planned', 'completed', 1, ?, ?)",
            (
                f"m5-review-item-{w_date.isoformat()}",
                w_date.isoformat(),
                w_plan_item_id,
                DUE_ID,
                W_REVIEW_TITLE,
                PROJECT_NAME,
                f"{w_date.isoformat()}T01:00:00.000Z",
                f"{w_date.isoformat()}T02:00:00.000Z",
            ),
        )
        connection.execute(
            "INSERT INTO daily_report_snapshots "
            "(work_date, review_status, summary_json, generated_at, updated_at) "
            "VALUES (?, 'completed', ?, ?, ?)",
            (
                w_date.isoformat(),
                snapshot_body(
                    w_date.isoformat(),
                    "completed",
                    [
                        {
                            "key": f"plan:{w_plan_item_id}",
                            "workItemId": DUE_ID,
                            "title": W_REVIEW_TITLE,
                            "projectId": PROJECT_ID,
                            "projectName": PROJECT_NAME,
                            "source": "planned",
                            "result": "completed",
                            "summary": "虚构进度摘要",
                            "nextStep": None,
                            "sortOrder": 1,
                        }
                    ],
                ),
                now_stamp,
                now_stamp,
            ),
        )

        # 5. O：今天 - 12 个日历月，正好一年；计划 + 复盘 + 快照都应在清理时删除。
        o_plan_id = f"m5-plan-{o_date.isoformat()}"
        o_plan_item_id = f"m5-plan-item-{o_date.isoformat()}"
        connection.execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) VALUES (?, ?, ?, ?)",
            (o_plan_id, o_date.isoformat(), now_stamp, now_stamp),
        )
        connection.execute(
            "INSERT INTO daily_plan_items "
            "(id, daily_plan_id, work_item_id, project_id, work_title_snapshot, "
            "project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) "
            "VALUES (?, ?, NULL, NULL, ?, NULL, 1, ?, ?, 0)",
            (o_plan_item_id, o_plan_id, O_ITEM_TITLE, now_stamp, now_stamp),
        )
        connection.execute(
            "INSERT INTO daily_reviews "
            "(work_date, status, no_work_confirmed, started_at, completed_at, skipped_at, updated_at) "
            "VALUES (?, 'completed', 0, ?, ?, NULL, ?)",
            (
                o_date.isoformat(),
                f"{o_date.isoformat()}T01:00:00.000Z",
                f"{o_date.isoformat()}T02:00:00.000Z",
                f"{o_date.isoformat()}T02:00:00.000Z",
            ),
        )
        connection.execute(
            "INSERT INTO daily_report_snapshots "
            "(work_date, review_status, summary_json, generated_at, updated_at) "
            "VALUES (?, 'completed', ?, ?, ?)",
            (
                o_date.isoformat(),
                snapshot_body(
                    o_date.isoformat(),
                    "completed",
                    [
                        {
                            "key": f"plan:{o_plan_item_id}",
                            "workItemId": None,
                            "title": O_ITEM_TITLE,
                            "projectId": None,
                            "projectName": None,
                            "source": "planned",
                            "result": None,
                            "summary": "旧快照：虚构一年前摘要",
                            "nextStep": None,
                            "sortOrder": 1,
                        }
                    ],
                ),
                now_stamp,
                now_stamp,
            ),
        )

        # 6. K：今天 - 11 个日历月，未到期；快照含 DUE 的 ID 与标题（清理前快照复核所需）。
        k_plan_id = f"m5-plan-{k_date.isoformat()}"
        k_plan_item_id = f"m5-plan-item-{k_date.isoformat()}"
        connection.execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) VALUES (?, ?, ?, ?)",
            (k_plan_id, k_date.isoformat(), now_stamp, now_stamp),
        )
        connection.execute(
            "INSERT INTO daily_plan_items "
            "(id, daily_plan_id, work_item_id, project_id, work_title_snapshot, "
            "project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) "
            "VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?, 0)",
            (
                k_plan_item_id,
                k_plan_id,
                DUE_ID,
                PROJECT_ID,
                DUE_TITLE,
                PROJECT_NAME,
                now_stamp,
                now_stamp,
            ),
        )
        connection.execute(
            "INSERT INTO daily_report_snapshots "
            "(work_date, review_status, summary_json, generated_at, updated_at) "
            "VALUES (?, 'not_started', ?, ?, ?)",
            (
                k_date.isoformat(),
                snapshot_body(
                    k_date.isoformat(),
                    "not_started",
                    [
                        {
                            "key": f"plan:{k_plan_item_id}",
                            "workItemId": DUE_ID,
                            "title": DUE_TITLE,
                            "projectId": PROJECT_ID,
                            "projectName": PROJECT_NAME,
                            "source": "planned",
                            "result": None,
                            "summary": None,
                            "nextStep": None,
                            "sortOrder": 1,
                        }
                    ],
                ),
                now_stamp,
                now_stamp,
            ),
        )

        connection.commit()

        checks = connection.execute("PRAGMA foreign_key_check").fetchall()
        if checks:
            fail("foreign-key-violation", str(checks[:3]))
        integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
        if integrity != "ok":
            fail("integrity", str(integrity))
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version != SCHEMA_VERSION:
            fail("schema-version", f"期望 {SCHEMA_VERSION}，实际 {version}")
        if connection.execute(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='attachments'"
        ).fetchone()[0]:
            fail("unexpected-attachments-table", "schema 13 不应存在 attachments 表")
        work_items = connection.execute("SELECT COUNT(*) FROM work_items").fetchone()[0]
    finally:
        connection.close()

    # 7. 备份目录：损坏备份 + 合法 schema 13 旧备份（文件名符合 Rust 端解析规则）。
    corrupt_path = backups_dir / CORRUPT_BACKUP
    corrupt_path.write_bytes(b"not a sqlite database")
    old_backup_path = backups_dir / OLD_SCHEMA_BACKUP
    create_backup_database(old_backup_path, old_backup_created_at)

    # 8. 附件测试文件与 pick-path.txt（接缝读取该文件内容作为下一次选择的路径）。
    original_path = files_dir / ORIGINAL_ATTACHMENT_NAME
    replacement_path = files_dir / REPLACEMENT_ATTACHMENT_NAME
    original_bytes = "虚构附件原始内容：仅用于 M5 界面联测。\n".encode("utf-8")
    replacement_bytes = "虚构附件重选内容：与原始文件不同。\n第二行。\n".encode("utf-8")
    original_path.write_bytes(original_bytes)
    replacement_path.write_bytes(replacement_bytes)
    pick_path_file = files_dir / PICK_PATH_NAME
    pick_path_file.write_text(str(original_path.resolve()), encoding="utf-8")

    original_hash = sha256_bytes(original_bytes)
    replacement_hash = sha256_bytes(replacement_bytes)
    actual_original_hash = sha256_bytes(original_path.read_bytes())
    actual_replacement_hash = sha256_bytes(replacement_path.read_bytes())
    if actual_original_hash != original_hash or actual_replacement_hash != replacement_hash:
        fail("attachment-hash", "附件测试文件写入后哈希不一致")

    print(
        "SEED_M5_OK="
        + json.dumps(
            {
                "schemaVersion": version,
                "today": today.isoformat(),
                "workItems": work_items,
                "dates": {"w": w_date.isoformat(), "o": o_date.isoformat(), "k": k_date.isoformat()},
                "week": {"from": w_week_start.isoformat(), "to": w_week_end.isoformat()},
                "month": {"value": business_month_text(w_date), "label": f"{w_date.year}年{w_date.month}月"},
                "dueItemId": DUE_ID,
                "freshItemId": FRESH_ID,
                "abandonedItemId": ABANDONED_ID,
                "openItemId": OPEN_ID,
                "attachItemId": ATTACH_ID,
                "oldBackupItemId": OLD_BACKUP_ITEM_ID,
                "dueEnteredOn": due_entered.isoformat(),
                "freshEnteredOn": fresh_entered.isoformat(),
                "abandonedEnteredOn": abandoned_entered.isoformat(),
                "expectedDueOn": due_on.isoformat(),
                "dueOnIsToday": due_on == today,
                "titles": {
                    "due": DUE_TITLE,
                    "fresh": FRESH_TITLE,
                    "abandoned": ABANDONED_TITLE,
                    "open": OPEN_TITLE,
                    "attach": ATTACH_TITLE,
                    "oldBackup": OLD_BACKUP_TITLE,
                    "created": CREATED_ITEM_TITLE,
                },
                "attachmentNames": {
                    "original": ORIGINAL_ATTACHMENT_NAME,
                    "replacement": REPLACEMENT_ATTACHMENT_NAME,
                },
                "attachmentPaths": {
                    "original": str(original_path.resolve()),
                    "replacement": str(replacement_path.resolve()),
                    "pickPathFile": str(pick_path_file.resolve()),
                },
                "hashes": {"original": original_hash, "replacement": replacement_hash},
                "backupFiles": {"corrupt": CORRUPT_BACKUP, "oldSchema": OLD_SCHEMA_BACKUP},
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
