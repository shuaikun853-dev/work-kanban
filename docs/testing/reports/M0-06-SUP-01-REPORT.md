# M0-06-SUP-01 测试与交付报告

- 任务 ID：M0-06-SUP-01
- 日期：2026-11-30 起；第四轮更新于 2026-12-01；独立代码审查记录同步于 2026-12-15
- 状态：独立代码审查通过（保留已披露的环境验证限制；见第 11 节）
- 基线：`9171fe35a7e080097991f547efe37ff5a504257c`
- 分支：`task/M0-06-t101-db-hardening`
- 独立审计：审计统筹方已对实际合并提交 `ab57bcf7d619e14f6404aeb6a27815335a85fee0` 进行独立源代码审查并给出通过结论（2026-12-15 同步，见第 11 节）。本报告第 1～10 节保留开发自测历史，不追改为审计证据；本轮没有重新执行全部测试，也没有在 PR #13 新增 GitHub Review 或评论。

## 1. 修复前证据

第一轮：在只加入失败测试、尚未改变判断逻辑时，`cargo test -p workmanager-core --lib m0_06` 结果为 4 passed / 4 failed。

失败与任务描述一致：

- `empty_sidecar_delete_failure_is_not_success`：删除被占用的空 WAL 后函数返回 `Ok(())`。
- `metadata_permission_denied_fails_closed_without_creating_database`：注入 `PermissionDenied` 后仍创建数据库，`created_new: true`。
- `metadata_other_io_error_fails_closed_without_creating_database`：注入 `Interrupted` 后同样创建数据库。
- `peer_commit_is_not_replayed_and_pending_migration_still_runs`：后一个连接报 `table step_two already exists`。

已有的“文件不存在”和“非空 WAL / journal”用例在修复前就是通过的。

第二轮，修复前 `locked_empty_shm_stops_initialize_and_keeps_the_file` 失败：正式库路径上的空 SHM 被锁住后，`Database::initialize()` 没有返回 `database-file-system-failed`，而是继续创建并在打开时返回 `database-open-failed`。原因是 `remove_stale_shm_when_creating_new()` 经 `remove_file_if_exists()` 忽略了删除失败。

第一轮并发测试是两个 SQLite 连接、同一个操作系统进程。它不能代替跨进程测试。

## 2. 修改文件

- `crates/workmanager-core/src/database/mod.rs`
- `crates/workmanager-core/src/database/migrations.rs`
- `docs/development/tasks/M0-06-SUP-01.md`
- `docs/development/DEVELOPMENT_PLAN.md`
- `docs/STATUS.md`
- `docs/testing/reports/M0-06-SUP-01-REPORT.md`

没有新依赖，没有新 migration，没有业务表。

## 3. 方案

Sidecar：`symlink_metadata` 只看目录项本身。`NotFound` 视为不存在。符号链接、重解析点和其他非普通文件返回 `database-file-system-failed`，不跟随、不删除。其他 I/O 错误同样停止创建或安装。安装前的空 `-wal` / `-shm` 必须删除成功才继续；非空 WAL、journal 仍返回原有错误并且不删除。主库不存在时，普通 `-shm` 文件仍会删除（含已有测试里的非空索引文件）；删除失败现在停止初始化，不再创建正式库。

没有把判断抽成新的文件系统框架。测试构建里有一个线程局部注入点，用来制造真实 API 在本机无法稳定产生的 `PermissionDenied` 和 `Interrupted`。

Migration：外层仍先读一次版本，用来跳过显然已经走过的编号。真正执行前使用 `BEGIN IMMEDIATE`，在该写事务里再读 `PRAGMA user_version`。已经大于等于本条版本就回滚这个空事务并跳过；正好是上一条则执行 SQL、写入 `schema_migrations`、更新 `user_version` 后提交。失败仍回滚这一条。结束后如果版本高于本程序支持的版本，返回 `schema-version-too-new`。

选择这个方案是因为它不增加锁表，也不把多个 migration 并进同一个事务。已有的“一条 migration 一个事务”保持不变。

打开已有数据库时，如果本连接没有执行 migration，但版本已经比预检查时更前，仍再做一次完整性检查和外键检查。

## 4. 测试

权限和其他元数据 I/O 使用受控故障注入。这不是 Windows ACL Access Denied 实测。本机对文件执行 `icacls` Deny 后，`fs::metadata` 仍然成功。

删除失败是真实 Windows 共享冲突：空 WAL 以 `share_mode(0)` 打开，`remove_file` 返回 os error 32。文件仍在。

同一进程内的两个连接测试仍然保留，名称是 `peer_commit_is_not_replayed_and_pending_migration_still_runs`。它不是跨进程测试。

跨进程测试是 `two_processes_do_not_replay_a_committed_migration`。父进程启动两个 `current_exe --exact` 子进程。两边都先把读到的旧版本写成标记文件。进程 A 在 `IMMEDIATE` 事务里停住并写下锁内版本。进程 B 的 `busy_handler` 在 SQLite 返回忙时写下 `follower-blocked`。A 看到该标记后才提交。B 随后跳过版本 2，只执行版本 3。最终 `user_version` 为 3，`schema_migrations` 的版本 2 和版本 3 各一行，`step_two` 与 `step_three` 各一行，`integrity_check` 为 `ok`，外键检查通过。顺序靠标记文件，等待循环里的 20 毫秒只用于避免空转，不是同步条件。

符号链接：`sidecar_symlink_cases_fail_closed_or_are_not_verified` 在本机失败，消息为 `NOT_VERIFIED`，os error 1314（没有 `SeCreateSymbolicLinkPrivilege`）。悬空链接和指向外部文件的链接都没有创建。这不是 PASS，也没有把跳过记成通过。目录形式的非普通文件由 `directory_sidecar_stops_initialize_and_is_not_deleted` 实际执行并通过：初始化停止，正式库未创建，目录仍在。

正式库 SHM：`locked_empty_shm_stops_initialize_and_keeps_the_file` 用共享冲突锁住空的 `work.db-shm`，`work.db` 不存在。修复后 `Database::initialize()` 返回 `database-file-system-failed`，正式库未创建，SHM 文件仍在。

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
| `cargo test --workspace` | exit 1。lib 测试 36 passed / 2 failed 后停止，集成测试没有继续跑。两个失败是：符号链接用例 `NOT_VERIFIED`（os error 1314，不是 PASS）；`subst_drive_to_c_volume_is_detected_by_handle_volume_identity`。后者已在 main `9171fe35` 的独立 worktree 上用同一环境复现。 |
| 排除上述两项后的 `cargo test --workspace -- --skip ...` | exit 0。用于确认其余用例，不代替上面的完整命令。 |
| 第二轮 `cargo test -p workmanager-core --lib m0_06` | 12 passed，1 failed。失败项是符号链接用例，原因是 os error 1314，记为 NOT_VERIFIED，不是 PASS。跨进程 Migration 与锁定 SHM 用例通过。 |
| main `9171fe35` 独立 worktree：`cargo test -p workmanager-core --lib subst_drive_to_c_volume_is_detected_by_handle_volume_identity` | FAILED。Q: 卷身份是 `harddiskvolume6`，C: 是 `harddiskvolume3`。与本分支上的失败相同，发生在未包含本补正的基线。本机 `LOCALAPPDATA` 在 E 盘，夹具目标不是 C 盘卷。 |
## 6. Skill

- Ponytail `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`，full
- Matt Pocock skills `255351f0a1d3a3a1b6fcf87200c1110f5e8c5777`：implement、tdd、diagnosing-bugs、code-review

## 7. 审查

Standards：没有新的硬性违规。测试用的条件变量和注入点只在 `cfg(test)` 中存在，与现有初始化锁观察点同一类。两个测试模块各有一个小的目录夹具，没有抽成公共框架。

Spec：实现覆盖两项修复。审查指出第一版并发测试没有钉住“重读发生在写锁之内”。已补上写锁内停住和 `busy_handler` 证明后一个连接堵在锁上。权限错误仍是注入，不是 ACL 实测。

## 8. 遗留

- 未做真实 Windows ACL Access Denied 实测。权限和其他 I/O 元数据错误仍是受控故障注入。
- 符号链接行为没有在本机执行。os error 1314。不是 PASS。
- 同一进程的双连接测试还在，但它不是跨进程证据。跨进程证据是单独的两个子进程测试。
- 普通 SQLite 仍未加密。DEC-029 未改。
- P2-01 门禁已按 2026-11-30 的用户决定豁免。服务端历史清理没有完成。DEC-035 在未合并的 PR #12，没有进入 main。PR #8 仍要独立审计、用户验收和用户明确授权。
- 本 PR 未合并。M0-06 仍是只读核验，这次代码修改不算作 M0-06 原任务的实现。

## 9. 第三轮补正（重解析点属性位）

第三轮实现提交是 `c9eab4c86a2a3b77b1a721354f6c94a5302036b7`。本段所在的后续文档提交只补上这个 SHA，不改变代码。最新 HEAD 以 `git rev-parse HEAD` 为准。

修复前，`sidecar_entry_must_stop` 只看 `is_symlink || !is_file`。`reparse_point_attribute_rejects_a_file_that_is_not_a_symlink` 失败：`0x0020 | 0x0400`、`is_symlink=false`、`is_file=true` 时函数返回 false。这对应非 Name Surrogate 的文件型重解析点。

修复后，`classify_sidecar` 仍用 `symlink_metadata`，不跟随链接。`MetadataExt::file_attributes()` 带有 `FILE_ATTRIBUTE_REPARSE_POINT`（0x0400）时立即返回 `database-file-system-failed`。符号链接和非普通文件仍然拒绝。`NotFound` 仍表示不存在。普通文件仍返回长度。代码不删除、不修改重解析点指向的外部对象。

真实文件系统夹具是目录 Junction（`cmd /c mklink /J`），不需要 `SeCreateSymbolicLinkPrivilege`。`directory_junction_sidecar_stops_initialize_and_leaves_the_target`：Junction 的属性位包含 0x0400；`Database::initialize()` 返回 `database-file-system-failed`；正式数据库不存在；外部目标文件内容不变；只删除 Junction 链接本身。

符号链接用例 `sidecar_symlink_cases_fail_closed_or_are_not_verified` 标为 `#[ignore]`。默认套件不运行它。Ignored 不是 PASS。手动命令：

`cargo test -p workmanager-core --lib sidecar_symlink_cases_fail_closed_or_are_not_verified -- --ignored --nocapture`

本机执行该命令时失败，消息为 `NOT_VERIFIED`，os error 1314。悬空链接和指向外部文件的链接都没有创建。没有把这项写成 PASS。

没有真实 Windows ACL Access Denied 实测。权限错误仍是受控故障注入。

Migration 业务逻辑本轮没有改。跨进程测试 `two_processes_do_not_replay_a_committed_migration` 在 `cargo test -p workmanager-core --lib m0_06` 中通过。`cargo test -p workmanager-core --test migration_rollback` 为 5 passed。

`subst_drive_to_c_volume_is_detected_by_handle_volume_identity` 仍是环境限制。第二轮已在 main `9171fe35` 的独立 worktree 上复现同一失败（Q: 为 `harddiskvolume6`，C: 为 `harddiskvolume3`，本机 `LOCALAPPDATA` 在 E 盘）。本轮没有改 `portable_paths.rs`，保留该对照，不把它记成本次修复的失败或通过。

第三轮完整命令和数量见下方“第三轮命令”表。独立审计未进行。PR 未合并。

### 第三轮命令

| 命令 | 结果 |
|---|---|
| 修复前 `cargo test -p workmanager-core --lib reparse_point_attribute_rejects_a_file_that_is_not_a_symlink` | 1 failed。断言 `sidecar_entry_must_stop(0x0020 \| 0x0400, false, true)` 失败 |
| 修复后 `cargo test -p workmanager-core --lib m0_06` | 16 passed，1 ignored。ignored 是符号链接用例，不是 PASS。其中包含跨进程 `two_processes_do_not_replay_a_committed_migration` 和 Junction 用例 |
| `cargo test -p workmanager-core --lib sidecar_symlink_cases_fail_closed_or_are_not_verified -- --ignored --nocapture` | 1 failed。`NOT_VERIFIED`，os error 1314。不是 PASS |
| `cargo test -p workmanager-core --test migration_rollback` | 5 passed |
| `cargo fmt --all -- --check` | exit 0（最后一次代码修改之后） |
| `git diff --check` | exit 0（提交前工作区） |
| `cargo test --workspace` | exit 101。`src-tauri` 单元测试 4 passed 后，`workmanager-core` lib 为 40 passed / 1 failed / 1 ignored，随后 fail-fast，集成测试没有继续。失败项只有 `subst_drive_to_c_volume_is_detected_by_handle_volume_identity`。本轮实测 Q: 为 `harddiskvolume6`，C: 为 `harddiskvolume3`。符号链接用例是 ignored，不是失败，也不是 PASS |
| 排除 SUBST 后的 `cargo test --workspace -- --skip subst_drive_to_c_volume_is_detected_by_handle_volume_identity` | exit 0。105 passed，1 ignored，1 filtered。ignored 仍是符号链接用例 |

## 10. 第四轮补正（正式数据库文件重解析点与 P2-01 当前规则）

第四轮在第三轮 Sidecar 修复之后，补上正式数据库文件自己的缺口。`inspect_existing_database()` 原来只用 `metadata.is_file()`。Windows 上非 Name Surrogate 的文件型重解析点可以同时是 `is_symlink()==false`、`is_file()==true`，并且 `file_attributes()` 含 `FILE_ATTRIBUTE_REPARSE_POINT`（0x0400）。这种路径不能再被当成普通数据库文件打开。

`database_file_reparse_must_stop` 与 Sidecar 共用 `has_reparse_point_attribute`。它只在“是文件、不是符号链接、带 0x0400”时返回 true。`inspect_existing_database()` 在调用 SQLite 之前执行这个判断，命中后返回 `database-file-system-failed`。符号链接和目录仍返回 `database-path-not-file`。`NotFound` 仍是不存在。其他元数据错误仍是 `database-file-system-failed`。检查失败不创建、不删除、不改写目标。

`database_file_reparse_attribute_rejects_non_symlink_file` 固定属性组合 `0x0020 | 0x0400`、`is_symlink=false`、`is_file=true`。这是纯判断测试，不是真实 NTFS Reparse Point 集成测试。本机用 `FSCTL_SET_REPARSE_POINT` 没有创建出这种文件；`DeviceIoControl` 返回 os error 6。rustc 1.100 的 Windows Unix socket API 仍是 unstable，没有用来冒充夹具。

真实文件覆盖：普通文件返回长度；目录返回 `database-path-not-file` 且目录还在；缺失文件返回 `Ok(None)`。正式数据库文件的元数据错误使用单独的受控注入槽，上下文是“检查数据库文件状态”，初始化不创建正式库。这不是真实 ACL 测试。Sidecar 原来的注入槽没有改用途：`metadata_permission_denied_fails_closed_without_creating_database` 和 `metadata_other_io_error_fails_closed_without_creating_database` 仍断言上下文是“检查数据库残留文件”。

实现提交是 `a8ae975aed8e337adb26defc87c58d119afefe0e`。注入槽分开的复核提交是 `9df44d19f94c17b0b8263d1fdbc839e46b28e16e`。它不改变生产环境的重解析点判断。记录这两个 SHA 的文档提交是第四轮最终 HEAD。

符号链接用例仍是 `#[ignore]`。Ignored 不是 PASS。第四轮只在该用例已经能创建链接之后，增加正式数据库路径本身的符号链接断言。本机没有 `SeCreateSymbolicLinkPrivilege`，用例在创建第一个链接前就以 `NOT_VERIFIED` 和 os error 1314 失败，正式库符号链接场景没有执行。

P2-01：`AGENTS.md` 8.6、开发理念第 8 节和任务模板不再把 2026-11-25 方案 A 写成当前硬门禁。当前合并条件是独立审计、用户验收和用户明确授权。服务端历史仍未清理，P2-01 没有关闭。方案 A 保留为已被 2026-11-30 决定取代的历史记录。README 和 DEC-033 做了同样区分。DEC-035 仍只在未合并的 PR #12。

第四轮 Skill：Ponytail full `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`；Matt Pocock implement 与 tdd，上游 HEAD `fe3b143d813e0d9f0b22531e4e4c5f239745d643`。

第四轮命令见下表。完整 Workspace 的唯一失败仍是 SUBST 环境问题，不能把跳过该项之后的结果写成全部通过。独立审计未进行。PR 未合并。

### 第四轮命令

| 命令 | 退出码 | passed | failed | ignored | filtered |
|---|---|---|---|---|---|
| `cargo fmt --all -- --check` | 0 | 不适用 | 不适用 | 不适用 | 不适用 |
| `cargo test -p workmanager-core --lib m0_06` | 0 | 21 | 0 | 1 | 25 |
| `cargo test -p workmanager-core --test migration_rollback` | 0 | 5 | 0 | 0 | 0 |
| `cargo test -p workmanager-core --lib sidecar_symlink_cases_fail_closed_or_are_not_verified -- --ignored --nocapture` | 101 | 0 | 1 | 0 | 46 |
| `cargo test --workspace` | 101 | 见说明 | 1 | 1 | 0 |
| `cargo test --workspace -- --skip subst_drive_to_c_volume_is_detected_by_handle_volume_identity` | 0 | 110 | 0 | 1 | 1 |
| `git diff --check` | 0 | 不适用 | 不适用 | 不适用 | 不适用 |

`m0_06` 的 1 个 ignored 是符号链接用例，不是 PASS。filtered 25 是同一 lib 里不匹配 `m0_06` 的其他测试。

符号链接手动用例失败消息是 `NOT_VERIFIED`，os error 1314。悬空链接、外部文件链接和正式数据库路径上的符号链接都没有创建。正式库符号链接断言没有执行。这不是 PASS。

`cargo test --workspace` 在 `src-tauri` 单元测试 4 passed 和一个 0 测试包之后，`workmanager-core` lib 为 45 passed / 1 failed / 1 ignored，随后 fail-fast，集成测试没有继续。唯一失败是 `subst_drive_to_c_volume_is_detected_by_handle_volume_identity`。本轮 Q: 为 `harddiskvolume6`，C: 为 `harddiskvolume3`。符号链接用例在这次完整命令里是 ignored，不是 failed，也不是 PASS。

排除 SUBST 后的 110 passed 是各包结果相加：比第三轮的 105 多出本轮 5 个正式数据库文件测试。1 ignored 仍是符号链接用例，1 filtered 是被跳过的 SUBST 用例。这个命令不代替上面的完整 Workspace 命令。

## 11. 独立代码审查补充记录（2026-12-15 同步）

- 审查对象：实际合并提交 `ab57bcf7d619e14f6404aeb6a27815335a85fee0`（PR #13 合并提交）。本次同步时 `origin/main` 为 `6d67d56d598475885770947be7715a92568cfdeb`。
- 结论来源：审计统筹方提供的独立源代码审查结论。本开发代理只做记录同步，没有把自身开发自测改写为独立审计，也没有在 PR #13 上新增或伪造 GitHub Review、评论。
- **独立代码审查结论：通过，保留已披露的环境验证限制。**
- 审查结论包括：
  - Sidecar fail-closed 逻辑符合任务要求。
  - Migration 写锁内重新读取 `user_version` 的实现正确。
  - 并发 Migration 跳过已提交版本、继续未执行版本的逻辑正确。
  - 跨进程测试设计能够验证真实 SQLite 写锁竞争。
  - 未发现需要修改产品代码的 P0/P1 缺陷。
  - 当前 main 中关键实现与审查提交一致。
- 本次同步时的一致性核对：`crates/workmanager-core/src/database/mod.rs` 在 `ab57bcf` 与 `origin/main` 之间没有差异；`migrations.rs` 的差异仅为新增 migration 0003～0015 和 `LATEST_SCHEMA_VERSION` 从 2 更新为 15，未发现 Sidecar 或 Migration 执行逻辑被改写。该核对是文档同步时的 `git diff` 检查，不是重新进行独立审计。
- 范围和限制：
  - 这是独立**源代码审查**结论，不是重新执行全部测试；本报告第 1～10 节的历史测试结果保持不变，也不把本次审查描述成重新执行了测试。
  - 符号链接（本机 os error 1314）、真实 Windows ACL Access Denied、SUBST 卷身份等已披露的环境验证限制继续保留；受控故障注入不写成真实 ACL 测试。
  - 同步时 PR #13 仍为 0 review、0 comment；合并提交仍为 `ab57bcf`。本次同步没有修改 PR #13 的 GitHub Review 或评论状态。
  - M0-06 的只读核验与本补充修复分开管理。本审计记录只对应 M0-06-SUP-01，**不关闭 M0-06，也不把 M0-06 写成完成**。
