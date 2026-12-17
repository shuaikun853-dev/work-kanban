# WorkManager 开发状态

**更新日期：** 2026-12-17（M6 最终收口与正式发布）

**当前最终状态（以此为准）：**

- **A13 已修复并自动化验证。** 在便携路径解析、完整目录校验/创建成功后，且在 Tauri/WebView2 首次初始化之前，应用把当前进程的 `TEMP`/`TMP` 指向 EXE 同级 `data\temp`，子进程继承；不修改用户级或系统级环境变量；目录不可写时在设置前 fail-closed。修复提交 `9a2e5db`；真实 Release 中 WorkManager 进程与 6/6 个 WebView2 子进程均实测为便携 `data/temp`（移动前与 A→B 移动后各 23/23 项），诱饵目录 0 写入，便携 temp 观察到瞬态文件；ACL 拒绝 temp 写入的异常路径 18/18 项，原生错误对话框、退出码 1、0 子进程、数据库不变、ACL 恢复。
- **合并前最终候选验证通过。** `cargo test --workspace` 364 passed / 0 failed / 2 ignored（含新增 A13 回归）；`npm run check`、`npm run build`、`cargo fmt --check`、`cargo check`、`git diff --check` 退出码 0。候选 EXE `891F38C3…`（13,914,112 字节）/ ZIP `B97A5C3F…`（4,928,635 字节）在解压副本上通过便携验证 107（91 PASS / 0 FAIL / 1 WARN / 15 INFO）、故障路径 73（64 PASS / 0 FAIL / 9 INFO）、整目录移动 40/40、重启持久化及 schema 15/完整性/外键检查。ZIP 仅含 EXE、使用说明、第三方许可证说明三文件，无 `data` 或测试数据。
- **用户专项决定 DEC-043（2026-12-17）：** 用户明确豁免 A13 修复后的重复独立审计，以及剩余需本人参与的人工验收（A42 人工睡眠/唤醒/长睡眠/横幅与托盘观察/多次唤醒、DPI、Toast 视觉、托盘点击、原生对话框、开机启动、窗口拖动、断电、磁盘卸载、逐条用户清单等），以自动化回归、时间推进/事件模拟与既有证据替代。**这些是用户豁免，不写成测试/审计通过。** 管理员级 ProcMon 重采因需要人工 UAC 未执行，按同一决定豁免并披露；使用当前权限下 PEB 进程环境、临时文件、目录和异常路径的自动化证据。
- **正式收口：** PR #28 经用户明确授权，在必要验证通过后以 Merge Commit 合并至 `main`，从最终合并提交重建并核验正式绿色便携包，创建正式版本 **0.1.0**、Tag **v0.1.0** 与 GitHub Release；正式 main SHA、正式 EXE/ZIP 哈希和下载复核结果以 GitHub Release v0.1.0 与 GitHub 实际历史为准。A10 沿用同一修复代码提交的真实验证（断网 53/53、恢复 23/23、编排 21/21），本轮未切换 Wi-Fi。详细结果见 [M6-REPORT.md](testing/reports/M6-REPORT.md) 2026-12-17 节与 [最终证据](testing/reports/M6-assets/final-20261217/README.md)。

**文档约定：** 以下标注 2026-12-15 的历史摘要、第 6 节历史下一步和以前历史证据均为历史快照，不覆盖上方 2026-12-17 最终状态；历史证据的原始版本/哈希不改写。

**2026-12-15 历史快照（非当前状态）** 2026-12-15（M6 最终收尾轮与 A13 管理员 ProcMon 收口轮已执行；开发自测与证据收口状态登记为「待独立审计」，A42 仍为 NOT_VERIFIED，独立审计与用户验收尚未进行）\
**开发计划：** [DEVELOPMENT_PLAN.md V3.2](development/DEVELOPMENT_PLAN.md)\
**当前里程碑** M1、M2、M3、M4 已完成用户验收并合入 main。M5 第三轮最终独立审计通过；用户明确豁免单独手工验收并授权合并，PR #27 已合入 main `6d67d56d598475885770947be7715a92568cfdeb`。M5 未验证的 Release/Windows 实机边界转入 M6，不记为 M5 通过。M6 在 `task/M6-01-portable-release` 完成最终收尾：最终 Release 便携包、目录移动、故障路径、T1-04/M1-01、A35、托盘/Toast/开机启动、原生文件对话框、DPI 与 860×640 已实测；2026-12-15 最终收尾轮补齐 A10 真实断网 11 项完整流程（真实 WLAN 关闭、断网 53 项与恢复后 23 项检查全通过），完成 A36 历史验证入口覆盖矩阵，M0-06-SUP-01 独立代码审查记录已同步。**A13 管理员 ProcMon 收口完成：** 2026-12-15 通过 UAC 临时提升 ProcMon 4.21，在最终 Release 隔离副本上完成 47/47 流程；WorkManager 业务数据、数据库/WAL/SHM、备份、WebView2 Profile 和写探测均在 D，C 盘仅见 WeType/NVIDIA 第三方运行时写入，WebView2 运行时在继承系统 TEMP 创建瞬态文件（本次非 C）和 NTFS 元数据写入均单列。A42 真实整机睡眠仍为 NOT_VERIFIED（用户本轮明确无法现场配合），A48 保留历史 Debug + 正式 Sentinel 证据且原验收未要求并发。PR #28 保持 OPEN，未合并、未创建 GitHub Release；独立审计和用户验收均未进行。M0-06 原只读核验仍未关闭。
**总体状态** main 当前包含 M5 全部实现与 migration `0014_attachments`、`0015_focus_events_independent_retention`，schema 15；PR #27 Merge Commit `6d67d56d598475885770947be7715a92568cfdeb`。M6 开发自测与证据收口结果：Release 构建 0、便携验证 107 项（91 PASS / 0 FAIL / 1 WARN / 15 INFO）、Release 故障路径 73 项（64 PASS / 0 FAIL / 9 INFO）、最终 Release 目录移动通过、T1-04 Release 107/11/13/15/71、M1-01 Release 34+25 检查通过、A35 Debug 真实启动故障注入通过、2026-12-15 最终收尾轮 A10 真实断网完整流程通过（断网 53 项 + 恢复网络后 23 项 + 编排 21 项，真实 Wi-Fi 关闭/恢复，未执行清理删除）、A13 管理员 ProcMon 采集 47/47 通过、原生文件对话框与 DPI 100/125/150% 通过；历史同产品代码的 M5 套件 142/142、M2 套件 338 PASS / 1 SKIP、M4 套件 83/83、M3 套件 82/82 作为 2026-12-14 证据引用。最终候选 EXE SHA-256 `9BF5306A…`、ZIP `7AD4BD63…`。状态登记为「待独立审计」；独立审计、用户验收均未进行；A42 保留 NOT_VERIFIED 与用户现场步骤；A13 已完成但有系统/第三方运行时和 WebView2 系统 TEMP 边界披露；M0-06 只读核验仍未关闭。详见 [M6-REPORT.md](testing/reports/M6-REPORT.md)。

---

## 1. 当前 Git 基线

| 分支/PR | 当前事实 | 状态 |
|---|---|---|
| M1 主线功能基线 | `c6ff0d8e378b9b69389276c16dac8fe9c90fac11` | [PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 合并提交，包含 M1-01 至 M1-03 与 schema 8 |
| T1-03 | 已合并的 HEAD `dde939e86c4139e159f447f7b64407e48ea0602e` | 审计状态：**用户豁免**。用户于 2026-12-01 确认，将 2026-11-27 的豁免延伸至该提交。用户验收基线仍是 `7e317585`。豁免不是审计通过 |
| T1-04 | PR #16 已合并为 main `5b2e19bf` | 第六轮独立审计通过（代码基线 `4bd69f1`）；用户 2026-11-30 验收通过。本任务不重做该审计，也不把合并写成新的审计结论 |
| 原集成分支 | `task/M0-04-t104-integration`，HEAD `d8a437cebfa82df93a6a9f64d07ea5b457b8a5a9` | 产品整合提交 `df7e8a4`。相对更新后的 main，差异只剩 T1-04 自身改动 |
| 开发理念/计划文档 | `docs/ai-development-principles` | PR #9 已合并进 main `9171fe35`。后续计划文字修订随具体任务分支提交 |
| M1-02 | 验收基线 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4` | 独立复核和 78 项 Debug 实机辅助验收通过。用户确认 M1 收口。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 已合入 `9d4835cb9bfba584fc99e7b0a019b33f86ee3eaa` |
| M1-03 | 验收基线 `ff8ad383cfa32bee503fe41159bb3dd033905181`，整合复测 `dfd406f` | 独立复核与用户验收通过。[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 已合入 `c6ff0d8e378b9b69389276c16dac8fe9c90fac11` |
| M2 | main `4ac65db`（PR #22 合并提交）；复核基线 `2d69e608`、R2 修复 `ddaaede`、复核实测 `ad8725d`；验收版本 `ad8725d`，Debug EXE SHA-256 `5d39bea…` | **独立复核通过；用户验收通过；已合并 main。** M2-01～M2-05 实现 + schema 8 → 11；独立审计六项修复（`ed29cf6`/`08885ee`）；独立复核四项补正（`22ecf77`）；R2 阻塞 B1 修复（`ddaaede`：写命令串行化、A17 真实时序、取消测试回写）。最终 Debug E2E **338 + 37 + 48** 项 PASS、DB 探针 **77** 项 PASS、关闭隔离专项 **35/35**、Junction 守卫 **25/25**、`cargo test --workspace` 245 passed / 2 ignored；证据 `M2-assets/e2e-20261207-r2fix/`、`e2e-ext-20261207-r2fix/`，详见 [M2-REPORT.md](testing/reports/M2-REPORT.md) 第 10、11、12 节。遗留：Release 未验证、写链无超时、R2 传输层响应晚到分支未构造、R3 身份替换未做故障注入 |
| M3 | 分支 task/M3-daily-review-reminders；R8 复核基线 e11107d；R8 代码/测试提交 75dd9e3、复核自检 993c68f；用户验收基线 8d1247b1c7a7679d0ff2838dca279e7cc8adc4f7 | **R8 独立复核通过；2026-12-10 用户验收通过；已合并 main。** PR #24 合并提交 `a07be52b73c44f37e6ab8904d71df129cd3bff40`；schema 11 → 12，migration `0012_daily_review_and_calendar` 已进入 main。R8：时钟 16/16、隔离 97/97（含 E2E 82/82、设置清理 4/4）、Toast 32/32。遗留未验证：真实托盘菜单点击、真实整机睡眠、Toast 桌面视觉、Release M3 提醒/托盘/Toast、M1/M2 检查器在 schema 12 上重跑；一次既有 short-resume 时序超时后重跑通过。详见 M3-REPORT.md 第 16、17 节 |
| M4 | 分支 `task/M4-history-reports`；最终产品代码/测试基线 `c67ec6f21aedb7a04aab39a416b70600f2a49746`；开工基线 main `6994c6106a5050be3a1b70c2c5efd51ac58b8425`（schema 12）；第三轮 P2 修复前 HEAD `becbd099`；代码/测试提交 `98e532d`；PR [#25](https://github.com/shuaikun853-dev/work-kanban/pull/25) | **第四轮最终独立复核通过；2026-12-11 用户验收通过；PR #25 已合并 main。** 合并提交 `bcf5cde069d334acf9f38a90e2d406c73e7afbd4`。前三轮审计缺陷均已按范围定向修复；schema 保持 13，migration `0013_daily_report_snapshots`。独立门禁与 Debug 真实 WebView2 E2E 83/83 PASS，详细证据见 [M4-REPORT.md](testing/reports/M4-REPORT.md) 第 13 节。Release 便携包、DPI、最小窗口和历史边界仍按未验证/未处理披露 |
| M5 | 分支 `task/M5-attachments-cleanup-backup`；开工基线 main `48f39f7474684194e1b58df2863e1fe0b6d2f3f8`（schema 13）；第二轮审计基线 `dfdc7ab`；本轮代码/测试提交 `489fcc3` | **第三轮最终独立审计通过；用户明确豁免单独手工验收；PR #27 已合并至 main `6d67d56d598475885770947be7715a92568cfdeb`。** schema 13 → 15；用户已确认 DEC-039、DEC-041、DEC-042。独立实测 workspace 362 passed / 0 failed / 2 ignored、Node 163 passed、Debug WebView2 E2E 142/142 PASS。Release、真实断电/强制结束、Tauri 启动进程内故障注入、原生文件选择器、DPI/最小窗口及 M1～M4 schema 15 重跑未验证，转入 M6，不记为 M5 通过。详见 M5-REPORT.md 第 11～13 节 |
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
- **审计状态：独立代码审查通过（保留已披露的环境验证限制）。** 审计统筹方对实际合并提交 `ab57bcf7d619e14f6404aeb6a27815335a85fee0` 进行独立源代码审查；结论与限制见 [M0-06-SUP-01-REPORT.md 第 11 节](testing/reports/M0-06-SUP-01-REPORT.md#11-独立代码审查补充记录2026-12-15-同步)。记录于 2026-12-15 同步；没有在 PR #13 新增 GitHub Review 或评论（仍为 0 review / 0 comment），也没有把源代码审查写成重新执行全部测试。**M0-06 只读核验与本补充任务分开管理，仍未关闭；本记录不关闭 M0-06。**
- 已知环境项：PR #13 记录 `cargo test --workspace` 在本机唯一失败为 `subst_drive_to_c_volume_is_detected_by_handle_volume_identity`（SUBST Q: 卷身份与 C: 不同），属环境问题；跳过该项的运行不能写成完整命令通过。符号链接与真实 Windows ACL 限制同样保留。

### M1-02：工作事项状态流转与历史

- 验收基线 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4`。重读历史补正实现为 `dad7cd1`。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 已合入 `9d4835cb9bfba584fc99e7b0a019b33f86ee3eaa`。
- 已实现：migration `0007_work_item_status_history`；完成/放弃/恢复与历史同一事务；历史按数据库持久化的 `write_order` 读回，`occurred_at` 只用于展示；恢复按 OPEN-012 回到待安排并保留原放弃记录；编辑、跳过和未执行保持原状态；按状态查询使离开待安排的记录仍能在应用里找到并查看历史；批量创建副本流转后重试仍返回原批次和原 ID。
- 独立复核三项（2026-12-03）：A1 同毫秒先放弃再恢复不再因 UUID 排序颠倒；A2 状态保存后立即更新详情与按钮并刷新列表，历史读取失败单独提示且可只重读历史；A3 seed 夹具在连接 SQLite 前复用现有 `database` 原生守卫，拒绝根外目标、Junction、sidecar 重解析点和缺失数据库，并用 `mode=rw` 打开既有库。
- 重读历史重叠定向补正（2026-12-03）：历史读取期间禁用详情里当前可见的完成、放弃、恢复按钮；`submitStatus` 入口同时检查 `editHistoryLoading`，拦截同一事件循环内的状态操作，避免晚到的旧历史覆盖刚显示的恢复记录。只改前端两个组件和 Debug 验证脚本，不涉及 Rust、Bridge、DTO、数据库或 migration。
- 验证：`cargo test --workspace` 203 passed / 0 failed / 2 ignored；生命周期/迁移/批量专项 68 passed；`npm run check`、`npm run build`、Debug 构建退出码 0；Debug 真实界面三轮 E2E 共 68 项 PASS；A3 定向测试 11 PASS / 0 FAIL / 1 SKIP（目录符号链接无权限，未验证）。重叠定向补正另用同一 Debug 故障注入脚本：修复前基线 33 项检查出现预期失败（`restoreDisabled=false`、状态调用数 1、旧历史返回后显示「待安排 / abandoned」），修复后首轮 **39/39 PASS**。详见 [M1-02-REPORT.md](testing/reports/M1-02-REPORT.md)、[m1-02-ui.json](testing/reports/M1-02-assets/evidence/m1-02-ui.json)、[m1-02-overlap-before-fix.json](testing/reports/M1-02-assets/evidence/m1-02-overlap-before-fix.json) 和 [m1-02-seed-guard.json](testing/reports/M1-02-assets/evidence/m1-02-seed-guard.json)。
- 收口状态 **独立复核、验收及合并已完成。** Debug 实机辅助验收三轮共 78 项通过。用户在收到验收结果后确认 M1 合并收口。

### M1-03：轻量子任务

- 分支 `task/M1-03-subtasks`。实现 `37f7538`，审计补正 `23077d8`，复核与测试补强 `be78ac0`。从 `9d4835c` 同步主线后的整合提交为 `dfd406f12f3f813f2fa1646f5cf792ab2598d43f`。[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 已合入 `c6ff0d8e378b9b69389276c16dac8fe9c90fac11`。
- 已实现：migration `0008_subtasks`（schema 7 → 8）；Core 列表/新增/勾选/删除与稳定错误码；typed IPC 与 Bridge 严格 4 字段 DTO 校验；详情子任务清单、完成情况、新增和删除。全部勾选不改变父事项状态、更新时间或状态历史；多项目副本按 `work_item_id` 独立。
- 独立审计 A1～A3 补正（2026-12-03）：A1 勾选、取消勾选和删除的父事项 ID 与子任务 ID 从界面经 Bridge、IPC 传到 Rust，Repository 在同一写事务的 `UPDATE` / `DELETE` 中按两个 ID 同时匹配，沿用 `subtask-not-found`，Bridge 返回归属校验保留；A2 `inspect-m1-03-ui.mjs` 不再创建输出目录，先要求目录已存在并通过 `guard-t1-04-path.ps1` 的 `test-root` / `uat-root` 原生守卫，再进入 CDP/IPC/写入；A3 `SubtaskList.svelte` 在 `KeyboardEvent.isComposing` 期间不拦截回车，选词结束后的普通回车才添加。
- 已读回写入失败保护：子任务读取失败时禁止新增并提供「重读子任务」，不把空数组当成“没有子任务”；子任务操作期间保存、状态动作和关闭统一等待完成。
- 验证：`cargo test --workspace` **212 passed / 0 failed / 2 ignored**；补正专项 `subtasks` 5 passed、`subtasks_migration` 2 passed、IPC lib 20 passed；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0；Debug 真实界面首轮 **72/72**、重启轮 **23/23** PASS。错父 ID 勾选/删除返回 `subtask-not-found` 且两份副本读回不变；组字回车零后端新增，普通回车只新增一条已确认中文标题。A2 用缺失目录、测试根外路径和测试根外既有目录验证退出码 2 且目标未被创建。详见 [M1-03-REPORT.md](testing/reports/M1-03-REPORT.md)、[m1-03-ui.json](testing/reports/M1-03-assets/correction-20261203/evidence/m1-03-ui.json) 和 [m1-03-ui-restart.json](testing/reports/M1-03-assets/correction-20261203/evidence/m1-03-ui-restart.json)。
- 收口状态 **独立复核、用户验收和合并均完成。** 验收基线 `ff8ad383cfa32bee503fe41159bb3dd033905181`。整合代码树与验收版本一致，Bridge 55 项、内存 SQLite 升级及归属验证、`git diff --check` 均通过。

---

### M2：每日工作管理

- 分支 `task/M2-daily-work-management`，开工基线 main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8），开发自测产品代码 `929d3ea`；独立审计基线 `5f8e91c`，审计修复产品代码 `ed29cf6`、验证脚本与 E2E `08885ee`；独立复核基线 `c6e12c9`，独立复核四项补正 `22ecf77`；第二轮独立复核基线 `2d69e608`，R2 阻塞修复 `ddaaede`，复核实测 `ad8725d`。
- 已实现：schema 11（`pinned_rank`、每日计划与标题/项目快照、计划行 `restore_watermark` 恢复水位、当前工作单行指针、切换/跳过/结束事件、追加式进度记录、历史新增 planned/started）；Rust Core 全局优先级/多日期独立顺序/唯一当前工作/切换/跳过/补录事务；10 个 typed IPC 与前端严格 Bridge；工作总览、今日工作、未来 7 天、待安排四个真实数据页面；标题栏右上角图标按钮（DEC-036）。
- 开发自测实测：`cargo test --workspace` 237 passed / 0 failed / 2 ignored；Debug 真实 WebView2 E2E 首轮 190 PASS、最小窗口 37 PASS、重启轮 41 PASS、DB 探针 71 PASS；证据 `docs/testing/reports/M2-assets/e2e-20261204-001253/`。
- 独立审计六项修复后实测：`cargo test --workspace` 243 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、`cargo fmt --check`、`git diff --check` 退出码 0；Debug E2E 首轮 266 PASS、最小窗口 37 PASS、重启轮 41 PASS、DB 探针 75 PASS，关闭退出码 0/0；关闭隔离专项 29/29 PASS。证据 `docs/testing/reports/M2-assets/e2e-20261204-080622/`，详见报告第 9 节。
- 独立复核四项补正自测（`22ecf77`）：`cargo test --workspace` 245 passed / 0 failed / 2 ignored；Debug E2E 首轮 339 PASS、最小窗口 37 PASS、重启轮 48 PASS、DB 探针 77 PASS、关闭 0/0；正常关闭 35/35，Junction 守卫 25/25。证据 `M2-assets/e2e-20261204-1215/`、`e2e-ext-20261204-1210/`，详见报告第 10 节。
- 第二轮独立复核与 R2 阻塞修复（`ddaaede`）：复核在 `2d69e608` 上确认 R1、R3、R4 通过，R2 的 A17 曾依赖测试专用 IPC 回写数据库；修复为共享 store 写命令串行化，A17 改为“B 在途、C 排队，释放 B 后 C 才发送”的真实时序并取消测试回写。修复后复核实测 `ad8725d`：R1～R4 全部通过；`cargo test --workspace` 245 passed / 2 ignored，`npm run check` 0/0，`npm run build` 退出码 0；Debug E2E 首轮 **338 PASS**（A17 30/30）、最小窗口 37、重启轮 48、DB 77、关闭 0/0；新 EXE 下关闭专项 35/35、Junction 守卫 25/25。证据 `M2-assets/e2e-20261207-r2fix/`、`e2e-ext-20261207-r2fix/`，详见报告第 11 节。
- 用户验收：**通过**（2026-12-07，验收版本 `ad8725da19b11cde625899b89370a02ee5dbe549`，Debug EXE SHA-256 `5d39beaaa619d64ecddf29c5c5b32a5ee1e3b07ceb131b713c5b157f0d4277ef`）。用户明确授权合并 PR #22 与状态同步文档 PR。
- 合并：PR [#22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 合并提交 `4ac65db2f769976a76492408aab0e567d5566dbb`；已验证 main 含 M2 代码、migration `0011_daily_plan_restore_watermark` 与 `LATEST_SCHEMA_VERSION = 11`。
- 遗留：Release 未验证；写命令串行链无超时；R2“后端已提交、响应晚到”传输层分支未单独构造；R3 身份替换故障注入未做；真实鼠标拖动建议后续使用确认；最小窗口进度对话框提交按钮需滚动；R3 原始关闭日志未入库，报告已不宣称其脱敏。详见 [M2-REPORT.md](testing/reports/M2-REPORT.md) 第 7、9.4、10.5、11.4、12.4 节。

---

### M3：每日复盘与提醒

- 分支 `task/M3-daily-review-reminders`，开工基线 main `e30998149227759c477fd65a473bc46b4a21c2b9`（schema 11）；实现提交 `f812dd2`。
- 用户 2026-12-07 确认 [DEC-037](decisions/DECISIONS.md)（内置年度官方日历 + 手动覆盖最高优先级；不联网、不虚构）与 DEC-038（上班时间不预填默认值；计划上班时间与实际到岗分别保存）。
- 已实现：migration `0012_daily_review_and_calendar`（schema 11 → 12）与 `calendar_days` / `attendance_records` / `daily_reviews` / `daily_review_items` / `reminder_state`，状态历史新增 `progressed`；Rust Core 工作日历（2025～2027 官方数据、周历推断、手动覆盖、上个工作日）、到岗快照、待复盘队列与最早优先、逐项三态、补录、无工作/整日跳过、提醒策略；Tauri 15 个 typed IPC、托盘、关闭隐藏、后台调度、开机启动与路径修复、Toast 授权与快捷方式；前端复盘面板/对话框、提醒横幅、工作日历页、设置项与严格 Bridge。
- R3 整改与自测：`cargo test --workspace` **280 passed / 0 failed / 2 ignored**；`npm run check`（svelte-check 0/0、Bridge/Design Token 全部通过）、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0。
- R4 复核整改（基线 `f6245e2`）：1）HKCU Run 只保存启动命令，安装归属迁移到 `HKCU\Software\WorkManager`，旧 `.Install` 只在确认属于本安装时迁移/清理；Toast 快捷方式说明带安装 ID，同通道安装 B 不能覆盖/关闭 A；快捷方式超时后取消未提交的后台写入。2）预检守卫拒绝后零写入、零清理、汇总仅终端输出；异常清理按本轮进程/安装归属逐项核对；`seed-m3.py`/`probe-m3-db.py` 将原始绝对路径交给原生守卫；EXE 启动前复制到隔离目录；证据生成器与已提交 JSON 递归脱敏。3）T1-04 最小窗口失败定位为脚本取错窗口句柄，按 `Tauri Window` + `WorkManager` 枚举真实主窗口后 11/11 PASS。4）同次唤醒 `PBT_APMRESUMEAUTOMATIC` 后 3 秒的 `PBT_APMRESUMESUSPEND` 不再补发；下一次独立唤醒仍补发。
- 最终联测（R4）：`cargo test --workspace` **292 passed / 0 failed / 2 ignored**；`verify-m3-ui.ps1` **82/82 PASS**；Toast 汇总 **30/30** + CDP 阶段 **7/7**；隔离专项 **15/15**（Junction 拒绝 0 写入且旧汇总不变、对照实例存活、种子/探针原始 Junction 路径拒绝）；T1-04 Release 主链路 **107/107**、最小窗口 **11/11**、故障 **13/13**、持久化 **15/15**、DB 探针 **71/71**。Debug EXE SHA-256 `95BE2096…`，Release EXE SHA-256 `30F48647…`。证据 [M3-assets/r4-20261208](testing/reports/M3-assets/r4-20261208/) 与 [M3-REPORT.md](testing/reports/M3-REPORT.md) 第 11 节。
- R5 三项复核修复（基线 `0ad1165`）：1）连续两次开启开机启动保留应用键归属，移动目录可修复路径，关闭只移除本安装配置；2）M3 UI/Toast 预检先只读校验用例根/数据库/证据目标与系统配置，再写测试配置；预检拒绝终端-only 且旧资源不变，运行失败只清理本轮安装 ID 归属的启动项/快捷方式；`inspect-m3-ui.mjs` 时钟写入绑定本轮实例与 `<uat-root>\clock.txt`，拒绝重解析点与硬链接；3）自动恢复补发后同次唤醒晚到的键鼠恢复消息不再补发，挂起消息开启下一周期。最终 `cargo test --workspace` **293 passed / 2 ignored**；Debug E2E **82/82**；Toast **32/32**；隔离专项 **35/35**；Debug EXE SHA-256 `9B7CB7DA…`；证据 [M3-assets/r5-20261208](testing/reports/M3-assets/r5-20261208/) 与 [M3-REPORT.md](testing/reports/M3-REPORT.md) 第 12 节。
- R5 调度兜底补正（`b16c059`）：间隔兜底与 Windows 恢复消息共享补发状态，Windows 可提供唤醒时间时用于区分下一次独立短睡眠。实际 Windows 恢复模块专项 **10/10 PASS**，常规提醒策略 **1/1 PASS**。见 [M3-REPORT.md 第 13 节](testing/reports/M3-REPORT.md#13-r5-调度兜底补正2026-12-09)。
- R6 三项测试隔离修复（复核基线 `9671e85`，修复提交 `10b62b0`、`1b679cc`）：1）`test-m3-isolation.ps1` 先预检真实 Debug 配置与原生路径，配置夹具改用隔离测试键/Toast 替身，不干净时保留原值、终端-only fail-closed；夹具哨兵记录创建前值与本轮写入值，只撤回仍属于本轮的内容；2）`Clear-M3OwnedAutostart` 当前安装归属优先，旧标记仅在归属为空时作辅助证据，清理前核对本轮创建记录与当前 Run 值；旧数据库安装 ID 不作为凭据；故障清理先证明本轮资源已创建再注入失败；3）时钟保护统一到 `scripts/verify/m3-clock.mjs`：首次独占创建，后续经实际路径/重解析点/链接数/打开后文件身份检查；检查器拒绝后编排立即终止后续写入；隔离测试配置模式未检测到任何已有配置时拒绝运行真实产品联测。定向结果（R6 历史）：隔离专项 **84/84**、内嵌 Debug E2E **82/82**、Toast **32/32**，四个 PowerShell 脚本解析错误 0、`node --check`、`git diff --check` 退出码 0。证据 [M3-assets/r6-20261209](testing/reports/M3-assets/r6-20261209/) 与 [M3-REPORT.md](testing/reports/M3-REPORT.md) 第 14 节。
- R7 时钟完整写入与拒绝终止补正（基线 `a20047d`，代码/测试提交 `646f2cd`）：1）`m3-clock.mjs` 新增 `writeAllSync`，首次创建和后续更新都循环写入，校验每次返回字节数为 `1..remaining`，返回 0/非法进度立即 `ClockRejectedError`；完整写入后 `fsync`，首次创建也补上 `fsync`；2）`openSync`/`fstatSync`/`ftruncateSync`/`writeSync`/`fsyncSync`/`closeSync` 统一转换为 `ClockRejectedError`，错误信息保留操作名和 `EIO`/`EPERM` 等错误码；关闭失败不吞掉、不覆盖主错误；3）`inspect-m3-ui.mjs` 对任意时钟异常输出 `INSPECT_M3_CLOCK_REJECTED` 并退出 2，普通 I/O 异常不再绕过拒绝标记；4）`verify-m3-ui.ps1`/`verify-m3-toast.ps1` 的 `Invoke-NodeStage`/`Invoke-ToastStage` 对拒绝标记和任意非零退出立即抛错，后续时钟和后续阶段不执行。新增 R7-T01～T06：时钟回归 **15/15**（修复前 1/15）、隔离专项 **97/97**（含内嵌 Debug E2E **82/82**）、Toast **32/32**，两个故障注入均按预期 exit 1 并输出 `M3_E2E_CLOCK_HALTED`/`TOAST_CLOCK_HALTED`。证据 [M3-assets/r7-20261209](testing/reports/M3-assets/r7-20261209/) 与 [M3-REPORT.md](testing/reports/M3-REPORT.md) 第 15 节。
- R8 独立复核问题定向补正（基线 `e11107d`，代码/测试提交 `75dd9e3`、复核自检 `993c68f`）：1）`test-m3-isolation.ps1` 跨进程断言改用 ASCII 标记 `M3_TEST_CONFIG_ISOLATION`/`M3_TEST_FAIL_CLOSED`/`M3_TEST_CLOCK_HALTED`/`M3_TEST_STAGE`/`TOAST_STAGE`，配置预检写入 `no-existing-config`/`existing-autostart`/`existing-toast` 原因码；Junction、探针/种子、实例身份检查也不再用中文输出作机器判断；GBK 捕获由 **93/97** 恢复 **97/97**，中文输出仍保留给人类阅读。2）`inspect-m3-ui.mjs` 的 `settings-cleanup` 等待 `get_app_settings` 真正落地（autostart 非禁用、无“读取中…”），10s 超时明确失败；20× CPU 节流复现默认值读取，10× 下真实阶段 **4/4**。3）新增后续更新 `fstatSync` EIO 回归，验证 `ClockRejectedError`、不执行 `ftruncateSync`/`writeSync`、原内容不变、描述符关闭、替身恢复；时钟 **16/16**。R8 最终隔离 **97/97**（含 E2E **82/82**、设置清理 **4/4**）、Toast **32/32**、Parser/`node --check`/`git diff --check` 为 0。证据 [M3-assets/r8-20261209](testing/reports/M3-assets/r8-20261209/) 与 [M3-REPORT.md](testing/reports/M3-REPORT.md) 第 16 节。
- **当前状态：R8 独立复核通过；用户于 2026-12-10 明确确认 M3 用户验收全部通过；PR #24 已合并至 main，合并提交 a07be52b73c44f37e6ab8904d71df129cd3bff40。** M4 已在后续任务中启动，当前状态见第 1、4 节。遗留未验证：真实托盘菜单点击、真实整机睡眠、Toast 桌面视觉、Release M3 提醒/托盘/Toast、M1/M2 检查器在 schema 12 上重跑；一次既有 short-resume 时序超时后重跑通过。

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
| M0-06-SUP-01 | T1-01 Sidecar fail-closed 与 Migration 写锁内版本重读 | 代码已随用户合并的 PR #13 进入 main `ab57bcf`。**独立代码审查通过（保留已披露的环境验证限制）**，记录见 [M0-06-SUP-01-REPORT.md 第 11 节](testing/reports/M0-06-SUP-01-REPORT.md#11-独立代码审查补充记录2026-12-15-同步)；PR #13 未新增 GitHub Review 或评论。不替代 M0-06 只读核验 |
| M1-01 | 工作事项查看与编辑 | **已验收、已合并。** 复审与验收基线 `e4f8d758`。[PR #18](https://github.com/shuaikun853-dev/work-kanban/pull/18) 合入 `f9c852aa` |
| M1-02 | 生命周期状态与状态变化历史 | **已验收、已合并。** `4f5aa8a` 通过独立复核与实机辅助验收。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) |
| M1-03 | 轻量子任务 | **已验收、已合并。** `ff8ad38` 通过独立复核及用户验收。[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) |
| M2 | 每日工作管理 | **已验收、已合并。** 复核基线 `2d69e608`，R2 修复 `ddaaede`，复核实测 `ad8725d`，用户验收 2026-12-07 通过；[PR #22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 合入 `4ac65db`；schema 8 → 11，含 migration 0011。证据见 [M2-REPORT.md](testing/reports/M2-REPORT.md) 第 1～12 节 |
| M3 | 分支 task/M3-daily-review-reminders；R8 复核基线 e11107d；R8 代码/测试提交 75dd9e3、复核自检 993c68f；用户验收基线 8d1247b1c7a7679d0ff2838dca279e7cc8adc4f7 | **R8 独立复核通过；2026-12-10 用户验收通过；已合并 main。** PR #24 合并提交 `a07be52b73c44f37e6ab8904d71df129cd3bff40`；schema 11 → 12，migration `0012_daily_review_and_calendar` 已进入 main。R8：时钟 16/16、隔离 97/97（含 E2E 82/82、设置清理 4/4）、Toast 32/32。遗留未验证：真实托盘菜单点击、真实整机睡眠、Toast 桌面视觉、Release M3 提醒/托盘/Toast、M1/M2 检查器在 schema 12 上重跑；一次既有 short-resume 时序超时后重跑通过。详见 M3-REPORT.md 第 16、17 节 |
| M4 | 历史查询与报表 | **第四轮最终独立复核通过；2026-12-11 用户验收通过；PR #25 已合并 main。** 合并提交 `bcf5cde069d334acf9f38a90e2d406c73e7afbd4`；分支 `task/M4-history-reports`，产品代码/测试基线 `c67ec6f`，schema 12 → 13，migration `0013_daily_report_snapshots`。独立门禁全部通过，Debug 真实 WebView2 E2E 83/83 PASS。遗留 Release 便携包、DPI、最小窗口和历史边界见 [M4-REPORT.md](testing/reports/M4-REPORT.md) 第 8、13 节；M5 未启动 |
| M5 | 附件、清理与备份 | **第三轮最终独立审计通过；2026-12-14 用户明确豁免单独手工验收；PR #27 已合并。** Merge Commit `6d67d56d598475885770947be7715a92568cfdeb`；schema 13 → 15，包含 migration `0014_attachments` 与 `0015_focus_events_independent_retention`；用户已确认 DEC-039、DEC-041、DEC-042。独立实测 workspace 362 passed / 0 failed / 2 ignored、Node 163 passed、Debug WebView2 E2E 142/142 PASS。Release 便携包、真实断电/强制结束、Tauri 启动进程内故障注入、原生文件选择器、DPI/最小窗口及 M1～M4 schema 15 重跑未验证，移交 M6，不记为 M5 通过。详见 M5-REPORT.md 第 13 节 |
| M6 | 发布与最终验收 | **2026-12-15 最终收尾轮完成；开发自测/证据收口状态「待独立审计」，独立审计与用户验收尚未进行。** 固定基线 main `6d67d56d598475885770947be7715a92568cfdeb`；分支 `task/M6-01-portable-release`。最终 Release 的便携/目录移动/故障路径、T1-04/M1-01 Release UI、A35、托盘/Toast/开机启动、原生文件对话框、DPI 与 860×640 已实测；A10 真实断网 11 项完整流程通过（断网 53 项 + 恢复后 23 项 + 编排 21 项，真实 Wi-Fi 关闭/恢复）；A13 管理员 ProcMon 采集与完整流程 47/47 完成（业务数据在 D，系统/第三方运行时和 WebView2 系统 TEMP 边界单列）；A36 历史入口矩阵已完成；M0-06-SUP-01 独立代码审查记录已同步。A42 仍为 NOT_VERIFIED（用户本轮明确无法现场配合）；A48 保留历史 Debug + 正式 Sentinel 证据，原验收未要求并发。详见 [M6-REPORT.md](testing/reports/M6-REPORT.md) 与 [A13 证据](testing/reports/M6-assets/final-20261215-02/a13-admin/README.md)；不把未验证项写成通过。 |

## 5. 尚未关闭的风险与决策

### 已知技术风险

> 以下为 2026-12-15 及以前的历史风险快照；A13 TEMP 修复、当前发布决定与用户豁免以顶部 2026-12-17 最终状态及 [M6-REPORT.md](testing/reports/M6-REPORT.md) 为准。

> 以下条目保留为各阶段历史风险快照；M6 2026-12-15 最终复核的已完成/未完成状态以本文件顶部和 [M6-REPORT.md](testing/reports/M6-REPORT.md) 为准。已在下文标注 M6 复核变化的条目不再单独作为当前阻塞项。

1. **DEC-029 TOCTOU：** 路径校验与后续按路径写入之间的竞争窗口尚未消除，按用户决定延期至 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)。不得声称绝对不会写入 C 盘。
2. **普通 SQLite 未加密：** 按 DEC-028 使用普通 SQLite；拥有相应文件权限的人可以读取数据库内容。
3. **P2-01 残留风险：** 服务端历史没有清理，用户已于 2026-11-30 接受。它不再阻断 PR #8。
4. **合并授权**后续任务按各自的提交记录单独取得用户合并授权。
5. **T1-04 复选框视觉观察项**归档冲突时自动化截图中复选框外观为空，用户已知悉并接受，视觉状态沿用原验收记录。
6. **M0-06-SUP-01 独立代码审查记录已同步。** 审查对象为合并提交 `ab57bcf`，结论为通过并保留环境验证限制，见 [M0-06-SUP-01-REPORT.md 第 11 节](testing/reports/M0-06-SUP-01-REPORT.md#11-独立代码审查补充记录2026-12-15-同步)。PR #13 仍没有 GitHub Review 或评论；原「独立审计记录缺失」阻塞项已解除。M0-06 只读核验仍独立管理、尚未关闭。
7. **M1-02 Release 回归未重跑：** 现用验证脚本的 schema 期望已由 M1-03 同步到 8，但 M1-02 最近两轮只在 Debug 构建上执行专项、故障注入 E2E 与 Rust/Bridge 回归；重叠定向补正本轮只重跑 Debug 首轮，未重跑重启轮/再次重启轮；Release 便携验证和 T1-02/T1-04 Release UI 端到端尚未在最新提交上复跑。
8. **M1-02 A3 符号链接未验证：** 本机创建目录符号链接返回 `WinError 1314`，测试显式 SKIP；Junction（重解析 tag `0xA0000003`）已真实构造并验证拒绝。SKIP 不得写成 PASS。
9. **M1-02 migration 0007 结构调整：** 该 migration 尚未合并或发布，本轮直接增加内部 `write_order` 列；已按旧 0007 初始化的开发库需要重建，正式用户从 schema 6 升级不受影响。
10. **M1-03 的主线依赖已完成整合。** [PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 先合并，[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 再合入子任务，整合差异与验收版本一致。
11. **M1-03 只完成 Debug 回归：** Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端未在 schema 8 上重跑；不能把 Debug 结果写成 Release 已通过。
12. **M1-03 子任务读取失败路径未做 UI 故障注入：** 代码已禁止在读取失败时新增并提供「重读子任务」，但本轮没有在 CDP 层注入 `list_subtasks` 失败；该路径只有代码审查与类型检查证据。
13. **M1-03 migration 0008 尚未合并或发布：** 正式用户从 schema 7 升级保留既有事项、状态历史和批量副本；已执行本轮 0008 的数据库按同一表结构保留，不要求重建。
14. **M1-03 A3 组字验证使用合成事件：** `KeyboardEvent.isComposing` 分支已由真实 WebView2 合成事件验证，但未调用真实物理中文输入法的候选窗口；不能写成真实输入法人工验收已通过。
15. **M2 只完成 Debug 端到端：** 开发自测 190+37+41 项 PASS、DB 探针 71 项；审计修复后 266+37+41、DB 75；复核四项补正后 339+37+48、DB 77；R2 阻塞修复后最终 338+37+48、DB 77。未重跑 Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端，不能写成 Release 已通过。
16. **M2 真实鼠标拖动：** 自动化已用真实 CDP dragstart/dragover/drop 事件完成排序并断言；用户 2026-12-07 整体验收通过、未按项报告异常，物理鼠标手感仍建议后续使用中确认。
17. **M2 最小窗口进度对话框观察项：** 860×640 下 WorkLogDialog 内容高于 90vh，提交按钮需在对话框内滚动后可见（滚动后完整可点）；记为 SKIP，不阻塞功能验收，建议后续评估固定 footer/正文高度。
18. **M2 新增 migration 0009/0010/0011 已进入 main 但尚未发布：** 已在真实 schema 8 夹具上升级并保留既有事项、状态历史、子任务、创建组与批量副本；schema 10 → 11 的计划行恢复水位回填由 Rust 专项测试覆盖，正式用户从 schema 8 升级路径由 E2E 覆盖，Release 升级仍需在发布阶段复核。
19. **M2 审计修复轮 2 个 SKIP：** 页面内最小化状态由编排脚本 Win32 `IsIconic=True` 覆盖（页面内无法可靠断言）；最小窗口 WorkLogDialog 提交按钮初始需滚动（滚动后可点）。均未计为 PASS。
20. **M2 独立复核 R3 身份不一致未做故障注入：** 递归清理前的身份复验由代码路径与正常/Junction 拒绝两组运行覆盖创建后、启动前、清理前阶段；没有在两个实例运行期间替换 UAT 目录制造身份变化，因此“身份不一致则停止删除”分支没有单独的真实故障注入证据。
21. **T1-02/T1-04/Release 验证脚本 schema 适配：** M6 2026-12-15 已把 `verify-t1-04-ui.ps1` 及三个 T1-04 inspect 脚本的 schema 期望改为 15 并实际跑通；`inspect-release-ui.mjs`、`inspect-t1-02-ui.mjs` 仍含 schema 13 断言，未在 schema 15 上重跑，不能写成通过。A13 收口轮另行修正了 M1-02/M1-03/M2 最小窗口失败提示、M2 头部/标签、M2 探针支持说明、verify-m2/verify-m4 注释和 README 中的旧 schema/migration 描述到 schema 15 / migration 0009～0015；测试断言和迁移夹具未改。
22. **M2 写命令串行链无超时：** 后发写命令会等前一个写命令结束；若某个 IPC 永不 settle，后续所有页面的写命令会排队等待（读取仍可用）。本轮未观察到该情况，后续使用中如出现持续无响应需记录并处理。
23. **M2 R2 传输层“后端已提交、响应晚到”分支未单独构造：** WebView2 自定义协议在响应交付时执行后端命令；修复用写命令串行化保证提交顺序等于发出顺序，A17 覆盖“B 在途、C 排队，释放后 C 才发送”的真实时序；纯响应延迟分支仍只有静态核对。
24. **M2 R3 原始关闭日志未入库：** `.gitignore` 的 `*.log` 排除原始日志，报告已不链接或宣称其脱敏；R3 以 `summary.json`、脚本源码和新 EXE 下 35/25 复跑结果为证据。
25. **M3 托盘菜单真实点击未自动化：** M6 2026-12-15 已用真实鼠标完成托盘菜单打开/立即复盘/我已到工位/退出点击并退出码 0；原 M3 未自动化事实保留为历史记录。
26. **M3 Toast 视觉显示未确认：** M6 2026-12-15 已捕获真实 Windows 定时提醒 Toast 并验证通用文案；开启 Toast 时的即时测试通知未捕获，作为当前观察项保留。
27. **M3 只完成 Debug 联测：** M6 2026-12-15 已补 Release 托盘/Toast/后台提醒真实重跑；真实整机睡眠仍未验证（见 29），18:30 截止等边界仍由 Debug 注入时钟覆盖。
28. **M3 未在 schema 12 上重跑全部既有 UI 验证入口：** `verify-t1-04-ui.ps1` 已在 R4 重跑全 PASS；M1/M2 的 `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs`、`inspect-m2-ui.mjs`、`inspect-m2-min-window.mjs`、`verify-m2-ui.ps1`、`probe-m2-db.py` 等仍只完成 schema 12 常量同步，不能写成这些入口已在 schema 12 通过。
29. **M3 真实整机睡眠未实测：** R4 只向真实 `WorkManagerPowerMonitor` 窗口按真实顺序发送 `PBT_APMRESUMEAUTOMATIC` 与 `PBT_APMRESUMESUSPEND`，并用 NtSuspend 6 秒验证兜底；M6 最终复核仍因无管理员、AC RTCWAKE 仅允许重要唤醒定时器而未让整机进入睡眠，保持未验证。
30. **Toast 同通道安装冲突与超时只在 Debug 隔离环境验证：** M6 2026-12-15 已捕获 Release 真实定时 Toast，但同通道安装冲突与超时仍只有 Debug 历史证据；开启 Toast 时的即时测试通知未捕获。
31. **旧版本 Toast 快捷方式兼容：** R4 起快捷方式说明必须带安装 ID；没有安装 ID 的旧同名 `.lnk` 按“无法确认归属”保留并返回错误，需用户在开始菜单中手动删除后重新开启。旧 Run `.Install` 标记也只在值等于当前安装 ID 时迁移/清理。
32. **已提交证据的截图未逐张脱敏：** JSON 已覆盖本机路径；PNG 截图未逐张复查是否包含路径文本。
33. **M4 只完成 Debug 阶段联测：** 未构建/验证 Release 便携包的日报补齐、历史/报表页面、DPI 和最小窗口；不能写成 Release 已通过。
34. **M4 A4 只模拟删除 `work_items`：** 未实现/验证 M5 的完整清理（3 个月档案、详细日志、附件路径、1 年每日数据）和备份恢复。
35. **M4 历史「按状态」只覆盖当前仍存在的事项：** 档案清理后已清理事项仍出现在历史筛选项并标注「档案已清理」，可按日期/项目/事项 ID 查快照，但「生命周期状态」筛选仍只对当前存在的事项生效，不为已清理事项虚构状态。
36. **M4 补录项目 ID 解析边界：** 计划外条目首次生成快照时，只有当前事项项目名称与复盘快照项目名称一致才回填 `project_id`；补录后立即改派再首次生成日报时项目 ID 可能为空（名称仍保留）。
37. **M4 快照合并保留未匹配旧条目：** 如果计划项被删除（M4 无删除入口），同一快照旧条目继续保留；同一天重新添加同名计划可能出现两条记录。
38. **M4 补齐/刷新为逐日生成：** 历史日期很多时会增加启动补齐或全量历史查询耗时；个人规模可接受，未做批量优化。`summary_json` 内部结构尚未版本化迁移；第二轮新增 `completedItems` 以 `serde(default)` 兼容旧快照。
39. **M4 完成事实只增不减：** 生命周期完成事件按业务日期冻结进日报快照，刷新时合并旧 `completedItems`，避免 M5 删除 `work_items` 后完成数量回退；当前产品没有撤销完成操作，因此不做删除完成事实的分支。
40. **M4 第二轮 Red 原始日志缺失：** 第二轮报告的 `11 passed / 7 failed，退出码 101` 没有保存原始执行输出；已检索仓库、忽略目录、Git 历史（含 stash 与 fsck 悬挂对象）和本机隔离测试目录，未找到可复核日志。该数字只作开发会话记录，不得当作可复核证据，也没有伪造补写。第三轮 Red 原始输出已保存到 `docs/testing/reports/M4-assets/red-20261210-205834/`；第三轮独立审计 P2 修复的 Red 原始输出已保存到 `docs/testing/reports/M4-assets/red-20261211-064545/`（`22 passed / 1 failed`，退出码 101，提交前仅替换本机路径）。
41. **M4 历史汇总口径已更正：** 第二轮证据 `e2e-20261210-185543` 的汇总 JSON 实际为 80 项（42+9+14+15）；原报告与门禁写 81，是因为汇总写入后又追加了一项未进入 JSON 的自检。该 JSON 保持原样，本轮报告与门禁按 80 更正说明，新汇总用回读校验防止再次漂移。
42. **M5 A03 fail-closed 后的错误文案：** 回滚状态无法持久化时数据库连接被主动关闭，业务层后续命令返回既有的“数据库连接已关闭（应用正在退出）”，不区分本次故障原因。数据安全行为正确（重启后由启动阶段自动恢复），本轮为避免扩大改动未调整文案。
43. **M5 第三轮定向修复仍未验证：** Release 便携包的备份/恢复/清理/附件；真实断电或任务管理器杀进程（A03 注入是真实子进程与真实文件系统，不是操作系统级断电）；Tauri 真实启动进程内的 A03 故障注入；原生文件选择器真实对话框；DPI 与最小窗口；M1～M4 既有验证脚本在 schema 15 上重跑。
44. **M5 E2E 首次执行异常：** 2026-12-13 第一次完整执行在第二场景 `seed-m5.py` 处异常终止（exit=-1，无任何输出），原因未能确认；同一命令手工执行成功，随后连续三次完整执行均 142/142 PASS。失败日志保留在 `docs/testing/reports/M5-fix-assets/round3-20261213/e2e-powershell51.txt`。
45. **A13 运行时边界（2026-12-15 管理员 ProcMon 收口）：** WorkManager 业务数据、数据库/WAL/SHM、备份、WebView2 Profile 和写探测均在 D；C 盘 `%LOCALAPPDATA%\EBWebView` 未被触碰；C 盘实际 `WriteFile` 14 件仅由 WeType 输入法 TSF 模块和 NVIDIA 驱动在 WorkManager/WebView2 进程上下文中写入，已记录 loaded modules。WebView2 运行时还在继承的系统 TEMP（本次 `E:\CodexData\temp`，非 C）创建了一个 `DeleteOnClose` 瞬态文件，退出后已不存在；普通用户环境 `%TEMP%` 通常在 C，若要求所有 WebView2 运行时临时文件也必须在 D 便携 `data\temp`，需要另行修改产品并重建 Release。D 盘 NTFS 卷元数据写入 592 件（`$LogFile` 409、`$Mft` 75、`$ConvertToNonresident` 108）单列，不是应用业务文件。A13 为开发自测 PASS（业务数据边界），不是独立审计；原始证据与清单见 [A13 证据说明](testing/reports/M6-assets/final-20261215-02/a13-admin/README.md)。

### 待用户确认事项

M5 的三类待决事项已于 2026-12-11 由用户全部确认，当前没有阻塞 M5 的待确认业务规则。

| 用户确认分组 | 事项 | 对应编号 | 决定与影响 |
|---|---|---|---|
| 1 | 备份方式、频率和轮转数量 | OPEN-001 | **已确认（DEC-041）：仅手动备份，保留最近 5 份；M5-03** |
| 2 | 备份恢复确认流程及过期数据处理 | OPEN-002、OPEN-003 | **已确认（DEC-042）：恢复前显式确认 + 自动保留当前库 + 恢复成功后立即清理；M5-03** |
| 3 | 三个月保留期限按自然月还是固定天数 | OPEN-007 | **已确认（DEC-039）：按日历月，到期日当天即视为到期；M5-02** |

内部状态：OPEN-004（上班时间默认值）与 OPEN-006（节假日/调休数据来源）已由用户 2026-12-07 确认，见 DEC-038 / DEC-037；OPEN-005（重复/周期任务）已由用户 2026-11-25 明确为第一版排除；OPEN-008（次级页面 UI 细节）沿用已确认 UI 设计系统，不属于阻塞性待确认项。

未确认事项不得由 AI 自行决定，也不得阻塞与其无关的已明确功能。

## 6. 2026-12-15 历史下一步（已被 2026-12-17 最终收口取代）

1. **当前（2026-12-15 最终收尾轮 + A13 收口轮）：** M6 开发自测与证据收口完成（含 A13 管理员 ProcMon），PR #28 保持 OPEN，等待独立最终审计和用户验收；独立审计与用户验收均尚未进行。AI 不合并 PR、不创建 GitHub Release、不宣布用户验收通过。
2. A13 已完成管理员 ProcMon 采集并进行证据收口；WorkManager 业务数据在 D，系统/第三方运行时和 WebView2 继承 TEMP 的瞬态文件、NTFS 元数据均已单列（见 [M6-REPORT.md](testing/reports/M6-REPORT.md) 第 4.3 节与 [A13 证据说明](testing/reports/M6-assets/final-20261215-02/a13-admin/README.md)）。若独立审计要求所有 WebView2 运行时临时文件也必须在 D，需另行产品修复并重建 Release。
3. A42（真实整机睡眠/唤醒）保持 NOT_VERIFIED；需要用户现场监护，不要求 RTC 自动唤醒，按 [M6-遗留人工验证步骤.md](release/M6-遗留人工验证步骤.md) 执行。
4. A36 历史验证入口覆盖矩阵已完成；仅 Debug 专属或历史证据覆盖的边界已在 [M6-REPORT.md](testing/reports/M6-REPORT.md) 明确标记，不得把 Debug 结果写成 Release 重跑。
5. M0-06 只读核验仍独立管理、尚未关闭；M0-06-SUP-01 独立代码审查记录不替代或关闭 M0-06。
6. 后续任何阶段仍按“独立审计、用户验收、用户明确合并授权”分别取得；不得合并 PR #28。

---

## 7. 进度口径

- 代码写完 ≠ 测试通过。
- 测试通过 ≠ 独立审计通过。
- 独立审计通过 ≠ 用户验收通过。
- **用户合并 PR ≠ 独立审计通过。** PR #13 的合并本身不构成 M0-06-SUP-01 的审计结论；本次独立代码审查记录另见报告第 11 节，且不关闭 M0-06 只读核验。
- **独立审计豁免 ≠ 独立审计通过。** T1-03 的审计门禁由用户豁免，不是审计通过。
- **独立审计通过 ≠ 允许合并。** T1-04 审计与验收均通过，仍须用户明确授权后才能进入 main。
- PR Open ≠ 已合并；分支上已有代码 ≠ main 已包含。
- 未取得用户决定的方案只能标记为建议或待确认。
- 所有状态变化必须同步更新 DEVELOPMENT_PLAN.md 和 STATUS.md，并保留历史证据。

**2026-12-15 历史结论（非当前状态）** M1～M4 已完成用户验收并合入 main；M5 第三轮最终独立审计通过，用户明确豁免单独手工验收并授权合并，PR #27 已合入 main `6d67d56d598475885770947be7715a92568cfdeb`。M6 在 `task/M6-01-portable-release` 完成最终收尾：最终 Release 便携/目录移动/故障路径、T1-04/M1-01 Release UI、A35、托盘/Toast/开机启动、原生文件对话框、DPI 100/125/150%、860×640、真实断网核心子集与后台提醒已完成；2026-12-15 最终收尾轮补齐 A10 真实断网 11 项全流程，完成 A36 历史入口矩阵，并同步 M0-06-SUP-01 独立代码审查记录；A13 管理员 ProcMon 采集 47/47 完成（业务数据在 D，系统/第三方运行时边界单列）。当时 M6 状态登记为「待独立审计」；独立审计和用户验收均未进行，PR #28 OPEN、未合并、未创建正式 Release。A42 当时保持 NOT_VERIFIED。M0-06 只读核验仍未关闭。


## 8. M4 第四轮最终独立复核与用户验收（2026-12-11）

- 最终产品代码/测试基线：`c67ec6f21aedb7a04aab39a416b70600f2a49746`；独立复核未修改产品代码或测试代码。
- 第四轮最终独立复核通过；Reports 23/23、Reports Migration 2/2、Workspace 325 passed / 0 failed / 2 ignored（33 个套件）；前端检查、构建、Rust fmt/check、Git diff check 均通过。
- 独立 Debug 真实 WebView2 E2E：83/83 PASS（first 45、refresh 9、cleaned 14、编排 15）；独立隔离根为 `D:\WorkManager-test-data\m4-independent-audit-c67ec6f-20261211`，汇总 JSON 重算一致，schema 13、migration 13、重复快照日期 0。
- 用户于 2026-12-11 明确确认 M4 用户验收通过，并授权合并 PR #25；PR #25 已于同日以 Merge Commit 合并至 main，合并提交 `bcf5cde069d334acf9f38a90e2d406c73e7afbd4`。
- M4 遗留边界不因验收而消失：Release 便携包、DPI、最小窗口仍未验证；P3 遗留项和第二轮 Red 日志缺口仍按 M4-REPORT 如实保留。
- M5 已在后续任务中启动（2026-12-11），见第 9 节；M4 的验收记录不因 M5 开工而变化。

## 9. M5 附件、清理与备份（2026-12-11，定向修复完成，等待独立审计）

- 分支 `task/M5-attachments-cleanup-backup`；开工基线 main `48f39f7474684194e1b58df2863e1fe0b6d2f3f8`（schema 13）；最终独立审计基线 HEAD `caa3c960e4fe60017d0f4149e3b41dfb52e72680`。
- 用户 2026-12-11 一次确认四项待决规则：OPEN-007 → DEC-039（按日历月，到期日当天即视为到期）；OPEN-001 → DEC-041（仅手动备份，保留 5 份）；OPEN-002/003 → DEC-042（恢复前显式确认 + 自动保留当前库 + 恢复成功后立即按保留规则清理）；清理执行口径 → DEC-040（预览 + 事务内复核 + 失败回滚 + 只删数据库记录）。
- 新增 migration `0014_attachments`（schema 13 → 14）与审计修复 migration `0015_focus_events_independent_retention`（schema 14 → 15，重建执行事件表、去掉工作事项级联外键并保留全部事件/write_order）；新增 Rust Core `attachments`、`maintenance`（保留清理 + SQLite 在线备份/轮转/恢复）；新增 11 个 typed IPC 和严格 Bridge；工作详情加入附件区域，设置页加入「数据清理」「数据备份与恢复」。
- 最终独立审计六项缺陷已定向修复（详见 [M5-REPORT.md](testing/reports/M5-REPORT.md) 第 10 节）：A01 状态历史按 `write_order` 判断最新状态；A02 执行事件独立一年保留、不随档案级联删除；A03 恢复状态持久化 + 启动自动装回恢复前副本；A04 恢复前副本在恢复完成前不被轮转删除；A05 一年边界改用到期业务日期次日零点；A06 恢复确认补齐数据丢失与保留规则披露。
- 修复后自测结果：`cargo test --workspace` **360 passed / 0 failed / 2 ignored**（38 个套件）；`npm run check` svelte-check **0 错误 / 0 警告** + Node 契约测试 **163 passed**；`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0。新增回归测试使用真实 SQLite 与真实文件系统；恢复中断使用独立子进程在四个阶段强制结束进程后验证启动自动恢复。
- 修复前阶段联测基线：`scripts/verify/verify-m5-ui.ps1` 真实 Debug WebView2 **142/142 PASS**，schema 14；证据 [M5-assets/e2e-20261211-134917](testing/reports/M5-assets/e2e-20261211-134917/)。**本轮修复后未重跑 Windows E2E、Release 便携包或真实断电/杀进程；E2E 脚本的 schema 期望已机械更新到 15，但未执行。**
- 联测发现并修复 `M5-ABANDONED-ENTRY-SNAPSHOT`：已放弃事项进入日没有计划/复盘/快照时清理返回 `cleanup-snapshot-missing`；修复为只有 `completed` 事项要求 entered_on 快照，新增回归测试并复验。修复前复现证据保留。
- 当前状态：**定向修复完成，等待独立审计。** PR [#27](https://github.com/shuaikun853-dev/work-kanban/pull/27) 保持 OPEN；未审计通过、未验收、未合并；修复后 Windows E2E、Release 便携包、DPI、最小窗口、原生选择器真实对话框、真实断电/杀进程和月末钳制边界等按 [M5-REPORT.md](testing/reports/M5-REPORT.md) 第 10.6 节披露为未验证。
