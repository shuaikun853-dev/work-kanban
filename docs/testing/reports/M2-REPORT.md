# M2 每日工作管理测试报告（M2-01 ～ M2-05）

**状态：** 独立复核通过；用户验收通过；已合并 main `4ac65db`。开发自测通过（基线 `5f8e91c`）；独立审计六项修复自测完成（产品代码 `ed29cf6`、验证脚本 `08885ee`）；独立复核四项补正自测完成（`22ecf77`）；独立复核（基线 `2d69e608`）R1/R3/R4 通过、**R2 发现阻塞 B1**，修复提交 `ddaaede` 后复核实测 `ad8725d` 上 R1～R4 全部通过；用户 2026-12-07 验收通过；**PR：** [#22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 合并提交 `4ac65db2f769976a76492408aab0e567d5566dbb`。M3 待启动。\
**分支：** `task/M2-daily-work-management`\
**基线：** main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8）\
**任务说明：** [M2-Daily-Work-Management.md](../../development/tasks/M2-Daily-Work-Management.md)\
**开发自测实测提交（第 1～8 节）：** `929d3ead847c94f4826440071e1b1af0802078e9`（前端 `0313429`、后端 `3d4bddc`、迁移 `4c320ab`、验证工具 `929d3ea`；第 1～8 节报告与证据提交在其后，不改变产品代码）\
**审计修复实测提交（第 9 节）：** 产品代码 `ed29cf6`、验证脚本与 E2E `08885ee`；新证据 `M2-assets/e2e-20261204-080622/`；审计基线为 `5f8e91c`\
**复核修复实测提交（第 11 节）：** 产品代码 `ddaaede`；证据与报告 `ad8725d`；新证据 `M2-assets/e2e-20261207-r2fix/`、`e2e-ext-20261207-r2fix/`；独立复核基线 `2d69e608`。\
**复核、验收与合并（第 12 节）：** 复核实测 `ad8725d` 全部通过；用户验收 2026-12-07 通过；PR #22 合并提交 `4ac65db2f769976a76492408aab0e567d5566dbb`。\
**业务时区：** Asia/Shanghai

## 1. 环境

- Windows 10（10.0.19045 中文家庭版），Python 3.14.5，Node v22.20.0，Rust workspace（edition 2024 / rust-version 1.88）。
- 工作目录 `D:\工作事项看板`；隔离测试根 `D:\WorkManager-test-data`；正式运行目录 `D:\WorkManager` 未写入。
- Debug 实机验证：`target\debug\workmanager.exe`，16,734,720 字节，mtime 2026-12-03 23:50:41，SHA-256 `487f654a6032764c0b12b74bf2239037542e44ed6c95a69e62e4d9adbdfb3fa2`；`WORKMANAGER_TEST_PORTABLE_ROOT` + WebView2 CDP 远程调试端口，UAT 根 `D:\WorkManager-test-data\m2-ui-20261204-001253`。

## 2. 实际加载的上游 Skill

| Skill | 级别 | 来源 | 上游版本 |
| --- | --- | --- | --- |
| Ponytail | full | `https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md` | `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10` |
| Matt Pocock Implement | — | `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md` | `1f8d61cb8488f474a657391d7d7bdb78a36642d7` |

宿主 Skill 目录未提供这两个上游 Skill，按 AGENTS.md 读取 GitHub 原文并遵循；未安装任何运行时依赖，Skill 不是产品依赖。

## 3. 交付摘要

### 3.1 数据库（schema 8 → 10）

- `0009_daily_work_management.sql`：`work_items.pinned_rank`（部分唯一索引）、`daily_plans`、`daily_plan_items`（标题/项目快照、每日独立 `sort_order`）、`work_logs`（`write_order` 追加顺序）、`focus_state`（固定单行当前工作指针）、`focus_switch_events`（started/switched/skipped/ended、待补充与解决状态）。
- `0010_work_item_history_daily_events.sql`：事务内重建 `work_item_history`，`event_type` 增加 `planned`（待安排→未开始）与 `started`（→进行中）；旧行原样复制、顺序不变，新增 `(event_type, occurred_at)` 索引。
- 从真实 schema 8 升级不删除、不重写既有事项、状态历史、子任务、创建组和批量副本。

### 3.2 Rust Core 与 IPC

- 新增 `crates/workmanager-core/src/daily_work/`（model/error/repository/service）：`snapshot`、`plan_work_item`、`reorder_daily_plan`、`pin/unpin/reorder_pinned`、`set_focus_work_item`、`skip_focus_work_item`、`append_work_log`、`list_work_logs`；全部写操作使用 `IMMEDIATE` 事务，业务时区固定 Asia/Shanghai。
- 完成/放弃事项在同一事务内清除置顶、清空当前工作指针并追加 `ended` 事件、解决该事项全部待补充事件；恢复按 OPEN-012 回待安排，重新安排后才参与自动排序。
- 每日顺序只调整可见（未开始/进行中）计划项；历史/已完成计划行保留为快照，不参与排序。
- 新增 10 个 Tauri typed IPC 命令与 `DailyWorkContext`，前端不接触 SQLite/SQL。

### 3.3 前端（M2-05）

- 工作总览：当前工作（切换/跳过/记录进度）、今天要做（排除当前工作）、今天已完成（完成图标+弱化文字）、待跟进（补录进度/继续处理；无数据隐藏）。
- 今日工作：当前工作、待完成（每日顺序、拖动/Alt+↑↓/上下移、开始、安排日期）、已完成；「待安排」次级视图保留状态筛选并新增「全局优先级」视图。
- 未来 7 天：今天+1 … 今天+7 每天独立列表与排序、空日期轻量占位。
- 待安排：默认待安排列表（安排日期/查看编辑）；全局优先级视图支持置顶/取消置顶/拖动置顶顺序/开始/安排日期。
- 共享只读工作区快照 store（Rust 权威）；编辑对话框新增 planned/started 历史标签与只读「工作进度记录」。
- 标题栏按 DEC-036：标题在左（19px），右上角常显图标按钮（最小化/最大化还原/关闭），42×30 点击区，真实 Tauri 窗口 API，保留拖动/双击最大化/键盘访问与原生缩放。

## 4. 自动化测试结果（开发自测基线 929d3ea）

> 本节保留开发自测基线结果；独立审计修复后的最终门禁命令、退出码与结果见第 9 节。

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo test --workspace` | 0 | **237 passed / 0 failed / 2 ignored**（2 ignored 为既有符号链接权限场景，不计 PASS；新增 M2 集成测试 14 项、schema 8→10 迁移专项 2 项、IPC/上下文测试 7 项等） |
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `npm run check` | 0 | svelte-check 0 errors / 0 warnings；work-item-bridge 56 pass；title-cross-contract 1 pass；daily-work-bridge 24 pass；Design Token 检查 `files=34 violations=0`；design-token 正反向测试 49 pass |
| `npm run build` | 0 | Vite 构建成功（196 modules，JS 217.68 kB / CSS 72.69 kB） |
| `npm run tauri -- build --debug --no-bundle` | 0 | 生成 Debug EXE（SHA-256 见第 1 节） |
| `git diff --check` | 0 | 无空白错误 |

## 5. 逐项验收结果（开发自测基线 929d3ea，对应提交前的验收设计 A1～A12）

> 以下 A1～A12 是开发自测证据，不因审计修复改写；审计修复新增的验收映射与结果见第 9 节。

| 编号 | 验收内容 | 结果 | 证据 |
| --- | --- | --- | --- |
| A1 | 同一事项安排到今天和另一日期；调整今天顺序；其他日期与全局顺序不变（M2-02） | **通过** | E2E `a1.*` 26/26 PASS：待安排行真实 PlanDateDialog 安排；今日计划行真实「安排日期」入口完成第二日期（futureDate=2026-12-05，未用 IPC 旁路）；今天的上移与合成 dragstart/dragover/drop 重排均生效；其他日期顺序与全局顺序不变 |
| A2 | 置顶两项并交换顺序；重启后顺序仍在（M2-01） | **通过** | E2E `a2.*` 6/6；重启轮 `a2.restartPinnedOrder`；DB 探针 pinnedRanks 重启前后均为 `甲:1, 副本A:2` |
| A3 | 手动取消置顶；显式完成后自动取消置顶（M2-01） | **通过** | E2E `a3.*` 9/9：取消后从置顶集合移除；完成项从全局优先级消失、`pinned_rank` 清除、出现在今日已完成 |
| A4 | 自动评分顺序、同分稳定、截止日期不影响顺序（M2-01） | **通过** | E2E `a4.*` 8/8（置顶优先→评分降序→同分 created_at DESC,id DESC；修改截止日期后顺序不变）；Rust 测试 `automatic_priority_uses_scores_stable_ties_and_ignores_due_date` |
| A5 | 开始、切换、暂时跳过；当前工作唯一、原状态与历史正确、待跟进可见（M2-03） | **通过** | E2E `a5.*` 13/13：currentWork 唯一、A 切换后仍进行中、历史 started、跳过清空指针但 B 仍进行中且进入待跟进 |
| A6 | 待跟进补录进度；同一工作两条进度顺序读回（M2-04） | **通过** | E2E `a6.*` 15/15：补录后待补充事件解决、待跟进隐藏；第二条进度可选字段 null；重启轮 `a8.restart.workLogOrder/workLogFields` 按追加顺序读回 |
| A7 | 四页面读取真实数据；当前工作不在待完成重复；待做与已完成可区分（M2-05） | **通过** | E2E `a7.*` 15/15：工作总览/今日工作/未来 7 天/待安排按 data-* 断言行数据与快照一致、同一批标题、当前工作不在待完成；已完成区域独立样式与完成图标 |
| A8 | 关闭重开后计划、置顶、唯一当前工作、切换历史与进度读回（阶段验收） | **通过** | 重启轮 `a8.*` 41/41 PASS；DB 探针升级后/重启后 schema 10、pinned 顺序、focus 单行与当前工作、每日顺序、work_logs 顺序、历史与待跟进状态一致 |
| A9 | 标题栏普通窗口与最小窗口：右上角按钮、常显图标、点击区、标题字号；真实最小化/最大化/还原/关闭；拖动缩放（M2-05） | **通过（1 项 SKIP 见下）** | E2E `a9.*` 13/13 PASS：按钮容器右边缘 1092/1100、每按钮 42×30 且含 SVG、标题 computed font-size=19px、最大化 innerWidth 1100→1920 且 aria-label“还原窗口”、还原回 1100；编排脚本 Win32 `IsIconic=True` 验证最小化真实点击；两次真实关闭退出码 0；最小窗口 844×632 下 37/37 PASS（无横向溢出、按钮完整可点）。SKIP：页面内无法可靠断言最小化状态，由编排脚本 Win32 断言，不计页面 PASS |
| A10 | 从 schema 8 升级保留事项、状态历史、子任务、创建组/批量副本（阶段验收） | **通过** | 升级前探针 schema=8、m2 表不存在、7 事项/4 历史/2 子任务/1 组 2 成员；升级后 schema=10、migrations 1～10 名称完整、7 事项/9 历史（原 4 行保留）/2 子任务/1 组 2 成员、外键 0；`upgrades_schema_eight_and_preserves_existing_business_data` 与 `upgraded_history_accepts_new_event_types_and_rejects_unknown_ones` 通过 |
| A11 | 自动化检查（Rust、迁移、Bridge、check、build、fmt、diff） | **通过** | 第 4 节命令与退出码 |
| A12 | 范围检查：未实现后续阶段功能、无新运行时依赖、无真实数据/数据库/附件入库 | **通过** | diff 仅 M2 所需 crates/src-tauri/src/scripts/docs；无新增依赖；全部测试数据为虚构，数据库/日志/截图证据不含真实工作数据；`.gitignore` 仍排除数据库与构建产物 |

阶段验收结论：**全部通过（无 FAIL）；2 个 SKIP 均为“页面/视图内无法或不宜断言的等价检查”，已用编排脚本或滚动后可点行为覆盖，未计为 PASS**。

## 6. 阶段联测（Debug 实机 + 真实 WebView2）

命令：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow
```

退出码 **0**，汇总 `M2_DEBUG_UI_E2E=PASS`：

| 阶段 | 结果 |
| --- | --- |
| 首轮 UI（A10 升级 + A1～A7 + A9 普通窗口） | 190 PASS / 0 FAIL / 1 SKIP |
| 最小窗口 860×640（实际视口 844×632） | 37 PASS / 0 FAIL / 1 SKIP |
| 重启轮 A8 | 41 PASS / 0 FAIL |
| 数据库只读探针（升级前/首轮后/重启后） | 71 PASS / 0 FAIL |
| 真实关闭退出码 | 首轮 0 / 重启轮 0 |
| 真实最小化点击 | Win32 `IsIconic=True`，随后恢复 |
| 最大化/还原 | innerWidth 1100→1920→1100，aria-label 同步“最大化窗口/还原窗口” |

数据库终态（虚构数据）：schema 10、migrations 1～10、integrity ok、journal_mode=wal、foreign_key_check=0；生命周期 pending 2 / not_started 1 / in_progress 2 / completed 2 / abandoned 0；每日顺序 2026-12-04 `[甲#1, 副本A#2]`、2026-12-05 `[甲#1]`；pinned `甲:1, 副本A:2`；focus_state 单行且 current=副本A；work_logs 2 条按 write_order 追加；focus_switch_events started=2/switched=1/skipped=1/ended=0，待补充未解决 0、已解决 1。

证据（仓库内）：

- [run-summary.json](M2-assets/e2e-20261204-001253/run-summary.json)
- [m2-ui.json](M2-assets/e2e-20261204-001253/evidence/m2-ui.json)、[m2-ui-restart.json](M2-assets/e2e-20261204-001253/evidence/m2-ui-restart.json)、[m2-min-window.json](M2-assets/e2e-20261204-001253/evidence/m2-min-window.json)、[m2-ui-orchestration.json](M2-assets/e2e-20261204-001253/evidence/m2-ui-orchestration.json)
- DB 探针：[升级前](M2-assets/e2e-20261204-001253/evidence/m2-db-pre-upgrade.json)、[首轮后](M2-assets/e2e-20261204-001253/evidence/m2-db-after-main.json)、[重启后](M2-assets/e2e-20261204-001253/evidence/m2-db-after-restart.json)
- 截图：`M2-assets/e2e-20261204-001253/screenshots/`（overview、today-plan、upcoming-days、pending-global-priority、follow-up、work-log-dialog、restart、upgrade-history、min-window-titlebar、min-window-page）

## 7. 未验证项、已知风险与遗留问题

1. **Release 未验证：** 本轮只构建并运行 Debug 真实 WebView2 端到端；未重跑 Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端，不能写成 Release 通过。
2. **真实鼠标拖动建议人工验收：** 自动化已在 Debug WebView2 中用真实 CDP 事件完成 dragstart/dragover/drop 并断言重排；物理鼠标拖动与用户手感仍建议在用户验收时确认。
3. **最小窗口 WorkLogDialog 观察项：** 860×640 下进度记录对话框内容高于 90vh，提交按钮初始位于对话框滚动区下方，滚动 134px 后完整可见且可点击（`minWindow.dialog.submitInitiallyVisible` 记为 SKIP）。不影响功能与标题栏验收，建议后续优化固定 footer/正文高度。
4. **普通 SQLite 未加密：** DEC-028；拥有文件访问权限的人可读取数据库内容。WAL/SHM/截图证据均位于 D 盘隔离目录，证据中全部为虚构数据。
5. **TOCTOU 残余风险：** DEC-029 / Issue #2 未消除，本轮不宣称彻底关闭。
6. **P2-01 服务端历史风险：** 沿用用户 2026-11-30 决定，仍未清理，不再是当前合并阻断条件；本任务未处理。
7. **真实物理中文输入法：** M2 未新增 IME 相关交互，本轮未重复验证 M1 的组字场景。
8. **独立审计：** 独立审计已在开发自测基线 `5f8e91c` 上进行并发现六项问题；六项修复的自测证据见第 9 节。该轮交接时待独立复核；最终复核、验收与合并见第 12 节。

## 8. 下一步

- 当时的交接状态：**待独立复核**（第 9 节）；最终复核、验收与合并见第 12 节。
- 独立复核通过后交用户验收；合并须用户明确授权，AI 不合并 PR。

## 9. M2 独立审计六项修复（2026-12-04）

### 9.1 基线与提交

- 审计基线：`5f8e91cbe275ee5df44616ab3b2d69d1a0469465`（开发自测 HEAD）。
- 修复产品代码提交：`ed29cf6`（`fix(M2): 审计修复 1-3 ...`，含 Rust Core、typed IPC、前端共享快照 store 与两个工作页）。
- 验证脚本与 E2E 提交：`08885ee`（`test(M2): 审计修复 4-6 ...`，含 schema 断言、关闭隔离兜底、证据相对路径与 E2E 新场景）。
- 本轮证据 `run-summary.headCommit = 08885ee`，产品代码即其父提交 `ed29cf6` 的树；E2E 使用的 Debug EXE 由该代码构建，SHA-256 `fa33d9000aa0a6e0db959db23b892c59425d39ad9edc696529b81600b59610fc`（16,771,072 字节，mtime 2026-12-04 07:48:25）。
- 未新增 migration，schema 保持 10；未新增运行时依赖。

### 9.2 六项修复与验收结果

| 编号 | 修复内容 | 验收结果 | 证据 |
| --- | --- | --- | --- |
| F1 | 恢复后只激活本次选择的日期：活跃计划行加 `restored` 事件水位，旧计划行保留为历史快照；恢复后重新安排时间戳严格晚于恢复，可复用原日期计划行 | **通过**（F1-A1）：安排今天+明天→放弃→恢复→只安排后天，活跃计划仅后天，3 条计划行仍在库；再安排明天后今天旧行仍隐藏、明天/后天活跃且复用原行；历史 `planned,abandoned,restored,planned` | Core `restore_only_activates_dates_planned_after_restore`；E2E `a13.*` 19/19；DB 探针 `restorePlanHistory`（afterMain/afterRestart） |
| F2 | 共享工作区旧读取不覆盖当前工作：store 递增序号保护；`skip_focus_work_item` 携带点击时当前工作 ID，Rust 同一事务内核验 | **通过**（F2-A1/A2/A3）：CDP 暂停旧 `get_workspace_snapshot` 响应，期间真实 UI 切换到 B 后释放，DOM/快照仍为 B；过期 A 跳过返回 `focus-work-item-changed`，B 仍当前工作、无新增待跟进；正确 B 跳过成功并补录解决 | E2E `a14.*` 21/21；Core `skip_rejects_stale_work_item_after_focus_switch`；IPC serde/错误码测试 |
| F3 | 完成/放弃后仍可从待跟进补录：关闭不清待补充事件；终态事项仅在有未解决 skipped 事件时允许补录，进度入库与解决同事务 | **通过**（F3-A1）：跳过→完成、跳过→放弃两条路径都从待跟进真实 UI 补录；补录后移出待跟进、状态与历史不变、进度各 1 条；未跳过就完成的事项补录仍返回 `work-log-status-invalid` | E2E `a15.*` 32/32；Core `completed_item_stays_in_follow_up_until_supplemented`、`abandoned_item_stays_in_follow_up_until_supplemented`；DB 探针 `terminalBackfill` |
| F4 | 现用验证脚本同步 schema 10 与完整迁移清单；历史升级夹具保持原版本 | **通过**（F4-A1）：`VerifyCommon.ps1` 期望 schema 10 + 0001～0010 完整迁移名；Release 诊断、T1-02、T1-04 与 M1 现用回归脚本同步；历史夹具 schema 3/7/8 起点不变；M1-02 种子夹具与守卫测试同步 schema 10 | 见 `scripts/verify/README.md` 结果段；本轮 E2E 健康检查 `a10.health.schemaVersion10`、`migrations1To10` PASS；`test-m1-02-seed-guard.py` 11 PASS / 1 SKIP / exit 0 |
| F5 | 关闭兜底只操作本轮隔离实例：优先 Process/已验证窗口句柄，CDP 前核对 Debug 实例与隔离库身份，不匹配拒绝且不点击 | **通过**（F5-A1）：两个虚构隔离 Debug 实例上，正确端口+错误身份 → helper 退出 3、实例仍存活且未收到关闭；正确身份 → helper 退出 0、实例真实退出码 0 | `test-m2-close-target.ps1`：`M2_CLOSE_TARGET_TOTAL=29 PASS=29 FAIL=0`、`M2_CLOSE_TARGET=PASS`、exit 0 |
| F6 | 验收证据 exe 路径改仓库相对并修正生成代码；保留 SHA-256 与原测试结果 | **通过**（F6-A1）：新证据 `m2-ui-orchestration.json` 的 `exePath` 与 `run-summary.json` 的 `exe.path` 均为 `target/debug/workmanager.exe`；旧证据两文件按同口径修正且 SHA/结果字段不变；M2-assets 全目录检索无 `D:\工作事项看板` 绝对路径；两份 JSON 可直接 `JSON.parse`（无 BOM） | 新证据 [e2e-20261204-080622](M2-assets/e2e-20261204-080622/run-summary.json)、[旧证据 run-summary](M2-assets/e2e-20261204-001253/run-summary.json)、[旧证据 orchestration](M2-assets/e2e-20261204-001253/evidence/m2-ui-orchestration.json) |

### 9.3 本轮实际命令与退出码

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo test --workspace` | 0 | **243 passed / 0 failed / 2 ignored**（ignored 为既有符号链接权限场景，不计 PASS；新增 4 个 Core 集成测试与 2 个单元测试） |
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `npm run check` | 0 | svelte-check 0 errors / 0 warnings；Bridge 56 + 1 + 24 pass；Design Token 检查 `files=34 violations=0`；design-token 正反向测试 49 pass |
| `npm run build` | 0 | Vite 构建成功（196 modules，JS 218.19 kB / CSS 72.69 kB） |
| `npm run tauri -- build --debug --no-bundle` | 0 | 新 Debug EXE SHA-256 `fa33d900…b59610fc`（16,771,072 B） |
| `python -X utf8 scripts/verify/test-m1-02-seed-guard.py` | 0 | 11 PASS / 1 SKIP（本机无法创建目录符号链接，不伪造 PASS） |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow` | 0 | `M2_DEBUG_UI_E2E=PASS`：首轮 **266 PASS / 0 FAIL / 1 SKIP**、最小窗口 **37 / 0 / 1 SKIP**、重启轮 **41 / 0 / 0**、DB 探针 **75 PASS / 0 FAIL**、两次真实关闭退出码 **0 / 0**、`IsIconic=True` |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m2-close-target.ps1` | 0 | **29 PASS / 0 FAIL**、`M2_CLOSE_TARGET=PASS` |
| `git diff --check` | 0 | 无空白错误 |

联测证据（仓库内，全部为虚构数据）：

- [run-summary.json](M2-assets/e2e-20261204-080622/run-summary.json)（`headCommit=08885ee`、`exitCode=0`、`exe.path=target/debug/workmanager.exe`、`checks` 266/37/41/75、关闭 0/0）
- [m2-ui.json](M2-assets/e2e-20261204-080622/evidence/m2-ui.json)（A13/A14/A15 全部 PASS）、[m2-ui-restart.json](M2-assets/e2e-20261204-080622/evidence/m2-ui-restart.json)、[m2-min-window.json](M2-assets/e2e-20261204-080622/evidence/m2-min-window.json)
- [m2-ui-orchestration.json](M2-assets/e2e-20261204-080622/evidence/m2-ui-orchestration.json)（`exePath=target/debug/workmanager.exe`、`pass=true`）
- DB 探针：[升级前](M2-assets/e2e-20261204-080622/evidence/m2-db-pre-upgrade.json)、[首轮后](M2-assets/e2e-20261204-080622/evidence/m2-db-after-main.json)、[重启后](M2-assets/e2e-20261204-080622/evidence/m2-db-after-restart.json)；[m2-expected.json](M2-assets/e2e-20261204-080622/evidence/m2-expected.json)（含 `restorePlanHistory` 与 `terminalBackfill`）
- 截图：[screenshots/](M2-assets/e2e-20261204-080622/screenshots/)（10 张）

### 9.4 未验证项与限制（审计修复轮）

1. **Release 未验证：** 本轮仍只构建并运行 Debug 真实 WebView2 端到端；未重跑 Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端，不能写成 Release 通过。
2. **真实鼠标拖动**仍为合成 DragEvent 路径，建议用户人工验收手感。
3. **2 个 SKIP：** 页面内无法可靠断言最小化状态（由编排脚本 Win32 `IsIconic=True` 覆盖）；860×640 下 WorkLogDialog 提交按钮初始需滚动（滚动后可点，记为 UX 观察项）。均未计为 PASS。
4. **独立复核：** 第 9 节是修复自测证据，不构成独立审计复查结论；用户验收与合并授权另行记录。
5. **既有风险不变：** 普通 SQLite 未加密（DEC-028）；TOCTOU 残余（DEC-029 / Issue #2）；P2-01 服务端历史风险沿用用户 2026-11-30 决定，未清理。

## 10. M2 独立复核四项修复（2026-12-04）

### 10.1 基线与提交

- 独立复核基线：`c6e12c9d39c3b46410781872da8c5a617830eede`（PR #22 原 HEAD）。
- 固定修复提交：`22ecf77f84621ade38bb31aae180c16834e9fd7c`（`fix(M2): 独立复核修复 1-4 恢复水位/跨页时序/关闭目录守卫/证据脱敏`），同时包含产品代码、Core/Bridge 测试、验证脚本与任务文档。
- 本轮新增 migration `0011_daily_plan_restore_watermark`（schema 10 → 11），未新增运行时依赖。
- 被测 Debug EXE 由该提交构建：`target/debug/workmanager.exe`，16,754,176 字节，SHA-256 `568af3e1032fa8bc8db26549408153ec938f4e33065556dd30586c83a8abbbf8`，mtime 2026-12-04 12:09:14。本轮入库的两次 E2E（仓库内、仓库外 EXE）`run-summary.json#headCommit` 均为 `22ecf77`。
- 本轮最终 HEAD 为证据与报告提交（推送后与 PR #22 `headRefOid` 一致）；固定被测代码提交为 `22ecf77`，见 10.6。

### 10.2 四项修复与验收结果

| 编号 | 修复内容 | 验收结果 | 证据 |
|---|---|---|---|
| R1 | 恢复后旧排期重新出现：计划行新增 `restore_watermark`，保存写入时该事项最新 `restored` 事件的 `write_order`；活跃条件改为“水位等于当前最新恢复写入顺序”，不再比较 `occurred_at` / `updated_at`。恢复后重新安排复用原计划行并刷新水位；schema 10 旧库按旧规则一次性回填。 | **通过**（R1-A1～A4）：安排 A→放弃→恢复→重新安排 A→放弃→恢复，第二次恢复分别改为与第一次同一 `occurred_at` 和回拨 1 小时；两种场景下界面与快照只显示 B，旧 A 行保留（DB 探针 `aRow.active=false` / `bRow.active=true`），重启读回仍只显示 B；schema 10 旧库升级前后可见性一致且重新安排复用原行。 | Core `restore_visibility_ignores_clock_when_two_restores_share_timestamp`、`restore_visibility_ignores_clock_when_second_restore_rolls_back`、`upgrades_schema_ten_and_backfills_restore_watermark_without_changing_visibility`；E2E `a16.*` 24/24（含重启 `a16.restart.*` 4/4）；DB 探针 `restoreClockScenarios`（afterMain / afterRestart）PASS |
| R2 | 跨页操作旧快照覆盖新状态：共享 workspace store 统一处理读写结果；写结果按发出序号只采纳更新的一个；写结果生效推进写代际，写生效前发出的读取即使更晚到达也丢弃；页面统一经 `runCommand` 应用写结果。 | **通过**（R2-A1～A3）：先切 B、后切 C 时 B 的晚到写快照未覆盖 C，最终 DOM 与 DB 均为 C；切页读取先返回旧值、随后置顶写入成功，界面显示已保存的置顶且后续读取不再回退；原有延迟旧读取回归保留（旧读取返回后 DOM/快照仍为 B），过期跳过请求返回 `focus-work-item-changed` 且未写入跳过事件/待跟进。 | E2E `a17.*` 31/31（lateSwitch 17 + readThenPin 14，含重启 `a17.restart.*` 2/2）；`a14.*` 21/21（含 `a14.staleRead.*`、`a14.staleSkip.*`）；store 调用点经 `svelte-check` 0 errors/0 warnings |
| R3 | 关闭专项未守卫 `-OutputDir`：创建目录、复制 EXE、启动实例前复用原生 `test-root` + `uat-root-target` 守卫；创建后记录卷序列号/文件 ID/最终路径/身份摘要，启动前与递归清理前复验；越界或父级重解析点在任何写入/启动前 fail-closed。 | **通过**（R3-A1/A2）：获准隔离目录下正常双实例关闭仍通过（35/35）；自定义输出目录父级为真实 Junction 时，子脚本在创建目录前退出码 1，`FAIL setup.outputDirPlannedPathGuard` + `SETUP_GUARD_REJECTED`，OutputDir 与 Junction 真实目标无写入、无 instance 目录、无沙箱进程（25/25）。R3-A3“身份不一致时停止清理”由代码路径与正常/拒绝两组运行覆盖创建后、启动前、清理前复验；未单独注入身份替换故障（见 10.5）。 | `test-m2-close-target.ps1`：35 PASS / 0 FAIL，exit 0；`test-m2-close-target-guard.ps1`：25 PASS / 0 FAIL，exit 0；证据 [m2-close-20261204-1218](M2-assets/m2-close-20261204-1218/summary.json) |
| R4 | 自定义 EXE 路径进入证据：`verify-m2-ui.ps1` 对仓库内 EXE 写仓库相对路径，对仓库外 EXE 写 `<external-exe>`；`m2-ui-orchestration.json#exePath`、`run-summary.json#exe.path` 与 `#command` 同步脱敏，保留 SHA-256 与文件大小。 | **通过**（R4-A1）：仓库内、仓库外两次真实 E2E 均 exit 0；两份 JSON 可直接 `JSON.parse`；`exePath` / `exe.path` 分别为 `target/debug/workmanager.exe` 与 `<external-exe>`，`command` 的 `-ExePath` 同样为相对路径或 `<external-exe>`，无仓库绝对路径或外部 EXE 绝对路径；两次 SHA-256 均为 `568af3e…bbbf8`、大小 16,754,176 字节。 | 仓库内 [run-summary](M2-assets/e2e-20261204-1215/run-summary.json) / [orchestration](M2-assets/e2e-20261204-1215/evidence/m2-ui-orchestration.json)；仓库外 [run-summary](M2-assets/e2e-ext-20261204-1210/run-summary.json) / [orchestration](M2-assets/e2e-ext-20261204-1210/evidence/m2-ui-orchestration.json) |

> **R2 复核注记（2026-12-07）：** 独立复核发现该轮 A17 `a17.lateSwitch.lateBackendWriteWasB` 实际记录 DB=B、DOM=C，随后用测试专用 IPC `resyncC` 把数据库写回 C 才使 `finalUiAndDbCurrentC` 通过；因此该轮 R2 结果不作为最终证据。修复提交 `ddaaede` 重写 A17 并取消测试回写，见第 11 节。

### 10.3 本轮实际命令与退出码

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test --workspace` | 0 | **245 passed / 0 failed / 2 ignored**（ignored 为既有符号链接权限场景 + 交叉契约被引导执行，均不计 PASS；本轮净增 2 个时钟场景与 1 个 schema 10→11 迁移回填测试，移除 1 个旧时间戳单元测试） |
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `npm run check` | 0 | svelte-check 0 errors / 0 warnings；Bridge 56 + 交叉契约 1 + 每日工作 Bridge 24 + Design Token 检查 `files=34 violations=0`、正反向测试 49，全部通过 |
| `npm run build` | 0 | Vite 构建成功（196 modules，JS 218.37 kB / CSS 72.69 kB） |
| `npm run tauri -- build --debug --no-bundle` | 0 | 由 `22ecf77` 构建 Debug EXE，SHA-256 `568af3e…bbbf8`，16,754,176 字节 |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m2-close-target.ps1` | 0 | **35 PASS / 0 FAIL**，`M2_CLOSE_TARGET=PASS`；正常双实例关闭、错误身份拒绝、启动前与清理前身份复验均 PASS |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m2-close-target-guard.ps1` | 0 | **25 PASS / 0 FAIL**，`M2_CLOSE_GUARD=PASS`；Junction 父级输出目录在写入/启动前被拒绝 |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow -ExePath "target\debug\workmanager.exe" -OutputDir <uat-root>` | 0 | `M2_DEBUG_UI_E2E=PASS`：首轮 **339 PASS / 0 FAIL / 1 SKIP**、最小窗口 **37 / 0 / 1 SKIP**、重启轮 **48 / 0 / 0**、DB 探针 **77 PASS / 0 FAIL**、两次真实关闭退出码 **0 / 0**、`IsIconic=True` |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow -ExePath <external-exe> -OutputDir <uat-root>` | 0 | 同上：339 + 37 + 48 项 PASS、DB 探针 77 PASS、关闭 0/0；证据 `exe.path` / `exePath` / `command` 均为 `<external-exe>` |
| `git diff --check` | 0 | 无空白错误（修正了上一轮工作树中 README 被整体转成 CRLF 的噪声） |

### 10.4 联测证据（仓库内，全部为虚构数据）

- 仓库内 E2E：[run-summary.json](M2-assets/e2e-20261204-1215/run-summary.json)（`headCommit=22ecf77`、`exitCode=0`、`exe.path=target/debug/workmanager.exe`、报告内 339/37/48、DB 77、关闭 0/0）、[m2-ui.json](M2-assets/e2e-20261204-1215/evidence/m2-ui.json)（A16 24/24、A17 31/31）、[m2-ui-restart.json](M2-assets/e2e-20261204-1215/evidence/m2-ui-restart.json)（A16/A17 重启读回 6/6）、[m2-min-window.json](M2-assets/e2e-20261204-1215/evidence/m2-min-window.json)、[m2-ui-orchestration.json](M2-assets/e2e-20261204-1215/evidence/m2-ui-orchestration.json)、[DB 探针目录](M2-assets/e2e-20261204-1215/evidence/)、[截图](M2-assets/e2e-20261204-1215/screenshots/)。
- 仓库外 EXE E2E：[run-summary.json](M2-assets/e2e-ext-20261204-1210/run-summary.json)（`exe.path=<external-exe>`、`command` 中 `-ExePath "<external-exe>"`）、[m2-ui-orchestration.json](M2-assets/e2e-ext-20261204-1210/evidence/m2-ui-orchestration.json)（`exePath=<external-exe>`）、[截图](M2-assets/e2e-ext-20261204-1210/screenshots/)。
- 关闭专项：[summary.json](M2-assets/m2-close-20261204-1218/summary.json)。原始关闭日志被 `.gitignore` 的 `*.log` 规则排除，未入库；本轮复核以 `summary.json`、脚本源码和第 11 节修复后的 E2E 关闭结果为证据，**不宣称日志已脱敏入库**。

### 10.5 未验证项与限制（独立复核修复轮）

1. **R3 身份不一致未做故障注入：** “递归清理前身份不一致则停止删除”由代码路径与正常/拒绝两组运行覆盖创建后、启动前、清理前复验；本轮没有在两个实例运行期间替换 UAT 目录制造身份变化，因此该分支没有单独的真实故障注入证据。
2. **仅 Debug 端到端：** 本轮两次 E2E 均为 Debug 真实 WebView2，未重跑 Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端，不能写成 Release 通过。
3. **未受影响的联测沿用旧证据：** `VerifyCommon.ps1`、`inspect-release-ui.mjs`、`inspect-t1-02-ui.mjs`、`verify-t1-04-ui.ps1` 只做了 schema 10 → 11 的机械同步，本轮未执行；T1-02/T1-04/Release 的最近通过证据仍是 `08885ee`（schema 10），本报告不把新断言写成已通过。
4. **2 个 SKIP 不变：** 页面内无法可靠断言最小化状态（由编排脚本 Win32 `IsIconic=True` 覆盖）；860×640 下 WorkLogDialog 提交按钮初始需滚动（滚动后可点）。均未计为 PASS。
5. **migration 0011 尚未发布：** 旧库升级由真实 schema 8 夹具 E2E 与 schema 10 专项 Rust 测试覆盖；正式发布前仍需按发布流程复核升级路径。
6. **独立复核：** 第 10 节是修复自测证据，不构成独立复核通过；独立复核已在基线 `2d69e608` 上完成：R1/R3/R4 通过，R2 发现阻塞 B1（A17 依赖测试回写数据库），修复见第 11 节。用户验收与合并授权另行记录。

### 10.6 状态

- 固定代码提交：`22ecf77f84621ade38bb31aae180c16834e9fd7c`。本轮最终 HEAD 为证据与报告提交（推送后与 PR #22 `headRefOid` 一致）。
- 独立复核已在 `2d69e608` 上完成：R1、R3、R4 通过；R2 发现阻塞 B1（晚执行写导致 UI 与 DB 不一致，A17 依赖测试专用 IPC 回写数据库）。修复与复测见第 11 节。
- PR [#22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 在本轮交接时保持 **OPEN**，状态「**R2 阻塞已修复，待独立复核受影响用例**」；最终复核通过、用户验收通过并合并，见第 12 节。

## 11. 独立复核阻塞 B1 修复（2026-12-07）

### 11.1 复核发现

- 独立复核基线：`2d69e608cf5465db0aa5c79870314d2a07b3bf2b`（产品代码 `22ecf77`）；复核结论：R1、R3、R4 通过，R2 不通过。
- B1：`inspect-m2-ui.mjs` 的 A17 在释放 B 后先断言 `a17.lateSwitch.lateBackendWriteWasB`（DB 当前工作=B），而 DOM 保持 C；随后用测试专用 IPC `resyncC` 把数据库写回 C，才使 `finalUiAndDbCurrentC` 通过。该测法不能证明产品自身“界面最终与数据库一致”：若不执行 `resyncC`，重启会读回 B。
- 同轮复核观察：a14 延迟读取在 Request 阶段暂停，释放后实际读到 B 而非旧负载 A；R3 报告链接的两份关闭日志未入库且本地编码损坏；报告“本轮三次 E2E”与入库证据（两次）不一致。本报告已一并更正。

### 11.2 修复

- `src/lib/features/daily-work/workspace.svelte.ts`：写命令增加全局串行链。后发出的写命令等前一个写命令结束后才调用 IPC，保证数据库提交顺序等于用户操作顺序；已有的写序号、已应用写序号与写代际规则保留，用于读取乱序和写结果乱序。
- `scripts/verify/inspect-m2-ui.mjs` A17：点击 C 后断言 C 尚未发送（DB/DOM 仍为 A、切换对话框保持打开）；释放 B 后断言 B 先提交、C 随后提交，最终 DB 与 DOM 均为 C；删除 `resyncC` 和 `lateBackendWriteWasB`。
- 未修改 Rust Core、DTO、IPC 或 migration；未新增依赖。R1/R3 逻辑未受影响。

### 11.3 修复后实测

- 修复提交：`ddaaede90c7e9aebcf3eb54b6b4e6aa917af5e80`（`fix(M2): 串行化跨页写命令…`）。
- Debug EXE：`target/debug/workmanager.exe`，16,754,176 字节，SHA-256 `5d39beaaa619d64ecddf29c5c5b32a5ee1e3b07ceb131b713c5b157f0d4277ef`，mtime 2026-12-07 13:24:54。
- `cargo test --workspace`：退出码 0，**245 passed / 0 failed / 2 ignored**（ignored 仍为既有符号链接权限场景）。
- `npm run check`：退出码 0，svelte-check 0 errors / 0 warnings；Bridge 56 + 交叉契约 1 + 每日工作 Bridge 24；Design Token `files=34 violations=0`、正反向测试 49 通过。
- `npm run build`：退出码 0（196 modules，JS 218.44 kB / CSS 72.69 kB）。
- `npm run tauri -- build --debug --no-bundle`：退出码 0，生成上述 Debug EXE。
- 仓库内 EXE E2E（`-MinWindow`）：退出码 0，`M2_DEBUG_UI_E2E=PASS`；首轮 **338 PASS / 0 FAIL / 1 SKIP**、最小窗口 **37 / 0 / 1 SKIP**、重启轮 **48 / 0 / 0**、DB 探针 **77 PASS / 0 FAIL**、两次真实关闭退出码 **0 / 0**、`IsIconic=True`。
- 仓库外 EXE E2E：同上计数与退出码；`run-summary#exe.path` 与 `m2-ui-orchestration#exePath` 均为 `<external-exe>`，`command` 的 `-ExePath` 为 `<external-exe>`，SHA-256 与大小保留。
- A17 新断言：`a17.lateSwitch.cQueuedBehindB`、`uiStillAWhileCQueued`、`switchDialogStillOpen`、`uiAndDbCurrentC` 均 PASS；不再存在 `resyncC` 或 `lateBackendWriteWasB`。
- R3 关闭专项脚本本轮未改动；`test-m2-close-target.ps1` 35/35 与 `test-m2-close-target-guard.ps1` 25/25 沿用 `22ecf77` 证据（`m2-close-20261204-1218/summary.json`），新 EXE 的 E2E 也验证了两次真实关闭退出码 0/0。原始日志未入库的原因见 10.4。
- `git diff --check`：退出码 0。

证据（仓库内，全部为虚构数据）：

- 仓库内 EXE：[run-summary.json](M2-assets/e2e-20261207-r2fix/run-summary.json)（`headCommit=ddaaede`）、[m2-ui.json](M2-assets/e2e-20261207-r2fix/evidence/m2-ui.json)、[m2-ui-restart.json](M2-assets/e2e-20261207-r2fix/evidence/m2-ui-restart.json)、[DB 探针目录](M2-assets/e2e-20261207-r2fix/evidence/)、[截图](M2-assets/e2e-20261207-r2fix/screenshots/)。
- 仓库外 EXE：[run-summary.json](M2-assets/e2e-ext-20261207-r2fix/run-summary.json)（`exe.path="<external-exe>"`）、[m2-ui-orchestration.json](M2-assets/e2e-ext-20261207-r2fix/evidence/m2-ui-orchestration.json)（`exePath="<external-exe>"`）、[截图](M2-assets/e2e-ext-20261207-r2fix/screenshots/)。

### 11.4 未验证项与限制

1. **纯“B 先提交、响应后到”分支仍无法在本机构造：** WebView2 自定义协议在响应交付时执行后端命令；修复用写命令串行化保证写提交顺序等于发出顺序，从根上消除并发写倒置。A17 现在是“B 在途、C 排队，释放 B 后 C 才发送”的真实用户时序，不再依赖测试回写；但“后端已提交、响应被延迟”的传输层故障仍未单独注入。
2. **a14 旧读取负载：** 延迟读取在 Request 阶段暂停，释放后实际读到 B；`writeGeneration` 丢弃旧负载分支仍只有静态核对与既有回归，没有真实旧负载证据。
3. **R3 身份替换故障注入：** 仍未在两个实例运行期间替换 UAT 目录制造身份变化；由代码路径与正常/Junction 拒绝两组运行覆盖。
4. **Release 未验证：** 本轮仍只运行 Debug 真实 WebView2；Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端未重跑。
5. **关闭日志：** 原始日志未入库；报告不再链接或宣称其已脱敏。`summary.json` 与脚本源码是本轮可复核的 R3 证据。
6. **2 个 SKIP 不变：** 页面内最小化状态由 Win32 `IsIconic=True` 覆盖；最小窗口 WorkLogDialog 提交按钮初始需滚动。均未计为 PASS。
7. **独立复核状态：** 本节是修复自测；独立复核已在复核实测提交 `ad8725d` 上通过，见第 12 节。

## 12. 独立复核通过、用户验收与合并（2026-12-07）

### 12.1 修复后独立复核

- 复核会话在 `ad8725da19b11cde625899b89370a02ee5dbe549` 上完成复核：**R1、R2、R3、R4 全部通过，未发现可复现阻塞问题**。
- 复核实测：`cargo test --workspace` 退出码 0（245 passed / 0 failed / 2 ignored）；`npm run check` 退出码 0（svelte-check 0/0，Bridge 56 + 交叉契约 1 + 每日工作 Bridge 24，Design Token 34 files / 0 violations、49 tests）；`npm run build` 退出码 0（196 modules）；新 EXE 下 `test-m2-close-target.ps1` 35/35、`test-m2-close-target-guard.ps1` 25/25。
- 复核逐项解析新证据：`e2e-20261207-r2fix` 与 `e2e-ext-20261207-r2fix` 的 `headCommit=ddaaede`，EXE SHA-256 `5d39bea…`、16,754,176 字节、mtime 2026-12-07 13:24:54 与当前磁盘一致；首轮 338/0/1 SKIP、最小窗口 37/0/1、重启轮 48/0/0、DB 探针 77/0、关闭 0/0。
- A17 复核：`a17.*` 30/30；`a17.lateSwitch` 16/16，其中 `cQueuedBehindB`、`uiStillAWhileCQueued`、`switchDialogStillOpen`、`uiAndDbCurrentC` 均为 PASS；旧 `resyncedDbToC`、`lateBackendWriteWasB` 已不存在，场景体内没有测试专用写调用。`a16.*` 24/24、`a16.restart.*` 4/4、`a14.*` 21/21、重启轮 48/48 均通过。
- 沿用证据：`M2-assets/e2e-20261207-r2fix/`、`e2e-ext-20261207-r2fix/`；`m2-close-20261204-1218/summary.json`（旧 EXE 的 35/25 脚本证据，本轮用新 EXE 复跑一致）。复核会话未重跑完整 E2E，按证据自洽、EXE 对应与代码核对判定。
- 未验证：传输层“后端已提交、响应晚到”分支未单独构造；a14 旧读取负载未真实投递；写失败/永不 settle 无运行时单测；R3 身份替换故障注入未做；Release 未重跑；DTO 返回型写命令不在串行链内、依赖原有“await + refresh”。均不作为本轮阻塞。

### 12.2 用户验收

- 用户于 2026-12-07 实机验收**通过**。验收版本 `ad8725da19b11cde625899b89370a02ee5dbe549`；Debug EXE `target/debug/workmanager.exe`，16,754,176 字节，SHA-256 `5d39beaaa619d64ecddf29c5c5b32a5ee1e3b07ceb131b713c5b157f0d4277ef`。
- 验收重点：置顶与排序、安排今日与未来日期、切换/跳过后补录进度、重启读回、右上角最小化/最大化还原/关闭与 WorkManager 标题。用户未按项报告异常或未做项；已知遗留见 12.4，不阻塞本次验收。
- 用户明确授权合并 PR #22，并授权合并随后的 M2 状态同步文档 PR。

### 12.3 合并与 main 验证

- [PR #22](https://github.com/shuaikun853-dev/work-kanban/pull/22) 以合并提交 `4ac65db2f769976a76492408aab0e567d5566dbb` 合入 `main`；合并前核对 HEAD 仍为 `ad8725d`，与用户授权版本一致。
- main 验证：`git merge-base --is-ancestor ad8725d origin/main` 退出码 0；`crates/workmanager-core/migrations/0011_daily_plan_restore_watermark.sql` 存在于 main；`LATEST_SCHEMA_VERSION = 11`；M2 Core/IPC/前端与测试随合并进入 main。
- 状态同步：STATUS.md、DEVELOPMENT_PLAN.md 与本报告随 M2 收口文档 PR 更新；PR #22 已关闭为 MERGED。

### 12.4 遗留项

1. **Release 未验证：** 全部 M2 E2E 均为 Debug 真实 WebView2；Release 便携验证、Release 故障路径和 T1-02/T1-04 Release UI 端到端未在 schema 11 上重跑，不能写成 Release 已通过。
2. **M2 写命令串行链无超时：** 单个 IPC 永不 settle 时后续写命令会排队（读取不受影响）；后续使用中如持续无响应需记录处理。
3. **R2 传输层分支未单独构造：** “后端已提交、响应晚到”仍有静态核对与串行化结构性保证，但没有单独的响应延迟注入证据。
4. **R3 身份替换故障注入未做：** 递归清理前身份复验由代码路径与正常/Junction 拒绝两组运行覆盖，未在运行期间替换 UAT 目录制造身份变化。
5. **真实鼠标拖动：** 自动化使用真实 CDP DragEvent；用户整体验收通过、未按项报告异常，物理鼠标手感仍建议后续使用确认。
6. **最小窗口进度对话框：** 860×640 下提交按钮初始需在对话框内滚动，滚动后可点；记为 SKIP，不阻塞功能验收。
7. **原始关闭日志未入库：** `.gitignore` 排除 `*.log`；R3 以 `summary.json`、脚本源码和新 EXE 下 35/25 复跑结果为证据，不宣称日志已脱敏入库。
8. **迁移未发布：** 0009/0010/0011 已进入 main，但正式 Release 发布前仍需按发布流程复核旧库升级路径。
9. **M3 未启动：** M3 每日复盘与提醒登记为待启动，需用户另行明确授权；M2 合并不自动开始 M3 业务代码。

### 12.5 状态

- **M2 收口完成：** 独立复核通过、用户验收通过、PR #22 已合并 main `4ac65db`；main 含 M2 与 migration 0011（schema 11）。
- **M3：待启动**，等待用户另行启动。
