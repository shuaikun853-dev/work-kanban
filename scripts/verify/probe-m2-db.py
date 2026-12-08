#!/usr/bin/env python3
"""M2 UAT 数据库只读探针（schema 8 / schema 12）。

用标准库 sqlite3 以 `mode=ro` 只读方式检查独立 UAT 便携目录中的数据库，输出机器可读
JSON 供阶段联测与 A10 升级验证使用：

- schema 版本（升级前 8 / 升级后 11）、完整性、journal_mode、schema_migrations；
- work_items 数量、生命周期分布、评分/截止日期/工作链接计数；
- pinned_rank（只输出事项 ID 与 rank，不输出标题）；
- daily_plans / daily_plan_items 每日期顺序（只输出 ID 与 sort_order，不输出标题快照）；
  每条计划行额外输出 `restore_watermark` 与 `active`（与 Rust `PLAN_ITEM_SELECT` 规则一致：
  工作事项缺失（快照行）或事项未开始/进行中且计划行恢复水位等于该事项最新一次
  `restored` 历史 write_order 时活跃），每天输出 `active_item_ids`（按每日顺序的活跃
  事项 ID，供与工作区快照交叉核对）；
- focus_state 固定单行与 current_work_item_id 是否存在；
- focus_switch_events 事件类型、待补充/已解决计数与 write_order 顺序；
- work_logs 按 write_order 的 ID 顺序（不输出进度正文）；
- subtasks / 创建组 / 成员关系计数；
- foreign_key_check 违规数。

不输出标题、项目名、描述、进度正文或任何绝对路径；绝不修改数据库。

安全边界（与 seed-m2-schema8.py 一致）：
- 连接 SQLite 之前，数据库路径必须经 `t1_04_path_guard.py` 调用现有 Windows 原生守卫
  `guard-t1-04-path.ps1 -Kind database`（测试根信任锚、父目录/祖先、文件身份与重解析点）；
- 可选 `--output <json>` 证据写入只允许 `<UAT根>\\evidence\\<file>.json`，写入前同样
  执行 `evidence-dir` / `evidence-file` 原生守卫；
- 守卫失败退出码 3（不连接数据库、不写文件）；打开/查询失败退出码 2；
- 成功时退出码 0。

用法：
  python -X utf8 scripts/verify/probe-m2-db.py <databasePath>
  python -X utf8 scripts/verify/probe-m2-db.py <databasePath> --output <evidence.json> --evidence-dir <UatRoot>\\evidence
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path
from urllib.parse import quote

from t1_04_path_guard import PathGuardError, assert_guarded_path

SUPPORTED_SCHEMA_VERSIONS = (8, 12)
SCHEMA8_TABLES = {
    "schema_migrations",
    "settings",
    "projects",
    "work_items",
    "work_item_creation_groups",
    "work_item_creation_group_members",
    "work_item_history",
    "subtasks",
}
M2_TABLES = {
    "daily_plans",
    "daily_plan_items",
    "work_logs",
    "focus_state",
    "focus_switch_events",
}
LIFECYCLE_STATUSES = ("pending", "not_started", "in_progress", "completed", "abandoned")
FOCUS_EVENT_TYPES = ("started", "switched", "skipped", "ended")


class ProbeError(RuntimeError):
    """数据库不存在、打开失败或结构不符合 M2 预期；不得输出 ok 证据。"""


def database_uri(database_path: str) -> str:
    absolute = Path(database_path).absolute().as_posix()
    return "file:" + quote(absolute, safe="/:") + "?mode=ro"


def scalar(connection: sqlite3.Connection, sql: str):
    row = connection.execute(sql).fetchone()
    if row is None:
        raise ProbeError(f"query returned no row: {sql}")
    return row[0]


def table_names(connection: sqlite3.Connection) -> set[str]:
    return {
        str(row[0])
        for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name"
        ).fetchall()
    }


def column_names(connection: sqlite3.Connection, table: str) -> set[str]:
    return {
        str(row[1]) for row in connection.execute(f"PRAGMA table_info({table})").fetchall()
    }


def count_by_key(connection: sqlite3.Connection, sql: str) -> dict[str, int]:
    result: dict[str, int] = {}
    for key, count in connection.execute(sql).fetchall():
        result[str(key)] = int(count)
    return result


def build_schema8_section(connection: sqlite3.Connection) -> dict:
    lifecycle_counts = {status: 0 for status in LIFECYCLE_STATUSES}
    for status, count in count_by_key(
        connection,
        "SELECT lifecycle_status, COUNT(*) FROM work_items GROUP BY lifecycle_status",
    ).items():
        lifecycle_counts[status] = int(count)

    history_counts: dict[str, int] = {}
    for event_type, count in count_by_key(
        connection,
        "SELECT event_type, COUNT(*) FROM work_item_history GROUP BY event_type",
    ).items():
        history_counts[event_type] = int(count)

    histogram: dict[str, int] = {}
    for size, count in count_by_key(
        connection,
        "SELECT member_count, COUNT(*) FROM ("
        "  SELECT group_id, COUNT(*) AS member_count "
        "  FROM work_item_creation_group_members GROUP BY group_id"
        ") GROUP BY member_count ORDER BY member_count",
    ).items():
        histogram[size] = int(count)

    subtasks_by_item = [
        {
            "work_item_id": str(row[0]),
            "subtasks": int(row[1]),
            "completed": int(row[2]),
        }
        for row in connection.execute(
            "SELECT work_item_id, COUNT(*), SUM(is_completed) "
            "FROM subtasks GROUP BY work_item_id ORDER BY work_item_id"
        ).fetchall()
    ]

    return {
        "work_items": {
            "total": int(scalar(connection, "SELECT COUNT(*) FROM work_items")),
            "lifecycle_counts": lifecycle_counts,
            "with_importance": int(
                scalar(connection, "SELECT COUNT(*) FROM work_items WHERE importance IS NOT NULL")
            ),
            "with_urgency": int(
                scalar(connection, "SELECT COUNT(*) FROM work_items WHERE urgency IS NOT NULL")
            ),
            "with_due_date": int(
                scalar(connection, "SELECT COUNT(*) FROM work_items WHERE due_date IS NOT NULL")
            ),
            "with_work_link": int(
                scalar(connection, "SELECT COUNT(*) FROM work_items WHERE work_link IS NOT NULL")
            ),
        },
        "work_item_history": {
            "total": int(scalar(connection, "SELECT COUNT(*) FROM work_item_history")),
            "event_type_counts": history_counts,
        },
        "projects": {
            "total": int(scalar(connection, "SELECT COUNT(*) FROM projects")),
            "archived": int(
                scalar(connection, "SELECT COUNT(*) FROM projects WHERE is_archived = 1")
            ),
        },
        "subtasks": {
            "total": int(scalar(connection, "SELECT COUNT(*) FROM subtasks")),
            "completed": int(
                scalar(connection, "SELECT COUNT(*) FROM subtasks WHERE is_completed = 1")
            ),
            "by_work_item": subtasks_by_item,
        },
        "creation_groups": {
            "total": int(scalar(connection, "SELECT COUNT(*) FROM work_item_creation_groups")),
            "members_total": int(
                scalar(connection, "SELECT COUNT(*) FROM work_item_creation_group_members")
            ),
            "size_histogram": histogram,
            "groups_without_members": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM work_item_creation_groups g WHERE NOT EXISTS ("
                    "  SELECT 1 FROM work_item_creation_group_members m WHERE m.group_id = g.id"
                    ")",
                )
            ),
            "orphan_members": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM work_item_creation_group_members m "
                    "LEFT JOIN work_item_creation_groups g ON g.id = m.group_id "
                    "LEFT JOIN work_items w ON w.id = m.work_item_id "
                    "WHERE g.id IS NULL OR w.id IS NULL",
                )
            ),
            "work_items_in_multiple_groups": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM ("
                    "  SELECT work_item_id FROM work_item_creation_group_members "
                    "  GROUP BY work_item_id HAVING COUNT(*) > 1"
                    ")",
                )
            ),
        },
    }


def build_m2_section(connection: sqlite3.Connection) -> dict:
    pinned_ranks = [
        {"id": str(row[0]), "pinned_rank": int(row[1])}
        for row in connection.execute(
            "SELECT id, pinned_rank FROM work_items WHERE pinned_rank IS NOT NULL "
            "ORDER BY pinned_rank ASC, id ASC"
        ).fetchall()
    ]

    # 活跃条件必须与 crates/workmanager-core/src/daily_work/repository.rs 的
    # PLAN_ITEM_SELECT 一致：事项缺失时保留快照行；事项必须未开始/进行中，且计划行
    # restore_watermark 等于该事项最新 restored 历史 write_order（0 表示从未恢复）。
    # 使用 SQLite 持久化写入顺序而不是系统时钟，恢复/重新安排同一毫秒或时钟回拨不影响判断。
    plan_item_select = (
        "SELECT dpi.id, dpi.work_item_id, dpi.sort_order, dpi.restore_watermark, "
        "  CASE "
        "    WHEN dpi.work_item_id IS NULL THEN 1 "
        "    WHEN w.id IS NULL THEN 1 "
        "    WHEN w.lifecycle_status NOT IN ('not_started', 'in_progress') THEN 0 "
        "    WHEN dpi.restore_watermark = COALESCE(("
        "      SELECT MAX(rh.write_order) FROM work_item_history rh "
        "      WHERE rh.work_item_id = dpi.work_item_id "
        "        AND rh.event_type = 'restored'"
        "    ), 0) THEN 1 "
        "    ELSE 0 "
        "  END AS active "
        "FROM daily_plan_items dpi "
        "LEFT JOIN work_items w ON w.id = dpi.work_item_id "
        "WHERE dpi.daily_plan_id = ?1 "
        "ORDER BY dpi.sort_order ASC, dpi.id ASC"
    )
    daily_plans = []
    for plan_id, work_date in connection.execute(
        "SELECT id, work_date FROM daily_plans ORDER BY work_date ASC, id ASC"
    ).fetchall():
        items = [
            {
                "id": str(row[0]),
                "work_item_id": None if row[1] is None else str(row[1]),
                "sort_order": int(row[2]),
                "restore_watermark": int(row[3]),
                "active": bool(row[4]),
            }
            for row in connection.execute(plan_item_select, (plan_id,)).fetchall()
        ]
        sort_orders = [item["sort_order"] for item in items]
        daily_plans.append(
            {
                "work_date": str(work_date),
                "item_count": len(items),
                "sort_orders_unique": len(sort_orders) == len(set(sort_orders)),
                "active_item_ids": [
                    item["work_item_id"]
                    for item in items
                    if item["active"] and item["work_item_id"] is not None
                ],
                "items": items,
            }
        )

    focus_rows = connection.execute(
        "SELECT singleton_id, current_work_item_id FROM focus_state "
        "ORDER BY singleton_id ASC"
    ).fetchall()
    current_work_item_ids = [
        str(row[1]) for row in focus_rows if row[1] is not None
    ]

    event_type_counts = {event_type: 0 for event_type in FOCUS_EVENT_TYPES}
    for event_type, count in count_by_key(
        connection,
        "SELECT event_type, COUNT(*) FROM focus_switch_events GROUP BY event_type",
    ).items():
        event_type_counts[event_type] = int(count)

    focus_events = [
        {
            "write_order": int(row[0]),
            "id": str(row[1]),
            "event_type": str(row[2]),
            "from_work_item_id": None if row[3] is None else str(row[3]),
            "to_work_item_id": None if row[4] is None else str(row[4]),
            "pending_follow_up": int(row[5]),
            "resolved": row[6] is not None,
        }
        for row in connection.execute(
            "SELECT write_order, id, event_type, from_work_item_id, to_work_item_id, "
            "       pending_follow_up, resolved_at "
            "FROM focus_switch_events ORDER BY write_order ASC"
        ).fetchall()
    ]

    work_logs = [
        {
            "write_order": int(row[0]),
            "id": str(row[1]),
            "work_item_id": str(row[2]),
            "work_date": str(row[3]),
        }
        for row in connection.execute(
            "SELECT write_order, id, work_item_id, work_date FROM work_logs "
            "ORDER BY write_order ASC"
        ).fetchall()
    ]

    return {
        "pinned_rank_available": "pinned_rank"
        in column_names(connection, "work_items"),
        "pinned_ranks": pinned_ranks,
        "daily_plans": {
            "total": len(daily_plans),
            "items_total": int(scalar(connection, "SELECT COUNT(*) FROM daily_plan_items")),
            "days": daily_plans,
        },
        "focus_state": {
            "row_count": len(focus_rows),
            "singleton_ids": [int(row[0]) for row in focus_rows],
            "current_work_item_present": len(current_work_item_ids) == 1,
            "current_work_item_id": current_work_item_ids[0]
            if len(current_work_item_ids) == 1
            else None,
        },
        "focus_switch_events": {
            "total": int(scalar(connection, "SELECT COUNT(*) FROM focus_switch_events")),
            "event_type_counts": event_type_counts,
            "pending_follow_up_total": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM focus_switch_events WHERE pending_follow_up = 1",
                )
            ),
            "pending_unresolved": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM focus_switch_events "
                    "WHERE pending_follow_up = 1 AND resolved_at IS NULL",
                )
            ),
            "resolved": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM focus_switch_events WHERE resolved_at IS NOT NULL",
                )
            ),
            "resolved_by_work_log": int(
                scalar(
                    connection,
                    "SELECT COUNT(*) FROM focus_switch_events "
                    "WHERE resolved_by_work_log_id IS NOT NULL",
                )
            ),
            "by_write_order": focus_events,
        },
        "work_logs": {
            "total": len(work_logs),
            "by_write_order": work_logs,
        },
    }


def build_report(connection: sqlite3.Connection) -> dict:
    schema_version = int(scalar(connection, "PRAGMA user_version"))
    if schema_version not in SUPPORTED_SCHEMA_VERSIONS:
        raise ProbeError(
            f"user_version={schema_version} 不在 M2 探针支持范围 "
            f"{SUPPORTED_SCHEMA_VERSIONS}（升级前 8 / 当前 12）"
        )

    tables = table_names(connection)
    missing_schema8 = sorted(SCHEMA8_TABLES - tables)
    if missing_schema8:
        raise ProbeError("缺少 schema 8 必需表：" + ",".join(missing_schema8))
    m2_tables_present = M2_TABLES.issubset(tables)
    if schema_version >= 10 and not m2_tables_present:
        raise ProbeError(
            f"user_version={schema_version} 但缺少 M2 表：" + ",".join(sorted(M2_TABLES - tables))
        )

    integrity_rows = [
        str(row[0]) for row in connection.execute("PRAGMA integrity_check").fetchall()
    ]
    integrity_check = " | ".join(integrity_rows) if integrity_rows else "no-result"
    if integrity_check != "ok":
        raise ProbeError(f"integrity_check 失败：{integrity_check}")

    foreign_key_violations = len(
        connection.execute("PRAGMA foreign_key_check").fetchall()
    )
    migration_rows = connection.execute(
        "SELECT version, name FROM schema_migrations ORDER BY version"
    ).fetchall()
    migration_versions = [int(row[0]) for row in migration_rows]
    migration_names = [str(row[1]) for row in migration_rows]

    report = {
        "task": "M2",
        "status": "ok",
        "scope": "uat",
        "schema_version": schema_version,
        "schema_stage": "schema12" if schema_version == 12 else "schema8",
        "integrity_check": integrity_check,
        "journal_mode": str(scalar(connection, "PRAGMA journal_mode")),
        "foreign_keys": bool(scalar(connection, "PRAGMA foreign_keys")),
        "foreign_key_violations": foreign_key_violations,
        "schema_migrations": {
            "versions": migration_versions,
            "names": migration_names,
        },
        "tables": {
            "schema8_required_present": True,
            "m2_tables_present": m2_tables_present,
        },
        "schema8": build_schema8_section(connection),
        "m2": build_m2_section(connection) if m2_tables_present else None,
    }
    return report


def main() -> int:
    parser = argparse.ArgumentParser(add_help=True)
    parser.add_argument("database_path")
    parser.add_argument("--output", default=None)
    parser.add_argument("--evidence-dir", default=None)
    args = parser.parse_args()

    # 1. 数据库路径必须最先通过原生守卫；任何失败都不得连接 SQLite。
    try:
        assert_guarded_path("database", args.database_path)
        if not Path(args.database_path).is_file():
            raise PathGuardError(
                "数据库文件不存在。已按 fail-closed 停止，不会创建新数据库。"
            )
    except PathGuardError as error:
        print(f"SAFETY_REFUSED: {error}", file=sys.stderr)
        return 3

    # 2. 可选证据输出：写入前完成证据目录与证据文件的原生守卫。
    if args.output:
        if not args.evidence_dir:
            print(
                "SAFETY_REFUSED: 提供 --output 时必须提供 --evidence-dir",
                file=sys.stderr,
            )
            return 3
        try:
            assert_guarded_path(
                "evidence-dir",
                args.evidence_dir,
                database_path=args.database_path,
            )
            assert_guarded_path(
                "evidence-file",
                args.output,
                database_path=args.database_path,
                evidence_directory=args.evidence_dir,
            )
        except PathGuardError as error:
            print(f"SAFETY_REFUSED: {error}", file=sys.stderr)
            return 3

    connection = None
    try:
        connection = sqlite3.connect(
            database_uri(args.database_path), uri=True, timeout=5.0
        )
        connection.execute("PRAGMA foreign_keys = ON")
        report = build_report(connection)
    except (sqlite3.Error, ProbeError) as error:
        print(f"DB_PROBE_FAILED={error}", file=sys.stderr)
        return 2
    finally:
        if connection is not None:
            connection.close()

    text = json.dumps(report, ensure_ascii=False, indent=2)
    if args.output:
        try:
            Path(args.output).write_text(text + "\n", encoding="utf-8")
        except OSError as error:
            print(f"DB_PROBE_WRITE_FAILED={error}", file=sys.stderr)
            return 2
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
