#!/usr/bin/env python3
"""M5 阶段联测只读数据库探针。

只读打开隔离 Debug 数据库（`mode=ro` + `PRAGMA query_only`），输出：
- schema 版本、完整性、migration 数量、attachments 表 / 0014、0015 migration 是否存在；
- 关键表行数（work_items / attachments / work_logs / work_item_history / subtasks /
  daily_plans / daily_review_items / daily_report_snapshots / focus_switch_events）；
- 夹具事项是否存在（DUE / FRESH / ABANDONED / OPEN）；
- 日报快照日期集合，以及 W 快照是否保留 DUE 的稳定 ID / 标题、K/O 快照是否存在；
- 备份目录中的文件名列表。

不输出标题正文、项目名或附件绝对路径，不修改任何数据。

运行：
  python scripts/verify/probe-m5-db.py --database <path> --stage first|after-cleanup|after-restore|restart \
      --facts <m5-seed-facts.json> --backups-dir <root>\\app\\data\\backups
"""

from __future__ import annotations

import argparse
import calendar
import json
import sqlite3
import sys
from datetime import date, datetime
from pathlib import Path
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from t1_04_path_guard import PathGuardError, assert_guarded_path  # noqa: E402

TEST_ROOT = Path(r"D:\WorkManager-test-data")
SCHEMA_VERSION = 15
BUSINESS_TZ = ZoneInfo("Asia/Shanghai")
DEFAULT_IDS = {
    "dueItemId": "m5-item-due",
    "freshItemId": "m5-item-fresh",
    "abandonedItemId": "m5-item-abandoned",
    "openItemId": "m5-item-open",
}
DEFAULT_DUE_TITLE = "虚构到期已完成工作"
TABLE_NAMES = (
    "work_items",
    "attachments",
    "work_logs",
    "work_item_history",
    "subtasks",
    "daily_plans",
    "daily_review_items",
    "daily_report_snapshots",
    "focus_switch_events",
)


def add_months(value: date, months: int) -> date:
    total = value.year * 12 + (value.month - 1) + months
    year, month_index = divmod(total, 12)
    month = month_index + 1
    day = min(value.day, calendar.monthrange(year, month)[1])
    return date(year, month, day)


def default_facts() -> dict:
    """未提供 --facts 时，按 seed-m5.py 的固定 ID/相对日期口径构造最小事实。"""
    today = datetime.now(BUSINESS_TZ).date()
    return {
        "dueItemId": DEFAULT_IDS["dueItemId"],
        "freshItemId": DEFAULT_IDS["freshItemId"],
        "abandonedItemId": DEFAULT_IDS["abandonedItemId"],
        "openItemId": DEFAULT_IDS["openItemId"],
        "titles": {"due": DEFAULT_DUE_TITLE},
        "dates": {
            "w": add_months(today, -1).isoformat(),
            "o": add_months(today, -12).isoformat(),
            "k": add_months(today, -11).isoformat(),
        },
    }


def fail(code: str, message: str) -> None:
    print(f"PROBE_M5_ERROR={code} {message}", file=sys.stderr)
    raise SystemExit(2)


def guarded_database(raw: str) -> Path:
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


def table_exists(connection: sqlite3.Connection, name: str) -> bool:
    row = connection.execute(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?", (name,)
    ).fetchone()
    return int(row[0]) > 0


def count_table(connection: sqlite3.Connection, name: str) -> int:
    if not table_exists(connection, name):
        return 0
    return int(connection.execute(f"SELECT COUNT(*) FROM {name}").fetchone()[0])


def item_present(connection: sqlite3.Connection, item_id: str) -> bool:
    row = connection.execute("SELECT COUNT(*) FROM work_items WHERE id=?", (item_id,)).fetchone()
    return int(row[0]) > 0


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--database", required=True)
    parser.add_argument("--stage", default="generic")
    parser.add_argument("--facts", default="")
    parser.add_argument("--backups-dir", default="")
    args = parser.parse_args()

    facts = None
    if args.facts:
        facts_path = Path(args.facts)
        try:
            facts_path.resolve(strict=True).relative_to(TEST_ROOT.resolve())
        except (FileNotFoundError, ValueError):
            fail("facts-outside-test-root", "夹具事实文件必须位于测试根下")
        try:
            facts = json.loads(facts_path.read_text(encoding="utf-8-sig"))
        except (OSError, json.JSONDecodeError) as error:
            fail("invalid-facts", str(error))
    if not isinstance(facts, dict):
        # 独立运行探针时允许省略 --facts；使用 seed-m5.py 的固定 ID 与相对日期口径。
        facts = default_facts()

    database = guarded_database(args.database)
    backups_dir = Path(args.backups_dir) if args.backups_dir else database.parent.parent / "backups"
    if backups_dir is not None:
        try:
            assert_guarded_path("uat-root", backups_dir)
        except PathGuardError as error:
            fail("native-path-guard", f"备份目录: {error}")

    connection = sqlite3.connect(f"{database.as_uri()}?mode=ro", uri=True)
    try:
        connection.execute("PRAGMA query_only=ON")
        version = int(connection.execute("PRAGMA user_version").fetchone()[0])
        integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
        migrations = [
            str(row[0]) for row in connection.execute("SELECT name FROM schema_migrations ORDER BY version")
        ]
        has_attachment_table = table_exists(connection, "attachments")
        table_counts = {name: count_table(connection, name) for name in TABLE_NAMES}

        due_id = str(facts.get("dueItemId", ""))
        fresh_id = str(facts.get("freshItemId", ""))
        abandoned_id = str(facts.get("abandonedItemId", ""))
        open_id = str(facts.get("openItemId", ""))
        due_title = str(facts.get("titles", {}).get("due", ""))
        dates = facts.get("dates", {})
        w_date = str(dates.get("w", ""))
        o_date = str(dates.get("o", ""))
        k_date = str(dates.get("k", ""))

        snapshot_dates = [
            str(row[0]) for row in connection.execute(
                "SELECT work_date FROM daily_report_snapshots ORDER BY work_date"
            )
        ]
        plan_dates = [
            str(row[0]) for row in connection.execute(
                "SELECT work_date FROM daily_plans ORDER BY work_date"
            )
        ]
        w_snapshot = connection.execute(
            "SELECT summary_json FROM daily_report_snapshots WHERE work_date=?", (w_date,)
        ).fetchone()
        w_json = str(w_snapshot[0]) if w_snapshot else ""
        w_has_due_id = bool(due_id) and due_id in w_json
        w_has_due_title = bool(due_title) and due_title in w_json

        backups = []
        if backups_dir is not None and backups_dir.is_dir():
            # 只列出与 UI 备份列表同口径的合法文件名；恢复校验可能给候选库产生
            # -shm/-wal 附属文件，它们不是可恢复备份，不能混入列表。
            for entry in backups_dir.iterdir():
                name = entry.name
                if not entry.is_file():
                    continue
                stem = name[:-3] if name.endswith(".db") else ""
                if not (stem.startswith("workmanager-backup-") or stem.startswith("workmanager-prerestore-")):
                    continue
                rest = stem.split("-", 2)[2] if stem.count("-") >= 2 else ""
                if len(rest) == 18 + 1 + 4 and rest[8] == "T" and rest[18] == "-":
                    stamp, suffix = rest[:18], rest[19:]
                    if (
                        all(ch.isdigit() or index == 8 for index, ch in enumerate(stamp))
                        and all(ch in "0123456789abcdefABCDEF" for ch in suffix)
                    ):
                        backups.append(name)
            backups.sort()

        print(
            "PROBE_M5_OK="
            + json.dumps(
                {
                    "stage": args.stage,
                    "schemaVersion": version,
                    "latestSchemaExpected": SCHEMA_VERSION,
                    "integrity": integrity,
                    "migrationCount": len(migrations),
                    "migrationNames": migrations,
                    "hasAttachmentTable": has_attachment_table,
                    "migrationHas0014": any(name.startswith("0014_") for name in migrations),
                    "migrationHas0015": any(name.startswith("0015_") for name in migrations),
                    "tableCounts": table_counts,
                    "dueItemPresent": item_present(connection, due_id),
                    "freshItemPresent": item_present(connection, fresh_id),
                    "abandonedItemPresent": item_present(connection, abandoned_id),
                    "openItemPresent": item_present(connection, open_id),
                    "snapshotDates": snapshot_dates,
                    "dailyPlanDates": plan_dates,
                    "wSnapshotPresent": bool(w_snapshot),
                    "wSnapshotHasDueId": w_has_due_id,
                    "wSnapshotHasDueTitle": w_has_due_title,
                    "kSnapshotPresent": k_date in snapshot_dates,
                    "oSnapshotPresent": o_date in snapshot_dates,
                    "kPlanPresent": k_date in plan_dates,
                    "oPlanPresent": o_date in plan_dates,
                    "backups": backups,
                },
                ensure_ascii=False,
            )
        )
    finally:
        connection.close()


if __name__ == "__main__":
    main()
