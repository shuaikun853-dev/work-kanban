# WorkManager 开发状态

**更新日期** 2026-12-03（M1-03 独立审计 A1～A3 三项补正完成，开发自测通过，待再次独立复核；M1-02 仍待再次独立复核）\
**开发计划：** [DEVELOPMENT_PLAN.md V3.1](development/DEVELOPMENT_PLAN.md)\
**当前里程碑** M1 — 完整工作事项管理\
**总体状态** M1-01 独立复审与用户验收通过，[PR #18](https://github.com/shuaikun853-dev/work-kanban/pull/18) 已合入 main `f9c852aa`。M1-02 状态流转与历史的独立复核三项及「重读历史/状态操作重叠」定向补正已完成开发自测，[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 等待再次独立复核和用户验收。M1-03 轻量子任务已从 PR #19 的已复核提交 `4f5aa8a` 开独立分支完成实现与开发自测；2026-12-03 独立审计 A1～A3 三项补正已完成并自测通过，等待再次独立复核。PR #19 合并后再同步 main 并提交只含 M1-03 改动的独立 PR。合并均等待用户另行授权。

---

## 1. 当前 Git 基线

| 分支/PR | 当前事实 | 状态 |
|---|---|---|
| main | `f9c852aa9b740a5603ee2adb63f9e04e5405a488` | PR #18 合并提交。主线包含 M1-01 与 Migration 0001～0006 |
| T1-03 | 已合并的 HEAD `dde939e86c4139e159f447f7b64407e48ea0602e` | 审计状态：**用户豁免**。用户于 2026-12-01 确认，将 2026-11-27 的豁免延伸至该提交。用户验收基线仍是 `7e317585`。豁免不是审计通过 |
| T1-04 | PR #16 已合并为 main `5b2e19bf` | 第六轮独立审计通过（代码基线 `4bd69f1`）；用户 2026-11-30 验收通过。本任务不重做该审计，也不把合并写成新的审计结论 |
| 原集成分支 | `task/M0-04-t104-integration`，HEAD `d8a437cebfa82df93a6a9f64d07ea5b457b8a5a9` | 产品整合提交 `df7e8a4`。相对更新后的 main，差异只剩 T1-04 自身改动 |
| 开发理念/计划文档 | `docs/ai-development-principles` | PR #9 已合并进 main `9171fe35`。后续计划文字修订随具体任务分支提交 |
| M1-02 | `task/M1-02-work-item-lifecycle`，独立复核审计基线 `16cfcd2`；复核修复提交 `9849d0f`、`2f0941d`、`eb4b27b`；重叠定向补正开工基线 `151c34c`、修复提交 `dad7cd1` | 独立复核三项与重读历史重叠定向补正均已修复，开发自测通过，待再次独立复核；用户验收未做；PR 等待用户合并授权。基于 main `f9c852aa`，schema 6 → 7 |
| M1-03 | `task/M1-03-subtasks`，开工基线 `4f5aa8a`（PR #19 已复核提交），独立审计补正开工基线 `39ad529`，补正提交 `23077d8`，复核补强提交 `be78ac0` | 独立审计 A1～A3 三项补正完成，开发自测通过，待再次独立复核；用户验收未做；未创建 main PR。schema 7 → 8；[M1-03-REPORT.md](testing/reports/M1-03-REPORT.md) |
| PR #10 / #11 / #12 | `docs/m0-closeout-sync` / `docs/t1-04-acceptance-status-20261130` / `docs/p2-01-risk-acceptance` | 均 OPEN、CONFLICTING。用户要求保持 OPEN；本任务不关闭、不合并、不修改它们 |

### P2-01（2026-11-30 用户决定）

- 用户明确接受 P2-01 残留风险。P2-01 合并门禁已豁免。
- 不提交 GitHub Support 工单。不再为服务端历史清理安排开发工作。
- 服务端历史清理没有完成。旧提交 `2342828852abee43ab56610e7d1fa91a02310bfe` 仍可能被读取；截至 2026-11-20 的审计记录继续保留。
- 用户于 2026-12-01 授权合并 PR #8，条件是 HEAD 仍为 `dde939e86c4139e159f447f7b64407e48ea0602e`。合并时 HEAD 未变化，合并提交是 `1f91b68e4a28938bed6a56bf264fd6fa6c3a4adf`。审计状态记录为「用户豁免」。
- 同一决定写在未合并的 PR #12（DEC-035）。本文件只同步用户决定，不表示 DEC-035 已经进入 main。

## 2. 已完成并进入 main 的工作

| 任务 | 结论 |
|---|---|
| T1-01 SQLite 基础设施与便携路径 | 用户验收完成，PR #1 已合并；DEC-029 的 TOCTOU 残余风险仍未修复，转 Issue #2 |
| T1-02 项目创建、编辑、归档 | 第二轮独立审计通过，用户验收完成，PR #7 已合并 |
| M0-05 开发理念、V1 计划与 Skill 规则 | PR #9 已合并进 main `9171fe35` |

以上任务不重新开发。后续只在发现明确缺陷或新需求时定向修改。

## 3. 当前待收口任务

### T1-03：工作事项快速创建和待安排

- 已合并提交：`dde939e86c4139e159f447f7b64407e48ea0602e`。合并提交：`1f91b68e4a28938bed6a56bf264fd6fa6c3a4adf`。
- PR：[#8](https://github.com/shuaikun853-dev/work-kanban/pull/8)，已合并。
- 用户验收：**通过**（2026-11-27，验收基线 `7e317585ec273898907f31a158561bc8358f8500`，Release SHA-256 `f46c9b0cb3c9d094475cab6abd8276276126f2ea0d2e5b38b6d6a4fbf92b2b68`）。
- 独立审计：**用户豁免**。2026-11-27 的豁免由用户于 2026-12-01 延伸至 `dde939e`。这不是审计通过。
- 从 `7e317585` 到 `dde939e` 的产品差异只有 `database/mod.rs` 与 `migrations.rs`。合并前在 `dde939e` 重跑：`work_items` 16 passed，`work_items_migration` 4 passed，`migration_rollback` 5 passed，退出码 0。

### T1-04：多项目独立副本创建

- 分支：`task/T1-04-multi-project-copies`，HEAD `ed414cbdc8623a0b74f0eb32b018757708fe0f63`
- 独立审计：**第六轮独立代码审计通过**（用户确认；审计对象为固定代码基线 `4bd69f1e4c715410490496bc9fbe8e2a60623a0f`）。R6-01～R6-03 补正见 [T1-04-REPORT.md](testing/reports/T1-04-REPORT.md)。
- 用户验收：**通过**（用户 2026-11-30 明确确认接受；验收 EXE 由 `4bd69f1e` 构建，SHA-256 `a33927a83e35c797a5fa328c23ea100349e65ce3d329d78c730ca4803441c348`，10,458,112 字节）。记录见 [T1-04-USER-ACCEPTANCE.md](testing/reports/T1-04-USER-ACCEPTANCE.md) 与 [T1-04-UAT-ASSISTED-20261130.md](testing/reports/T1-04-UAT-ASSISTED-20261130.md)。
- **已知观察项：** 归档冲突场景下 UI Automation 截图中项目复选框外观为空，但文字摘要仍显示“已选择 2 个项目”、提交返回 `project-archived` 且整批未写入。该观察已向用户披露并由用户接受；**不得写成复选框视觉状态已通过复测**。
- 已实现：多项目独立副本、创建组/成员关系、整批 IMMEDIATE 事务、事务内读回验证、requestId 幂等重试、Migration 0004、路径安全守卫和 Bridge 契约校验。
- 历史编号：T1-04 文档中的 DEC-034 / PRD-AT-18 指“整批原子提交”，与 main 的 DEC-034（V1 范围）/ PRD-AT-17～29 编号冲突；整合后以 PRD-AT-30 记录，历史记录不改写。说明见 [DECISIONS.md](decisions/DECISIONS.md) 与 [PRD.md](requirements/PRD.md)。
- 该独立 PR 已由用户合并为 PR #16，合并提交 `5b2e19bfdaab1ad6540ff1ddc381698cd9b0678b`。合并不改变第六轮审计基线 `4bd69f1` 和 2026-11-30 验收记录。本任务不合并任何 PR。

### M0-04：T1-04 整合到包含最新 main 的 T1-03 基线（本分支）

- 分支：`task/M0-04-t104-integration`，独立 worktree `D:\_scratch\work-kanban-m0-t104-integration-20261201`
- 基线：T1-03 `dde939e86c4139e159f447f7b64407e48ea0602e`（已包含 main `ab57bcf`）→ `git merge --no-ff` T1-04 `ed414cbdc8623a0b74f0eb32b018757708fe0f63`。未使用 rebase / cherry-pick / reset / clean / force push；两边提交历史完整保留。
- 合并结果：产品与测试代码无冲突。`migrations.rs` 自动合并同时保留 PR #13 的 `IMMEDIATE` 事务内重读 `user_version` / `SchemaVersionTooNew` / `race_gate` 与 T1-04 的 `LATEST_SCHEMA_VERSION = 4` / Migration 0004。6 个文档冲突手工解决，以 main V3.1 文本为底，未用旧分支整份覆盖。
- 验证结果：见 [M0-04-REPORT.md](testing/reports/M0-04-REPORT.md)。2026-12-01 的路径专项在四项清理断言写入之后重跑，日志时间 15:55:24 晚于脚本 15:39:29，结果 58/0/1。同次还记录了 T1-04 UI、Release 故障路径和 T1-02 UI 回归。未创建 PR，未合并 PR #8。
- 后续：PR #8 已进入 main。T1-04 独立 PR 已由用户合并为 PR #16（`5b2e19bf`）。用户于 2026-12-01 授权从该 main 开始 M1-01。M0-06 与 M0-06-SUP-01 仍按原审计状态保留。

### M0-06：T1-01 数据库初始化与异常保护只读核验

- 只读核验已于 2026-11-30 执行，基线 main `9171fe35`，未修改产品代码。结论：T1-01 已有实现（临时库初始化、`IMMEDIATE` migration、失败回滚、fail-closed、0 字节库保护、孤儿 WAL/Journal 保护、完整性/外键检查、跨进程初始化锁）与历史审计/测试证据相符；发现两个补充任务候选：A（Sidecar 路径检查未真正 fail-closed）、B（已有数据库 Migration 跨进程竞争）。
- 核验报告 `docs/testing/reports/M0-06-T1-01-DATABASE-READONLY-VERIFICATION-2026-11-30.md` 位于 PR #11 分支，未进入 main 或本分支；本文件只同步结论，不复制该文件。
- 候选 A/B 即 M0-06-SUP-01。M0-06 本身不在本任务中关闭。

### M0-06-SUP-01：T1-01 数据库 Sidecar 异常保护与 Migration 并发安全补正

- 代码已随 PR #13 由用户合并进 main `ab57bcf7d619e14f6404aeb6a27815335a85fee0`（2026-12-01T04:02:32Z），实现提交 `a8ae975`、复核提交 `9df44d1`，分支 HEAD `fcbb480`，并保留在本整合分支中。
- 实现内容：正式数据库文件在打开 SQLite 前拒绝带 `FILE_ATTRIBUTE_REPARSE_POINT` 的非符号链接文件（`database-file-system-failed`）；Sidecar 使用 `symlink_metadata`，只有 `NotFound` 表示不存在，其余 I/O/权限错误、空文件删除失败均 fail-closed；每条 migration 在 `IMMEDIATE` 事务内重读 `user_version`，其他连接已提交的版本不再执行。目录 Junction 已实测；符号链接测试为 ignored / NOT_VERIFIED（本机 os error 1314），不是 PASS。
- **审计状态：待审计 / 待核实。** [M0-06-SUP-01-REPORT.md](testing/reports/M0-06-SUP-01-REPORT.md) 写明“第四轮补正后待审计、独立审计未进行”；PR #13 正文写明“独立审计尚未进行”，该 PR 无 review、无评论；PR #10 / PR #11 文档中也没有 M0-06-SUP-01 的审计 PASS 记录。**用户合并 PR #13 不等于独立审计通过**，本文件不把合并写成审计结论。
- 已知环境项：PR #13 记录 `cargo test --workspace` 在本机唯一失败为 `subst_drive_to_c_volume_is_detected_by_handle_volume_identity`（SUBST Q: 卷身份与 C: 不同），属环境问题；跳过该项的运行不能写成完整命令通过。

### M1-02：工作事项状态流转与历史

- 分支：`task/M1-02-work-item-lifecycle`。独立复核审计基线是远端 HEAD `16cfcd2535b8a7083631cd710c09c5a412d4e47e`；main `f9c852aa`、schema 6。复核修复提交 A1 `9849d0f`、A2 `2f0941d`、A3 `eb4b27b`。2026-12-03 重叠定向补正开工基线 `151c34c2ed3ad21b8e1e02199f440ca67444f634`（远端 HEAD 与本地 worktree 一致、工作区干净），修复提交 `dad7cd13739a5cbd821537a06a25b859b503d24e`。PR：[#19](https://github.com/shuaikun853-dev/work-kanban/pull/19)，等待再次独立复核、用户验收和用户合并授权。
- 已实现：migration `0007_work_item_status_history`；完成/放弃/恢复与历史同一事务；历史按数据库持久化的 `write_order` 读回，`occurred_at` 只用于展示；恢复按 OPEN-012 回到待安排并保留原放弃记录；编辑、跳过和未执行保持原状态；按状态查询使离开待安排的记录仍能在应用里找到并查看历史；批量创建副本流转后重试仍返回原批次和原 ID。
- 独立复核三项（2026-12-03）：A1 同毫秒先放弃再恢复不再因 UUID 排序颠倒；A2 状态保存后立即更新详情与按钮并刷新列表，历史读取失败单独提示且可只重读历史；A3 seed 夹具在连接 SQLite 前复用现有 `database` 原生守卫，拒绝根外目标、Junction、sidecar 重解析点和缺失数据库，并用 `mode=rw` 打开既有库。
- 重读历史重叠定向补正（2026-12-03）：历史读取期间禁用详情里当前可见的完成、放弃、恢复按钮；`submitStatus` 入口同时检查 `editHistoryLoading`，拦截同一事件循环内的状态操作，避免晚到的旧历史覆盖刚显示的恢复记录。只改前端两个组件和 Debug 验证脚本，不涉及 Rust、Bridge、DTO、数据库或 migration。
- 验证：`cargo test --workspace` 203 passed / 0 failed / 2 ignored；生命周期/迁移/批量专项 68 passed；`npm run check`、`npm run build`、Debug 构建退出码 0；Debug 真实界面三轮 E2E 共 68 项 PASS；A3 定向测试 11 PASS / 0 FAIL / 1 SKIP（目录符号链接无权限，未验证）。重叠定向补正另用同一 Debug 故障注入脚本：修复前基线 33 项检查出现预期失败（`restoreDisabled=false`、状态调用数 1、旧历史返回后显示「待安排 / abandoned」），修复后首轮 **39/39 PASS**。详见 [M1-02-REPORT.md](testing/reports/M1-02-REPORT.md)、[m1-02-ui.json](testing/reports/M1-02-assets/evidence/m1-02-ui.json)、[m1-02-overlap-before-fix.json](testing/reports/M1-02-assets/evidence/m1-02-overlap-before-fix.json) 和 [m1-02-seed-guard.json](testing/reports/M1-02-assets/evidence/m1-02-seed-guard.json)。
- 状态：**独立复核三项与重读历史重叠定向补正均已修复，开发自测通过，待再次独立复核；用户验收未做。** 未重跑 Release 便携验证和 T1-02/T1-04 Release UI 端到端；重叠定向补正本轮只重跑 Debug 首轮，未重跑重启轮/再次重启轮。现用脚本 schema 期望为 8（由 M1-03 同步）。`0007` 尚未合并或发布，上一轮直接调整其表结构，旧 0007 开发库需重建。PR 等待用户合并授权，未合并。

### M1-03：轻量子任务

- 分支：`task/M1-03-subtasks`，从 PR #19 的已复核提交 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4` 创建；实现/实测提交 `37f7538`。2026-12-03 独立审计补正开工基线 `39ad5291b8b19e94d880e5d6ffa1e562c927dc40`（远端 HEAD 与本地一致、工作区干净），补正提交 `23077d8d5e873e1e753b2df3401d1298c0a9ac37`，代码复核补强提交 `be78ac0e71c78827474e4b0b10abaa0d0464f854`。PR #19 仍为 OPEN，本任务尚未创建指向 main 的 PR，分支历史包含 M1-02 提交。
- 已实现：migration `0008_subtasks`（schema 7 → 8）；Core 列表/新增/勾选/删除与稳定错误码；typed IPC 与 Bridge 严格 4 字段 DTO 校验；详情子任务清单、完成情况、新增和删除。全部勾选不改变父事项状态、更新时间或状态历史；多项目副本按 `work_item_id` 独立。
- 独立审计 A1～A3 补正（2026-12-03）：A1 勾选、取消勾选和删除的父事项 ID 与子任务 ID 从界面经 Bridge、IPC 传到 Rust，Repository 在同一写事务的 `UPDATE` / `DELETE` 中按两个 ID 同时匹配，沿用 `subtask-not-found`，Bridge 返回归属校验保留；A2 `inspect-m1-03-ui.mjs` 不再创建输出目录，先要求目录已存在并通过 `guard-t1-04-path.ps1` 的 `test-root` / `uat-root` 原生守卫，再进入 CDP/IPC/写入；A3 `SubtaskList.svelte` 在 `KeyboardEvent.isComposing` 期间不拦截回车，选词结束后的普通回车才添加。
- 已读回写入失败保护：子任务读取失败时禁止新增并提供「重读子任务」，不把空数组当成“没有子任务”；子任务操作期间保存、状态动作和关闭统一等待完成。
- 验证：`cargo test --workspace` **212 passed / 0 failed / 2 ignored**；补正专项 `subtasks` 5 passed、`subtasks_migration` 2 passed、IPC lib 20 passed；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0；Debug 真实界面首轮 **72/72**、重启轮 **23/23** PASS。错父 ID 勾选/删除返回 `subtask-not-found` 且两份副本读回不变；组字回车零后端新增，普通回车只新增一条已确认中文标题。A2 用缺失目录、测试根外路径和测试根外既有目录验证退出码 2 且目标未被创建。详见 [M1-03-REPORT.md](testing/reports/M1-03-REPORT.md)、[m1-03-ui.json](testing/reports/M1-03-assets/correction-20261203/evidence/m1-03-ui.json) 和 [m1-03-ui-restart.json](testing/reports/M1-03-assets/correction-20261203/evidence/m1-03-ui-restart.json)。
- 状态：**独立审计 A1～A3 三项补正完成，开发自测通过，待再次独立复核；用户验收未做；未创建 main PR。** 未重跑 Release 便携验证和 T1-02/T1-04 Release UI 端到端；A3 使用合成 `isComposing` 事件，未用真实物理中文输入法做自动化。PR #19 合并后需同步最新 main、复测受影响路径，再提交只含 M1-03 改动的独立 PR。合并另行授权。

---

## 4. M0～M6 新计划状态

| 批次/任务 | 内容 | 当前状态 |
|---|---|---|
| M0-01 | T1-03 独立审计 | **用户豁免**（延伸至 `dde939e`）。用户验收 2026-11-27 通过。PR #8 已合并为 `1f91b68` |
| M0-02 | T1-04 第六轮补正后的独立审计 | **第六轮独立审计通过**（基线 `4bd69f1e`）；用户验收 2026-11-30 通过；复选框视觉观察项已披露并接受，不写成视觉复测通过 |
| M0-03 | P2-01 残留风险 | 用户于 2026-11-30 接受残留风险，合并门禁已豁免。不提交 GitHub Support 工单。服务端历史清理没有完成。DEC-035 记录在未合并的 PR #12，尚未进入 main |
| M0-04 | T1-03/T1-04 按顺序处理 PR 和合并 | PR #8 已合并为 `1f91b68`。T1-04 已由用户合并为 PR #16（`5b2e19bf`）。本任务不重做该合并 |
| M0-05 | PR #9 与 PR #14 的规则入库 | PR #9 合并于 `9171fe35`，PR #14 合并于 `7942461` |
| M0-06 | 核验 T1-01 已有数据库初始化和异常保护 | 已形成只读核验结论，见 [PR #15](https://github.com/shuaikun853-dev/work-kanban/pull/15) |
| M0-06-SUP-01 | T1-01 Sidecar fail-closed 与 Migration 写锁内版本重读 | 代码已随用户合并的 PR #13 进入 main `ab57bcf`。**独立审计无记录在案的 PASS 证据，保留待审计 / 待核实**；合并不等于审计通过。不替代 M0-06 只读核验 |
| M1-01 | 工作事项查看与编辑 | **已验收、已合并。** 复审与验收基线 `e4f8d758`。[PR #18](https://github.com/shuaikun853-dev/work-kanban/pull/18) 合入 `f9c852aa` |
| M1-02 | 生命周期状态与状态变化历史 | **独立复核三项与重读历史重叠定向补正均已修复，开发自测通过，待再次独立复核。** 复核修复提交 `9849d0f`、`2f0941d`、`eb4b27b`；重叠定向补正修复提交 `dad7cd1`；schema 6 → 7；恢复规则按已确认的 OPEN-012；[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19)；[M1-02-REPORT.md](testing/reports/M1-02-REPORT.md) |
| M1-03 | 轻量子任务 | **独立审计 A1～A3 三项补正完成，开发自测通过，待再次独立复核。** 分支 `task/M1-03-subtasks`，开工基线 `4f5aa8a`，补正基线 `39ad529`，补正提交 `23077d8`、复核补强 `be78ac0`；schema 7 → 8；Debug 首轮 72/72、重启轮 23/23；[M1-03-REPORT.md](testing/reports/M1-03-REPORT.md) |
| M2 | 每日工作管理 | 未开始 |
| M3 | 每日复盘与提醒 | 未开始 |
| M4 | 历史查询与报表 | 未开始 |
| M5 | 附件、清理与备份 | 未开始 |
| M6 | 发布与最终验收 | 未开始 |

## 5. 尚未关闭的风险与决策

### 已知技术风险

1. **DEC-029 TOCTOU：** 路径校验与后续按路径写入之间的竞争窗口尚未消除，按用户决定延期至 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)。不得声称绝对不会写入 C 盘。
2. **普通 SQLite 未加密：** 按 DEC-028 使用普通 SQLite；拥有相应文件权限的人可以读取数据库内容。
3. **P2-01 残留风险：** 服务端历史没有清理，用户已于 2026-11-30 接受。它不再阻断 PR #8。
4. **合并授权**后续任务按各自的提交记录单独取得用户合并授权。
5. **T1-04 复选框视觉观察项**归档冲突时自动化截图中复选框外观为空，用户已知悉并接受，视觉状态沿用原验收记录。
6. **M0-06-SUP-01 审计状态**代码已在 main，独立审计待核实。是否补做审计由用户决定。
7. **M1-02 Release 回归未重跑：** 现用验证脚本的 schema 期望已由 M1-03 同步到 8，但 M1-02 最近两轮只在 Debug 构建上执行专项、故障注入 E2E 与 Rust/Bridge 回归；重叠定向补正本轮只重跑 Debug 首轮，未重跑重启轮/再次重启轮；Release 便携验证和 T1-02/T1-04 Release UI 端到端尚未在最新提交上复跑。
8. **M1-02 A3 符号链接未验证：** 本机创建目录符号链接返回 `WinError 1314`，测试显式 SKIP；Junction（重解析 tag `0xA0000003`）已真实构造并验证拒绝。SKIP 不得写成 PASS。
9. **M1-02 migration 0007 结构调整：** 该 migration 尚未合并或发布，本轮直接增加内部 `write_order` 列；已按旧 0007 初始化的开发库需要重建，正式用户从 schema 6 升级不受影响。
10. **M1-03 分支依赖未合并的 PR #19：** `task/M1-03-subtasks` 从 `4f5aa8a` 创建，历史包含 M1-02 提交；PR #19 合并前不创建指向 main 的 PR，也不得用本分支绕过 PR #19。
11. **M1-03 只完成 Debug 回归：** Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端未在 schema 8 上重跑；不能把 Debug 结果写成 Release 已通过。
12. **M1-03 子任务读取失败路径未做 UI 故障注入：** 代码已禁止在读取失败时新增并提供「重读子任务」，但本轮没有在 CDP 层注入 `list_subtasks` 失败；该路径只有代码审查与类型检查证据。
13. **M1-03 migration 0008 尚未合并或发布：** 正式用户从 schema 7 升级保留既有事项、状态历史和批量副本；已执行本轮 0008 的数据库按同一表结构保留，不要求重建。
14. **M1-03 A3 组字验证使用合成事件：** `KeyboardEvent.isComposing` 分支已由真实 WebView2 合成事件验证，但未调用真实物理中文输入法的候选窗口；不能写成真实输入法人工验收已通过。

### 待用户确认事项

以下 5 类事项保持 OPEN，AI 不得自行决定；它们只阻塞依赖它们的任务，不阻塞其他已明确功能。

| 用户确认分组 | 待确认事项 | 对应编号 | 影响 |
|---|---|---|---|
| 1 | 备份方式、频率和轮转数量 | OPEN-001 | M5-03 |
| 2 | 备份恢复确认流程及过期数据处理 | OPEN-002、OPEN-003 | M5-03 |
| 3 | 上班时间默认值 | OPEN-004 | M3-04 |
| 4 | 中国大陆节假日、调休日历数据来源和更新机制 | OPEN-006 | M3-01/M3-03 |
| 5 | 三个月保留期限按自然月还是固定天数 | OPEN-007 | M5-02 |

内部状态：OPEN-005（重复/周期任务）已由用户 2026-11-25 明确为第一版排除，不在 V1 开发；OPEN-008（次级页面 UI 细节）沿用已确认 UI 设计系统，不属于阻塞性待确认项。

未确认事项不得由 AI 自行决定，也不得阻塞与其无关的已明确功能。

## 6. 下一步执行顺序

1. M1-02 独立复核三项与重读历史重叠定向补正均已修复，等待再次独立复核；复核通过后交给用户验收。合并 PR 仍须用户另行明确授权，任何开发者或 AI Agent 不得自行合并。
2. M1-03 独立审计 A1～A3 三项补正已完成，等待再次独立复核。审计对象是 `task/M1-03-subtasks` 的补正提交 `23077d8` 与复核补强提交 `be78ac0`（补正基线 `39ad529`）；审计通过不等于用户验收或允许合并。
3. M0-06-SUP-01 是否补做独立审计由用户决定；在补做并记录 PASS 之前保持待审计 / 待核实。
4. PR #19 合并后，把 M1-03 同步到最新 main，复测受影响路径，再创建只包含 M1-03 改动的独立 PR；不得用当前分支绕过 #19。
5. M1-02 与 M1-03 的验收、合并状态都核实后，再登记 M1 完成。M2 留给下一轮，需用户另行授权。

---

## 7. 进度口径

- 代码写完 ≠ 测试通过。
- 测试通过 ≠ 独立审计通过。
- 独立审计通过 ≠ 用户验收通过。
- **用户合并 PR ≠ 独立审计通过。** PR #13 的合并不构成 M0-06-SUP-01 的审计结论。
- **独立审计豁免 ≠ 独立审计通过。** T1-03 的审计门禁由用户豁免，不是审计通过。
- **独立审计通过 ≠ 允许合并。** T1-04 审计与验收均通过，仍须用户明确授权后才能进入 main。
- PR Open ≠ 已合并；分支上已有代码 ≠ main 已包含。
- 未取得用户决定的方案只能标记为建议或待确认。
- 所有状态变化必须同步更新 DEVELOPMENT_PLAN.md 和 STATUS.md，并保留历史证据。

**当前真实结论：** M1-01 已验收并合并；M1-02 开发自测通过、待再次独立复核，PR #19 未合并；M1-03 独立审计三项补正完成、开发自测通过、待再次独立复核，尚无 main PR。M1～M6 未完成。用户验收、独立审计和合并授权分别记录，任何一项都不能由开发自测替代。
