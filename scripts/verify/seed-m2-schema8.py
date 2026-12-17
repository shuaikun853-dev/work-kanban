#!/usr/bin/env python3
"""M2 schema 8 升级夹具（A10：从 schema 8 升级到当前 schema 15）。

在专用测试根目录 `D:\\WorkManager-test-data` 下新建一个隔离数据根目录，按仓库真实
migration 0001～0008 SQL 创建 schema 8 SQLite 数据库，并写入虚构数据：

- 2 个项目（甲 / 乙）；
- 7 条工作事项：待安排（无评分/截止日期/工作链接）、未开始与进行中（带重要/紧急评分、
  截止日期、工作链接、描述）、一条带 completed -> abandoned -> restored 三条历史的事项、
  一条已完成事项，以及同一创建组在两个项目下的两条批量副本；
- 2 条子任务（一条已勾选、一条未勾选）；
- 1 个创建组与 2 条成员关系（记录 source_project_id）。

该数据库不包含 0009～0015 新增的每日工作管理、历史/日报事件、报表和附件表。真实 Debug
应用启动时执行 0009～0015 migration，用于验证 A10「现有事项、状态历史、子任务、创建组/
批量副本原样保留；user_version=15；无数据丢失」。

安全边界：
- 只允许在 `D:\\WorkManager-test-data` 下创建数据库；
- 目标目录与数据库文件必须尚不存在，已存在时拒绝覆盖；
- 创建目录、创建数据库目录、连接 SQLite 前后都调用仓库现有原生路径守卫
  `guard-t1-04-path.ps1`（经 `t1_04_path_guard.py` 适配层），任何守卫失败立即退出且
  不继续写入；
- 只使用虚构中文测试数据，不访问正式目录 `D:\\WorkManager`，不修改产品代码。

用法：python -X utf8 scripts/verify/seed-m2-schema8.py <dataRoot>
输出：一行 JSON（ok / databasePath / schemaVersion / tableRowCounts / ids / migrationNames）。
失败时退出码 2，且不会打印 ok=true。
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

TEST_ROOT = r"D:\WorkManager-test-data"
FORMAL_ROOT = r"D:\WorkManager"
EXPECTED_SCHEMA_VERSION = 8
TIMESTAMP = "2026-12-02T01:00:00.000Z"
HISTORY_COMPLETED_ITEM_AT = "2026-12-01T00:30:00.000Z"
HISTORY_COMPLETED_AT = "2026-12-01T01:00:00.000Z"
HISTORY_ABANDONED_AT = "2026-12-01T02:00:00.000Z"
HISTORY_RESTORED_AT = "2026-12-01T03:00:00.000Z"
SINGLE_COMPLETED_AT = "2026-12-02T00:10:00.000Z"

# 迁移列表与 crates/workmanager-core/src/database/migrations.rs 中 1～8 完全一致。
MIGRATION_NAMES = [
    (1, "0001_initial_foundation"),
    (2, "0002_projects"),
    (3, "0003_work_items"),
    (4, "0004_work_item_creation_groups"),
    (5, "0005_work_item_work_link"),
    (6, "0006_creation_group_source_project"),
    (7, "0007_work_item_status_history"),
    (8, "0008_subtasks"),
]

PROJECT_A_ID = "a2000000-0000-4000-8000-000000000001"
PROJECT_B_ID = "a2000000-0000-4000-8000-000000000002"
PENDING_ITEM_ID = "a2000000-0000-4000-8000-000000000011"
NOT_STARTED_ITEM_ID = "a2000000-0000-4000-8000-000000000012"
IN_PROGRESS_ITEM_ID = "a2000000-0000-4000-8000-000000000013"
HISTORY_ITEM_ID = "a2000000-0000-4000-8000-000000000014"
COMPLETED_ITEM_ID = "a2000000-0000-4000-8000-000000000015"
COPY_A_ID = "a2000000-0000-4000-8000-000000000016"
COPY_B_ID = "a2000000-0000-4000-8000-000000000017"
GROUP_ID = "a2000000-0000-4000-8000-000000000020"
SUBTASK_ONE_ID = "a2000000-0000-4000-8000-000000000031"
SUBTASK_TWO_ID = "a2000000-0000-4000-8000-000000000032"
HISTORY_ROW_IDS = {
    "completed": "a2000000-0000-4000-8000-000000000041",
    "abandoned": "a2000000-0000-4000-8000-000000000042",
    "restored": "a2000000-0000-4000-8000-000000000043",
    "single_completed": "a2000000-0000-4000-8000-000000000044",
}

EXPECTED_ROW_COUNTS = {
    "schema_migrations": 8,
    "settings": 0,
    "projects": 2,
    "work_items": 7,
    "work_item_history": 4,
    "work_item_creation_groups": 1,
    "work_item_creation_group_members": 2,
    "subtasks": 2,
}


def fail(message: str) -> None:
    print(json.dumps({"ok": False, "message": message}, ensure_ascii=False))
    sys.exit(2)


def insert_item(
    connection: sqlite3.Connection,
    work_item_id: str,
    project_id: str | None,
    title: str,
    lifecycle_status: str,
    importance: int | None,
    urgency: int | None,
    due_date: str | None,
    description: str | None,
    work_link: str | None,
) -> None:
    connection.execute(
        "INSERT INTO work_items ("
        "id, project_id, title, lifecycle_status, importance, urgency, due_date, "
        "description, work_link, created_at, updated_at"
        ") VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        (
            work_item_id,
            project_id,
            title,
            lifecycle_status,
            importance,
            urgency,
            due_date,
            description,
            work_link,
            TIMESTAMP,
        ),
    )


def insert_history(
    connection: sqlite3.Connection,
    row_id: str,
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
        (row_id, work_item_id, event_type, old_status, new_status, occurred_at),
    )


def current_row_counts(connection: sqlite3.Connection) -> dict[str, int]:
    counts: dict[str, int] = {}
    for table in EXPECTED_ROW_COUNTS:
        row = connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone()
        counts[table] = int(row[0]) if row is not None else -1
    return counts


def verify_fixture(connection: sqlite3.Connection) -> dict[str, int]:
    user_version = int(connection.execute("PRAGMA user_version").fetchone()[0])
    if user_version != EXPECTED_SCHEMA_VERSION:
        fail(f"fixture user_version 不是 {EXPECTED_SCHEMA_VERSION}：{user_version}")
    integrity_rows = [str(row[0]) for row in connection.execute("PRAGMA integrity_check")]
    integrity = " | ".join(integrity_rows) if integrity_rows else "no-result"
    if integrity != "ok":
        fail(f"fixture integrity_check 失败：{integrity}")
    foreign_key_rows = connection.execute("PRAGMA foreign_key_check").fetchall()
    if foreign_key_rows:
        fail(f"fixture foreign_key_check 发现 {len(foreign_key_rows)} 条违规")
    migration_rows = connection.execute(
        "SELECT version, name FROM schema_migrations ORDER BY version"
    ).fetchall()
    expected = [(version, name) for version, name in MIGRATION_NAMES]
    actual = [(int(row[0]), str(row[1])) for row in migration_rows]
    if actual != expected:
        fail("fixture schema_migrations 与 0001～0008 迁移列表不一致")
    counts = current_row_counts(connection)
    if counts != EXPECTED_ROW_COUNTS:
        fail(f"fixture 行数与预期不一致：actual={counts} expected={EXPECTED_ROW_COUNTS}")
    return counts


def main() -> int:
    if len(sys.argv) != 2:
        fail("用法：seed-m2-schema8.py <dataRoot>")
    data_root = Path(sys.argv[1])
    if not data_root.is_absolute():
        fail("dataRoot 必须是绝对路径")
    database_path = data_root / "database" / "work.db"

    # 1. 任何创建/写入之前：验证测试根信任锚与待创建目录安全目标。
    try:
        assert_guarded_path("test-root", TEST_ROOT)
        assert_guarded_path("uat-root-target", str(data_root))
    except PathGuardError as error:
        fail(f"路径未通过原生安全检查（创建前）：{error}")

    # 2. 目标目录与数据库已存在时拒绝覆盖（不做任何写入）。
    if data_root.exists() or data_root.is_symlink():
        fail("目标数据根目录已存在，拒绝覆盖；请使用新的隔离目录")
    if database_path.exists():
        fail("目标数据库已存在，拒绝覆盖")

    # 3. 创建数据根目录，创建后立即重新验证原生身份。
    try:
        data_root.mkdir(parents=False, exist_ok=False)
    except OSError as error:
        fail(f"创建隔离数据根目录失败：{error}")
    try:
        assert_guarded_path("uat-root", str(data_root))
    except PathGuardError as error:
        fail(f"数据根目录创建后未通过原生安全检查：{error}")

    # 4. 创建数据库父目录前验证 database-target；创建父目录后再次验证。
    try:
        assert_guarded_path("database-target", str(database_path))
    except PathGuardError as error:
        fail(f"数据库目标未通过原生安全检查：{error}")
    try:
        database_path.parent.mkdir(parents=False, exist_ok=False)
    except OSError as error:
        fail(f"创建数据库目录失败：{error}")
    try:
        assert_guarded_path("database-target", str(database_path))
    except PathGuardError as error:
        fail(f"数据库目录创建后未通过原生安全检查：{error}")

    # 5. 连接真实 SQLite 数据库；只执行 0001～0008（schema 8）。
    try:
        connection = sqlite3.connect(database_path)
    except sqlite3.Error as error:
        fail(f"无法创建 schema 8 数据库：{error}")

    try:
        connection.execute("PRAGMA foreign_keys = ON")
        for version, name in MIGRATION_NAMES:
            migration_file = MIGRATIONS_DIR / f"{name}.sql"
            if not migration_file.is_file():
                fail(f"缺少 migration SQL 文件：{migration_file.name}")
            connection.executescript(migration_file.read_text(encoding="utf-8"))
            connection.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) "
                "VALUES (?, ?, ?)",
                (version, name, TIMESTAMP),
            )
            connection.execute(f"PRAGMA user_version = {version}")

        # 2 个虚构项目。
        connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, '虚构项目甲', 0, ?, ?)",
            (PROJECT_A_ID, TIMESTAMP, TIMESTAMP),
        )
        connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, '虚构项目乙', 0, ?, ?)",
            (PROJECT_B_ID, TIMESTAMP, TIMESTAMP),
        )

        # 7 条虚构工作事项。
        insert_item(
            connection,
            PENDING_ITEM_ID,
            None,
            "待安排虚构工作甲",
            "pending",
            None,
            None,
            None,
            None,
            None,
        )
        insert_item(
            connection,
            NOT_STARTED_ITEM_ID,
            PROJECT_A_ID,
            "未开始虚构工作乙",
            "not_started",
            5,
            2,
            "2026-12-20",
            "虚构描述：未开始事项，含评分、截止日期和工作链接",
            "https://example.test/m2/not-started",
        )
        insert_item(
            connection,
            IN_PROGRESS_ITEM_ID,
            PROJECT_B_ID,
            "进行中虚构工作丙",
            "in_progress",
            3,
            4,
            "2026-12-15",
            "虚构描述：进行中事项，含评分、截止日期和工作链接",
            "https://example.test/m2/in-progress",
        )
        insert_item(
            connection,
            HISTORY_ITEM_ID,
            PROJECT_A_ID,
            "历史流转虚构工作丁",
            "pending",
            2,
            3,
            None,
            "虚构描述：带完成、放弃、恢复三条状态历史",
            "https://example.test/m2/history",
        )
        insert_item(
            connection,
            COMPLETED_ITEM_ID,
            PROJECT_B_ID,
            "已完成虚构工作戊",
            "completed",
            4,
            1,
            "2026-12-01",
            "虚构描述：已完成事项",
            "https://example.test/m2/completed",
        )
        insert_item(
            connection,
            COPY_A_ID,
            PROJECT_A_ID,
            "批量副本虚构工作",
            "pending",
            None,
            None,
            None,
            None,
            None,
        )
        insert_item(
            connection,
            COPY_B_ID,
            PROJECT_B_ID,
            "批量副本虚构工作",
            "pending",
            None,
            None,
            None,
            None,
            None,
        )

        # 历史：完成 -> 放弃 -> 恢复；另一条事项只有完成历史。
        insert_history(
            connection,
            HISTORY_ROW_IDS["completed"],
            HISTORY_ITEM_ID,
            "completed",
            "not_started",
            "completed",
            HISTORY_COMPLETED_AT,
        )
        insert_history(
            connection,
            HISTORY_ROW_IDS["abandoned"],
            HISTORY_ITEM_ID,
            "abandoned",
            "completed",
            "abandoned",
            HISTORY_ABANDONED_AT,
        )
        insert_history(
            connection,
            HISTORY_ROW_IDS["restored"],
            HISTORY_ITEM_ID,
            "restored",
            "abandoned",
            "pending",
            HISTORY_RESTORED_AT,
        )
        insert_history(
            connection,
            HISTORY_ROW_IDS["single_completed"],
            COMPLETED_ITEM_ID,
            "completed",
            "not_started",
            "completed",
            SINGLE_COMPLETED_AT,
        )
        # 保证 history write_order 与插入顺序一致（M1-02 起按 write_order 读回）。
        history_order = connection.execute(
            "SELECT id FROM work_item_history ORDER BY write_order"
        ).fetchall()
        expected_history_order = [
            (HISTORY_ROW_IDS["completed"],),
            (HISTORY_ROW_IDS["abandoned"],),
            (HISTORY_ROW_IDS["restored"],),
            (HISTORY_ROW_IDS["single_completed"],),
        ]
        if history_order != expected_history_order:
            fail("fixture work_item_history 写入顺序与预期不一致")

        # 1 个创建组 + 2 条成员关系（同一标题、两个项目各一条副本）。
        connection.execute(
            "INSERT INTO work_item_creation_groups (id, source_title, created_at) "
            "VALUES (?, '批量副本虚构工作', ?)",
            (GROUP_ID, TIMESTAMP),
        )
        connection.executemany(
            "INSERT INTO work_item_creation_group_members "
            "(group_id, work_item_id, source_project_id) VALUES (?, ?, ?)",
            [
                (GROUP_ID, COPY_A_ID, PROJECT_A_ID),
                (GROUP_ID, COPY_B_ID, PROJECT_B_ID),
            ],
        )

        # 2 条虚构子任务（一条已勾选）。
        connection.execute(
            "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) "
            "VALUES (?, ?, '虚构子任务甲', 1, 1)",
            (SUBTASK_ONE_ID, NOT_STARTED_ITEM_ID),
        )
        connection.execute(
            "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) "
            "VALUES (?, ?, '虚构子任务乙', 0, 2)",
            (SUBTASK_TWO_ID, NOT_STARTED_ITEM_ID),
        )

        connection.commit()
        row_counts = verify_fixture(connection)
    except sqlite3.Error as error:
        fail(f"写入 schema 8 夹具失败：{error}")
    finally:
        connection.close()

    # 6. 写入完成后再次验证数据库与目录原生身份。
    try:
        assert_guarded_path("database", str(database_path))
        assert_guarded_path("uat-root", str(data_root))
    except PathGuardError as error:
        fail(f"写入后数据库/目录未通过原生安全检查：{error}")

    print(
        json.dumps(
            {
                "ok": True,
                "databasePath": str(database_path),
                "schemaVersion": EXPECTED_SCHEMA_VERSION,
                "migrationNames": [name for _, name in MIGRATION_NAMES],
                "tableRowCounts": row_counts,
                "ids": {
                    "projectA": PROJECT_A_ID,
                    "projectB": PROJECT_B_ID,
                    "pendingItem": PENDING_ITEM_ID,
                    "notStartedItem": NOT_STARTED_ITEM_ID,
                    "inProgressItem": IN_PROGRESS_ITEM_ID,
                    "historyItem": HISTORY_ITEM_ID,
                    "completedItem": COMPLETED_ITEM_ID,
                    "copyA": COPY_A_ID,
                    "copyB": COPY_B_ID,
                    "creationGroup": GROUP_ID,
                    "subtaskOne": SUBTASK_ONE_ID,
                    "subtaskTwo": SUBTASK_TWO_ID,
                },
            },
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
