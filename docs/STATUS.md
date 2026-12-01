# WorkManager 开发状态

**更新日期** 2026-12-01（M0 已收口，PR #16 已合并）\
**开发计划：** [DEVELOPMENT_PLAN.md V3.1](development/DEVELOPMENT_PLAN.md)\
**当前里程碑** M1 — 完整工作事项管理，M1-01 待开始\
**总体状态** M0 已完成。T1-03、T1-04 均已合入 main，M0-06 只读核验已形成结论。下一项是 M1-01 工作事项查看与编辑。

---

## 1. 当前 Git 基线

| 分支/PR | 当前事实 | 状态 |
|---|---|---|
| main 的 M0 收口基线 | `5b2e19bfdaab1ad6540ff1ddc381698cd9b0678b` | [PR #16](https://github.com/shuaikun853-dev/work-kanban/pull/16) 的合并提交。main 已包含 Migration 0001～0004 |
| T1-03 | 已合并的 HEAD `dde939e86c4139e159f447f7b64407e48ea0602e` | 审计状态：**用户豁免**。用户于 2026-12-01 确认，将 2026-11-27 的豁免延伸至该提交。用户验收基线仍是 `7e317585`。豁免不是审计通过 |
| T1-04 | 已合并的 HEAD `56bb539762fd828dfd6fd7326bd1886b047b843b` | 第六轮独立审计和用户验收已完成。[PR #16](https://github.com/shuaikun853-dev/work-kanban/pull/16) 已合并为 `5b2e19bf` |
| T1-04 整合验证基线 | `d8a437cebfa82df93a6a9f64d07ea5b457b8a5a9` | 产品整合提交 `df7e8a4`。验证结果见 [M0-04-REPORT.md](testing/reports/M0-04-REPORT.md) |
| 开发理念/计划文档 | `docs/ai-development-principles` | PR #9 已合并进 main `9171fe35`。后续计划文字修订随具体任务分支提交 |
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
| T1-03 工作事项快速创建和待安排 | 用户验收通过，独立审计由用户豁免。PR #8 合入 `1f91b68` |
| T1-04 多项目独立副本创建 | 第六轮独立审计和用户验收通过。PR #16 合入 `5b2e19bf` |
| M0-05 开发理念、V1 计划与 Skill 规则 | PR #9 和 PR #14 已合入 main |

以上任务不重新开发。后续只在发现明确缺陷或新需求时定向修改。

## 3. M0 收口与核验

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
- 从 main `1f91b68` 建立的独立 PR 已由用户授权，复核后的 HEAD `56bb539` 随 [PR #16](https://github.com/shuaikun853-dev/work-kanban/pull/16) 合入 main `5b2e19bf`。

### M0-04：T1-03 与 T1-04 顺序整合

- **已完成。** PR #8 先合入 `1f91b68`，PR #16 再合入 `5b2e19bf`。
- 预验证基线为 `d8a437c`，产品整合提交为 `df7e8a4`。迁移 0004 回归 6 项通过，多项目批量创建与失败回滚 24 项通过。Windows UI、故障路径及既有项目回归见 [M0-04-REPORT.md](testing/reports/M0-04-REPORT.md)。
- PR #16 合并前的脱敏提交仅修正报告一行，现有程序与验证脚本继续使用上述回归证据。

### M0-06：T1-01 数据库初始化与异常保护只读核验

- **只读核验完成。** 2026-11-30 的初始结论见 [PR #11](https://github.com/shuaikun853-dev/work-kanban/pull/11)。Sidecar 异常保护和迁移并发重读补正已合入 PR #13。
- [PR #15 的 M0 收口核验记录](https://github.com/shuaikun853-dev/work-kanban/blob/b6485f6f9bf5ef17be23227963f0f5da157e9a4d/docs/testing/reports/M0-CLOSEOUT-2026-12-01.md#L34) 在基线 `7942461` 记录了数据库核验结论。对照 `5b2e19bf` 复核了 Migration 0001～0004 的登记及共享数据库迁移执行逻辑。
- 验证边界按原证据保留。符号链接为 NOT_VERIFIED，SUBST 盘符测试失败。补充修复任务的独立审计状态见下节。

### M0-06-SUP-01：T1-01 数据库 Sidecar 异常保护与 Migration 并发安全补正

- 代码已随 PR #13 由用户合并进 main `ab57bcf7d619e14f6404aeb6a27815335a85fee0`（2026-12-01）。实现提交 `a8ae975`，复核提交 `9df44d1`。
- 实现内容：正式数据库文件在打开 SQLite 前拒绝带 `FILE_ATTRIBUTE_REPARSE_POINT` 的非符号链接文件（`database-file-system-failed`）；Sidecar 使用 `symlink_metadata`，只有 `NotFound` 表示不存在，其余 I/O/权限错误、空文件删除失败均 fail-closed；每条 migration 在 `IMMEDIATE` 事务内重读 `user_version`，其他连接已提交的版本不再执行。目录 Junction 已实测；符号链接测试为 ignored / NOT_VERIFIED（本机 os error 1314），不是 PASS。
- **审计状态：待审计 / 待核实。** [M0-06-SUP-01-REPORT.md](testing/reports/M0-06-SUP-01-REPORT.md) 写明“第四轮补正后待审计、独立审计未进行”；PR #13 正文写明“独立审计尚未进行”，该 PR 无 review、无评论；PR #10 / PR #11 文档中也没有 M0-06-SUP-01 的审计 PASS 记录。**用户合并 PR #13 不等于独立审计通过**，本文件不把合并写成审计结论。
- 已知环境项：PR #13 记录 `cargo test --workspace` 在本机唯一失败为 `subst_drive_to_c_volume_is_detected_by_handle_volume_identity`（SUBST Q: 卷身份与 C: 不同），属环境问题；跳过该项的运行不能写成完整命令通过。

---

## 4. M0～M6 新计划状态

| 批次/任务 | 内容 | 当前状态 |
|---|---|---|
| M0-01 | T1-03 独立审计 | **用户豁免**（延伸至 `dde939e`）。用户验收 2026-11-27 通过。PR #8 已合并为 `1f91b68` |
| M0-02 | T1-04 第六轮补正后的独立审计 | **第六轮独立审计通过**（基线 `4bd69f1e`）；用户验收 2026-11-30 通过；复选框视觉观察项已披露并接受，不写成视觉复测通过 |
| M0-03 | P2-01 残留风险 | 用户于 2026-11-30 接受残留风险，合并门禁已豁免。不提交 GitHub Support 工单。服务端历史清理没有完成。DEC-035 记录在未合并的 PR #12，尚未进入 main |
| M0-04 | T1-03/T1-04 按顺序处理 PR 和合并 | **已完成。** PR #8 合入 `1f91b68`，PR #16 合入 `5b2e19bf` |
| M0-05 | PR #9 与 PR #14 的规则入库 | PR #9 合并于 `9171fe35`，PR #14 合并于 `7942461` |
| M0-06 | 核验 T1-01 已有数据库初始化和异常保护 | **已完成只读核验。** PR #15 留存核验报告，已对照 M0 收口基线 `5b2e19bf` 复核 |
| M0-06-SUP-01 | T1-01 Sidecar fail-closed 与 Migration 写锁内版本重读 | 代码已随用户合并的 PR #13 进入 main `ab57bcf`。**独立审计无记录在案的 PASS 证据，保留待审计 / 待核实**；合并不等于审计通过。不替代 M0-06 只读核验 |
| M1 | 完整工作事项管理 | 待开始，首项 M1-01 工作事项查看与编辑 |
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
4. **合并授权约束**各任务 PR 的合并须有相应用户授权。详见 [AGENTS.md](../AGENTS.md) 第 8.6 节。
5. **T1-04 复选框视觉观察项**归档冲突场景的自动化截图中复选框外观为空，用户已知悉并接受。视觉状态按原验收记录追踪。
6. **M0-06-SUP-01 独立审计状态**代码已在 main，独立审计待核实。是否补做审计由用户决定。

### 待用户确认事项

以下 5 类事项保持 OPEN，AI 不得自行决定；它们只阻塞依赖它们的任务，不阻塞其他已明确功能。

| 用户确认分组 | 待确认事项 | 对应编号 | 影响 |
|---|---|---|---|
| 1 | 备份方式、频率和轮转数量 | OPEN-001 | M5-03 |
| 2 | 备份恢复确认流程及过期数据处理 | OPEN-002、OPEN-003 | M5-03 |
| 3 | 上班时间默认值 | OPEN-004 | M3-04 |
| 4 | 中国大陆节假日、调休日历数据来源和更新机制 | OPEN-006 | M3-01/M3-03 |
| 5 | 三个月保留期限按自然月还是固定天数 | OPEN-007 | M5-02 |
| 待确认（新增） | 已放弃工作恢复后的具体状态和是否重新参与自动排序 | OPEN-012 | M1-02（开发前必须提交用户确认） |

内部状态：OPEN-005（重复/周期任务）已由用户 2026-11-25 明确为第一版排除，不在 V1 开发；OPEN-008（次级页面 UI 细节）沿用已确认 UI 设计系统，不属于阻塞性待确认项。

未确认事项不得由 AI 自行决定，也不得阻塞与其无关的已明确功能。

## 6. 下一步执行顺序

1. 从包含 PR #8 和 PR #16 的最新 main 开始 M1-01，复用现有工作事项、项目及多项目创建实现。
2. M1-02 与 M1-03 按 [开发计划第 7 节](development/DEVELOPMENT_PLAN.md#7-m1完整工作事项管理)推进。OPEN-012 在 M1-02 开发前由用户确认。

---

## 7. 进度口径

- 代码写完 ≠ 测试通过。
- 测试通过 ≠ 独立审计通过。
- 独立审计通过 ≠ 用户验收通过。
- **用户合并 PR ≠ 独立审计通过。** PR #13 的合并不构成 M0-06-SUP-01 的审计结论。
- **独立审计豁免 ≠ 独立审计通过。** T1-03 的审计门禁由用户豁免，不是审计通过。
- **独立审计、用户验收和合并授权分别记录。** T1-04 已完成上述流程，PR #16 已合入 main。
- PR Open ≠ 已合并；分支上已有代码 ≠ main 已包含。
- 未取得用户决定的方案只能标记为建议或待确认。
- 状态交接遵循 [AGENTS.md](../AGENTS.md) 第 8.3 节。状态表记录阶段摘要，开发计划记录路线、依赖和范围，测试报告留存证据。
