# M3 每日复盘与提醒测试报告（M3-01 ～ M3-05）

**任务：** M3 每日复盘与提醒（工作日历、到岗、逐项复盘与断点续接、复盘提醒、Windows 托盘与后台）\
**分支：** `task/M3-daily-review-reminders`\
**开工基线：** main `e30998149227759c477fd65a473bc46b4a21c2b9`（schema 11）\
**验证代码：** 实现提交 `f812dd2`，自测与证据提交 `8c01a9e`；R3 整改 `3b5837f`；R4 复核整改见 `479091d`；R5 代码/脚本提交 `f8b451f`；R5 调度兜底 `3e02ee6`、`b16c059`；R6 测试隔离修复 `10b62b0`、`1b679cc`；R7 时钟完整写入与拒绝终止补正 `646f2cd`；R8 定向补正 `75dd9e3`、复核自检 `993c68f`；证据与报告随后续文档提交；最终 HEAD 以 PR #24 为准。E2E 使用本轮复制到隔离目录的 `target\debug\workmanager.exe`（2026-12-08 重新构建，R6/R7/R8 未改产品代码，SHA-256 `9B7CB7DA303B2FC3CAEB849845F8F75BC5E0D4435CA9842FE9B93C2EFCDCFADF`）\
**状态：** 开发自测、阶段联测及 R3～R8 整改完成；R8 独立复核通过；用户于 2026-12-10 明确确认 M3 用户验收全部通过；PR #24 已于 2026-12-10 合并至 main，合并提交 a07be52b73c44f37e6ab8904d71df129cd3bff40；M4 未启动\\
**报告日期：** 2026-12-07（初版）；R3 整改与复测：2026-12-08；R4 复核整改与复测：2026-12-08；R5 复核修复与复测：2026-12-08；R5 调度兜底补正：2026-12-09；R6 测试隔离修复与复测：2026-12-09；R7 定向补正与复测：2026-12-09；R8 定向补正与复测：2026-12-09；R8 独立复核：2026-12-10；M3 用户验收：2026-12-10

---

## 1. 结论

M3-01～M3-05 已完成开发自测、阶段联测、R3 八项整改与 R4 复核整改：

- `cargo test --workspace`：**292 passed / 0 failed / 2 ignored**（R3 为 280）。
- `npm run check`：svelte-check **0 errors / 0 warnings**；Bridge、标题交叉契约、Design Token 共 **49/49 tests PASS**。
- `npm run build`、`cargo fmt --all -- --check`、`git diff --check` 退出码均为 0。
- M3 Debug 真实 WebView2 阶段联测：**82/82 PASS**（R3 为 73/73），覆盖“上个工作日有计划 → 到岗 → 提醒 → 部分复盘 + 补录 → 关窗到托盘 → 退出重启续接 → 完成复盘 → 提醒停止 → 设置/Toast/开机启动/工作日历 → 18:30 截止 → 昨天没有工作”，并新增同次唤醒去重、下一次独立唤醒、正式配置哨兵、旧标记迁移/未知标记保留。
- Toast 安装归属/超时专项：PowerShell 汇总 **30/30 PASS**；四个 CDP 阶段 **7/7 PASS**（开启 1、同通道冲突 2、关闭 1、超时 3）。
- M3 联测隔离专项：**15/15 PASS**，含先前已有 evidence/旧汇总时的零写入、原生守卫拒绝、对照实例存活、种子/探针原始 Junction 路径拒绝。
- T1-04 Release UI：主链路 **107/107**、最小窗口 **11/11**、故障回滚 **13/13**、持久化 **15/15**、DB 探针 **71/71**，全部 PASS；最小窗口 `sizeNear860x640` 已从 FAIL 修复为 PASS（根因是脚本取错窗口句柄）。
- Release 构建 SHA-256 `30f48647871860f000345a8de5bc6986726a145d4b614d129704487375655994`；Debug 构建 SHA-256 `95BE20964DE852B167D7C4416B65A7AB714E7F3D17F8A98DE3F507AA8F5EDC3A`。

本节自动化与构建结果中的“通过”仅指对应开发自测/阶段联测证据，不替代独立复核或用户验收结论；R8 独立复核与用户验收分别记录于第 16 节和第 17 节。

R7 定向补正在 R6 基线上完成：新增时钟写入回归 **15/15 PASS**（修复前为 1/15），隔离专项 **97/97 PASS**（含内嵌 Debug E2E **82/82**），Toast 专项 **32/32 PASS**，两个预期的故障注入用例均以 exit 1 终止并输出拒绝标记。详见第 15 节。

R8 定向补正在 R7 基线上完成：修复跨进程中文断言、设置清理异步加载竞态，并补齐 `fstatSync` EIO 回归。时钟 **16/16 PASS**、隔离专项 **97/97 PASS**（含 E2E **82/82**、设置清理 **4/4**）、Toast **32/32 PASS**；同一 GBK 捕获环境由修复前 **93/97** 恢复为 **97/97**。详见第 16 节与 [R8 证据目录](M3-assets/r8-20261209/)。

## 2. 交付范围

- Rust Core：`calendar`（官方年度数据导入、周历默认推断、手动覆盖、上一个工作日、月度视图）、`settings`（上班时间、Toast 授权）、`daily_review`（到岗、待复盘队列、逐项三态、补录、无工作、整日跳过、提醒策略）。
- schema 12：`calendar_days`、`attendance_records`、`daily_reviews`、`daily_review_items`、`reminder_state`；`work_item_history` 增加 `progressed`。
- Tauri：15 个 typed IPC、托盘、关闭隐藏、后台调度线程、开机启动（HKCU Run 只保存命令，安装归属在 `HKCU\Software\WorkManager`，启动时按归属修复路径）、Toast 授权与开始菜单快捷方式。
- 前端：工作总览复盘面板、复盘对话框、提醒横幅、工作日历页、设置页复盘/Windows/日历项、严格 Bridge 与运行时契约校验。
- 文档：DEC-037 / DEC-038、PRD/计划/技术设计/UI 规范同步、本报告与 STATUS。

## 3. 数据模型与关键规则

- 工作日历：官方数据与手动覆盖分表分行存储（`PRIMARY KEY (calendar_date, source)`），读取时 `manual > official > default`；清除手动覆盖后能回退到官方数据。内置 2025、2026、2027 三个年度文件，记录公告标题、文号、发布日期与 `gov.cn` 来源 URL。
- 上个工作日：从业务日期向前逐日查询有效日期类型；普通周一取周五，国庆/春节等假期回退到节前最后一个工作日，官方调休周末按工作日参与。
- 待复盘：启动和提醒检查时，若今天是工作日、上个工作日有真实计划且无任何复盘记录，自动创建 `pending` 复盘并快照计划项；未完成复盘按 `work_date` 升序优先。
- 逐项结果：每个计划项单独保存；`completed` 复用完成动作与历史，`progressed` 追加 `progressed` 历史并更新为进行中，`not_executed` 不改变状态/历史/进度。
- 无工作/跳过：无工作把计划项写成 `not_executed` 快照并完成，跳过只改复盘状态；两者都不改变事项生命周期和进度记录。
- 补录：事务内创建待安排事项、写入 `work_logs.work_date = 复盘日期` 的进度、生成复盘条，再按结果应用生命周期。
- 提醒：工作日 `[上班时间, 18:30)` 内每 5 分钟一次；完成/跳过后待复盘为空即停止；启动与睡眠恢复各补发一次；`reminder_state` 持久化最后发送时间。启动/页面刷新时用快照 `reminderActive` + `reminderLastSentAt` 恢复提醒横幅，避免事件早于前端监听时丢失。
- 托盘/后台：`CloseRequested` 拦截为 `hide()`，进程与调度器继续；托盘菜单提供打开、立即复盘、我已到工位、退出；退出调用 `app.exit(0)`。
- 开机启动：写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `WorkManager` 值，仅为带引号的当前 EXE；安装归属单独写在本应用注册表键，关闭时一并清理；启动时若归属属于本安装且与当前 EXE 不一致则自动修复。
- Toast：默认关闭；开启前在设置页展示固定快捷方式路径与用途，确认后创建快捷方式并发送测试通知，关闭时删除快捷方式；通知文案固定为通用提醒。

## 4. 逐项验收结果

| 编号 | 结果 | 证据 |
|---|---|---|
| A1 内置 2025～2027 官方日历与上工作日 | 通过 | `cargo test -p workmanager-core --test calendar`（5 passed）：2026-10-01 休息、2026-09-20 调休上班、2026-12-07 → 2026-12-04、2026-10-08 → 2026-09-30、2027-02-15 → 2027-02-14；E2E 面板显示“12月4日 星期五” |
| A2 手动覆盖优先级与持久化 | 通过 | `calendar.rs` 覆盖官方/默认、清除回退、重启持久化；E2E 保存 12-05 为工作日（`data-source=manual`），重启后探针 `calendarCounts.manual=1`，设置清理轮恢复默认并探针为 0 |
| A3 复盘日期规则 | 通过 | `calendar.rs` 普通周末 `is_workday=false`；`daily_review.rs` `rest_day_does_not_create_review`；调休周日按工作日参与计算 |
| A4 到岗记录 | 通过 | E2E 点击「我已到工位」；探针 `attendance=[{plannedStartAt:2026-12-07T01:00:00.000Z, actualArrivalAt:...}]` 两项分别保存；重复点击不覆盖（`daily_review.rs`） |
| A5 入口读取真实计划 | 通过 | E2E 打开复盘对话框 `items=2`，顺序与标题来自 2026-12-04 计划 |
| A6 三种逐项结果 | 通过 | E2E 逐项选择；探针 `itemAStatus=in_progress`、`itemBStatus=completed`、历史 `progressed,completed`；`not_executed` 保持状态由 `daily_review.rs` 覆盖 |
| A7 断点续接 | 通过 | E2E 部分确认后关闭并重启，继续复盘显示 `2 / 2` 已回显；`daily_review.rs` 重启续接与最早未完成优先 |
| A8 计划外补录 | 通过 | E2E 复盘内补录第三项，探针 `reviewItems` 含 `unplanned`，`work_logs.workDate=2026-12-04`；`daily_review.rs` 校验项目关联与未执行结果拒绝 |
| A9 昨天没有工作 | 通过 | E2E 18:30 后用「昨天没有工作」完成复盘；探针 `status=completed, noWorkConfirmed=true`，两个事项仍 `not_started`，`work_logs=0`；`daily_review.rs` 快照覆盖 |
| A10 整日跳过 | 通过 | `daily_review.rs` `skip_review_only_changes_review_status`：跳过后状态、结果、历史不变，后续结果写入返回 `review-not-open` |
| A11 提醒时段与节奏 | 通过 | E2E 09:00 提醒、09:06 再次提醒、完成后 09:21 无提醒；18:29 提醒、18:31 无提醒且 `lastSentAt` 停在 18:29；`reminder_policy...` 覆盖 08:59/09:00/09:03/09:05/18:29/18:30 |
| A12 启动与睡眠补发 | 通过 | E2E 首轮启动补发；挂起进程 6 秒恢复后补发一次；重启后再次启动补发；`reminder_state` 持久化 |
| A13 通知隐私 | 通过 | E2E 横幅文本固定“有一项上一工作日复盘待处理”，断言不含“虚构”“商品”“客户”；托盘提示只显示数量；Toast 文案固定 |
| A14 托盘与后台 | 通过（菜单点击未自动化） | E2E：关闭后进程存活、主窗口 `IsWindowVisible=false`；后台提醒重新显示窗口；横幅与 `2 / 2` 进度保留。托盘菜单“打开/立即复盘/我已到工位/退出”为代码路径，未做真实菜单点击自动化（见第 8 节遗留） |
| A15 开机启动 | 通过（R4 更新归属位置） | E2E 设置页开启后 Run 值等于 `"<test-root>\...\app\workmanager.exe"`；安装归属写入应用注册表键；篡改为 `C:\fake\WorkManager.exe` 后重启，启动时自动修复为当前 EXE；清理轮删除 Run 值与归属值。 |
| A16 Toast 默认关闭与授权 | 通过（视觉显示未确认） | E2E 默认“关闭（未创建任何快捷方式）”；开启前披露完整路径与用途；确认后 `toastEnabled=true`、快捷方式存在、测试通知 API 成功；关闭后设置 false、快捷方式删除。系统托盘/桌面是否实际弹出通知未做视觉截图确认 |
| A17 上班时间未设置 | 通过 | `settings` 单测拒绝 `9:00`/`09:00:00` 等；未设置时提醒 `no-work-start-time`；E2E 设置页读取 09:00 并可保存/清除 |
| A18 schema 11 旧库升级 | 通过 | `cargo test -p workmanager-core --test daily_review_migration`（2 passed）：旧事项/历史/计划/进度保留，新表为空，`reminder_state` 单行，`user_version=12`，`progressed` 可写、未知事件拒绝 |
| A19 阶段联测全链路 | 通过 | E2E 46/46，见第 6 节 |
| A20 自动化与范围检查 | 通过 | `cargo test --workspace` 270 passed / 2 ignored；`npm run check`、`npm run build`、`cargo fmt --check`、`git diff --check` 退出码 0；未实现 M4/M5；无真实工作数据、无数据库/截图外业务数据入库；`windows`/`chrono` 为已有 lock 内依赖的直接声明，无新增 crate |

## 5. 自动化测试与命令

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --workspace` | 270 passed / 0 failed / 2 ignored | 0 |
| `cargo test -p workmanager` | 31 passed / 0 failed | 0 |
| `cargo test -p workmanager-core --test calendar` | 5 passed | 0 |
| `cargo test -p workmanager-core --test daily_review` | 12 passed | 0 |
| `cargo test -p workmanager-core --test daily_review_migration` | 2 passed | 0 |
| `cargo test -p workmanager-core --test daily_work_migration` | 3 passed | 0 |
| `npm run check` | svelte-check 0 errors/warnings；review Bridge 11/11；既有 Bridge 与 Design Token 检查全部通过 | 0 |
| `npm run build` | Vite 构建成功 | 0 |
| `cargo fmt --all -- --check` | 无差异 | 0 |
| `git diff --check` | 无空白错误 | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-ui.ps1` | 46/46 PASS | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-toast.ps1` | 3/3 PASS | 0 |

2 个 ignored 均为仓库既有的、需要特殊系统权限或真实安装环境的用例，未计为通过。

## 6. M3 Debug 阶段联测

**环境：** `D:\WorkManager-test-data\m3-e2e-20261207-195519` 隔离目录；Debug EXE `target/debug/workmanager.exe`；`WORKMANAGER_TEST_PORTABLE_ROOT` + WebView2 CDP 端口 + `WORKMANAGER_TEST_CLOCK_FILE`（2026-12-07 业务时刻）+ 2 秒提醒 tick。数据全部为虚构内容。

**链路：**

1. 首次启动创建 schema 12，写入虚构项目、两个工作事项和 2026-12-04 计划，设置上班时间 09:00。
2. 09:00 启动：总览显示 `12月4日 星期五` 与「开始复盘」；启动补发通用提醒；点击「我已到工位」记录计划/实际时间；09:06 再次提醒。
3. 挂起进程 6 秒后恢复：`Resume` 模式补发一次提醒；开始复盘，逐项保存“有推进”“已完成”，补录第三项计划外工作。
4. 点击标题栏关闭：进程存活、主窗口隐藏；09:12 后台提醒重新显示窗口，横幅与进度保留。
5. 09:15 重启：启动补发；继续复盘显示 `2 / 2` 与三项结果回显；完成复盘后提醒停止，09:21 不再提醒。
6. 设置页：上班时间 09:00；Toast 默认关闭并显示路径/用途，确认开启（快捷方式存在、`toastEnabled=true`），关闭清理；开机启动开启写入注册项，篡改路径后重启自动修复；工作日历把 12-05 手动覆盖为工作日，清理轮恢复默认。
7. 18:29 新用例：启动提醒、18:31 不再提醒且 `lastSentAt` 停在 18:29；用「昨天没有工作」完成复盘，事项状态仍为 `not_started`，无进度记录。

**证据：**

- 汇总：`docs/testing/reports/M3-assets/e2e-20261207-195519/m3-e2e-summary.json`（46 checks，全 PASS）
- 阶段 JSON：`m3-ui-first.json`（7）、`m3-ui-resume.json`（9）、`m3-ui-tray-reminder.json`（2）、`m3-ui-restart.json`（17）、`m3-ui-settings-cleanup.json`（4）、`cutoff/m3-ui-cutoff.json`（4）
- 截图：`m3-overview-reminder.png`、`m3-overview-cadence.png`、`m3-review-partial.png`、`m3-review-completed.png`、`m3-tray-reminder.png`、`m3-toast-disclosure.png`、`m3-toast-enabled.png`、`m3-calendar-manual.png`、`cutoff/m3-cutoff-1829.png`、`cutoff/m3-no-work-completed.png`
- Toast 专项：`docs/testing/reports/M3-assets/toast-20261207-195625/m3-ui-toast-smoke.json`（3/3）与截图

## 7. 定向核对

- **节假日/调休：** 2026 国庆 10-01～10-07 休息、09-20 调休上班；2026-10-08 的上个工作日为 09-30；2027-02-14 调休周日为 02-15 的上个工作日；2025 数据同样可用。手动覆盖可把普通周末改为工作日、把官方休息日改为工作日，清除后回退官方。
- **18:30：** 18:29 发送，18:30 整及以后 `AfterWindow` 不发送；E2E 用可控时钟验证最后一次发送停在 18:29，复盘仍保留。
- **启动/睡眠补发：** 启动模式与恢复模式绕过 5 分钟间隔，各只补发一次；普通模式按 `last_sent_at` 判断；`reminder_state` 重启后仍生效。
- **状态保护：** “没做”“无工作”“整日跳过”均不改变事项生命周期、不写状态历史、不覆盖既有进度；`completed`/`progressed` 才复用完成逻辑或写 `progressed` 历史。
- **托盘/后台：** 关闭按钮 `prevent_close + hide`，进程与调度器继续；提醒可重新显示窗口；只有托盘 `app.exit(0)` 结束进程（代码路径）。
- **开机启动路径修复：** 真实注册表值篡改为 `C:\fake\WorkManager.exe` 后重新启动，应用自动修复为当前 Debug EXE；关闭后值被删除。
- **Toast：** 默认关闭且无快捷方式；开启前 UI 披露固定路径与用途；确认后快捷方式存在、`windows_toast_enabled=true`、引擎调用 `Show` 返回成功；关闭后快捷方式删除、设置 false。通知的实际桌面显示未做视觉确认。
- **schema 11 升级：** 见 A18；迁移不导入官方日历、不伪造复盘/到岗/提醒数据，官方日历由启动导入（E2E 初始探针 `official=106`）。

## 8. 已知未验证、遗留与风险

1. **托盘菜单真实点击未自动化。** 已验证关闭隐藏、后台提醒、窗口重新显示和进程存活；托盘菜单的“打开/立即复盘/我已到工位/退出”没有通过 UI Automation 真实点击。退出路径仅代码审查，未在 E2E 中点击托盘“退出”结束进程。
2. **Toast 视觉显示未确认。** API 返回成功、快捷方式创建/清理和设置状态已验证；受当前桌面环境影响，未截图确认 Windows 通知中心实际弹出。若显示异常，设置页会保留开关状态，后续可在 M6 Windows 集成验收中确认。
3. **E2E 使用可控时钟与 Debug 构建。** 生产 Release 未验证；提醒 tick、时钟覆盖与恢复检测仅 Debug 行为。
4. **Release 便携验证、Release 故障路径和 M1/M2 的 schema 12 入口未在本轮重跑。** R4 已重跑 T1-04 Release 主链路与最小窗口（全 PASS）；M1/M2 检查器仍只有 schema 12 常量同步，没有在本轮重新执行，不能写成这些入口已通过。
5. **补录只支持新建工作事项。** 复用现有创建/项目校验；未支持选择既有事项补录（当前需求只要求“可以创建工作事项”）。
6. **无计划的上个工作日不自动生成待复盘。** 用户仍可从总览手动开始该日复盘；自动提醒只针对有真实计划的工作日，避免无意义提醒。
7. **提醒可见性策略：** 未开启 Toast 时，后台提醒会显示并聚焦主窗口；开启 Toast 时只发 Toast（失败回退窗口）。重复 5 分钟提醒会再次显示窗口，可能打断当前前台操作；这是当前最小实现，后续使用中如觉得打扰可再调整。
8. **`windows` / `chrono` 直接依赖：** `src-tauri` 直接声明了 lock 中已有的 `windows 0.62` / `chrono`，未新增 crate；`tauri` 启用 `tray-icon` feature（Cargo.lock 已有 tray-icon/muda）。
9. **M3 阶段未做性能/压力测试。** 提醒线程每 20 秒一次轻量查询；未测试长期运行（数天）与大量历史复盘（>1 年）场景。
10. **真实整机睡眠仍未实测。** R4 只向真实 `WorkManagerPowerMonitor` 窗口按真实顺序发送 `PBT_APMRESUMEAUTOMATIC` 与 `PBT_APMRESUMESUSPEND`，并用 NtSuspend 6 秒验证兜底；没有让整机进入睡眠。
11. **Toast 同通道安装冲突与超时只在 Debug 隔离环境验证。** Release 便携环境未重跑这两项；Toast 桌面视觉仍未截图确认。
12. **证据脱敏范围：** 已提交 JSON 中的本机路径已替换为 `<repo>`、`<test-root>`、`%APPDATA%`、`%USERPROFILE%`、`<external-exe>`；截图未逐张复查是否包含路径文本。

## 10. R3 独立审计八项整改（2026-12-08）

**审计基线：** `9149220f78b6374b6a1dc0ea4d706ed4792c8d80`（本轮开工时远端 HEAD 与此相同，无新提交）。本轮在同一分支修复八项，未改写历史、未强制推送。修复代码提交 `3b5837f`；测试证据与文档随后续提交，最终 HEAD 以 PR #24 为准。

| 编号 | 修复结果 | 定向回归与证据 |
|---|---|---|
| 1 隔离 Windows 系统设置 | 正式版与 Debug/测试实例使用不同的开机启动值名（`WorkManager` / `WorkManager.Debug`）、安装标记、Toast 快捷方式名（`WorkManager.lnk` / `WorkManager.Debug.lnk`）和 AppUserModelID。开机启动自动修复只改写“标记等于本安装 ID”的值；未知归属保持原样。Toast 替换/关闭清理前读取 `.lnk` 的 AppUserModelID，同名非本实例文件保留并返回错误；替换改为先写临时文件再原子替换，失败保留旧文件。安装 ID 存于本便携数据库 `settings.installation_id`，随目录移动。 | `cargo test -p workmanager --lib`：`toast::tests::owned_shortcut_can_be_replaced_and_removed`、`same_named_foreign_file_is_preserved_on_replace_and_remove`；`workmanager-core --test settings_installation_id` 2 passed。M3 E2E：正式 `WorkManager` 值/快捷方式哨兵在全部 Debug 操作前后逐字不变；篡改本安装路径后启动自动修复；把标记改为其他安装 ID 后路径不被改写；清理后 Debug 值/快捷方式为空。 |
| 2 联测脚本隔离 | M3 UI/Toast 脚本在任何建目录、写时钟/证据、连接数据库、启动前调用 `guard-t1-04-path.ps1`（test-root / uat-root-target / uat-root / database-target / evidence-dir-target）；启动后通过 `get_database_health` 核对 `runtimeMode=debug-test`、`dataRoot`、`databasePath` 和本轮 PID；删除“按 EXE 名杀所有实例”的前置清理；异常清理只停止本轮 PID、只删除本轮创建且安装标记匹配的启动项/快捷方式。`seed-m3.py`、`probe-m3-db.py`、`inspect-m3-ui.mjs` 也复用原生守卫。 | `test-m3-isolation.ps1` **8/8 PASS**：真实 Junction 根目录被守卫拒绝且目标目录 0 写入；同一 EXE 的对照实例全程存活且数据库可读；脚本内完整 M3 E2E 通过。证据：[m3-isolation-summary.json](M3-assets/r3-20261208/m3-isolation-summary.json)。 |
| 3 恢复现用验证入口 | M1-02/M1-03、M2、T1-04、T1-02、Release 检查的 schema 断言同步到 12，迁移清单补 `0012_daily_review_and_calendar`；schema 7/8、schema 3 历史迁移夹具保持原版本。关窗流程改为“关闭→断言进程存活+窗口隐藏→显式退出→进程结束”；新增真实 `quit_app` IPC（设置页“退出 WorkManager”与托盘退出同一路径），供无托盘点击自动化的 Release/Debug 流程核对明确退出；强制结束只作为失败清理。 | M2 E2E **338 + 37 + 48 + 83** 项 PASS（退出码 0/0）；T1-02 Release **73 + 12** 项 PASS，关闭隐藏/存活/显式退出三项 PASS；T1-04 Release 主 UI **107/107**、故障回滚 **13/13**、持久化 **15/15**、DB 探针 **62/62**、三次关闭显式退出 exit=0；最小窗口 11 项中 10 项 PASS，`sizeNear860x640` 因窗口尺寸未传播到 WebView 记为 FAIL（环境性，未计 PASS）。Release 便携 **107 项 PASS / 0 FAIL**（显式退出后 WAL/SHM 清理通过）。M1 检查器已完成 schema 12 常量同步与语法检查，但仓库没有 M1 编排入口，本轮未单独重跑，不能写成 M1 已通过。 |
| 4 保护已保存的复盘结果 | Core：已确认条目再次确认返回 `review-item-already-confirmed`；存在“已完成/有推进/计划外补录”时“昨天没有工作”返回 `review-no-work-blocked`；空复盘直接完成返回 `review-empty`。UI：已确认结果按钮禁用，存在受保护结果时禁用“昨天没有工作”并显示原因。 | `daily_review.rs` 新增 `confirmed_results_are_read_only_and_block_no_work`、`unplanned_backfill_blocks_no_work_and_cannot_be_changed_to_not_executed`；M3 E2E 完成/补录后提醒停止，重启后结果回显。 |
| 5 修复事项历史读取 | Bridge `HISTORY_EVENT_TYPES` 放行 `progressed`，未知事件继续拒绝；历史顺序保持后端返回。 | `work-item-bridge.test.mjs` 新增 `planned → progressed → completed` 整组读取与 `progressed_by_ai` 拒绝；`npm run check` 通过。M3 E2E 探针历史包含 `progressed,completed,progressed` 且重启可读。 |
| 6 无排期日的手动复盘 | 快照新增 `canStartPreviousReview`（仅工作日且上个工作日无任何复盘记录）；总览在无计划时提供“开始空复盘”；空复盘可补录计划外工作或确认“昨天没有工作”，不能直接完成；已完成/已跳过日期不重复创建。 | `daily_review.rs` `no_plan_previous_workday_can_start_empty_review_or_confirm_no_work`；M3 E2E `empty-review` 8/8、重启后不重复创建 2/2。 |
| 7 改日历后的断点续接 | `start_review` 先检查已有未完成复盘：即使该日期后来改为休息日也允许续接；新开复盘仍要求工作日。最早未完成优先与已确认结果保留不变。 | `daily_review.rs` `open_review_remains_resumable_after_calendar_change_to_rest_day`（保存一项→改休息日→重启→总览继续→完成）；M3 E2E `calendar-partial` + `calendar-resume` 6/6，探针保留 `progressed`/`completed`。 |
| 8 短睡眠恢复补发 | 新增隐藏 Windows 窗口监听 `WM_POWERBROADCAST`（`PBT_APMRESUMESUSPEND`/`PBT_APMRESUMEAUTOMATIC`），通过通道唤醒调度线程；同一次恢复的连续消息合并为一次 Resume 补发；保留 90 秒间隔兜底、5 分钟普通节奏、工作日/18:30/完成停止规则。 | `power_monitor` 单元测试 1 passed；M3 E2E 在 09:08 距上次提醒不足 5 分钟时发送两次真实窗口消息，stderr 中 `mode=resume` 恰增 1，DB `lastSentAt` 变为 09:08，横幅出现且可关闭；随后 NtSuspend 6 秒兜底仍补发。真实机器睡眠未实测（仅真实 Windows 消息路径 + 进程挂起模拟），见第 8 节。 |

### 10.1 本轮命令与退出码

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --workspace` | **280 passed / 0 failed / 2 ignored** | 0 |
| `npm run check` | svelte-check 0 errors/0 warnings；Bridge/Design Token 全部通过 | 0 |
| `npm run tauri -- build --debug --no-bundle` | Debug EXE 构建成功 | 0 |
| `npm run tauri -- build --no-bundle` | Release EXE 构建成功（SHA-256 `3BAAADCB9C89F1FED0BF9A9D39DEE635FD83543A44D8600398B34E11A53B5D2A`） | 0 |
| `pwsh -File scripts\verify\verify-m3-ui.ps1` | **73/73 PASS**；新增正式配置哨兵、短睡眠、空复盘、改日历、隔离清理 | 0 |
| `pwsh -File scripts\verify\verify-m3-toast.ps1` | **10/10 PASS**（Debug 快捷方式隔离、归属、清理） | 0 |
| `pwsh -File scripts\verify\test-m3-isolation.ps1` | **8/8 PASS** | 0 |
| `powershell -File scripts\verify\verify-m2-ui.ps1 -MinWindow` | 338 + 37 + 48 + DB 83 PASS；两次关闭隐藏/显式退出 exit=0 | 0 |
| `powershell -File scripts\verify\verify-t1-02-ui.ps1` | 73 + 12 PASS；关闭隐藏/存活/显式退出 PASS | 0 |
| `powershell -File scripts\verify\verify-t1-04-ui.ps1` | 107 + 13 + 15 + 62 PASS；最小窗口 10/11（`sizeNear860x640` FAIL）；三次显式退出 exit=0 | 1（仅最小窗口尺寸项） |
| `powershell -File scripts\verify\verify-release-portable.ps1` | TOTAL=107 PASS=91 FAIL=0 WARN=1 INFO=15 | 0 |
| `cargo fmt --all -- --check` / `git diff --check` | 无差异 | 0 |

### 10.2 明确未验证项

1. **真实托盘菜单点击**仍未自动化。本轮新增设置页“退出 WorkManager”并与托盘 `app.exit(0)` 共用 `quit_app` 路径；Debug/Release UI 用例通过该真实命令验证“明确退出后进程结束”，但未真实点击托盘菜单“退出”。
2. **真实 Windows 睡眠**未实测。短睡眠补发通过向真实 `WorkManagerPowerMonitor` 窗口发送 `WM_POWERBROADCAST` 验证，另用 NtSuspend 6 秒验证 90 秒兜底；未让整机进入睡眠。
3. **Toast 桌面视觉显示**未截图确认，仅验证快捷方式、AUMID、系统 API 返回和开关流程。
4. **M1 检查器未重跑**：已完成 schema 12 常量同步，但仓库无 M1 编排入口，不能写成 M1 已通过。
5. **T1-04 最小窗口**：R3 时 11 项中 1 项因 860×640 未传播到 WebView 失败；R4 已定位为脚本取错窗口句柄并修复，最终 11/11 PASS（见第 11 节）。
6. **TOCTOU** 按 DEC-029 / Issue #2 仍未消除；普通 SQLite 未加密（DEC-028）。

本轮证据目录：[M3-assets/r3-20261208](M3-assets/r3-20261208/)。交接状态：**待独立复核**；PR #24 保持 OPEN；用户验收、合并与 M4 未开始。

---

## 11. R4 独立复核整改（2026-12-08）

**复核基线：** `f6245e220155a3a384006abafe43c0bf072db49a`（本轮开工前本地与远端 HEAD 一致，工作区干净）。本轮在同一分支整改，未改写历史、未强制推送。第 4～7 项沿用 R3 已通过复核的证据；本轮处理第 1～3 项与原第 8 项同次唤醒重复提醒。**R4 验证代码/脚本 HEAD：`c64b4af`（Rust `1c7fdb9`、M3 脚本 `254310f`、T1-04 脚本 `c64b4af`）；证据与报告提交 `479091d`。其后的文档提交只更新报告/状态/PR 记录，不改产品与脚本。**

| 编号 | 整改结果 | 定向验证与证据 |
|---|---|---|
| 1 Windows 设置隔离 | `HKCU\...\Run` 只保存启动命令；安装归属迁移到 `HKCU\Software\WorkManager`（`WorkManager.Install` / `WorkManager.Debug.Install`）。启动修复只改“归属值等于本安装 ID”的启动项；旧 Run `.Install` 值只有在值等于当前安装 ID 时迁移/清理，未知归属保留。Toast 快捷方式说明带 `|install=<安装ID>`，替换/关闭前同时核对 AppUserModelID、说明归属；同通道安装 B 不能覆盖/关闭安装 A。快捷方式后台任务增加提交门闩：调用方超时后取消尚未提交的写入，已在超时前完成的操作返回真实结果而不是误报失败。 | 单元测试：`system_integration` 5 项（Run 只含命令、其他安装不可覆盖、移动目录修复、旧标记迁移、未知标记保留）；`toast` 5 项（本安装替换/删除、同通道其他安装拒绝、外部同名文件保留、超时取消不发布、超时前完成返回成功）；PowerShell 专项 30/30 + CDP 阶段 7/7。E2E 检查：Run 无 `.Install`、归属在应用键、移动修复、可确认旧标记迁移、未知标记保持原样、A/B 快捷方式哈希与 A 授权不变、超时后无快捷方式且设置保持关闭。 |
| 2 测试隔离与证据脱敏 | 预检阶段原生守卫拒绝后进入 fail-closed：不清理、不写 evidence/汇总，汇总只打印到终端；目标已有 evidence 目录和旧汇总时零写入、已有内容不变。异常清理逐项核对：仅停止本轮创建且启动时间/数据目录匹配的进程；只删除归属仍等于本轮安装 ID 的启动项和快捷方式。`seed-m3.py` / `probe-m3-db.py` 不再提前 `resolve`，把原始绝对路径交给原生守卫。启动前把 EXE 复制到本轮隔离目录，启动后核对 runtimeMode、dataRoot、databasePath 和 PID。证据生成器递归脱敏：仓库内 EXE 用 `target/...` 相对路径，外部 EXE 用 `<external-exe>`，测试根用 `<test-root>`，用户目录用 `%APPDATA%` / `%USERPROFILE%`，并保留计数、检查明细和构建 SHA。 | `test-m3-isolation.ps1` **15/15 PASS**：Junction 根 + 已有旧汇总拒绝后零写入、旧汇总哈希不变、终端-only 汇总；同一 EXE 对照实例存活；经 Junction 的种子/探针均 exit=2 且数据库哈希不变；内嵌 M3 E2E 82/82。已提交 4 个 R3 JSON 与 5 个 R4 JSON 均无本机路径且可解析（`JSON_OK count=28`）。 |
| 3 T1-04 最小窗口 | 定位为验证脚本取错窗口：`$Process.MainWindowHandle` 可能返回同进程辅助窗口，`SetWindowPos` 改的是该窗口，原生尺寸显示 860×640 而 WebView 仍为 1100×780。改为按类名 `Tauri Window` + 标题 `WorkManager` 枚举真实主窗口；记录原生窗口/客户区、DPI、可见/最小化/最大化、WebView 视口、devicePixelRatio 和屏幕尺寸；首次未传播时最小化/还原并重设一次。 | 修复前证据（`t1-04-ui-20261208-184446`）：native `860x640`、client `860x640`、viewport `1100x780`、dpr 1 → `sizeNear860x640` FAIL。修复后连续两次 Release 运行 PASS（`t1-04-ui-20261208-190910`）：native `860x640`、client `844x632`、viewport `844x632`、dpr 1、screen `1920x1080`、`attempts=1`；主链路 107/107、最小窗口 11/11、故障 13/13、持久化 15/15、DB 71/71。Release SHA-256 `30f48647871860f000345a8de5bc6986726a145d4b614d129704487375655994`。 |
| 4 同次唤醒重复提醒 | 恢复事件按 Windows 语义去重：`PBT_APMRESUMEAUTOMATIC` 触发一次补发，随后键鼠输入产生的 `PBT_APMRESUMESUSPEND` 不再触发；`PBT_APMSUSPEND` 开启下一次唤醒周期。保留 600 秒无挂起消息兜底、90 秒调度兜底、5 分钟普通节奏、18:30 截止与复盘完成后停止。 | `power_monitor` 5 项单元测试（AUTOMATIC→3 秒后 SUSPEND 只一次、下一次独立唤醒再补发、仅 SUSPEND 环境一次、无关消息忽略、长间隔兜底）。M3 E2E：真实消息顺序 `0x0012` → 3 秒 → `0x0007`，`mode=resume` delta=1；先 `0x0004` 再 AUTOMATIC 的下一次唤醒 delta=1 且 `lastSentAt=09:09`；09:14 常规 5 分钟提醒、18:29/18:31 截止、复盘完成后停止均在 82/82 检查内。真实整机睡眠未实测。 |

### 11.1 R4 命令与退出码

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --workspace` | **292 passed / 0 failed / 2 ignored** | 0 |
| `npm run check` | svelte-check 0 errors / 0 warnings；Bridge/Design Token **49/49** | 0 |
| `npm run build` | Vite 构建成功 | 0 |
| `npm run tauri -- build --debug --no-bundle` | Debug EXE（SHA-256 `95BE2096…`，18,547,712 字节） | 0 |
| `npm run tauri -- build --no-bundle` | Release EXE（SHA-256 `30F48647…`，12,764,672 字节） | 0 |
| `powershell -File scripts\verify\verify-m3-ui.ps1` | **82/82 PASS** | 0 |
| `powershell -File scripts\verify\verify-m3-toast.ps1` | PowerShell 汇总 **30/30 PASS**；CDP 阶段 7/7 | 0 |
| `powershell -File scripts\verify\test-m3-isolation.ps1` | **15/15 PASS** | 0 |
| `powershell -File scripts\verify\verify-t1-04-ui.ps1` | 107 + 11 + 13 + 15 + 71 PASS；最小窗口 11/11 | 0 |
| `cargo fmt --all -- --check` / `git diff --check` | 无差异 | 0 |

### 11.2 R4 明确未验证项

1. **真实整机睡眠**未实测；只验证真实 Windows 消息路径与 NtSuspend 6 秒兜底。
2. **Toast 桌面视觉**仍未截图确认；同通道冲突与超时只在 Debug 隔离环境验证。
3. **Release 便携**的 M3 提醒/托盘/Toast 未重跑；T1-04 的 Release 主链路与最小窗口已在本轮重跑。
4. **M1/M2 检查器**仍未在 schema 12 重跑，不能写成已通过。
5. **TOCTOU** 按 DEC-029 / Issue #2 仍未消除；普通 SQLite 未加密（DEC-028）。

本轮证据目录：[M3-assets/r4-20261208](M3-assets/r4-20261208/)。交接状态：**待独立复核**；PR #24 保持 OPEN；用户验收、合并与 M4 未开始。

---

## 12. R5 三项复核修复（2026-12-08）

**复核基线：** `0ad1165350a2a478eda72983c8b0dc9fb29d9af0`（本轮开工前本地与远端 HEAD 一致，`git status --short` 为空，无新提交）。本轮代码/脚本提交 `f8b451f`，证据与报告随后续文档提交；最终 HEAD 以 PR #24 为准。本轮在同一分支只处理仍未解决的三项；T1-04 最小窗口 11/11、Toast 安装归属与超时保护、证据脱敏和 R3 第 4～7 项沿用已通过的结论与证据，未重复改写。

### 12.1 修复重复开启自启丢失归属

**根因：** `set_autostart_with` 在 `run_result?` 之后无条件执行“删除应用键归属”，导致第二次提交开启时把刚确认的安装归属删掉；随后状态读取因无归属而显示未开启。

**修复：** 归属只在 `enabled = false` 且当前归属等于本安装 ID 时删除；开启成功始终保留归属。

**验证：** 隔离注册表测试 `system_integration::tests::repeated_enable_keeps_ownership_then_move_and_disable_only_this_install`：
1. 连续两次提交开启：Run 命令仍为带引号的当前 EXE、应用键归属仍为安装 A、`AutostartStatus.enabled=true`；
2. 目录移动后 `repair_autostart_with` 把命令改到新路径并保留归属；
3. 主动关闭只删除本安装的 Debug 命令与归属，正式通道哨兵值保持原样。

命令：`cargo test -p workmanager --lib system_integration`，**7 passed / 0 failed**，退出码 0。E2E 同时复核了移动修复、旧标记迁移、未知归属保留与清理轮。

### 12.2 修复联测失败路径和时钟归属

**预检顺序（两个脚本统一）：**
1. 只读原生路径预检：测试根信任锚、四个/三个用例根创建目标、用例根必须新建或为空（拒绝复用旧数据库/旧证据/旧时钟）、Debug 系统配置必须干净；
2. 创建本轮目录后复核 `uat-root`、`database-target`、`evidence-dir-target`，再创建证据目录、复制本轮 EXE；
3. 最后才写正式配置哨兵。哨兵记录创建前快照与本轮实际写入内容；若后续预检异常，只撤回“本轮创建且当前仍等于写入内容”的 Run 值/快捷方式。

**失败路径：** 预检未完成即 fail-closed：不清理旧资源、不写证据目录、汇总只输出到终端；旧数据库、旧证据、已有启动项/快捷方式保持原样。运行中失败时，只停止本轮创建的进程，只清理当前归属仍等于本轮安装 ID 的 Debug 开机启动项和 Toast 快捷方式；清理不再从数据库读取旧安装 ID，旧库安装 ID 不能作为本轮清理依据。

**时钟写入：** `inspect-m3-ui.mjs` 先确认实例 `runtimeMode=debug-test`、`dataRoot`/`databasePath`，并把时钟限定为本轮 `<uat-root>\clock.txt`。每次写前检查：路径逐字匹配、目标为普通文件、不是重解析点、硬链接数为 1、真实路径仍在本轮根目录；随后以 `r+` 打开，核对打开后的 `fstat` 文件身份/链接数，截断并通过该句柄写入。

**定向验证（隔离专项 35/35 PASS）：**
- 普通旧目录含旧 DB/旧汇总/旧时钟：预检拒绝，目录树逐字不变，旧 DB/汇总不变，已有 Debug 启动项与 Debug Toast 快捷方式保持原样，正式配置不变，汇总仅终端输出；
- 本轮创建 Toast/开机启动后注入异常：Debug 启动项和快捷方式按本轮归属清理，正式配置恢复预检前状态，本轮数据库保留供诊断；
- 其他用例时钟路径被拒绝且两侧内容不变；时钟路径为 Junction/SymbolicLink 时被拒绝且联接目标不变；硬链接目标被拒绝（`nlink=2`）且内容不变。

**证据：** [m3-isolation-summary.json](M3-assets/r5-20261208/m3-isolation-summary.json)（35/35）、[m3-e2e-summary.json](M3-assets/r5-20261208/m3-e2e-summary.json)（82/82）、[m3-toast-summary.json](M3-assets/r5-20261208/m3-toast-summary.json)（32/32）。

### 12.3 修复 600 秒后同次唤醒重复提醒

**根因：** 原 `ResumeEpisode` 对自动恢复和键鼠恢复共用 600 秒兜底判断；自动恢复已补发后，晚到 11 分钟的 `PBT_APMRESUMESUSPEND` 被当成“新一次唤醒”再次补发。

**修复：**
- `PBT_APMRESUMESUSPEND`：只要本周期已补发，无论间隔多久一律忽略；
- `PBT_APMRESUMEAUTOMATIC`：保留 600 秒无挂起消息兜底，只有新的自动恢复才允许开启下一周期；
- `PBT_APMSUSPEND`：清空周期状态，下一次恢复重新补发；
- Debug 测试可缩短兜底间隔（`WORKMANAGER_TEST_RESUME_EPISODE_LIMIT_MS`），用真实消息路径复现“超过兜底间隔的晚到消息”。

**验证：**
- 单元测试 `automatic_resume_then_late_user_resume_notifies_only_once` 用可控 `Instant`：自动恢复 → 3 秒/30 秒/11 分钟/20 分钟 SUSPEND 全部不补发；随后 `PBT_APMSUSPEND` → 自动恢复只补发一次；下一次键鼠消息不再补发。`cargo test -p workmanager --lib power_monitor`，**5 passed / 0 failed**，退出码 0。
- M3 E2E：把兜底间隔缩短为 2 秒，按真实顺序发送自动恢复，3 秒后再送键鼠恢复消息；`mode=resume` 增量 **1**；下一次独立唤醒（先挂起再自动恢复）增量仍 **1**；5 分钟常规提醒、18:29 发送/18:31 停止、复盘完成后停止均在 82/82 全链路内通过。
- **模拟消息与真实整机睡眠分别记录：** 本轮验证的是向真实 `WorkManagerPowerMonitor` 窗口发送的真实 Windows 消息，以及 NtSuspend 6 秒的调度兜底；**真实整机睡眠仍未实测**，不能写成已通过真实睡眠。

### 12.4 R5 命令与退出码

| 命令 | 结果 | 退出码 |
|---|---|---|
| `cargo test --workspace` | **293 passed / 0 failed / 2 ignored** | 0 |
| `cargo test -p workmanager --lib system_integration` | 7 passed / 0 failed | 0 |
| `cargo test -p workmanager --lib power_monitor` | 5 passed / 0 failed | 0 |
| `npm run tauri -- build --debug --no-bundle` | Debug EXE 构建成功；SHA-256 `9B7CB7DA303B2FC3CAEB849845F8F75BC5E0D4435CA9842FE9B93C2EFCDCFADF`，18,548,736 字节 | 0 |
| `powershell -File scripts\verify\verify-m3-ui.ps1` | **82/82 PASS** | 0 |
| `powershell -File scripts\verify\verify-m3-toast.ps1` | **32/32 PASS** | 0 |
| `powershell -File scripts\verify\test-m3-isolation.ps1` | **35/35 PASS**（含旧库/旧证据/旧快捷方式拒绝、故障清理、时钟路径/联接/硬链接守卫、内嵌 E2E 82/82） | 0 |
| `cargo fmt --all -- --check` / `git diff --check` / `node --check scripts/verify/inspect-m3-ui.mjs` | 无差异 / 无输出 | 0 |

### 12.5 R5 未验证项

1. **真实整机睡眠**未实测；只验证真实 Windows 消息路径、缩短兜底间隔的晚到键鼠消息，以及 NtSuspend 6 秒调度兜底。
2. **Release 未重建/未重跑**；本轮只改 Debug/测试脚本与 Rust 恢复状态机，Release 的 M3 提醒、托盘和 Toast 沿用 R4 未重跑结论。
3. **TOCTOU** 按 DEC-029 / Issue #2 仍未消除；时钟写入的路径/句柄校验降低了窗口，但没有宣称消除并发替换。
4. **Toast 桌面视觉**仍未截图确认；同通道冲突与超时仍只在 Debug 隔离环境验证。

本轮证据目录：[M3-assets/r5-20261208](M3-assets/r5-20261208/)。交接状态：**待独立复核**；PR #24 保持 OPEN；用户验收、合并与 M4 未开始。

---

## 13. R5 调度兜底补正（2026-12-09）

接手时 [PR #24](https://github.com/shuaikun853-dev/work-kanban/pull/24) 已到 `42544cb`。第 12 节记录了原 R5 `f8b451f` 的自启、联测隔离和晚到键鼠恢复修复及实测。本次继续修复 M3-04 的调度兜底，实现提交 `3e02ee6` 与 `b16c0591a00c7474f3c1c690b8a1f95dbf467956`。

- 间隔达到 90 秒后，旧调度器可以先按兜底发送恢复提醒，随后再从系统消息收到同次恢复。补正后，同一个恢复状态统一决定是否补发，Windows 消息通道只负责唤醒调度线程。已到达的系统消息优先被领取。已观察到的同次挂起与恢复由兜底先处理时，后到的自动恢复和键鼠消息都被吸收。
- 下一次独立挂起和唤醒仍补发一次。Windows 提供最近唤醒时间时，即使遗漏挂起消息，也能区分同次唤醒与下一次短睡眠。取不到唤醒时间且未收到挂起消息时，自动恢复沿用原有的时间间隔兜底。复盘提醒的 5 分钟常规节奏、工作日、18:30 截止及完成后停止由 Core 专项用例覆盖。

| 定向验证 | 结果 | 退出码 |
| --- | --- | --- |
| `rustc --edition=2024 --test <临时目录>/resume_red.rs`，运行所得测试程序 | 按原实现复现兜底先到、系统消息随后到达时请求两次补发。编译成功，断言预期 1 次、实际 2 次 | 1（运行测试程序） |
| `cargo test --offline --lib --manifest-path <临时目录>/Cargo.toml` | 按仓库锁定的 Windows 依赖版本编译实际 `power_monitor.rs`。10/10 PASS，覆盖两种到达顺序、11 分钟后到达的消息、下一次独立唤醒、漏收挂起消息后的独立短睡眠及无唤醒时间的兜底 | 0 |
| `cargo test --locked --offline -p workmanager-core --test daily_review reminder_policy_covers_window_cadence_startup_resume_and_completion -- --exact` | 1/1 PASS，固定时刻验证 5 分钟节奏、18:30 截止、唤醒补发和复盘完成后停止 | 0 |
| `rustfmt --edition 2024 --check src-tauri/src/power_monitor.rs src-tauri/src/scheduler.rs`、`git diff --check` | 两个变更模块格式和补丁空白检查通过 | 0 |

本次用可控时间和模拟消息做了 Windows 定向验证。真实整机睡眠、完整 M3 联测及 Release 未在本次补正执行。原 R5 联测与 R4 的 T1-04 最小窗口报告仍对应各自的受测版本。当前为**待独立复核**。

实际加载上游 Ponytail full `df9e89941d50419fd5bcf1de41e28097f1db49b2` 和 Matt Pocock Implement `f56ededbf47d58775d2f18985744a6b0b7b06cb9`，并使用本地 TDD、接收代码审查技能。

## 14. R6 独立复核三项测试隔离修复（2026-12-09）

**复核基线：** `9671e85392f7de4661e6c24bc7a3d2227b2d1833`（接手时远端 `task/M3-daily-review-reminders` HEAD）。本地工作区原在 `42544cb`，`git status --short` 为空，已 fast-forward 到基线；`9671e85` 相比 `42544cb` 只新增 `3e02ee6`、`b16c059` 的调度兜底修复（`power_monitor.rs`、`scheduler.rs`、报告与状态），不涉及本轮三项测试隔离问题。逐项核对后 A1～A3 在基线上仍未修复。本轮在同一分支修复，未改写历史、未强制推送；代码/脚本提交 `10b62b0`（主体）与 `1b679cc`（复核自查修正），证据与文档随后续文档提交，最终 HEAD 以 PR #24 为准。

**初始状态：** A1、A2、A3 均为「未验证」。修复前用基线脚本做了可复现探针：A1 为复现“真实路径已有用户快捷方式”短暂写入真实 Debug 配置（探针结束已恢复），A2/A3 只使用隔离测试根/隔离注册表键。证据见 [red-probe-summary.json](M3-assets/r6-20261209/red-probe-summary.json)：

- A1：在真实 Debug Toast 快捷方式路径放入替身后运行基线 `test-m3-isolation.ps1`。脚本先写真实 Debug Run 值与安装归属，随后才检查快捷方式并拒绝；退出码 1，拒绝后真实 Debug Run/归属仍指向夹具，遗留测试值（探针后已手动恢复）。
- A2：在隔离键写入“当前归属=另一安装、旧标记=本轮、Run=另一安装命令”后调用基线 `Clear-M3OwnedAutostart`；函数返回 true 并删除了另一安装的启动命令。
- A3：基线 PowerShell 时钟更新经硬链接写穿到其他轮次时钟（`10:00`→`09:08`），首次创建覆盖预先存在的本轮 `clock.txt`（`08:00`→`09:00`）。

### 14.1 A1 隔离专项保护已有配置 —— 通过

**根因：** `test-m3-isolation.ps1` 在创建配置夹具前未先做“真实 Debug 配置干净”和原生路径预检；夹具直接写真实 `HKCU` Debug Run 值、安装归属和真实 Toast 快捷方式，并且先写 Run/归属、后检查快捷方式，拒绝或异常时没有哨兵恢复。模拟“已有配置”的用例因此会覆盖真实用户配置。

**修复：**
1. 隔离专项先预检：真实 Debug 配置（Run、旧标记、安装归属、Toast 快捷方式）必须干净，记录真实 Debug/正式版配置快照；不干净时保留原值并 fail-closed，只输出终端汇总，不创建任何夹具或测试文件。
2. `verify-m3-ui.ps1` 增加仅隔离专项可用的 `-TestRunKey`、`-TestAppKey`、`-TestShortcutDir`，把 Debug 系统配置重定向到 `HKCU:\Software\WorkManager\M3Isolation-<stamp>` 命名空间与测试根内的 Toast 替身目录；测试键只补建缺失项（`New-Item -Force` 重建已存在注册表键会清空值，已实测并规避），真实用户配置不参与；未检测到任何已有配置时直接拒绝运行真实产品联测（fail-closed），避免产品进程写入真实配置而脚本只核对测试键。
3. 模拟“已有自启”“已有 Toast”时，哨兵记录每一项的创建前状态和本轮实际写入；恢复时只撤回仍等于本轮写入值的内容，被外部改动的值保留并输出 `ISOLATION_FIXTURE_KEEP`。
4. 正式版配置哨兵仍按创建前状态和本轮写入值记录，异常时只撤回仍等于本轮写入内容的 Run 值/快捷方式。

**验收证据（隔离专项 84/84 PASS）：** 已有自启时隔离键 Run/旧标记/归属逐项保留、不创建本轮目录、汇总仅终端；已有 Toast 时替身字节不变、不创建自启配置；隔离测试配置模式在没有任何已有配置时 fail-closed 且不创建本轮目录；配置夹具哨兵在“本轮写入后外部改动”时保留外部值、只撤回本轮值；每个场景结束及最终均逐项比对真实 Debug/正式版配置与运行前一致；真实 Debug 配置无测试残留。

### 14.2 A2 故障清理以当前归属为准 —— 通过

**根因：** `Clear-M3OwnedAutostart` 用“当前安装归属等于本轮 **OR** 旧标记等于本轮”判断所有权，当前归属属于另一安装时仍会按旧标记删除其启动命令；也没有核对本轮创建记录与当前 Run 值。

**修复：** 当前安装归属优先。归属存在时必须等于本轮安装 ID，否则保留；归属为空时旧标记等于本轮才可作为辅助证据；随后必须核对当前 Run 值等于本轮创建记录（本轮写入的隔离 EXE 命令），不一致或无法确认时保留。旧标记只在本轮 ID 匹配时删除；旧数据库里的安装 ID 不作为所有权凭据——本轮安装 ID 只取自本轮新建数据库的运行时读取。`verify-m3-ui.ps1` 从复制本轮 EXE 后记录期望 Run 值并传入清理函数；Toast 专项不创建开机启动，传“无创建记录”时保持不清理。

**验收证据（隔离专项 84/84 PASS）：** 覆盖“当前归属是另一安装、旧标记仍是本轮”时另一安装的启动命令、归属和旧标记全部保留；归属为空且旧标记为本轮时作为辅助证据清理；归属为本轮时按创建记录清理；当前 Run 值与本轮记录不一致时保留；归属与旧标记都无法确认、以及无创建记录时均保留。故障清理用例先在输出中证明本轮已创建 Run 值、安装归属和 Toast 快捷方式（`M3_E2E_FAULT_CREATED ... shortcut=True expectedRun=<本轮 EXE>`），再注入失败，随后核对资源已按本轮归属清理且正式配置恢复。

### 14.3 A3 时钟拒绝后终止写入 —— 通过

**根因：** PowerShell 的 `Set-M3RoundClock` 使用 `OpenOrCreate` 写时钟，不检查实际路径、重解析点、硬链接数和打开后文件身份，也不做首次独占创建；`inspect-m3-ui.mjs` 虽已拒绝异常时钟，但 `verify-m3-ui.ps1`/`verify-m3-toast.ps1` 收到检查器拒绝后仍继续后续阶段并写下一个时钟。

**修复：**
1. 新增 `scripts/verify/m3-clock.mjs`，由检查器和两个 PowerShell 编排共用的唯一时钟写入实现：编排显式传入本轮 `--data-root`，时钟必须等于该轮 `<uat-root>\clock.txt` 且位于测试根内；首次创建用 `wx` 独占创建；后续写入先检查普通文件、非符号链接、`nlink=1`、实际路径（`realpath`），再以 `r+` 打开并核对 `ino/dev/nlink` 文件身份后 `realpath` 复核，最后截断写入。`inspect-m3-ui.mjs` 仍要求本轮实例身份已核对后才写时钟。
2. PowerShell `Set-M3RoundClock` 改为调用上述 CLI：本进程首次创建只允许独占创建，之后只按校验更新；根目录由 `Start-RoundApp`/`Start-M3App` 显式传参，不再从时钟路径反推。
3. 检查器拒绝时输出 `INSPECT_M3_CLOCK_REJECTED`；`Invoke-NodeStage` 与 `Invoke-ToastStage` 识别后分别输出 `M3_E2E_CLOCK_HALTED=` / `TOAST_CLOCK_HALTED=` 并抛错，编排终止本轮后续写入，不再写下一个时钟。

**验收证据（隔离专项 84/84 PASS）：** 其他轮次时钟路径被检查器带标记拒绝且两侧内容不变；重解析点/硬链接时钟被拒绝且联接目标不变；共享守卫首次独占创建与合法更新成功；PowerShell 首次创建拒绝覆盖既有 `clock.txt`、更新拒绝硬链接写穿；`-TamperClockBeforeInspector` 故障注入下，Node 拒绝后编排退出码 1，其他轮次时钟内容逐字不变，后续联测阶段未执行；正式 M3 E2E 82/82 内的多次合法时钟更新全部通过。

### 14.4 本轮命令与退出码

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m3-isolation.ps1` | **84/84 PASS**（含内嵌正式 M3 E2E 82/82） | 0 |
| 内嵌 `scripts\verify\verify-m3-ui.ps1`（隔离专项运行，证据 `m3-e2e-summary.json`） | **82/82 PASS** | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-toast.ps1` | **32/32 PASS** | 0 |
| `node --check scripts\verify\m3-clock.mjs`、`node --check scripts\verify\inspect-m3-ui.mjs` | 无输出 | 0 |
| PowerShell Parser 检查 `M3VerifyCommon.ps1`、`verify-m3-ui.ps1`、`verify-m3-toast.ps1`、`test-m3-isolation.ps1` | 四个脚本解析错误 0，UTF-8 BOM 保留 | 0 |
| `git diff --check` | 无输出 | 0 |
| 修复前复现探针（基线脚本，隔离根/隔离键） | A1 遗留真实 Run/归属；A2 删除其他安装启动命令；A3 硬链接写穿与覆盖既有时钟 | 探针进程 0，结论以 JSON 记录 |
| 修复后定向探针（隔离根/隔离键） | 首次独占/合法更新/拒绝覆盖/拒绝硬链接写穿/归属保留均符合预期 | 0 |

证据目录：[M3-assets/r6-20261209](M3-assets/r6-20261209/)：`m3-isolation-summary.json`（84/84）、`m3-e2e-summary.json`（82/82）、`m3-toast-summary.json`（32/32）、`m3-ui-*.json` 阶段结果、`red-probe-summary.json`、`postfix-probe-summary.json`。E2E 使用 R5 构建的 Debug EXE（SHA-256 `9B7CB7DA303B2FC3CAEB849845F8F75BC5E0D4435CA9842FE9B93C2EFCDCFADF`），本轮未改 Rust/前端产品代码。

### 14.5 本轮实际加载的 Skill

宿主 Skill 目录未提供 Ponytail 与 Matt Pocock Skills，按 AGENTS.md 读取上游 GitHub 原文并遵循，未安装任何运行时依赖、未新增产品依赖：

- **Ponytail（full）**：`https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`（2026-12-09 读取；上游 `main` commit `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`，文件 blob `d64edd32265ba21cbf5270158f04e97d96925f27`）。
- **Matt Pocock Implement（主流程）**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`（2026-12-09 读取；上游 `main` commit `9169c92c5e536f285f006f878095963b4afc675e`，文件 blob `0bdad7612a70fdf6f6dbd7be50eac9f6969a2318`）。
- 按 Implement 指引另读 **Matt Pocock Diagnosing Bugs**（blob `d039541ddd1c46e6ddbd662fe99d49b686fc5e12`，用于修复前红探针/最小复现）与 **Code Review**（blob `6a5906e2d1592602aee7f72e4d36f9f52e5ad6d0`，用于提交前按 Standards/Spec 两轴自查）；同一上游 `main` commit。

### 14.6 本轮明确未验证与边界

1. **真实用户配置带夹具场景未在真实配置上运行。** 调度前真实 Debug/正式版配置为空；“已有配置”拒绝场景使用隔离测试键与 Toast 替身。真实配置已有值时的行为由预检 `fail-closed` + 保留原值覆盖，未在本机以真实用户配置直接演练；本轮结束已逐项确认真实配置与运行前一致、无测试残留。
2. **Release 未重建/未重跑。** 本轮只改 `scripts/verify/**` 测试脚本和新增 Node 时钟守卫，未改 Rust/前端产品代码；R5 及更早的 Release 结论仍只对应各自受测提交。
3. **产品行为与既有未验证项沿用。** 真实整机睡眠、托盘菜单真实点击、Toast 桌面视觉、TOCTOU（DEC-029 / Issue #2）、普通 SQLite 未加密（DEC-028）等第 8/10/11/12/13 节未验证项不在本轮范围，未因本轮修复改变结论。
4. **原 R5 数字只引用原受测版本。** 原 82/82、32/32、35/35 对应 `f8b451f` 及更早版本；本节 84/84、82/82、32/32 是本轮在 `10b62b0` + `1b679cc` 上的新运行结果。
5. **隔离专项运行会留下测试根下的子用例目录与日志（不提交仓库）。** 已提交证据只包含脱敏 JSON；真实配置、数据库、EXE 与截图未入库。

## 15. R7 时钟完整写入与拒绝终止补正（2026-12-09）

**任务基线：** `a20047db15083a6b468781d4a89e8f7149ea7884`（R6 文档提交，接手时本地与远端 `task/M3-daily-review-reminders` HEAD）。`git fetch origin` 后本地/远端一致，工作区干净，PR #24 保持 OPEN。R7 代码/测试提交 `646f2cda7b5b458d42e56171a377d657a0a31fb4`；证据与文档提交随后续文档提交；最终 HEAD 以 PR #24 为准。未改写历史、未强制推送。

**修复前复现：** 在基线上运行新增 `node --test scripts\verify\m3-clock.test.mjs`，结果 **1 PASS / 14 FAIL**（exit 1）。真实部分写入替身每次只调用底层 `writeSync` 写 5/4 字节，`createRoundClock` 与 `writeRoundClock` 都只写一次就返回成功；`writeSync` 返回 0 时仍返回成功；对 `writeSync`、`ftruncateSync`、`fsyncSync`、`closeSync` 注入 EIO 时抛出普通 `Error`，不是 `ClockRejectedError`。证据：[red-clock-tests-before-fix.txt](M3-assets/r7-20261209/red-clock-tests-before-fix.txt)。

### 15.1 R7-01 可靠完整写入

- 首次创建和后续更新统一使用 `writeAllSync(fd, buffer, target)`：循环调用 `fs.writeSync(fd, buffer, offset, remaining, offset)`；每次检查返回值是整数且满足 `1 <= written <= remaining`，然后更新 `offset`，直到全部字节写完。
- 返回 0、负数、非整数、超过剩余长度或底层抛错时立即抛出 `ClockRejectedError`，不会在未写完时返回成功，也不会无限循环。
- 完整写入后执行 `fs.fsyncSync()`；首次创建路径也补上了原先缺失的 `fsyncSync`。
- 只有写入、`fsync` 和关闭全部成功，函数才正常返回；关闭失败的异常处理见 15.2。

### 15.2 R7-02 统一 I/O 异常处理

- 复用现有 `ClockRejectedError`，新增 `ioRejected(operation, target, error)`，错误信息包含操作类型和系统错误码（例如 `clock openSync failed for <path>: EPERM`）。
- `openSync`、`fstatSync`、`ftruncateSync`、`writeSync`、`fsyncSync`、`closeSync` 的异常都转换为 `ClockRejectedError`；`lstatSync`、`realpathSync` 原有的 fail-closed 拒绝保持不变。
- `closeClockFd` 不吞掉关闭异常：没有主错误时抛出关闭拒绝；已有主错误时把关闭错误追加到主错误信息，保留原始异常类型和信息，不覆盖主错误。
- 任一写入步骤失败后立即结束本次写入并关闭描述符；不通过捕获后继续执行来伪造成功。文件已被截断或部分写入时保持本轮终止，不做不安全的删除或替换。

### 15.3 R7-03 检查器统一拒绝出口

- `inspect-m3-ui.mjs` 的 `clockRejected()` 改为接受任意异常，`assertClockFileTarget()` 与 `setClock()` 不再只对 `ClockRejectedError` 做类型判断；任何时钟相关异常都输出 `INSPECT_M3_CLOCK_REJECTED`、`INSPECT_M3_FAIL` 并以退出码 2 结束，不再抛出普通异常绕过拒绝标记。
- CLI 路径同样统一走 `m3-clock.mjs` 的 `CLOCK_REJECTED`/exit 2；模块调用路径由新增测试直接覆盖。
- 真实普通 I/O 拒绝验证：启动 Debug 实例后把本轮 `clock.txt` 设为只读，检查器在 `setClock('09:06')` 的 `openSync('r+')` 收到 `EPERM`，输出 `INSPECT_M3_CLOCK_REJECTED ... openSync ... EPERM` 和 `M3_E2E_CLOCK_HALTED`，编排退出码 1；时钟内容保持 `09:00`，未执行后续“每 5 分钟提醒”、短睡眠和重启阶段。

### 15.4 R7-04 UI / Toast 编排立即终止

- `verify-m3-ui.ps1` 的 `Invoke-NodeStage` 与 `verify-m3-toast.ps1` 的 `Invoke-ToastStage` 现在有两条终止条件：检测到 `INSPECT_M3_CLOCK_REJECTED` 时输出 `M3_E2E_CLOCK_HALTED=` / `TOAST_CLOCK_HALTED=` 并抛错；Node 检查器非零退出（即使没有拒绝标记）也抛错，不再返回退出码后继续下一个阶段。
- UI 编排的只读时钟用例和既有硬链接用例都以 exit 1 结束，后续阶段没有执行；Toast 新增 `-CaseRoot` 与 `-TamperClockBeforeConflict` 仅用于隔离专项，在安装 B 启动后把 `ClockB` 换成硬链接。检查器在写入 UI 前拒绝，输出 `TOAST_CLOCK_TAMPERED=hardlink stage=toast-conflict`、`INSPECT_M3_CLOCK_REJECTED`、`TOAST_CLOCK_HALTED`；安装 C 从未启动、`C\clock.txt` 不存在，硬链接 Canary 内容未变，测试结束未留下 Debug 资源，真实正式版/Debug 配置与运行前一致。

### 15.5 新增回归测试结果

| 测试 | 覆盖 | 实际结果 |
| --- | --- | --- |
| R7-T01 | 首次创建真实部分写入（替身调用原始 `writeSync`，每次只写 5 字节） | 1/1 PASS；发生多次真实写入，最终内容逐字节一致 |
| R7-T02 | 后续更新真实部分写入（每次 4 字节）+ 硬链接保护 | 2/2 PASS；最终内容正确、无残留、`nlink=1`；硬链接目标内容未被写穿 |
| R7-T03 | 首次/后续零字节写入 + CLI 零字节写入 | 3/3 PASS；均抛 `ClockRejectedError`，CLI exit 2 且不输出 `M3_CLOCK_OK=` |
| R7-T04 | `writeSync`/`ftruncateSync`/`fsyncSync`/`closeSync`/`openSync` EIO；创建/更新分别覆盖 | 9/9 PASS；均为 `ClockRejectedError`，错误包含操作名和 `EIO`，close 替身真实关闭描述符 |
| R7-T05 | 只读时钟导致普通 `openSync` EPERM 的 UI 编排拒绝 | 1/1 PASS（3 项行为检查 + 2 项真实配置检查）；检查器和 PowerShell 均拒绝，时钟未改写，后续阶段未执行 |
| R7-T06 | Toast 安装 B 阶段硬链接时钟拒绝与编排终止 | 1/1 PASS（5 项行为检查 + 2 项真实配置检查）；C 时钟不存在，后续阶段未执行 |

隔离专项汇总 **97/97 PASS**（原 84 项全部保留 + 新增 13 项），内嵌 Debug E2E **82/82 PASS**；Node 时钟测试 **15/15 PASS**。

### 15.6 本轮命令与退出码

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| `node --test scripts\verify\m3-clock.test.mjs` | **15/15 PASS** | 0 |
| 修复前同一命令（R6 基线） | **1 PASS / 14 FAIL** | 1 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m3-isolation.ps1` | **97/97 PASS**（含内嵌 E2E **82/82**） | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-toast.ps1` | **32/32 PASS** | 0 |
| UI 只读时钟故障注入（隔离专项内） | 预期 exit 1；`M3_E2E_CLOCK_HALTED` | 1（预期拒绝） |
| Toast 硬链接故障注入（隔离专项内） | 预期 exit 1；`TOAST_CLOCK_HALTED` | 1（预期拒绝） |
| `node --check scripts\verify\m3-clock.mjs`、`node --check scripts\verify\inspect-m3-ui.mjs` | 无输出 | 0/0 |
| PowerShell Parser 检查 `M3VerifyCommon.ps1`、`verify-m3-ui.ps1`、`verify-m3-toast.ps1`、`test-m3-isolation.ps1` | 四个脚本解析错误 0，UTF-8 BOM 保留；四个脚本同时已在 Windows PowerShell 5.1 下实际执行 | 0 |
| `git diff --check` | 退出码 0；仅有 Git 行尾归一化 warning，无空白错误 | 0 |

E2E 仍使用 R5 构建的 Debug EXE（SHA-256 `9B7CB7DA303B2FC3CAEB849845F8F75BC5E0D4435CA9842FE9B93C2EFCDCFADF`）；本轮未改 Rust/前端产品代码，未重建 Release。

### 15.7 R7 证据目录

[M3-assets/r7-20261209](M3-assets/r7-20261209/) 保存本轮独立证据：

- `m3-isolation-summary.json`（97/97）、`m3-e2e-summary.json`（82/82）、`m3-toast-summary.json`（32/32）
- `m3-clock-tests.txt`（隔离专项内 15/15）、`m3-clock-tests-final.txt`（提交前复跑 15/15）
- `red-clock-tests-before-fix.txt`（修复前 1/15）
- `m3-ui-*.json`（E2E 阶段结果）
- `test-m3-isolation-r7.txt`（97/97 完整输出，含 exit code 0）
- `m3-toast-run-r7.txt`（32/32 完整输出，含 exit code 0）
- `toast-halt-hardlink-targeted.txt` 与 `targeted-halt-markers.txt`（Toast 原始输出及两条故障注入的关键标记）
- `node-check-*.txt`、`powershell-parser-r7.txt`、`git-diff-check.txt`

以上文本证据中的仓库、测试根和用户目录已脱敏为 `<repo>`、`<test-root>`、`%USERPROFILE%`；真实数据库、EXE、截图和用户配置未入库。

### 15.8 本轮明确未验证与边界

1. **E2E 不是 R7 新构建的产品代码验证。** 本轮只改测试/验证脚本，E2E 使用 R5 Debug EXE `9B7CB7DA…`；未重建 Release，也未重跑 Release 的 M3 提醒/托盘/Toast。
2. **故障注入是软件级注入。** 部分写入、零字节和 EIO 通过测试替身注入；UI 的普通 I/O 拒绝使用只读文件触发 `EPERM`；Toast 的时钟拒绝使用硬链接校验拒绝。未制造真实磁盘 EIO、掉电或硬件故障。
3. **Toast 的故障注入点是安装 B 的冲突阶段。** 这证明 Toast 编排收到拒绝后停止、不再启动安装 C；它不替代 Toast 桌面通知视觉、真实通知中心弹出或真实整机睡眠验证。
4. **真实用户配置未被覆盖。** 隔离专项逐项核对真实 Debug/正式版 Run、归属、快捷方式；测试结束无残留。未对真实用户数据库注入故障。
5. **独立审计、用户验收和合并未进行。** 本报告只记录 R7 开发自测与交付状态，不代表独立审计通过或合并授权。

### 15.9 本轮实际加载的 Skill

宿主 Skill 目录未提供 Ponytail 与 Matt Pocock Skills，按 AGENTS.md 读取上游 GitHub 原文并遵循，未安装任何运行时依赖、未新增产品依赖（读取日期 2026-12-09）：

- **Ponytail（full）**：`https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`；上游 `main` commit `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`，文件 blob `d64edd32265ba21cbf5270158f04e97d96925f27`。
- **Matt Pocock Implement（主流程）**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`；上游 `main` commit `1fffdf0c54d934d4cde43044cdf7477ec5284dfd`，文件 blob `0bdad7612a70fdf6f6dbd7be50eac9f6969a2318`。
- **Matt Pocock Diagnosing Bugs**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/diagnosing-bugs/SKILL.md`；同一上游 commit，文件 blob `d039541ddd1c46e6ddbd662fe99d49b686fc5e12`。
- **Matt Pocock TDD**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/tdd/SKILL.md`；同一上游 commit，文件 blob `01eadaa34e7c9a63a67d6dc3cce1cc81b0e49985`。
- **Matt Pocock Code Review**：`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/code-review/SKILL.md`；同一上游 commit，文件 blob `6a5906e2d1592602aee7f72e4d36f9f52e5ad6d0`。

## 16. R8 独立复核问题定向补正（2026-12-09）

**任务基线：** `e11107dfad55b6043878308d610154ab0e36674f`（R7 文档提交；本地与远端 `task/M3-daily-review-reminders` 一致，工作区 clean）。PR #24 保持 OPEN、MERGEABLE。R8 代码/测试提交 `75dd9e37f1057074d8b0ead6e222316ed7ac5110`、复核自检 `993c68f09a4673cc54a42918b20c73dfac97ce7b`；证据与文档随后续文档提交。未改写历史、未强制推送，未启动 M4。

**修复前复现：**

1. **R8-01：** 父进程以 GBK 捕获子进程输出时，完整隔离专项为 **93/97**（exit 1）。4 项失败均为跨进程中文断言：无已有配置、已有自启、已有 Toast 三个 fail-closed 场景，以及 Toast 安装 A 阶段。拒绝行为、退出码和原值保留均正常，失败原因是子进程中文 `PASS` 行被错误解码。独立审计的 92/97 还包含 R8-02 的设置清理失败。
2. **R8-02：** 正常竞态下设置清理为 4/4，说明是时序问题。20× CPU 节流下，设置页 DOM 出现约 1.3～6.3 秒时仍读到 `value=""`、`checked=false`、Toast 默认“关闭”；随后才变为 09:00、已开启。证明检查器读取的是 `settings === null` 的初始化默认值。
3. **R8-03：** 原时钟测试只有 15 项，缺后续更新 `fstatSync` EIO 用例；独立复核已手工确认实现会抛 `ClockRejectedError` 且不改内容，但缺少锁定该行为的回归。

### 16.1 R8-01 跨进程 ASCII 标记

- 隔离测试配置预检在 `verify-m3-ui.ps1` 中记录原因码，同时保留原有 `Assert-DebugChannelClean` 检查项与拒绝时机。
- 预检拒绝输出 `M3_E2E_FAIL_CLOSED_CODE`、`M3_TEST_FAIL_CLOSED=PASS reason=...`、`M3_TEST_CONFIG_ISOLATION=PASS reason=...`；只有明确原因码存在时才输出，未知预检异常不输出无对应检查的 PASS。
- 阶段成功输出 `M3_TEST_STAGE=PASS stage=first|short-resume|restart`；UI/Toast 时钟拒绝输出 `M3_TEST_CLOCK_HALTED=PASS`；Toast 阶段输出 `TOAST_STAGE=PASS stage=install-a|install-b|install-c`。
- `test-m3-isolation.ps1` 不再匹配中文检查名；Junction、Python 探针/种子改用既有 ASCII 错误码，时钟/Toast 的“后续阶段未执行”改用阶段标记缺失；正常联测同时要求 `first`/`short-resume`/`restart` 阶段标记存在。
- `M3VerifyCommon.ps1` 的实例身份不匹配改用异常 `Data['M3IdentityMismatch']`。
- 中文 `Add-Check` 和拒绝原因保留；标记只在真实执行检查后输出，原有退出码与拒绝语义不变。

**修复后：** 同一 GBK 捕获环境完整隔离 **97/97**（exit 0）；标记夹具分别输出三个配置原因码。正常环境完整隔离 **97/97**。证据：[r8-01-before-936.txt](M3-assets/r8-20261209/r8-01-before-936.txt)、[r8-01-after-936.txt](M3-assets/r8-20261209/r8-01-after-936.txt)、[r8-01-markers.json](M3-assets/r8-20261209/r8-01-markers.json)。

### 16.2 R8-02 设置页加载完成条件

- `stageSettingsCleanup()` 先等待：`autostart` 存在且未禁用、设置组不再显示“读取中…”，超时 10s。
- 超时由 `waitFor` 记录 FAIL 并 `writeResult()` 非零退出，不默认成功；未增加固定 `sleep`；清理前 Toast 与开机启动检查保留。
- 检查项记录 `settings-loaded=true` 与 `checked=...`，证明读取的是 UI 加载后的真实状态。

**修复后：** 真实 `settings-cleanup` 在 10× CPU 节流下 **4/4**；完整 E2E 设置清理 **4/4**。证据：[r8-02-before-race.json](M3-assets/r8-20261209/r8-02-before-race.json)、[r8-02-after-focus.txt](M3-assets/r8-20261209/r8-02-after-focus.txt)、[m3-ui-settings-cleanup.json](M3-assets/r8-20261209/m3-ui-settings-cleanup.json)。

### 16.3 R8-03 fstatSync EIO 回归

新增 `R7-T04 后续更新 fstatSync EIO 拒绝且不截断不写入`，验证 `ClockRejectedError`、错误含 `fstatSync` 与 `EIO`、未执行 `ftruncateSync`/`writeSync`、原内容不变、描述符关闭（`EBADF`）、所有 fs 替身恢复。

**结果：** 时钟测试 **16/16 PASS**（exit 0）。临时移除 `fstatSync` 统一拒绝后该用例按预期变红，随后恢复模块 SHA-256 `EECAB245…`。证据：[r8-03-clock-tests-after.txt](M3-assets/r8-20261209/r8-03-clock-tests-after.txt)、[r8-03-mutation-red.txt](M3-assets/r8-20261209/r8-03-mutation-red.txt)。

### 16.4 本轮命令与退出码

| 命令 | 结果 | 退出码 |
|---|---|---:|
| `node --test scripts\verify\m3-clock.test.mjs` | **16/16 PASS** | 0 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m3-isolation.ps1`（正常环境，最终重跑） | **97/97 PASS**（含 E2E **82/82**、设置清理 **4/4**） | 0 |
| 同一隔离专项，GBK 捕获（修复前） | **93/97** | 1 |
| 同一隔离专项，GBK 捕获（修复后） | **97/97** | 0 |
| `verify-m3-ui.ps1` 未知预检异常（复用非空用例根） | exit 1；只输出中文 fail-closed 原因，无 `M3_TEST_*` PASS 标记 | 1 |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-toast.ps1` | **32/32 PASS** | 0 |
| PowerShell Parser（4 个 M3 脚本） | 0 错误；UTF-8 BOM 保留 | 0 |
| `node --check`（3 个 M3 Node 脚本） | 0 失败 | 0 |
| `git diff --check` | 0 空白错误 | 0 |

正常环境第一次重跑曾在既有 `short-resume` 阶段出现一次 15s 超时（96/97，仅级联 1 项失败）；环境清理后重跑为 97/97。该路径本轮未修改，仍作为残余时序风险记录。

### 16.5 本轮证据与边界

- 证据目录：[M3-assets/r8-20261209](M3-assets/r8-20261209/)，含完整报告 [R8-REPORT.md](M3-assets/r8-20261209/R8-REPORT.md)。
- 产品代码、Svelte、数据库 Schema、M3 业务逻辑、R7 时钟安全实现均未修改。
- 故障注入为软件级：测试替身 EIO、CPU 节流、控制台代码页捕获；未制造真实磁盘 EIO、掉电或硬件故障。
- E2E 仍使用 R5 Debug EXE `9B7CB7DA…`；未重建 Release，未重跑 Release 的提醒/托盘/Toast。
- R8 开发自测完成时，独立复核、用户验收与合并尚未开始；后续 R8 独立复核及用户验收结果分别见第 17.1、17.2 节，PR #24 合并结果见第 17.4 节。
- 本轮实际加载的 Skill、URL、上游 commit 与文件 blob 见 [R8-REPORT.md 第 8 节](M3-assets/r8-20261209/R8-REPORT.md#8-本轮实际加载的-skill)。

## 9. 交接与下一步

- 当前状态：**R8 独立复核通过；用户于 2026-12-10 明确确认 M3 用户验收全部通过；PR #24 已合并至 main。**
- 合并记录：PR #24 于 2026-12-10 按用户明确授权，以 Merge Commit 合入 main；合并提交为 a07be52b73c44f37e6ab8904d71df129cd3bff40。main 已包含 M3 代码与 migration 0012。
- 下一步：M3 已收口。M4 仍须用户另行明确启动，本报告不自动启动 M4。
- 遗留边界：真实托盘菜单点击、真实整机睡眠、Toast 桌面视觉、Release M3 提醒/托盘/Toast、M1/M2 检查器在 schema 12 上的重跑仍未验证；一次既有 short-resume 时序超时后重跑通过。不得把这些事项写成已验证。

## 17. R8 独立复核与 M3 用户验收记录（2026-12-10）

### 17.1 R8 独立复核结论

**结论：通过。** 独立复核基线为代码/测试提交 8d1247b1c7a7679d0ff2838dca279e7cc8adc4f7。复核覆盖 R8-01 跨进程 ASCII 标记、R8-02 设置页异步加载完成条件、R8-03 后续更新 fstatSync EIO 回归，以及 R7 时钟拒绝、A1～A3 隔离保护的既有边界。

独立 Windows 复测结果：

| 项目 | 结果 |
|---|---:|
| R8-01 隔离专项 | 97/97 PASS |
| R8-02 设置清理 | 4/4 PASS |
| R8-03 时钟单元测试 | 16/16 PASS |
| 内嵌 Debug E2E | 82/82 PASS |
| Toast 专项 | 32/32 PASS |
| PowerShell Parser | 4 个脚本，0 错误 |
| Node 语法检查 | 2/2 PASS |
| git diff --check | 0 空白错误 |

本节复核结果不等同于 Release 验收；Debug EXE SHA-256 为 9B7CB7DA303B2FC3CAEB849845F8F75BC5E0D4435CA9842FE9B93C2EFCDCFADF。

### 17.2 用户验收结论

**用户验收：通过。**

- **验收日期：** 2026-12-10。
- **验收版本：** R8 代码/测试基线 8d1247b1c7a7679d0ff2838dca279e7cc8adc4f7；本次随后只追加验收记录与状态文档提交，没有修改产品代码。
- **验收环境：** 独立 Debug 目录 D:/WorkManager-test-data/m3-user-acceptance-20261210，独立数据库与可控时钟；使用虚构项目和工作事项，未触碰正式用户数据库。
- **用户结论：** 用户明确回复“验收通过”，随后明确确认“全部验收通过”。M3 用户验收总体结果记录为通过。
- **对话中逐步确认的操作：** 工作总览显示上一个工作日 2026-12-04、复盘入口与两条计划事项（A5）；逐项复盘中验证已完成结果分支与有推进结果分支（A6）。
- **验收证据口径：** 本次没有逐项录制全部操作的视频或截图；手工验收结论依据用户明确确认及本对话中记录的实际操作步骤，不将其伪装为自动化 UI 断言或独立截图证据。

### 17.3 合并门禁与未验证边界

- R8 独立复核：通过。
- M3 用户验收：通过。
- PR #24：已合并，合并提交 a07be52b73c44f37e6ab8904d71df129cd3bff40。
- M4：未启动，须用户另行明确启动。
- 真实托盘菜单点击、真实整机睡眠、Toast 桌面实际视觉、Release M3 提醒/托盘/Toast、M1/M2 检查器在 schema 12 上重跑仍为未验证事项；不因本次用户验收总体通过而改写为已验证。

### 17.4 PR #24 合并记录

- **授权：** 用户于 2026-12-10 明确授权合并 PR #24。
- **执行结果：** GitHub 返回合并成功；PR 状态为 CLOSED，merged=true。
- **合并方式：** Merge Commit。
- **合并提交：** a07be52b73c44f37e6ab8904d71df129cd3bff40。
- **main 核验：** 合并时 main HEAD 指向该合并提交；PR 文件清单包含 `crates/workmanager-core/migrations/0012_daily_review_and_calendar.sql`，合并后已核验该 migration 与 `LATEST_SCHEMA_VERSION = 12` 均在 main。随后追加的状态文档收口提交继续更新 main。
