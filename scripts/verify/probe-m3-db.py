#!/usr/bin/env python3
"""M3 阶段联测只读数据库探针。

只读取隔离 Debug 数据库，输出计数、状态、日期和结果枚举；不输出标题、项目名、
进度正文或 SQL 参数，不修改任何数据。

运行：
  python scripts/verify/probe-m3-db.py --database <path> [--stage first|restart|cutoff]
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from t1_04_path_guard import PathGuardError, assert_guarded_path  # noqa: E402

TEST_ROOT = Path(r"D:\WorkManager-test-data")
SCHEMA_VERSION = 13

ITEM_A_ID = "a2222222-2222-4222-8222-222222222222"
ITEM_B_ID = "a3333333-3333-4333-8333-333333333333"


def fail(code: str, message: str) -> None:
    print(f"PROBE_M3_ERROR={code} {message}", file=sys.stderr)
    raise SystemExit(2)


def guarded_path(raw: str) -> Path:
    path = Path(raw)
    if not path.is_absolute():
        fail("relative-path", "数据库路径必须是绝对路径")
    # 原始绝对路径先交给原生守卫；守卫自己解析重解析点/最终路径，不在这里提前 resolve。
    try:
        assert_guarded_path("test-root", TEST_ROOT)
        assert_guarded_path("database", path)
    except PathGuardError as error:
        fail("native-path-guard", str(error))
    try:
        resolved = path.resolve(strict=True)
    except FileNotFoundError:
        fail("missing-database", "数据库不存在")
    try:
        resolved.relative_to(TEST_ROOT.resolve())
    except ValueError:
        fail("outside-test-root", "数据库不在 D:\\WorkManager-test-data 下")
    if not resolved.is_file():
        fail("not-a-file", "数据库路径不是文件")
    return path


def scalar(connection: sqlite3.Connection, sql: str, params=()):
    row = connection.execute(sql, params).fetchone()
    return None if row is None else row[0]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--database", required=True)
    parser.add_argument("--stage", default="generic")
    args = parser.parse_args()

    database = guarded_path(args.database)
    connection = sqlite3.connect(f"{database.as_uri()}?mode=ro", uri=True)
    try:
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
        migrations = [
            row[0]
            for row in connection.execute(
                "SELECT name FROM schema_migrations ORDER BY version"
            )
        ]
        attendance = connection.execute(
            "SELECT work_date, planned_start_at, actual_arrival_at "
            "FROM attendance_records ORDER BY work_date"
        ).fetchall()
        reviews = [
            {
                "workDate": row[0],
                "status": row[1],
                "noWorkConfirmed": bool(row[2]),
                "started": row[3] is not None,
                "completed": row[4] is not None,
                "skipped": row[5] is not None,
            }
            for row in connection.execute(
                "SELECT work_date, status, no_work_confirmed, started_at, completed_at, "
                "skipped_at FROM daily_reviews ORDER BY work_date"
            )
        ]
        review_items = [
            {
                "workDate": row[0],
                "source": row[1],
                "result": row[2],
                "sortOrder": row[3],
                "hasWorkItem": row[4] is not None,
            }
            for row in connection.execute(
                "SELECT work_date, source, result, sort_order, work_item_id "
                "FROM daily_review_items ORDER BY work_date, sort_order"
            )
        ]
        work_items = {
            "itemAStatus": scalar(
                connection, "SELECT lifecycle_status FROM work_items WHERE id = ?", (ITEM_A_ID,)
            ),
            "itemBStatus": scalar(
                connection, "SELECT lifecycle_status FROM work_items WHERE id = ?", (ITEM_B_ID,)
            ),
            "itemACount": scalar(
                connection, "SELECT COUNT(*) FROM work_items WHERE id = ?", (ITEM_A_ID,)
            ),
            "itemBCount": scalar(
                connection, "SELECT COUNT(*) FROM work_items WHERE id = ?", (ITEM_B_ID,)
            ),
        }
        history = [
            {"workItemId": row[0], "eventType": row[1], "oldStatus": row[2], "newStatus": row[3]}
            for row in connection.execute(
                "SELECT work_item_id, event_type, old_status, new_status "
                "FROM work_item_history ORDER BY write_order"
            )
        ]
        logs = [
            {"workDate": row[0], "whatDoneLength": row[1]}
            for row in connection.execute(
                "SELECT work_date, length(trim(what_done)) FROM work_logs ORDER BY write_order"
            )
        ]
        settings = {}
        for key, value_json in connection.execute("SELECT key, value_json FROM settings"):
            try:
                settings[key] = json.loads(value_json)
            except json.JSONDecodeError:
                settings[key] = "<invalid-json>"
        reminder = connection.execute(
            "SELECT last_sent_at, last_sent_for_work_date FROM reminder_state WHERE singleton_id = 1"
        ).fetchone()
        calendar_counts = {
            "official": scalar(
                connection, "SELECT COUNT(*) FROM calendar_days WHERE source = 'official'"
            ),
            "manual": scalar(
                connection, "SELECT COUNT(*) FROM calendar_days WHERE source = 'manual'"
            ),
        }
        print(
            "PROBE_M3_OK="
            + json.dumps(
                {
                    "stage": args.stage,
                    "schemaVersion": version,
                    "latestSchemaExpected": SCHEMA_VERSION,
                    "integrity": integrity,
                    "migrationCount": len(migrations),
                    "hasMigration0012": "0012_daily_review_and_calendar" in migrations,
                    "hasMigration0013": "0013_daily_report_snapshots" in migrations,
                    "attendance": [
                        {
                            "workDate": row[0],
                            "plannedStartAt": row[1],
                            "actualArrivalAt": row[2],
                        }
                        for row in attendance
                    ],
                    "reviews": reviews,
                    "reviewItems": review_items,
                    "workItems": work_items,
                    "history": history,
                    "logs": logs,
                    "settings": settings,
                    "reminder": {"lastSentAt": reminder[0], "lastSentFor": reminder[1]},
                    "calendarCounts": calendar_counts,
                },
                ensure_ascii=False,
            )
        )
    finally:
        connection.close()


if __name__ == "__main__":
    main()
