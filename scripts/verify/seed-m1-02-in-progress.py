#!/usr/bin/env python3
"""M1-02 隔离测试数据：向已初始化的 UAT 数据库插入一条进行中的虚构工作事项。

只在专用测试根目录 `D:\\WorkManager-test-data` 下、schema 版本为 7 的数据库上写入。
该脚本属于测试夹具：真实用户界面没有把工作事项放进「进行中」的入口（每日安排/当前
工作属于 M2），所以第一条真实操作路径用这里准备的进行中事项，后续放弃、恢复和完成
全部通过真实界面完成。

用法：python scripts/verify/seed-m1-02-in-progress.py <work.db> [title]
输出：一行 JSON（ok/id/title/status/schemaVersion），失败时退出码 2。
"""

import datetime
import json
import os
import pathlib
import sqlite3
import sys
import uuid

TEST_ROOT = pathlib.Path(r"D:\WorkManager-test-data")
EXPECTED_SCHEMA_VERSION = 7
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
if database_path.is_symlink():
    fail("数据库路径不能是符号链接")
try:
    database_path.resolve(strict=False).relative_to(TEST_ROOT.resolve(strict=False))
except ValueError:
    fail("数据库必须位于专用测试根目录 D:\\WorkManager-test-data 下")
if not database_path.is_file():
    fail("数据库文件不存在；请先用 Debug 应用在隔离目录初始化一次")

now = datetime.datetime.now(datetime.timezone.utc)
timestamp = now.strftime("%Y-%m-%dT%H:%M:%S.") + f"{now.microsecond // 1000:03d}Z"
item_id = str(uuid.uuid4())

connection = sqlite3.connect(database_path, timeout=10)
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
