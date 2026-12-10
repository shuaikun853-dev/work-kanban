# M4 历史查询与报表 — 开发自测与阶段联测报告

**任务：** M4-01 历史查询、M4-02 日报、M4-03 周报/月报与统计口径\
**所属阶段：** M4（历史查询与报表）\
**交付分支：** `task/M4-history-reports`\
**开工基线：** `origin/main` `6994c6106a5050be3a1b70c2c5efd51ac58b8425`（schema 12；M3 PR #24 合并后）\
**数据库：** schema 12 → **13**，新增 migration `0013_daily_report_snapshots`\
**当前状态：** 开发自测与阶段联测通过，**待独立审计**；用户验收、合并授权未开始，PR 保持开放。\
**交付 HEAD：** 代码/测试/脚本 `7983a3f`；文档与证据 `86dc9fb`；PR 最终 HEAD 以 PR #25 页面为准。\
**PR：** [#25](https://github.com/shuaikun853-dev/work-kanban/pull/25)（指向 `main`，保持开放）。\
**报告更新：** 2026-12-10

---

## 1. 交付范围

| 任务 | 交付 |
|---|---|
| M4-01 历史查询 | 新增「历史记录」页面：按工作事项、项目、业务日期、生命周期状态查询；区分事项生命周期与某日执行结果；展示当时的标题/项目、执行结果、简要进度、完整进度记录与状态历史 |
| M4-02 日报 | 新增「报告 → 日报」页面：按真实工作日期自动生成并保存日报；同日重复生成只保留一份；复盘完成或跳过时刷新对应日期；展示计划、完成、推进未完成、未执行、计划外、项目分布、简要进度与复盘状态；复盘未完成/跳过/无记录时明确显示「复盘未确认」 |
| M4-03 周报/月报 | 「报告 → 周报/月报」页面：自然周（周一至周日）与自然月；从每日快照派生；四项数字分别展示：唯一工作事项数、每日计划次数、每日实际执行次数、最终完成工作数量；展示涉及事项、完成/推进/未执行、项目分布、每日进度摘要和已有后续计划 |

明确未做：附件、清理、备份（M5）；图表和完成率；周期任务；自动推断完成；截止日期提醒；任何新的云同步或遥测。

---

## 2. 数据模型与生成规则

### 2.1 migration `0013_daily_report_snapshots`（schema 12 → 13）

```sql
CREATE TABLE daily_report_snapshots (
    work_date     TEXT PRIMARY KEY NOT NULL CHECK (work_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    review_status TEXT NOT NULL CHECK (review_status IN
                      ('not_started', 'pending', 'in_progress', 'completed', 'skipped')),
    summary_json  TEXT NOT NULL CHECK (json_valid(summary_json)),
    generated_at  TEXT NOT NULL,
    updated_at    TEXT NOT NULL
) STRICT;
```

- 每个工作日期最多一行；`ON CONFLICT(work_date) DO UPDATE` 只刷新同一份日报，`generated_at` 首次生成后不变。
- `summary_json` 保存内部 `schemaVersion`、工作日期、复盘状态、`no_work_confirmed` 和条目数组。条目保存稳定事项 ID、当时的标题、项目 ID/名称、来源（planned/unplanned）、执行结果、简要进度、下一步与顺序。
- 快照不使用外键；工作档案清理后仍能按当时的标题、项目、事项 ID 查询和统计。
- 读取时严格校验 JSON、`schemaVersion`、工作日期、复盘状态、来源和结果枚举；损坏快照返回 `report-snapshot-invalid`，不伪装成空日报。

### 2.2 日报生成

1. 只处理不晚于业务今天（Asia/Shanghai）的日期；未来日期返回 `report-date-future`。
2. 有真实 `daily_plans` 或 `daily_reviews` 的日期才生成快照；没有计划/复盘的日期不伪造空日报。
3. 来源：计划项使用计划当时的标题/项目快照列；复盘条目优先使用复盘当时的标题/项目快照；补录项使用复盘条目快照。
4. 简要进度取该工作日期最后一条 `work_logs` 的 `current_progress`，为空时回退 `what_done`；下一步取同一记录的 `next_step`。
5. 合并已保存快照：冻结首次记录的标题/项目/事项 ID；保留已确认结果和摘要；新数据缺失（如档案清理后标题快照仍在但事项 ID 变 NULL）时沿用旧值；已记录但当前来源不再返回的条目保留，不丢历史。
6. 应用启动时执行 `ReportsService::backfill`，为所有已有真实计划/复盘的历史日期补齐缺失日报；页面读取时再次按需补齐。已有 schema 12 库无需手工建日报。

### 2.3 统计口径（最关键）

| 数字 | 口径 | 实现 |
|---|---|---|
| 唯一工作事项数量 | 按稳定事项 ID 去重 | 期间所有快照条目的 `workItemId` 去重；无 ID 的旧记录按标题回退分组，不合并不同 ID |
| 每日计划次数 | 工作日期 × 事项 ID 的组合 | 统计 `source=planned` 的条目总数；同一事项多天各计一次 |
| 每日实际执行次数 | 确有执行的复盘明细 | 统计 `result=completed` 或 `progressed` 的条目（含计划外补录）；`not_executed` 和未确认不计 |
| 最终完成工作数量 | 统计期内实际进入「已完成」的事项 ID 去重 | 统计期间出现 `result=completed` 的唯一事项 ID；完成后在后续日期再次出现不重复计数 |

日报的「已完成/有推进/未执行/未确认」只统计**计划项**；计划外补录单独显示并单独计数，避免与计划项混淆。周报/月报的「完成事项」同时包含计划项和计划外补录中完成的事项。

自然周按周一至周日（`weekday.num_days_from_monday`）；月报按自然月 1 日至月末；锚点日期均由前端以 `YYYY-MM-DD` 传入，Core 统一解释。

---

## 3. 代码交付

### Rust Core（`crates/workmanager-core`）

- `reports/model.rs`：`DailyReport`、`ReportItem`、`PeriodReport`、`PeriodItem`、`PeriodDay`、`FollowUpPlan`、`HistoryResult`、`HistoryQuery` 等 camelCase 读模型；内部 `SnapshotBody` / `SnapshotEntry`。
- `reports/repository.rs`：日报快照、计划/复盘快照、当日进度、工作事项/项目、进度记录和状态历史的参数化 SQL。
- `reports/service.rs`：日报生成与合并、启动/按需补齐、自然周/自然月聚合、四项统计、四种历史查询维度。
- `reports/error.rs`：`report-date-invalid`、`report-date-future`、`report-period-invalid`、`report-date-range-invalid`、`report-status-invalid`、`report-snapshot-invalid`、`database-sqlite-error`。
- `database/migrations.rs`：`LATEST_SCHEMA_VERSION = 13`，登记 `0013_daily_report_snapshots`。
- `lib.rs`：导出 `reports` 模块与 `ReportsService`。

### Tauri / IPC

- `src-tauri/src/app_state.rs`：`ReportContext`，与 M2/M3 共用同一把数据库锁。
- `src-tauri/src/commands/reports.rs`：4 个 typed IPC：
  - `get_daily_report({ workDate })`
  - `get_period_report({ period, anchorDate })`
  - `query_history({ workItemId?, projectId?, status?, fromDate?, toDate? })`
  - `list_history_work_items`
- `src-tauri/src/lib.rs`：注册命令；启动时 `ReportsService::backfill`，失败只记录 `backfill_reports_failed`，不阻止启动（页面读取会重试）。

### 前端

- `src/lib/contracts/reports.ts`：IPC 命令常量与 DTO 契约。
- `src/lib/bridge/reportsValidation.ts`：严格运行时校验（字段集合、枚举、日期、汇总数字重新计算一致、自然周/月边界、进度/状态历史归属）。
- `src/lib/bridge/reports.ts`：typed Bridge；统一转换 IPC 错误。
- `src/lib/presentation/reportFormat.ts`：执行结果、复盘状态与原因的中文展示文案。
- `src/lib/features/history/HistoryPage.svelte`：四维筛选、事项列表、按日期分组的执行记录、进度与状态历史详情。
- `src/lib/features/reports/ReportsPage.svelte`：日报/周报/月报切换、日期/周/月导航、统计卡、分组清单、项目分布、每日进度摘要、后续计划。
- `src/App.svelte`：用真实页面替换「历史记录」「报告」占位页；一级导航保持六个入口不变。

### 验证脚本

- 新增 `scripts/verify/seed-m4.py`、`probe-m4-db.py`、`cleanup-m4-archive.py`、`inspect-m4-ui.mjs`、`verify-m4-ui.ps1`。
- 新增 `scripts/quality/reports-bridge.test.mjs`，并接入 `npm run check`。
- 同步 schema 13 与 0013 到现用验证脚本（见第 6 节）。

---

## 4. 逐项验收（A1～A5）

证据目录：[M4-assets/e2e-20261210-124436](M4-assets/e2e-20261210-124436/)。真实界面联测共 **62/62 PASS**：首轮 36/36、清理后 12/12、编排检查 14 项（13 项写入 `m4-e2e-summary.json`，第 14 项为汇总文件写入自检）。

| 编号 | 验收内容 | 结果 | 证据与实测 |
|---|---|---|---|
| A1 | 从真实界面分别按事项、项目、日期、状态查到同一组虚构历史数据 | **通过** | 按事项 `m4-item-daily-a`：1 个事项、1 条执行记录，标题「虚构日报完成事项」、结果「已完成」、复盘已确认、进度「全部完成」；详情显示进度记录和状态历史「确认完成/安排日期」。按项目「虚构客户项目」：5 个事项、9 条执行记录；按日期 2026-12-08：4 条执行记录（完成 2、推进 1、未执行 1，含 1 条计划外）；按状态「已完成」：5 个事项、9 条记录，条目只属于这 5 个稳定 ID。同一事项在四个维度均能查到。证据 `m4-first-history-item.png`、`m4-first-history-date.png`、`m4-ui-first.json` 的 `a1.*`。 |
| A2 | 日报展示完成、推进、未执行、计划外、无工作与复盘未确认；重复生成及重启后一致 | **通过** | 2026-12-08：计划 3、完成 1、推进 1、未执行 1、计划外 1、未确认 0；分组与简要进度正确。连续点击「刷新」两次，统计与条目指纹一致；重启并模拟档案清理后读回仍一致（`a2.restart.dailyStable`）。2026-12-05「昨天没有工作」：复盘已确认、未执行 1、页面明确显示没有工作。2026-12-09 跳过、2026-12-07 待复盘、2026-12-04 无复盘：均显示「复盘未确认」，未确认数均为 1。证据 `m4-first-daily-1208.png`、`m4-ui-first.json` 的 `a2.*`、`m4-ui-cleaned.json` 的 `a2.restart.*`。 |
| A3 | 同一事项连续五天每天计划并执行，第五天完成；周报/月报四项数字 `1/5/5/1`；跨周跨月边界；同名不同 ID 分别计数 | **通过** | 2026-10-05～10-09 连续五天：周报（2026-10-05～10-11）和月报（2026-10）四项均为 **1/5/5/1**。跨周：2026-11-23～29 为 1/1/1/0，2026-11-30～12-06 为 4/5/3/0；跨月：2026-11 为 4/5/5/2，2026-12 为 9/8/4/2。同名「同名虚构工作」两个不同 ID：2026-11-16～22 周报 2/2/2/2，两个条目 ID 不同且都标记完成。证据 `m4-first-week-oct.png`、`m4-first-month-dec.png`、`m4-ui-first.json` 的 `a3.*`。 |
| A4 | 隔离测试库模拟工作档案已清理；原日期历史和报表仍能还原必要信息，去重结果保持正确 | **通过** | 只删除 `work_items`（开启外键，`work_logs` 12 条与状态历史 21 条按 schema 级联清理）；计划 15、计划项 18、复盘 14、复盘明细 18、日报快照 15 全部保留。重启后：2026-12-08 历史仍返回 4 条记录，稳定 ID、原标题、执行结果和进度摘要完整；日报统计与首轮一致；10 月周报/月报仍为 1/5/5/1，11 月 4/5/5/2，12 月 9/8/4/2。证据 `CLEANUP_M4_OK`、`m4-cleaned-history.png`、`m4-cleaned-daily.png`、`m4-ui-cleaned.json` 的 `a4.*`。 |
| A5 | 用虚构数据跑通「查历史 → 看日报 → 切周报和月报」的真实界面流程 | **通过** | 真实 WebView2 中依次点击左侧「历史记录」→「报告」→ 日报 → 周报 → 月报；页面存在性与导航检查 `a5.flow.*` 全部通过，截图见 `m4-first-history-item.png`、`m4-first-daily-1208.png`、`m4-first-week-oct.png`、`m4-first-month-dec.png`。复用 `guard-t1-04-path.ps1` 原生路径守卫和 `WORKMANAGER_TEST_PORTABLE_ROOT` 隔离测试入口。 |

### A6 migration / 回滚

| 编号 | 检查 | 结果 | 证据 |
|---|---|---|---|
| A6-01 | schema 12 旧库升级到 13，既有项目、事项、状态历史、计划、复盘、复盘明细、进度记录原样保留；新表为空；`schema_migrations` 记录 0013 | 通过 | `cargo test --package workmanager-core --test reports_migration`：2 passed；`reports_migration.rs::schema_twelve_upgrades_to_thirteen_and_preserves_existing_data` |
| A6-02 | 0013 内任意语句失败时整体回滚，`user_version` 保持 12、不留下半张表、既有数据不变 | 通过 | 同上 `failing_report_snapshot_migration_rolls_back_to_schema_twelve` |
| A6-03 | 每工作日最多一份日报；非法复盘状态和非 JSON 摘要被 CHECK 拒绝 | 通过 | 同上；`report_snapshot_constraints` 断言见测试代码 |

### A7 门禁命令（均在实际受测代码上执行）

完整命令、退出码和受测提交记录见 [gates-summary.txt](M4-assets/e2e-20261210-124436/gates-summary.txt)。

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --workspace` | **312 passed / 0 failed / 2 ignored**（2 个既有符号链接测试仍为 ignored） | 0 |
| `npm run check` | svelte-check 0 错误；work-item/title/daily-work/review/reports Bridge 契约测试全部通过；Design Token 49/49 | 0 |
| `npm run build` | Vite 构建成功（215 modules） | 0 |
| `cargo fmt --all -- --check` | 通过 | 0 |
| `cargo check --workspace --all-targets` | 通过 | 0 |
| `git diff --check` | 通过 | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m4-ui.ps1` | **62/62 PASS**（首轮 36、清理后 12、编排 14） | 0 |
| `npm run tauri -- build --debug --no-bundle` | Debug EXE 构建成功；SHA-256 `0EB96C20624751A41F663EF10155E6F3A23D83A75EEB7431726E3969F61B6901`，19,388,416 字节 | 0 |

M4 专项测试：

- `crates/workmanager-core/tests/reports.rs`：10 passed（A1 历史四维、A2 日报结果/未确认/改名冻结/重复生成、A3 四项口径/跨周跨月/同名不同 ID、A4 清理还原、补齐历史日报、筛选项）。
- `crates/workmanager-core/tests/reports_migration.rs`：2 passed。
- `scripts/quality/reports-bridge.test.mjs`：5 passed。

### A8 schema 13 受影响的现用验证脚本

已做机械同步（不改变各脚本原验证目的）：

- `VerifyCommon.ps1`、`inspect-t1-02-ui.mjs`、`inspect-release-ui.mjs`、`verify-t1-04-ui.ps1`：期望 schema 13、migrations 1～13、0013 名称。
- `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs`、`inspect-m2-ui.mjs`、`inspect-m2-min-window.mjs`、`inspect-t1-04-fault.mjs`、`inspect-t1-04-persistence.mjs`、`inspect-t1-04-ui.mjs`：schema 13 常量。
- `probe-m2-db.py`、`verify-m2-ui.ps1`：schema 8 → 13 升级口径。
- `probe-m3-db.py`、`seed-m3.py`、`seed-m1-02-in-progress.py`、`patch-m2-restore-time.py`：当前 schema 13。
- `seed-m2-schema8.py`：仅注释更新为“升级到 schema 13”，夹具本身仍创建 schema 8。

**未重跑声明：** 上述 M1/M2/M3/T1-04/Release 入口只完成常量同步和语法检查，未在本轮 schema 13 上重跑；不能写成它们已在 schema 13 通过。M4 E2E 只使用 M4 专属入口和共享原生路径守卫。

### A9 文档

- 本报告、`docs/STATUS.md`、`docs/development/DEVELOPMENT_PLAN.md`、`docs/architecture/TECHNICAL_DESIGN.md` 已同步。
- `docs/decisions/DECISIONS.md` 未新增决策：本轮没有新的用户决策；统计归属按 PRD 8.3、DEC-018～020 和工作日期口径实现。

---

## 5. 阶段联测环境

- Windows 10（本机）；Debug EXE 由 `npm run tauri -- build --debug --no-bundle` 构建并复制到隔离目录。
- 隔离根：`<test-root>/m4-e2e-20261210-124436`；真实路径在证据中脱敏为 `<test-root>`。
- 启动方式：`WORKMANAGER_TEST_PORTABLE_ROOT=<root>\app\data` + WebView2 CDP 端口；启动后通过健康检查核对 `runtimeMode=debug-test`、`dataRoot`、`databasePath` 和本轮 PID。
- 数据：13 个虚构事项、2 个虚构项目、15 个计划日期、14 次复盘、12 条进度记录；全部为虚构内容。
- 时钟：使用真实系统业务日期 2026-12-10；历史数据日期为 2026-10-05 至 2026-12-09，未使用 `WORKMANAGER_TEST_CLOCK_FILE`。

---

## 6. 验证中发现并修复的问题

1. **计划外完成事项未标记 `completed`（已修复）。** 首轮 E2E 在 12 月月报发现前端契约校验失败：`completedWorkItemCount=2`，但 `items.filter(completed).length=1`。原因是 `aggregate_period` 只在 `source=planned` 分支设置 `accumulator.completed`。修复为按执行结果统一设置 `completed/progressed`，并新增 Core 断言（计划内 + 计划外完成均计数）和 E2E `a4.monthDec.dedup`。这是阶段联测发现的真实统计缺陷，不是测试数据问题。
2. **清理脚本外键未开启（已修复）。** 首次 A4 清理使用 Python sqlite3 默认连接，`PRAGMA foreign_keys` 未开启，`work_items` 删除后留下孤立 `work_logs`/状态历史，导致重启后外键检查失败。清理脚本改为显式 `PRAGMA foreign_keys = ON`，并断言子记录级联为 0、`PRAGMA foreign_key_check` 为空。修复后 A4 通过。
3. **统计边界预期错误（已修正测试）。** 2026-11-30 当天有两条计划，跨周第二周正确口径为 4/5/3/0，不是 4/4/2/0；按真实快照修正测试断言，未改产品代码。
4. **日报等待条件竞态（已修正测试脚本）。** 从「无工作」切到「跳过」时两日计划数都为 1，原脚本只等计划数会读到旧状态；新增等待 `data-report-review` 状态后再断言。产品页面无问题。
5. **证据汇总数组被 PowerShell 展开为字符串（已修复测试辅助）。** `ConvertTo-M3SanitizedValue` 返回单元素数组时被展开；改为返回 `,$items` 后，`m4-e2e-summary.json` 的 `workItemIds`/`results` 保持数组。
6. **Debug EXE 必须用 Tauri CLI 构建（已修正流程）。** 直接 `cargo build` 的 Debug 二进制使用 `devUrl`，页面加载 `localhost:1420` 失败；改用 `npm run tauri -- build --debug --no-bundle`，E2E 首次真实页面联测才通过。该点在报告中如实记录，不是产品缺陷。

---

## 7. 实际加载的 Skill

宿主没有 `Ponytail` / `Matt Pocock Implement` 的 Skill 工具条目，按 AGENTS.md 要求读取并遵循上游 Markdown 原文：

| Skill | 级别/用途 | 上游 |
|---|---|---|
| Ponytail | full（默认）：最小完整实现、复用现有调用链、非平凡逻辑补测试 | `https://github.com/DietrichGebert/ponytail`，`main` `7820327f17ef3995a06f93d0dcf218245f5b350f`，读取 `skills/ponytail/SKILL.md` |
| Matt Pocock Implement | 代码任务主流程：理解规格、按纵向切片实现、类型检查与测试、完成后自查 | `https://github.com/mattpocock/skills`，`main` `1fffdf0c54d934d4cde43044cdf7477ec5284dfd`，读取 `skills/engineering/implement/SKILL.md` |
| Matt Pocock TDD | red → green、在公共接口测试、避免实现耦合 | 同上仓库，`skills/engineering/tdd/SKILL.md` |
| Matt Pocock Code Review | 实现完成后按 Standards / Spec 两轴自查 | 同上仓库，`skills/engineering/code-review/SKILL.md` |

实际应用：先在 `reports_migration.rs` / `reports.rs` 写失败测试（模块不存在、schema 仍为 12），再实现 migration、Core 服务、IPC、Bridge 和页面；补充 `reports-bridge.test.mjs` 严格契约测试；完成后按 Code Review 清单检查 diff、无调用代码和范围外改动。

---

## 8. 遗留问题与未验证项

1. **只完成 Debug 阶段联测：** 未构建/验证 Release 便携包；Release 的启动补齐、历史/报表页面和 DPI/最小窗口未在本轮重跑。
2. **E2E 使用 CDP DOM 点击和种子数据：** 未使用物理鼠标键盘；没有真实用户手工操作录屏。A1～A5 的界面路径是真实 WebView2 渲染和真实 IPC/数据库，但不是人工验收。
3. **A4 只模拟 `work_items` 删除：** M5 的完整清理（附件路径、详细日志、1 年每日数据、3 个月档案）尚未实现；本轮只证明日报快照不依赖工作事项外键、去重 ID 保留。
4. **历史「按状态」只针对当前仍存在的事项：** 档案清理后无法按生命周期状态筛选已清理事项；按日期/项目/事项 ID 仍能查到快照。符合“工作档案清理后保留每日历史”的目标，但不是完整的归档搜索。
5. **补录项目 ID 解析边界：** 计划外条目在首次生成快照时，只有当前事项项目名称与复盘快照项目名称一致才回填 `project_id`；若补录后立即改派再首次生成日报，项目 ID 可能为空（项目名称仍保留）。
6. **快照合并保留未匹配旧条目：** 计划项被删除（M4 没有删除计划项入口）时旧快照条目会继续保留；这是有意的“不丢历史”，但同一天重新添加同名计划可能出现两条记录。
7. **启动补齐为逐日生成：** 大量历史日期会在启动时增加耗时；个人使用规模可接受，未做批量 SQL 优化。
8. **`summary_json` 内部结构未版本化迁移：** 当前 `schemaVersion=1`；未来字段变化需要在读取处兼容或新增迁移。
9. **统计归属规则：** 周报/月报的“最终完成工作数量”按工作日期（复盘结果 `completed`）归属，不按复盘确认时刻；这是为满足跨周/跨月口径和 A3 的实现规则，已写入技术设计第 11 节，不是新的用户决策。
10. **未新增图表/完成率：** 按产品要求只展示紧凑列表和数字。
11. **初始化/重启耗时：** E2E 启动 Debug 实例约数秒；未测量 Release 冷启动。

---

## 9. 交付状态

- 开发自测：**通过**。
- 阶段联测 A1～A5：**通过**。
- 独立审计：**未开始**。
- 用户验收：**未开始**。
- 合并授权：**未取得**；PR 保持开放，等待独立审计和用户验收。

下一步：独立审计；按审计意见定向修复；用户验收后由用户决定合并与 M5 启动。
