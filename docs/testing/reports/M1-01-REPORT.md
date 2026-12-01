# M1-01 工作事项查看与编辑 — 开发自测报告

**任务：** M1-01 工作事项查看与编辑
**报告时间：** 2026-12-01（Asia/Shanghai）
**当前状态：** 待审计。开发自测已完成。独立审计未进行，用户验收未进行，PR 未合并。
**分支：** `task/M1-01-work-item-view-edit`
**实现提交：** `6db99643f89c303319b508b64fa5a27faac5b4f0`
**基线：** `5b2e19bfdaab1ad6540ff1ddc381698cd9b0678b`（PR #16 合并提交，含 Migration 0001～0004）
**环境：** Windows 10.0.19045，rustc 1.100.0，Windows PowerShell 5.1，Node 随仓库 `npm run check` / `npm run build`
**运行入口：** 在本分支执行 `npm run tauri dev`。Debug 构建必须设置 `WORKMANAGER_TEST_PORTABLE_ROOT` 为 D 盘隔离目录；未设置时拒绝启动。正式数据目录 `D:\WorkManager` 未使用。

本报告只记录本轮开发自测。它不构成独立审计，也不构成用户验收。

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
