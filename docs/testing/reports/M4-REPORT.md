# M4 历史查询与报表 — 开发自测、阶段联测与定向修复报告

**任务：** M4-01 历史查询、M4-02 日报、M4-03 周报/月报与统计口径\
**所属阶段：** M4（历史查询与报表）\
**交付分支：** `task/M4-history-reports`\
**开工基线：** `origin/main` `6994c6106a5050be3a1b70c2c5efd51ac58b8425`（schema 12；M3 PR #24 合并后）\
**数据库：** schema 12 → **13**，新增 migration `0013_daily_report_snapshots`\
**当前状态：** 第三轮独立审计不通过（1 项 P2：周报/月报把复盘确认完成误计为生命周期最终完成）；已完成该项定向修复，**待第四轮（最终）独立复核**；用户验收、合并授权未开始，PR 保持开放。\
**本次修复基线 HEAD：** `becbd099efdf3c19addb51ab937904561a8b9e24`；第三轮独立审计 P2 的代码/测试提交与文档/证据提交见第 12 节，最终 HEAD 以 PR #25 页面为准。\
**交付 HEAD：** 第一轮交付代码/测试/脚本 `7983a3f`；文档与证据 `86dc9fb`；第二轮修复提交见第 10 节；第三轮修复提交见第 11 节；第三轮独立审计 P2 修复提交见第 12 节。\
**PR：** [#25](https://github.com/shuaikun853-dev/work-kanban/pull/25)（指向 `main`，保持开放）。\
**报告更新：** 2026-12-11（第三轮独立审计 P2 定向修复）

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
- `summary_json` 保存内部 `schemaVersion`、工作日期、复盘状态、`no_work_confirmed`、条目数组，以及该工作日期（Asia/Shanghai）实际进入「已完成」的 `completedItems`（稳定 ID、当时的标题与项目名）。条目保存稳定事项 ID、当时的标题、项目 ID/名称、来源（planned/unplanned）、执行结果、简要进度、下一步与顺序。`completedItems` 是可加字段；旧快照缺该字段时按空集读取，刷新时由生命周期事件补齐。
- 快照不使用外键；工作档案清理后仍能按当时的标题、项目、事项 ID 查询和统计。
- 读取时严格校验 JSON、`schemaVersion`、工作日期、复盘状态、来源和结果枚举；损坏快照返回 `report-snapshot-invalid`，不伪装成空日报。

### 2.2 日报生成

1. 只处理不晚于业务今天（Asia/Shanghai）的日期；未来日期返回 `report-date-future`。
2. 有真实 `daily_plans`、`daily_reviews` 或生命周期完成事件的日期才生成快照；三者都没有的日期不伪造空日报。只有完成事件、没有计划条目的日期也生成快照，保证 M1 直接完成计入当天。
3. 来源：计划项使用计划当时的标题/项目快照列；复盘条目优先使用复盘当时的标题/项目快照；补录项使用复盘条目快照。
4. 简要进度取该工作日期最后一条 `work_logs` 的 `current_progress`，为空时回退 `what_done`；下一步取同一记录的 `next_step`。
5. 合并已保存快照：冻结首次记录的标题/项目/事项 ID；保留已确认结果和摘要；新数据缺失（如档案清理后标题快照仍在但事项 ID 变 NULL）时沿用旧值；已记录但当前来源不再返回的条目保留，不丢历史。
6. 应用启动时执行 `ReportsService::backfill`，为所有已有真实计划/复盘/生命周期完成事件的历史日期补齐缺失日报；页面读取时再次按需补齐。已有 schema 12 库无需手工建日报。
7. 周报、月报和历史查询统一经过 `ensure_range`：范围内已有真实来源的日报快照会重新生成并合并，保证复盘完成、跳过复盘、计划外补录、进度摘要或生命周期完成事件变化后，不先打开日报页面也能读到最新结果；`generated_at` 首次生成后不变。
8. 完成事件按业务日期归入快照：M3 复盘确认完成归回被复盘的工作日期；M1 直接完成按事件时刻的 Asia/Shanghai 日期。刷新时完成事项只增不减，工作档案清理后事件被级联删除仍保留已记录事实。

### 2.3 统计口径（最关键）

| 数字 | 口径 | 实现 |
|---|---|---|
| 唯一工作事项数量 | 按稳定事项 ID 去重 | 期间快照条目与完成快照中的 `workItemId` 合并去重；仅由生命周期完成事件形成的期间事项也计入（无条目的完成事项仍出现在 `items`，保证唯一数与条目数一致）；无 ID 的旧记录按标题回退分组，不合并不同 ID |
| 每日计划次数 | 工作日期 × 事项 ID 的组合 | 统计 `source=planned` 的条目总数；同一事项多天各计一次 |
| 每日实际执行次数 | 确有执行的复盘明细 | 统计 `result=completed` 或 `progressed` 的条目（含计划外补录）；`not_executed` 和未确认不计 |
| 最终完成工作数量 | 统计期内生命周期实际进入「已完成」的唯一事项 ID | `work_item_history.event_type='completed'` 事件按业务日期归入日报快照的 `completedItems`；M3 复盘确认归回被复盘工作日期，M1 直接完成按事件时刻 Asia/Shanghai 日期；不依赖 `result=completed`，不把 `progressed` 当完成，同一 ID 只计一次；周报/月报聚合只读快照 `completedItems`，不复用日报完成事实集合（第三轮审计 P2 修复） |
| 日报/每日摘要完成数量 | 当天完成事项的并集，按稳定 ID 去重 | 快照 `completedItems`（生命周期完成事实）+ 复盘条目 `result=completed`；没有计划条目的完成事件也计入；周报/月报每日摘要与同日日报取数一致 |

日报的「有推进未完成 / 未执行 / 未确认」只统计**计划项**；「已完成」统计当天全部完成事项（计划内、计划外以及没有计划条目的完成事实），计划外补录单独显示并单独计数。已存在完成事实的计划项不再计为未确认。周报/月报的「完成事项」同时包含计划项和计划外补录中完成的事项。

自然周按周一至周日（`weekday.num_days_from_monday`）；月报按自然月 1 日至月末；锚点日期均由前端以 `YYYY-MM-DD` 传入，Core 统一解释。

---

## 3. 代码交付

### Rust Core（`crates/workmanager-core`）

- `reports/model.rs`：`DailyReport`、`ReportItem`、`PeriodReport`、`PeriodItem`、`PeriodDay`、`FollowUpPlan`、`HistoryResult`、`HistoryQuery` 等 camelCase 读模型；内部 `SnapshotBody` / `SnapshotEntry` / 公开 `CompletedItem`。`ReportItem.lifecycleCompleted` 与 `DailyReport.completedItems` 暴露当天完成事实；`completedCount` 为去重后的完成事项数。`HistoryWorkItem.lifecycleStatus` 对当前事项为字符串，对只存在于快照的已清理事项为 `null`。
- `reports/repository.rs`：日报快照、计划/复盘快照、当日进度、工作事项/项目、进度记录和状态历史的参数化 SQL；生命周期完成事件查询；历史计划读取不再套用 M2 恢复水位可见性过滤。
- `reports/service.rs`：日报生成与合并、范围内已有快照刷新、完成事件业务日期归属、启动/按需补齐、自然周/自然月聚合、四项统计、四种历史查询维度；日报与每日摘要共用 `completed_facts` 去重完成口径；只有完成事件、没有计划/复盘的日期也生成日报；项目筛选与当前生命周期状态分别计算后取 AND。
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

- `src/lib/contracts/reports.ts`：IPC 命令常量与 DTO 契约（含 `completedItems`、`lifecycleCompleted`）。
- `src/lib/bridge/reportsValidation.ts`：严格运行时校验（字段集合、枚举、日期、汇总数字重新计算一致、完成事实去重与条目一致性、自然周/月边界、进度/状态历史归属）。
- `src/lib/bridge/reports.ts`：typed Bridge；统一转换 IPC 错误。
- `src/lib/presentation/reportFormat.ts`：执行结果、复盘状态与原因的中文展示文案。
- `src/lib/features/history/HistoryPage.svelte`：四维筛选、事项列表、按日期分组的执行记录、进度与状态历史详情；事项选项同时包含只存在于快照的已清理事项，并标注「档案已清理」。
- `src/lib/features/reports/ReportsPage.svelte`：日报/周报/月报切换、日期/周/月导航、统计卡、分组清单、项目分布、每日进度摘要、后续计划；「已完成」分组与徽标按复盘结果或生命周期完成事实展示，「当天完成（无日报条目）」单独展示无条目完成事实。
- `src/App.svelte`：用真实页面替换「历史记录」「报告」占位页；一级导航保持六个入口不变。

### 验证脚本

- 新增 `scripts/verify/seed-m4.py`、`probe-m4-db.py`、`cleanup-m4-archive.py`、`inspect-m4-ui.mjs`、`verify-m4-ui.ps1`。
- 新增 `scripts/quality/reports-bridge.test.mjs`，并接入 `npm run check`。
- 同步 schema 13 与 0013 到现用验证脚本（见第 6 节）。

---

## 4. 逐项验收（A1～A5）

第二轮修复后证据目录：[M4-assets/e2e-20261210-185543](M4-assets/e2e-20261210-185543/)。该轮真实界面联测的项目数应按 JSON 内部数据计为 **80/80**（首轮 42、P1 复盘刷新 9、清理后 14、编排检查 15）；原报告与门禁的 81 来自汇总文件写入后追加的一项自检，未进入 JSON，本轮已更正（见第 11.3 节）。第一轮 62/62 的证据保留在 [M4-assets/e2e-20261210-124436](M4-assets/e2e-20261210-124436/)，作为历史记录。

第三轮修复后证据目录：[M4-assets/e2e-20261210-211903](M4-assets/e2e-20261210-211903/) 与 [M4-assets/e2e-20261210-212109](M4-assets/e2e-20261210-212109/)，两轮均为 **83/83 PASS**（首轮 45、P1 复盘刷新 9、清理后 14、编排检查 15）。

| 编号 | 验收内容 | 结果 | 证据与实测 |
|---|---|---|---|
| A1 | 从真实界面分别按事项、项目、日期、状态查到同一组虚构历史数据 | **通过** | 按事项 `m4-item-daily-a`：1 个事项、1 条执行记录，标题「虚构日报完成事项」、结果「已完成」、复盘已确认、进度「全部完成」；详情显示进度记录和状态历史「确认完成/安排日期」。按项目「虚构客户项目」：5 个事项、9 条执行记录；按日期 2026-12-08：17 个当前事项、4 条执行记录（完成 2、推进 1、未执行 1，含 1 条计划外）；按状态「已完成」：7 个事项、9 条记录，条目只属于该范围内 5 个稳定 ID。同一事项在四个维度均能查到。新增历史选项包含 17 个稳定 ID（清理后仍为 17 个）。证据 `m4-first-history-item.png`、`m4-first-history-date.png`、`m4-ui-first.json` 的 `a1.*`。 |
| A2 | 日报展示完成、推进、未执行、计划外、无工作与复盘未确认；重复生成及重启后一致 | **通过** | 2026-12-08：计划 3、完成 2、推进 1、未执行 1、计划外 1、未确认 0；完成 2 = 计划内确认完成 1 + 计划外补录完成 1，与周报每日摘要「计划 3 · 完成 2」一致。连续点击「刷新」两次，统计与条目指纹一致；重启并模拟档案清理后读回仍一致（`a2.restart.dailyStable`）。2026-12-05「昨天没有工作」：复盘已确认、未执行 1、页面明确显示没有工作。2026-12-09 跳过、2026-12-07 待复盘、2026-12-04 无复盘：均显示「复盘未确认」，未确认数均为 1。2026-09-22 M1 直接完成、没有复盘：计划 1、完成 1、未确认 0，条目显示「已完成」且 `data-lifecycle-completed=true`（`p2-03.m1Daily`）。证据 `m4-first-daily-1208.png`、`m4-first-daily-m1-completion.png`、`m4-ui-first.json` 的 `a2.*`/`p2-03.m1Daily`、`m4-ui-cleaned.json` 的 `a2.restart.*`。 |
| A3 | 同一事项连续五天每天计划并执行，第五天完成；周报/月报四项数字 `1/5/5/1`；跨周跨月边界；同名不同 ID 分别计数 | **通过** | 2026-10-05～10-09 连续五天：周报（2026-10-05～10-11）和月报（2026-10）四项均为 **1/5/5/1**。跨周：2026-11-23～29 为 1/1/1/0，2026-11-30～12-06 为 4/5/3/0；跨月：2026-11 为 4/5/5/2，2026-12 为 9/8/4/2。同名「同名虚构工作」两个不同 ID：2026-11-16～22 周报 2/2/2/2，两个条目 ID 不同且都标记完成。证据 `m4-first-week-oct.png`、`m4-first-month-dec.png`、`m4-ui-first.json` 的 `a3.*`。 |
| A4 | 隔离测试库模拟工作档案已清理；原日期历史和报表仍能还原必要信息，去重结果保持正确；已清理事项仍可按稳定 ID 查询 | **通过** | 只删除 `work_items`（开启外键，`work_logs` 12 条与状态历史 30 条按 schema 级联清理）；计划 19、计划项 22、复盘 15、复盘明细 19、日报快照 20 全部保留。重启后：2026-12-08 历史仍返回 4 条记录，稳定 ID、原标题、执行结果和进度摘要完整；17 个已清理事项仍出现在历史筛选项并标注「档案已清理」，按 `m4-item-daily-a` 稳定 ID 查到 1 条原标题/项目/完成结果记录；日报统计与首轮一致；10 月周报/月报仍为 1/5/5/1，11 月 4/5/5/2，12 月 9/8/4/2；09-23 与 09-22 快照的 `completedItemCount` 在清理后仍为 1。证据 `CLEANUP_M4_OK`、`m4-cleaned-history.png`、`m4-cleaned-daily.png`、`m4-ui-cleaned.json` 的 `a4.*`/`p2-05.*`、`m4-e2e-summary.json` 的探针数据。 |
| A5 | 用虚构数据跑通「查历史 → 看日报 → 切周报和月报」的真实界面流程 | **通过** | 真实 WebView2 中依次点击左侧「历史记录」→「报告」→ 日报 → 周报 → 月报；页面存在性与导航检查 `a5.flow.*` 全部通过，截图见 `m4-first-history-item.png`、`m4-first-daily-1208.png`、`m4-first-week-oct.png`、`m4-first-month-dec.png`。复用 `guard-t1-04-path.ps1` 原生路径守卫和 `WORKMANAGER_TEST_PORTABLE_ROOT` 隔离测试入口。 |

### A6 migration / 回滚

| 编号 | 检查 | 结果 | 证据 |
|---|---|---|---|
| A6-01 | schema 12 旧库升级到 13，既有项目、事项、状态历史、计划、复盘、复盘明细、进度记录原样保留；新表为空；`schema_migrations` 记录 0013 | 通过 | `cargo test --package workmanager-core --test reports_migration`：2 passed；`reports_migration.rs::schema_twelve_upgrades_to_thirteen_and_preserves_existing_data` |
| A6-02 | 0013 内任意语句失败时整体回滚，`user_version` 保持 12、不留下半张表、既有数据不变 | 通过 | 同上 `failing_report_snapshot_migration_rolls_back_to_schema_twelve` |
| A6-03 | 每工作日最多一份日报；非法复盘状态和非 JSON 摘要被 CHECK 拒绝 | 通过 | 同上；`report_snapshot_constraints` 断言见测试代码 |

### A7 门禁命令（均在实际受测代码上执行）

完整命令、退出码和受测提交记录见 [gates-summary.txt](M4-assets/e2e-20261210-212109/gates-summary.txt) 与 [gates-run.txt](M4-assets/e2e-20261210-212109/gates-run.txt)。

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --workspace` | **324 passed / 0 failed / 2 ignored**（33 个测试套件；2 个既有符号链接测试仍为 ignored） | 0 |
| `cargo test --package workmanager-core --test reports` | **22 passed / 0 failed**（新增 3 项，扩展 6 项既有测试断言） | 0 |
| `cargo test --package workmanager-core --test reports_migration` | **2 passed / 0 failed** | 0 |
| `npm run check` | svelte-check 0 错误；work-item/title/daily-work/review/reports Bridge 契约测试全部通过（reports 7 项）；Design Token 49/49 | 0 |
| `npm run build` | Vite 构建成功（215 modules） | 0 |
| `cargo fmt --all -- --check` | 通过 | 0 |
| `cargo check --workspace --all-targets` | 通过 | 0 |
| `git diff --check` | 通过 | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m4-ui.ps1` | 连续两轮 **83/83 PASS**（首轮 45、P1 刷新 9、清理后 14、编排 15），两轮使用各自全新的隔离数据库 | 0 / 0 |
| `npm run tauri -- build --debug --no-bundle` | Debug EXE 构建成功；SHA-256 `18CE02B483D35D0135036157038F0E15BE44529132C5A1154870C8D1203D102E`，19,652,608 字节 | 0 |

M4 专项测试：

- `crates/workmanager-core/tests/reports.rs`：22 passed（第二轮 19 项；第三轮新增「M1 完成无计划」「M1+M3 去重」「跨自然日归属」3 项，并扩展 6 项既有测试断言）。
- `crates/workmanager-core/tests/reports_migration.rs`：2 passed。
- `scripts/quality/reports-bridge.test.mjs`：7 passed（新增「M1 直接完成接受未确认结果 + 完成事实」严格契约，并扩展完成事实一致性、重复 ID 拒绝用例）。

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
- 隔离根：`<test-root>/m4-e2e-20261210-185543`；真实路径在证据中脱敏为 `<test-root>`。
- 启动方式：`WORKMANAGER_TEST_PORTABLE_ROOT=<root>\app\data` + WebView2 CDP 端口；启动后通过健康检查核对 `runtimeMode=debug-test`、`dataRoot`、`databasePath` 和本轮 PID。
- 数据：17 个虚构事项、2 个虚构项目、19 个计划日期、15 次复盘、12 条进度记录；全部为虚构内容。
- 时钟：使用真实系统业务日期 2026-12-10；历史数据日期为 2026-09-15 至 2026-12-09，未使用 `WORKMANAGER_TEST_CLOCK_FILE`。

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

第二轮定向修复沿用同一 Skill 版本：先在 `tests/reports.rs` 写 7 个失败断言并取得 Red（`cargo test --package workmanager-core --test reports`：11 passed / 7 failed，退出码 101），再最小修改 Core 与前端契约，最后用 Code Review 清单检查是否越界、是否新增无调用抽象和是否保留既有 M1～M3 规则。

第三轮独立审计 P2 修复（2026-12-11）重新读取上游 Skill 原文：Ponytail `main` `2f9ecb8af28c4a9382bf2004710a1b1078dc1ffb` 的 `skills/ponytail/SKILL.md`（full 级别）；Matt Pocock Skills `main` `de544d8daf3a6da0c6e55fee8b0c136bef0b1b8e` 的 `skills/engineering/implement/SKILL.md`、`skills/engineering/tdd/SKILL.md` 与 `skills/engineering/code-review/SKILL.md`。按 TDD 先写回归测试取得 Red，再对 `aggregate_period()` 做最小修改，完成后按 Code Review 两轴（标准 / 规格）自查。

**第二轮 Red 原始日志缺失（如实记录）：** 上述 `11 passed / 7 failed，退出码 101` 没有保存原始执行输出。第三轮开始前已检索仓库内忽略目录、`docs/testing/reports`、Git 历史（含 stash 与 fsck 悬挂对象）和本机测试目录，未找到可复核的第二轮 Red 日志；该数字只能作为开发会话记录，不能作为可复核证据。第三轮没有伪造或补写该日志，也没有为此回退代码。第三轮自身的 Red 已保存原始输出（第 11.4 节），第三轮独立审计 P2 修复的 Red 已保存原始输出（第 12.3 节）。

---

## 8. 遗留问题与未验证项

1. **只完成 Debug 阶段联测：** 未构建/验证 Release 便携包；Release 的启动补齐、历史/报表页面和 DPI/最小窗口未在本轮重跑。
2. **E2E 使用 CDP DOM 点击和种子数据：** 未使用物理鼠标键盘；没有真实用户手工操作录屏。A1～A5 的界面路径是真实 WebView2 渲染和真实 IPC/数据库，但不是人工验收。
3. **A4 只模拟 `work_items` 删除：** M5 的完整清理（附件路径、详细日志、1 年每日数据、3 个月档案）尚未实现；本轮只证明日报快照不依赖工作事项外键、去重 ID 保留。
4. **历史「按状态」只针对当前仍存在的事项：** 档案清理后已清理事项仍出现在历史筛选项并可标注「档案已清理」后按稳定 ID 查询，但「生命周期状态」筛选仍只对当前存在的事项生效；不为已清理事项虚构状态。选择已清理事项时，当前事项面板显示 0 个事项，执行记录仍按稳定 ID 返回；不恢复已删除的进度日志。没有任何日报条目、只由生命周期完成事件保留的已清理事项不会进入事项下拉，其完成数量仍由快照 `completedItems` 计入周报/月报。按日期/项目/事项 ID 仍能查到快照，不是完整的归档搜索。
5. **补录项目 ID 解析边界：** 计划外条目在首次生成快照时，只有当前事项项目名称与复盘快照项目名称一致才回填 `project_id`；若补录后立即改派再首次生成日报，项目 ID 可能为空（项目名称仍保留）。
6. **快照合并保留未匹配旧条目：** 计划项被删除（M4 没有删除计划项入口）时旧快照条目会继续保留；这是有意的“不丢历史”，但同一天重新添加同名计划可能出现两条记录。
7. **补齐/刷新为逐日生成：** 大量历史日期会在启动补齐或历史全量查询时增加耗时；个人使用规模可接受，未做批量 SQL 优化。本轮为保证周报/月报/历史读取最新复盘结果，范围内已有快照也会刷新（`generated_at` 不变）。
8. **`summary_json` 内部结构未版本化迁移：** 当前 `schemaVersion=1`；第二轮新增 `completedItems` 使用 `serde(default)` 兼容旧快照，未来字段变化仍需在读取处兼容或新增迁移。
9. **统计归属规则：** 周报/月报的“最终完成工作数量”以 `work_item_history` 的 `completed` 生命周期事件为准；M3 复盘确认归回被复盘工作日期，M1 直接完成按事件时刻 Asia/Shanghai 日期。不按日报 `result=completed`，不按复盘确认时刻，也不按完成后的后续出现日期；已写入技术设计第 11 节。PRD 8.3 原文未改。
10. **完成事件只增不减：** 刷新快照时合并旧 `completedItems`，避免 M5 删除 `work_items` 导致历史完成数量回退；代价是完成事件一旦记录不会从历史快照中撤销（当前产品没有撤销完成的操作）。
11. **未新增图表/完成率：** 按产品要求只展示紧凑列表和数字。
12. **初始化/重启耗时：** E2E 启动 Debug 实例约数秒；未测量 Release 冷启动。
13. **第二轮 Red 原始日志缺失：** `11 passed / 7 failed，退出码 101` 无原始执行日志可复核；已如实标注，未伪造（详见第 7 节与第 11.4 节）。

---

## 9. 交付状态

- 开发自测：**通过**（第三轮独立审计 P2 定向修复后重跑全部门禁）。
- 阶段联测 A1～A5：**通过**（本轮全新隔离数据库 83/83；历史两轮 83/83 见第 11 节）。
- 第一轮独立审计：**不通过**（1 项 P1、4 项 P2）。
- 第二轮独立审计：**不通过**（日报生命周期完成统计、E2E 检查器时序、E2E 汇总证据、Red 证据缺失）。
- 第三轮定向修复：**完成**；未重新独立审计。
- 第三轮独立审计：**不通过**（1 项 P2：周报/月报把复盘确认完成误计为生命周期最终完成）。
- 第三轮独立审计 P2 定向修复：**完成**；未重新独立审计。
- 用户验收：**未开始**。
- 合并授权：**未取得**；PR 保持开放，等待第四轮（最终）独立复核和用户验收。

下一步：第四轮（最终）独立复核；通过后进入用户验收；用户验收通过且明确授权后才合并 PR；M5 未启动。

---

## 10. 第二轮定向修复（2026-12-10）

第一轮独立审计发现 1 项 P1、4 项 P2。本轮只修这五项，不重写 reports 模块、不新增 migration、不修改 M1/M2/M3 已验收业务规则。修复前 HEAD `01f62ce8b5412af9e3b0fc0a94cee1f79ce86b61`；第二轮代码/测试提交 `2c46323`；复核补正提交 `5dd2498`；最终 HEAD 以 PR #25 页面为准。

### 10.1 Red → Green

先写失败测试并运行：`cargo test --package workmanager-core --test reports` → **11 passed / 7 failed**，退出码 101。7 个失败分别覆盖 P1（复盘刷新、跳过+补录刷新）、P2-02、P2-03（M1 直接完成、完成事件跨周边界）、P2-04、P2-05。修复后同一命令 **19 passed / 0 failed**，退出码 0；其中 1 项是复核补强：复盘来源行被后续清理删除时，刷新仍保留快照中已确认的复盘状态。

### 10.2 五项修复

| 编号 | 问题 | 最小修复 | 回归测试 |
|---|---|---|---|
| P1 | 日报快照刷新不及时：`period()`/`history()` 只补齐缺失快照，M3 复盘完成后不打开日报会读到旧快照 | `ensure_range` 对范围内已有真实来源的日期也调用现有 `generate()` 刷新；`generate()` 沿用原合并规则并在复盘来源行缺失时保留已确认复盘状态，`generated_at` 不变；复盘完成、跳过、补录、进度摘要变化都在下一次周报/月报/历史查询生效 | `period_and_history_refresh_after_review_without_opening_daily_page`、`skipped_review_and_unplanned_backfill_refresh_period_and_history`、`refreshed_snapshot_keeps_confirmed_review_when_review_rows_are_removed`；E2E `stage=refresh` 9/9 |
| P2-02 | `list_plan_rows()` 套用 M2 当前计划可见性的 `restore_watermark` 规则，恢复事项后首次历史补齐会漏掉真实存在过的旧计划 | M4 历史计划查询移除恢复水位过滤；M2 当前计划查询和恢复机制不改 | `restored_item_plan_survives_first_history_backfill`；E2E `p2-02.*` |
| P2-03 | 周报/月报完成数量只看日报 `result=completed`，漏掉 M1 直接完成；只看复盘结果不符合 PRD 8.3 | 读取 `work_item_history.event_type='completed'`；按业务日期归入快照新增的 `completedItems`；M3 复盘确认归回被复盘工作日期，M1 直接完成按事件时刻 Asia/Shanghai 日期；同一 ID 去重；`progressed` 不计；清理后旧完成事实只增不减 | `m1_direct_completion_counts_in_period_without_review_result`、`completion_events_use_business_date_across_week_and_month_boundaries`、`m3_review_completion_follows_review_work_date_across_weeks`；既有五天/同名不同 ID 测试；E2E `p2-03.*`、`a3.*` |
| P2-04 | 历史查询先用当前项目筛 `work_items`，再生成状态 `matching_ids`，项目改派后「历史项目 + 当前状态」组合筛选错误 | 项目筛选只看快照项目 ID；生命周期状态只看当前事项；两者分别计算后对条目取 AND；结果事项列表按历史项目匹配；单独项目/单独状态行为保持 | `history_combines_historical_project_with_current_lifecycle_status`；E2E `p2-04.*` |
| P2-05 | 历史事项下拉只读当前 `work_items`，档案清理后无法通过界面按稳定 ID 查询 | 历史事项选项 = 当前事项 + 日报快照中的已清理事项；已清理事项 `lifecycleStatus = null` 并显示「档案已清理」，不虚构当前状态；按稳定 ID 查询沿用现有后端 | `cleaned_item_remains_selectable_and_queryable_by_stable_id`、`reports-bridge.test.mjs` 新增 null 契约；E2E `p2-05.*` |

### 10.3 关键回归证据

- P1：09-23 先生成 `pending` 快照；在真实复盘对话框确认完成并完成复盘后，不打开该日日报，周报变为 `2/2/1/2`、`data-review-status=completed`，历史条目变为「已完成 / 复盘已确认」。证据 `m4-ui-refresh.json`、`m4-refresh-review.png`。
- P1 复核补强：删除某日 `daily_reviews` 来源行后再次刷新，快照仍保留 `completed` 复盘状态、已确认条目结果与完成事实，不会降级为 `not_started`；由 `refreshed_snapshot_keeps_confirmed_review_when_review_rows_are_removed` 覆盖。
- P2-02：恢复事项的 09-15 旧计划在首次补齐后出现在历史与 09-14 周报，周报 `2/2/0/1`。证据 `m4-ui-first.json` 的 `p2-02.*`。
- P2-03：09-22 M1 直接完成（无复盘结果）周报 `2/2/0/1`，条目 `data-completed=true`；完成事件 UTC 16:30 跨自然日/周/月由 Core 测试覆盖。证据 `p2-03.*`。
- P2-04：事项历史计划属于项目 A、当前改派项目 B 且已完成；按项目 A + 已完成查回 1 个事项/1 条记录，单独按项目 A 也返回该事项。证据 `p2-04.*`。
- P2-05：清理 `work_items` 后 17 个已清理事项仍出现在下拉，`m4-item-daily-a` 显示「虚构日报完成事项 · 虚构客户项目（档案已清理）」；按 ID 查回原标题/项目/完成结果。证据 `p2-05.*`、`m4-cleaned-history.png`。
- A4 统计不退化：清理后 10 月周报/月报 1/5/5/1，11 月 4/5/5/2，12 月 9/8/4/2；只读探针确认 09-22/09-23 快照 `completedItemCount=1`。

### 10.4 修改文件

| 文件 | 修改 |
|---|---|
| `crates/workmanager-core/src/reports/model.rs` | `HistoryWorkItem.lifecycleStatus` 可空；快照新增 `completedItems`；读取校验 |
| `crates/workmanager-core/src/reports/repository.rs` | 新增完成事件查询；历史计划移除恢复水位过滤 |
| `crates/workmanager-core/src/reports/service.rs` | 范围内快照刷新、完成事件业务日期归属与快照合并、项目/状态解耦、历史事项选项并入快照 |
| `crates/workmanager-core/tests/reports.rs` | 新增 9 项回归测试（P1 两项、P1 复盘来源清理保护、P2-02、P2-03 两项、P2-04、P2-05、M3 跨周归属） |
| `src/lib/contracts/reports.ts`、`src/lib/bridge/reportsValidation.ts` | `lifecycleStatus: string \| null` 严格契约 |
| `src/lib/features/history/HistoryPage.svelte` | 已清理事项选项与「档案已清理」标注 |
| `scripts/verify/seed-m4.py`、`inspect-m4-ui.mjs`、`probe-m4-db.py`、`verify-m4-ui.ps1` | 五项回归种子、检查器阶段、完成事实探针和编排（该轮 JSON 实际 80 项；原写 81，见第 11.3 节更正） |
| `scripts/quality/reports-bridge.test.mjs` | 已清理事项 null 状态契约测试 |
| `docs/testing/reports/M4-REPORT.md`、`docs/STATUS.md`、`docs/architecture/TECHNICAL_DESIGN.md`、`docs/development/DEVELOPMENT_PLAN.md` | 第二轮修复记录与状态同步 |

**未修改：** `docs/requirements/PRD.md`（8.3 原文已是权威口径，本轮按原文实现，不擅改）；未新增 migration，schema 保持 13；未修改 M1/M2/M3 业务规则；未合并 PR；未启动 M5。

---

## 11. 第三轮定向修复（2026-12-10）

第二轮独立审计不通过的原因是日报生命周期完成统计缺失，并附带 E2E 检查器时序、E2E 汇总证据和 Red 证据缺口三个问题。本轮只修这四项及其直接证据，不重写 reports 模块、不新增 migration、不修改 M1/M2/M3 已验收业务规则。

- 修复前 HEAD：`006c70bcd05a7d38b1d8bd825f3e40c626e7de9f`
- 第三轮代码/测试提交：`5e58f6c`（完成统计口径）、`8841c57`（E2E 检查器与汇总口径）
- 文档与证据提交：本报告所在提交；最终 HEAD 以 PR #25 页面为准。

### 11.1 日报生命周期完成统计修复

问题：M1 工作事项可直接点击完成，`work_item_history.event_type='completed'` 已保存完成事实，快照 `completedItems` 也已保存；但 `DailyReport::from_snapshot` 没有读取它，`PeriodDay.completed_count` 只统计复盘 `result=completed`，日报页面直接使用不完整的 `completedCount`。结果是生命周期已完成的事项在日报显示「已完成 0 / 未确认 1」。

修复（最小改动，Core 单一取数口径）：

- 新增只读完成事实集合 `completed_facts`：合并快照 `completedItems`（生命周期完成事件，已含 M1 直接完成与 M3 复盘确认完成）和复盘条目 `result=completed` 的事项，按稳定事项 ID 去重；没有稳定 ID 的旧记录不伪造完成事项。
- `DailyReport.completedCount` = 去重后的完成事项数；`DailyReport.completedItems` 暴露当天全部完成事实（稳定 ID、当时标题、项目名）；`ReportItem.lifecycleCompleted` 标记条目所属事项当天是否有完成事实。复盘 `result` 本身保持不变，不篡改数据库中的复盘记录。
- `unconfirmedCount` 只统计 `result = null` 且当天没有完成事实的计划项；已完成的计划项不再显示为未确认。
- `PeriodDay.completedCount` 与日报使用同一个 `completed_facts`；周报/月报每日摘要不再出现「日报完成 1、每日摘要完成 0」。
- 日报读取时，只有生命周期完成事件、没有计划或复盘的日期也会生成快照（完成事件本身是真实来源），否则 M1 直接完成无法计入当天。
- 前端日报：「已完成」分组与徽标按「复盘结果 completed 或当天生命周期完成」展示；未确认分组排除已完成事项；当天有完成事实但没有对应日报条目的工作显示为「当天完成（无日报条目）」，完成数量仍计入「已完成」。
- Bridge 严格校验：`completedItems` 稳定 ID 唯一、`completedCount` 等于其数量、每个条目的 `lifecycleCompleted` 与完成事实集合一致、`unconfirmedCount` 排除已完成事项；周报每日摘要校验推进/未执行/未确认不超过计划数。

日期归属与去重：M1 直接完成按事件时刻的 Asia/Shanghai 日期归属；M3 复盘确认仍归回被复盘的工作日期；次日完成事件不回填前一天；同一事项同时有复盘完成、计划条目和生命周期完成事实时只计一次。完成事实只增不减与档案清理后保留的既有规则不变。

### 11.2 E2E 检查器时序缺陷修复

审计复现证据：第二轮审计的第一次完整 E2E 在 `first` 阶段 5/6、退出码 1，卡在「A1 按项目查询完成」超时（原始检查 JSON 已复制到 [M4-assets/audit-run-20261210-195957](M4-assets/audit-run-20261210-195957/m4-ui-first.json)）。原因是检查器设置筛选条件后直接点击查询按钮，没有等待上一轮查询结束；按钮在 `loading` 时同时 `disabled` 且 `aria-busy=true`，点击被忽略，随后校验的是上一轮残留 summary。

修复（只改检查器和脚本，不改产品按钮逻辑）：

- 每次历史查询前，先等到查询按钮存在、`disabled=false`、`aria-busy=false`，确认上一轮查询已经结束。
- 在页面内安装 `MutationObserver` 观察同一个按钮的 `disabled`/`aria-busy`，点击后必须亲眼看到本轮加载开始并结束，才读取和校验结果；不再用固定 sleep 等待，也不读取残留 summary。
- 日报/周报/月报的日期、周、月切换和「刷新」使用同样的完整加载周期等待；切换 tab 引发的加载也先等结束再触发下一次。
- 新增真实界面检查：09-22 M1 直接完成的日报显示计划 1 / 完成 1 / 未确认 0、条目带 `data-lifecycle-completed=true`；09-22 周报每日摘要「计划 1 · 完成 1 · 未确认 0」；12-08 日报完成 2 与同日周报摘要「完成 2」一致。

稳定性结果：使用全新隔离数据库连续执行四次完整 E2E，全部 `83/83 PASS`、退出码 0；其中第二、三次保留了原始控制台日志：

| 轮次 | 隔离根 | 总数/通过/失败 | 退出码 | 原始日志 |
|---|---|---|---|---|
| 第 1 轮 | `m4-e2e-20261210-211416` | 83 / 83 / 0 | 0 | 控制台未落盘（仅 JSON 证据） |
| 第 2 轮 | `m4-e2e-20261210-211636` | 83 / 83 / 0 | 0 | 控制台未落盘（仅 JSON 证据） |
| 第 3 轮 | `m4-e2e-20261210-211903` | 83 / 83 / 0 | 0 | [e2e-console.log.txt](M4-assets/e2e-20261210-211903/e2e-console.log.txt) |
| 第 4 轮 | `m4-e2e-20261210-212109` | 83 / 83 / 0 | 0 | [e2e-console.log.txt](M4-assets/e2e-20261210-212109/e2e-console.log.txt) |

两轮的检查名称集合完全相同（83 项），汇总 JSON 内部各阶段为 45/9/14/15。提交到仓库的控制台日志只把本机路径替换为 `<test-root>` / `<repo>`，结果行（`M4_E2E_RESULT passed=83 total=83`）与检查输出未改动。

### 11.3 E2E 汇总证据修正

问题：旧汇总在写入 JSON 之后又追加了一项「M4 阶段联测汇总写入」检查；该项没有进入已写出的 JSON，却进入了 `total/passed` 计算，导致 JSON 为 80 项（42+9+14+15）而报告和门禁写 81。

修复：

- 汇总 JSON 先固定本轮全部真实检查，再由分项计算 `total/passed/failed` 并写入；`total`、`passed`、`failed` 三个字段同时写入 JSON。
- 删除汇总写入后的自检项。汇总文件写入只是证据保存动作，不登记为功能测试项。
- 写入后回读 JSON，按 `first + refresh + cleaned + orchestratorChecks` 重新计算并与 `total/passed/failed` 比较；不一致直接 fail-closed，不写成功结论。
- 更正历史口径：第二轮证据 `e2e-20261210-185543` 的 JSON 实际为 80 项（42+9+14+15），报告与门禁的 81 不成立；该证据 JSON 保持原样不改写，本报告与本轮门禁按 80 更正说明。
- 本轮两轮 E2E 的 JSON 均为 83 项（45+9+14+15），`gates-run.txt` 记录的门禁命令与退出码可复核。

### 11.4 Red 证据

第三轮的 Red 原始输出已保存，未伪造、未回填：

- Core：`docs/testing/reports/M4-assets/red-20261210-205834/red-reports-third-round.txt` —— `cargo test --package workmanager-core --test reports` **17 passed / 5 failed**，退出码 **101**，失败项为完成统计与日期归属断言。
- Bridge：同目录 `red-reports-bridge-third-round.txt` —— `npm run test:reports-bridge` **5 passed / 2 failed**，退出码 **1**，失败项为完成事实契约。

两份 Red 日志保存的是原始终端输出；提交前只去除了行尾空白和文件末尾空行，测试计数、失败项和退出码未改动。

第二轮 Red（`11 passed / 7 failed，退出码 101`）的原始日志没有找到：已检索仓库、`docs/testing/reports/M4-assets`、Git 历史（含 stash 与 fsck 悬挂对象）与本机隔离测试目录，未发现可复核的原始输出。本报告不把任何后补运行冒充为第二轮 Red，也没有为此回退代码。该缺口保留为历史证据缺口（第 8 节第 13 项）。

### 11.5 回归测试与验收映射

| 审计要求 | 覆盖测试/检查 |
|---|---|
| 1. M1 直接完成，有日报计划 | `m1_direct_completion_counts_in_daily_and_period_without_review_result` |
| 2. M1 直接完成，没有日报计划 | `m1_direct_completion_without_daily_plan_still_counts_for_that_day` |
| 3. M1 直接完成后日报显示完成 | 同上 + E2E `p2-03.m1Daily` |
| 4. M1 直接完成后未确认数量正确 | 同上（`unconfirmed_count == 0`）+ E2E `p2-03.m1Daily` |
| 5. 周报每日摘要正确 | `m1_direct_completion_counts_in_daily_and_period_without_review_result`、`m1_direct_completion_without_daily_plan_still_counts_for_that_day` + E2E `p2-03.m1DaySummary` |
| 6. 月报每日摘要正确 | 同上月报断言 + `completion_events_use_business_date_across_week_and_month_boundaries` |
| 7. M1 与 M3 同一事项不重复计数 | `m1_and_m3_completion_of_same_item_is_counted_once` |
| 8. 跨自然日完成事件日期归属 | `completion_after_shanghai_midnight_is_not_backfilled_to_previous_day` |
| 9. 跨周完成事件日期归属 | `completion_events_use_business_date_across_week_and_month_boundaries`、`m3_review_completion_follows_review_work_date_across_weeks` |
| 10. 跨月完成事件日期归属 | `completion_events_use_business_date_across_week_and_month_boundaries` |
| 11. 已清理事项完成事实仍能统计 | `cleaned_item_remains_selectable_and_queryable_by_stable_id`（清理后日报完成 1、周报每日摘要完成 1） |
| 12. 原有 M3 复盘完成统计不退化 | `daily_report_separates_outcomes_and_keeps_a_single_snapshot`、`period_and_history_refresh_after_review_without_opening_daily_page`、`same_title_with_different_ids_is_counted_separately` 等既有测试 |

### 11.6 修改文件

| 文件 | 修改 |
|---|---|
| `crates/workmanager-core/src/reports/model.rs` | 公开 `CompletedItem`；`ReportItem.lifecycleCompleted`、`DailyReport.completedItems`；`completed_facts` 去重完成口径；完成/未确认计数改正 |
| `crates/workmanager-core/src/reports/service.rs` | 日报与期间聚合共用完成口径；只有完成事件的日期也生成日报 |
| `crates/workmanager-core/src/reports/mod.rs` | 导出 `CompletedItem` |
| `crates/workmanager-core/tests/reports.rs` | 新增 3 项回归，扩展 6 项既有测试；修正与新口径冲突的 `week.days[0].completed_count` 断言 |
| `src/lib/contracts/reports.ts` | `DailyReportDto.completedItems`、`ReportItemDto.lifecycleCompleted` |
| `src/lib/bridge/reportsValidation.ts` | 完成事实严格校验；未确认数量按完成事实重算；每日摘要校验改为不变量 |
| `src/lib/features/reports/ReportsPage.svelte` | 已完成分组/徽标、无条目完成事实展示、空日报判断 |
| `scripts/quality/reports-bridge.test.mjs` | 新增 M1 完成契约用例，扩展完成事实一致性和重复 ID 拒绝 |
| `scripts/verify/inspect-m4-ui.mjs` | 查询/加载周期观察器；三处新检查；12-08 完成数量更新 |
| `scripts/verify/verify-m4-ui.ps1` | 汇总先统计后写入、回读复核、删除自检项 |
| `docs/testing/reports/M4-REPORT.md`、`docs/STATUS.md`、`docs/development/DEVELOPMENT_PLAN.md`、`docs/architecture/TECHNICAL_DESIGN.md` | 第三轮修复记录、口径与状态同步 |
| `docs/testing/reports/M4-assets/e2e-20261210-211903/`、`e2e-20261210-212109/`、`red-20261210-205834/`、`audit-run-20261210-195957/` | 两轮完整 E2E 证据、原始控制台日志、Red 原始输出、审计失败复现证据 |

**未修改：** 未新增 migration，schema 保持 13；未修改 M1/M2/M3 业务规则；未修改 P1 快照刷新、P2-02、P2-04、P2-05 已通过审计的实现；未合并 PR；未启动 M5。

### 11.7 剩余边界

- 仍只完成 Debug 阶段联测；Release 便携包、DPI 和最小窗口未验证（保留原结论）。
- P3-01、P3-03、P3-04、P3-11、P3-12、P3-13、P3-14 仍未处理（用户明确本轮不处理）。
- 没有日报条目、只由生命周期完成事件保留的已清理事项，其标题/项目来自快照 `completedItems`；若快照从未生成过该标题，仍按稳定 ID 展示，不回填已删除档案的标题（原 P3-13 边界保留）。
- 第二轮 Red 原始日志缺口保留；第三轮 Red 有原始输出。

---

## 12. 第三轮独立审计 P2 定向修复（2026-12-11）

第三轮独立审计不通过的原因为 1 项 P2：周报/月报把复盘确认完成误计为生命周期最终完成。本轮只修这一项，不重写 reports 模块、不新增 migration、不修改 M1/M2/M3 已验收业务规则、不改 IPC/DTO/Bridge/前端 UI、不修改 E2E 检查器和测试数据。

- 修复前 HEAD：`becbd099efdf3c19addb51ab937904561a8b9e24`
- 代码/测试提交：`98e532d`
- 文档与证据提交：本报告所在提交；最终 HEAD 以 PR #25 页面为准。

### 12.1 缺陷与根因

- 正式口径：TECHNICAL_DESIGN 第 11.1 节第 4 条、PRD 8.3——周报/月报的「最终完成工作数量」只统计生命周期实际进入已完成的事项，来源是 `work_item_history.event_type='completed'`；`progressed` 和单纯的复盘 `result=completed` 不能直接算作生命周期最终完成。
- 现状：`aggregate_period()` 用 `completed_facts(&body)` 得到「生命周期完成 + 复盘确认完成」的并集，又把该并集同时用于 `PeriodItem.completed` 和 `PeriodReport.completed_work_item_count`。日报和每日摘要使用该并集是正确的，但期间最终完成口径被放大。
- 可触发路径：事项先被真实 M1 服务变更为「已放弃」，随后真实 M3 复盘把结果确认为 `completed`。M3 只对开放状态事项应用生命周期完成（`apply_result_to_work_item` 只对 pending / not_started / in_progress 应用 Complete），因此数据库没有 `completed` 事件，但旧实现仍把它算作期间最终完成。TECHNICAL_DESIGN 11.1 第 5 条描述的是 M3 正常开放事项的完成事件归属；已放弃事项的复盘确认不产生完成事件，属于该条之外的例外。

### 12.2 最小修复

`crates/workmanager-core/src/reports/service.rs` 的 `aggregate_period()`：

1. 保留 `completed_facts(&body)` 作为日报/每日摘要完成事实，继续用于 `PeriodDay.completed_count`、未确认排除，以及把完成事实对应的事项纳入期间事项列表；`completed_facts()` 本身未改。
2. 新增独立去重集合 `lifecycle_completed_ids`，只从 `SnapshotBody.completed_items` 提取（该字段只由 `work_item_history.event_type='completed'` 事件按业务日期写入）；`PeriodItem.completed` 和 `completed_work_item_count` 只读该集合。
3. 未修改日报完成统计、M1/M2/M3 业务规则、数据库 Schema/Migration、IPC/DTO/Bridge/前端，也未新增抽象或工具函数。

行为保持：M1 直接完成继续计入（来自 `completed_items`）；M3 对正常开放事项复盘确认完成会真实产生 completed 事件，继续计入；按稳定事项 ID 去重、跨日只计一次；不使用事项当前状态反推历史完成。

### 12.3 TDD Red → Green

- 先新增真实 Core 服务集成测试 `review_confirmed_completion_of_abandoned_item_is_not_lifecycle_completion`（`crates/workmanager-core/tests/reports.rs`）：创建事项 → 加入 2026-11-24 计划 → 真实 `WorkItemService` 放弃 → 真实 `DailyReviewService` 开始复盘、确认 `completed`、完成复盘 → 查询日报、周报和月报，并直接核对 `work_item_history` 的完成事件数。
- Red：`cargo test --package workmanager-core --test reports` → **22 passed / 1 failed**，退出码 **101**；失败断言为 `week.completed_work_item_count` 期望 0、实际 1。原始输出：[red-reports-fourth-round.txt](M4-assets/red-20261211-064545/red-reports-fourth-round.txt)。
- Green：同一命令 **23 passed / 0 failed**，退出码 0。
- 测试断言：日报 `completed_count=1`；周报/月报对应日期 `completed_count=1`；周报/月报 `completed_work_item_count=0`；两个 `PeriodItem.completed=false`；该事项生命周期 completed 事件数为 0；同一事项仍出现在周报/月报期间事项列表且标题正确。

### 12.4 回归与门禁（全部在修复后工作树上真实执行）

原始命令输出见 [gates-run.txt](M4-assets/e2e-20261211-065602/gates-run.txt)；逐命令未脱敏日志保留在隔离测试根（不提交仓库）。

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --package workmanager-core --test reports` | **23 passed / 0 failed**（新增 1 项） | 0 |
| `cargo test --package workmanager-core --test reports_migration` | **2 passed / 0 failed** | 0 |
| `cargo test --workspace` | **325 passed / 0 failed / 2 ignored**（33 个测试套件） | 0 |
| `npm run check` | svelte-check 0 错误 0 警告；work-item 57、title 1、daily-work 24、review 12、reports 7、Design Token 49 全部通过 | 0 |
| `npm run build` | Vite 构建成功（215 modules） | 0 |
| `cargo fmt --all -- --check` | 通过 | 0 |
| `cargo check --workspace --all-targets` | 通过 | 0 |
| `git diff --check` | 通过（仅换行转换提示） | 0 |

既有行为回归：M1 直接完成（有/无日报计划）、M1 与 M3 同事项去重、M3 正常复盘完成、跨自然日/周/月完成事件归属、档案清理后完成事实保留、周报每日摘要与日报完成数量一致、已完成事项不再计入未确认，均由 `reports.rs` 既有 22 项测试与本次全量门禁覆盖；测试数据与 E2E 检查器未修改。

### 12.5 M4 E2E（全新隔离目录、全新数据库）

- 隔离根：`D:\WorkManager-test-data\m4-e2e-20261211-065604`，执行前不存在；原生路径守卫检查通过；未访问 `D:\WorkManager` 正式数据目录；脚本只清理本轮自身创建并核对身份的进程，未终止正在运行的正式 Release 程序。
- Debug EXE：`target\debug\workmanager.exe`，19,652,608 字节，SHA-256 `9C534BE37D46A72AC76C29D88324547D0E99F7C04846F560A829BDC87FD50D68`；`npm run tauri -- build --debug --no-bundle` 退出码 0。
- 结果：`M4_E2E_RESULT passed=83 total=83`，退出码 **0**；first 45/45、refresh 9/9、cleaned 14/14、编排检查 15/15；schema 13、migration 13、`duplicateSnapshotDates=0`；汇总 JSON 的 `total/passed/failed` 由 `first + refresh + cleaned + orchestratorChecks` 回读重新计算一致。
- 证据：[e2e-20261211-065602](M4-assets/e2e-20261211-065602/)——`e2e-console.log.txt`、`m4-e2e-summary.json`、`m4-fingerprint.json`、界面检查 JSON、截图、`gates-run.txt`、`gates-summary.txt`。提交的控制台日志/门禁日志只把本机路径替换为 `<test-root>` / `<repo>` / `<user>` / `<node>`，命令、结果行与退出码未改动；未脱敏原稿保留在隔离测试根，不提交仓库。
- 本次未修改 E2E 检查器和测试数据；83 项与第三轮相同，说明既有 M1/M3/清理/跨周跨月行为没有退化。

### 12.6 修改文件

| 文件 | 修改 |
|---|---|
| `crates/workmanager-core/src/reports/service.rs` | `aggregate_period()` 分离日报完成事实与生命周期最终完成集合，后者只读 `completed_items` |
| `crates/workmanager-core/tests/reports.rs` | 新增 1 项真实 Core 服务回归测试（+75 行） |
| `docs/testing/reports/M4-REPORT.md`、`docs/STATUS.md` | 本次修复状态、口径、证据与边界记录 |
| `docs/testing/reports/M4-assets/red-20261211-064545/`、`e2e-20261211-065602/` | Red 原始输出（路径脱敏）、E2E 证据、JSON 汇总、门禁汇总 |

**未修改：** `completed_facts()`、日报完成统计、M1/M2/M3 业务规则、Schema/Migration、IPC/DTO/Bridge/前端 UI、E2E 检查器与测试数据；未合并 PR；未启动 M5。

### 12.7 已知边界

- 期间事项的 `completed` 标记只表示生命周期最终完成。仅复盘确认完成、生命周期未完成的事项，会按「未最终完成」参与 `follow_up_plans` 等派生展示；这与「最终完成只认生命周期完成事件」的正式口径一致。
- 对早期没有 `completedItems` 字段、且对应 `work_item_history` 完成事件已被清理的快照，周报/月报最终完成数量不再从复盘 `result=completed` 反推；这是本次口径修正的必然结果。M4 尚未合并或发布，当前仓库内产生的快照在刷新时会从真实完成事件补齐 `completedItems`。
- Release 便携包、DPI、最小窗口，以及其他历史遗留边界沿用第 8、11.7 节，本轮未处理。

### 12.8 交付状态

**第三轮独立审计缺陷已定向修复，等待第四轮（最终）独立复核。** 不自行宣布独立审计通过；未合并 PR #25；未启动 M5。


---

## 13. 第四轮最终独立复核与用户验收（2026-12-11）

### 13.1 复核基线

- 最终独立复核的产品代码与测试基线：`c67ec6f21aedb7a04aab39a416b70600f2a49746`。
- 第三轮 P2 修复基线：`becbd099efdf3c19addb51ab937904561a8b9e24`；修复代码/测试提交：`98e532d`；修复后文档/证据提交：`c67ec6f`。
- 复核期间未修改产品代码、测试代码、Migration、E2E 检查器或测试数据；本节只记录独立复核结果与用户验收决定。
- **第四轮（最终）独立复核结论：通过。**

### 13.2 独立代码复核

- 逐行核对 `aggregate_period()` 的最终差异，确认日报/每日摘要继续使用 `completed_facts()`，周报/月报 `PeriodItem.completed` 与 `completed_work_item_count` 只使用 `lifecycle_completed_ids`。
- 追溯 `SnapshotBody.completed_items` 的来源，确认它由 `work_item_history.event_type='completed'` 生命周期事件生成，不由复盘结果反推。
- 核对新增真实 Core 服务测试 `review_confirmed_completion_of_abandoned_item_is_not_lifecycle_completion`，覆盖已放弃事项经复盘确认完成后：日报完成事实仍计 1；周报/月报最终完成计 0；期间事项仍保留；生命周期 completed 事件为 0。
- 修复范围符合最小变更要求；未发现本轮新增的代码级阻断缺陷。

### 13.3 独立质量门禁

所有命令均在最终产品代码基线 `c67ec6f` 对应工作树真实执行：

| 命令 | 独立复核结果 |
|---|---|
| `cargo test --package workmanager-core --test reports` | **23 passed / 0 failed** |
| `cargo test --package workmanager-core --test reports_migration` | **2 passed / 0 failed** |
| `cargo test --workspace` | **325 passed / 0 failed / 2 ignored**（33 个测试套件） |
| `npm run check` | svelte-check 0 错误、0 警告；Bridge 与 Design Token 检查通过 |
| `npm run build` | Vite 构建成功（215 modules） |
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo check --workspace --all-targets` | 通过 |
| `git diff --check becbd099...HEAD` | 退出码 0 |

### 13.4 独立 M4 E2E

- 使用全新隔离根：`D:\WorkManager-test-data\m4-independent-audit-c67ec6f-20261211`；执行前确认目录不存在，未访问 `D:\WorkManager` 正式数据目录。
- 真实 Debug WebView2 联测：**83/83 PASS，退出码 0**；first 45/45、refresh 9/9、cleaned 14/14、编排检查 15/15。
- 独立回读汇总 JSON 并重算：声明值与重算值均为 total 83、passed 83、failed 0；schema 13、migration 13、`duplicateSnapshotDates=0`。
- Debug EXE：19,652,608 字节，SHA-256 `9C534BE37D46A72AC76C29D88324547D0E99F7C04846F560A829BDC87FD50D68`。
- 测试结束后确认正式 Release 进程仍在运行，测试启动的 Debug 实例已退出；未清理或修改正式用户数据。

### 13.5 用户验收与合并授权

- 用户于 **2026-12-11** 明确确认：**M4 用户验收通过**。
- 用户同时明确授权：**合并 PR #25**。
- 本次授权只覆盖 PR #25；不代表启动 M5。**M5 仍未启动**，须按开发计划另行启动。
- Release 便携包、DPI、最小窗口及第 8、11.7、12.7 节列出的历史边界仍按未验证/未处理记录，不因本次验收或合并而改写。
- PR #25 已于 2026-12-11 按用户授权以 Merge Commit 合并至 main；合并提交：`bcf5cde069d334acf9f38a90e2d406c73e7afbd4`。
