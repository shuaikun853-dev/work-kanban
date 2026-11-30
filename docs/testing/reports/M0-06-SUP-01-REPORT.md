# M0-06-SUP-01 测试与交付报告

- 任务 ID：M0-06-SUP-01
- 日期：2026-11-30
- 状态：待审计
- 基线：`9171fe35a7e080097991f547efe37ff5a504257c`
- 分支：`task/M0-06-t101-db-hardening`
- 独立审计：未进行。本报告只记录开发自测。

## 1. 修复前证据

在只加入失败测试、尚未改变判断逻辑时，`cargo test -p workmanager-core --lib m0_06` 结果为 4 passed / 4 failed。

失败与任务描述一致：

- `empty_sidecar_delete_failure_is_not_success`：删除被占用的空 WAL 后函数返回 `Ok(())`。
- `metadata_permission_denied_fails_closed_without_creating_database`：注入 `PermissionDenied` 后仍创建数据库，`created_new: true`。
- `metadata_other_io_error_fails_closed_without_creating_database`：注入 `Interrupted` 后同样创建数据库。
- `peer_commit_is_not_replayed_and_pending_migration_still_runs`：后一个连接报 `table step_two already exists`。

已有的“文件不存在”和“非空 WAL / journal”用例在修复前就是通过的。

## 2. 修改文件

- `crates/workmanager-core/src/database/mod.rs`
- `crates/workmanager-core/src/database/migrations.rs`
- `docs/development/tasks/M0-06-SUP-01.md`
- `docs/development/DEVELOPMENT_PLAN.md`
- `docs/STATUS.md`
- `docs/testing/reports/M0-06-SUP-01-REPORT.md`

没有新依赖，没有新 migration，没有业务表。

## 3. 方案

Sidecar：`fs::metadata` 的 `NotFound` 视为不存在。其他 I/O 错误返回 `database-file-system-failed`，调用方在创建或安装前停止。空的 `-wal` / `-shm` 必须 `remove_file` 成功才继续；非空文件返回原有 `database-wal-consolidation-failed` / `database-orphaned-sidecar`，不删除。

没有把判断抽成新的文件系统框架。测试构建里有一个线程局部注入点，用来制造真实 API 在本机无法稳定产生的 `PermissionDenied` 和 `Interrupted`。

Migration：外层仍先读一次版本，用来跳过显然已经走过的编号。真正执行前使用 `BEGIN IMMEDIATE`，在该写事务里再读 `PRAGMA user_version`。已经大于等于本条版本就回滚这个空事务并跳过；正好是上一条则执行 SQL、写入 `schema_migrations`、更新 `user_version` 后提交。失败仍回滚这一条。结束后如果版本高于本程序支持的版本，返回 `schema-version-too-new`。

选择这个方案是因为它不增加锁表，也不把多个 migration 并进同一个事务。已有的“一条 migration 一个事务”保持不变。

打开已有数据库时，如果本连接没有执行 migration，但版本已经比预检查时更前，仍再做一次完整性检查和外键检查。

## 4. 测试

权限和其他元数据 I/O 使用受控故障注入。这不是 Windows ACL Access Denied 实测。本机对文件执行 `icacls` Deny 后，`fs::metadata` 仍然成功。

删除失败是真实 Windows 共享冲突：空 WAL 以 `share_mode(0)` 打开，`remove_file` 返回 os error 32。文件仍在。

并发测试使用两个独立 SQLite 连接和条件变量。两个连接都先读到版本 1。先执行的连接在 `IMMEDIATE` 事务内停住，后一个连接的 `busy_handler` 确认自己堵在写锁上，然后前者提交。后者跳过版本 2，只执行版本 3。`schema_migrations` 每个版本一行，`user_version` 为 3，`integrity_check` 为 `ok`，外键检查通过。同步不依赖固定 sleep。

## 5. 环境与命令

- OS：Windows 10.0.19045
- Shell：Windows PowerShell 5.1.19041.6456
- rustc：1.100.0 (0ef1bc386 2026-11-09)
- 测试数据目录：`D:\WorkManager-test-data`
- 本机 `LOCALAPPDATA` 在 E 盘，不在 C 盘。

| 命令 | 结果 |
|---|---|
| 修复前 `cargo test -p workmanager-core --lib m0_06` | 4 failed / 4 passed，失败原因见第 1 节 |
| 修复后 `cargo test -p workmanager-core --lib m0_06` | 8 passed |
| `cargo test -p workmanager-core --test migration_rollback` | 5 passed |
| `cargo fmt --all -- --check` | exit 0 |
| `git diff --check` | exit 0 |
| `cargo test --workspace` | 1 failed：`portable_paths::tests::subst_drive_to_c_volume_is_detected_by_handle_volume_identity`。该测试要求 SUBST 目标卷等于 C 盘。本机 `LOCALAPPDATA` 在 E 盘，夹具因此不是 C 盘卷。`portable_paths.rs` 未修改。 |
| `cargo test --workspace -- --skip subst_drive_to_c_volume_is_detected_by_handle_volume_identity` | exit 0。97 passed，1 filtered，0 failed。过滤项就是上面的 SUBST 用例。 |

## 6. Skill

- Ponytail `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`，full
- Matt Pocock skills `255351f0a1d3a3a1b6fcf87200c1110f5e8c5777`：implement、tdd、diagnosing-bugs、code-review

## 7. 审查

Standards：没有新的硬性违规。测试用的条件变量和注入点只在 `cfg(test)` 中存在，与现有初始化锁观察点同一类。两个测试模块各有一个小的目录夹具，没有抽成公共框架。

Spec：实现覆盖两项修复。审查指出第一版并发测试没有钉住“重读发生在写锁之内”。已补上写锁内停住和 `busy_handler` 证明后一个连接堵在锁上。权限错误仍是注入，不是 ACL 实测。

## 8. 遗留

- 未做真实 Windows ACL Access Denied 实测。
- 并发覆盖的是两个连接，不是两个操作系统进程。SQLite 写锁对这两种连接是同一机制。
- `cargo test --workspace` 中与本改动无关的 SUBST 用例在本机失败，原因是 `LOCALAPPDATA` 不在 C 盘。
- 普通 SQLite 仍未加密。DEC-029 的 TOCTOU 未处理。
- 未合并 PR。P2-01 与 PR #8 门禁未改变。
