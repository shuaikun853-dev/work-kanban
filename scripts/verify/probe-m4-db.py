#!/usr/bin/env python3
"""M4 阶段联测只读数据库探针。

只读取隔离 Debug 数据库，输出日报快照计数、状态和稳定事项 ID；不输出标题、项目名
或进度正文，不修改任何数据。

运行：
  python scripts/verify/probe-m4-db.py --database <path> [--stage first|cleaned]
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


def fail(code: str, message: str) -> None:
    print(f"PROBE_M4_ERROR={code} {message}", file=sys.stderr)
    raise SystemExit(2)


def guarded_path(raw: str) -> Path:
    path = Path(raw)
    if not path.is_absolute():
        fail("relative-path", "数据库路径必须是绝对路径")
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


def scalar(connection: sqlite3.Connection, sql: str) -> int:
    return int(connection.execute(sql).fetchone()[0])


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
            for row in connection.execute("SELECT name FROM schema_migrations ORDER BY version")
        ]
        snapshots = []
        for row in connection.execute(
            "SELECT work_date, review_status, summary_json, generated_at, updated_at "
            "FROM daily_report_snapshots ORDER BY work_date"
        ):
            try:
                body = json.loads(row[2])
            except json.JSONDecodeError:
                fail("invalid-snapshot-json", row[0])
            items = body.get("items", [])
            completed_items = body.get("completedItems", [])
            snapshots.append(
                {
                    "workDate": row[0],
                    "reviewStatus": row[1],
                    "generatedAt": row[3],
                    "updatedAt": row[4],
                    "itemCount": len(items),
                    "workItemIds": [item.get("workItemId") for item in items],
                    "results": [item.get("result") for item in items],
                    "completedItemCount": len(completed_items),
                    "completedWorkItemIds": [
                        item.get("workItemId") for item in completed_items
                    ],
                }
            )
        duplicate_dates = scalar(
            connection,
            "SELECT COUNT(*) FROM (SELECT work_date FROM daily_report_snapshots "
            "GROUP BY work_date HAVING COUNT(*) > 1)",
        )
        table_counts = {
            table: scalar(connection, f"SELECT COUNT(*) FROM {table}")
            for table in (
                "projects",
                "work_items",
                "daily_plans",
                "daily_plan_items",
                "daily_reviews",
                "daily_review_items",
                "work_logs",
                "work_item_history",
                "daily_report_snapshots",
                "calendar_days",
            )
        }
        reviews = [
            {"workDate": row[0], "status": row[1], "noWorkConfirmed": bool(row[2])}
            for row in connection.execute(
                "SELECT work_date, status, no_work_confirmed FROM daily_reviews ORDER BY work_date"
            )
        ]
        print(
            "PROBE_M4_OK="
            + json.dumps(
                {
                    "stage": args.stage,
                    "schemaVersion": version,
                    "latestSchemaExpected": SCHEMA_VERSION,
                    "integrity": integrity,
                    "migrationCount": len(migrations),
                    "hasMigration0013": "0013_daily_report_snapshots" in migrations,
                    "tableCounts": table_counts,
                    "duplicateSnapshotDates": duplicate_dates,
                    "snapshots": snapshots,
                    "reviews": reviews,
                },
                ensure_ascii=False,
            )
        )
    finally:
        connection.close()


if __name__ == "__main__":
    main()
