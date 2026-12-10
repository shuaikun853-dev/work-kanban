#!/usr/bin/env python3
"""M4 阶段联测种子：向隔离 Debug 数据库写入虚构历史、计划、复盘和进度记录。

- 只接受位于 D:\\WorkManager-test-data 下、已存在且 schema=13 的数据库；
- 使用 mode=rw 打开既有数据库，不创建新库；
- 只写虚构数据，不输出 SQL 参数或业务正文；
- 不删除任何既有数据库文件，不修改正式运行目录。

数据覆盖：
- 2026-10-05～10-09 同一事项连续五天推进并在第五天完成（周报/月报 1/5/5/1）；
- 2026-11-16/17 同名不同 ID 的两项工作；
- 2026-11-27、11-30 跨周；2026-11-30、12-01 跨月；
- 2026-12-04 只有计划没有复盘；12-05 “昨天没有工作”；12-07 待复盘；12-09 跳过复盘；
- 2026-12-08 完成、推进、未执行和计划外补录各一条；
- 2026-09-15 安排后放弃再恢复的旧计划（历史补齐不得按 M2 当前可见性过滤）；
- 2026-09-16 计划属于项目 A、当前已改派项目 B 且已完成的组合筛选数据；
- 2026-09-22 M1 直接确认完成、没有复盘结果的生命周期完成事件；
- 2026-09-23 待复盘，用于验证完成复盘后不打开日报页、直接查周报/历史仍读取最新结果。

运行：
  python scripts/verify/seed-m4.py --database <path>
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
TIMESTAMP = "2026-10-01T00:00:00.000Z"

PROJECT_A_ID = "m4-project-client"
PROJECT_B_ID = "m4-project-internal"
PROJECT_A_NAME = "虚构客户项目"
PROJECT_B_NAME = "虚构内部项目"

WEEK_ITEM_ID = "m4-item-week"
SAME_A_ID = "m4-item-same-a"
SAME_B_ID = "m4-item-same-b"
WEEK_BOUNDARY_ID = "m4-item-week-boundary"
MONTH_BOUNDARY_ID = "m4-item-month-boundary"
DAILY_A_ID = "m4-item-daily-a"
DAILY_B_ID = "m4-item-daily-b"
DAILY_C_ID = "m4-item-daily-c"
UNPLANNED_ID = "m4-item-unplanned"
NO_REVIEW_ID = "m4-item-no-review"
NO_WORK_ID = "m4-item-no-work"
PENDING_ID = "m4-item-pending"
SKIPPED_ID = "m4-item-skipped"
RESTORED_PLAN_ID = "m4-item-restored-plan"
REASSIGNED_ID = "m4-item-reassigned"
M1_COMPLETED_ID = "m4-item-m1-completed"
REFRESH_ID = "m4-item-refresh"

WEEK_DATES = ["2026-10-05", "2026-10-06", "2026-10-07", "2026-10-08", "2026-10-09"]


def fail(code: str, message: str) -> None:
    print(f"SEED_M4_ERROR={code} {message}", file=sys.stderr)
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
        fail("missing-database", "数据库不存在；先启动一次应用完成初始化")
    try:
        resolved.relative_to(TEST_ROOT.resolve())
    except ValueError:
        fail("outside-test-root", "数据库不在 D:\\WorkManager-test-data 下")
    if not resolved.is_file():
        fail("not-a-file", "数据库路径不是文件")
    return path


class Seed:
    def __init__(self, connection: sqlite3.Connection) -> None:
        self.connection = connection
        self.plan_ids: dict[str, str] = {}

    def insert_project(self, project_id: str, name: str) -> None:
        self.connection.execute(
            "INSERT INTO projects (id, name, is_archived, created_at, updated_at) "
            "VALUES (?, ?, 0, ?, ?)",
            (project_id, name, TIMESTAMP, TIMESTAMP),
        )

    def insert_item(
        self,
        item_id: str,
        title: str,
        status: str,
        project_id: str | None,
        history: list[tuple[str, str, str, str]] | None = None,
    ) -> None:
        self.connection.execute(
            "INSERT INTO work_items "
            "(id, project_id, title, lifecycle_status, importance, urgency, due_date, "
            "description, work_link, pinned_rank, created_at, updated_at) "
            "VALUES (?, ?, ?, ?, NULL, NULL, NULL, NULL, NULL, NULL, ?, ?)",
            (item_id, project_id, title, status, TIMESTAMP, TIMESTAMP),
        )
        for event_type, old_status, new_status, occurred_at in history or []:
            self.connection.execute(
                "INSERT INTO work_item_history "
                "(id, work_item_id, event_type, old_status, new_status, occurred_at) "
                "VALUES (?, ?, ?, ?, ?, ?)",
                (
                    f"m4-history-{item_id}-{event_type}-{occurred_at}",
                    item_id,
                    event_type,
                    old_status,
                    new_status,
                    occurred_at,
                ),
            )

    def add_plan(
        self,
        work_date: str,
        entries: list[tuple[str, str, str | None, str | None]],
    ) -> list[str]:
        plan_id = f"m4-plan-{work_date}"
        self.connection.execute(
            "INSERT INTO daily_plans (id, work_date, created_at, updated_at) VALUES (?, ?, ?, ?)",
            (plan_id, work_date, TIMESTAMP, TIMESTAMP),
        )
        plan_item_ids: list[str] = []
        for index, (work_item_id, title, project_id, project_name) in enumerate(entries, start=1):
            plan_item_id = f"m4-plan-item-{work_date}-{index}"
            plan_item_ids.append(plan_item_id)
            self.connection.execute(
                "INSERT INTO daily_plan_items "
                "(id, daily_plan_id, work_item_id, project_id, work_title_snapshot, "
                "project_name_snapshot, sort_order, created_at, updated_at, restore_watermark) "
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0)",
                (
                    plan_item_id,
                    plan_id,
                    work_item_id,
                    project_id,
                    title,
                    project_name,
                    index,
                    TIMESTAMP,
                    TIMESTAMP,
                ),
            )
        self.plan_ids[work_date] = plan_id
        return plan_item_ids

    def add_review(
        self,
        work_date: str,
        status: str,
        no_work_confirmed: bool,
        entries: list[tuple[str | None, str, str | None, str, str | None, int]],
        *,
        plan_item_ids: list[str] | None = None,
        started: bool = True,
    ) -> None:
        started_at = f"{work_date}T01:00:00.000Z" if started else None
        completed_at = f"{work_date}T02:00:00.000Z" if status == "completed" else None
        skipped_at = f"{work_date}T02:00:00.000Z" if status == "skipped" else None
        self.connection.execute(
            "INSERT INTO daily_reviews "
            "(work_date, status, no_work_confirmed, started_at, completed_at, skipped_at, updated_at) "
            "VALUES (?, ?, ?, ?, ?, ?, ?)",
            (
                work_date,
                status,
                1 if no_work_confirmed else 0,
                started_at,
                completed_at,
                skipped_at,
                f"{work_date}T02:00:00.000Z",
            ),
        )
        for index, (work_item_id, title, project_name, source, result, sort_order) in enumerate(
            entries, start=1
        ):
            plan_item_id = None
            if source == "planned" and plan_item_ids is not None and index <= len(plan_item_ids):
                plan_item_id = plan_item_ids[index - 1]
            self.connection.execute(
                "INSERT INTO daily_review_items "
                "(id, work_date, plan_item_id, work_item_id, title_snapshot, "
                "project_name_snapshot, source, result, sort_order, created_at, updated_at) "
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    f"m4-review-item-{work_date}-{sort_order}",
                    work_date,
                    plan_item_id,
                    work_item_id,
                    title,
                    project_name,
                    source,
                    result,
                    sort_order,
                    f"{work_date}T01:00:00.000Z",
                    f"{work_date}T02:00:00.000Z",
                ),
            )

    def add_log(
        self,
        work_item_id: str,
        work_date: str,
        what_done: str,
        current_progress: str | None,
        next_step: str | None,
    ) -> None:
        self.connection.execute(
            "INSERT INTO work_logs "
            "(id, work_item_id, work_date, what_done, current_progress, problem, solution, "
            "next_step, created_at) "
            "VALUES (?, ?, ?, ?, ?, NULL, NULL, ?, ?)",
            (
                f"m4-log-{work_item_id}-{work_date}",
                work_item_id,
                work_date,
                what_done,
                current_progress,
                next_step,
                f"{work_date}T03:00:00.000Z",
            ),
        )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--database", required=True)
    args = parser.parse_args()

    database = guarded_path(args.database)
    connection = sqlite3.connect(f"{database.as_uri()}?mode=rw", uri=True)
    try:
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version != SCHEMA_VERSION:
            fail("unexpected-schema", f"期望 schema {SCHEMA_VERSION}，实际 {version}")
        for table in (
            "projects",
            "work_items",
            "daily_plans",
            "daily_reviews",
            "daily_review_items",
            "work_logs",
            "daily_report_snapshots",
        ):
            count = connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
            if count != 0:
                fail("not-empty", f"{table} 不是空表；拒绝重复写入")

        seed = Seed(connection)
        seed.insert_project(PROJECT_A_ID, PROJECT_A_NAME)
        seed.insert_project(PROJECT_B_ID, PROJECT_B_NAME)

        seed.insert_item(
            WEEK_ITEM_ID,
            "虚构连续五天工作",
            "completed",
            PROJECT_A_ID,
            [
                ("planned", "pending", "not_started", "2026-10-05T00:00:00.000Z"),
                ("progressed", "not_started", "in_progress", "2026-10-06T01:00:00.000Z"),
                ("completed", "in_progress", "completed", "2026-10-09T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            SAME_A_ID,
            "同名虚构工作",
            "completed",
            PROJECT_A_ID,
            [
                ("planned", "pending", "not_started", "2026-11-16T00:00:00.000Z"),
                ("completed", "not_started", "completed", "2026-11-17T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            SAME_B_ID,
            "同名虚构工作",
            "completed",
            None,
            [
                ("planned", "pending", "not_started", "2026-11-17T00:00:00.000Z"),
                ("completed", "not_started", "completed", "2026-11-18T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            WEEK_BOUNDARY_ID,
            "虚构跨周工作",
            "in_progress",
            PROJECT_B_ID,
            [
                ("planned", "pending", "not_started", "2026-11-27T00:00:00.000Z"),
                ("progressed", "not_started", "in_progress", "2026-11-28T01:00:00.000Z"),
            ],
        )
        seed.insert_item(
            MONTH_BOUNDARY_ID,
            "虚构跨月工作",
            "in_progress",
            PROJECT_B_ID,
            [
                ("planned", "pending", "not_started", "2026-11-30T00:00:00.000Z"),
                ("progressed", "not_started", "in_progress", "2026-12-01T01:00:00.000Z"),
            ],
        )
        seed.insert_item(
            DAILY_A_ID,
            "虚构日报完成事项",
            "completed",
            PROJECT_A_ID,
            [
                ("planned", "pending", "not_started", "2026-12-08T00:00:00.000Z"),
                ("completed", "not_started", "completed", "2026-12-09T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            DAILY_B_ID,
            "虚构日报推进事项",
            "in_progress",
            PROJECT_A_ID,
            [
                ("planned", "pending", "not_started", "2026-12-08T00:00:00.000Z"),
                ("progressed", "not_started", "in_progress", "2026-12-09T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            DAILY_C_ID,
            "虚构日报未执行事项",
            "not_started",
            PROJECT_B_ID,
            [("planned", "pending", "not_started", "2026-12-08T00:00:00.000Z")],
        )
        seed.insert_item(
            UNPLANNED_ID,
            "虚构计划外补录",
            "completed",
            PROJECT_B_ID,
            [("completed", "not_started", "completed", "2026-12-09T02:00:00.000Z")],
        )
        seed.insert_item(
            NO_REVIEW_ID,
            "虚构无复盘事项",
            "not_started",
            PROJECT_A_ID,
            [("planned", "pending", "not_started", "2026-12-04T00:00:00.000Z")],
        )
        seed.insert_item(
            NO_WORK_ID,
            "虚构无工作日",
            "not_started",
            None,
            [("planned", "pending", "not_started", "2026-12-05T00:00:00.000Z")],
        )
        seed.insert_item(
            PENDING_ID,
            "虚构待确认事项",
            "not_started",
            PROJECT_B_ID,
            [("planned", "pending", "not_started", "2026-12-07T00:00:00.000Z")],
        )
        seed.insert_item(
            SKIPPED_ID,
            "虚构已跳过事项",
            "not_started",
            PROJECT_B_ID,
            [("planned", "pending", "not_started", "2026-12-09T00:00:00.000Z")],
        )
        seed.insert_item(
            RESTORED_PLAN_ID,
            "虚构恢复前计划事项",
            "pending",
            None,
            [
                ("planned", "pending", "not_started", "2026-09-15T00:00:00.000Z"),
                ("abandoned", "not_started", "abandoned", "2026-09-16T00:00:00.000Z"),
                ("restored", "abandoned", "pending", "2026-09-16T01:00:00.000Z"),
            ],
        )
        seed.insert_item(
            REASSIGNED_ID,
            "虚构改派事项",
            "completed",
            PROJECT_B_ID,
            [
                ("planned", "pending", "not_started", "2026-09-16T00:00:00.000Z"),
                ("completed", "not_started", "completed", "2026-09-16T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            M1_COMPLETED_ID,
            "虚构 M1 直接完成事项",
            "completed",
            PROJECT_A_ID,
            [
                ("planned", "pending", "not_started", "2026-09-22T00:00:00.000Z"),
                ("completed", "not_started", "completed", "2026-09-22T02:00:00.000Z"),
            ],
        )
        seed.insert_item(
            REFRESH_ID,
            "虚构待复盘刷新事项",
            "not_started",
            PROJECT_A_ID,
            [("planned", "pending", "not_started", "2026-09-23T00:00:00.000Z")],
        )

        for index, work_date in enumerate(WEEK_DATES):
            plan_item_ids = seed.add_plan(
                work_date,
                [(WEEK_ITEM_ID, "虚构连续五天工作", PROJECT_A_ID, PROJECT_A_NAME)],
            )
            result = "completed" if index == 4 else "progressed"
            seed.add_review(
                work_date,
                "completed",
                False,
                [
                    (
                        WEEK_ITEM_ID,
                        "虚构连续五天工作",
                        PROJECT_A_NAME,
                        "planned",
                        result,
                        1,
                    )
                ],
                plan_item_ids=plan_item_ids,
            )
            seed.add_log(
                WEEK_ITEM_ID,
                work_date,
                f"虚构第{index + 1}天推进",
                f"虚构进度{index + 1}/5",
                None if index == 4 else "虚构次日继续",
            )

        for work_date, item_id in (("2026-11-16", SAME_A_ID), ("2026-11-17", SAME_B_ID)):
            project_id = PROJECT_A_ID if item_id == SAME_A_ID else None
            project_name = PROJECT_A_NAME if item_id == SAME_A_ID else None
            plan_item_ids = seed.add_plan(
                work_date, [(item_id, "同名虚构工作", project_id, project_name)]
            )
            seed.add_review(
                work_date,
                "completed",
                False,
                [(item_id, "同名虚构工作", project_name, "planned", "completed", 1)],
                plan_item_ids=plan_item_ids,
            )

        plan_item_ids = seed.add_plan(
            "2026-11-27",
            [(WEEK_BOUNDARY_ID, "虚构跨周工作", PROJECT_B_ID, PROJECT_B_NAME)],
        )
        seed.add_review(
            "2026-11-27",
            "completed",
            False,
            [
                (
                    WEEK_BOUNDARY_ID,
                    "虚构跨周工作",
                    PROJECT_B_NAME,
                    "planned",
                    "progressed",
                    1,
                )
            ],
            plan_item_ids=plan_item_ids,
        )
        seed.add_log(WEEK_BOUNDARY_ID, "2026-11-27", "虚构跨周推进", "虚构一半", "下周继续")

        boundary_plan_ids = seed.add_plan(
            "2026-11-30",
            [
                (WEEK_BOUNDARY_ID, "虚构跨周工作", PROJECT_B_ID, PROJECT_B_NAME),
                (MONTH_BOUNDARY_ID, "虚构跨月工作", PROJECT_B_ID, PROJECT_B_NAME),
            ],
        )
        seed.add_review(
            "2026-11-30",
            "completed",
            False,
            [
                (
                    WEEK_BOUNDARY_ID,
                    "虚构跨周工作",
                    PROJECT_B_NAME,
                    "planned",
                    "progressed",
                    1,
                ),
                (
                    MONTH_BOUNDARY_ID,
                    "虚构跨月工作",
                    PROJECT_B_NAME,
                    "planned",
                    "progressed",
                    2,
                ),
            ],
            plan_item_ids=boundary_plan_ids,
        )
        seed.add_log(WEEK_BOUNDARY_ID, "2026-11-30", "虚构跨周推进", "虚构一半", "继续")
        seed.add_log(MONTH_BOUNDARY_ID, "2026-11-30", "虚构跨月推进第一天", "虚构一半", "次日继续")

        december_plan_ids = seed.add_plan(
            "2026-12-01",
            [(MONTH_BOUNDARY_ID, "虚构跨月工作", PROJECT_B_ID, PROJECT_B_NAME)],
        )
        seed.add_review(
            "2026-12-01",
            "completed",
            False,
            [
                (
                    MONTH_BOUNDARY_ID,
                    "虚构跨月工作",
                    PROJECT_B_NAME,
                    "planned",
                    "progressed",
                    1,
                )
            ],
            plan_item_ids=december_plan_ids,
        )
        seed.add_log(MONTH_BOUNDARY_ID, "2026-12-01", "虚构跨月推进第二天", "虚构大半", "继续")

        daily_plan_ids = seed.add_plan(
            "2026-12-08",
            [
                (DAILY_A_ID, "虚构日报完成事项", PROJECT_A_ID, PROJECT_A_NAME),
                (DAILY_B_ID, "虚构日报推进事项", PROJECT_A_ID, PROJECT_A_NAME),
                (DAILY_C_ID, "虚构日报未执行事项", PROJECT_B_ID, PROJECT_B_NAME),
            ],
        )
        seed.add_review(
            "2026-12-08",
            "completed",
            False,
            [
                (
                    DAILY_A_ID,
                    "虚构日报完成事项",
                    PROJECT_A_NAME,
                    "planned",
                    "completed",
                    1,
                ),
                (
                    DAILY_B_ID,
                    "虚构日报推进事项",
                    PROJECT_A_NAME,
                    "planned",
                    "progressed",
                    2,
                ),
                (
                    DAILY_C_ID,
                    "虚构日报未执行事项",
                    PROJECT_B_NAME,
                    "planned",
                    "not_executed",
                    3,
                ),
                (
                    UNPLANNED_ID,
                    "虚构计划外补录",
                    PROJECT_B_NAME,
                    "unplanned",
                    "completed",
                    4,
                ),
            ],
            plan_item_ids=daily_plan_ids,
        )
        seed.add_log(DAILY_A_ID, "2026-12-08", "虚构完成当日工作", "全部完成", None)
        seed.add_log(DAILY_B_ID, "2026-12-08", "虚构推进当日工作", "完成一半", "次日继续核对")
        seed.add_log(UNPLANNED_ID, "2026-12-08", "虚构计划外补录进度", None, None)

        seed.add_plan(
            "2026-12-04",
            [(NO_REVIEW_ID, "虚构无复盘事项", PROJECT_A_ID, PROJECT_A_NAME)],
        )

        no_work_plan_ids = seed.add_plan(
            "2026-12-05",
            [(NO_WORK_ID, "虚构无工作日", None, None)],
        )
        seed.add_review(
            "2026-12-05",
            "completed",
            True,
            [(NO_WORK_ID, "虚构无工作日", None, "planned", "not_executed", 1)],
            plan_item_ids=no_work_plan_ids,
        )

        pending_plan_ids = seed.add_plan(
            "2026-12-07",
            [(PENDING_ID, "虚构待确认事项", PROJECT_B_ID, PROJECT_B_NAME)],
        )
        connection.execute(
            "INSERT INTO daily_reviews "
            "(work_date, status, no_work_confirmed, started_at, completed_at, skipped_at, updated_at) "
            "VALUES ('2026-12-07', 'pending', 0, NULL, NULL, NULL, '2026-12-08T00:00:00.000Z')"
        )
        connection.execute(
            "INSERT INTO daily_review_items "
            "(id, work_date, plan_item_id, work_item_id, title_snapshot, project_name_snapshot, "
            "source, result, sort_order, created_at, updated_at) "
            "VALUES ('m4-review-item-2026-12-07-1', '2026-12-07', ?, ?, '虚构待确认事项', ?, "
            "'planned', NULL, 1, ?, ?)",
            (
                pending_plan_ids[0],
                PENDING_ID,
                PROJECT_B_NAME,
                "2026-12-08T00:00:00.000Z",
                "2026-12-08T00:00:00.000Z",
            ),
        )

        skipped_plan_ids = seed.add_plan(
            "2026-12-09",
            [(SKIPPED_ID, "虚构已跳过事项", PROJECT_B_ID, PROJECT_B_NAME)],
        )
        seed.add_review(
            "2026-12-09",
            "skipped",
            False,
            [(SKIPPED_ID, "虚构已跳过事项", PROJECT_B_NAME, "planned", None, 1)],
            plan_item_ids=skipped_plan_ids,
        )

        # 恢复前旧计划：restore_watermark 保持 0，而事项已有 restored 事件。
        seed.add_plan("2026-09-15", [(RESTORED_PLAN_ID, "虚构恢复前计划事项", None, None)])

        # 历史计划属于项目 A，事项当前已改派项目 B 并完成。
        seed.add_plan(
            "2026-09-16",
            [(REASSIGNED_ID, "虚构改派事项", PROJECT_A_ID, PROJECT_A_NAME)],
        )

        # M1 直接完成：只有计划与生命周期完成事件，没有复盘结果。
        seed.add_plan(
            "2026-09-22",
            [(M1_COMPLETED_ID, "虚构 M1 直接完成事项", PROJECT_A_ID, PROJECT_A_NAME)],
        )

        # 待复盘：启动补齐先生成 pending 快照，界面完成复盘后直接查周报/历史。
        refresh_plan_ids = seed.add_plan(
            "2026-09-23",
            [(REFRESH_ID, "虚构待复盘刷新事项", PROJECT_A_ID, PROJECT_A_NAME)],
        )
        seed.add_review(
            "2026-09-23",
            "pending",
            False,
            [(REFRESH_ID, "虚构待复盘刷新事项", PROJECT_A_NAME, "planned", None, 1)],
            plan_item_ids=refresh_plan_ids,
            started=False,
        )

        connection.commit()
        print(
            "SEED_M4_OK="
            + json.dumps(
                {
                    "schemaVersion": version,
                    "projects": 2,
                    "workItems": 17,
                    "planDates": connection.execute(
                        "SELECT COUNT(*) FROM daily_plans"
                    ).fetchone()[0],
                    "reviews": connection.execute(
                        "SELECT COUNT(*) FROM daily_reviews"
                    ).fetchone()[0],
                    "workLogs": connection.execute(
                        "SELECT COUNT(*) FROM work_logs"
                    ).fetchone()[0],
                },
                ensure_ascii=False,
            )
        )
    finally:
        connection.close()


if __name__ == "__main__":
    main()
