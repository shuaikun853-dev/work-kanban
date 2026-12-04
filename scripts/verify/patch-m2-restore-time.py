#!/usr/bin/env python3
"""M2 恢复排期时钟定向测试夹具：只修改隔离 UAT 数据库中指定事项的恢复历史时间。

真实用户路径无法直接制造“两次恢复同一时刻”或“第二次恢复系统时钟回拨”，因此
E2E 在完成真实 IPC 操作后，用本夹具把该事项**最后一次** `restored` 历史行的
`occurred_at` 改成以下两种确定状态之一，再继续真实 UI/IPC 验证：

- `same`：最后一次恢复的 occurred_at 等于第一次恢复；
- `rollback`：最后一次恢复的 occurred_at 早于第一次恢复 1 小时（模拟时钟回拨）。

夹具只改 occurrred_at 展示时间，不改 write_order，也不改计划行或状态；它用于证明
活跃计划判定不再依赖 occurred_at。只允许操作 `D:\\WorkManager-test-data` 下的既有
隔离数据库，连接前必须通过现有 `database` 原生路径守卫；不创建数据库、不写证据外文件。

用法：
  python -X utf8 scripts/verify/patch-m2-restore-time.py <databasePath> \
      --work-item <workItemId> --mode same|rollback

输出一行 JSON（ok / workItemId / mode / restoreWriteOrders / before / after）；
成功退出码 0，守卫失败退出码 3，数据库/夹具状态失败退出码 2。
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import quote

from t1_04_path_guard import PathGuardError, assert_guarded_path

SUPPORTED_SCHEMA_VERSION = 11


class PatchError(RuntimeError):
    """数据库状态不允许安全构造夹具；不得继续下结论。"""


def fail(message: str) -> int:
    print(json.dumps({"ok": False, "message": str(message)}, ensure_ascii=False))
    return 2


def database_uri(database_path: str) -> str:
    absolute = Path(database_path).absolute().as_posix()
    return "file:" + quote(absolute, safe="/:") + "?mode=rw"


def parse_timestamp(value: str) -> datetime:
    parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if parsed.tzinfo is None:
        raise PatchError(f"恢复历史时间缺少时区：{value}")
    return parsed


def format_timestamp(value: datetime) -> str:
    return value.astimezone(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def main() -> int:
    parser = argparse.ArgumentParser(add_help=True)
    parser.add_argument("database_path")
    parser.add_argument("--work-item", required=True)
    parser.add_argument("--mode", choices=("same", "rollback"), required=True)
    args = parser.parse_args()

    # 1. 连接 SQLite 前先执行现有原生路径守卫；失败时不打开数据库。
    try:
        assert_guarded_path("database", args.database_path)
        if not Path(args.database_path).is_file():
            raise PathGuardError("数据库文件不存在。已按 fail-closed 停止。")
    except PathGuardError as error:
        print(f"SAFETY_REFUSED: {error}", file=sys.stderr)
        return 3

    connection = None
    try:
        connection = sqlite3.connect(database_uri(args.database_path), uri=True, timeout=10.0)
        connection.execute("PRAGMA busy_timeout = 5000")
        schema_version = int(
            connection.execute("PRAGMA user_version").fetchone()[0]
        )
        if schema_version != SUPPORTED_SCHEMA_VERSION:
            raise PatchError(
                f"schema 版本不是 {SUPPORTED_SCHEMA_VERSION}：{schema_version}；夹具只支持当前 schema"
            )
        restored_rows = connection.execute(
            "SELECT write_order, occurred_at FROM work_item_history "
            "WHERE work_item_id = ?1 AND event_type = 'restored' "
            "ORDER BY write_order ASC",
            (args.work_item,),
        ).fetchall()
        if len(restored_rows) < 2:
            raise PatchError(
                f"事项恢复历史少于 2 条，无法构造两次恢复时钟场景：{args.work_item}"
            )
        last_order = int(restored_rows[-1][0])
        last_occurred_at = str(restored_rows[-1][1])
        first_occurred_at = str(restored_rows[0][1])
        if args.mode == "same":
            patched_at = first_occurred_at
        else:
            rolled_back = parse_timestamp(first_occurred_at) - timedelta(hours=1)
            patched_at = format_timestamp(rolled_back)
        changed = connection.execute(
            "UPDATE work_item_history SET occurred_at = ?1 WHERE write_order = ?2",
            (patched_at, last_order),
        ).rowcount
        if changed != 1:
            raise PatchError(f"恢复历史更新行数异常：{changed}")
        connection.commit()
        payload = {
            "ok": True,
            "workItemId": args.work_item,
            "mode": args.mode,
            "schemaVersion": schema_version,
            "restoreWriteOrders": [int(row[0]) for row in restored_rows],
            "before": last_occurred_at,
            "after": patched_at,
        }
        print(json.dumps(payload, ensure_ascii=False))
        return 0
    except (sqlite3.Error, PatchError) as error:
        if connection is not None:
            connection.rollback()
        return fail(error)
    finally:
        if connection is not None:
            connection.close()


if __name__ == "__main__":
    sys.exit(main())
