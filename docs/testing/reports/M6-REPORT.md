# M6 测试报告：发布与最终验收

**阶段：** M6（M6-01～M6-06）
**固定基线：** main `6d67d56d598475885770947be7715a92568cfdeb`（M5 PR #27 合并提交）
**任务分支：** `task/M6-01-portable-release`（承载整个 M6）
**PR：** [#28](https://github.com/shuaikun853-dev/work-kanban/pull/28)（OPEN；未合并、未创建正式 Release）
**初始开发自测：** 2026-12-14
**最终复核：** 2026-12-15（业务时区 Asia/Shanghai）
**执行者：** DeepSeek Harness 开发代理（开发自测；不代表独立审计，也不代表用户验收）
**最终复核代码基线：** `9cbcf7bca0c6b6583c9499035ab34854c527790e`
**产品代码事实：** PR 未修改 `src/`、`src-tauri/`、`crates/`；相对 main 的产品代码 diff 为空。最终候选 EXE 由该产品代码构建。

**状态：待测试（仍有必要实机项未验证）；不能登记为「待独立审计」，不能宣布独立审计或用户验收通过。**

---

## 0. 最终结论

- **M6-01 便携包与目录移动：通过。** 最终 Release 构建、便携目录、ZIP、首次启动、整目录 A→B 移动和 Release 便携验证均通过。最终 ZIP 为 `7AD4BD63…`，EXE 为 `9BF5306A…`。
- **M6-02 真实断网：真实断网验证已完成，但仍不是完整 A10 列表。** 真实关闭 Wi-Fi 后完成 Release 启动、核心子集读写、手动备份/恢复、退出重启和后台提醒；A10 列表中的编辑/多项目批量、切换、跳过、每日复盘完整流程、周报/月报、附件关联和清理预览未在断网下重跑。
- **M6-03 数据安全：A35 已补齐，A36 仍为部分。** Release 故障路径、A35 Debug 真实启动注入、备份恢复均通过；A17/A18/A20/A21/A25～A34 等部分详细项引用 2026-12-14 同一产品代码证据，本轮未全部在最终重建二进制上重跑。
- **M6-04 Windows 集成：A37～A41、A43～A49 已有真实 Release 证据；A42 真实整机睡眠未验证。** 托盘菜单、后台提醒、Toast、开机启动、目录移动后启动项修复和原生文件对话框均已实机验证。
- **M6-05：** DPI 100%/125%/150% 已实测并恢复 100%；860×640 最小窗口在 100% DPI 已由 T1-04 Release 验证；原生文件对话框已实测。**用户本人验收尚未进行。**
- **M6-06：** 发布说明、使用说明、第三方许可证说明和用户验收操作清单已准备；但发布状态仍为「待测试」。
- **本轮没有发现并修改产品代码缺陷；** 产品代码改动为零，改动为验证脚本 schema 15 适配和文档/证据。测试工具本身的问题及失败记录已保留。
- **最终发布门槛的真实阻塞：** M0-06-SUP-01 仍没有独立审计记录（PR #13 已合并，但正文明确写「独立审计尚未进行」，无 review/comment），不能记为通过。

**能否使用：** 便携版 Release 在已验证的 Windows 10 路径（启动、持久化、退出、目录移动、故障路径、断网核心子集、托盘/提醒/Toast/开机启动、原生附件、DPI）可以使用；但 M6 整体验收未全部完成，不能对外宣称完成验收。

**能否进入最终独立审计：** 当前**不具备直接交给独立审计宣布通过的条件**。需先决定是否补齐/豁免下列未验证项；即使补齐，M0-06-SUP-01 独立审计证据缺失仍是发布门槛。

---

## 1. 环境与证据约定

| 项目 | 值 |
|---|---|
| 操作系统 | Windows 10 19045（64 位） |
| PowerShell | 5.1.19041.6456 |
| Node.js / npm | 22.20.0 / 10.9.3 |
| Rust / Cargo | 1.100.0 |
| WebView2 Runtime | 158.0.4370.61（常青版） |
| 屏幕 / 基线缩放 | 1920×1080 / 100%（96 DPI） |
| 管理员权限 | 否（`IsAdmin=False`） |
| 产品版本 | 0.1.0 |
| 数据库 schema | 15（migration 0001～0015） |
| 最终构建 HEAD | `9cbcf7bca0c6b6583c9499035ab34854c527790e` |
| PR | https://github.com/shuaikun853-dev/work-kanban/pull/28 |

**隔离数据：** 本轮全部测试使用 `D:\WorkManager-test-data\M6-audit-20261215-01` 及 `M6-t1-04-release-20261215-01` 下的虚构数据，未访问正式目录 `D:\WorkManager`，未读取真实工作数据库或附件。测试会话使用 D 盘临时目录，未写入 C 盘项目文件。

**证据提交约定：**
- 2026-12-15 的最终证据和脱敏截图在 `docs/testing/reports/M6-assets/final-20261215/`，机器可读汇总为 `evidence.json`。
- 原始日志、数据库、构建产物和未裁剪截图留在 D 盘审计目录，**不提交仓库**。
- 本轮新增的一次性审计辅助脚本位于 `D:\WorkManager-test-data\M6-audit-20261215-01\scripts\`（包含本机隔离路径与过程性诊断代码），**未提交仓库**；仓库内只提交既有验证入口的 schema 15 适配、文档和脱敏证据。
- 2026-12-14 的 `M6-assets/m6-01`～`m6-04/evidence.json` 是上一轮初始自测历史快照；本报告和 `final-20261215/` 是最终状态依据。
- 2026-12-14 版本的详细历史证据可在 Git 提交 `9cbcf7bca0c6b6583c9499035ab34854c527790e` 的 `M6-REPORT.md` 以及 D 盘对应测试目录查核。

---

## 2. 最终产物

### 2.1 构建与交付物

| 项目 | 值 |
|---|---|
| Release 构建命令 | `npm run tauri -- build --no-bundle` |
| Release 构建退出码 | 0 |
| Release EXE | `target/release/workmanager.exe`，13,912,576 字节，版本 0.1.0 |
| Release EXE SHA-256 | `9BF5306ABA8B6C3220DA096FD21F1BE9DA9AB09BBE72F10ECE9E69F33D849337` |
| 便携目录 | `target/release/portable/WorkManager-portable-0.1.0/` |
| 便携目录内容 | `WorkManager.exe`、`使用说明.txt`、`第三方许可证说明.txt`（无 `data/`） |
| ZIP | `target/release/WorkManager-portable-0.1.0.zip`，4,928,195 字节 |
| ZIP SHA-256 | `7AD4BD63E60F2FB5FAFFA2431D0E996D99C3B80BB73F22A613BA6D6D90F85120` |
| Debug EXE（仅 A35） | `target/debug/workmanager.exe`，20,512,768 字节，SHA-256 `A4B086E5750D4AC4E2F758DECE45A38525D58C66A78F4DF1C091BA17150631F1` |
| Debug 构建命令 | `npm run tauri -- build --debug --no-bundle`（退出码 0） |
| 最终 ZIP 解压位置 | `D:\WorkManager-test-data\M6-audit-20261215-01\fresh-zip-20261215\WorkManager-portable-0.1.0\` |

**重建哈希说明：** 2026-12-14 的初始构建曾记录 EXE `14ACDFE3…` 和 ZIP `F2FFB54C…`。2026-12-15 在相同产品代码上重建，哈希变为上表最终值。最终 Release 实机测试和故障验证都使用 `9BF5306A…` / `7AD4…`。不把旧哈希测试写成本轮重新执行。

**产品代码基线：** PR 相对于 main 没有 `src`、`src-tauri`、`crates` 改动；最终 PR 的脚本和文档改动不改变产品行为。产品代码 SHA 基线为 `6d67d56d598475885770947be7715a92568cfdeb`。

### 2.2 用户验收文件

- [发布说明](../../release/RELEASE-NOTES-0.1.0.md)
- [使用说明](../../release/使用说明.txt)
- [第三方许可证说明](../../release/THIRD-PARTY-NOTICES.txt)
- [用户验收操作清单](../../release/用户验收操作清单.md)

用户验收操作清单只能由用户本人操作后填写；开发代理没有代勾选。

---

## 3. M6-01 绿色便携包与目录移动

| 编号 | 结果 | 证据与边界 |
|---|---|---|
| A1 构建 | 通过 | 最终 Release 构建退出码 0；版本、大小、SHA-256 见第 2 节 |
| A2 包完整性 | 通过 | 最终 ZIP 解压后只有 3 个文件；ZIP 内 EXE 与构建产物哈希一致；无 `data/`、数据库、日志、测试数据 |
| A3 首次启动 | 通过 | 最终 Release 便携验证：`data/` 及子目录、`work.db` 282,624 字节、user_version=15、15 条 migration、`integrity_check=ok`、外键 0 违规；真实退出码 0 |
| A4 整目录移动 | 通过 | 2026-12-15 最终 Release：A 创建项目、工作事项、子任务、今日计划、当前工作、进度、附件和手动备份；A 退出码 0 后整目录移到 B；B 验证数据、附件、备份、WebView2 profile；B 退出码 0；B 重启再次验证退出码 0。A 路径消失、父目录为空；附件磁盘文件哈希不变；未回退 C 盘 |
| A5 路径边界 | 通过 | 应用自报 dataRoot/dataBase/webview2DataDir 均在 B；`%LOCALAPPDATA%`/`%APPDATA%` 便携回退目录不存在；C 盘既有 `EBWebView` 只作为 WARN（见 A6） |
| A6 现有 Release 便携验证 | 通过（含 1 个 WARN） | `verify-release-portable.ps1` 在最终 EXE 上退出码 0：TOTAL=107、PASS=91、FAIL=0、WARN=1、INFO=15、OVERALL=PASS。**15 个 INFO 是环境/前置/证据记录，不是 SKIP。** WARN：`c_drive.LOCALAPPDATA_EBWebView` 在验证前已存在，本次未变化，来源未确认 |
| A7 质量门禁 | 通过（含复用旧基线） | 2026-12-14 同产品代码：`cargo fmt --all -- --check`=0、`npm run check`=0、`npm run build`=0、`cargo check --workspace --all-targets`=0、`cargo test --workspace --no-fail-fast`=0（38 套件，362 passed / 0 failed / 2 ignored）；本轮重新执行了 Release/Debug 构建和 `git diff --check`=0 |

A6 的 15 个 INFO 明细（环境、前置条件或证据记录，**不是 SKIP**）：`precondition.release_exe`、`precondition.python`、`precondition.output_dir`、`precondition.source_exe_data_directory`、`c_drive.baseline`、`case1.running_sidecars`、`case1.data_directory_snapshot`、`case1.journal_after_close`、`case1.probe_connection_pragmas`、`case1.probe_side_effects`、`persistence.before_restart.probe_connection_pragmas`、`persistence.after_restart.probe_connection_pragmas`、`env.decoy_root_empty_before`、`env.probe_connection_pragmas`、`cleanup.evidence_retained`。

**警告保留：** 便携验证的 C 盘既有 `EBWebView` 目录来源未确认，不改成 PASS。它不等于 WorkManager 主动回退 C 盘；但不做逐进程归因就无法证明无任何系统级写入，见 A13。

---

## 4. M6-02 真实断网与 D 盘写入检查

### 4.1 真实断网复核（2026-12-15 Release）

- **方法：** 在 Windows 设置的 WLAN 页面用真实 UIA 控件关闭 Wi-Fi，确认 ToggleState 从 On 变 Off、对 `223.5.5.5` 的 ping 失败；断网期间未 Mock 网络、未拦截 HTTP、未修改 hosts/代理、未使用测试接缝替代断网。测试结束后重新开启 Wi-Fi 并确认 ping 成功。
- **受测 Release：** 最终 ZIP 解压副本，SHA-256 `9BF5306A…`。
- **实例状态：** 已预热的 Release 实例窗口先隐藏。断网后通过真实 IPC 执行核心流程；隐藏窗口在 08:20:01 的定时提醒后重新显示并出现内嵌提醒横幅；主进程退出码 0；在持续断网的状态下再次启动并验证数据持久化，重启进程退出码 0；最后恢复网络。
- **通过结果：** 断网启动/退出/重启；创建项目、工作事项、子任务、今日计划、当前工作、工作记录；读取复盘快照；历史查询；日报；手动备份与恢复、恢复后写入；后台提醒；重启后数据可读。退出码均为 0。
- **未在断网下重跑的 A10 子项：** 创建后编辑、多项目批量创建、当前工作切换、暂时跳过、每日复盘开始/逐项确认/完成、周报/月报、附件关联、清理预览。这些流程在历史 Debug 套件中有证据，但不能写成 Release 断网通过。

**首次失败记录：** 第一次离线测试因验证脚本把进行中事项错误地要求出现在待安排列表而失败；回滚和恢复本身没有失败。失败汇总保留在 `offline-test-summary-first-attempt-failed.json`；修正测试断言后通过。另有一次测试夹具选错 pre-restore 备份（按文件名校验未过滤 `isPreRestore`），也是测试脚本问题，不是产品失败。

### 4.2 A09～A15 结果

| 编号 | 结果 | 证据与边界 |
|---|---|---|
| A09 断网启停 | 通过（Release） | 真实断网启动、退出码 0、重启退出码 0、重新开启 Wi-Fi 后网络恢复 |
| A10 断网核心流程 | **部分通过** | 真实断网完成上述子集和备份恢复；A10 全清单未在断网下全部重跑（见 4.1） |
| A11 不依赖远程 | 通过 | 2026-12-14 静态检查：无 HTTP 客户端正常依赖；CSP 仅本地 IPC；应用无联网下载。新断网运行没有出现远程依赖失败 |
| A12 不上传个人数据 | 通过 | 运行期请求为本地 IPC/本地 favicon，零外部请求；无遥测/账号代码；工作数据本地保存 |
| A13 逐进程文件写入 | **未完全验证** | 目录快照和 WebView2 `--user-data-dir` 均在 D；但无 ProcMon/ETW 逐进程证据。当前非管理员、ProcMon 不在 PATH、无法开启系统级跟踪；C 盘既有 EBWebView 来源未确认。不能根据代码阅读或目录快照声称完成全部写入检查 |
| A14 工作数据在 D 盘 | 通过 | 最终 Release 和 A→B 移动后 dataRoot、数据库、备份、WebView2 profile 均在 D 的便携目录 |
| A15 C 盘回退阻止 | 通过 | 最终 Release 故障路径：`data` 被同名文件阻塞、数据库路径为目录、ACL 拒绝写入等均出现「WorkManager 启动失败」并退出码 1；未创建空库、未覆盖原文件、未回退 C 盘；ACL 在 finally 恢复 |

---

## 5. M6-03 数据完整性、异常退出与 A35

### 5.1 最终 Release 已复核的项

| 编号 | 结果 | 证据 |
|---|---|---|
| A16 完整性 | 通过 | 最终 Release 便携验证、T1-04 Release、离线测试均为 schema 15、`integrity_check=ok`、外键 0 违规；15 条 migration 齐全 |
| A19 损坏库保护 | 通过（最终 Release） | `verify-release-faults.ps1`：损坏数据库、零字节数据库均显示「WorkManager 启动失败」、退出码 1；原库字节/SHA-256 不变；未生成新库/SQLite sidecar |
| A35 Tauri 启动进程内 A03 注入 | 通过（Debug） | 独立 Debug 进程使用 `WORKMANAGER_TEST_RESTORE_ROLLBACK_STATE_FAULT=1`：真实恢复候选 schema 13 冲突备份失败返回 `backup-restore-failed`；业务写入和查询因数据库连接关闭而失败；状态文件存在、`rolledBack=false`、只读；pre-restore 文件保留；DB 仍完整且两项数据仍在。清除外部只读故障后无 fault 重启，stdout 出现 `restore_recovered_from_pre_restore=true`，状态文件移除、数据保留、可继续创建项目。setup/fault/recover 三个进程退出码均 0。**Release 不包含该测试后门** |

A35 的证据根：`D:\WorkManager-test-data\M6-audit-20261215-01\a35\evidence`。详见 `a35-state-after-fault.json`、`a35-state-after-recovery.json`、`a35-fault-result.json`、`a35-recover-result.json`。

### 5.2 A22～A34 附件、清理与备份

- 最终 Release 真实 Windows 文件选择器测试：选择 `audit-first.txt` → 取消一次无新增 → 重新选择 `audit-second.txt`，同一条附件记录 ID `576223c8-8cd7-489d-a3a9-0fbe1e194d83` 更新；用系统默认程序打开（记事本窗口标题 `audit-second.txt - 记事本`）；两个虚构磁盘文件都存在且哈希未变。
- 最终 Release 断网测试：手动备份、恢复备份、恢复前副本、恢复后继续写入均成功；恢复后只截断到了备份时的数据状态（测试数据在备份后新增的一条被回滚），没有出现数据丢失或不可读。
- 其余清理/预览/到期/保留期/五份轮转/恢复披露/恢复后清理等详细项引用 2026-12-14 M5 套件 142/142（Debug、schema 15）；本轮未在最终 Release 上全部重跑。A31 的恢复前 UI 披露、A33 的恢复后清理、A25～A28 的清理和失败回滚由该历史套件提供证据。

### 5.3 A36 历史验证入口覆盖

| 入口/套件 | 本轮状态 |
|---|---|
| `verify-t1-04-ui.ps1` | 已修复 schema 15 适配并在最终 Release 实跑通过 |
| `inspect-m1-01-ui.mjs` | 本轮未运行该 Debug 专用入口；用 Release 新建的 M1-01 流程覆盖同类路径（34+25 检查） |
| `verify-m3-toast.ps1` | 本轮未运行；Toast 授权/快捷方式/归属在 Windows Release 集成中另行实测 |
| M2 338 PASS / 1 SKIP、M3 82/82、M4 83/83、M5 142/142 | 引用 2026-12-14 同一产品代码的 Debug 套件结果，本轮未全部重跑 |
| `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs`、M2/M3/M4 检查器 | 已有 schema 15 适配；部分显示文字仍保留旧 schema 数字，不改变断言。工具复查时应以实际 schema 条件为准并核对显示文字 |

**结论：A36 仍为部分通过。** 不能宣称 M1～M4 的全部历史入口都已在最终重建二进制上重跑。

### 5.4 历史套件结果（2026-12-14，同一产品代码）

- M5 Debug WebView2 E2E：142/142 PASS
- M2 Debug UI：338 PASS / 1 SKIP（数据库探针 schema 15）
- M3 Debug：82/82 PASS（提醒、隐藏/重开、18:30 截止、Toast 授权、开机启动隔离和路径修复）
- M4 Debug：83/83 PASS（含 1/5/5/1 四口径）
- 迁移失败回滚：PASS（旧构建上的 Release schema 3 fixture）
- 异常结束/WAL 恢复：旧构建上通过（本轮未重跑；最终 Release 的干净关闭 WAL 状态在便携验证中覆盖）
- `cargo test --workspace`：362 passed / 0 failed / 2 ignored（38 套件）

上述都是 2026-12-14 的历史证据，不是本轮在最终重建二进制上的重新执行。产品代码与 main 一致，这是可复用性的前提。

---

## 6. M6-04 Windows 系统集成

| 编号 | 结果 | 证据与边界 |
|---|---|---|
| A37 关闭隐藏 | 通过（Release） | 真实鼠标点击标题栏关闭按钮：窗口 `visible=false`，进程继续存活；退出码 0 |
| A38 托盘重新打开 | 通过（Release） | 真实点击托盘菜单/托盘图标：主窗口重新显示 |
| A39 托盘退出 | 通过（Release） | 真实点击「退出」：进程结束，退出码 0，后台提醒随之停止 |
| A40 隐藏期间提醒 | 通过（Release） | Toast 开启时窗口保持隐藏、Windows Toast 显示；Toast 关闭且窗口隐藏时，定时提醒重新显示主窗口并出现内嵌横幅（最终离线测试） |
| A41 提醒时序 | 通过（Release 5 分钟节拍 + Debug 注入时钟） | 2026-12-15 Release 观察 07:50:29、07:55:29 及 08:20:01 等定时提醒；18:30 截止、完成后停止、跨重启续接等由 2026-12-14 M3 82/82 的注入时钟覆盖 |
| A42 真实整机睡眠 | **未验证** | 系统仅支持 S3；RTCWAKE 当前 AC=2（仅限重要唤醒定时器）；`powercfg /waketimers` 必须管理员，当前非管理员。无法保证自动唤醒，未让机器进入睡眠。已有 Debug 恢复消息注入/进程挂起恢复证据只覆盖逻辑，不替代真实睡眠 |
| A43 开机启动开关 | 通过（Release） | 默认关闭；真实开关写/删 `HKCU\...\Run\WorkManager`；开启时写入安装归属；重复开启保留同一安装 ID；关闭时清理；未修改其他 Run 值 |
| A44 移动后修复自启 | 通过（Release） | A→B 移动后启动 B，日志出现 `autostart_path_repaired`，Run 值自动指向 B，owner 保留，其他 Run 值未变；随后真实关闭时清理 |
| A45 Toast 默认关闭 | 通过（Release） | 初始无 WorkManager 快捷方式，设置中未开启 |
| A46 Toast 真实显示 | 通过（有观察项） | 开启前披露快捷方式路径和用途；开启后创建归属快捷方式；真实 5 分钟定时提醒 Toast 在桌面显示并被捕获；Toast 应用名为 WorkManager、文案为通用文案；关闭后删除快捷方式。**开启时的即时测试通知没有被屏幕捕获**，该现象尚未定位，不据此判缺陷 |
| A47 通知不含工作信息 | 通过 | 真实 Toast 文本固定「有一项上一工作日复盘待处理」；代码中也是固定常量，不含标题/项目/客户/进度正文 |
| A48 Debug/Release 隔离 | 通过（历史 Debug + 正式 Sentinel；未在本轮重跑） | 2026-12-14 M3 套件：Debug 开启/关闭 Toast 与开机启动后，正式安装的 Run 值、快捷方式哈希和安装归属均未变化 |
| A49 原生文件对话框 | 通过（Release） | 已实测真实 Windows 文件选择器打开、取消、重新选择，并通过默认程序打开 |

**Toast 即时测试通知的边界：** 日志中有 `[toast] enable_start → shortcut_ready → test_sent → enabled_saved`，但启用后的即时测试通知未出现在捕获的桌面画面中；随后 5 分钟定时提醒的真实 Windows Toast 已捕获（见 `toast-reminder.png`）。因此不把「即时测试通知已显示」写成已经验证；A46 的判定依据是真实定时 Toast 显示。

**A48 的边界：** Debug/正式安装隔离和正式 Sentinel 是上一轮 Debug 证据，产品代码没有变化；本轮未构造两个通道同时运行的竞争场景。

---

## 7. M6-05 Windows 10 实机验收

### 7.1 显示缩放与窗口

- 最终 Release 在 100%/125%/150% 系统缩放下启动，WebView2 `window.devicePixelRatio` 分别为 1 / 1.25 / 1.5；`window.innerWidth` 保持 1100；屏幕 CSS 尺寸分别为 1920×1080 / 1536×864 / 1280×720。
- 在各缩放检查了工作总览、今日工作/待安排、编辑对话框和设置页面；没有页面横向溢出；标题栏三个按钮保持 42×30 CSS 像素。
- 测试结束后把 Windows 缩放恢复为 100%，新启动应用 `devicePixelRatio=1`、窗口 DPI 96、屏幕 1920×1080；应用窗口也退出。
- **观察项：** 150% 下默认窗口内高约 730 CSS 像素、物理高约 1095 像素，比 1080 像素屏幕高约 15 像素；窗口可最大化/调整，无横向溢出。是否接受该默认尺寸需要用户验收确认。
- **最小窗口：** T1-04 Release 已实测 860×640 物理窗口（client 844×632，DPI 96）通过 11/11 检查；本轮未在 125%/150% 缩放下重复最小窗口测试。
- 标题栏：1100×780 下标题字号 19px、三个按钮各 42×30、right=1092、具备 SVG 图标和 aria 标签；最大化/还原/最小化在历史 T1-04 检查中验证；本轮 100% Release 复核了按钮尺寸和标题栏无溢出。

### 7.2 原生文件对话框

- 最终 Release 的附件编辑对话框使用实际 `IFileOpenDialog`；原生对话框标题「打开」、窗口类 `#32770`、属于 WorkManager 进程。
- 取消一次无新增；选择 `audit-first.txt`；重新选择 `audit-second.txt` 后同一条附件记录 ID 未变；用系统默认程序打开新文件成功；两个磁盘原文件都保留且哈希不变。
- 测试过程中曾用键盘注入路径，因中文输入法把冒号/反斜杠变成全角标点而产生原生「找不到文件」错误对话框；这是测试工具输入方式问题，改用原生对话框的 Win32 子控件后通过，不是产品缺陷。

### 7.3 其他实机项

- 关闭隐藏/托盘打开/托盘退出：见第 6 节。
- 开机启动与 Toast：见第 6 节。
- 直接用户进度补录、历史/报表等：M1-01 Release 复核（34+25 检查通过）；历史 M2～M5 套件覆盖业务回归。
- **完整人工验收：** 用户尚未按清单逐项实际操作。用户验收操作清单见 [用户验收操作清单](../../release/用户验收操作清单.md)。

### 7.4 PRD-AT-01～33 对照

下表是开发代理的证据对照，**不代表用户已经验收**；用户验收结果只能由用户本人按操作清单确认。“历史”表示 2026-12-14 或更早的证据，本轮未重跑。

| 编号 | 状态 | 依据 |
|---|---|---|
| PRD-AT-01 | 通过 | Release M1-01/离线创建事项为待安排 |
| PRD-AT-02 | 通过 | T1-04 Release 多项目副本；M2 历史套件 |
| PRD-AT-03 | 通过 | M2 历史套件 |
| PRD-AT-04 | 通过 | M2 历史套件；离线当前工作写入 |
| PRD-AT-05 | 通过（历史 Debug） | M2 历史套件；离线未重跑 |
| PRD-AT-06 | 通过（历史） | M3 历史验收 |
| PRD-AT-07 | 通过（Release + Debug 注入时钟） | Release 真实 5 分钟节拍；M3 18:30 截止等 |
| PRD-AT-08 | 通过（历史） | M3 历史验收 |
| PRD-AT-09 | 通过（历史） | M3 历史验收 |
| PRD-AT-10 | 通过 | M4/M5 历史套件 1/5/5/1 |
| PRD-AT-11 | 通过 | M5 历史清理哈希不变；新原生测试文件保留 |
| PRD-AT-12 | 通过 | 最终 Release 在 D 盘便携目录 |
| PRD-AT-13 | 设计事实 | 无加密/密码/DPAPI；使用说明已明示 |
| PRD-AT-14 | 通过 | 最终 Release 完整性/迁移/故障路径 |
| PRD-AT-15 | 通过 | Release 真实 Toast 授权和快捷方式管理 |
| PRD-AT-16 | **部分（边界）** | Release 真实断网核心子集；A10 全部流程未离线重跑；无远程依赖 |
| PRD-AT-17 | 通过（历史） | M1-02 历史验收；A35 恢复/项目读取 |
| PRD-AT-18 | 通过（历史） | M2 历史套件 |
| PRD-AT-19 | 通过（历史） | M2 历史套件 |
| PRD-AT-20 | 通过（历史） | M2 历史套件 |
| PRD-AT-21 | 通过（历史） | M2 历史套件 |
| PRD-AT-22 | 通过 | T1-04 Release 页面/对话框；离线截图 |
| PRD-AT-23 | 通过（历史） | M3 历史 |
| PRD-AT-24 | 通过（历史 + Release） | M3 历史；Release 主线集成记录 `attendance_records` |
| PRD-AT-25 | 通过（历史） | M4 历史 |
| PRD-AT-26 | 通过（Release） | 关闭隐藏、托盘打开/退出、开机启动路径修复 |
| PRD-AT-27 | 通过 | M4/M5 历史；Release M1-01 历史页/报表 |
| PRD-AT-28 | 设计事实 | 排除项无实现 |
| PRD-AT-29 | 通过（历史） | T1-02 审计/验收 |
| PRD-AT-30 | 通过 | T1-04 Release 多项目批量 107 项 |
| PRD-AT-31 | 通过 | 真实原生选择/重选/打开；M5 历史 |
| PRD-AT-32 | 通过（Debug 历史；Release 未重跑清理执行） | M5 142/142；最终 Release 未重跑清理执行 |
| PRD-AT-33 | 通过（Release 备份恢复 + Debug 历史） | 断网 Release 备份恢复；M5 保留/清理轮转历史 |

其中“历史”表示 2026-12-14 或更早的用户验收/独立审计/开发自测证据，本轮没有重跑；本轮只写实际执行过的证据。

---

## 8. M6-06 发布记录与用户验收

- 最终发布版本 0.1.0，构建命令、目标平台、文件大小、SHA-256 和目标环境写入 [发布说明](../../release/RELEASE-NOTES-0.1.0.md)。
- 使用说明覆盖首次启动、目录放置/移动/升级、工作事项、每日计划、复盘提醒、历史报表、附件、备份恢复、开机启动/Toast、退出、数据位置和 SQLite 未加密限制。
- [用户验收操作清单](../../release/用户验收操作清单.md) 为最终用户验收用，开发代理未代操作、未代勾选。
- 发布状态仍为「待测试」，不是「待独立审计」。未创建 GitHub Release，未合并 PR。

---

## 9. 质量门禁与测试命令

### 9.1 最终产物和最终 Release 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `npm run tauri -- build --no-bundle` | 0 | Release EXE 13,912,576 字节，SHA `9BF5306A…` |
| `npm run tauri -- build --debug --no-bundle` | 0 | Debug EXE 20,512,768 字节，SHA `A4B086E5…` |
| `verify-release-portable.ps1 -ExePath <fresh-zip>\WorkManager.exe -OutputDir D:\...\release-portable` | 0 | 107 = 91 PASS + 0 FAIL + 1 WARN + 15 INFO；`overall=PASS` |
| `verify-release-faults.ps1 -ExePath <fresh-zip>\WorkManager.exe -OutputDir D:\...\release-faults` | 0 | 73 = 64 PASS + 0 FAIL + 9 INFO；`overall=PASS` |
| `run-move-test.ps1`（真实 Release，目录 A→B→重启） | 0 | 移后数据/附件/备份/profile 保留；A/B/重启 EXE 退出码全 0 |
| `verify-t1-04-ui.ps1 -ExePath <fresh-zip>\WorkManager.exe -OutputDir D:\...\M6-t1-04-release-20261215-01 -Port 9355` | 0 | 主 UI 107/107；最小窗口 11/11；故障 13/13；持久化 15/15；DB 探针 71/71；所有子进程退出码 0 |
| `run-m1-01-release.ps1`（真实 Release UI） | 0 | main 34 + restart 25 检查全通过；退出码 0/0 |
| A35 真实 Debug 启动注入（`WORKMANAGER_TEST_RESTORE_ROLLBACK_STATE_FAULT=1`） | 0/0/0 | 失败停写、只读状态保留、重启恢复、数据保留 |
| `offline-test.ps1`（真实 Wi-Fi 关闭/恢复、Release） | 0 | 所有离线核心检查、后台提醒、重启持久化、网络恢复均通过 |
| 原生文件对话框验证（真实 Release） | 通过 | 取消/选择/重选/默认程序打开全部通过，原文件哈希不变 |
| DPI 验证（设置 100→125→150→100） | 通过 | DPR 1/1.25/1.5；无横向溢出；恢复 100% 后 DPR=1、窗口 DPI 96 |
| `git diff --check` | 0 | 无空白错误 |

> 退出码为 0 时仍逐项读取报告，不忽略 WARN/INFO/FAIL。上表各次的原始汇总在 D 盘审计目录。

### 9.2 2026-12-14 同产品代码的历史质量门禁（本轮未重跑）

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `cargo check --workspace --all-targets` | 0 | 无错误 |
| `cargo test --workspace --no-fail-fast` | 0 | 38 套件，362 passed / 0 failed / 2 ignored |
| `npm run check` | 0 | svelte-check 0 错误 0 警告；Design Token 49/49 |
| `npm run build` | 0 | 前端构建成功 |
| 旧 Release 便携验证 | 0 | 旧构建 107 = 91 PASS + 0 FAIL + 1 WARN + 15 INFO（历史构建哈希，见第 2 节） |
| M5/M2/M3/M4 Debug 套件 | 0 | 142/142、338 PASS/1 SKIP、82/82、83/83 |

### 9.3 A36 未执行/未重跑入口

- `inspect-m1-01-ui.mjs`（仅 Debug 专用入口）本轮未运行；Release M1-01 使用新建的审计脚本覆盖。
- `verify-m3-toast.ps1` 本轮未运行；Release Toast 集成由第 6 节的实际测试覆盖。
- 其余 M2/M3/M4/M5 套件引用 2026-12-14 历史结果，本轮未在最终重建二进制上重跑。
- `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs` 等已按 schema 15 调整实际条件；个别提示文字仍保留旧 schema 数字，后续工具维护应同步文字，但不能把旧文字当作断言失败或通过证据。

---

## 10. 发现并修复的问题

**产品 Rust/Svelte/Core 代码：本轮没有发现并修改任何缺陷；产品代码相对 main 无改动。**

测试工具和验证脚本问题（不是产品缺陷）：

| 编号 | 问题 | 处理与证据 |
|---|---|---|
| M6-B01（历史） | 验证脚本仍期望 schema 13，导致 schema 15 Release 验证失败 | 更新 `VerifyCommon.ps1` 为 15 并补 0014/0015；其他断言未放宽 |
| M6-B02（历史） | M2 探针只接受旧 schema | 改为 15 并实跑通过 |
| M6-B03（历史） | M2/M3/M4 与 M1/M2 检查器 schema 断言旧 | 更新并实跑通过 |
| M6-B04（历史） | 无便携打包入口 | 新增 `build-portable.ps1`，内容白名单和哈希校验 |
| M6-B05（历史） | 发布说明/许可证缺失 | 已补 |
| M6-B06（历史） | 部分显示标签仍写 schema 12/13 | 仅修显示标签；不影响断言 |
| M6-B07（本轮） | `verify-t1-04-ui.ps1` 及三个 inspect 脚本仍期望 schema 13；修复后实际运行 | 改为 15、迁移名补至 15；最终 Release 实跑通过 |
| M6-B08（本轮测试工具） | 离线测试第一次把进行中事项错误要求出现在待安排列表，Node 退出码 1 | 修正测试断言后重跑；失败汇总保留，不删除、不当作产品失败 |
| M6-B09（本轮测试工具） | 离线测试夹具选择 `entries[0]` 时误选 pre-restore 备份 | 改为选择最新非 pre-restore 手动备份；最终离线通过 |
| M6-B10（本轮测试工具） | DPI 种子脚本用创建时对象检查状态、检查脚本从待安排打开进行中事项 | 修正测试断言/选择 pending item；最终 100/125/150 与恢复均通过 |
| M6-B11（本轮测试工具） | 原生对话框路径注入用 SendKeys 时被中文输入法改写，出现「找不到文件」对话框 | 改为操作原生对话框的 Win32 子控件（Edit 1148/Button 1），最终取消/选择/重选/打开通过；未改动产品代码 |
| M6-B12（本轮测试工具） | 原生验证应用退出后 IPC 响应未返回（进程已先退出，exit JSON 为 0） | 只影响测试调用等待；应用正常退出、数据正确 |

---

## 11. 已知限制、未验证项与风险

1. **M0-06-SUP-01 独立审计缺失：** PR #13 已合并，但 PR 正文明确写「独立审计尚未进行」，PR #13 review/comment 均为 0；`docs/testing/reports/M0-06-SUP-01-REPORT.md` 状态仍为「第四轮补正后待审计」。这是发布门槛的真实缺口，不能用历史合并或开发自测替代。
2. **A42 真实整机睡眠未验证：** 当前系统仅支持 S3，非管理员，`powercfg /waketimers` 需提升；AC RTCWAKE=2（仅限重要唤醒定时器）。无法保证自动唤醒，未冒险进入睡眠。2026-12-14 M3 82/82 的恢复信号注入/进程挂起恢复不是整机睡眠。
3. **A13 逐进程文件写入未完全验证：** 无 ProcMon/ETW 系统级跟踪；非管理员，ProcMon 不在 PATH。目录快照（C 盘 portable 回退目录不存在，WebView2 用 D 盘 profile）只能作为间接证据；C 盘既有 `C:\Users\<user>\AppData\Local\EBWebView` 为 WARN，来源未确认。
4. **A10 离线流程未覆盖完整列表：** 未在断网下重跑编辑、多项目批量、当前切换、跳过、每日复盘完成、周报/月报、附件关联、清理预览；这些在历史 Debug 套件中覆盖，但不等同于 Release 真实断网。
5. **A36 未全部重跑：** `inspect-m1-01-ui.mjs`、`verify-m3-toast.ps1` 以及部分历史套件只引用 2026-12-14 证据；`inspect-m1-01-ui.mjs` 仍为 Debug 专用。
6. **A17/A18/A20/A21/A22～A34 部分详细项复用旧证据：** 均为 2026-12-14 同一产品代码上的证据，部分为 Debug；最终重建二进制只重跑了 A16 完整性、A19 损坏库、A35、A29/A30/A31/A32 部分 Release 流程等。没有把旧测试写成本轮重新执行。
7. **A48 Debug/Release 隔离：** 仅引用历史 Debug + 正式 Sentinel 证据；未构造双通道同时运行的竞争场景。
8. **Toast 即时测试通知未被捕获：** 真实 5 分钟定时 Toast 已显示并截图；即时测试通知现象未定位，未写成已验证。
9. **150% DPI 默认窗口物理高度略高于 1080 屏幕：** 约 1095px，可最大化/调整；无横向溢出。是否接受需要用户确认。
10. **DEC-029 TOCTOU 残余风险：** 延续既有记录，本轮未做路径安全架构重构。
11. **旧 M6 证据文件状态：** `M6-assets/m6-01`～`m6-04/evidence.json` 保留为历史快照；其中旧 A38/A39/A43/A44/A46/A49 的 NOT_VERIFIED 状态不代表 2026-12-15 最终复核结果，最终以本报告和 `final-20261215/` 为准。

---

## 12. 证据索引

### 12.1 仓库内最终证据

| 内容 | 位置 |
|---|---|
| 2026-12-15 最终证据汇总（JSON） | [final-20261215/evidence.json](M6-assets/final-20261215/evidence.json) |
| 最终脱敏截图与说明 | [final-20261215/README.md](M6-assets/final-20261215/README.md) |
| 2026-12-14 历史证据（初始化自测快照） | `M6-assets/m6-01`～`m6-04` |

### 12.2 D 盘原始证据

| 证据 | 位置 |
|---|---|
| 最终审计根 | `D:\WorkManager-test-data\M6-audit-20261215-01` |
| Release 便携验证 | `D:\WorkManager-test-data\M6-audit-20261215-01\release-portable\summary.json` |
| Release 故障路径 | `D:\WorkManager-test-data\M6-audit-20261215-01\release-faults\summary.json` |
| A→B 移动 | `D:\WorkManager-test-data\M6-audit-20261215-01\move-test-2\evidence\move-summary.json` |
| T1-04 Release UI | `D:\WorkManager-test-data\M6-t1-04-release-20261215-01\t1-04-ui-orchestration.json` |
| M1-01 Release UI | `D:\WorkManager-test-data\M6-audit-20261215-01\m1-01-release\evidence\m1-01-release-summary.json` |
| Windows 托盘/Toast/开机启动 | `D:\WorkManager-test-data\M6-audit-20261215-01\windows-integration\evidence` |
| A35 Debug 故障注入 | `D:\WorkManager-test-data\M6-audit-20261215-01\a35\evidence` |
| 真实断网离线复核 | `D:\WorkManager-test-data\M6-audit-20261215-01\offline-test\evidence` |
| 原生文件对话框 | `D:\WorkManager-test-data\M6-audit-20261215-01\native-dialog\evidence` |
| DPI 复核 | `D:\WorkManager-test-data\M6-audit-20261215-01\dpi-test\evidence` |
| 管理员/睡眠/ProcMon 能力证据 | `D:\WorkManager-test-data\M6-audit-20261215-01\power-and-audit-evidence.txt` |
| 最终构建日志 | `D:\WorkManager-test-data\M6-audit-20261215-01\logs` |
| 旧 M6 证据目录（D 盘） | `D:\WorkManager-test-data\m6-03-m2ui-20261214`、`m6-03-m4ui-20261214`、`m6-03-m5ui-20261214`、`m6-04-m3ui-20261214` 等 |

### 12.3 历史报告

- [M0-06-SUP-01 报告](M0-06-SUP-01-REPORT.md)：独立审计未进行
- 2026-12-14 M6 报告：Git 提交 `9cbcf7bca0c6b6583c9499035ab34854c527790e` 中的 `docs/testing/reports/M6-REPORT.md`
- PR #13：<https://github.com/shuaikun853-dev/work-kanban/pull/13>（MERGED；正文写独立审计尚未进行）

---

## 13. 是否具备交给独立审计的条件

**当前不具备直接交给独立审计宣布通过的条件。** 已完成的工作：

- 最终 Release 构建、便携包、故障路径、目录移动；
- 真实断网核心子集、后台提醒、退出重启；
- A35 真实 Debug 启动进程内故障注入；
- 托盘菜单真实点击、Toast 实时显示、开机启动开关与移动后修复；
- 原生 Windows 文件选择器；
- DPI 100%/125%/150% 实测与恢复；
- 备份恢复、Minimal Window（100% DPI）、A→B 数据保留；
- 发布说明、用户验收清单、脱敏证据。

**交独立审计前仍应处理或明确豁免：**

1. A42 真实整机睡眠（需要管理员/唤醒策略或用户明确接受 NOT_VERIFIED）；
2. A13 ProcMon/ETW 逐进程文件写入审计（需要管理员/工具）；
3. A36 未执行入口（`inspect-m1-01-ui.mjs`、`verify-m3-toast.ps1` 等）及历史套件在最终二进制上的重跑策略；
4. A10 离线全清单的剩余流程；
5. M0-06-SUP-01 独立审计证据缺失（发布门槛）；
6. 用户本人验收（操作清单已提供）。

**当前 PR：** OPEN、非 Draft、mergeable；未合并。**未创建 GitHub Release。** 以上状态由开发代理自测提供，不代替独立审计或用户验收。

---

## 14. 用户可以直接打开哪个 EXE 验收

在用户确认后，可以从最终 ZIP 解压到 D 盘独立目录开始验收：

`D:\工作事项看板\target\release\WorkManager-portable-0.1.0.zip`

解压后为 `WorkManager.exe`、`使用说明.txt`、`第三方许可证说明.txt`。最终审计时实际使用的解压副本位于：

`D:\WorkManager-test-data\M6-audit-20261215-01\fresh-zip-20261215\WorkManager-portable-0.1.0\WorkManager.exe`

推荐用户使用 ZIP 重新解压到自己的验收目录，并核对 SHA-256
`7AD4BD63E60F2FB5FAFFA2431D0E996D99C3B80BB73F22A613BA6D6D90F85120`；不要把审计测试目录中的虚构数据当作正式使用数据。
