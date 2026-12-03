#!/usr/bin/env python3
"""M1-03 schema 7 升级夹具。

在 Debug UAT 根目录下创建真实的 schema 7 SQLite 数据库，写入虚构项目、一条带
两条状态历史的旧工作事项，以及多项目批量副本。随后由真实应用启动时的 migration
引擎升级到 schema 8，用于验证“旧事项升级后可正常打开，已有状态历史可读”。

- 只允许在 `D:\\WorkManager-test-data` 下创建数据库；创建前后都调用现有原生路径守卫；
- 不修改产品代码，不进入正式运行目录，不使用真实工作数据；
- 幂等保护：目标数据库已存在时直接失败，绝不覆盖。

用法：python scripts/verify/seed-m1-03-schema7.py <uat-root>
输出：一行 JSON（ok/databasePath/ids）。
"""

from __future__ import annotations

import json
import sqlite3
import sys
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
MIGRATIONS_DIR = REPO_ROOT / "crates" / "workmanager-core" / "migrations"

if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from t1_04_path_guard import PathGuardError, assert_guarded_path  # noqa: E402

PROJECT_A_ID = "11111111-1111-4111-8111-111111111111"
PROJECT_B_ID = "22222222-2222-4222-8222-222222222222"
OLD_ITEM_ID = "33333333-3333-4333-8333-333333333333"
GROUP_ID = "44444444-4444-4444-8444-444444444444"
COPY_A_ID = "55555555-5555-4555-8555-555555555555"
COPY_B_ID = "66666666-6666-4666-8666-666666666666"
HISTORY_ABANDON_ID = "77777777-7777-4777-8777-777777777777"
HISTORY_RESTORE_ID = "88888888-8888-4888-8888-888888888888"
TIMESTAMP = "2026-12-02T01:00:00.000Z"

MIGRATION_NAMES = [
    (1, "0001_initial_foundation"),
    (2, "0002_projects"),
    (3, "0003_work_items"),
    (4, "0004_work_item_creation_groups"),
    (5, "0005_work_item_work_link"),
    (6, "0006_creation_group_source_project"),
    (7, "0007_work_item_status_history"),
]


def fail(message: str) -> None:
    print(json.dumps({"ok": False, "message": message}, ensure_ascii=False))
    sys.exit(2)


def main() -> int:
    if len(sys.argv) != 2:
        fail("用法：seed-m1-03-schema7.py <uat-root>")
    uat_root = Path(sys.argv[1])
    if not uat_root.is_absolute():
        fail("UAT 根目录必须是绝对路径")
    database_path = uat_root / "database" / "work.db"

    try:
        assert_guarded_path("test-root", r"D:\WorkManager-test-data")
        assert_guarded_path("uat-root", str(uat_root))
        assert_guarded_path("database-target", str(database_path))
    except PathGuardError as error:
        fail(f"路径未通过原生安全检查：{error}")

    if database_path.exists():
        fail("目标数据库已存在，拒绝覆盖")

    database_path.parent.mkdir(parents=False, exist_ok=True)
    try:
        assert_guarded_path("database-target", str(database_path))
    except PathGuardError as error:
        fail(f"数据库目录创建后未通过原生安全检查：{error}")

    connection = sqlite3.connect(database_path)
    try:
        connection.execute("PRAGMA foreign_keys = ON")
        for version, name in MIGRATION_NAMES:
            sql = (MIGRATIONS_DIR / f"{name}.sql").read_text(encoding="utf-8")
            connection.executescript(sql)
            connection.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?, ?, ?)",
                (version, name, TIMESTAMP),
            )
            connection.execute(f"PRAGMA user_version = {version}")

        connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, '虚构升级项目甲', 0, ?, ?)",
            (PROJECT_A_ID, TIMESTAMP, TIMESTAMP),
        )
        connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, '虚构升级项目乙', 0, ?, ?)",
            (PROJECT_B_ID, TIMESTAMP, TIMESTAMP),
        )
        connection.execute(
            "INSERT INTO work_items ("
            "id, project_id, title, lifecycle_status, importance, urgency, due_date, "
            "description, work_link, created_at, updated_at"
            ") VALUES (?, ?, '旧版虚构工作（升级前）', 'pending', 3, 2, '2026-12-31', "
            "'升级前的虚构描述', 'https://example.test/upgrade', ?, ?)",
            (OLD_ITEM_ID, PROJECT_A_ID, TIMESTAMP, TIMESTAMP),
        )
        connection.execute(
            "INSERT INTO work_item_history "
            "(id, work_item_id, event_type, old_status, new_status, occurred_at) "
            "VALUES (?, ?, 'abandoned', 'pending', 'abandoned', ?)",
            (HISTORY_ABANDON_ID, OLD_ITEM_ID, TIMESTAMP),
        )
        connection.execute(
            "INSERT INTO work_item_history "
            "(id, work_item_id, event_type, old_status, new_status, occurred_at) "
            "VALUES (?, ?, 'restored', 'abandoned', 'pending', ?)",
            (HISTORY_RESTORE_ID, OLD_ITEM_ID, TIMESTAMP),
        )

        connection.execute(
            "INSERT INTO work_item_creation_groups (id, source_title, created_at) "
            "VALUES (?, '升级前虚构批量副本', ?)",
            (GROUP_ID, TIMESTAMP),
        )
        for work_item_id, project_id in (
            (COPY_A_ID, PROJECT_A_ID),
            (COPY_B_ID, PROJECT_B_ID),
        ):
            connection.execute(
                "INSERT INTO work_items ("
                "id, project_id, title, lifecycle_status, importance, urgency, due_date, "
                "description, work_link, created_at, updated_at"
                ") VALUES (?, ?, '升级前虚构批量副本', 'pending', NULL, NULL, NULL, NULL, "
                "NULL, ?, ?)",
                (work_item_id, project_id, TIMESTAMP, TIMESTAMP),
            )
            connection.execute(
                "INSERT INTO work_item_creation_group_members "
                "(group_id, work_item_id, source_project_id) VALUES (?, ?, ?)",
                (GROUP_ID, work_item_id, project_id),
            )
        connection.commit()
    except sqlite3.Error as error:
        connection.close()
        fail(f"写入 schema 7 夹具失败：{error}")
    finally:
        connection.close()

    try:
        assert_guarded_path("database", str(database_path))
    except PathGuardError as error:
        fail(f"写入后数据库未通过原生安全检查：{error}")

    print(
        json.dumps(
            {
                "ok": True,
                "databasePath": str(database_path),
                "schemaVersion": 7,
                "ids": {
                    "projectA": PROJECT_A_ID,
                    "projectB": PROJECT_B_ID,
                    "oldItem": OLD_ITEM_ID,
                    "copyA": COPY_A_ID,
                    "copyB": COPY_B_ID,
                },
            },
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
