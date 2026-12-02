# M1-01 工作事项查看与编辑 — 开发自测报告

**任务：** M1-01 工作事项查看与编辑
**报告时间：** 2026-12-02（Asia/Shanghai）
**当前状态** M1-01 独立复审通过，用户于 2026-12-02 确认验收通过。验收基线为 `e4f8d75875819ee73d9b65d3dac50cd8ffbdd5b3`。PR #18 等待合并授权。
**分支：** `task/M1-01-work-item-view-edit`
**实现提交：** `6db99643f89c303319b508b64fa5a27faac5b4f0`
**补正提交：** `7c74200038de235b2a5dc297b959441ec11bbe8c`
**探针补正提交：** `3ff875622060ab81f4b85bf4a46be484cc4e90e3`
**基线：** `5b2e19bfdaab1ad6540ff1ddc381698cd9b0678b`（PR #16 合并提交，含 Migration 0001～0004）
**环境：** Windows 10.0.19045，rustc 1.100.0，Windows PowerShell 5.1，Node 随仓库 `npm run check` / `npm run build`
**运行入口：** 在本分支执行 `npm run tauri dev`。Debug 构建必须设置 `WORKMANAGER_TEST_PORTABLE_ROOT` 为 D 盘隔离目录；未设置时拒绝启动。正式数据目录 `D:\WorkManager` 未使用。

各测试章节保留对应轮次的开发自测和补正记录。本次独立复审与用户验收见末节。

## 范围

复用待安排列表、创建表单的字段样式和现有工作事项保存链路。可查看和编辑标题、所属项目、重要程度、紧急程度、截止日期、描述、工作链接。评分已填写时为 1～5，留空为 NULL。截止日期、描述、工作链接的空白按现有空值语义保存为 NULL。工作链接只保存和展示文本。

基线 schema 没有 `work_link`。本轮只追加 `0005_work_item_work_link`：`ALTER TABLE work_items ADD COLUMN work_link TEXT`。不重建表，不改已有列，不写入 `pinned_rank`、状态历史或子任务。

未做：生命周期状态流转、状态历史、子任务、每日看板、置顶。快速创建仍只收集标题和项目。

## 验收结果

### A1 查看完整字段

通过。待安排列表中，单条创建和多项目副本都能打开「查看 / 编辑」。对话框读回标题、所属项目、未设置的重要程度和紧急程度、空截止日期、空描述、空工作链接，以及只读状态「待安排」。

证据：Debug UI 第一轮 `a1.single.*` 与 `a1.copy.*` 均为 PASS。截图 [edit-single.png](M1-01-assets/screenshots/edit-single.png)。

### A2 保存、刷新、重启，且只改当前事项

通过。把单条事项改为标题「单条已修改」、项目乙、重要程度 5、紧急程度 1、截止日期 2026-12-31、描述「虚构描述」、链接 `https://example.com/m1-01` 后，列表出现成功提示和新标题，所属项目变为项目乙。同组另一副本仍为「多项目副本工作」且仍属于项目甲，生命周期保持 `pending`。关闭进程后用同一测试目录再次启动，对话框和 `get_work_item` 读回上述新值，另一副本标题未变。

证据：第一轮 `a2.*` PASS；重启轮 `restart.*` PASS。截图 [pending-after-save.png](M1-01-assets/screenshots/pending-after-save.png)、[edit-after-restart.png](M1-01-assets/screenshots/edit-after-restart.png)。Rust `saves_one_item_and_reads_the_new_values_after_restart` 另外覆盖了归档项目保留原关联、进行中状态不被改写、清空可选字段，以及关闭数据库后再打开。

### A3 校验失败时保留输入，原记录不变

通过，分两条路径记录：

- 界面：标题清空后提示「工作标题不能为空。」，保存按钮不可用，描述和链接仍留在对话框里。数据库中的标题、描述和链接保持保存后的值。截图 [edit-validation.png](M1-01-assets/screenshots/edit-validation.png)。
- 后端：对话框的日期控件和项目下拉不会把 `2026-02-31` 或已不在列表中的项目提交出去。本轮用直接 `update_work_item` 提交重要程度 9、日期 `2026-02-31`、并改到已归档的另一个项目。命令返回 `work-item-importance-invalid`，对话框仍开着并保留输入，原记录的标题、项目、评分、日期和描述不变。Rust `rejected_update_leaves_the_stored_row_unchanged` 分别覆盖空标题、非法评分、非法日期、不存在的项目和改到已归档项目；这些失败都不改原行。

## 测试命令与结果

| 命令 | 结果 |
|---|---|
| `cargo test --offline --manifest-path crates\workmanager-core\Cargo.toml --tests -- --skip subst_drive_to_c_volume_is_detected_by_handle_volume_identity` | 退出码 0。库测试 56 passed / 0 failed / 1 ignored / 1 filtered。集成测试全部通过，其中 `work_item_edit` 3、`work_items` 16、`work_item_copies` 24、`work_items_migration` 5、`creation_groups_migration` 6、`projects` 15、`migration_rollback` 5 |
| `cargo test --offline --manifest-path src-tauri\Cargo.toml --lib commands::work_items` | 10 passed / 0 failed / 6 filtered，退出码 0。含更新请求必须显式携带可空字段 |
| `npm run check` | 退出码 0。svelte-check 0 error / 0 warning；Bridge 48 passed；标题交叉契约 PASS；Design Token 检查 23 files / 0 violations；Design Token 测试 49 passed |
| `npm run build` | 退出码 0。vite 170 modules，构建成功 |
| `npm run tauri dev` 后执行 `node scripts/verify/inspect-m1-01-ui.mjs`，再重启同一目录执行 `--restart` | 第一轮 42 项 PASS，重启轮 13 项 PASS，编排退出码 0 |

被跳过的库测试 `subst_drive_to_c_volume_is_detected_by_handle_volume_identity` 在未跳过时失败：本机 SUBST 卷身份与 C: 不同。这是既有环境结果，不是本任务的 PASS，也不是 M1-01 回归。符号链接 sidecar 测试仍为 ignored / NOT_VERIFIED（os error 1314）。

schema 4 旧行升级由 `work_items_migration` 覆盖：升级后 `work_link` 为 NULL，原标题、项目、状态和可选字段保持原值。

## 界面证据

测试根目录为 `D:\WorkManager-test-data\m1-01-ui-20261201`。应用以 Debug 启动，WebView2 远程调试端口 9341。脚本点击「今日工作 → 待安排」，创建虚构项目和虚构工作，打开编辑，保存，触发空标题，再直接调用拒绝更新，然后结束进程并用同一目录重启。

本轮两次检查写进了同一个 `m1-01-ui.json`，磁盘上留下的是重启轮。脚本现已改为第一轮写 `m1-01-ui.json`、重启轮写 `m1-01-ui-restart.json`。该文件名修正没有再跑一轮。截图和上面的检查名来自已执行的那一轮。

截图：

- [pending-list.png](M1-01-assets/screenshots/pending-list.png)
- [edit-single.png](M1-01-assets/screenshots/edit-single.png)
- [pending-after-save.png](M1-01-assets/screenshots/pending-after-save.png)
- [edit-validation.png](M1-01-assets/screenshots/edit-validation.png)
- [edit-after-restart.png](M1-01-assets/screenshots/edit-after-restart.png)

## 未跑与风险

- 未跑完整 Release 便携验证、Release 故障路径和 T1-02/T1-03/T1-04 的 Release UI 编排。当前应用的 schema 期望已改为 5，历史 T1-03 脚本仍按 schema 3 和 10 字段保留，未改也未重跑。
- SUBST 库测试未通过，按环境问题跳过，不能写成整库 `cargo test` 无过滤通过。
- 符号链接 sidecar 用例仍是 NOT_VERIFIED。
- A3 的非法评分、非法日期和改到已归档项目由 Rust 测试与直接 IPC 证明。日期控件和项目下拉没有一条能自然提交这些非法值的界面路径。
- 独立审计未做。用户验收未做。本 PR 未合并。

## 2026-12-02 补正

审计基线是 `47751344f8cb7eb115245f29ffeaa2a41f4af531`。下面的 A1、A2、A3 是这次补正项，不是上面「验收结果」里的查看、保存和校验失败。状态仍是待审计。

### A1 批量创建的幂等重试

通过。重试身份是创建时的 `requestId`、标题和 `source_project_id` 集合，不看副本当前标题或项目。同一副本依次改标题、改派项目、清空归属后，重试原请求仍返回原批次和原副本 ID，保留已保存的编辑，副本数量不变。同一 `requestId` 携带不同原始标题或不同原始项目集合时返回 `work-item-create-request-conflict`。

schema 6 只追加可空 `source_project_id`。没有改过项目的 schema 5 批次升级后仍能按原请求重试。升级前已经改派的副本只能回填改派后的项目，升级前已经清空归属的成员保持 NULL；这两种旧行再用创建时的项目集合重试会冲突，不会另造原项目，也不会新增副本。

Bridge 的批量响应接受已保存的标题、改派项目和空归属。创建和待安排列表仍只接受 `pending`。

### A2 UI 脚本隔离

通过。`scripts/verify/inspect-m1-01-ui.mjs` 在创建目录、写截图和写 JSON 之前调用 `guard-t1-04-path.ps1`。创建测试项目或事项之前，要求 `get_database_health` 的 `runtimeMode` 为 `debug-test`，并且数据根目录和 `database\work.db` 与本次隔离目录是同一个文件身份。路径越界、实例不符或无法确认时退出码 2，不写截图，不写 JSON。

测试根之外的路径和正式目录下的新子目录各试了一次，退出码都是 2，两个目标都没有被创建。

虚构数据的首轮 42 项 PASS，冷启动后的重启轮 13 项 PASS。两份结果分别是 [m1-01-ui.json](M1-01-assets/evidence/m1-01-ui.json) 和 [m1-01-ui-restart.json](M1-01-assets/evidence/m1-01-ui-restart.json)。

### A3 查看与保存的状态契约

通过。`getWorkItem` 和 `updateWorkItem` 用 `parseStoredWorkItem` 接受 `pending`、`not_started`、`in_progress`、`completed`、`abandoned`。创建和待安排列表仍只接受 `pending`。本轮没有做状态流转、状态历史、子任务或每日看板。

### 补正测试

| 命令 | 结果 |
|---|---|
| `cargo test --offline --manifest-path crates\workmanager-core\Cargo.toml -- --skip subst_drive_to_c_volume_is_detected_by_handle_volume_identity` | 退出码 0。库测试 56 passed / 0 failed / 1 ignored / 1 filtered。`work_item_copies` 27 passed，含改标题、改派、清空后重试，以及 schema 5 未编辑批次升级后重试、升级前已改派或已清空的批次不臆造原项目 |
| `cargo test --offline --manifest-path src-tauri\Cargo.toml --lib commands::work_items` | 10 passed / 0 failed / 6 filtered，退出码 0 |
| `npm run check` | 退出码 0。svelte-check 0 error / 0 warning；Bridge 49 passed；标题交叉契约 PASS；Design Token 检查 23 files / 0 violations；Design Token 测试 49 passed |
| `npm run build` | 退出码 0。vite 170 modules，构建成功 |
| `node scripts/verify/inspect-m1-01-ui.mjs 9341 <隔离目录>`，结束进程后用同一目录冷启动再执行 `--restart` | 首轮 42 项 PASS，重启轮 13 项 PASS，退出码都是 0 |

`subst_drive_to_c_volume_is_detected_by_handle_volume_identity` 仍按既有环境问题跳过，不是 PASS。符号链接 sidecar 测试仍是 ignored / NOT_VERIFIED（os error 1314）。

`scripts/verify/inspect-t1-02-ui.mjs`、`inspect-t1-04-ui.mjs`、`inspect-t1-04-persistence.mjs`、`inspect-t1-04-fault.mjs` 和 `inspect-release-ui.mjs` 仍把 schema 期望写成 5。这次没有改这些脚本，也没有重跑它们。

独立审计未做。用户验收未做。PR #18 未合并。

## 2026-12-02 第二轮补正

复审基线是 `6fd10a716d610bf7a44bd656fd481e45bcc7b3a8`。代码提交是 `fd66472e8d9b0326c8e46a6cccb14c2a3d6166b4`。状态仍是待审计。上一节关于 schema 5 脚本的句子是当时的记录，本节取代它作为当前事实。

正式升级基线是 schema 4 → 6，已有 `upgrades_schema_four_database_and_preserves_work_items_with_null_work_link` 锁定，本轮没有重跑。schema 3 的升级和回滚夹具保持原版本，没有修改，也没有把历史 schema 3 结果写成这一轮的通过。

### 旧测试库：只改派、未清空、再升级

通过。`schema_five_reassigned_only_upgrade_conflicts_and_keeps_rows` 从 schema 5 只改派其中一个副本、不把归属清空，再升级到 schema 6。迁移分不清创建时项目和后来改派的项目，把新项目回填成 `source_project_id`。创建时的项目集合因此无法确认，原请求连续两次返回 `work-item-create-request-conflict`，副本、创建组和成员数量保持 2 / 1 / 2。

这批仍被支持的 schema 5 测试库有一个边界：如果后来的重试正好使用回填后的项目集合，它仍可能被当成创建时集合而命中。那不是升级失败，也不另造原项目。已经清空归属的旧行仍保持 NULL，沿用上一轮的混合用例，本轮没有改这条迁移。

生产 Rust、SQL 和前端产品代码本轮没有改。上一轮 Core 与 Bridge 回归继续有效，不把当时的整库结果说成包含本轮新用例。上一轮 `work_item_copies` 是 27 项；本轮只新增并实跑了上面这一项。

### A1 现用脚本的 schema 6

通过。`VerifyCommon.ps1` 的当前版本是 6，迁移名称是 `0001_initial_foundation` 到 `0006_creation_group_source_project`。便携验证、Release 诊断页、T1-02 和 T1-04 的现用启动与冷重启检查同步到这一版本和完整名称列表。`evidence-file` 仍只接受 JSON。

T1-04 待安排行数改为只统计 `article[data-work-item-id]`。查看/编辑对话框也带 `data-work-item-id`，第一轮编排把它算进了列表，两项目保存后界面行数是 3、数据库实际是 2，脚本退出码 1，故障重启和持久化冷重启没有跑到。收紧选择器后用新的隔离目录重跑，退出码 0。

| 命令 | 结果 |
|---|---|
| `cargo test --offline --manifest-path crates\workmanager-core\Cargo.toml --test work_item_copies schema_five_reassigned_only_upgrade_conflicts_and_keeps_rows` | 退出码 0。1 passed，27 filtered |
| `node scripts/verify/inspect-m1-01-ui.mjs --probe-screenshot <隔离目录> write`，随后对同一 PNG 再写一次，并 reject 已有文件、测试根之外、正式目录、嵌套路径和错误扩展名 | 合规写入退出码 0，文件 8 字节。再次写入和各拒绝目标退出码都是 2，已有 PNG 未被改写，不合规目标没有被创建 |
| `guard-t1-04-path.ps1 -Kind evidence-file` 对 PNG，以及对 `m1-01-ui.json`、`m1-01-ui-restart.json` | PNG 退出码 3，文件未创建。两份 JSON 计划检查退出码都是 0，守卫本身不写文件 |
| `npm run tauri -- build --no-bundle` | 退出码 0。Release 可执行文件 10,618,880 字节，SHA-256 `905edb769168c81f39086e8b30b7dd725bef6443771d4af9e2a7132213a01d17`。构建包含的 vite 生产构建成功 |
| `verify-release-portable.ps1 -KeepCaseDirectories` | 退出码 0。TOTAL=106，PASS=90，FAIL=0，WARN=0，INFO=16，OVERALL=PASS。首次启动、重启前、冷重启后和环境隔离用例的 `user_version` 都是 6，迁移版本 1～6，名称与上面六条一致 |
| `inspect-release-ui.mjs` 对本次 Release 进程 | 退出码 0。`T1_01_RELEASE_UI_IPC_CHECK=PASS`。诊断页显示当前 schema 6，IPC `schemaVersion` 为 6，已应用迁移含 `0006_creation_group_source_project` |
| `verify-t1-02-ui.ps1` | 退出码 0。`ipc.schemaVersion6`、`ipc.migrations1To6`、`diagnostics.migrationRows` 均为 PASS。主检查 73 项、最小窗口 12 项，关闭进程退出码 0 |
| `verify-t1-04-ui.ps1` 收紧选择器后的重跑 | 退出码 0。`T1_04_RELEASE_UI_E2E=PASS`。主检查后、故障重启后、持久化冷重启后的 `schemaVersion6` 和 `migrations1To6` 均为 PASS。冷重启后工作事项 16、创建组 6、成员 13 |

五个改过的 PowerShell 脚本经 Windows PowerShell 5.1 解析，0 个解析错误。PSScriptAnalyzer 未安装。相关 `.mjs` 的 `node --check` 退出码 0。

`subst_drive_to_c_volume_is_detected_by_handle_volume_identity` 仍按既有环境问题跳过，不是 PASS。符号链接 sidecar 测试仍是 ignored / NOT_VERIFIED（os error 1314）。

独立审计未做。用户验收未做。PR #18 未合并。合并等用户另行授权。

## 2026-12-02 截图拒绝探针补正

复审基线是 `7dd9a323f89433b2f936ba809b930035519b083d`。探针修正提交是 `3ff875622060ab81f4b85bf4a46be484cc4e90e3`。状态仍是待审计。本轮只改 `scripts/verify/inspect-m1-01-ui.mjs` 的 `--probe-screenshot reject` 判定。上一节 Release 构建、便携验证、Release UI，以及 T1-02、T1-04 业务回归继续沿用，本轮没有重跑。上一节探针表格是当时的记录；本节是这次复跑的当前事实。

`reject` 在写 PNG 之前结束。原生守卫拒绝时退出码 2，标准错误是守卫返回的实际原因，外层为 `路径守卫拒绝 screenshot-file：<原因> 已在写入前停止。` 守卫放行时退出码 1，标准错误是 `PROBE_UNEXPECTED_ACCEPT`，标准输出为空。

隔离目录是测试根下新建的 `m1-01-probe-reject-20261202`。正式目录中的探针目标在运行前不存在。

| 用例 | 退出码 | 实际输出 | 目标文件 |
|---|---|---|---|
| `write` 创建 `<隔离目录>\pending-list.png` | 0 | 标准输出 `PROBE_WRITE_OK` | 已创建，8 字节。SHA-256 `4c4b6a3be1314ab86138bef4314dde022e600960d8689a2c8f8631802d20dab6` |
| 对同一 PNG 再执行 `write` | 2 | `输出目录路径检查失败：路径组件已存在但不是目录：<隔离目录>\pending-list.png。已按 fail-closed 拒绝。` | 仍在。大小与 SHA-256 都未变 |
| `reject` 这个已有 PNG | 2 | 与上一行相同 | 未改写。大小与 SHA-256 都未变 |
| `reject` 测试根之外的 `<测试根之外>\shot.png` | 2 | `截图必须是隔离目录的直接子文件。已按 fail-closed 拒绝。` | 文件未创建，父目录也未创建 |
| `reject` `<正式目录>\m1-01-probe-should-not-exist.png` | 2 | `截图必须是隔离目录的直接子文件。已按 fail-closed 拒绝。` | 运行前不存在，运行后仍不存在 |
| `reject` `<隔离目录>\nested\shot.png` | 2 | `截图必须是隔离目录的直接子文件。已按 fail-closed 拒绝。` | 文件未创建，`nested` 目录也未创建 |
| `reject` `<隔离目录>\notes.txt` | 2 | `截图扩展名必须为 .png。已按 fail-closed 拒绝。` | 未创建 |
| `reject` 合法且尚不存在的 `<隔离目录>\probe-accept.png` | 1 | 标准错误 `PROBE_UNEXPECTED_ACCEPT` | 未创建 |

`node --check scripts/verify/inspect-m1-01-ui.mjs` 退出码 0。

独立审计未做。用户验收未做。PR #18 未合并。合并等用户另行授权。

## 2026-12-02 独立复审与用户验收

- 独立复审对象为 `e4f8d75875819ee73d9b65d3dac50cd8ffbdd5b3`。远端差异仅涉及截图拒绝探针及报告。复核了守卫正确拒绝与意外放行的两个退出分支，独立执行 JavaScript 语法检查，退出码 0。探针实测结果见 [PR #18 补正证据](https://github.com/shuaikun853-dev/work-kanban/pull/18#issuecomment-7337038127)。
- 用户于 2026-12-02 明确确认 M1-01 用户验收通过。验收记录关联上述版本。
- [PR #18](https://github.com/shuaikun853-dev/work-kanban/pull/18) 等待另行合并授权。下一项是 M1-02 生命周期状态与状态变化历史，恢复规则由 OPEN-012 追踪。
