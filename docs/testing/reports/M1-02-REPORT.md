# M1-02 工作事项状态流转与历史 — 开发与自测报告

**任务：** M1-02 生命周期状态与状态变化历史\
**分支：** `task/M1-02-work-item-lifecycle`\
**独立复核审计基线：** `16cfcd2535b8a7083631cd710c09c5a412d4e47e`（远端分支 HEAD，也是本轮开工时本地 worktree HEAD）\
**原实现提交：** `e6cdfd9ee0fca9225c5cc2d43d4a1383d02d877a`；**2026-12-02 证据/文档提交：** `8c5ca07e49398ec02f740742a33991d0fe741073`\
**开工核对：** 远端 `origin/task/M1-02-work-item-lifecycle` 与本地 worktree 均为审计基线，工作区干净；main 为 `f9c852aa`（schema 6）。确认审计基线之后没有新提交后，从三项复核问题继续。\
**本轮修复提交：** A1 `9849d0fd1a024a880bbc4e3b56bb02088d4093cc`、A2 `2f0941d362ff2c0bb314ec80488e37dbe0068197`、A3 `eb4b27b6f8fb06507d48735896bbd8b4b2157159`\
**数据库：** schema 6 → schema 7（`0007_work_item_status_history`；本轮在该未发布 migration 内增加持久写入顺序）\
**当前状态：** 独立复核三项已修复并完成开发自测；**待再次独立复核**；用户验收未做；[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 等待用户合并授权\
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

1. 第一轮（29 项 PASS）：进入「今日工作 → 待安排」→ 筛选「进行中」→ 打开事项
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
- 再次独立复核未做，用户验收未做，PR 未合并；合并等待用户另行授权。

## 7. 状态与下一步

- 当前开发状态：**独立复核三项已修复，开发自测通过，待再次独立复核。**
- 下一步：独立复核按审计基线之外的当前 HEAD 复核 A1～A3 与回归证据；通过后交用户验收；
  用户另行明确授权前，任何 AI Agent 不得合并 PR #19。
- M1-03 轻量子任务未开始；需用户另行授权，不在本次修复范围。
- 本任务不涉及 PR #8，不改变 P2-01 口径：服务端历史风险仍在，P2-01 未关闭，
  DEC-035 仍在未合并的 PR #12。
