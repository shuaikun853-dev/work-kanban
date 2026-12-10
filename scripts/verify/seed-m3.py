#!/usr/bin/env python3
"""M3 阶段联测种子：向隔离 Debug 数据库写入虚构计划、事项与上班时间。

- 只接受位于 D:\\WorkManager-test-data 下、已存在且 schema=12 的数据库；
- 使用 mode=rw 打开既有数据库，不创建新库；
- 只写虚构数据，不输出 SQL 参数或业务正文；
- 不删除任何既有数据库文件。

运行：
  python scripts/verify/seed-m3.py --database <path> [--work-date 2026-12-04]
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from t1_04_path_guard import PathGuardError, assert_guarded_path  # noqa: E402

TEST_ROOT = Path(r"D:\WorkManager-test-data")
SCHEMA_VERSION = 13
WORK_DATE = "2026-12-04"

PROJECT_ID = "a1111111-1111-4111-8111-111111111111"
ITEM_A_ID = "a2222222-2222-4222-8222-222222222222"
ITEM_B_ID = "a3333333-3333-4333-8333-333333333333"
PLAN_ID = "a4444444-4444-4444-8444-444444444444"
PLAN_ITEM_A_ID = "a5555555-5555-4555-8555-555555555555"
PLAN_ITEM_B_ID = "a6666666-6666-4666-8666-666666666666"

TITLE_A = "虚构整理商品资料"
TITLE_B = "虚构核对库存明细"
PROJECT_NAME = "虚构客户项目"


def fail(code: str, message: str) -> None:
    print(f"SEED_M3_ERROR={code} {message}", file=sys.stderr)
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
        fail("missing-database", "数据库不存在；先启动一次应用完成初始化")
    try:
        resolved.relative_to(TEST_ROOT.resolve())
    except ValueError:
        fail("outside-test-root", "数据库不在 D:\\WorkManager-test-data 下")
    if not resolved.is_file():
        fail("not-a-file", "数据库路径不是文件")
    return path


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--database", required=True)
    parser.add_argument("--work-date", default=WORK_DATE)
    args = parser.parse_args()

    database = guarded_path(args.database)
    if args.work_date != WORK_DATE:
        fail("unsupported-work-date", "本种子只支持真实历史计划日期 2026-12-04")
    connection = sqlite3.connect(f"{database.as_uri()}?mode=rw", uri=True)
    try:
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version != SCHEMA_VERSION:
            fail("unexpected-schema", f"期望 schema {SCHEMA_VERSION}，实际 {version}")
        for table in ("projects", "work_items", "daily_plans", "daily_review_items"):
            count = connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
            if count != 0:
                fail("not-empty", f"{table} 不是空表；拒绝重复写入")

        timestamp = "2026-12-01T00:00:00.000Z"
        connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, ?, 0, ?, ?)",
            (PROJECT_ID, PROJECT_NAME, timestamp, timestamp),
        )
        for item_id, title in ((ITEM_A_ID, TITLE_A), (ITEM_B_ID, TITLE_B)):
            connection.execute(
                "INSERT INTO work_items "
                "(id, project_id, title, lifecycle_status, importance, urgency, due_date, "
                "description, work_link, pinned_rank, created_at, updated_at) "
                "VALUES (?, ?, ?, 'not_started', NULL, NULL, NULL, NULL, NULL, NULL, ?, ?)",
                (item_id, PROJECT_ID, title, timestamp, timestamp),
            )
        connection.execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) VALUES (?, ?, ?, ?)",
            (PLAN_ID, WORK_DATE, timestamp, timestamp),
        )
        for sort_order, (plan_item_id, item_id, title) in enumerate(
            (
                (PLAN_ITEM_A_ID, ITEM_A_ID, TITLE_A),
                (PLAN_ITEM_B_ID, ITEM_B_ID, TITLE_B),
            ),
            start=1,
        ):
            connection.execute(
                "INSERT INTO daily_plan_items "
                "(id, daily_plan_id, work_item_id, project_id, work_title_snapshot, "
                "project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) "
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0)",
                (
                    plan_item_id,
                    PLAN_ID,
                    item_id,
                    PROJECT_ID,
                    title,
                    PROJECT_NAME,
                    sort_order,
                    timestamp,
                    timestamp,
                ),
            )
        connection.execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES ('work_start_time', ?, ?) "
            "ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, "
            "updated_at = excluded.updated_at",
            (json.dumps("09:00"), timestamp),
        )
        connection.execute(
            "DELETE FROM settings WHERE key = 'windows_toast_enabled'",
        )
        connection.commit()
        print(
            "SEED_M3_OK="
            + json.dumps(
                {
                    "schemaVersion": version,
                    "workDate": WORK_DATE,
                    "planItems": 2,
                    "workStartTime": "09:00",
                },
                ensure_ascii=False,
            )
        )
    finally:
        connection.close()


if __name__ == "__main__":
    main()
