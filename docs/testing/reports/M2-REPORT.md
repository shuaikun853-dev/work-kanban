# M2 每日工作管理测试报告（M2-01 ～ M2-05）

**状态：** 开发自测通过，**待独立审计**。用户验收与合并授权另行记录。**PR：** [#22](https://github.com/shuaikun853-dev/work-kanban/pull/22)（未合并）。\
**分支：** `task/M2-daily-work-management`\
**基线：** main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8）\
**任务说明：** [M2-Daily-Work-Management.md](../../development/tasks/M2-Daily-Work-Management.md)\
**产品代码实测提交：** `929d3ead847c94f4826440071e1b1af0802078e9`（前端 `0313429`、后端 `3d4bddc`、迁移 `4c320ab`、验证工具 `929d3ea`；本报告与证据提交在其后，不改变产品代码）\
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

## 4. 自动化测试结果

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo test --workspace` | 0 | **237 passed / 0 failed / 2 ignored**（2 ignored 为既有符号链接权限场景，不计 PASS；新增 M2 集成测试 14 项、schema 8→10 迁移专项 2 项、IPC/上下文测试 7 项等） |
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `npm run check` | 0 | svelte-check 0 errors / 0 warnings；work-item-bridge 56 pass；title-cross-contract 1 pass；daily-work-bridge 24 pass；Design Token 检查 `files=34 violations=0`；design-token 正反向测试 49 pass |
| `npm run build` | 0 | Vite 构建成功（196 modules，JS 217.68 kB / CSS 72.69 kB） |
| `npm run tauri -- build --debug --no-bundle` | 0 | 生成 Debug EXE（SHA-256 见第 1 节） |
| `git diff --check` | 0 | 无空白错误 |

## 5. 逐项验收结果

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
8. **独立审计未进行：** 本报告是开发自测证据，不构成独立审计；用户验收与合并授权另行记录。

## 8. 下一步

- 本任务状态：**待独立审计**；创建 M2 PR 供独立审计与用户验收。
- 独立审计通过后交用户验收；合并须用户明确授权，AI 不合并 PR。
