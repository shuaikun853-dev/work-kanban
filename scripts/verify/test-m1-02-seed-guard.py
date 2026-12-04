#!/usr/bin/env python3
"""M1-02 seed 夹具的数据库 / sidecar 原生路径守卫定向测试。

验证 `seed-m1-02-in-progress.py` 在连接 SQLite 之前：
1. 把原始绝对路径交给仓库现有的 `database` 原生守卫（数据库文件、父目录、UAT 根和
   已存在的 `-wal` / `-shm` / `-journal` sidecar 都必须是可信普通文件）；
2. 拒绝测试根之外、父目录 / 数据库 / sidecar 被 Junction / 符号链接重定向、
   以及缺失的数据库；
3. 所有拒绝都发生在写入前：不新增文件、不新增记录；
4. 合规隔离库仍能插入一条虚构工作事项。

用法：
  python -X utf8 scripts/verify/test-m1-02-seed-guard.py
  python -X utf8 scripts/verify/test-m1-02-seed-guard.py \
      --evidence D:\\WorkManager-test-data\\m1-02-seed-guard-evidence-<ts>\\evidence\\m1-02-seed-guard.json

退出码：0 = 全部 PASS（允许明确记录的 SKIP）；1 = 存在 FAIL；2 = 前置条件不满足。
"""

from __future__ import annotations

import json
import os
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))

import t1_04_path_test_support as support  # noqa: E402

SEED_SCRIPT = SCRIPT_DIR / "seed-m1-02-in-progress.py"
TEST_ROOT = Path(r"D:\WorkManager-test-data")
TITLE = "路径守卫虚构进行中事项"

checks: list[dict] = []
skips: list[dict] = []


def sanitize_detail(text: str) -> str:
    """同时清除原始路径和 JSON 字符串中的转义反斜杠路径。"""
    sanitized = support.sanitize(text)
    escaped_root = str(TEST_ROOT).replace("\\", "\\\\")
    return sanitized.replace(escaped_root, "<test-root>")


def check(name: str, passed: bool, detail: str = "") -> None:
    entry = {
        "name": name,
        "pass": bool(passed),
        "detail": sanitize_detail(detail),
    }
    checks.append(entry)
    suffix = f" — {entry['detail']}" if entry["detail"] else ""
    print(f"{'PASS' if passed else 'FAIL'} {name}{suffix}")


def skip(name: str, reason: str) -> None:
    skips.append({"name": name, "reason": sanitize_detail(reason)})
    print(f"SKIP {name} — {sanitize_detail(reason)}")


def run_seed(database_path: Path, title: str = TITLE) -> tuple[int, dict | None, str]:
    completed = subprocess.run(
        [sys.executable, "-X", "utf8", str(SEED_SCRIPT), str(database_path), title],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=180,
        check=False,
    )
    payload = None
    for line in reversed([line.strip() for line in completed.stdout.splitlines() if line.strip()]):
        try:
            candidate = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(candidate, dict):
            payload = candidate
            break
    detail = (completed.stdout + completed.stderr).strip()[-600:]
    return completed.returncode, payload, detail


def create_current_schema_database(path: Path) -> None:
    support.create_database_file(path, b"")
    connection = sqlite3.connect(path)
    try:
        connection.executescript(
            """
            PRAGMA user_version = 10;
            CREATE TABLE work_items (
                id               TEXT PRIMARY KEY NOT NULL,
                project_id       TEXT,
                title            TEXT NOT NULL,
                lifecycle_status TEXT NOT NULL,
                importance       INTEGER,
                urgency          INTEGER,
                due_date         TEXT,
                description      TEXT,
                work_link        TEXT,
                created_at       TEXT NOT NULL,
                updated_at       TEXT NOT NULL
            );
            """
        )
        connection.commit()
    finally:
        connection.close()
    support.guard_path("database", str(path))


def read_row_count(database_path: Path) -> int:
    connection = sqlite3.connect(f"{database_path.as_uri()}?mode=rw", uri=True)
    try:
        return int(connection.execute("SELECT COUNT(*) FROM work_items").fetchone()[0])
    finally:
        connection.close()


def main() -> int:
    evidence_argument = None
    if "--evidence" in sys.argv:
        index = sys.argv.index("--evidence")
        if index + 1 >= len(sys.argv):
            print("FAIL evidence.argument — --evidence 缺少路径")
            return 2
        evidence_argument = sys.argv[index + 1]

    support.guard_path("test-root", str(TEST_ROOT))
    registry = support.PathCaseRegistry()
    evidence = support.EvidenceTarget(evidence_argument)
    evidence.prepare()

    try:
        # 1. 合规隔离库：守卫通过后仍能插入一条虚构事项。
        valid_case = registry.new_case("seed-guard-valid")
        valid_db = valid_case.path / "work.db"
        create_current_schema_database(valid_db)
        code, payload, detail = run_seed(valid_db)
        row_count = read_row_count(valid_db)
        title = None
        status = None
        if row_count == 1:
            connection = sqlite3.connect(f"{valid_db.as_uri()}?mode=rw", uri=True)
            try:
                title, status = connection.execute(
                    "SELECT title, lifecycle_status FROM work_items"
                ).fetchone()
            finally:
                connection.close()
        check(
            "seed.validIsolatedDatabaseInserts",
            code == 0
            and payload is not None
            and payload.get("ok") is True
            and row_count == 1
            and title == TITLE
            and status == "in_progress",
            f"exit={code} rows={row_count} title={title} status={status}",
        )
        check(
            "seed.validIsolatedDatabaseStillTrusted",
            support.guard_path("database", str(valid_db))["ok"] is True,
            "写入后数据库仍通过原生守卫",
        )

        # 2. 测试根之外的目标：守卫在连接前拒绝，且不创建任何文件。
        outside_dir = Path(
            rf"D:\WorkManager-test-data-outside-{os.getpid()}-{int(time.time() * 1000)}"
        )
        outside_db = outside_dir / "work.db"
        code, payload, detail = run_seed(outside_db)
        check(
            "seed.outsideRootRejected",
            code == 2
            and payload is not None
            and payload.get("ok") is False
            and "原生" in str(payload.get("message", "")),
            f"exit={code} detail={detail[:240]}",
        )
        check(
            "seed.outsideRootNoNewFiles",
            not support.path_present(outside_dir)
            and not support.path_present(outside_db)
            and not support.path_present(Path(str(outside_db) + "-wal")),
            "测试根外目标及 sidecar 均不存在",
        )

        # 3. 数据库父目录是 Junction：守卫拒绝，目标库内容不变。
        junction_case = registry.new_case("seed-guard-junction-parent")
        junction_target = junction_case.path / "target"
        junction_target.mkdir()
        junction_db = junction_target / "work.db"
        create_current_schema_database(junction_db)
        junction_link = junction_case.path / "linked"
        support.make_junction(junction_link, junction_target)
        junction_case.track_link(junction_link)
        before_junction = support.snapshot_tree(junction_target)
        code, payload, detail = run_seed(junction_link / "work.db")
        after_junction = support.snapshot_tree(junction_target)
        check(
            "seed.junctionParentRejected",
            code == 2
            and payload is not None
            and payload.get("ok") is False
            and "原生" in str(payload.get("message", "")),
            f"exit={code} detail={detail[:240]}",
        )
        check(
            "seed.junctionParentTargetUnchanged",
            support.snapshot_unchanged(before_junction, after_junction)
            and read_row_count(junction_db) == 0,
            f"rows={read_row_count(junction_db)}",
        )

        # 4. 数据库侧车路径是 Junction：守卫拒绝，数据库不新增记录。
        sidecar_case = registry.new_case("seed-guard-junction-sidecar")
        sidecar_db = sidecar_case.path / "work.db"
        create_current_schema_database(sidecar_db)
        sidecar_target = sidecar_case.path / "target"
        sidecar_target.mkdir()
        sidecar_link = sidecar_case.path / "work.db-wal"
        support.make_junction(sidecar_link, sidecar_target)
        sidecar_case.track_link(sidecar_link)
        before_sidecar = support.snapshot_tree(sidecar_target)
        code, payload, detail = run_seed(sidecar_db)
        after_sidecar = support.snapshot_tree(sidecar_target)
        check(
            "seed.sidecarJunctionRejected",
            code == 2
            and payload is not None
            and payload.get("ok") is False
            and "原生" in str(payload.get("message", "")),
            f"exit={code} detail={detail[:240]}",
        )
        check(
            "seed.sidecarJunctionNoNewRecord",
            support.snapshot_unchanged(before_sidecar, after_sidecar)
            and read_row_count(sidecar_db) == 0,
            f"rows={read_row_count(sidecar_db)}",
        )

        # 5. 缺失数据库：守卫在连接前拒绝，不创建空库或 sidecar。
        missing_case = registry.new_case("seed-guard-missing")
        missing_db = missing_case.path / "missing.db"
        code, payload, detail = run_seed(missing_db)
        check(
            "seed.missingDatabaseRejected",
            code == 2
            and payload is not None
            and payload.get("ok") is False
            and "原生" in str(payload.get("message", "")),
            f"exit={code} detail={detail[:240]}",
        )
        check(
            "seed.missingDatabaseNotCreated",
            not support.path_present(missing_db)
            and not support.path_present(Path(str(missing_db) + "-wal"))
            and not support.path_present(Path(str(missing_db) + "-shm")),
            "缺失数据库未被 SQLite 自动创建",
        )

        # 6. 相对路径：在原生守卫之前拒绝。
        code, payload, detail = run_seed(Path("relative-work.db"))
        check(
            "seed.relativePathRejected",
            code == 2 and payload is not None and payload.get("ok") is False,
            f"exit={code} detail={detail[:240]}",
        )

        # 7. 符号链接父目录：本机无创建权限时明确 SKIP，不伪造 PASS。
        symlink_case = registry.new_case("seed-guard-symlink-parent")
        symlink_target = symlink_case.path / "target"
        symlink_target.mkdir()
        symlink_db = symlink_target / "work.db"
        create_current_schema_database(symlink_db)
        symlink_link = symlink_case.path / "linked"
        try:
            os.symlink(symlink_target, symlink_link, target_is_directory=True)
        except OSError as error:
            skip(
                "seed.symlinkParentRejected",
                f"本机无法创建目录符号链接，未验证：{error}",
            )
        else:
            before_symlink = support.snapshot_tree(symlink_target)
            code, payload, detail = run_seed(symlink_link / "work.db")
            after_symlink = support.snapshot_tree(symlink_target)
            check(
                "seed.symlinkParentRejected",
                code == 2
                and payload is not None
                and payload.get("ok") is False
                and "原生" in str(payload.get("message", "")),
                f"exit={code} detail={detail[:240]}",
            )
            check(
                "seed.symlinkParentTargetUnchanged",
                support.snapshot_unchanged(before_symlink, after_symlink)
                and read_row_count(symlink_db) == 0,
                f"rows={read_row_count(symlink_db)}",
            )
            os.unlink(symlink_link)

        ok = all(item["pass"] for item in checks)
        evidence.write(
            {
                "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                "pass": ok,
                "checks": checks,
                "skips": skips,
            }
        )
        print(
            f"M1-02 seed guard {'PASS' if ok else 'FAIL'} "
            f"checks={len(checks)} skips={len(skips)}"
        )
        return 0 if ok else 1
    finally:
        for case in registry.cases:
            for link in case.tracked_links:
                supporting_link = Path(link)
                if support.path_present(supporting_link):
                    try:
                        support.remove_junction(supporting_link)
                    except support.SupportError as error:
                        print(f"WARN cleanup junction: {error}")
        cleanup = registry.cleanup_all()
        for entry in cleanup:
            if not entry.get("safe") or not entry.get("removed"):
                print(f"WARN cleanup: {json.dumps(entry, ensure_ascii=False)}")


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # noqa: BLE001
        import traceback

        traceback.print_exc()
        print(f"FAIL test harness — {error}")
        sys.exit(2)
