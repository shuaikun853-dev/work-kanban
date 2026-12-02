# M1-02 工作事项状态流转与历史 — 开发与自测报告

**任务：** M1-02 生命周期状态与状态变化历史\
**分支：** `task/M1-02-work-item-lifecycle`\
**开工基线：** 远端分支 HEAD `40a43f5c`（记录 OPEN-012 已确认）\
**主线基线：** main `f9c852aa`（PR #18 合并提交）\
**数据库：** schema 6 → schema 7（新增 `0007_work_item_status_history`）\
**实现提交：** `e6cdfd9ee0fca9225c5cc2d43d4a1383d02d877a`\
**当前状态：** 开发自测通过，待独立审计；用户验收未做；[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 等待用户合并授权\
**更新日期：** 2026-12-02

---

## 1. 本任务实际实现

按 PRD 5.3、技术设计 4.1 和已确认的 OPEN-012，只做状态流转与历史，不实现轻量子任务、每日计划、当前工作或自动排序。

### 1.1 Rust Core 与数据库

- `0007_work_item_status_history.sql` 追加只增不改的 `work_item_history`：
  `id`、`work_item_id`、`event_type`（`completed` / `abandoned` / `restored`）、
  `old_status`、`new_status`、`occurred_at`，外键随工作事项级联删除，`STRICT` + CHECK。
- `WorkItemService::transition` 在同一个 `IMMEDIATE` 写事务内：读当前状态 → 校验动作 →
  更新 `lifecycle_status` 和 `updated_at` → 追加历史 → 事务内读回验证。任一步失败整体回滚。
- 合法动作：完成（待安排/未开始/进行中 → 已完成）、放弃（三类未结束状态 → 已放弃）、
  恢复（已放弃 → 待安排）。已完成、已放弃不能再完成或放弃；恢复历史保留原放弃记录。
- `participates_in_automatic_order` 固定 OPEN-012 的排序参与条件：只有 `not_started` 和
  `in_progress` 参与，待安排不参与；真正的自动排序仍属 M2。
- 编辑字段、暂时跳过和“没做/未执行”不改变状态、不追加状态历史。
- `list_work_items_by_status` 支持按合法状态查询；非法状态返回 `work-item-status-invalid`。

### 1.2 IPC / Bridge / 前端

- 新增命令：`transition_work_item`、`list_work_item_history`、`list_work_items_by_status`。
- Bridge 对 DTO 做严格运行时校验：状态历史恰好 6 个 camelCase 字段、事件类型白名单、
  历史必须属于所查询事项；按状态列表的每一项必须与查询状态一致。
- 「今日工作 → 待安排」增加状态筛选（待安排/未开始/进行中/已完成/已放弃），
  默认待安排；离开待安排的事项仍能在应用里找到并查看历史。待安排列表仍只接受 `pending`。
- 事项详情弹窗：只读显示当前状态和状态历史；完成、放弃、恢复必须是用户单独点击。
  保存字段仍只更新该记录，不改状态。
- A4 相关：批量创建首次创建仍写入待安排；副本流转后重试原请求仍返回原批次、原副本 ID
  和副本已保存状态。Bridge 不再要求批量响应全部为 `pending`，但拒绝 schema 外的状态。

### 1.3 验证工具与测试

- 新增 `scripts/verify/inspect-m1-02-ui.mjs`（真实 Debug 界面 + IPC + SQLite，三轮）和
  `scripts/verify/seed-m1-02-in-progress.py`（只在 D 盘隔离测试库插入进行中虚构事项；
  M2 之前界面没有把事项放进进行中的入口，因此这是测试夹具）。
- 新增 `work_item_lifecycle` Rust 集成测试；Bridge 测试补充按状态列表、历史、批量重试。
- 现用验证脚本的 schema 期望同步到 7（`VerifyCommon.ps1`、Release 诊断、T1-02/T1-04
  UI、数据库探针和 README），没有改变历史脚本完成过的结论。

## 2. 逐项验收结果

| 验收项 | 结果 | 证据 |
|---|---|---|
| A1 合法状态流转；完成和放弃由用户明确操作；编辑、跳过、未执行保持原状态 | **通过** | Rust `explicit_complete_and_abandon_record_old_and_new_status`、`edit_skip_and_not_done_keep_the_saved_status`；E2E `firstPath.beforeAbandon`、`firstPath.abandoned`、`edit.keepsStatusAndHistory`、`complete.explicit`、`reject.invalidAction`、`reject.repeatComplete` |
| A2 恢复回待安排、追加恢复历史并保留原记录；离开待安排仍能找到并查看历史 | **通过** | Rust `restore_returns_to_pending_and_keeps_the_abandon_record`；E2E `firstPath.foundAbandoned`、`firstPath.restored`、`firstPath.backInPending`、`restart.dialog`、`completed.findableWithHistory`、`final.completedFilterHistory`；待安排不参与自动排序由 `participates_in_automatic_order` 测试固定 |
| A3 状态更新和历史同事务；历史含旧/新状态、时间、事件类型；写历史失败回滚；重启可读回 | **通过** | Rust `failed_history_insert_keeps_the_old_status_after_restart`（SQLite trigger 注入历史写入失败，重启后仍是原状态、无历史；随后成功完成并重启读回）；E2E 三轮启动均通过 `restart.status`、`restart.history`、`final.status`、`final.history` |
| A4 多项目批量创建回归；副本流转后重试返回原批次和原副本 ID，保留已保存状态；核对 Bridge 的 pending 校验 | **通过** | Rust `batch_retry_returns_original_ids_after_a_copy_changes_status`；Bridge `批量创建重试在副本已流转后仍返回原批次和原 ID`、`按状态筛选列表…`、`待安排列表 DTO 非 pending 状态被拒绝`；E2E `batch.firstPending`、`batch.copyAbandoned`、`batch.retryKeepsIdsAndStatus`、`batch.abandonHistoryKept`、`final.batchRetry`（两次重启后重试 ID 不变） |
| schema 6 旧库升级保留原数据，不补写历史 | **通过** | Rust `schema_six_rows_upgrade_without_invented_history`；`creation_groups_migration`、`work_items_migration`、`projects`、`migration_rollback` 的 schema 7 升级/回滚断言 |

## 3. 第一条真实操作路径（用户指定）

隔离目录 `D:\WorkManager-test-data\m1-02-ui-20261202-183848`，Debug 实例，CDP 端口 9345。
`seed-m1-02-in-progress.py` 在应用初始化后写入一条进行中的虚构事项
“虚构进行中事项”（ID 前缀 `63f7a336`）。

1. 第一轮（首轮 21 项 PASS）：进入「今日工作 → 待安排」→ 筛选「进行中」→ 打开事项
   → 界面点击「放弃这项工作」→ 在「已放弃」筛选找到它 → 点击「恢复为待安排」
   → 回到「待安排」。截图 [in-progress-filter.png](M1-02-assets/screenshots/in-progress-filter.png)、
   [abandoned-filter.png](M1-02-assets/screenshots/abandoned-filter.png)、
   [restored-dialog.png](M1-02-assets/screenshots/restored-dialog.png)、
   [restored-pending.png](M1-02-assets/screenshots/restored-pending.png)。
2. 关闭进程，用同一目录重启（重启轮 27 项 PASS）：`get_work_item` 和界面读回状态
   「待安排」，历史 `abandoned,restored` 两条；随后界面保存标题，状态和历史不变；
   点击「确认完成」得到第三条历史；在「已完成」筛选仍能找到并查看三条历史；
   非法动作与非法筛选状态被 Core 拒绝；批量创建副本放弃后重试原请求返回原 ID。
   截图 [after-restart-dialog.png](M1-02-assets/screenshots/after-restart-dialog.png)、
   [edit-keeps-status.png](M1-02-assets/screenshots/edit-keeps-status.png)、
   [completed-filter.png](M1-02-assets/screenshots/completed-filter.png)。
3. 再次关闭并重启（再次重启轮 12 项 PASS）：完成状态、三条历史和批量重试结果都持久化。
   截图 [final-restart.png](M1-02-assets/screenshots/final-restart.png)。

证据 JSON：[m1-02-ui.json](M1-02-assets/evidence/m1-02-ui.json)、
[m1-02-ui-restart.json](M1-02-assets/evidence/m1-02-ui-restart.json)、
[m1-02-ui-final.json](M1-02-assets/evidence/m1-02-ui-final.json)。
三轮原始日志见 [logs/](M1-02-assets/logs/)。

调试应用构建命令：`npm run tauri -- build --debug --no-bundle`，产物
`target\debug\workmanager.exe`。启动环境变量：
`WORKMANAGER_TEST_PORTABLE_ROOT=<隔离目录>`、
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9345`。

## 4. 测试命令与结果

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo check --workspace --all-targets` | 退出码 0 |
| `cargo test --workspace` | 退出码 0。**202 passed / 0 failed / 2 ignored**。其中 `work_item_lifecycle` 8 passed、`work_item_copies` 28 passed；ignored 为用户符号链接 sidecar 与交叉契约执行器忽略项，不是 PASS |
| `npm run check` | 退出码 0。svelte-check 0 error / 0 warning；Bridge 契约测试 **51 passed**；标题交叉契约 1 passed；Design Token 检查 23 files / 0 violations；Design Token 测试 49 passed |
| `npm run build` | 退出码 0。vite 171 modules |
| `npm run tauri -- build --debug --no-bundle` | 退出码 0。Debug 可执行文件 |
| 三段 Debug 真实界面 E2E | 退出码 0。首轮 **21/21**、重启轮 **27/27**、再次重启 **12/12**，合计 **60 项 PASS** |

## 5. Skill 加载记录

| Skill | 加载方式 | 上游版本 |
|---|---|---|
| Ponytail（full） | 读取 `https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md` | 仓库 main `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`（2026-11-22） |
| Matt Pocock Implement | 读取 `https://github.com/mattpocock/skills/blob/main/skills/engineering/implement/SKILL.md` | 仓库 main `fe3b143d813e0d9f0b22531e4e4c5f239745d643`（2026-11-30），该提交包含 implement 流程 |

## 6. 未运行、未覆盖与风险

- **未重跑 Release 端到端**：没有重新构建 Release 便携包，也没有重跑
  `verify-release-portable.ps1`、`verify-release-faults.ps1`、`verify-t1-02-ui.ps1`、
  `verify-t1-04-ui.ps1`。现用脚本的 schema 期望已同步到 7，但本轮只在 Debug 上执行
  M1-02 专项与 Rust/Bridge 回归；Release 回归留给独立审计按需复跑。
- **进行中/未开始状态没有真实界面入口**：每日安排、当前工作和复盘属于 M2/M3；第一条路径
  用隔离测试夹具准备进行中事项，放弃/恢复/完成本身全部通过真实界面完成。
- **自动排序尚未实现**：本任务只固定“恢复后回到待安排、重新安排后才参与自动排序”的
  Core 判定；真正排序实现属于 M2，不把本任务写成已实现排序。
- **普通 SQLite 未加密**：按 DEC-028，拥有数据库文件访问权限的人可以读取内容。
- **历史表清理未实现**：三个月保留期清理属于 M5；当前只保证状态历史只追加。
- 独立审计未做。用户验收未做。PR 未合并；合并等待用户另行授权。
