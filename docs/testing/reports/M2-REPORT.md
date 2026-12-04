# M2 每日工作管理测试报告（M2-01 ～ M2-05）

**状态：** 开发自测通过（基线 `5f8e91c`）；M2 独立审计六项修复已完成修复自测（产品代码 `ed29cf6`、验证脚本 `08885ee`），**待独立复核**。用户验收与合并授权另行记录。**PR：** [#22](https://github.com/shuaikun853-dev/work-kanban/pull/22)（未合并）。\
**分支：** `task/M2-daily-work-management`\
**基线：** main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8）\
**任务说明：** [M2-Daily-Work-Management.md](../../development/tasks/M2-Daily-Work-Management.md)\
**开发自测实测提交（第 1～8 节）：** `929d3ead847c94f4826440071e1b1af0802078e9`（前端 `0313429`、后端 `3d4bddc`、迁移 `4c320ab`、验证工具 `929d3ea`；第 1～8 节报告与证据提交在其后，不改变产品代码）\
**审计修复实测提交（第 9 节）：** 产品代码 `ed29cf6`、验证脚本与 E2E `08885ee`；新证据 `M2-assets/e2e-20261204-080622/`；审计基线为 `5f8e91c`\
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
8. **独立审计：** 独立审计已在开发自测基线 `5f8e91c` 上进行并发现六项问题；六项修复的自测证据见第 9 节，仍待独立复核。用户验收与合并授权另行记录。

## 8. 下一步

- 开发自测与审计修复自测均已完成；当前状态：**待独立复核**（第 9 节）。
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
