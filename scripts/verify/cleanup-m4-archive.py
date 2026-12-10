#!/usr/bin/env python3
"""M4 A4 隔离测试：模拟 M5 工作档案清理，只删除 work_items 行。

- 只接受位于 D:\\WorkManager-test-data 下、schema=13 的隔离数据库；
- 必须已生成 2026-12-08 日报快照，避免在未验证日报前清理；
- 只执行 `DELETE FROM work_items`；每日计划、复盘明细、日报快照保持不动；
- 不触碰附件路径（M5 才实现）、不删除数据库文件、不访问正式运行目录。

运行：
  python scripts/verify/cleanup-m4-archive.py --database <path>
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
REQUIRED_SNAPSHOT_DATE = "2026-12-08"


def fail(code: str, message: str) -> None:
    print(f"CLEANUP_M4_ERROR={code} {message}", file=sys.stderr)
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


def count(connection: sqlite3.Connection, table: str) -> int:
    return int(connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0])


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--database", required=True)
    args = parser.parse_args()

    database = guarded_path(args.database)
    connection = sqlite3.connect(f"{database.as_uri()}?mode=rw", uri=True)
    try:
        # 与应用连接一致：显式开启外键，让 work_logs / 状态历史等工作档案子记录按
        # schema 的 ON DELETE CASCADE 清理，避免留下孤儿行。
        connection.execute("PRAGMA foreign_keys = ON")
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version != SCHEMA_VERSION:
            fail("unexpected-schema", f"期望 schema {SCHEMA_VERSION}，实际 {version}")
        snapshot_exists = connection.execute(
            "SELECT COUNT(*) FROM daily_report_snapshots WHERE work_date = ?",
            (REQUIRED_SNAPSHOT_DATE,),
        ).fetchone()[0]
        if snapshot_exists != 1:
            fail(
                "missing-snapshot",
                f"缺少 {REQUIRED_SNAPSHOT_DATE} 日报快照；先完成第一轮真实界面联测",
            )
        before = {
            table: count(connection, table)
            for table in (
                "work_items",
                "daily_plans",
                "daily_plan_items",
                "daily_reviews",
                "daily_review_items",
                "work_logs",
                "work_item_history",
                "daily_report_snapshots",
            )
        }
        if before["work_items"] == 0:
            fail("already-cleaned", "work_items 已为空；拒绝重复清理")
        connection.execute("DELETE FROM work_items")
        connection.commit()
        after = {
            table: count(connection, table)
            for table in (
                "work_items",
                "daily_plans",
                "daily_plan_items",
                "daily_reviews",
                "daily_review_items",
                "work_logs",
                "work_item_history",
                "daily_report_snapshots",
            )
        }
        if after["work_items"] != 0:
            fail("cleanup-failed", "work_items 未清空")
        if after["work_logs"] != 0 or after["work_item_history"] != 0:
            fail(
                "cascade-failed",
                f"工作档案子记录未级联清理：logs={after['work_logs']} history={after['work_item_history']}",
            )
        foreign_key_violations = connection.execute("PRAGMA foreign_key_check").fetchall()
        if foreign_key_violations:
            fail("foreign-key-violation", f"清理后仍有 {len(foreign_key_violations)} 条外键违规")
        for table in (
            "daily_plans",
            "daily_plan_items",
            "daily_reviews",
            "daily_review_items",
            "daily_report_snapshots",
        ):
            if after[table] != before[table]:
                fail("retention-changed", f"{table} 数量发生变化：{before[table]} -> {after[table]}")
        print(
            "CLEANUP_M4_OK="
            + json.dumps(
                {
                    "schemaVersion": version,
                    "before": before,
                    "after": after,
                    "cascade": {
                        "workLogs": before["work_logs"] - after["work_logs"],
                        "statusHistory": before["work_item_history"]
                        - after["work_item_history"],
                    },
                },
                ensure_ascii=False,
            )
        )
    finally:
        connection.close()


if __name__ == "__main__":
    main()
