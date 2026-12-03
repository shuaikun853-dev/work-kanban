# M1-02 工作事项状态流转与历史 — 开发与自测报告

**任务：** M1-02 生命周期状态与状态变化历史\
**分支：** `task/M1-02-work-item-lifecycle`\
**独立复核审计基线：** `16cfcd2535b8a7083631cd710c09c5a412d4e47e`（远端分支 HEAD，也是本轮开工时本地 worktree HEAD）\
**本轮重叠定向补正开工基线：** `151c34c2ed3ad21b8e1e02199f440ca67444f634`（远端分支 HEAD 与本地 worktree 一致，工作区干净；继承上一轮 A1～A3 修复）\
**原实现提交：** `e6cdfd9ee0fca9225c5cc2d43d4a1383d02d877a`；**2026-12-02 证据/文档提交：** `8c5ca07e49398ec02f740742a33991d0fe741073`\
**开工核对：** 远端 `origin/task/M1-02-work-item-lifecycle` 与本地 worktree 均为审计基线，工作区干净；main 为 `f9c852aa`（schema 6）。确认审计基线之后没有新提交后，从三项复核问题继续。2026-12-03 重叠定向补正开工时再次核对远端 HEAD 为 `151c34c2ed3ad21b8e1e02199f440ca67444f634`、本地工作区干净，从上一轮未解决的「重读历史」与状态操作重叠问题继续。\
**上一轮修复提交：** A1 `9849d0fd1a024a880bbc4e3b56bb02088d4093cc`、A2 `2f0941d362ff2c0bb314ec80488e37dbe0068197`、A3 `eb4b27b6f8fb06507d48735896bbd8b4b2157159`\
**本轮重叠定向修复提交：** `dad7cd13739a5cbd821537a06a25b859b503d24e`（修复与 Debug 验证脚本）；**本轮证据/文档提交：** 本文件所在提交\
**数据库：** schema 6 → schema 7（`0007_work_item_status_history`；上一轮在该未发布 migration 内增加持久写入顺序；本轮不改数据库）\
**当前状态** 独立复核及验收完成，[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 已合入 main `9d4835cb9bfba584fc99e7b0a019b33f86ee3eaa`。验收基线 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4`。\
**更新日期：** 2026-12-03

---

## 0. 独立复核三项修复结果

| 复核项 | 结果 | 复现与修复证据 |
|---|---|---|
| A1 历史按实际流转顺序展示 | **通过** | 新增 Rust 测试 `history_reads_back_in_persisted_write_order_when_time_and_uuid_order_conflict`：同一 `occurred_at`、先写入放弃（UUID 排序在后）、再写入恢复（UUID 排序在前）。修复前失败：`left: ["restored", "abandoned"]`；修复后首次读回和重启读回均为 `["abandoned", "restored"]`。`work_item_lifecycle` 9 passed。 |
| A2 状态已保存，界面立即反映结果 | **通过** | 在 Debug 隔离实例中通过 WebView2 IPC 传输层故障注入，只让动作后的 `list_work_item_history` 返回错误。界面立即显示「已放弃」、原「进行中」筛选移除该事项、旧完成/放弃按钮消失；历史区域显示「状态已保存…可点击重读历史」。关闭故障后点击「重读历史」，只重新查询历史，得到且只有一条放弃记录。证据见 `abandon-history-error.png` 与 `a2-before-fix.png`。 |
| A3 写入测试库前执行原生路径校验 | **通过** | `seed-m1-02-in-progress.py` 在 `sqlite3.connect` 前把原始绝对路径交给现有 `guard-t1-04-path.ps1 -Kind database`；守卫覆盖测试根、数据库父目录、数据库文件和已存在的 `-wal` / `-shm` / `-journal`。定向测试 `test-m1-02-seed-guard.py`：**11 PASS / 0 FAIL / 1 SKIP**。合规隔离库插入 1 条虚构事项；根外目标、父目录 Junction、`-wal` sidecar Junction、缺失数据库、相对路径均在写入前拒绝，拒绝前后无新增文件或记录。目录符号链接因本机 `WinError 1314` 无权限，标记「未验证」。 |

### 0.1 A1 复现与修复

修复前查询为 `ORDER BY occurred_at ASC, id ASC`。同一毫秒内先放弃、再恢复时，随机 UUID 可能把恢复排在放弃之前。本轮在 `0007_work_item_status_history.sql` 内增加内部列：

```sql
write_order INTEGER PRIMARY KEY
```

`write_order` 由 SQLite 在追加时赋值并持久化，查询改为 `ORDER BY write_order ASC`。`occurred_at` 仍原样返回给界面展示；历史 DTO 仍是原来的 6 个 camelCase 字段，未扩大 Bridge 契约。

复现命令与结果（修复前）：

```powershell
cargo test -p workmanager-core --test work_item_lifecycle history_reads_back_in_persisted_write_order_when_time_and_uuid_order_conflict -- --exact --nocapture
```

结果：FAILED，`left: ["restored", "abandoned"]`、`right: ["abandoned", "restored"]`，退出码 101。修复后同一测试与整个 `work_item_lifecycle` 套件通过；`schema_six_rows_upgrade_without_invented_history` 仍证明 schema 6 旧库升级保留旧事项且不补写历史；`failed_history_insert_keeps_the_old_status_after_restart` 仍证明历史写入失败会回滚状态并在重启后保持原状态。

### 0.2 A2 复现与修复

修复前 `submitStatus` 的顺序是：`transitionWorkItem` 成功 → `await listWorkItemHistory` → 才执行 `editingItem = updated` 和列表刷新。若历史读取失败，代码进入统一 catch，详情仍显示旧状态和旧按钮，尽管数据库状态已保存。

复现使用审计基线 `16cfcd2` 的 Debug 构建（独立临时 worktree），在真实界面点击「放弃这项工作」，只让动作后的历史 IPC 失败。结果：数据库已变成 `abandoned`，但界面仍显示「当前状态 进行中」和「确认完成 / 放弃这项工作」，历史为空；检查 `abandoned state with injected history failure` 超时。证据：[a2-before-fix.png](M1-02-assets/screenshots/a2-before-fix.png)、[m1-02-a2-before-fix.json](M1-02-assets/evidence/m1-02-a2-before-fix.json)。

修复后 `submitStatus`：

1. `transitionWorkItem` 成功并仍在当前对话框内时，立即用返回记录更新 `editingItem`，按钮随状态变化；
2. 同时启动当前筛选列表刷新，不等待历史查询；
3. 历史查询单独 try/catch；失败只设置历史区域错误，不把状态保存结果当成失败；
4. 历史错误区域提供「重读历史」，该动作只调用 `listWorkItemHistory`，不重读事项、不刷新列表、不改变已保存状态。

修复后证据：`a2.savedStatusShownBeforeHistory`、`a2.historyFailureExplainsSavedState`、`a2.removedFromCurrentFilter`、`a2.historyRetryShowsSingleAbandon` 全部 PASS；界面截图 [abandon-history-error.png](M1-02-assets/screenshots/abandon-history-error.png)。故障注入只存在于 Debug 验证脚本的 CDP Fetch 层，不修改产品代码、Rust 命令或数据库。

### 0.3 A3 复现与修复

修复前 `seed-m1-02-in-progress.py` 只用 `Path.is_symlink()`、`resolve()` 和字符串前缀判断；它不检查 sidecar，也没有在连接前复用原生守卫。定向测试在修复前复现：

- 数据库父目录是真实 Junction 时，脚本仍写入 1 条记录；
- `work.db-wal` 是真实 Junction 时，脚本仍写入 1 条记录；
- 根外目标和缺失数据库虽被 Python 判断拒绝，但拒绝原因不是原生守卫。

修复后脚本的路径顺序：

1. 相对路径直接拒绝；
2. 把 **原始绝对路径**（不先 `resolve`）传给 `assert_guarded_path("database", ...)`；
3. 原生守卫通过后，才用 `sqlite3.connect(f"{path.as_uri()}?mode=rw", uri=True, ...)` 打开既有数据库；
4. 守卫失败、数据库缺失、schema 不是 7、写入失败都返回退出码 2 的 JSON。

定向测试结果：合规隔离库 `exit=0 rows=1 title=路径守卫虚构进行中事项 status=in_progress`；根外目标、父目录 Junction、`-wal` sidecar Junction、缺失数据库、相对路径均在写入前拒绝；拒绝前后目标目录哈希与 `work_items` 行数不变（`rows=0`）。证据：[m1-02-seed-guard.json](M1-02-assets/evidence/m1-02-seed-guard.json)。

未验证：目录符号链接父路径。本机 `os.symlink` 返回 `[WinError 1314] 客户端没有所需的特权`，测试显式 SKIP，不伪造 PASS。Junction（重解析 tag `0xA0000003`）已真实构造并验证拒绝。

---

## 1. 本任务实际实现

按 PRD 5.3、技术设计 4.1 和已确认的 OPEN-012，只做状态流转与历史，不实现轻量子任务、每日计划、当前工作或自动排序。

### 1.1 Rust Core 与数据库

- `0007_work_item_status_history.sql` 追加只增不改的 `work_item_history`：
  `write_order`（内部持久写入顺序）、`id`、`work_item_id`、`event_type`
  （`completed` / `abandoned` / `restored`）、`old_status`、`new_status`、`occurred_at`，
  外键随工作事项级联删除，`STRICT` + CHECK。
- `WorkItemService::transition` 在同一个 `IMMEDIATE` 写事务内：读当前状态 → 校验动作 →
  更新 `lifecycle_status` 和 `updated_at` → 追加历史 → 事务内读回验证。任一步失败整体回滚。
- 合法动作：完成（待安排/未开始/进行中 → 已完成）、放弃（三类未结束状态 → 已放弃）、
  恢复（已放弃 → 待安排）。已完成、已放弃不能再完成或放弃；恢复历史保留原放弃记录。
- `participates_in_automatic_order` 固定 OPEN-012 的排序参与条件：只有 `not_started` 和
  `in_progress` 参与，待安排不参与；真正的自动排序仍属 M2。
- 编辑字段、暂时跳过和“没做/未执行”不改变状态、不追加状态历史。
- `list_work_items_by_status` 支持按合法状态查询；非法状态返回 `work-item-status-invalid`。
- 历史读回固定按 `write_order`；`occurred_at` 只用于展示。

### 1.2 IPC / Bridge / 前端

- 新增命令：`transition_work_item`、`list_work_item_history`、`list_work_items_by_status`。
- Bridge 对 DTO 做严格运行时校验：状态历史恰好 6 个 camelCase 字段、事件类型白名单、
  历史必须属于所查询事项；按状态列表的每一项必须与查询状态一致。
- 「今日工作 → 待安排」增加状态筛选（待安排/未开始/进行中/已完成/已放弃），
  默认待安排；离开待安排的事项仍能在应用里找到并查看历史。待安排列表仍只接受 `pending`。
- 事项详情弹窗：只读显示当前状态和状态历史；完成、放弃、恢复必须是用户单独点击。
  保存字段仍只更新该记录，不改状态。
- 本轮 A2：状态动作成功后立即更新详情与按钮并刷新列表；历史读取失败单独提示，
  提供只重读历史的「重读历史」按钮。
- A4 相关：批量创建首次创建仍写入待安排；副本流转后重试原请求仍返回原批次、原副本 ID
  和副本已保存状态。Bridge 不再要求批量响应全部为 `pending`，但拒绝 schema 外的状态。

### 1.3 验证工具与测试

- `scripts/verify/inspect-m1-02-ui.mjs`（真实 Debug 界面 + IPC + SQLite，三轮）新增
  CDP Fetch 故障注入和 A2 历史重读检查；`abandon-history-error.png` 增入截图允许列表。
- `scripts/verify/seed-m1-02-in-progress.py` 在连接 SQLite 前复用
  `guard-t1-04-path.ps1 -Kind database`，用 `mode=rw` 打开既有测试库。
- 新增 `scripts/verify/test-m1-02-seed-guard.py`，覆盖合规库、根外目标、父目录 Junction、
  `-wal` sidecar Junction、缺失数据库、相对路径和符号链接 SKIP。
- 新增 `work_item_lifecycle` 同毫秒历史顺序测试；Bridge 测试继续覆盖按状态列表、历史、
  批量重试。
- 现用验证脚本的 schema 期望保持 7（`VerifyCommon.ps1`、Release 诊断、T1-02/T1-04
  UI、数据库探针和 README），没有改变历史脚本完成过的结论。

## 2. 逐项验收结果

### 2.1 原任务 A1～A4 与 schema 升级回归

| 验收项 | 结果 | 证据 |
|---|---|---|
| A1 合法状态流转；完成和放弃由用户明确操作；编辑、跳过、未执行保持原状态 | **通过** | Rust `explicit_complete_and_abandon_record_old_and_new_status`、`edit_skip_and_not_done_keep_the_saved_status`；E2E `firstPath.beforeAbandon`、`firstPath.abandoned`、`edit.keepsStatusAndHistory`、`complete.explicit`、`reject.invalidAction`、`reject.repeatComplete` |
| A2 恢复回待安排、追加恢复历史并保留原记录；离开待安排仍能找到并查看历史 | **通过** | Rust `restore_returns_to_pending_and_keeps_the_abandon_record`；E2E `firstPath.foundAbandoned`、`firstPath.restored`、`restart.dialog`、`completed.findableWithHistory`、`final.completedFilterHistory`；待安排不参与自动排序由 `participates_in_automatic_order` 测试固定 |
| A3 状态更新和历史同事务；历史含旧/新状态、时间、事件类型；写历史失败回滚；重启可读回 | **通过** | Rust `failed_history_insert_keeps_the_old_status_after_restart`（SQLite trigger 注入历史写入失败，重启后仍是原状态、无历史；随后成功完成并重启读回）；E2E 三轮启动均通过 `restart.status`、`restart.history`、`final.status`、`final.history` |
| A4 多项目批量创建回归；副本流转后重试返回原批次和原副本 ID，保留已保存状态；核对 Bridge 的 pending 校验 | **通过** | Rust `batch_retry_returns_original_ids_after_a_copy_changes_status`；Bridge `批量创建重试在副本已流转后仍返回原批次和原 ID`、`按状态筛选列表…`、`待安排列表 DTO 非 pending 状态被拒绝`；E2E `batch.firstPending`、`batch.copyAbandoned`、`batch.retryKeepsIdsAndStatus`、`batch.abandonHistoryKept`、`final.batchRetry`（两次重启后重试 ID 不变） |
| schema 6 旧库升级保留原数据，不补写历史 | **通过** | Rust `schema_six_rows_upgrade_without_invented_history`；`creation_groups_migration`、`work_items_migration`、`projects`、`migration_rollback` 的 schema 7 升级/回滚断言；本轮新增 `write_order` 后重跑全部通过 |

### 2.2 独立复核三项（本轮）

| 复核项 | 结果 | 证据 |
|---|---|---|
| A1 历史按实际流转顺序展示 | **通过** | `history_reads_back_in_persisted_write_order_when_time_and_uuid_order_conflict`；修复前反向顺序，修复后首次与重启均正确；`work_item_lifecycle` 9 passed |
| A2 状态已保存，界面立即反映结果 | **通过** | E2E `a2.savedStatusShownBeforeHistory`、`a2.historyFailureExplainsSavedState`、`a2.removedFromCurrentFilter`、`a2.historyRetryShowsSingleAbandon`；旧基线复现 `m1-02-a2-before-fix.json`；新证据 [abandon-history-error.png](M1-02-assets/screenshots/abandon-history-error.png) |
| A3 写入测试库前执行原生路径校验 | **通过（1 项未验证）** | `test-m1-02-seed-guard.py` 11 PASS / 0 FAIL / 1 SKIP；[m1-02-seed-guard.json](M1-02-assets/evidence/m1-02-seed-guard.json) |

## 3. 第一条真实操作路径（用户指定）

隔离目录 `D:\WorkManager-test-data\m1-02-ui-20261203-121625`，Debug 实例，CDP 端口 9345。
`seed-m1-02-in-progress.py` 在应用初始化后写入一条进行中的虚构事项
“虚构进行中事项”（ID 前缀 `3877bec3`）。

1. 第一轮（上一轮 29 项 PASS；2026-12-03 重叠定向补正后同一脚本为 **39 项 PASS**，见第 8 节）：进入「今日工作 → 待安排」→ 筛选「进行中」→ 打开事项
   → 安装仅针对 `list_work_item_history` 的 IPC 故障 → 点击「放弃这项工作」
   → 详情立即显示「已放弃」，旧按钮消失，事项从「进行中」筛选移除，历史区域提示
   “状态已保存，历史可重读” → 关闭故障并点击「重读历史」，出现且只有一条放弃历史
   → 在「已放弃」筛选找到它 → 点击「恢复为待安排」→ 回到「待安排」。
   截图 [in-progress-filter.png](M1-02-assets/screenshots/in-progress-filter.png)、
   [abandon-history-error.png](M1-02-assets/screenshots/abandon-history-error.png)、
   [abandoned-dialog.png](M1-02-assets/screenshots/abandoned-dialog.png)、
   [abandoned-filter.png](M1-02-assets/screenshots/abandoned-filter.png)、
   [restored-dialog.png](M1-02-assets/screenshots/restored-dialog.png)、
   [restored-pending.png](M1-02-assets/screenshots/restored-pending.png)。
2. 关闭进程，用同一目录重启（重启轮 27 项 PASS）：`get_work_item` 和界面读回状态
   「待安排」，历史 `abandoned,restored` 两条；随后界面保存标题，状态和历史不变；
   点击「确认完成」得到第三条历史；在「已完成」筛选仍能找到并查看三条历史；
   非法动作与非法筛选状态被 Core 拒绝；批量创建副本放弃后重试原请求返回原 ID。
   截图 [after-restart-dialog.png](M1-02-assets/screenshots/after-restart-dialog.png)、
   [edit-keeps-status.png](M1-02-assets/screenshots/edit-keeps-status.png)、
   [completed-dialog.png](M1-02-assets/screenshots/completed-dialog.png)、
   [completed-filter.png](M1-02-assets/screenshots/completed-filter.png)。
3. 再次关闭并重启（再次重启轮 12 项 PASS）：完成状态、三条历史和批量重试结果都持久化。
   截图 [final-restart.png](M1-02-assets/screenshots/final-restart.png)。

**三轮证据 JSON（已提交，以此为准）：**

- 首轮 29 项：[m1-02-ui.json](M1-02-assets/evidence/m1-02-ui.json)
- 重启轮 27 项：[m1-02-ui-restart.json](M1-02-assets/evidence/m1-02-ui-restart.json)
- 再次重启轮 12 项：[m1-02-ui-final.json](M1-02-assets/evidence/m1-02-ui-final.json)

原始运行日志只保留在本地临时目录；`*.log` 被 `.gitignore` 排除，未提交，不作为交付证据。2026-12-02 的旧三轮证据提交为 `8c5ca07e49398ec02f740742a33991d0fe741073`；本轮 A1/A2 改变历史读回顺序和状态动作后的界面行为，已重新生成并覆盖当前 JSON，旧证据可在该提交中复核。修复前 A2 复现证据见 [m1-02-a2-before-fix.json](M1-02-assets/evidence/m1-02-a2-before-fix.json) 和 [a2-before-fix.png](M1-02-assets/screenshots/a2-before-fix.png)。

调试应用构建命令：`npm run tauri -- build --debug --no-bundle`，产物
`target\debug\workmanager.exe`。启动环境变量：
`WORKMANAGER_TEST_PORTABLE_ROOT=<隔离目录>`、
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9345`。

## 4. 测试命令与结果

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo check --workspace --all-targets` | 退出码 0 |
| `cargo test --workspace` | 退出码 0。**203 passed / 0 failed / 2 ignored**。ignored 为用户符号链接 sidecar 与交叉契约执行器忽略项，不是 PASS |
| `cargo test -p workmanager-core --test work_item_lifecycle --test work_items_migration --test migration_rollback --test creation_groups_migration --test projects --test work_item_copies` | 退出码 0。合计 **68 passed / 0 failed**：lifecycle 9、work_items_migration 5、migration_rollback 5、creation_groups_migration 6、projects 15、work_item_copies 28 |
| `npm run check` | 退出码 0。svelte-check 0 error / 0 warning；Bridge 契约测试 **51 passed**；标题交叉契约 1 passed；Design Token 检查 23 files / 0 violations；Design Token 测试 49 passed |
| `npm run build` | 退出码 0。vite 171 modules |
| `npm run tauri -- build --debug --no-bundle` | 退出码 0。Debug 可执行文件 |
| 三段 Debug 真实界面 E2E | 退出码 0。首轮 **29/29**、重启轮 **27/27**、再次重启 **12/12**，合计 **68 项 PASS** |
| `python -X utf8 scripts/verify/test-m1-02-seed-guard.py --evidence <隔离证据路径>` | 退出码 0。**11 PASS / 0 FAIL / 1 SKIP**（SKIP 为目录符号链接无权限，不是 PASS） |
| `git diff --check` | 退出码 0 |

## 5. Skill 加载记录

| Skill | 加载方式 | 上游版本 |
|---|---|---|
| Ponytail（full） | 读取 `https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`，按 full 级别执行 | 仓库 main `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`（2026-11-22） |
| Matt Pocock Implement | 读取 `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`，按实现流程执行 | 仓库 main `fe3b143d813e0d9f0b22531e4e4c5f239745d643`（2026-11-30） |

宿主没有可直接调用的 Ponytail / Matt Pocock Implement Skill，因此读取上游 Markdown 原文并遵循；未虚报 Skill 使用。本轮按「先复现、再修复、再复测」执行，没有把 TDD / Code Review 子 Skill 写成已加载。

## 6. 未运行、未覆盖与风险

- **未重跑 Release 端到端**：本轮只重新构建并执行 Debug 实例；没有重新构建 Release 便携包，
  也没有重跑 `verify-release-portable.ps1`、`verify-release-faults.ps1`、`verify-t1-02-ui.ps1`、
  `verify-t1-04-ui.ps1`。Release 回归留给再次独立复核按需复跑。
- **A3 符号链接未验证**：本机创建目录符号链接返回 `WinError 1314`，已显式 SKIP；Junction
  已真实构造并验证拒绝。不得把该 SKIP 写成 PASS。
- **进行中/未开始状态没有真实界面入口**：每日安排、当前工作和复盘属于 M2/M3；第一条路径
  用隔离测试夹具准备进行中事项，放弃/恢复/完成本身全部通过真实界面完成。
- **自动排序尚未实现**：本任务只固定“恢复后回到待安排、重新安排后才参与自动排序”的
  Core 判定；真正排序实现属于 M2，不把本任务写成已实现排序。
- **migration 0007 在本轮被调整**：该 migration 尚未合并或发布，`write_order` 直接写入
  原 0007。任何已按旧 0007 初始化的开发库需要重建；正式用户从 schema 6 升级不受影响，
  旧事项和历史保留逻辑由 `schema_six_rows_upgrade_without_invented_history` 覆盖。
- **A2 故障注入仅用于 Debug 验证**：通过 CDP Fetch 拦截 IPC custom protocol，只让
  `list_work_item_history` 返回错误；不修改产品代码、Rust 命令或数据库。
- **普通 SQLite 未加密**：按 DEC-028，拥有数据库文件访问权限的人可以读取内容。
- **TOCTOU 残余风险**：A3 守卫仍存在“检查后、SQLite 打开前”的并发路径替换窗口；
  按 DEC-029 / Issue #2 延期，不宣称消除。
- **历史表清理未实现**：三个月保留期清理属于 M5；当前只保证状态历史只追加。
- 当时的开发交接状态为待再次独立复核。最终复核、验收与合并结果见第 9 节。

## 7. 状态与下一步

- [PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 已合入主线，最终复核、验收与合并记录见第 9 节。
- 本任务不涉及 PR #8，不改变 P2-01 口径：服务端历史风险仍在，P2-01 未关闭，
  DEC-035 仍在未合并的 PR #12。

---

## 8. 2026-12-03 定向补正：「重读历史」与状态操作重叠

### 8.1 问题与根因

历史读取失败后详情显示「重读历史」。点击后 `reloadHistory()` 设置 `editHistoryLoading = true` 并等待 `list_work_item_history`；此时「恢复为待安排」按钮只按 `submitting || statusBusy` 判断禁用，仍可点击。`submitStatus` 入口也只检查 `statusBusy` / `editSubmitting`，于是同一时间可以发起真实状态变更。旧的历史读取响应晚到时，`reloadHistory` 仍把旧数组写回 `editHistory`，覆盖刚显示的「放弃 → 恢复」两条记录，详情只剩「放弃」。

### 8.2 最小修复

| 文件 | 改动 |
|---|---|
| `src/lib/features/work-items/EditWorkItemDialog.svelte` | 复用已有 `historyLoading`：历史读取期间禁用当前可见的完成、放弃、恢复按钮（三个按钮的 `disabled` 都加上 `historyLoading`） |
| `src/lib/features/work-items/PendingWorkItemsView.svelte` | `submitStatus(action)` 入口增加 `editHistoryLoading` 判断，拦截同一事件循环内 disabled 尚未刷新时发起的状态操作 |
| `scripts/verify/inspect-m1-02-ui.mjs` | 复用 A2 的 CDP Fetch 故障注入：动作前捕获真实历史响应；在 IPC 层暂停「重读历史」请求，检查期间按钮、调用数和数据库状态并截图；随后放行旧响应，验证历史顺序和恢复操作 |

未改 Rust、Bridge、DTO、数据库、migration 或依赖；schema 仍为 7。修复提交 `dad7cd13739a5cbd821537a06a25b859b503d24e`。

### 8.3 修复前复现（基线 Debug）

修复前用 `151c34c` 基线的 Debug 构建（`npm run tauri -- build --debug --no-bundle`，退出码 0）和同一验证脚本复现。隔离目录 `D:\WorkManager-test-data\m1-02-overlap-before-fix-20261203-151317`，CDP 端口 9347。脚本在动作前捕获 `abandoned` 一条真实历史；暂停「重读历史」请求后：

- `overlap.restoreDisabledDuringHistoryRead`：**失败**，`已放弃 / restoreDisabled=false / historyLoading=true`（等待期间恢复按钮仍可点）；
- 向恢复按钮直接派发 click 后 `overlap.guardedStatusEntryBlocksDuringHistoryRead`：**失败**，`transition_work_item 调用数=1 / 待安排 / db=pending`（入口未拦截）；
- 放行旧历史后 `overlap.historyAfterReturn`：**失败**，`待安排 / abandoned`（旧历史覆盖了新一轮历史，详情只剩「放弃」）；
- `overlap.restoreEnabledAfterHistoryRead` 等后续检查同样失败；本次运行 33 项检查，退出码 1。

证据：[m1-02-overlap-before-fix.json](M1-02-assets/evidence/m1-02-overlap-before-fix.json)。这是修复前基线构建上的预期失败，不是当前代码的失败。

### 8.4 修复后定向验收

修复后 Debug 构建（`dad7cd1`）在同一隔离流程下重跑第一轮：**39/39 PASS，退出码 0**。隔离目录 `D:\WorkManager-test-data\m1-02-overlap-before-fix-20261203-151438`，端口 9347。证据：[m1-02-ui.json](M1-02-assets/evidence/m1-02-ui.json)；截图：[history-reread-waiting.png](M1-02-assets/screenshots/history-reread-waiting.png)（等待期间「恢复为待安排」变灰禁用，历史区显示「正在读取状态历史…」）。

| 用户定向验收项 | 结果 | 检查证据 |
|---|---|---|
| 1. 重读等待期间「恢复为待安排」禁用，状态变更调用数为 0，事项仍为「已放弃」 | **通过** | `overlap.restoreDisabledDuringHistoryRead`：`已放弃 / restoreDisabled=true / historyLoading=true`；`overlap.statusChangeCallsZeroDuringHistoryRead`：`transition_work_item 调用数=0`；`overlap.itemStillAbandonedDuringHistoryRead`：`已放弃 / db=abandoned`。另用 DOM 派发 click 绕过 disabled 模拟同一事件循环竞态，`overlap.guardedStatusEntryBlocksDuringHistoryRead`：`调用数=0 / 已放弃 / db=abandoned` |
| 2. 历史返回后恢复按钮可用；点击一次后事项回到「待安排」，详情按顺序显示「放弃 → 恢复」，每条各一条 | **通过** | `overlap.historyAfterReturn`：`已放弃 / abandoned`；`overlap.restoreEnabledAfterHistoryRead`：`restoreDisabled=false`；随后点击「恢复为待安排」：`firstPath.restored`：`待安排 / abandoned,restored`（历史事件顺序与各一条由该检查同时固定） |
| 截图守卫 | **通过** | 截图名称在脚本允许列表内，写 PNG 前经 `guard-t1-04-path.ps1` 的 `screenshot-file` 守卫独占创建 |

修复后的完整检查还包括原有的 A2 保存后立即反映、事项从当前筛选移除、重读只返回一条放弃历史、在「已放弃」筛选找到事项、恢复后回到「待安排」等 29 项，全部 PASS。

### 8.5 命令与退出码

| 命令 | 结果 |
|---|---|
| `node --check scripts/verify/inspect-m1-02-ui.mjs` | 退出码 0 |
| `npm run tauri -- build --debug --no-bundle`（修复前基线，用于复现） | 退出码 0 |
| 修复前基线 Debug 首轮用例（`D:\_scratch\run-m1-02-overlap-red.ps1`） | 退出码 1；33 项检查记录预期失败（见 8.3） |
| `npm run check` | 退出码 0。svelte-check 0 error / 0 warning；Bridge 契约测试 51 passed；标题交叉契约 1 passed；Design Token 检查 23 files / 0 violations；Design Token 测试 49 passed |
| `npm run build` | 退出码 0。vite 171 modules |
| `npm run tauri -- build --debug --no-bundle`（修复后） | 退出码 0 |
| 修复后 Debug 首轮用例（同一脚本） | 退出码 0；**39/39 PASS** |
| `git diff --check` | 退出码 0 |

### 8.6 Skill 加载记录（本轮）

| Skill | 加载方式 | 上游版本 |
|---|---|---|
| Ponytail（full） | 读取 `https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`，按 full 级别执行 | 仓库 main `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`（2026-12-03 核对） |
| Matt Pocock Implement | 读取 `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`，按实现流程执行 | 仓库 main `fe3b143d813e0d9f0b22531e4e4c5f239745d643`（2026-12-03 核对） |

宿主没有可直接调用的 Ponytail / Matt Pocock Implement Skill，因此读取上游 Markdown 原文并遵循；未虚报 Skill 使用。本轮按「先复现、再修复、再复测」执行，未加载 TDD / Bug 诊断 / Code Review 子 Skill，也不把 E2E 写成独立审计。

### 8.7 未运行、未覆盖与风险

- **只重跑 Debug 第一轮**：重叠修复只涉及详情按钮与 `submitStatus` 入口，不改变 Core/数据库/重启持久化；本轮未重跑 `--restart` 与 `--final-restart` 两段。这两段最近一次证据在 `151c34c` 提交的 `m1-02-ui-restart.json`、`m1-02-ui-final.json`，本提交没有覆盖它们。
- **修复前证据来自基线构建**：复现使用 `151c34c` 代码构建的 Debug EXE，与修复后证据分开保存；不得把修复前失败当成当前 HEAD 的失败。
- **未重跑 Release 端到端**：未重新构建 Release 便携包，也未重跑 `verify-release-portable.ps1`、`verify-release-faults.ps1`、`verify-t1-02-ui.ps1`、`verify-t1-04-ui.ps1`；Release 回归留给独立复核按需复跑。
- **无前端组件测试框架**：仓库没有独立前端组件测试/视觉回归框架，本轮继续用仓库已有的 Debug 真实界面 + CDP 故障注入验证；没有新增测试依赖。`overlap.guardedEntryAttemptDispatched` 是向恢复按钮直接派发 click 的 DOM 层探针，不是用户路径，用于覆盖 disabled 尚未刷新的同一事件循环竞态。
- **故障注入仅存在于 Debug 验证脚本**：在 WebView2 IPC 传输层暂停/放行 `list_work_item_history`，并只计数 `transition_work_item`；不修改产品代码、Rust 命令、数据库或正式运行目录。
- 普通 SQLite 未加密（DEC-028）；TOCTOU 残余风险按 DEC-029 / Issue #2 保留；A3 目录符号链接仍为未验证 SKIP，不是 PASS。
- 当时的开发交接状态为待再次独立复核。最终复核、验收与合并结果见第 9 节。

### 8.8 状态与下一步

- 当前开发状态：**独立复核三项已修复；「重读历史」与状态操作重叠已定向补正并完成开发自测；待再次独立复核。**
- 下一步：独立复核按当前 HEAD 复核本轮改动、修复前后证据与回归范围；通过后交用户验收；用户另行明确授权前，任何 AI Agent 不得合并 PR #19。
- M1-03 轻量子任务未开始，需用户另行授权。
- 本任务不涉及 PR #8；P2-01 服务端历史风险仍在，P2-01 未关闭；DEC-035 仍在未合并的 PR #12。

## 9. 复核、验收与合并（2026-12-03）

- 独立复核通过，验收基线 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4`。
- Debug 实机辅助验收首轮 39 项、首次重启 27 项、再次重启 12 项，全部通过。核对了放弃、恢复、显式完成、历史读回和批量重试。SQLite 完整性检查通过。
- 用户在取得辅助验收结果后确认 M1 合并收口。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 以 `9d4835cb9bfba584fc99e7b0a019b33f86ee3eaa` 合入主线。
