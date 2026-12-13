# WorkManager 开发计划书

**版本：** V3.2\
**制定日期：** 2026-11-25\
**计划状态：** V1 正式路线基线。main 已包含 M3 PR #24（合并提交 a07be52b73c44f37e6ab8904d71df129cd3bff40）和 M4 PR #25（合并提交 bcf5cde069d334acf9f38a90e2d406c73e7afbd4）；M3、M4 均已完成独立复核、用户验收并合入。M5 主体开发与定向修复已完成，第三轮最终独立审计于 2026-12-14 通过，当前进入用户验收；PR #27 保持 OPEN、未合并。M0 遗留事项仍按本计划状态表跟踪。\
**产品定位：** Windows 个人本地工作管理软件\
**开发方式：** DeepSeek Harness 负责实际代码实现、自测和提交；独立审计由独立审计对话负责；独立审计、用户验收和合并授权分别管理\
**最近修订：** 2026-12-14。M4 第四轮最终独立复核通过、用户验收通过，PR #25 已合并至 main（`bcf5cde069d334acf9f38a90e2d406c73e7afbd4`）；schema 保持 13。M5 已在分支 `task/M5-attachments-cleanup-backup` 完成主体开发与定向修复（schema 14 → 15）；第三轮最终独立审计通过，当前进入用户验收，PR #27 保持 OPEN、未合并。

---

## 1. 本次重制定的目标

本计划替代旧版按 T1～T6 阶段和大量细分任务推进的开发路线。新路线按完整业务能力组织，优先交付真正能日常使用的功能。

WorkManager 的目标是让我每天能够：

1. 创建工作事项并归属项目。
2. 清楚区分待安排、未开始、进行中、已完成和已放弃的工作。
3. 安排每天要做的工作，并查看未来 7 天计划。
4. 按重要程度和紧急程度管理全局优先级。
5. 明确当前正在处理哪项工作。
6. 切换工作时保留进度、问题和下一步。
7. 在下一个工作日复盘上一个工作日，准确记录做了什么、没做什么。
8. 自动生成日报，并按周、按月查看工作情况。
9. 使用中国大陆工作日历记录到岗时间，并准确判断上一个工作日。
10. 查询历史工作和进度，按自然周、自然月查看报表。
11. 管理附件路径、数据保留和备份恢复。
12. 通过系统托盘保持后台提醒，并按需设置开机启动。

**核心成功标准：真实、完整地记录工作，不丢失历史进度，不自动把未确认的工作算作完成。**

本计划是 WorkManager V1 的正式开发路线。用户 2026-11-25 最新确认的决策优先于本计划旧版本、旧文档、AI 建议和技术默认值。

## 2. 权威依据

本计划必须与以下文档保持一致：

- [产品需求 PRD](../requirements/PRD.md)
- [技术架构设计](../architecture/TECHNICAL_DESIGN.md)
- [用户决策记录](../decisions/DECISIONS.md)
- [AI Agent 开发规范](../../AGENTS.md)
- [开发理念与 AI Agent 强制规则](DEVELOPMENT_PHILOSOPHY.md)
- [开发任务提示词模板](DEVELOPMENT_TASK_TEMPLATE.md)
- [当前开发状态](../STATUS.md)
- [UI 设计规范](../design/UI-DESIGN-SPEC.md)

如果本计划与用户最新明确决定冲突，以用户最新决定为准，并先同步文档，不得自行选择更方便实现的规则。

## 3. 开发原则

1. **以现有代码为基础。** 不推倒重做，不重复实现已经实现的 T1-01、T1-02 能力，以及 T1-03、T1-04 已经实现但仍待独立审计的能力。
2. **先理解真实调用链。** 优先复用已有 Rust Core、数据库模型、Repository、Service、Tauri Commands、Bridge 和 Svelte 组件。
3. **最小完整实现。** 只做 PRD 和用户明确需要的功能，不为假设用户、未来需求或企业场景增加抽象、配置、依赖和复杂框架。
4. **按完整业务切片交付。** 每个任务尽量打通 UI、IPC、Core、数据库和必要验证，不把孤立页面或空接口当作交付。
5. **测试按风险实施。** 不追求测试数量或覆盖率数字；但事务、migration、路径安全、数据清理、备份恢复和防止数据丢失的关键逻辑必须验证。
6. **不牺牲数据安全。** 保留事务、migration 回滚、便携路径边界、附件原文件保护和明确错误处理。
7. **审计独立。** 开发者自测不等于独立审计；独立审计通过也不等于用户验收。
8. **不擅自扩大范围。** 未确认事项必须保持待确认或阻塞状态，不把助手建议写成用户决定。
9. **每次代码开发必须实际加载 Ponytail 和 Matt Pocock Implement Skill。** 具体要求以 AGENTS.md 和 DEVELOPMENT_PHILOSOPHY.md 为准。
10. **由 DeepSeek Harness 实际开发。** DeepSeek Harness 负责代码实现、自测和提交；ChatGPT 负责制定任务、审查证据、协调独立审计和跟踪状态，不擅自替代开发代理直接改写项目代码。
11. **以完整业务闭环作为交付单位。** 每个任务尽量打通 UI、IPC、Core、数据库和必要验证，不把孤立页面、空接口或半成品当作交付。
12. **独立审计由独立审计对话负责。** 开发代理不得自我审计；独立审计通过不等于用户验收，也不等于允许合并。
13. **不擅自合并任何 PR。** 任何 AI Agent 都不得自行合并 PR #8 或 PR #9，不得通过 Cherry-pick、替代 PR、强制推送、堆叠分支等方式绕过独立审计、用户验收和用户明确授权。

## 4. 现有代码基线与收口原则

### 4.1 已有并应保留的实现

| 已有能力 | 当前基础 | 后续处理 |
|---|---|---|
| Windows 桌面壳 | Tauri 2 + Svelte 5 | 复用 |
| 便携路径与 WebView2 目录 | Rust Core 已实现 | 复用，发布阶段补测 |
| SQLite 基础设施 | main `5b2e19bf` 含 Migration 0001～0004，以及已验收的初始化、完整性检查和异常保护。普通 SQLite | 复用。本任务只追加 0005 `work_link`。M0-06 仍是只读核验 |
| 项目管理 | T1-02 已验收并合并（基于 main 的 Migration 0001、0002） | 不重写 |
| 工作事项快速创建 | main 已含 T1-03 与 Migration 0003。审计状态仍是用户豁免，不是审计通过 | 复用，不重写创建 |
| 待安排列表 | main 已含 T1-03 待安排列表 | 本任务在列表上增加查看与编辑 |
| 多项目独立副本 | main `5b2e19bf`（PR #16）已含 Migration 0004。第六轮审计与 2026-11-30 验收不在本任务重做 | 复用 |

**数据库 Migration 基线与分支事实（2026-11-25 核验）：**

- main `ab57bcf7d619e14f6404aeb6a27815335a85fee0` 实际包含：`0001_initial_foundation.sql`、`0002_projects.sql`，以及 M0-06-SUP-01 的 Sidecar fail-closed、Migration `IMMEDIATE` 事务内重读 `user_version`、并发 Migration 保护和正式数据库文件 Reparse Point 检查。main 仍不包含 `0003_work_items.sql`。
- 本 T1-03 集成分支同时保留上述 main 侧数据库修复和 T1-03 的 `0003_work_items.sql`（schema version 3）。`0003` 在 PR #8 合并前仍不是 main 已有能力。
- T1-04 分支堆叠在整合前的 T1-03 上，包含 `0001～0004`；其中 `0004_work_item_creation_groups.sql`（以及 `0003`）同样属于尚未合并到 main 的分支能力。本次不修改 T1-04 分支。
- 不得把 “Schema V4” 或 Migration 0003/0004 描述成 main 已有能力。只有对应 PR 通过独立审计、用户验收和用户明确授权并实际合并后，才能描述为 main 已有能力。

T1-01 已实现并完成用户验收的数据库初始化、migration 执行与失败回滚、完整性检查和异常保护（基于 main 的 Migration 0001、0002），是后续所有阶段的基础设施。M0-06 只做只读核验，不重复开发；只有发现真实缺口时才单独提出补充任务。

### 4.2 当前 Git 事实

当前 main：`ab57bcf7d619e14f6404aeb6a27815335a85fee0`（PR #13 合并提交；其第一父提交是 PR #9 合并后的 `9171fe35a7e080097991f547efe37ff5a504257c`）。M0-06-SUP-01 的代码已进入该 main。下面保留 2026-11-25 的快照，不改写当时的记录。

截至 2026-11-25：

- main 基线：`018e851e8daf5835391a7b61caf881bc57c2ad42`。
- T1-03 分支：`task/T1-03-quick-create-pending`，HEAD `e8205cae22e98afce6480f5a5a0695543a61dee3`，PR #8 Open，未合并。
- T1-04 分支：`task/T1-04-multi-project-copies`，HEAD `4bd69f1e4c715410490496bc9fbe8e2a60623a0f`；从 T1-03 分支堆叠，较 T1-03 分支领先 14 个提交，较 main 领先 39 个提交；尚未创建指向 main 的 T1-04 PR。
- 开发理念文档分支：`docs/ai-development-principles`，PR #9 Open；本次 V3.1 计划、状态和 AI 入口更新一并纳入该 PR。

**重要（2026-11-25 当时的约束，保留为历史）：** T1-03、T1-04 当时尚未合并到 main。当时不能把分支描述成 main 已有能力，也不能在 PR #8 未处理前把 T1-04 整个堆叠分支直接作为独立 PR 合并到 main。

**2026-12-01 当前 Git 事实：** origin/main 为 `5b2e19bfdaab1ad6540ff1ddc381698cd9b0678b`，即 PR #16 的合并提交。PR #8 与 PR #16 均已合并。该 main 含 Migration 0001～0004。上方 2026-11-25 与 PR #13 的快照保留，不再当作当前 HEAD。M0-06 只读核验报告仍未进入 main。M0-06-SUP-01 仍是待审计，合并不等于审计通过。

**P2-01 事实（2026-11-30 起，不再是合并硬门禁）：**

- 服务端历史清理没有完成。旧提交 `2342828852abee43ab56610e7d1fa91a02310bfe` 及相关日志仍可能留在 GitHub 历史中。
- 用户于 2026-11-30 接受该残留风险，豁免 P2-01 合并门禁，并且不提交 GitHub Support 工单。2026-11-25 的方案 A 不再作为当前合并条件。
- PR #8 的合并条件是独立审计通过、用户验收通过和用户明确授权。审计通过本身不是授权。
- 不允许通过 Cherry-pick、创建替代 PR、强制推送或堆叠分支把 T1-03/T1-04 提前带入 main。
- DEC-035 的决策正文在未合并的 PR #12。本段只同步用户决定，不表示该提交已在 main。

### 4.3 旧任务编号处理

T1-01～T1-04 保留为历史实现和审计编号。后续新业务开发统一使用本计划的 M0～M6 / Mx-xx 编号。旧计划及当时的状态快照归档保留，不再作为新的任务拆分依据。历史版本：[V2.0 开发计划](archive/DEVELOPMENT_PLAN-V2.0-2026-11-24.md)；[2026-11-24 状态快照](archive/STATUS-2026-11-24.md)。

## 5. 新开发路线总览

| 批次 | 名称 | 核心交付 | 当前状态 |
|---|---|---|---|
| M0 | 现有代码收口 | T1-03、T1-04 整合与既有数据库只读核验 | 已完成，见 [STATUS.md](../STATUS.md) |
| M1 | 完整工作事项管理 | 工作字段与编辑、状态流转与历史、恢复已放弃事项、轻量子任务 | 已完成。[PR #18](https://github.com/shuaikun853-dev/work-kanban/pull/18)、[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19)、[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 已合入 main |
| M2 | 每日工作管理 | 全局优先级与置顶、每日计划、当前工作、进度记录、四个真实页面 | **已验收、已合并。** 复核基线 `2d69e608`，R2 修复 `ddaaede`，复核实测 `ad8725d`，用户验收 2026-12-07 通过；[PR #22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 合入 main `4ac65db`；schema 8 → 11 |
| M3 | 每日复盘与提醒 | 工作日历、到岗记录、逐项复盘、提醒、托盘后台与开机启动 | **R8 独立复核通过；2026-12-10 用户验收通过；PR #24 已合并 main**（合并提交 a07be52b73c44f37e6ab8904d71df129cd3bff40；schema 11 → 12；migration `0012_daily_review_and_calendar` 已进入 main；R8 时钟 16/16、隔离 97/97（含 E2E 82/82）、Toast 32/32；遗留边界见 STATUS.md / M3-REPORT.md；M4 已在后续任务中启动，状态见 M4 记录） |
| M4 | 历史查询与报表 | 四种维度查询、日报、周报、月报和统计口径 | **第四轮最终独立复核通过；2026-12-11 用户验收通过；已合并 main。** 分支 `task/M4-history-reports`，最终产品代码/测试基线 `c67ec6f`，合并提交 `bcf5cde069d334acf9f38a90e2d406c73e7afbd4`；schema 12 → 13，migration `0013_daily_report_snapshots`。独立门禁通过，Debug 真实 WebView2 E2E 83/83 PASS。证据见 [M4-REPORT.md](../testing/reports/M4-REPORT.md) 第 13 节 |
| M5 | 附件、清理与备份 | 附件路径、保留期清理、用户确认后的备份恢复 | **第三轮最终独立审计通过；用户验收进行中；PR #27 OPEN、未合并。** 分支 `task/M5-attachments-cleanup-backup`，PR [#27](https://github.com/shuaikun853-dev/work-kanban/pull/27) 保持 OPEN；开工基线 main `48f39f7`（schema 13），migration `0014_attachments`（schema 14）与 `0015_focus_events_independent_retention`（schema 15）；用户 2026-12-11 确认 DEC-039（日历月保留期）、DEC-041（手动备份 5 份）、DEC-042（恢复确认 + 恢复后立即清理）。逐项证据见 [M5-REPORT.md](../testing/reports/M5-REPORT.md) |
| M6 | 发布与最终验收 | 便携包、断网、D 盘审计、Windows 实机验收 | 未开始 |

---

## 6. M0：现有代码收口

**收口结果** T1-03 和 T1-04 已分别通过 PR #8、PR #16 进入 main。M0-06 的只读核验与补充任务的审计记录见 [STATUS.md](../STATUS.md)。

| 任务 | 内容 | 当前状态 | 完成条件 |
|---|---|---|---|
| M0-01 | T1-03 独立审计 | **用户豁免**，范围延伸至 `dde939e`。不是审计通过。PR #8 已合并为 `1f91b68` | 记录豁免范围、验收基线和合并提交 |
| M0-02 | T1-04 第六轮补正后的独立审计 | 第六轮独立审计通过，代码基线 `4bd69f1`。用户验收 2026-11-30 通过 | 审计和验收记录保持可追溯。复选框视觉观察项不写成视觉复测通过 |
| M0-03 | P2-01 残留风险 | 用户于 2026-11-30 接受残留风险，合并门禁已豁免。不提交 GitHub Support 工单。服务端历史清理没有完成。DEC-035 写在未合并的 PR #12，本计划不声称它已进入 main | 记录用户决定；不把未清理的历史写成已经删除 |
| M0-04 | T1-03/T1-04 按顺序处理 PR 和合并 | PR #8 已合并为 `1f91b68`。T1-04 已由用户合并为 PR #16（`5b2e19bf`）。本任务不重做该合并 | 合并已发生。M1-01 另开分支，合并仍须用户另行授权 |
| M0-05 | PR #9 开发理念、V1 开发计划和 Skill 规则入库 | PR #9 已合并到 main `9171fe35` | AGENTS、开发理念、任务模板、开发计划、STATUS 和各 AI 入口形成一致基线；后续文字修订随具体任务分支提交，不表示本任务重新打开 |
| M0-06 | 核验 T1-01 已有数据库初始化和异常保护 | 已形成只读核验结论，见 [PR #15](https://github.com/shuaikun853-dev/work-kanban/pull/15) | 核验范围见下方 M0-06 核验范围与完成条件 |
| M0-06-SUP-01 | T1-01 数据库 Sidecar 异常保护与 Migration 并发安全补正 | 代码已随用户合并的 PR #13 进入 main `ab57bcf`。审计状态仍是第四轮补正后待审计，本整合不把它写成独立审计通过或用户验收 | 正式数据库文件在打开 SQLite 前拒绝带 `FILE_ATTRIBUTE_REPARSE_POINT` 的非符号链接文件。Sidecar 重解析点规则保留。目录 Junction 已实测；符号链接因 os error 1314 为 ignored / NOT_VERIFIED，不是 PASS。不替代 M0-06 只读核验 |

**P2-01（用户 2026-11-30 决定；DEC-035 正文在未合并的 PR #12，此处只同步决定）：**

1. 用户接受 P2-01 残留风险。P2-01 不再是 PR #8 的合并阻断条件。
2. 不提交 GitHub Support 工单。服务端历史清理没有完成。
3. PR #8 已按用户确认的审计豁免、验收记录和合并授权合入 main `1f91b68`。
4. 不允许通过 Cherry-pick、创建替代 PR、强制推送或堆叠分支把 T1-03/T1-04 提前带入 main。
5. 本段不表示 DEC-035 已经存在于 main。

M0 阶段规则：

- **独立审计、用户验收和合并授权分开。** 审计通过不等于可以合并 PR #8。
- T1-03 的审计状态、P2-01 和用户验收状态不得与 T1-04 混写。
- T1-04 的开发自测结果不能替代独立审计。
- 不为了让分支尽快合并而跳过独立审计或用户验收。用户已于 2026-11-30 放弃服务端历史清理，不再把它作为合并条件。
- 不重新开发 T1-03/T1-04 已经实现的创建、待安排和多项目原子创建。
- M0 完成前，不启动 M1 的业务代码开发。用户于 2026-12-01 明确授权从 main `5b2e19bf` 开始 M1-01。该授权不关闭 M0-06 或 M0-06-SUP-01，也不授权合并 M1-01。

**M0-06 核验范围与完成条件（只读核验源代码与测试证据，不修改产品代码）：**

1. 核对 main 当前准确 HEAD。
2. 检查 T1-01 数据库初始化代码。
3. 检查 Migration 执行、事务和失败回滚。
4. 检查数据库完整性检查。
5. 检查数据库损坏、初始化失败等异常保护。
6. 核对对应自动化测试和历史独立审计报告。
7. 明确区分 T1-01 已经进入 main 的能力与 T1-03/T1-04 尚未合并的能力（包括 Migration 0001、0002 与分支 0003、0004 的边界）。
8. 形成可复核的核验结论。
9. 如果发现真实缺口，只单独提出补充任务，不在 M0-06 中直接修改代码。

M0-06-SUP-01 是独立补充修复，不是 M0-06 本身。M0-06 仍保持只读核验，不因本补充任务被标记为完成。

## 7. M1：完整工作事项管理

**目标：** 在现有 `work_items` 和 T1-03/T1-04 已实现能力上补齐日常管理，不重新实现创建、项目管理和多项目独立副本。

| 任务 | 内容 | 核心验收 |
|---|---|---|
| M1-01 | 工作事项字段与编辑 | 可查看和编辑标题、所属项目、重要程度 1～5、紧急程度 1～5、截止日期、描述、工作链接；复用现有 `work_items` 字段，只有确实缺失的字段才新增 migration。状态见 [STATUS.md](../STATUS.md)。 |
| M1-02 | 生命周期状态与状态变化历史 | 支持待安排、未开始、进行中、已完成、已放弃。只有用户明确确认才能完成或放弃。状态变化保留历史。按 OPEN-012，用户主动恢复后回到「待安排」，重新安排后参与自动排序，并追加一条恢复历史 |
| M1-03 | 轻量子任务 | 可添加、勾选/取消、删除和查看完成情况；子任务全部完成不得自动完成父工作事项 |

**M1-01 实现范围（2026-12-01）：** 分支 `task/M1-01-work-item-view-edit`，基线 main `5b2e19bf`。查看和编辑走现有待安排列表与保存命令。migration `0005_work_item_work_link` 只增加可空 `work_link`。2026-12-02 补正追加 schema 6 的可空 `source_project_id`，用于记住批量创建时的项目集合。同日第二轮补正代码提交 `fd66472e8d9b0326c8e46a6cccb14c2a3d6166b4` 把现用验证同步到 schema 6。状态流转、状态历史、子任务和每日看板未做。开发自测见 [M1-01-REPORT.md](../testing/reports/M1-01-REPORT.md)。独立复审与用户验收通过，PR #18 已合入 main `f9c852aa`。

**M1-02 实现范围（2026-12-02）：** 分支 `task/M1-02-work-item-lifecycle`，开工时远端 HEAD `40a43f5c`、main 基线 `f9c852aa`、schema 6。migration `0007_work_item_status_history` 追加只增不改的状态历史；完成、放弃和恢复在同一事务内更新状态并追加历史，恢复按 OPEN-012 回到待安排；编辑字段、跳过和未执行保持原状态；`participates_in_automatic_order` 只固定恢复后的排序参与条件，真正自动排序仍属 M2。新增按状态查询，使离开待安排的记录仍能在「今日工作 → 待安排」的状态筛选里找到并查看历史。轻量子任务、每日计划、当前工作和排序未做。开发自测见 [M1-02-REPORT.md](../testing/reports/M1-02-REPORT.md)。状态为开发自测通过，待独立审计；用户验收未做；PR 等待用户合并授权。

**M1-02 独立复核修复（2026-12-03）：** 审计基线 `16cfcd2535b8a7083631cd710c09c5a412d4e47e`；确认远端与工作区均无新提交后修复三项。A1 在未发布的 migration `0007` 内增加内部 `write_order`，历史按持久写入顺序读回，`occurred_at` 只用于展示；A2 在状态动作成功后立即用返回记录更新详情和按钮并并行刷新当前筛选列表，历史读取失败单独提示且可只重读历史；A3 让 `seed-m1-02-in-progress.py` 在连接 SQLite 前复用现有 `database` 原生路径守卫，并用 `mode=rw` 打开既有库。修复提交 `9849d0f`、`2f0941d`、`eb4b27b`。定向与回归结果见 [M1-02-REPORT.md](../testing/reports/M1-02-REPORT.md)：`cargo test --workspace` 203 passed / 0 failed / 2 ignored，专项 68 passed，Debug 三轮 E2E 68 项 PASS，A3 夹具测试 11 PASS / 1 SKIP（符号链接无权限，未验证）。状态为独立复核三项已修复、开发自测通过，待再次独立复核；用户验收未做；PR 等待用户合并授权。

**M1-02 重叠定向补正（2026-12-03）：** 开工基线 `151c34c2ed3ad21b8e1e02199f440ca67444f634`（远端分支 HEAD 与本地 worktree 一致，工作区干净）。只修复「重读历史」尚未返回时点击「恢复为待安排」的竞态：`EditWorkItemDialog.svelte` 在 `historyLoading` 期间禁用当前可见的完成、放弃、恢复按钮；`PendingWorkItemsView.svelte` 的 `submitStatus` 入口检查 `editHistoryLoading`，拦截同一事件循环内的状态操作。修复提交 `dad7cd13739a5cbd821537a06a25b859b503d24e`。Debug 验证脚本新增动作前历史响应捕获、IPC 传输层延迟旧历史响应、`transition_work_item` 调用计数和重读期间按钮检查。修复前基线 33 项检查记录 4 项预期失败（含 `restoreDisabled=false`、状态调用数 1、旧历史返回后显示「待安排 / abandoned」）；修复后首轮 39/39 PASS。详见 [M1-02-REPORT.md](../testing/reports/M1-02-REPORT.md)。随后通过独立复核和 78 项 Debug 实机辅助验收。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 已合入 main `9d4835cb9bfba584fc99e7b0a019b33f86ee3eaa`。

**M1-03 实现范围（2026-12-03）：** PR #19 仍为 OPEN，按任务说明从已独立复核并完成实机辅助验收的提交 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4` 创建独立分支 `task/M1-03-subtasks`，暂不提交指向 main 的 PR。migration `0008_subtasks` 追加简单清单表（`id`、`work_item_id`、`title`、`is_completed`、`sort_order`，随工作事项级联删除）。Core、typed IPC 和 Bridge 复用既有工作事项结构，提供列出、新增、勾选/取消和删除子任务；子任务全部完成不改变父事项生命周期状态，也不追加状态历史。详情对话框增加子任务清单、完成情况计数、新增输入和删除操作；子任务读取失败时禁止新增并提供「重读子任务」，不把空数组当成“没有子任务”。现用验证脚本 schema 期望统一到 8，新增 schema 7 升级夹具和 Debug 真实界面检查。详细逐项结果见 [M1-03-REPORT.md](../testing/reports/M1-03-REPORT.md)。

**M1-03 独立审计 A1～A3 补正（2026-12-03）：** 补正开工基线 `39ad5291b8b19e94d880e5d6ffa1e562c927dc40`，补正提交 `23077d8`，代码复核补强提交 `be78ac0`。A1 勾选/取消勾选/删除从界面经 Bridge、IPC 同时传递父事项 ID 和子任务 ID，Repository 在同一写事务内按两个 ID 匹配并沿用 `subtask-not-found`；A2 验收脚本要求输出目录已存在并通过现有原生路径守卫后才进入后续步骤；A3 在中文输入法 `isComposing` 期间不拦截回车。详见 [M1-03-REPORT.md](../testing/reports/M1-03-REPORT.md)。独立复核通过。2026-12-03 用户确认在 `ff8ad38` 验收通过。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 合入后完成整合复测，[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 已合入 main `c6ff0d8e378b9b69389276c16dac8fe9c90fac11`。

阶段验收：

- 能完整查看和编辑一项工作，字段与 PRD 一致。
- 工作状态只能按 PRD 和用户确认规则变化，状态变化有历史记录。
- “没做”“未执行”或跳过复盘不能改变工作事项整体状态。
- 已放弃事项按本节 OPEN-012 规则验收。
- 子任务只实现 PRD 需要的简单清单，不扩展成独立项目管理系统。
- 复用现有工作事项、项目和批量创建实现，不重复开发 T1-03/T1-04 能力。

## 8. M2：每日工作管理

**目标：** 实现软件最核心的日常工作台，直接服务每天的真实使用。 用户确认从 M2 起按整个阶段连续开发，子项自测后继续，阶段完成后统一独立审计。

| 任务 | 内容 | 核心验收 |
|---|---|---|
| M2-01 | 全局优先级与手动置顶 | 自动评分为重要程度 + 紧急程度；截止日期不参与自动评分；支持同时手动置顶多个工作；支持拖动调整置顶顺序；置顶跨天保留；完成后自动取消置顶；用户可以主动取消置顶；全局顺序与每日顺序分开保存 |
| M2-02 | 每日计划与未来 7 天 | 同一工作可以安排到多个日期；可查看今日工作和未来 7 天；每天独立调整顺序；每日排序不影响全局排序；计划数据持久化 |
| M2-03 | 当前工作、切换和暂时跳过 | 同时只能有一个当前工作；切换保留历史；暂时跳过不改变原工作状态；被跳过的工作进入待跟进（待补充进度），不丢失历史 |
| M2-04 | 工作进度记录 | 追加保存做了什么、当前进度、遇到的问题、解决方案、下一步准备做什么；旧记录不被覆盖；切换或跳过工作后可补录 |
| M2-05 | 四个真实业务页面 | 实现工作总览、今日工作、未来 7 天、待安排四个真实业务页面，使用真实数据；沿用已确认的紧凑 UI 原型。标题栏窗口控制移到右上角，常显最小化、最大化／还原和关闭图标，扩大点击区域及 WorkManager 标题字号 |

**M2-01～M2-05 实现范围（2026-12-04）：** 分支 `task/M2-daily-work-management`，开工基线 main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8），实测产品代码 HEAD `929d3ea`。追加 migration `0009_daily_work_management` 与 `0010_work_item_history_daily_events`（schema 8 → 10）；新增 Rust Core `daily_work` 领域（全局优先级/多个手动置顶/置顶顺序、多日期每日计划与独立顺序、标题/项目快照、唯一当前工作/切换/暂时跳过、追加式进度记录），完成/放弃在同一事务清置顶、清当前工作并记结束事件、解决待补充事件，恢复按 OPEN-012 回待安排；新增 10 个 typed IPC 与前端严格 Bridge；交付工作总览、今日工作、未来 7 天、待安排四个真实数据页面与右上角图标标题栏（DEC-036）。开发自测：`cargo test --workspace` 237 passed / 0 failed / 2 ignored，`npm run check`、`npm run build`、`cargo fmt --check`、`git diff --check` 退出码 0；Debug 真实 WebView2 阶段联测首轮 190 PASS、最小窗口 37 PASS、重启轮 41 PASS、数据库探针 71 PASS，2 个 SKIP 如实记录。**当时状态：开发自测通过，待独立审计；最终复核、验收与合并见 2026-12-07 变更记录。** 详见 [M2-REPORT.md](../testing/reports/M2-REPORT.md)。

阶段验收：

- 可以安排和调整今天及未来 7 天的工作。
- 工作总览、今日工作、未来 7 天和待安排页面使用真实数据，不展示虚构内容。
- 当前工作不会在待完成列表重复出现。
- 全局置顶规则完整：多个置顶、拖动顺序、跨天保留、完成后自动取消、手动取消。
- 切换/跳过后原工作状态和历史进度保持正确，被跳过工作可从待跟进恢复处理。
- 关闭并重新打开程序后，计划、当前工作、置顶顺序和进度记录仍然存在。

## 9. M3：每日复盘与提醒

**目标：** 按真实工作日历记录到岗，并在下一个工作日准确复盘上一个工作日。

| 任务 | 内容 | 核心验收 |
|---|---|---|
| M3-01 | 中国大陆工作日历与上个工作日计算 | 覆盖中国大陆法定节假日、官方调休工作日、周末加班和公司临时调整；支持用户手动覆盖，且手动设置优先级最高；数据来源按 DEC-037 的内置年度官方数据实现；只复盘上一个工作日；周一复盘周五；普通周末不产生独立复盘；公司安排的周末工作日必须能正确参与工作日计算 |
| M3-02 | 到岗记录 | 新增「我已到工位」按钮；实际到岗时间与计划上班时间必须分别保存，不能互相覆盖 |
| M3-03 | 逐项复盘与断点续接 | 每项工作支持已完成、有推进未完成、没做；支持计划外工作补录、昨天没有工作和整日跳过；未完成复盘优先恢复最早的未完成复盘；复盘不能擅自改变工作事项整体状态 |
| M3-04 | 复盘提醒 | 从用户设置的上班时间开始，每 5 分钟提醒一次；完成后停止；18:30 停止当天提醒；应用启动后发现待复盘补发一次提醒；电脑睡眠恢复后补发一次提醒；未完成复盘下一个工作日继续 |
| M3-05 | Windows 托盘与后台运行 | 点击窗口关闭按钮时隐藏到系统托盘；后台继续运行和提醒；用户主动退出才完全停止；支持用户设置开机启动；Windows Toast 默认关闭，只有用户主动授权后启用 |

阶段验收：

- 周一复盘上周五；普通周末不单独生成复盘；公司安排的周末工作日能正确参与工作日计算。
- 法定节假日、官方调休和用户手动覆盖的优先级正确，手动设置优先级最高。
- 实际到岗时间与计划上班时间分别保存，互不覆盖。
- 没做、无工作和跳过复盘都不改变工作事项生命周期状态。
- 未完成复盘优先恢复最早的未完成复盘，重启和跨工作日后进度不丢失。
- 提醒从用户设定上班时间开始、每 5 分钟一次、18:30 停止；应用启动和睡眠恢复各补发一次。
- 点击关闭按钮隐藏到托盘而不是退出；后台继续提醒；只有用户主动退出才完全停止。
- 上班时间默认值未确认前不得擅自硬编码。

**M3-01～M3-05 实现范围（2026-12-07）：** 分支 `task/M3-daily-review-reminders`，开工基线 main `e30998149227759c477fd65a473bc46b4a21c2b9`（schema 11）。用户 2026-12-07 确认 DEC-037（内置年度官方日历 + 手动覆盖最高优先级，不联网）与 DEC-038（不预填默认上班时间，计划与实际到岗分开保存）。追加 migration `0012_daily_review_and_calendar`（schema 11 → 12）：`calendar_days`、`attendance_records`、`daily_reviews`、`daily_review_items`、`reminder_state`，状态历史新增 `progressed`。新增 Rust Core `calendar` / `settings` / `daily_review` 领域（官方数据导入与手动覆盖、上个工作日、三态逐项复盘与断点续接、补录、无工作/整日跳过、到岗快照、5 分钟提醒策略），Tauri 托盘/关闭隐藏/开机启动/Toast 授权/后台调度，以及前端复盘面板与对话框、提醒横幅、工作日历页和设置项。**当时状态：开发自测与阶段联测中；独立审计、用户验收和合并未开始。** 详见 [M3-REPORT.md](../testing/reports/M3-REPORT.md)。

## 10. M4：历史查询与报表

**目标：** 能够回答过去做了什么、哪些工作有推进、哪些工作没有执行。

| 任务 | 内容 | 核心验收 |
|---|---|---|
| M4-01 | 历史查询 | 支持按工作事项、按项目、按日期、按状态查询历史工作和执行记录 |
| M4-02 | 日报 | 自动生成并保留日报；至少包含今日计划、已完成、有推进未完成、未执行、计划外工作、项目分布、简要进度和复盘状态 |
| M4-03 | 周报、月报和统计口径 | 按自然周和自然月统计；区分唯一工作事项数量、每日计划次数、每日实际执行次数和最终完成工作数量；不得把连续五天执行同一工作统计成五项工作 |

阶段验收：

- 按工作事项、项目、日期、状态四种维度都能查到真实历史。
- 复盘未完成或跳过时，日报明确标记“复盘未确认”。
- 周报按自然周、月报按自然月统计。
- 同一工作连续推进五天，工作事项数量为 1，每日计划次数和执行次数按实际记录，最终完成工作数量按唯一完成工作统计。
- 工作档案后续清理后，一年内的历史快照仍可查询。
- 不为个人使用场景增加没有明确需求的复杂图表和完成率。

**M4-01～M4-03 实现范围（2026-12-10）：** 分支 `task/M4-history-reports`，开工基线 main `6994c6106a5050be3a1b70c2c5efd51ac58b8425`（schema 12）。追加 migration `0013_daily_report_snapshots`（schema 12 → 13）：每个工作日期一行，`summary_json` 保存稳定事项 ID、当时的标题/项目、来源、执行结果、简要进度和下一步；快照表无外键，工作档案清理后仍可查询和统计。新增 Rust Core `reports` 领域（日报生成/合并与启动补齐、自然周/自然月聚合、四项统计口径、按事项/项目/日期/状态历史查询）；新增 4 个 typed IPC 和前端严格 Bridge；交付「历史记录」与「报告（日报/周报/月报）」两个真实页面。第一轮交付自测 A1～A5 62/62；第二轮定向修复后真实 WebView2 联测 80/80（首轮 42、P1 刷新 9、清理后 14、编排 15；原写 81 系汇总口径错误，已更正）；第三轮定向修复后真实 WebView2 连续两轮 **83/83 PASS**（首轮 45、P1 刷新 9、清理后 14、编排 15），`cargo test --workspace` **324 passed / 0 failed / 2 ignored**，reports 22、reports_migration 2。**当前状态：第一轮与第二轮独立审计均不通过，已按第二轮意见完成日报生命周期完成统计、E2E 检查器时序、汇总证据和 Red 证据缺口处理，待第三轮独立审计；用户验收和合并未开始。** 详见 [M4-REPORT.md](../testing/reports/M4-REPORT.md) 第 11 节。

## 11. M5：附件、数据清理与备份

**目标：** 管理程序内的附件路径和数据生命周期，保护用户原始文件及数据库。

| 任务 | 内容 | 核心验收 |
|---|---|---|
| M5-01 | 附件路径关联 | 只保存原始文件路径；不复制附件、不读取正文、不上传；通过系统默认程序打开；路径失效时允许重新选择；不删除旧文件 |
| M5-02 | 工作档案与历史数据清理 | 未完成和进行中工作长期保留；已完成、已放弃工作保留三个月；到期后清理工作档案、详细日志和附件路径关联；每日计划、复盘明细、执行日志和日报历史保留一年；原始附件文件绝对不能删除、移动、覆盖或重命名；三个月按日历月、到期日当天即到期（OPEN-007 已于 2026-12-11 确认为 DEC-039） |
| M5-03 | SQLite 备份与恢复 | 已确认（DEC-041 / DEC-042）：仅手动备份、保留 5 份；恢复前显式确认并自动保留当前库；恢复成功后立即按保留规则清理；使用一致性备份并进行真实恢复验证；旧备份不得让到期数据回到正常使用的库中 |

阶段验收：

- 附件只保存路径，不复制、不读取、不上传，打开方式和失效重选正确。
- 清理只删除数据库内允许删除的记录，不删除、移动、覆盖或重命名磁盘原始附件。
- 清理前可核对范围；清理失败回滚，不留下部分破坏状态。
- 未完成/进行中工作长期保留；已完成/已放弃按三个月处理；每日计划、复盘明细、执行日志和日报历史保留一年。
- 备份策略未确认前不启用自动备份，不声称已有可靠备份。
- 备份不得永久保留已过期数据而绕过清理规则。

**M5-01～M5-03 实现范围（2026-12-11）：** 分支 `task/M5-attachments-cleanup-backup`，开工基线 main `48f39f7474684194e1b58df2863e1fe0b6d2f3f8`（schema 13）。用户 2026-12-11 确认 OPEN-007（DEC-039 日历月）、OPEN-001（DEC-041 仅手动 + 5 份）、OPEN-002/003（DEC-042 恢复确认与立即清理）。追加 migration `0014_attachments`（schema 13 → 14，附件只存路径/展示名/关联，`ON DELETE CASCADE`）；新增 Rust Core `attachments` 与 `maintenance`（保留清理 + SQLite 在线备份/轮转/恢复）；新增 11 个 typed IPC 和严格 Bridge；工作详情加入附件区域，设置页加入「数据清理」和「数据备份与恢复」。**开发自测与阶段联测完成（自测通过，待独立审计）：** `cargo test --workspace` 352 passed / 0 failed / 2 ignored；前端检查 0 错误 0 警告 + 162 项 Bridge 测试；真实 Debug WebView2 E2E **142/142 PASS**（first 77、restart 16、rollback 5、rollback-retry 3、编排 41）；联测发现并修复 `M5-ABANDONED-ENTRY-SNAPSHOT`。详细证据见 [M5-REPORT.md](../testing/reports/M5-REPORT.md)。

**M5 最终独立审计定向修复（2026-12-11）：** 审计基线 HEAD `caa3c960e4fe60017d0f4149e3b41dfb52e72680`。按审计意见定向修复 M5-A01～A06：状态历史按 `write_order` 判断最新状态；新增 migration `0015_focus_events_independent_retention`（schema 14 → 15，执行事件独立一年保留、不随工作档案级联删除并保留原始事项 ID）；恢复状态持久化与启动自动装回恢复前副本；恢复完成前保护候选文件不被轮转删除；一年边界改为到期业务日期次日零点；恢复确认补齐数据丢失与保留规则披露。修复后 `cargo test --workspace` **360 passed / 0 failed / 2 ignored**（38 个套件），前端 0 错误 0 警告 + **163** 项 Bridge 测试；修复后未重跑 Windows E2E/Release/真实断电。当前状态：**定向修复完成，等待独立审计**；未验收、未合并。

## 12. M6：发布与最终验收

**目标：** 交付能够长期日常使用的 Windows 10 绿色便携版。

| 任务 | 内容 | 核心验收 |
|---|---|---|
| M6-01 | 绿色便携包与目录移动 | 支持 Windows 10；解压后双击 EXE 运行；默认 `D:\WorkManager`；移动整个目录后重新定位数据；数据库、缓存、日志、临时文件和 WebView2 数据均在 D 盘 |
| M6-02 | 断网运行与 D 盘写入审计 | 断网可完成核心功能流程，不上传个人工作数据；D 盘写入审计确认没有静默写入 C 盘 |
| M6-03 | 数据完整性、异常退出与 Migration 回滚 | 数据库完整性检查通过；异常退出可恢复；Migration 失败可回滚；数据清理完成；用户确认备份策略后验证备份恢复 |
| M6-04 | Windows 集成验收 | 托盘隐藏、后台提醒、用户主动退出、用户设置的开机启动、用户主动授权后的 Toast 全部按确认规则工作 |
| M6-05 | Windows 10 实机最终验收 | 在真实 Windows 10 机器上按 PRD 验收清单完成全流程验收；M0～M5 中纳入 V1 的任务全部完成独立审计和用户验收 |
| M6-06 | 发布记录 | 记录版本、commit、测试结果、已知限制和数据位置 |

最终发布门槛：

- M0～M5 中所有纳入 V1 的任务已完成独立审计和用户验收。
- 核心流程在 Windows 10 实机可用。
- 断网核心流程通过，不上传个人工作数据。
- D 盘便携路径和 WebView2 数据目录经过实机检查；已接受的 DEC-029 TOCTOU 风险必须如实说明，不得宣称已修复。
- 数据库完整性、Migration 失败回滚、异常退出恢复、数据清理和备份恢复（策略确认后）通过。
- 原始附件保护规则通过真实临时文件验证。
- 托盘、后台提醒、用户主动退出、用户设置的开机启动和用户主动授权后的 Toast 通过验收。
- 发布产物与 Git commit、测试报告和文档对应。

## 13. 任务依赖与执行顺序

1. **先完成 M0。** T1-03/T1-04 独立审计、用户验收、用户明确授权后的 PR 合并和分支整合完成，才以统一 main 为基线启动 M1。P2-01 门禁已豁免，但不得用 Cherry-pick、替代 PR、强制推送或堆叠分支推进合并。
2. **M1 → M2。** 工作事项的详情、状态、恢复规则和子任务模型稳定后，再做每日计划、置顶和当前工作。
3. **M2 → M3。** 复盘依赖每日计划、工作状态和进度记录。
4. **M3 → M4。** 日报、周报和月报依赖真实执行记录和工作日历。
5. **M1～M4 → M5。** 数据清理和备份必须建立在稳定的数据模型与历史快照上。
6. **M0～M5 → M6。** 最终发布统一验收。

未决事项只阻塞依赖它们的任务，不得成为提前开发无关功能的理由。

## 14. 尚待用户确认的事项

以下事项必须保持 OPEN，AI 不得自行作出决定；它们只阻塞依赖它们的任务，不得阻塞其他已明确功能。

| 用户确认分组 | 事项 | 对应编号 | 影响范围 | 未确认前的处理 |
|---|---|---|---|---|
| 1 | 备份方式、频率和轮转数量 | OPEN-001 | M5-03 | **已确认（2026-12-11，DEC-041）：仅手动备份，保留最近 5 份；不启用自动备份。** |
| 2 | 备份恢复确认流程及过期数据处理 | OPEN-002、OPEN-003 | M5-03 | **已确认（2026-12-11，DEC-042）：恢复前显式确认并自动保留当前库；恢复成功后立即按保留规则清理。** |
| 3 | 三个月保留期限按自然月还是固定天数 | OPEN-007 | M5-02 | **已确认（2026-12-11，DEC-039）：按日历月；状态发生日 + 3 个日历月，到期日当天即视为到期。** |

已由用户确认、不再阻塞开发的事项：

- OPEN-004（上班时间默认值）：**2026-12-07 确认（DEC-038）**——不预填默认时刻，首次使用必须由用户设置后提醒才生效。
- OPEN-006（中国大陆节假日/调休数据来源与更新机制）：**2026-12-07 确认（DEC-037）**——内置可追溯的年度官方数据文件 + 周历默认推断 + 用户手动覆盖最高优先级；不联网、不虚构。
- OPEN-001 / OPEN-002 / OPEN-003 / OPEN-007：**2026-12-11 确认（DEC-039 / DEC-041 / DEC-042）**——见上表；M5 全部业务规则已无待确认项。

内部状态说明：

- OPEN-005（重复工作/周期任务）：用户 2026-11-25 已明确第一版排除，不在 V1 开发；后续是否支持仍属未确认，不属于当前待决项。
- OPEN-008（次级页面 UI 细节）：核心页面布局、视觉方向和窗口标题栏已由 DEC-030、DEC-031、DEC-032 确认；次级页面在对应功能实现前沿用同一设计系统补充必要细节，不阻塞已明确功能。
- OPEN-012（已放弃事项恢复）于 2026-12-02 确认，见第 7 节 M1-02。

## 15. 第一版明确不开发的内容

以下内容属于用户 2026-11-25 明确的第一版排除项。除非用户以后明确提出，不在 V1 开发，也不为它们预留抽象层、配置项或数据库字段：

- 六位数字应用密码、应用锁屏、SQLCipher、DPAPI。
- 云端同步、账号体系、多用户协作、企业权限系统。
- 复杂插件系统、通用扩展框架。
- 重复工作和周期任务。
- 未经用户确认的截止日期提醒（截止日期只作为字段保存，不参与自动评分，不主动提醒）。
- 未经用户确认的单实例系统。
- 不必要的图表和完成率。
- 为未来假设需求预留的抽象框架。

**注意：** 开机启动已经是用户明确提出的需求（M3-05、M6-04），属于 V1 范围内的可选设置，不再作为“未经确认的功能”排除；Windows Toast 默认关闭，只有用户主动授权后启用。

## 16. 开发、审计和进度规则

- 新建任务说明和交给 DeepSeek Harness 的提示词必须使用 [开发任务提示词模板](DEVELOPMENT_TASK_TEMPLATE.md)。
- 每次代码任务开始前实际加载 Ponytail 和 Matt Pocock Implement Skill；按需加载 TDD、Bug 诊断或 Code Review Skill。
- 每项任务先确认当前分支、基线 commit、现有实现和允许修改范围。
- 每次只开发当前授权任务；完成后停止，不自动开始下一项。
- 测试以当前任务核心行为和真实风险为准，不追求测试数量。
- 每项代码任务提交独立分支和 PR，不直接推送 main。
- 开发自测、独立审计、用户验收分别记录；独立审计由独立审计对话负责。
- 审计发现问题时定向修复，不无故重复整轮开发或审计。
- **独立审计、用户验收和合并授权分开。** PR #8 合并必须同时满足独立审计、用户验收和用户明确授权。P2-01 门禁已豁免，服务端历史没有清理。
- **不擅自合并任何 PR。** 不允许 Cherry-pick、创建替代 PR、强制推送或堆叠分支绕过 PR #8；PR #9 也保持 OPEN 直到用户审查通过。
- 按[开发协作规范](../../AGENTS.md)第 8.3 节交接。本计划记录路线、依赖和范围变化，阶段摘要在 STATUS，逐项结果与证据由任务 PR 和对应报告追踪。
- 不得把助手建议、推测或技术默认值写成用户已确认决定。

## 17. 进度更新记录

### 2026-11-25：开发路线 V3.0 重制定

- 以当前实际代码和 PRD 为基础，将原 T1～T6 细分任务路线改为 M0～M6 业务交付批次。
- 明确 T1-03/T1-04 当前仍未合并、仍待独立审计，不把开发自测写成验收完成。
- 明确 M1 从现有工作事项模型扩展，不重复开发创建、项目管理和多项目原子创建。
- 明确备份、上班时间默认值、节假日来源和三个月清理边界仍待用户确认。
- 本计划通过 PR #9 提交审查；合并前不视为 main 已更新。

### 2026-11-25：按用户最新确认统一 V1 路线与合并门禁（V3.1）

- 按用户 2026-11-25 确认的 M0～M6 正式计划补全各阶段功能要求：M1 增加工作链接、状态历史、已放弃恢复规则确认和轻量子任务；M2 补全全局置顶完整规则、多日期计划、当前工作待跟进和四个真实页面；M3 补全工作日历、到岗记录、逐项复盘、提醒和 Windows 托盘/后台/开机启动；M4 补全四种查询维度、日报字段和四个统计口径；M5 补全附件、清理和备份边界；M6 补全最终验收项。
- 明确 P2-01 是 PR #8 的正式合并阻断条件（方案 A）：GitHub Support 服务端历史清理和旧 SHA/9 个原始命令日志复核完成前，PR #8 保持 OPEN；独立审计与合并门禁分开管理；禁止 Cherry-pick、替代 PR、强制推送或堆叠分支绕过。
- 修正旧计划与用户新决策冲突的内容：开机启动属于已确认需求；单实例和未经确认的截止日期提醒不纳入 V1；已放弃恢复的具体状态规则保持 OPEN-012，在 M1-02 开发前提交用户确认。
- 第一版明确排除项、尚待用户确认事项（5 项 + OPEN-012）和各 AI 入口指向统一为本计划、AGENTS 和开发理念。
- 本次修订通过 PR #9 提交；本任务不合并任何 PR，M1 仍未启动。

### 2026-11-30：M0-06-SUP-01 数据库 Sidecar 与 Migration 并发补正进入待审计

- 基线为 origin/main `9171fe35a7e080097991f547efe37ff5a504257c`。独立分支 `task/M0-06-t101-db-hardening`。
- Sidecar 检查只把 `NotFound` 当作文件不存在；权限和其他 I/O 错误、空文件删除失败都停止创建或安装。非空 WAL/journal 仍原样保留。
- Migration 在 `IMMEDIATE` 写事务内重读 `user_version`。其他连接已提交的版本不再执行，尚未执行的版本仍按顺序执行。
- 状态为待审计。开发自测不等于独立审计或用户验收。未合并 PR，未启动 M0-04 或 M1。

### 2026-11-30：M0-06-SUP-01 第二轮审计补正，并同步 P2-01 豁免

- 正式数据库路径上的孤立 SHM 清理不再忽略删除失败和元数据错误。非空 WAL、journal 仍不删除。
- Sidecar 检查改为 `symlink_metadata`。符号链接和非普通文件 fail-closed。本机创建符号链接返回 os error 1314，该项记为 NOT_VERIFIED，不是 PASS。
- 同一进程的两个连接测试保留，并标明它不是跨进程测试。另有两个操作系统进程的 Migration 测试：后一个进程在 SQLite 写锁竞争后跳过已提交版本，并执行下一条。
- 按用户 2026-11-30 决定写明 P2-01 门禁已豁免、不提交 GitHub Support 工单、服务端历史未清理。PR #8 仍要独立审计、用户验收和用户明确授权。DEC-035 仍在未合并的 PR #12，不写成已经进入 main。

### 2026-11-30：M0-06-SUP-01 第三轮审计补正

- Sidecar 在 `symlink_metadata` 之外检查 `FILE_ATTRIBUTE_REPARSE_POINT`（0x0400）。该属性存在时立即 fail-closed，包括 `is_symlink()` 为 false 的文件型重解析点。符号链接和非普通文件仍然拒绝。不跟随、不删除重解析点指向的外部对象。
- 属性位判断有单元测试。普通文件不会被该属性位误拒绝。真实文件系统使用不需要 `SeCreateSymbolicLinkPrivilege` 的目录 Junction：初始化失败，正式数据库不存在，外部目标保持不变。
- 需要特权的符号链接测试改为 `ignored`。本机 `--ignored` 仍因 os error 1314 得到 `NOT_VERIFIED`，不是 PASS。
- 当前仍然生效的计划文字不再把 P2-01 写成合并硬门禁，也不再要求已经放弃的服务端历史清理。2026-11-25 的方案 A 记录保留在上面的历史条目中。
- 状态为第三轮补正后待审计。开发自测不等于独立审计或用户验收。未合并 PR，未启动 M0-04 或 M1。

### 2026-12-01：M0-06-SUP-01 第四轮审计补正

- 正式数据库文件的 `inspect_existing_database()` 在 `symlink_metadata` 上读取 `file_attributes()`。非符号链接且 `is_file()` 为 true、同时带 `FILE_ATTRIBUTE_REPARSE_POINT`（0x0400）时，返回 `database-file-system-failed`，不打开 SQLite，不创建正式库，不修改外部目标。
- 该属性组合 `0x0020 | 0x0400`、`is_symlink=false`、`is_file=true` 由生产代码使用的纯判断函数测试。本机没有创建出这种文件型重解析点，这项不是真实 NTFS 集成测试。普通文件、目录、不存在和元数据失败仍按原语义用真实文件或既有受控注入覆盖。符号链接测试继续是 ignored / NOT_VERIFIED。
- `AGENTS.md` 8.6、开发理念第 8 节、任务模板、README 和 DEC-033 的当前口径改为 2026-11-30 的规则：P2-01 历史风险仍在，服务端历史未清理，也不再是 PR #8 的硬性合并条件。2026-11-25 方案 A 保留并标明已被取代。DEC-035 仍只在未合并的 PR #12。
- 状态为第四轮补正后待审计。开发自测不等于独立审计或用户验收。未合并 PR，未启动第五轮、M0-04 或 M1。

### 2026-12-01：把 origin/main（PR #13）整合进 T1-03

- 以普通 merge commit 将 `origin/main` `ab57bcf7d619e14f6404aeb6a27815335a85fee0` 合并进 `task/T1-03-quick-create-pending`（整合前 HEAD `65aa43025c3732605109bfdf3e3dc506f498d06c`）。不 rebase，不压缩历史。
- `migrations.rs` 同时保留 main 的 Sidecar fail-closed、`IMMEDIATE` 事务内重读 `user_version`、并发 Migration 保护和正式数据库文件 Reparse Point 检查，以及 T1-03 的 `LATEST_SCHEMA_VERSION = 3` 和 `0003_work_items`。没有用任一侧整文件覆盖。
- T1-03 仍是第六轮定向补正后等待独立审计。不把该状态写成独立审计通过或用户验收。
- P2-01 服务端历史没有清理，也不是 PR #8 的硬性合并条件。PR #8 保持 OPEN，本任务不合并它，不修改 T1-04 分支，不启动 M1。

### 2026-12-01：M0-04 把 T1-04 合并到包含最新 main 的 T1-03 基线并记录验证

- 分支 `task/M0-04-t104-integration`，整合提交 `df7e8a4`。基线是已包含 main `ab57bcf` 的 T1-03 `dde939e`，以 `--no-ff` 合并 T1-04 `ed414cb`。未 rebase，未 cherry-pick，未强制推送。
- 路径清理断言改为同时要求 `sandbox.identityVerified`、`tree.scannedBeforeLinkDelete`、`tree.noResidualReparsePoint`、`sandbox.identityReVerified`。`test-t1-04-path.py` 在该修改（15:39:29）之后重跑，日志时间 15:55:24，58 checks / 0 FAIL / 1 SKIP。
- Release EXE SHA-256 `DAABCEDC312935E5BCB7D2257C7CB9973EEB539965EBFC9898D7B4C3B5DB55D5`，10,464,768 字节。T1-04 UI、Release 故障路径和 T1-02 UI 回归在该产物上通过。细节、沿用结果和未重跑项见 `docs/testing/reports/M0-04-REPORT.md`。
- 2 个 ignored 测试不是 PASS。已披露的复选框视觉观察项不因自动化通过而关闭。未创建 PR，未合并 PR #8，未启动 M1。

### 2026-12-01：PR #8 合并，T1-04 独立 PR 等待授权

- 用户确认将 2026-11-27 的独立审计豁免延伸至 `dde939e86c4139e159f447f7b64407e48ea0602e`。审计状态为「用户豁免」，不是审计通过。
- 合并时该 HEAD 未变化。PR #8 合并提交是 `1f91b68e4a28938bed6a56bf264fd6fa6c3a4adf`。
- 从该 main 以 `--no-ff` 合并 `d8a437c`。相对 main 的差异是 Migration 0004、多项目批量创建、失败回滚和对应测试、脚本、证据。`AGENTS.md` 与 main 相同。`migrations.rs` blob `0e8624ccd0ce884c98a05e9f14a6110e936cb847` 与已测整合提交 `df7e8a4` 相同。
- 2026-12-01 在该 blob 上的结果继续有效：`creation_groups_migration` 6 passed，`work_item_copies` 24 passed，退出码 0。路径与 Release UI 沿用 `docs/testing/reports/M0-04-REPORT.md`。
- T1-04 PR 等待用户审查和授权。本轮不合并，不启动 M1。

### 2026-12-01：M1-01 工作事项查看与编辑进入待审计

- 用户授权从最新 main `5b2e19bfdaab1ad6540ff1ddc381698cd9b0678b`（PR #16 合并提交）开始 M1-01。PR #8 与 PR #16 均已合并。该授权不关闭 M0-06 或 M0-06-SUP-01，也不授权合并本 PR。
- 独立分支 `task/M1-01-work-item-view-edit`。复用待安排列表、表单和保存链路，支持查看和编辑标题、所属项目、重要程度、紧急程度、截止日期、描述和工作链接。
- 基线 schema 到 0004，仍没有 `work_link`。本任务只追加 migration `0005_work_item_work_link`。旧行升级后该列为 NULL，其余列保持原值。
- 状态流转、状态历史、子任务和每日看板未实现。快速创建仍只收集标题和项目。
- 开发自测后状态为待审计。证据、命令和 A1～A3 结果见 `docs/testing/reports/M1-01-REPORT.md`。

### 2026-12-02：M1-01 补正批量重试身份、UI 隔离和查看保存状态

- 审计基线 `47751344f8cb7eb115245f29ffeaa2a41f4af531`。补正提交 `7c74200038de235b2a5dc297b959441ec11bbe8c`。状态仍是待审计，不是验收完成。
- 批量重试按创建时的 `requestId`、标题和 `source_project_id` 判断。改标题、改派项目、清空归属后，原请求返回原批次和原副本，副本数量不变。不同原始参数仍返回 `work-item-create-request-conflict`。
- schema 6 追加可空 `source_project_id`。未改项目的 schema 5 批次升级后仍可重试。升级前已改派或已清空的旧行不能还原创建时的项目，原请求冲突，不新增副本。
- 查看和保存接受 `pending`、`not_started`、`in_progress`、`completed`、`abandoned`。创建和待安排列表仍只接受 `pending`。没有做状态流转。
- M1-01 UI 脚本在写文件前使用 `guard-t1-04-path.ps1`，创建测试数据前确认 Debug 实例和隔离数据库。越界或无法确认时退出码 2。首轮 42 项 PASS，重启轮 13 项 PASS，两份 JSON 分开保存。
- 历史 T1-02、T1-04 和 Release UI 脚本仍把 schema 期望写成 5。这次没有改它们，也没有重跑。
- 未合并 PR #18。合并仍须用户另行授权。

### 2026-12-02：M1-01 第二轮补正，现用验证同步到 schema 6

- 复审基线 `6fd10a716d610bf7a44bd656fd481e45bcc7b3a8`。代码提交 `fd66472e8d9b0326c8e46a6cccb14c2a3d6166b4`。状态仍是待审计，不是验收完成。
- 正式升级基线是 schema 4 → 6。现用启动和冷重启检查改为期望 schema 6 以及 `0001_initial_foundation` 至 `0006_creation_group_source_project`。schema 3 的升级和回滚夹具保持原版本。
- schema 5 只改派、未清空后再升级，会把新项目回填成创建时项目。原请求稳定冲突并保留原数据。若重试使用的是回填后的项目集合，仍可能命中；这是继续支持这批旧测试库的边界，不是升级失败。
- 截图写入前确认隔离目录和 PNG 目标。`evidence-file` 仍只接受 JSON。首轮和重启轮 JSON 仍分开保存。
- 便携验证、Release 诊断页、T1-02 和收紧待安排行选择器后的 T1-04 实跑退出码都是 0。命令和结果见 `docs/testing/reports/M1-01-REPORT.md`。
- 未合并 PR #18。合并仍须用户另行授权。

### 2026-12-02：M1-02 状态流转与历史开发自测完成，待独立审计

- 开工基线：远端分支 HEAD `40a43f5c`（记录 OPEN-012 已确认），main `f9c852aa`，schema 6。实现提交 `e6cdfd9ee0fca9225c5cc2d43d4a1383d02d877a`，分支 `task/M1-02-work-item-lifecycle`，PR [#19](https://github.com/shuaikun853-dev/work-kanban/pull/19)。
- migration `0007_work_item_status_history` 追加只增不改的状态历史（旧状态、新状态、时间、事件类型）。完成和放弃只由用户明确动作触发；恢复只接受已放弃并回到待安排，保留原放弃记录；编辑字段、跳过和未执行保持原状态。
- 状态更新与历史新增在同一事务内提交；历史写入失败时状态回滚，重启后读回成功提交的状态和历史。schema 6 旧库升级保留原数据，不补写历史。
- 「今日工作 → 待安排」增加按状态筛选，离开待安排的记录仍能在应用里找到并查看历史；详情增加只读历史列表和完成/放弃/恢复按钮。批量创建副本流转后重试原请求仍返回原批次、原副本 ID 和已保存状态；Bridge 的待安排列表仍只接受 `pending`。
- 验证：`cargo test --workspace` 202 passed / 0 failed / 2 ignored；`npm run check`、`npm run build` 与 Debug 构建退出码 0；Debug 真实界面三轮 E2E 共 60 项 PASS。证据见 `docs/testing/reports/M1-02-REPORT.md`。
- 未重跑 Release 便携验证和 T1-02/T1-04 Release UI 端到端；现用脚本 schema 期望已同步到 7。独立审计未做，用户验收未做。PR 等待用户合并授权。

### 2026-12-03：M1-02 独立复核三项修复并完成开发自测

- 审计基线：远端分支 HEAD `16cfcd2535b8a7083631cd710c09c5a412d4e47e`，与本地 worktree 一致、工作区干净；main `f9c852aa`，schema 6。确认没有新提交后从三项复核问题继续。
- A1：`0007_work_item_status_history` 增加内部 `write_order INTEGER PRIMARY KEY`，历史查询按持久写入顺序读回，`occurred_at` 继续用于展示；同一毫秒先放弃再恢复不再因随机 UUID 排序颠倒。修复提交 `9849d0fd1a024a880bbc4e3b56bb02088d4093cc`。
- A2：`transition_work_item` 成功后立即用返回记录更新详情状态和可用按钮，并刷新当前筛选列表；历史查询单独处理，失败时明确显示状态已保存、历史可重读并提供只重读历史的按钮。修复提交 `2f0941d362ff2c0bb314ec80488e37dbe0068197`。
- A3：`seed-m1-02-in-progress.py` 在连接 SQLite 前把原始绝对路径交给现有 `database` 原生守卫（含 sidecar），通过后用 `mode=rw` 打开既有测试库；新增 `test-m1-02-seed-guard.py`。修复提交 `eb4b27b6f8fb06507d48735896bbd8b4b2157159`。
- 验证：`cargo test --workspace` 203 passed / 0 failed / 2 ignored；生命周期/迁移/批量专项 68 passed；`npm run check`、`npm run build`、Debug 构建退出码 0；Debug 真实界面三轮 E2E 29/27/12，共 68 项 PASS；A3 定向测试 11 PASS / 0 FAIL / 1 SKIP（目录符号链接 `WinError 1314`，未验证）。证据见 [M1-02-REPORT.md](../testing/reports/M1-02-REPORT.md)。
- 未重跑 Release 便携验证和 T1-02/T1-04 Release UI 端到端。独立复核三项已修复、开发自测通过，待再次独立复核；用户验收未做；PR [#19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 等待用户合并授权，未合并。

### 2026-12-03：M1-02 重读历史与状态操作重叠定向补正

- 开工核对：远端 `origin/task/M1-02-work-item-lifecycle` 与本地 worktree 均为 `151c34c2ed3ad21b8e1e02199f440ca67444f634`，工作区干净；main `f9c852aa`，schema 7（分支上未发布 migration 0007）。从上一轮尚未解决的「重读历史」与状态操作重叠问题继续。
- 问题：历史读取失败后点击「重读历史」，在读取返回前点击「恢复为待安排」可发起真实状态变更；晚到的旧历史响应会覆盖刚显示的两条历史，详情只剩「放弃」。
- 修复：对话框在 `historyLoading` 期间禁用完成/放弃/恢复按钮；`submitStatus` 入口增加 `editHistoryLoading` 判断。修复提交 `dad7cd13739a5cbd821537a06a25b859b503d24e`。只改前端两个组件和 Debug 验证脚本，不涉及 Rust、Bridge、DTO、数据库或 migration。
- 定向验证：同一 Debug 故障注入脚本先在修复前基线上复现（33 项检查，`overlap.restoreDisabledDuringHistoryRead`、`overlap.guardedStatusEntryBlocksDuringHistoryRead`、`overlap.historyAfterReturn` 等失败），修复后首轮 39/39 PASS；`npm run check`、`npm run build`、Debug 构建退出码 0。证据见 [M1-02-REPORT.md](../testing/reports/M1-02-REPORT.md)。
- 未重跑重启轮/再次重启轮、Release 便携验证和 T1-02/T1-04 Release UI 端到端。开发自测通过，待再次独立复核；用户验收未做；PR #19 等待用户合并授权，未合并。

### 2026-12-03：M1-03 轻量子任务开发自测完成，待独立审计

- 开工核对：PR #19 仍为 OPEN，远端 HEAD 为已复核提交 `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4`；按任务说明从该提交创建 `task/M1-03-subtasks`，不把 M1-02 改动并入本任务结论。实现提交 `37f7538`。
- migration `0008_subtasks` 追加简单清单表，schema 7 → 8。Core 新增 `Subtask`、列表/新增/勾选/删除服务与稳定错误码；Tauri typed IPC 与 Bridge 严格 4 字段 DTO 校验；详情增加子任务清单、完成情况计数、新增与删除。
- 子任务全部勾选不改变父事项状态、更新时间或状态历史；多项目副本按 `work_item_id` 独立；删除工作事项时子任务随外键级联删除。子任务读取失败时禁止新增并提供重读，不把空数组当成“没有子任务”。
- 现用验证脚本 schema 期望同步到 8，新增 `seed-m1-03-schema7.py` 与 `inspect-m1-03-ui.mjs`。Debug 真实界面首轮 52/52、重启轮 23/23 PASS；`cargo test --workspace` 211 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、Debug 构建退出码 0。
- 未重跑 Release 便携验证和 T1-02/T1-04 Release UI 端到端。开发自测通过，待独立审计；用户验收未做；PR #19 合并后需把 M1-03 同步到最新 main、复测受影响路径，再提交只含 M1-03 改动的独立 PR。合并另行授权。

### 2026-12-04：M2 每日工作管理开发自测完成，待独立审计

- 开工核对：远端 main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8，M1 已合入），工作区干净；从最新 main 建立 `task/M2-daily-work-management`。实际加载 Ponytail full（`ebd8654`）与 Matt Pocock Implement（`1f8d61c`）。
- 交付 M2-01～M2-05 完整闭环：schema 10（`pinned_rank`、每日计划与标题/项目快照、当前工作单行指针、切换/跳过/结束事件、追加式进度记录、历史 planned/started）；全局优先级与多个手动置顶/拖动顺序/完成清置顶、多日期计划与独立顺序、唯一当前工作/切换/暂时跳过/待跟进、追加式进度记录；工作总览、今日工作、未来 7 天、待安排四个真实数据页面；标题栏按 DEC-036 移到右上角并调大标题。
- 验证：`cargo test --workspace` 237 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0。Debug 真实 WebView2 阶段联测（schema 8 隔离基线）：首轮 190 PASS、最小窗口 37 PASS、重启轮 41 PASS、数据库只读探针 71 PASS，两次真实关闭退出码 0，2 个 SKIP 已如实记录。详见 [M2-REPORT.md](../testing/reports/M2-REPORT.md) 与 `docs/testing/reports/M2-assets/e2e-20261204-001253/`。
- 未重跑 Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端；真实鼠标拖动建议用户验收确认；最小窗口进度对话框需滚动观察项已记录。状态为**待独立审计**；用户验收未做；M2 PR 未合并；M3 不开始。

### 2026-12-04：M2 独立审计六项修复自测完成，待独立复核

- 审计基线 `5f8e91cbe275ee5df44616ab3b2d69d1a0469465`。六项修复：恢复后只激活本次选择的日期；共享工作区旧读取时序保护 + 跳过携带当前事项 ID 且事务内核验；完成/放弃后仍可从待跟进补录（进度与解决事件同事务）；现用验证脚本同步 schema 10 与完整迁移清单（历史升级夹具保持原版本）；关闭兜底只操作本轮隔离实例（CDP 前核对 Debug 与隔离库身份）；验收证据 exe 路径改仓库相对并修正生成代码。
- 修复产品代码 `ed29cf6`，验证脚本与 E2E `08885ee`；未新增 migration（schema 保持 10），未新增运行时依赖。验证：`cargo test --workspace` 243 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0；Debug 真实 WebView2 E2E 首轮 266 PASS、最小窗口 37 PASS、重启轮 41 PASS、数据库探针 75 PASS，关闭退出码 0/0；关闭隔离专项 29/29 PASS。证据 `docs/testing/reports/M2-assets/e2e-20261204-080622/`，详见 [M2-REPORT.md](../testing/reports/M2-REPORT.md) 第 9 节。
- 状态：**待独立复核**；用户验收未做；M2 PR 未合并；M3 不开始。Release 仍未验证。

### 2026-12-07：M2 独立复核、用户验收与合并收口

- 独立复核在 `2d69e608cf5465db0aa5c79870314d2a07b3bf2b` 上完成：R1、R3、R4 通过；R2 发现阻塞 B1——先发出的写请求若晚执行，界面保留后发操作而数据库被旧操作改写，A17 曾用测试专用 IPC 回写数据库后才断言一致。
- 修复提交 `ddaaede90c7e9aebcf3eb54b6b4e6aa917af5e80`：共享 workspace store 的写命令串行化，后发命令等前一个写命令结束后才调用 IPC，保证提交顺序等于用户操作顺序；A17 改为“B 在途、C 排队，释放 B 后 C 才发送”的真实时序，取消测试回写。未修改 Rust Core、DTO、IPC 或 migration，未新增依赖。
- 复核提交 `ad8725da19b11cde625899b89370a02ee5dbe549` 上 R1～R4 全部通过。修复后实测：`cargo test --workspace` 245 passed / 0 failed / 2 ignored；`npm run check` 0/0；`npm run build` 退出码 0；Debug 真实 WebView2 E2E 首轮 **338 PASS**（A17 30/30）、最小窗口 37、重启轮 48、DB 探针 77、关闭 0/0；新 EXE 下关闭专项 35/35、Junction 守卫 25/25。被测 EXE 16,754,176 字节，SHA-256 `5d39beaaa619d64ecddf29c5c5b32a5ee1e3b07ceb131b713c5b157f0d4277ef`。证据 `docs/testing/reports/M2-assets/e2e-20261207-r2fix/`、`e2e-ext-20261207-r2fix/`。
- 用户 2026-12-07 实机验收通过（验收版本 `ad8725d`）；用户明确授权合并 PR #22 与状态同步文档 PR。[PR #22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 合并提交 `4ac65db2f769976a76492408aab0e567d5566dbb`，main 已验证包含 M2、migration `0011_daily_plan_restore_watermark` 与 `LATEST_SCHEMA_VERSION = 11`。
- 遗留：Release 未验证；写命令串行链无超时；R2“后端已提交、响应晚到”传输层分支未单独构造；R3 身份替换故障注入未做；真实鼠标拖动建议后续使用确认；最小窗口进度对话框提交按钮需滚动；R3 原始关闭日志未入库。详见 [M2-REPORT.md](../testing/reports/M2-REPORT.md) 第 11.4、12.4 节。
- **M3 每日复盘与提醒登记为待启动**，需用户另行明确启动；M2 已合并，不自动开始 M3 业务代码。

### 2026-12-07：M3 开发自测与阶段联测完成，待独立审计

- 用户 2026-12-07 确认 DEC-037（内置年度官方日历 + 手动覆盖最高优先级，不联网、不虚构）与 DEC-038（不预填默认上班时间；计划与实际到岗分别保存）。
- 分支 `task/M3-daily-review-reminders`，基线 main `e30998149227759c477fd65a473bc46b4a21c2b9`（schema 11）；实现提交 `f812dd2`。追加 migration `0012_daily_review_and_calendar`（schema 11 → 12）：`calendar_days`、`attendance_records`、`daily_reviews`、`daily_review_items`、`reminder_state`，状态历史新增 `progressed`。新增 Rust Core `calendar` / `settings` / `daily_review`、15 个 typed IPC、托盘/关闭隐藏/后台调度/开机启动路径修复/Toast 授权、前端复盘面板与对话框、提醒横幅、工作日历页与设置项。
- 开发自测：`cargo test --workspace` **270 passed / 0 failed / 2 ignored**；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0。Debug 真实 WebView2 阶段联测 **46/46 PASS**（含到岗、启动/睡眠补发、逐项复盘与补录、关窗托盘与后台提醒、重启续接、完成停止、Toast/开机启动/工作日历、18:30 截止、昨天没有工作）；Toast 专项 3/3；schema 11→12 专项 2/2。证据 `docs/testing/reports/M3-assets/e2e-20261207-195519/`，详见 [M3-REPORT.md](../testing/reports/M3-REPORT.md)。
- 状态：**待独立审计**；[PR #24](https://github.com/shuaikun853-dev/work-kanban/pull/24) 已创建；用户验收、合并授权和 M4 未开始。遗留：托盘菜单真实点击未自动化、Toast 桌面视觉未确认、Release 未验证、既有 M1/M2/T1-04/Release UI 验证脚本仍含 schema 11 机械断言且未在 schema 12 重跑。


### 2026-12-10：M3 独立复核、用户验收与合并收口

- R8 独立复核通过；用户于 2026-12-10 明确确认 M3 用户验收全部通过。
- 用户明确授权后，PR #24 以 Merge Commit 合并至 main，合并提交 `a07be52b73c44f37e6ab8904d71df129cd3bff40`。
- main 已包含 M3 全部实现与 migration `0012_daily_review_and_calendar`，schema 版本从 11 升至 12。
- M3 状态：**已验收、已合并**。真实托盘菜单点击、真实整机睡眠、Toast 桌面视觉、Release M3 提醒/托盘/Toast、M1/M2 检查器在 schema 12 上重跑仍为未验证边界，详见 `docs/testing/reports/M3-REPORT.md`。
- M4 未启动，须用户另行明确启动。

### 2026-12-10：M4 开发自测与阶段联测完成，待独立审计

- 用户 2026-12-10 正式启动 M4。分支 `task/M4-history-reports`，开工基线 main `6994c6106a5050be3a1b70c2c5efd51ac58b8425`（schema 12）。
- 追加 migration `0013_daily_report_snapshots`（schema 12 → 13）：每工作日期一行，`summary_json` 保存稳定事项 ID、当时的标题/项目、来源、执行结果、简要进度和下一步；快照无外键，档案清理后仍可查询和统计。
- 新增 Rust Core `reports`（日报生成/合并与启动补齐、自然周/自然月聚合、四项统计口径、四维历史查询）、4 个 typed IPC、严格 Bridge 和「历史记录」「报告」两个真实页面；同步受 schema 13 影响的现用验证脚本常量。
- 开发自测：`cargo test --workspace` **312 passed / 0 failed / 2 ignored**；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`git diff --check` 退出码 0。Debug 真实 WebView2 A1～A5 阶段联测 **62/62 PASS**（首轮 36、清理后 12、编排 14）；schema 12→13 升级与回滚专项 2/2。Debug EXE 19,388,416 字节，SHA-256 `0EB96C20624751A41F663EF10155E6F3A23D83A75EEB7431726E3969F61B6901`。
- 阶段联测发现并修复：计划外完成事项未在期间统计标记 `completed`；A4 清理脚本未开启外键导致孤儿进度/历史。两项均已定向修复并复测。
- 状态：**开发自测与阶段联测通过，待独立审计**；M4 PR 保持开放，用户验收与合并授权未开始。遗留：仅 Debug 联测、未验证 Release；A4 只模拟 `work_items` 删除，M5 完整清理/附件/备份未实现。详见 [M4-REPORT.md](../testing/reports/M4-REPORT.md)。

### 2026-12-10：M4 第二轮定向修复完成，待重新独立审计

- 第一轮独立审计不通过（1 项 P1、4 项 P2）。本轮只修复这五项，不重写 reports、不新增 migration、不修改 M1/M2/M3 已验收规则；修复前 HEAD `01f62ce8b5412af9e3b0fc0a94cee1f79ce86b61`。
- P1：`ensure_range` 对范围内已有真实来源的日报快照也重新生成并合并，周报/月报/历史不先打开日报也能读到最新复盘结果；`generated_at` 不变。
- P2-02：M4 历史计划读取不再套用 M2 恢复水位可见性；P2-03：完成数量改读 `work_item_history` 生命周期完成事件，按业务日期归入快照 `completedItems`，M3 复盘确认归回被复盘日期、M1 直接完成按事件时刻，清理后完成事实保留；P2-04：历史项目与当前生命周期状态分开计算后取 AND；P2-05：历史事项选项并入快照中的已清理事项，`lifecycleStatus=null` 并标注「档案已清理」。
- 回归：TDD Red 11 passed / 7 failed → Green 19 passed；`cargo test --workspace` **321 passed / 0 failed / 2 ignored**；`npm run check`、`npm run build`、`cargo fmt --check`、`cargo check --workspace --all-targets`、`git diff --check` 退出码 0；Debug 真实 WebView2 81/81 PASS（该轮汇总 JSON 实际为 80 项：42+9+14+15；原 81 含汇总写入后的自检项，第三轮已更正，见第三轮记录）。
- 状态：**第二轮定向修复完成，待重新独立审计**；PR #25 保持开放，未合并；M5 未启动。证据 [M4-REPORT.md](../testing/reports/M4-REPORT.md) 第 10 节与 `docs/testing/reports/M4-assets/e2e-20261210-185543/`。
- 后续更正：该轮 E2E 汇总 JSON 实际为 80 项（42+9+14+15），不是 81；81 来自汇总写入后追加的自检项。见 [M4-REPORT.md](../testing/reports/M4-REPORT.md) 第 11.3 节说明。

### 2026-12-10：M4 第三轮定向修复完成，待第三轮独立审计

- 第二轮独立审计不通过（日报生命周期完成统计、E2E 检查器时序、E2E 汇总证据、Red 证据缺失）。本轮只修这四项，不重写 reports、不新增 migration、不修改 M1/M2/M3 已验收规则，也不重做已通过审计的 P1、P2-02、P2-04、P2-05；修复前 HEAD `006c70bcd05a7d38b1d8bd825f3e40c626e7de9f`。
- 日报完成统计：日报、周报每日摘要、月报每日摘要统一为「快照 `completedItems` 生命周期完成事实 + 复盘确认完成结果」，按稳定事项 ID 去重；`DailyReport.completedItems` 和条目 `lifecycleCompleted` 进入 IPC/Bridge；无计划条目的完成事件也计入并在日报展示；已存在完成事实的事项不再计为未确认；M1 直接完成按事件时刻 Asia/Shanghai 归属，M3 复盘确认仍归回被复盘日期；只有完成事件、没有计划/复盘的日期也生成日报。
- E2E 时序：查询前等待按钮 `disabled=false`、`aria-busy=false`，点击后用 `MutationObserver` 确认本轮加载真正开始和结束才校验结果；日期/周/月/刷新同样等待完整加载周期，不再用固定 sleep。
- 汇总证据：先固定真实检查再写入 `total/passed/failed`，删除汇总写入后的自检项，写入后回读重新计算并 fail-closed；第二轮 81 的旧口径按 JSON 更正为 80。
- Red：第三轮 Core `17 passed / 5 failed`（exit 101）与 Bridge `5 passed / 2 failed`（exit 1）原始输出已保存到 `docs/testing/reports/M4-assets/red-20261210-205834/`；第二轮 Red 原始日志经检索未找到，已如实标注，未伪造。
- 回归：`cargo test --package workmanager-core --test reports` **22 passed**、`reports_migration` 2 passed；`cargo test --workspace` **324 passed / 0 failed / 2 ignored**；`npm run check`、`npm run build`、`cargo fmt --check`、`cargo check --workspace --all-targets`、`git diff --check` 退出码 0；Debug 真实 WebView2 连续两轮 **83/83 PASS**（隔离库 `m4-e2e-20261210-211903`、`m4-e2e-20261210-212109`）。
- 状态：**第三轮定向修复完成，待第三轮独立审计**；PR #25 保持开放，未合并；M5 未启动。证据 [M4-REPORT.md](../testing/reports/M4-REPORT.md) 第 11 节与 `docs/testing/reports/M4-assets/e2e-20261210-212109/`。

### 2026-12-11：M4 第四轮最终独立复核、用户验收与合并收口

- 第四轮最终独立复核在产品代码/测试基线 `c67ec6f21aedb7a04aab39a416b70600f2a49746` 上通过；独立代码核对确认日报完成事实与周报/月报生命周期最终完成统计分离正确。
- 独立门禁：Reports 23/23、Reports Migration 2/2、Workspace 325 passed / 0 failed / 2 ignored（33 个套件）；前端检查、构建、Rust fmt/check、Git diff check 通过。
- 独立 Debug 真实 WebView2 E2E **83/83 PASS**（first 45、refresh 9、cleaned 14、编排 15），全新隔离数据库；schema 13、migration 13、重复快照日期 0。
- 用户于 2026-12-11 明确确认 M4 用户验收通过，并授权合并 PR #25；PR #25 已以 Merge Commit 合并至 main，合并提交 `bcf5cde069d334acf9f38a90e2d406c73e7afbd4`。
- M4 遗留 Release 便携包、DPI、最小窗口及历史边界继续保留；不把 Debug 结果写成 Release 通过。M5 未启动，须用户另行启动。

### 2026-12-11：M5 启动，确认 OPEN-001/002/003/007，开发自测与阶段联测完成

- 开工基线 main `48f39f7474684194e1b58df2863e1fe0b6d2f3f8`（schema 13），分支 `task/M5-attachments-cleanup-backup`。
- 用户 2026-12-11 一次确认四项待决规则：三个月按日历月且到期日当天即到期（DEC-039）；仅手动备份、保留 5 份（DEC-041）；恢复前显式确认并自动保留当前库、恢复成功后立即执行保留规则（DEC-042）；清理执行采用预览 + 事务内复核 + 失败回滚（DEC-040）。
- 实现：migration `0014_attachments`（schema 13 → 14）；Rust Core 附件路径关联（只存路径、打开路径校验、失效/重选、解除关联，绝不触碰磁盘文件）；保留清理（到期预览、快照补齐/核对、单事务删除与回滚、附件文件保护）；SQLite 在线备份与轮转（5 份）、恢复前副本、恢复后立即清理。跨阶段修正：超过 12 个日历月的日报不再补齐/刷新，已清理的过期历史不会重新生成。
- 自测：`cargo test --workspace` **352 passed / 0 failed / 2 ignored**（37 个套件）；`npm run check` svelte-check 0 错误 0 警告 + Node 契约测试 **162 passed**；`npm run build`、`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`git diff --check` 退出码 0。
- 阶段联测：`powershell.exe -File scripts\verify\verify-m5-ui.ps1` 退出码 0，真实 Debug WebView2 **142/142 PASS**；被测 EXE `E9B2DFA6…`（`npm run tauri -- build --debug --no-bundle`），schema 14；证据 [M5-assets/e2e-20261211-134917](../testing/reports/M5-assets/e2e-20261211-134917/)。
- 联测发现并修复 `M5-ABANDONED-ENTRY-SNAPSHOT`（已放弃事项进入日无每日数据时清理返回 cleanup-snapshot-missing），新增回归测试并复验。当前状态：**自测通过，待独立审计**；未验收、未合并。详见 [M5-REPORT.md](../testing/reports/M5-REPORT.md)。

### 2026-12-11：M5 最终独立审计 M5-A01～A06 定向修复完成

- 审计基线 HEAD `caa3c960e4fe60017d0f4149e3b41dfb52e72680`；只修复审计发现的问题，未重新开发 M5、未合并 PR #27、未修改 main、未启动 M6。
- 缺陷修复：A01 状态历史按 `write_order DESC LIMIT 1` 判断最新状态；A02 新增 migration `0015_focus_events_independent_retention`（schema 14 → 15）使执行事件独立保留一年并保留原始事项 ID；A03 恢复前副本创建后持久化恢复状态，启动先于数据库初始化/migration/日报补齐自动装回；A04 恢复完成前保护用户选中的候选备份不被轮转删除；A05 一年保留边界改为到期业务日期次日零点（业务时区转 UTC）；A06 恢复确认补齐数据丢失、恢复前副本与 3 个月/1 年保留规则披露。
- 自测：`cargo test --workspace` 360 passed / 0 failed / 2 ignored（38 个套件）；`npm run check` 0 错误 0 警告 + 163 项 Node 契约测试；`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0。恢复中断使用独立子进程在 pre-install / post-install / post-migration / post-cleanup 四个阶段强制结束进程并验证启动自动恢复。
- 未验证：修复后 Windows Debug/Release E2E、Release 便携包、真实断电/任务管理器杀进程、DPI/最小窗口、原生选择器真实对话框、M1～M4 检查器在 schema 15 上重跑；E2E 脚本只机械更新 schema 期望为 15，未执行。
- 当前状态：**定向修复完成，等待独立审计**；PR [#27](https://github.com/shuaikun853-dev/work-kanban/pull/27) 保持 OPEN。详细证据见 [M5-REPORT.md](../testing/reports/M5-REPORT.md) 第 10 节。
