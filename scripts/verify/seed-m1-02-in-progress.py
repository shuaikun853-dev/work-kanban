#!/usr/bin/env python3
"""M1-02 隔离测试数据：向已初始化的 UAT 数据库插入一条进行中的虚构工作事项。

只在专用测试根目录 `D:\\WorkManager-test-data` 下、schema 版本为 10（当前分支迁移版本）的既有数据库上写入。
该脚本属于测试夹具：真实用户界面没有把工作事项放进「进行中」的入口（每日安排/当前
工作属于 M2），所以第一条真实操作路径用这里准备的进行中事项，后续放弃、恢复和完成
全部通过真实界面完成。

安全边界：连接 SQLite 之前，把命令行收到的原始绝对路径交给仓库现有的
`guard-t1-04-path.ps1 -Kind database` 原生守卫。守卫会验证测试根信任锚、数据库父目录、
数据库文件本身和已存在的 `-wal` / `-shm` / `-journal` sidecar，拒绝测试根之外、缺失
数据库、目录联接 / 符号链接 / 其他重解析点。之后用 SQLite `mode=rw` 打开既有数据库，
绝不让 SQLite 自动创建新文件。

用法：python scripts/verify/seed-m1-02-in-progress.py <work.db> [title]
输出：一行 JSON（ok/id/title/status/schemaVersion），失败时退出码 2。
"""

import datetime
import json
import pathlib
import sqlite3
import sys
import uuid

SCRIPT_DIR = pathlib.Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from t1_04_path_guard import PathGuardError, assert_guarded_path  # noqa: E402

EXPECTED_SCHEMA_VERSION = 10
DEFAULT_TITLE = "虚构进行中事项"


def fail(message: str) -> None:
    print(json.dumps({"ok": False, "message": message}, ensure_ascii=False))
    sys.exit(2)


if len(sys.argv) < 2:
    fail("用法：seed-m1-02-in-progress.py <work.db> [title]")
database_path = pathlib.Path(sys.argv[1])
title = sys.argv[2] if len(sys.argv) > 2 else DEFAULT_TITLE
if title.strip() == "":
    fail("测试标题不能为空")

if not database_path.is_absolute():
    fail("数据库路径必须是绝对路径")

# 原始绝对路径直接交给原生守卫；不先 resolve / 跟随重解析点，也不在 Python 里重复
# 实现测试根前缀判断。
try:
    assert_guarded_path("database", str(database_path))
except PathGuardError as error:
    fail(f"数据库路径未通过原生安全检查：{error}")

now = datetime.datetime.now(datetime.timezone.utc)
timestamp = now.strftime("%Y-%m-%dT%H:%M:%S.") + f"{now.microsecond // 1000:03d}Z"
item_id = str(uuid.uuid4())

try:
    connection = sqlite3.connect(
        f"{database_path.as_uri()}?mode=rw", uri=True, timeout=10
    )
except sqlite3.Error as error:
    fail(f"无法以 mode=rw 打开既有测试数据库：{error}")

try:
    connection.execute("PRAGMA foreign_keys = ON")
    schema_version = connection.execute("PRAGMA user_version").fetchone()[0]
    if schema_version != EXPECTED_SCHEMA_VERSION:
        fail(f"schema 版本不是 {EXPECTED_SCHEMA_VERSION}：{schema_version}")
    connection.execute(
        "INSERT INTO work_items (\
             id, project_id, title, lifecycle_status, importance, urgency, due_date, \
             description, work_link, created_at, updated_at\
         ) VALUES (?1, NULL, ?2, 'in_progress', NULL, NULL, NULL, NULL, NULL, ?3, ?3)",
        (item_id, title, timestamp),
    )
    connection.commit()
except sqlite3.Error as error:
    fail(f"写入隔离测试数据失败：{error}")
finally:
    connection.close()

print(
    json.dumps(
        {
            "ok": True,
            "id": item_id,
            "title": title,
            "status": "in_progress",
            "schemaVersion": EXPECTED_SCHEMA_VERSION,
        },
        ensure_ascii=False,
    )
)
