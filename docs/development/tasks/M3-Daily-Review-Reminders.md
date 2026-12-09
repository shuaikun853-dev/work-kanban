# M3 每日复盘与提醒开发任务说明（M3-01 ～ M3-05）

## 任务与基线

- **任务 ID / 阶段：** M3-01 工作日历、M3-02 到岗记录、M3-03 逐项复盘与断点续接、M3-04 复盘提醒、M3-05 Windows 托盘与后台；所属阶段 M3。
- **用户要完成的操作：** 在真实工作日历下记录到岗；从工作总览开始或继续上个工作日复盘；逐项确认执行结果、补录计划外工作、选择“昨天没有工作”或整日跳过；从上班时间开始每 5 分钟收到通用复盘提醒，完成后停止，18:30 截止；关闭窗口后仍留在托盘后台提醒，可重新打开或明确退出；可设置开机启动与授权的 Windows Toast。
- **任务分支：** `task/M3-daily-review-reminders`，开工基线为远端最新 main `e30998149227759c477fd65a473bc46b4a21c2b9`（schema 11，M2 已收口）。开工时核对：工作区干净、远端无同名 M3 分支，从该基线新建分支。
- **依赖：** M2-01～M2-05 已合入 main（每日计划、事项状态、状态历史、进度记录、四个页面、窗口标题栏），本任务复用而不重写。
- **当前阶段：** 开发自测与阶段联测完成，R3～R6 整改与 R5 调度兜底补正完成，**待独立复核**；用户验收与合并须另行授权，AI 不得合并 PR。R6 三项测试隔离修复见 [M3-REPORT.md 第 14 节](../../testing/reports/M3-REPORT.md#14-r6-独立复核三项测试隔离修复2026-12-09)。

## 强制开发理念与 Skill

按根目录 [AGENTS.md](../../../AGENTS.md) 第 8 节执行。已读取[开发理念](../DEVELOPMENT_PHILOSOPHY.md)、[开发计划](../DEVELOPMENT_PLAN.md) 第 9 节、[PRD](../../requirements/PRD.md) 第 7 节、[技术设计](../../architecture/TECHNICAL_DESIGN.md) 第 9、10 节、[DECISIONS](../../decisions/DECISIONS.md) 与 [UI 规范](../../design/UI-DESIGN-SPEC.md) 相关部分。

本任务实际加载的上游 Skill（2026-12-07）：

- **Ponytail（full）**：`https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`，上游 `main` commit `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`（本次读取时 `git ls-remote` 结果）。
- **Matt Pocock Implement**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`，上游 `main` commit `3744ea927a04433bce380acf70dcb4e7aa18c217`。

宿主 Skill 目录未提供这两个上游 Skill，按 AGENTS.md 读取 GitHub 原文并遵循，未安装任何运行时依赖。

## 本次范围

交付 M3 完整业务闭环：Rust Core 工作日历、到岗、复盘、提醒策略；schema 11 → 12 migration；typed IPC 与前端严格 Bridge；工作总览复盘入口、到岗按钮、复盘对话框、工作日历页、设置页提醒/开机启动/Toast 项；系统托盘、关闭隐藏、后台调度与开机启动；并附逐项自测、阶段联测、M3 测试报告与 STATUS 同步。

允许修改：

- `crates/workmanager-core/**`：新增 `calendar`、`settings`、`daily_review` 模块、migration 0012 与测试；对 `work_items` 只做复盘完成/推进所需的事务内复用点提取，不改变既有行为。
- `src-tauri/**`：M3 命令、上下文、托盘、窗口关闭拦截、提醒调度线程、开机启动、Toast、调度器与 Windows 集成测试。
- `src/**`：M3 契约/Bridge/复盘与日历页面/设置项/提醒横幅；沿用既有组件与 Token。
- `scripts/verify/**`、`scripts/quality/**`：M3 验证脚本与 Bridge 契约测试。
- `docs/**`：本任务说明、DECISIONS（OPEN-004/OPEN-006 确认）、PRD/计划同步、UI 规范 M3 增量、M3 测试报告、STATUS。

明确排除：

- M4 历史查询/报表、M5 附件/清理/备份、M6 发布验收。
- 复盘结果的二次编辑/删除、复盘历史列表页（M4）。
- 从任意历史日期手动新建复盘（只处理上个工作日与已存在的未完成复盘）。
- 单实例、云同步、账号、多用户、重复任务、截止日期提醒、密码/加密（V1 排除）。
- 不新增前端测试框架或视觉回归框架；不引入新的运行时依赖（Toast 与开机启动使用 Windows 系统 API）。

## 已明确的事实来源与实现口径

以下口径由本轮用户确认、PRD、技术设计与既有实现推导，用于消除实现歧义。

1. **工作日历数据（DEC-037）**：`crates/workmanager-core/data/calendar-cn-2025.json`、`calendar-cn-2026.json`、`calendar-cn-2027.json` 内置国务院办公厅年度通知的法定节假日、官方调休工作日、周末加班；每个文件记录公告标题、发文字号、发布日期、来源 URL。启动时按年度幂等导入数据库。没有官方数据的日期按“周一至周五工作日、周六周日休息日”推断，来源标记 `default`；用户手动覆盖写入 `manual`，优先级最高；清除手动覆盖后回到官方或默认。
2. **业务时区**：统一 `Asia/Shanghai`（UTC+8，无夏令时）；日期字符串 `YYYY-MM-DD`，时间戳 RFC3339 UTC 毫秒。
3. **上一个工作日**：从今天向前逐日查找最近的工作日（官方/手动/默认综合判断），不使用 `today - 1`。普通周一取上周五；官方调休周末工作日按工作日参与；普通周末不生成复盘、不提醒。
4. **复盘自动待办**：应用启动、跨业务日期或调度器运行时，若今天是工作日且上一个工作日有真实计划条目、且该日期没有已完成/已跳过/进行中的复盘，则创建 `pending` 复盘并快照当时的计划项（标题、项目名、顺序）。没有计划的上个工作日不自动生成待办，避免无意义提醒；用户主动从总览开始时仍可为该日创建空复盘并补录或选择无工作/跳过。
5. **复盘队列**：`pending`/`in_progress` 的复盘按 `work_date` 升序，最早未完成优先；工作总览只展示并续接队首。完成/跳过后自动前进到下一条。
6. **逐项保存**：每个计划项的结果（`completed` / `progressed` / `not_executed`）单独入库；已完成复盘要求全部计划项都有结果。计划项在创建复盘时快照为 `daily_review_items`，之后计划变化不影响已开始的复盘。
7. **结果与生命周期分离**：复盘结果是某工作日的执行事实，保存在 `daily_review_items`；工作事项生命周期只按既有合法规则变化。
   - `completed`：复用现有完成逻辑与 `completed` 历史（提取事务内复用点），同一事务清理置顶/当前工作并写结束事件；事项已是 `completed` 时只记录当日结果，不重复写历史；已放弃事项只记录当日事实，不复活。
   - `progressed`：`pending`/`not_started` → `in_progress`，追加新的 `progressed` 状态历史；已是 `in_progress`/`completed`/`abandoned` 时保持原状态。
   - `not_executed`：不改变生命周期、不写进度、不覆盖既有进度日志。
8. **补录计划外工作**：在打开的复盘内创建新的工作事项（可选关联未归档项目），写入“做了什么”，把进度记录归属实际复盘日期（`work_logs.work_date`），并生成当日复盘条；结果只允许“已完成”或“有推进，未完成”，按第 7 条应用生命周期。不覆盖其他事项的历史执行记录。
9. **昨天没有工作**：把该复盘全部计划项结果写为 `not_executed`（保留当日未执行快照），标记 `no_work_confirmed` 并完成复盘；不修改任何事项生命周期、不清空既有进度。
10. **整日跳过**：只把复盘状态改为 `skipped`，保留已确认结果，不修改任何事项生命周期或进度；放弃工作仍是独立操作。
11. **提醒策略（DEC-014）**：工作日、已设置上班时间、本地时间处于 `[上班时间, 18:30)` 且存在待复盘时提醒；常规节奏为每 5 分钟一次；完成/跳过后待复盘为空即停止；18:30 起不再提醒。应用启动后首次检查、电脑睡眠恢复后首次检查各补发一次（不连续补发错过的多次）。提醒状态持久化 `last_sent_at`，普通节奏按它判断 5 分钟间隔；启动/恢复补偿不受 5 分钟限制。
12. **提醒内容**：事件、托盘提示、Toast 只使用通用文案（如“有一项上一工作日复盘待处理”），不包含工作标题、项目名、客户或 SQL。
13. **到岗**：`attendance_records` 每个业务日期最多一条；首次点击「我已到工位」写入实际到岗时间，并快照当时的计划上班时间（未设置则为 `NULL`）；重复点击不覆盖首次记录。到岗不触发复盘、不修改事项状态。
14. **设置**：`settings` 表已存在，新增类型化读写：`work_start_time`（`HH:mm`，缺省表示未设置）、`windows_toast_enabled`（默认 `false`）。不把设置写入 localStorage。
15. **托盘与后台（DEC-024 / TD 10）**：窗口关闭按钮拦截为隐藏到托盘，进程与调度器继续运行；托盘菜单提供“打开 WorkManager”“立即复盘”“我已到工位”“退出”；只有“退出”结束进程。托盘图标提示只显示待复盘数量。Windows Toast 默认关闭；开启前必须由设置界面显示将要创建的开始菜单快捷方式路径与用途，确认后才创建快捷方式并启用，关闭时删除该快捷方式。
16. **开机启动（DEC-003）**：写当前用户 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `WorkManager` 值，数据为带引号的当前 EXE 路径，不传业务参数；关闭时删除该值；启动时若已启用但路径与当前 EXE 不一致，自动修复为当前路径（便携目录移动）。
17. **可控时钟**：提醒策略在 Core 中接收注入的 UTC 时间，单元测试用固定时刻；Debug 构建允许通过环境变量 `WORKMANAGER_TEST_CLOCK_FILE`（文件内容 RFC3339，每次 tick 重读）与 `WORKMANAGER_TEST_REMINDER_TICK_MS` 驱动阶段联测。Release 构建不读取这两个变量，不构成运行时配置。

## 数据库设计（schema 11 → 12）

`0012_daily_review_and_calendar.sql`：

- `calendar_days`：`calendar_date TEXT PRIMARY KEY`（`YYYY-MM-DD`）、`day_type`（`workday`/`restday`）、`source`（`official`/`manual`）、`note TEXT`、`updated_at TEXT`；只存官方例外与手动覆盖，普通日期不落库。索引 `day_type`。
- `attendance_records`：`work_date TEXT PRIMARY KEY`、`planned_start_at TEXT NULL`、`actual_arrival_at TEXT NOT NULL`、`recorded_at TEXT NOT NULL`。
- `daily_reviews`：`work_date TEXT PRIMARY KEY`、`status`（`pending`/`in_progress`/`completed`/`skipped`）、`no_work_confirmed INTEGER`（0/1）、`started_at`、`completed_at`、`skipped_at`、`updated_at`；约束 `no_work_confirmed = 0 OR status = 'completed'`。
- `daily_review_items`：`id TEXT PRIMARY KEY`、`work_date`（外键 → `daily_reviews` 级联删除）、`plan_item_id`（外键 → `daily_plan_items` `ON DELETE SET NULL`）、`work_item_id`（外键 → `work_items` `ON DELETE SET NULL`）、`title_snapshot`、`project_name_snapshot`、`source`（`planned`/`unplanned`）、`result`（可空，`completed`/`progressed`/`not_executed`）、`sort_order`、`created_at`、`updated_at`；`UNIQUE(work_date, plan_item_id)`；`(work_date, sort_order)` 索引；补录项必须有结果。
- `reminder_state`：固定单行 `singleton_id = 1`、`last_sent_at TEXT NULL`、`last_sent_for_work_date TEXT NULL`、`updated_at TEXT`；migration 插入固定行。
- 重建 `work_item_history`，`event_type` CHECK 增加 `progressed`；原行按 `write_order`/`occurred_at` 原样复制，索引重建。旧数据（含 `planned`/`started`）不变。
- 不回填、不重写既有事项、状态历史、子计划、进度、创建组、子任务或批量副本数据。

## Rust Core 设计

- `calendar/`：年度数据解析、启动导入、`effective_day`（manual > official > default）、`is_workday`、`previous_workday`、手动覆盖设置/清除、月度视图。全部使用参数化 SQL；官方导入与手动覆盖在 `IMMEDIATE` 事务内完成。
- `settings/`：`SettingsService::load/set_work_start_time/set_toast_enabled`；`HH:mm` 校验与规范化；未知值按未设置处理但记录稳定错误。
- `daily_review/`：到岗、复盘、补录、无工作、跳过、提醒状态与策略。写操作全部 `Database::write_transaction`（IMMEDIATE），同一事务内写结果/状态/历史/进度并读回验证；读操作返回权威快照。
- 复用点：把 `WorkItemService::transition` 的事务内动作提取为 `pub(crate) apply_action_in_transaction`；新增 `pub(crate) mark_progressed_in_transaction`；`WorkItemService::create` 的项目校验 + 插入提取为 `pub(crate) insert_new_in_transaction`。既有单条创建与状态动作行为、错误码、读回验证保持不变。
- 慢 SQL 不存在；提醒调度每 tick 只做少量索引查询。

### 稳定错误码（新增）

`calendar-date-invalid`、`calendar-day-type-invalid`、`calendar-source-invalid`、`calendar-workday-not-found`、`calendar-override-not-found`、`review-date-invalid`、`review-date-not-workday`、`review-date-not-due`、`review-not-found`、`review-not-open`、`review-item-not-found`、`review-item-result-invalid`、`review-items-pending`、`review-unplanned-invalid`、`review-backfill-result-invalid`、`settings-work-start-time-invalid`、`settings-value-invalid`、`reminder-state-invalid`；事项/项目错误沿用既有稳定错误码。

## IPC / DTO 契约（新增，不修改 M2 快照）

命令全部 `async` + `spawn_blocking`，参数 camelCase，`deny_unknown_fields`。

| 命令 | 请求 | 成功返回 |
| --- | --- | --- |
| `get_review_snapshot` | 无 | `ReviewSnapshotDto` |
| `start_review` | `{ workDate }` | `ReviewSnapshotDto` |
| `confirm_review_item` | `{ reviewItemId, result }` | `ReviewSnapshotDto` |
| `add_unplanned_review_item` | `{ workDate, title, projectId?, whatDone, result }` | `ReviewSnapshotDto` |
| `complete_review` | `{ workDate }` | `ReviewSnapshotDto` |
| `confirm_no_work` | `{ workDate }` | `ReviewSnapshotDto` |
| `skip_review` | `{ workDate }` | `ReviewSnapshotDto` |
| `record_arrival` | 无 | `ReviewSnapshotDto` |
| `get_app_settings` | 无 | `AppSettingsDto` |
| `set_work_start_time` | `{ time: string \| null }` | `AppSettingsDto` |
| `set_toast_enabled` | `{ enabled: boolean }` | `AppSettingsDto` |
| `set_autostart` | `{ enabled: boolean }` | `AppSettingsDto` |
| `get_calendar_month` | `{ year, month }` | `CalendarMonthDto` |
| `set_calendar_override` | `{ date, dayType, note? }` | `CalendarDayDto` |
| `clear_calendar_override` | `{ date }` | `CalendarDayDto` |

DTO：

```text
ReviewSnapshotDto {
  businessDate: string, previousWorkday: string | null, todayIsWorkday: boolean,
  workStartTime: string | null, reminderWindowEnd: string, todayAttendance: AttendanceDto | null,
  activeReview: ReviewDto | null, pendingReviewCount: number
}
ReviewDto { workDate: string, status: string, noWorkConfirmed: boolean,
  planItemCount: number, confirmedCount: number, items: ReviewItemDto[] }
ReviewItemDto { id: string, workItemId: string | null, title: string,
  projectName: string | null, source: string, result: string | null, sortOrder: number }
AttendanceDto { workDate: string, plannedStartAt: string | null, actualArrivalAt: string }
AppSettingsDto { workStartTime: string | null, reminderWindowEnd: string,
  toastEnabled: boolean, toastShortcutPath: string, autostartEnabled: boolean,
  autostartCommand: string | null }
CalendarMonthDto { year: number, month: number, days: CalendarDayDto[] }
CalendarDayDto { date: string, dayType: string, source: string, note: string | null, isToday: boolean }
```

## 前端设计

```text
src/App.svelte                              # 新增日历二级页、全局提醒横幅、托盘事件
src/app/navigation.ts                       # PageId 增加 calendar；归属设置
src/lib/contracts/review.ts                 # M3 DTO 与命令名
src/lib/bridge/review.ts                    # invoke + 统一错误
src/lib/bridge/reviewValidation.ts          # 严格逐字段校验
src/lib/features/review/review.svelte.ts    # 快照、加载、写命令串行化、对话框状态
src/lib/features/review/ReviewPanel.svelte  # 总览：上班时间、到岗、上个工作日复盘入口
src/lib/features/review/ReviewDialog.svelte # 逐项三态、补录、无工作、跳过、完成
src/lib/features/review/ReminderBanner.svelte
src/lib/features/settings/SettingsPage.svelte # 上班时间、到岗、Toast、开机启动、日历入口
src/lib/features/calendar/CalendarPage.svelte # 月视图、来源、手动覆盖、恢复默认
src/lib/features/overview/OverviewPage.svelte # 接入复盘面板与对话框
src/lib/presentation/workItemLifecycle.ts   # progressed 历史事件标签
```

- 页面容器负责命令编排；展示组件只用 typed props/回调；动态列表用稳定 ID 作 key；样式只用 Token；不新增一级导航。
- 复盘对话框使用原生 `<dialog>`（与 M2 一致），逐项结果即时保存；完成按钮仅在全部计划项确认后启用；完成后显示成功并关闭。
- 提醒横幅只含通用文案和“去复盘”；托盘“立即复盘”通过 Tauri 事件打开同一对话框。
- 稳定选择器：`data-review-panel`、`data-review-status`、`data-attendance`、`data-action="record-arrival|start-review|complete-review|no-work|skip-review|add-unplanned|confirm-item"`、`data-dialog="review"`、`data-review-item-id`、`data-result`、`data-field="unplanned-title|unplanned-project|unplanned-what-done|unplanned-result"`、日历 `data-calendar-date`、`data-day-type`、`data-source`、`data-action="set-override|clear-override|calendar-prev|calendar-next"`。

## 逐项验收

初始状态统一为「未验证」。结果只用「通过」「失败」「未验证」，证据对应实际验证的提交。

| 编号 | 用户操作或检查 | 预期结果 | 状态 | 实际证据 |
| --- | --- | --- | --- | --- |
| A1 | 内置 2025～2027 官方日历与上工作日计算 | 2026-10-01 休息、2026-09-20 调休工作日；2026-12-07 的上个工作日为 2026-12-04；2026-10-08 的上个工作日为 2026-09-30 | 通过 | `calendar` 5 passed；E2E 面板显示 12月4日 |
| A2 | 手动覆盖优先级与持久化 | 把任意日期设为工作日/休息日覆盖官方或默认，重启后仍生效；恢复默认后回到官方/默认 | 通过 | `calendar` 覆盖/清除/重启；E2E 保存 12-05 为工作日、清理轮恢复默认，探针 manual 1→0 |
| A3 | 复盘日期规则 | 周一复盘周五；普通周末不提醒不生成复盘；调休周末工作日正常参与 | 通过 | `calendar` 周末/调休；`daily_review` rest_day_does_not_create_review |
| A4 | 到岗记录 | 点击「我已到工位」写入实际时间并快照计划时间；两者分开保存、互不覆盖、重启读回；不改变任何事项状态 | 通过 | E2E 到岗 + 探针 `plannedStartAt`/`actualArrivalAt`；`daily_review` 重复点击不覆盖 |
| A5 | 复盘入口读取真实计划 | 工作总览显示上个工作日复盘入口，打开后按原顺序显示该日真实计划标题/项目 | 通过 | E2E `items=2`，标题/顺序来自 2026-12-04 计划 |
| A6 | 三种逐项结果 | 已完成复用完成逻辑与历史；有推进把未开始/待安排变为进行中并写 `progressed` 历史；没做保持状态与既有进度 | 通过 | E2E 两项确认；探针 status/history；`daily_review` 三态测试 |
| A7 | 断点续接 | 部分确认后关闭/重启，重新打开从第一个未确认项继续；多条未完成时优先最早；跨工作日后仍续接 | 通过 | E2E 重启回显 2/2；`daily_review` 重启续接/最早优先 |
| A8 | 计划外补录 | 新建事项可关联未归档项目，进度归属实际复盘日期，生成复盘条，不覆盖其他记录 | 通过 | E2E 补录第三项；探针 unplanned 条 + `workLogs.workDate=2026-12-04`；`daily_review` 项目/结果校验 |
| A9 | 昨天没有工作 | 计划项保留为未执行快照，复盘完成，事项状态与进度不变 | 通过 | E2E cutoff：`noWorkConfirmed=true`、两事项 `not_started`、`work_logs=0` |
| A10 | 整日跳过 | 只改复盘状态；任何事项生命周期、进度、历史不变 | 通过 | `daily_review` skip 测试：状态/结果保持、后续写入 `review-not-open` |
| A11 | 提醒时段与节奏 | 设定上班时间起每 5 分钟一次；完成/跳过后停止；18:30 后不再提醒；未完成下个工作日续接 | 通过 | E2E 09:00/09:06/09:21、18:29/18:31；`reminder_policy` 08:59～18:30 |
| A12 | 启动与睡眠补发 | 上班时间后启动且有待复盘立即补发一次；模拟睡眠恢复补发一次，不连续补发错过的多次 | 通过 | E2E 启动补发、挂起 6 秒恢复补发、重启补发；`reminder_state` 持久化 |
| A13 | 通知隐私 | 提醒横幅/托盘提示/Toast 不含工作标题、项目、客户信息 | 通过 | E2E 断言横幅不含“虚构/商品/客户”；托盘只显示数量；Toast 文案固定 |
| A14 | 托盘与后台 | 关闭按钮隐藏窗口、进程与提醒继续；托盘可重开窗口；托盘退出真正结束进程 | 通过（菜单点击未自动化） | E2E 关闭后进程存活、窗口隐藏、提醒重新显示；托盘菜单打开/退出为代码路径，未真实点击 |
| A15 | 开机启动 | 开启写 HKCU Run；关闭删除；目录移动后启动修复路径；命令不含业务参数 | 通过 | E2E 注册项写入/删除；篡改路径后重启自动修复 |
| A16 | Toast 默认关闭与授权 | 默认关闭且无快捷方式；开启前显示快捷方式路径与用途；确认后创建并启用；关闭后删除快捷方式 | 通过（视觉显示未确认） | E2E 默认关闭、披露、快捷方式存在/删除、设置 true/false；Toast 专项 3/3；桌面实际弹出未截图 |
| A17 | 上班时间未设置 | 不预填默认值、不启动提醒，界面明确提示设置 | 通过 | `settings` 严格 HH:mm；`reminder` no-work-start-time；E2E 设置页读取/保存 |
| A18 | schema 11 旧库升级 | 既有事项、状态历史、计划、进度、置顶、当前工作、子任务、创建组原样保留；`user_version=12`；新表为空 | 通过 | `daily_review_migration` 2 passed |
| A19 | 阶段联测全链路 | 虚构数据跑通“上个工作日有计划 → 到岗 → 收到提醒 → 部分复盘 → 关窗到托盘 → 退出重启续接 → 完成后停止提醒” | 通过 | E2E 46/46；证据 `M3-assets/e2e-20261207-195519/` |
| A20 | 自动化与范围检查 | `cargo test --workspace`、迁移/日历/复盘专项、Bridge 契约、`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0；未实现 M4/M5；无真实数据或新增运行时依赖 | 通过 | 270 passed / 2 ignored；check/build/fmt/diff 0；无新增 crate（`windows`/`chrono` 为既有 lock 依赖直接声明） |

## 阶段联测计划

在 `D:\WorkManager-test-data\` 隔离目录启动 Debug 实例（`WORKMANAGER_TEST_PORTABLE_ROOT` + WebView2 远程调试端口 + 可控时钟文件），用虚构数据执行 A1～A19；数据库只读探针核对；关闭重开同一目录验证持久化。另用 schema 11 夹具验证 A18。详细命令、退出码和证据引用写入 `docs/testing/reports/M3-REPORT.md`。

## 交付与下一步

- **实际交付：** Rust Core 工作日历/设置/复盘模块、migration 0012、15 个 typed IPC、托盘/后台调度/开机启动/Toast、工作总览复盘面板与对话框、提醒横幅、工作日历页与设置项、Bridge 契约测试和 M3 阶段联测脚本。
- **实测：** `cargo test --workspace` 270 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0；M3 Debug E2E 46/46 PASS；Toast 专项 3/3 PASS；schema 11→12 专项 2/2 PASS。
- **Skill：** 已实际读取 Ponytail（上游 `ebd8654c`，full）与 Matt Pocock Implement（上游 `3744ea92`）；宿主未提供对应 Skill，按 AGENTS.md 读取 GitHub 原文并遵循。
- **分支/PR：** `task/M3-daily-review-reminders`；实现提交 `f812dd2`，R8 代码/测试提交 `75dd9e3`、复核自检 `993c68f`，验收记录与状态文档随 PR #24 同步；PR #24 已于 2026-12-10 按用户授权合并至 main，合并提交 `a07be52b73c44f37e6ab8904d71df129cd3bff40`。
- **独立审计 / 用户验收 / 合并：** R8 独立复核通过（基线 `8d1247b1c7a7679d0ff2838dca279e7cc8adc4f7`）；用户于 2026-12-10 明确确认全部 M3 用户验收通过；PR #24 已合并至 main，合并提交 `a07be52b73c44f37e6ab8904d71df129cd3bff40`。M4 未启动。
- **遗留：** 托盘菜单真实点击未自动化；Toast 桌面视觉显示未截图确认；Release 未验证；M1/M2/T1-04/Release 的既有 UI 验证脚本仍有 schema 11 机械断言，未在 schema 12 上重跑；详见 [M3-REPORT.md](../../testing/reports/M3-REPORT.md) 第 8 节。
