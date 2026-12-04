# M2 每日工作管理开发任务说明（M2-01 ～ M2-05）

## 任务与基线

- **任务 ID / 阶段：** M2-01 全局优先级与手动置顶、M2-02 每日计划与未来 7 天、M2-03 当前工作/切换/暂时跳过、M2-04 工作进度记录、M2-05 四个真实页面与标题栏；所属阶段 M2。
- **用户要完成的操作：** 用真实数据安排今天和未来 7 天的工作、开始和切换工作、暂时跳过、给工作补记进度；关闭再打开后计划、置顶顺序、当前工作、切换历史和进度仍能读回。
- **任务分支：** `task/M2-daily-work-management`，基线为远端最新 main `18512936fcb1cc817c96d54662b7c22bb788b0c3`（schema 8），对应 PR 在交付时创建。
- **依赖：** M1-01（字段与编辑）、M1-02（状态流转与历史）、M1-03（轻量子任务）均已合入 main，复用其既有能力。
- **当前阶段：** 开发实现与逐项自测；阶段完成后统一独立审计，再交用户验收。合并须用户另行授权，AI 不得合并 PR。

## 强制开发理念与 Skill

按根目录 [AGENTS.md](../../../AGENTS.md) 第 8 节执行。已读取 [开发理念](../DEVELOPMENT_PHILOSOPHY.md)、[开发计划](../DEVELOPMENT_PLAN.md) 第 8 节、PRD、技术设计、DECISIONS 与 UI 规范相关部分。

本任务实际加载的上游 Skill（2026-12-03）：

- **Ponytail（full）**：`https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`，上游 `main` commit `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`。
- **Matt Pocock Implement**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`，上游 `main` commit `1f8d61cb8488f474a657391d7d7bdb78a36642d7`。

宿主 Skill 目录未提供这两个上游 Skill，按 AGENTS.md 读取 GitHub 原文并遵循，未安装任何运行时依赖。

## 本次范围

交付 WorkManager M2 完整业务闭环：Rust Core 业务规则与事务、SQLite migration（schema 8 → 10）、typed IPC、前端 Bridge 严格契约、工作总览 / 今日工作 / 未来 7 天 / 待安排四个真实数据页面、右上角标题栏窗口按钮；并附逐项自测、阶段联测、M2 测试报告和 STATUS 同步。

允许修改：

- `crates/workmanager-core/**`：新增 M2 migration、`daily_work` 领域模块与测试；只对 `work_items` 做 M2 必需的完成/放弃联动（清置顶、清当前工作并追加结束事件）。
- `src-tauri/**`：M2 命令、AppState 上下文、命令注册、DTO 序列化测试。
- `src/**`：M2 前端契约/Bridge/页面/组件、标题栏、Design Tokens；沿用既有组件与视觉语言。
- `scripts/verify/**`、`scripts/quality/**`：M2 验证脚本与 Bridge 契约测试。
- `docs/**`：本任务说明、DECISIONS（标题栏新决定）、UI 规范标题栏说明、M2 测试报告、STATUS。

明确排除：

- 每日复盘、提醒、工作日历、到岗、托盘、开机启动（M3）。
- 报表、历史查询、附件、清理、备份（M4/M5）。
- 重复任务、截止日期提醒、密码/加密、单实例、云同步、账号、团队协作（V1 排除）。
- 已验收的 M1 能力不重写：事项创建/编辑、项目、状态历史、子任务、多项目批量副本。
- 不新增前端测试框架或视觉回归框架；不新增运行时依赖。

## 已明确的事实来源与实现口径

以下口径用于消除实现歧义；均由 PM/PRD/技术设计/用户本轮说明推导，未改写用户已确认决策。

1. **自动优先级**：`priority_score = importance + urgency`（未设置按 0 参与计算），截止日期不参与评分，只展示。参与自动排序的生命周期状态为 `not_started`（未开始）与 `in_progress`（进行中）；`pending`（待安排）不参与，重新安排后才参与（沿用 M1-02 的 `participates_in_automatic_order`）。
2. **全局顺序**：置顶事项优先（按 `pinned_rank` 升序），其余按评分降序，同分按既有稳定的 `created_at DESC, id DESC`。置顶只允许未开始/进行中事项；完成或放弃时清除置顶；恢复为待安排不恢复置顶。
3. **每日计划**：同一工作可安排到多个日期；`daily_plan_items.sort_order` 在每个日期独立保存；调整某天顺序不改全局顺序、其他日期顺序和事项状态字段之外的数据。计划保存 `work_title_snapshot`、`project_name_snapshot` 快照；读回时事项仍在则展示当前标题/项目，事项缺失时回退快照。
4. **安排日期**：从待安排列表选择日期（今天或以后）；把 `pending` 事项安排到日期时在同一事务内变为 `not_started` 并追加 `planned` 历史。同一事项同一天重复安排返回稳定错误，不做静默去重。过去日期拒绝。
5. **当前工作**：`focus_state` 固定单行，最多一个当前工作。设置当前工作时在同一事务内更新指针、必要时把事项变为 `in_progress`（追加 `started` 历史）、追加切换事件；原当前事项保持原状态。开始当前工作本身产生的状态变化写入 `work_item_history` 新事件类型。
6. **切换与跳过**：从 A 开始 B 时追加 `switched` 事件（A 保持 `in_progress`，不自动进入待跟进）。暂时跳过时清空当前工作指针，原事项保持 `in_progress`，追加 `skipped` 事件并标记待补充进度；待跟进由未解决的 `skipped` 事件派生，不新增生命周期状态。完成/放弃当前工作时清空指针并追加 `ended` 事件；**完成/放弃不清除该事项尚未补录的待跟进事件**（见审计修复 3）。跳过的 IPC 请求必须携带用户点击时看到的当前工作 ID，Rust 在同一事务内核对后才执行跳过；期间当前工作已变化时返回 `focus-work-item-changed`，不误跳其他工作（见审计修复 2）。
7. **待跟进与补录**：同一事项多次跳过保留多条事件；待跟进列表按事项去重展示。对事项追加任意进度记录后，在同一事务内解决该事项全部待补充事件。已完成/已放弃事项仅在仍有未解决待补充事件时允许补录（进度入库与解决事件同事务）；无待补充事件的结束事项仍拒绝追加进度。
8. **进度记录**：只追加、不覆盖，字段为做了什么、当前进度、遇到的问题、解决方案、下一步；仅“做了什么”必填。记录进度不改变生命周期状态。
9. **今日已完成口径**：当前状态为 `completed` 且今日（Asia/Shanghai）存在 `completed` 历史事件。今日待完成 = 今日计划中的未开始/进行中事项，排除当前工作；当前工作不得在待完成列表重复出现。快照的 `todayPlan` / `upcomingDays` 只返回未开始/进行中事项（服务端过滤已完成/已放弃/恢复后遗留的待安排计划行），UI 无需再按状态过滤。**恢复后重新安排只激活本次选择的日期**：放弃前安排过的旧日期计划行保留为历史快照，恢复为待安排时不参与活跃计划；计划行保存恢复事件 `write_order` 水位（`restore_watermark`），只有水位等于最新一次 `restored` 写入顺序的行才活跃，不依赖系统时钟；重新安排某个原日期时复用该计划行并刷新水位，其余旧行仍隐藏（见独立复核修复 R1）。
10. **未来 7 天**：今天之后 7 个自然日（今天 + 1 至今天 + 7），每天独立计划顺序；业务时区固定 `Asia/Shanghai`。
11. **每日计划与全局顺序分开保存**：全局优先级列表与每日计划顺序互不影响。
12. **标题栏（用户本轮最新确认，覆盖 DEC-032 的左侧圆点排布）**：最小化、最大化/还原、关闭移到右上角，常显可辨认图标，扩大实际点击区域，调大 WorkManager 标题字号；仍必须调用真实 Tauri 窗口 API，保留拖动、双击最大化、原生缩放、键盘可访问性。新增 DEC-036 记录该变更并同步 UI 规范。
13. **UI 结构**：保持既有六个一级导航与「待安排」作为今日工作页次级视图的结构（UI 规范 V1.1 不增加截图外一级导航）。M2-05 的四个“真实页面”= 工作总览、今日工作（含待安排次级视图）、未来 7 天，以及待安排视图本身。全局优先级在「待安排」视图内新增「全局优先级」视图选项承载置顶/取消/拖动排序；不新增图表、统计或空卡片。
14. **共享工作区异步时序（独立复核修复 2）**：前端共享快照 store 统一处理读取与写入结果。读取和写入在发出时领取递增序号；写结果只在序号大于已应用写结果时生效，先发出但晚返回的旧写结果（如先切到 B、后切到 C 时 B 的写快照晚到）不得覆盖之后已应用的 C。每次写结果生效推进写代际，写生效前发出的读取即使响应更晚到达也必须丢弃，避免旧读取覆盖已保存的置顶等写结果；读取之间仍按发出序号取新。跳过命令携带点击时的当前工作 ID，后端在同一事务内核验。

## 数据库设计（schema 8 → 11）

### Migration 0009 `0009_daily_work_management.sql`

- `work_items` 增加可空 `pinned_rank INTEGER CHECK (pinned_rank IS NULL OR pinned_rank >= 1)`；部分唯一索引保证置顶顺序不冲突；`(lifecycle_status, importance, urgency)` 索引。
- `daily_plans`：`id TEXT PRIMARY KEY`、`work_date TEXT NOT NULL UNIQUE`（`YYYY-MM-DD`）、创建/更新时间。
- `daily_plan_items`：`id`、`daily_plan_id`（级联删除）、`work_item_id`（`ON DELETE SET NULL`）、`project_id`（`ON DELETE SET NULL`）、`work_title_snapshot`、`project_name_snapshot`、`sort_order`、时间；`(daily_plan_id, work_item_id)` 唯一；`(daily_plan_id, sort_order)` 索引。
- `work_logs`：内部 `write_order INTEGER PRIMARY KEY`（追加顺序读回）、`id UNIQUE`、`work_item_id`（级联删除）、`work_date`、`what_done`（非空 trim）、`current_progress`、`problem`、`solution`、`next_step`、`created_at`；`(work_item_id, write_order)` 索引。全部 `STRICT`。
- `focus_state`：`singleton_id INTEGER PRIMARY KEY CHECK(singleton_id = 1)`、`current_work_item_id`（`ON DELETE SET NULL`）、`changed_at`；migration 内插入固定单行。
- `focus_switch_events`：`write_order`（追加顺序）、`id UNIQUE`、`event_type`（`started`/`switched`/`skipped`/`ended`）、`from_work_item_id`、`to_work_item_id`（均 `ON DELETE CASCADE`）、`occurred_at`、`pending_follow_up`（0/1）、`resolved_at`、`resolved_by_work_log_id`（`ON DELETE SET NULL`）；按来源事项和待补充状态的索引。
- 不回填、不重写既有事项、状态历史、子任务、创建组和批量副本数据。

### Migration 0010 `0010_work_item_history_daily_events.sql`

- 在事务内重建 `work_item_history`，`event_type` CHECK 增加 `planned`、`started`；原行原样复制，索引重建，并增加 `(event_type, occurred_at)` 索引供“今日已完成”查询。旧数据（completed/abandoned/restored）不改变。

### Migration 0011 `0011_daily_plan_restore_watermark.sql`（独立复核修复 1）

- `daily_plan_items` 增加 `restore_watermark INTEGER NOT NULL DEFAULT 0 CHECK (restore_watermark >= 0)`：写入计划行时保存该事项最近一次 `restored` 历史的 `write_order`（0 表示从未恢复）。
- 活跃条件改为 `restore_watermark = 最新 restored write_order`，不再比较 `occurred_at` / `updated_at`；两次恢复同时间或系统时钟回拨不会把恢复前旧排期误判为活跃。
- 旧库升级时按旧规则（“存在 occurred_at >= updated_at 的 restored 事件即隐藏”）一次性回填，保证升级前后计划可见性不变；迁移后重新安排原日期复用旧行并刷新水位。
- 不回填、不重写既有工作事项、状态历史、子任务、创建组或批量副本数据。

## Rust Core 设计

新增 `crates/workmanager-core/src/daily_work/`（model / error / repository / service），Rust Core 仍是业务规则与持久化唯一权威；前端不执行 SQL。

- `DailyWorkService::snapshot(&Database)`：一次读回工作总览/今日/未来 7 天/待安排所需的数据。
- 写操作全部使用 `Database::write_transaction`（`IMMEDIATE`），多表联动在同一事务：安排日期、每日顺序、置顶/取消/置顶顺序、设置当前工作、暂时跳过、追加进度。
- `WorkItemService::transition` 的完成/放弃在同一事务内清除 `pinned_rank`、清空当前工作指针并追加 `ended` 事件、解决该事项待补充事件；恢复行为保持 M1-02 规则（回待安排，不恢复置顶）。
- 业务时区固定 `Asia/Shanghai`：业务日期字符串 `YYYY-MM-DD`；UTC 时间戳沿用 RFC3339 毫秒。

### 稳定错误码（新增）

`daily-work-date-invalid`、`daily-plan-item-duplicate`、`daily-plan-not-found`、`daily-plan-order-invalid`、`focus-no-current`、`focus-work-item-changed`（审计修复 2：跳过携带的当前工作 ID 已不是当前工作）、`focus-item-invalid`、`work-item-pin-status-invalid`、`work-item-pin-order-invalid`、`work-log-empty`、`work-log-status-invalid`；事项不存在沿用 `work-item-not-found`。错误消息不回显标题、项目名或 SQL。

## IPC / DTO 契约（前后端唯一契约，冻结）

命令全部为 `async` + `spawn_blocking`，参数用 camelCase，`deny_unknown_fields`。

| 命令 | 请求 | 成功返回 |
| --- | --- | --- |
| `get_workspace_snapshot` | 无 | `WorkspaceSnapshotDto` |
| `plan_work_item` | `{ workItemId, workDate }` | `WorkspaceSnapshotDto` |
| `reorder_daily_plan` | `{ workDate, itemIds: string[] }` | `WorkspaceSnapshotDto` |
| `pin_work_item` | `{ id }` | `WorkspaceSnapshotDto` |
| `unpin_work_item` | `{ id }` | `WorkspaceSnapshotDto` |
| `reorder_pinned_work_items` | `{ ids: string[] }` | `WorkspaceSnapshotDto` |
| `set_focus_work_item` | `{ id }` | `WorkspaceSnapshotDto` |
| `skip_focus_work_item` | `{ workItemId }`（用户点击时看到的当前工作 ID；Rust 同一事务内核对后才跳过） | `WorkspaceSnapshotDto` |
| `append_work_log` | `{ workItemId, whatDone, currentProgress?, problem?, solution?, nextStep? }` | `WorkLogDto` |
| `list_work_logs` | `id`（string 参数） | `WorkLogDto[]` |

既有 `transition_work_item` 成功返回 `WorkItemDto` 不变；调用方在状态动作成功后刷新快照。

DTO（serde camelCase，字段必须齐全，可空字段输出 `null`，额外字段由前端 Bridge 拒绝）：

```text
WorkspaceSnapshotDto {
  businessDate: string,                 // YYYY-MM-DD，Asia/Shanghai
  todayPlan: DailyPlanItemDto[],
  upcomingDays: UpcomingDayDto[],       // 恰好 7 天：今天+1 … 今天+7
  currentWork: CurrentWorkDto | null,
  completedToday: CompletedTodayItemDto[],
  followUps: FollowUpItemDto[],
  globalPriority: GlobalPriorityItemDto[],
  pendingWorkItems: PendingWorkItemDto[]   // 复用既有 8 字段待安排 DTO
}
DailyPlanItemDto { id, workItemId: string|null, title, projectName: string|null,
  importance: number|null, urgency: number|null, dueDate: string|null,
  lifecycleStatus: string|null, isPinned: boolean }
UpcomingDayDto { date: string, items: DailyPlanItemDto[] }
CurrentWorkDto { id, title, projectName: string|null, importance, urgency, dueDate,
  lifecycleStatus, changedAt }
CompletedTodayItemDto { id, title, projectName: string|null, importance, urgency, dueDate,
  completedAt }
FollowUpItemDto { workItemId, title, projectName: string|null, lifecycleStatus,
  lastSkippedAt, pendingEventCount }
GlobalPriorityItemDto { id, title, projectName: string|null, importance, urgency,
  priorityScore: number, lifecycleStatus, dueDate, isPinned: boolean,
  pinnedRank: number|null }
WorkLogDto { id, workItemId, workDate, whatDone, currentProgress: string|null,
  problem: string|null, solution: string|null, nextStep: string|null, createdAt }
```

## 前端设计

### 组件树 / 影响文件

```text
App.svelte                              # 接入 UpcomingPage
app/AppShell.svelte                     # 不变
lib/WindowTitlebar.svelte               # 重排：标题在左、右上角三个图标按钮；保留拖动/双击/键盘
lib/ui/tokens.css                       # 新增标题栏图标/悬停语义 Token
lib/App.svelte                          # 只做页面组合
lib/contracts/dailyWork.ts              # 新 DTO 与命令名
lib/bridge/dailyWork.ts                 # invoke + 严格运行时校验 + 统一错误
lib/bridge/dailyWorkValidation.ts       # 逐字段校验（缺字段/类型/未知字段拒绝）
lib/bridge/dailyWork.test?              # 不新增测试框架；契约测试放 scripts/quality
lib/features/daily-work/workspace.svelte.ts   # 页面共享的只读快照 + 统一刷新（Rust 权威）
lib/features/daily-work/CurrentWorkPanel.svelte
lib/features/daily-work/FollowUpPanel.svelte
lib/features/daily-work/PlanDayList.svelte    # 某一天的计划列表 + 拖动/键盘排序
lib/features/daily-work/PlanDateDialog.svelte
lib/features/daily-work/SwitchWorkDialog.svelte
lib/features/daily-work/WorkLogDialog.svelte
lib/features/overview/OverviewPage.svelte     # 当前工作 + 今天要做 + 今天已完成 + 待跟进
lib/features/today/TodayPage.svelte           # 当前工作 + 待完成 + 已完成 + 待安排次级视图
lib/features/upcoming/UpcomingPage.svelte     # 未来 7 天各日期独立列表
lib/features/work-items/PendingWorkItemsView.svelte  # 新增全局优先级视图、安排日期、开始、置顶
lib/features/work-items/EditWorkItemDialog.svelte    # 历史事件新类型标签 + 进度记录只读清单
lib/presentation/workItemLifecycle.ts         # planned/started 事件标签
lib/presentation/businessDate.ts              # 纯展示：日期/星期/相对日期格式化
```

职责边界：页面容器负责加载快照与命令编排；展示组件只接收 typed props/回调；不把业务状态存入 localStorage/IndexedDB；动态列表用稳定业务 ID 做 key；样式只用 Token。

### 交互

- **工作总览**：当前工作独立突出（切换工作、暂时跳过、记录进度）；今天要做（今日计划未完成、不含当前工作）；今天已完成（完成图标 + 弱化文字）；待跟进（补录进度、继续处理）。没有待跟进时隐藏该区域；没有当前工作时显示轻量占位；不显示复盘区（M3）。
- **今日工作**：右上「调整顺序」「新增工作」；当前工作区；待完成列表按每日顺序，拖动把手可拖动、Alt+↑/↓ 键盘排序；已完成列表弱化区分并隐藏开始操作；「待安排」次级视图含状态筛选与「全局优先级」视图。
- **未来 7 天**：今天+1 … +7 每天一个区域；每区展示该日计划与顺序；空日期显示轻量“暂无计划”，不显示空大卡片；每区可独立拖动排序。
- **待安排**：默认待安排列表（创建时间倒序，行内「安排日期」「查看/编辑」）；「全局优先级」视图按全局顺序展示未开始/进行中事项，置顶行显示置顶标记、可拖动交换顺序，未置顶行可「置顶」，已置顶行可「取消置顶」；行内可「开始」。
- **对话框/错误/加载**：loading、empty、error、长标题、无项目、无当前工作等状态明确；命令失败保留用户输入并提示稳定错误码；成功后才用 Rust 返回快照刷新。
- **标题栏**：左侧「WorkManager」标题（调大字号）；右上角依次 最小化、最大化/还原、关闭；常显 SVG 图标、按钮实际点击区域不小于 40×28；悬停/焦点可见；关闭按钮悬停用危险语义色；`aria-label`/`title` 中文；真实调用 `getCurrentWindow().minimize()/toggleMaximize()/close()`；保留拖拽与双击最大化；最小窗口 860×640 下按钮完整可点。

### E2E 稳定选择器（供验证脚本使用，实现时必须保留）

- 页面根：`data-workspace-page="overview|today|upcoming|pending"`。
- 当前工作：`data-current-work` + `data-current-work-id`；按钮 `data-action="switch-work"`、`data-action="skip-work"`、`data-action="log-progress"`。
- 计划项：日区域 `data-plan-date="YYYY-MM-DD"`；行 `data-plan-item-id`、`data-work-item-id`；排序控件 `data-action="move-up|move-down"`；开始 `data-action="start-work"`；查看 `data-action="open-work-item"`。
- 全局优先级行：`data-priority-item-id`、`data-pinned="true|false"`；`data-action="pin|unpin"`；拖动行 `draggable="true"`。
- 待跟进行：`data-follow-up-item-id`；`data-action="backfill-progress"`、`data-action="resume-work"`。
- 待安排视图切换：`data-pending-view="pending|global_priority|not_started|in_progress|completed|abandoned"`；行内 `data-action="plan-date"`。
- 对话框：`data-dialog="plan-date|switch-work|work-log"`；字段 `data-field="plan-date|what-done|current-progress|problem|solution|next-step"`；提交 `data-action="submit-plan|submit-work-log"`；取消 `data-action="cancel-dialog"`。
- 标题栏：按钮保留类名 `window-control--minimize|maximize|close`，带 `data-window-control` 与内联 SVG。

## 逐项验收

初始状态统一为「未验证」。结果只用「通过」「失败」「未验证」，证据必须对应实际验证的提交。

| 编号 | 用户操作或检查 | 预期结果 | 状态 |
| --- | --- | --- | --- |
| A1 | 从待安排把同一事项安排到今天和另一日期，再调整今天的执行顺序 | 两个日期都出现该事项；今天顺序改变；其他日期顺序、全局顺序读回不变（M2-02） | 未验证 |
| A2 | 在全局优先级视图置顶两项并交换顺序；重启后读回 | 两项置顶顺序按拖动结果持久化；重启后顺序不变（M2-01） | 未验证 |
| A3 | 手动取消置顶；显式完成一项已置顶工作 | 取消后回到自动排序；完成后自动取消置顶（M2-01） | 未验证 |
| A4 | 自动排序检查：重要+紧急评分、同分稳定排序、截止日期不影响顺序 | 分数高的在前；同分按创建时间/ID 稳定；修改截止日期不改顺序（M2-01） | 未验证 |
| A5 | 开始一项工作，再切换到另一项并暂时跳过 | 同时只有一个当前工作；原工作保持进行中且状态历史正确；被跳过事项出现在待跟进（M2-03） | 未验证 |
| A6 | 从待跟进为被跳过事项补录进度；再为同一工作追加第二条进度 | 待补充事件解决、待跟进移除；两条进度按顺序保存，重启后按顺序读回（M2-04） | 未验证 |
| A7 | 四个页面读取真实数据 | 工作总览、今日工作、未来 7 天、待安排显示同一批数据库真实数据；当前工作不在待完成重复出现；今日待做与已完成一眼区分（M2-05） | 未验证 |
| A8 | 关闭重开同一隔离实例 | 计划、置顶顺序、唯一当前工作、切换历史、进度记录全部读回（阶段验收） | 未验证 |
| A9 | 标题栏普通窗口与最小窗口验收 | 三个按钮在右上角、图标常显、点击区域扩大、标题字号调大；真实点击最小化、最大化、还原、关闭均生效；拖动与缩放保留（M2-05） | 未验证 |
| A10 | 从 schema 8 升级 | 现有事项、状态历史、子任务、创建组/批量副本原样保留；user_version=11（本分支当前迁移版本）；无数据丢失（阶段验收） | 未验证 |
| A11 | 自动化检查 | `cargo test --workspace`、迁移专项、Bridge 契约、`npm run check`、`npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码 0（允许显式记录的环境性 SKIP） | 未验证 |
| A12 | 范围检查 | 未实现 M3/M4/M5 功能；未新增运行时依赖或前端测试框架；无真实工作数据/数据库/附件进入仓库 | 未验证 |

## 阶段联测计划

在 `D:\WorkManager-test-data\` 下隔离目录启动 Debug 实例（`WORKMANAGER_TEST_PORTABLE_ROOT` + WebView2 远程调试端口），用虚构数据执行 A1～A9，截图留证；用 python 只读探针核对数据库；关闭重开同一目录验证持久化。另用 schema 8 夹具（`seed-m2-schema8.py`）验证 A10。详细命令、退出码、证据引用写入 `docs/testing/reports/M2-REPORT.md`。

## 交付与下一步

- 交付物：M2 功能代码、migration 0009/0010、IPC/Bridge、四个页面与标题栏、逐项自测证据、M2 测试报告、STATUS 同步、M2 PR。
- 交付状态目标：「待独立审计」。独立审计、用户验收、合并授权分别记录；AI 不合并 PR。
- 遗留问题、未验证路径、环境性 SKIP 必须在测试报告和交接中如实列出。

## 已知风险与处理

1. **Migration 0010 重建历史表**：事务内复制旧行、重建索引；专项测试从真实 schema 8 升级并核对历史行与顺序。失败时 migration 回滚，原有数据库不变。
2. **待跟进派生**：不新增生命周期状态，按未解决 skipped 事件派生；多次跳过不覆盖历史，补录进度后解决该事项全部待补充事件。
3. **标题栏改动影响既有 UI 验证脚本**：保留 `.window-control--*` 类名和真实窗口 API，旧脚本可继续定位；本轮重新验证最大化/还原/关闭与最小窗口。
4. **Debug 与 Release 差异**：本轮至少 Debug 真实 WebView2 端到端；是否重跑 Release 依赖时间与稳定性，未跑必须写明，不得写成 Release 通过。
5. **未决业务规则**：若联测中出现影响真实使用的规则缺口，集中记录并作为 OPEN 交用户确认，不擅自扩展实现。

## M2 独立审计修复（2026-12-04，基线审计 `5f8e91c`）

独立审计基线为 `5f8e91cbe275ee5df44616ab3b2d69d1a0469465`（本分支开发自测 HEAD）。本轮按六项审计问题做定向修复；不新增 migration（schema 保持 10），不新增运行时依赖。

| 编号 | 审计问题 | 修复口径 | 验收项 |
| --- | --- | --- | --- |
| F1 | 恢复事项后旧日期重新出现在活跃计划 | 活跃计划行增加“不早于最近一次 `restored` 事件”条件（仅事项存在分支）；恢复后重新安排时间戳保证严格晚于恢复，旧计划行保留为历史快照；重新安排原日期时复用并刷新该行 | F1-A1 安排今天+明天→放弃→恢复→只安排后天：活跃计划仅后天；3 条计划行仍在库；再安排明天后仅明天/后天活跃、今天旧行仍隐藏；历史顺序正确 |
| F2 | 共享工作区旧读取覆盖当前工作；跳过误跳其他事项 | 前端共享快照 store 递增序号保护（旧响应丢弃）；`skip_focus_work_item` 请求携带点击时当前工作 ID，Rust 同一 `IMMEDIATE` 事务内核对，不一致返回 `focus-work-item-changed` | F2-A1 延迟显示 A 为当前工作的读取响应，切换到 B 后放行旧响应，界面仍为 B；F2-A2 过期 A 跳过返回错误、B 仍为当前工作、无新增 skipped 事件；F2-A3 正确 B 跳过成功并进入待跟进 |
| F3 | 完成/放弃后无法补录已跳过工作 | `on_work_item_closed` 不再解决待补充事件；已完成/已放弃事项在仍有未解决 skipped 事件时允许补录，进度入库与解决事件同一事务；无待补充事件的终态事项仍拒绝追加进度 | F3-A1 跳过→完成、跳过→放弃两条路径都能从待跟进补录；补录后移出待跟进、事项状态和历史不变、进度可读 |
| F4 | 现用验证脚本仍断言 schema 8 / 旧迁移清单 | `VerifyCommon.ps1` 期望 schema 10 与 0001～0010 完整迁移名；Release 诊断入口、T1-02、T1-04、M1 现用回归脚本同步；历史升级夹具（schema 3/7/8 起点）保持各自原版本 | F4-A1 现用入口识别当前 schema 10 与完整迁移清单；历史升级夹具仍提供正确升级起点 |
| F5 | 关闭兜底可能操作非本轮实例 | 首选本轮 Process/已验证窗口句柄；CDP 兜底前核对 Debug 实例与隔离库身份（runtimeMode+dataRoot+databasePath），不匹配返回非 0 且不点击；新增双实例专项验收脚本 | F5-A1 正确身份关闭成功并真实退出；正确端口上的错误身份被拒绝、实例未被关闭 |
| F6 | 验收证据含开发机绝对路径 | `verify-m2-ui.ps1` 生成 `m2-ui-orchestration.json` 与 `run-summary.json` 的 exe 路径改为仓库相对 `target/debug/workmanager.exe`，保留 SHA-256/大小/原测试结果；旧证据文件按同口径修正 | F6-A1 两份重新生成的证据无 `D:\工作事项看板` 绝对路径，SHA-256 与结果字段保留 |

修复验证命令、退出码和证据见 [M2-REPORT.md](../../testing/reports/M2-REPORT.md) 第 9 节；本轮仍待独立复核，用户验收和合并授权另行记录。

## M2 独立复核四项修复（2026-12-04，复核基线 `c6e12c9`）

独立复核基线为 `c6e12c9d39c3b46410781872da8c5a617830eede`，范围仅下面四项；复用现有代码和验证入口，改动尽量小，四项一起交付。本轮新增 migration `0011_daily_plan_restore_watermark`（schema 10 → 11），不新增运行时依赖。

| 编号 | 复核问题 | 修复口径 | 验收项 |
| --- | --- | --- | --- |
| R1 | 恢复后旧排期重新出现（依赖系统时钟先后） | 计划行保存恢复事件实际写入顺序水位 `restore_watermark`；活跃条件改为水位等于最新 `restored` 的 `write_order`；重新安排原日期复用原行并刷新水位；schema 10 旧库升级按旧规则一次性回填，保证升级前后可见性不变 | R1-A1 两次恢复同时间：安排 A→放弃→恢复→重新安排 A→放弃→恢复（第二次恢复 `occurred_at` 改为与第一次相同）→只安排 B：快照与真实界面只显示 B，旧 A 行保留；R1-A2 第二次恢复时钟回拨（occurred_at 早于第一次 1 小时）同样只显示 B；R1-A3 重启读回一致；R1-A4 schema 10 旧库升级回填与升级后复用原行 |
| R2 | 跨页操作时旧快照覆盖新状态 | 共享 workspace store 统一处理读写结果：写结果只在序号大于已应用写结果时生效；写结果生效推进写代际，写生效前发出的读取响应即使更晚到达也丢弃；页面统一通过 `runCommand` 处理写结果 | R2-A1 先切到 B 的晚到写结果不覆盖已应用的 C（界面保持 C）；R2-A2 切页读取先返回旧值、随后置顶写入成功，界面显示已保存的置顶；R2-A3 保留旧读取延迟回归与过期跳过 ID 校验（不写入跳过事件） |
| R3 | 关闭专项脚本未守卫 `-OutputDir` | `test-m2-close-target.ps1` 在创建目录、复制 EXE、启动实例前复用现有原生路径守卫（test-root + uat-root-target）；创建后记录卷序列号/文件 ID/最终路径/身份摘要，启动前与递归清理前复验；越界/父级目录联接在任何写入或启动前拒绝，身份不一致停止清理并保留现场 | R3-A1 获准隔离目录下正常双实例关闭仍通过；R3-A2 自定义输出目录父级为真实 Junction 时在任何写入/启动前被拒绝；R3-A3 清理前身份不一致时停止递归删除并保留现场 |
| R4 | 自定义 EXE 路径重新进入证据 | `verify-m2-ui.ps1` 的 `exePath`、`run-summary.exe.path` 与 `command` 中 EXE 参数：仓库内写仓库相对路径，仓库外写 `<external-exe>`；保留 SHA-256 与文件大小；已脱敏历史证据不改写 | R4-A1 仓库内、仓库外两种 EXE 路径运行后两份 JSON 可解析且相关字段无机器绝对路径；SHA-256/大小保留 |

逐项实际命令、退出码、PASS/SKIP、代码提交和最终 HEAD 见 [M2-REPORT.md](../../testing/reports/M2-REPORT.md) 第 10 节；状态仍为「待独立复核」，用户验收和合并授权另行记录。
