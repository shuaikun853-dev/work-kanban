# M6 测试报告：发布与最终验收

**阶段：** M6（M6-01～M6-06）
**固定基线：** main `6d67d56d598475885770947be7715a92568cfdeb`（M5 PR #27 合并提交）
**任务分支：** `task/M6-01-portable-release`（承载整个 M6）
**执行日期：** 2026-12-14
**执行者：** DeepSeek Harness 开发代理（开发自测，不代表独立审计或用户验收）

---

## 1. 结论摘要

| 阶段 | 结论 | 说明 |
|---|---|---|
| M6-01 绿色便携包 | **通过** | Release 构建、便携目录、ZIP、首次启动、整目录 A→B 移动、schema 15 便携验证 107 项（91 PASS / 0 FAIL / 1 WARN） |
| M6-02 断网与写入审计 | **部分通过** | 无外部网络请求、无 HTTP 客户端依赖、数据全部在 D 盘、C 盘回退路径不存在；未执行真实断网（不修改用户网络/防火墙） |
| M6-03 数据完整性 | **大部分通过** | 完整性/迁移/回滚/损坏保护/异常结束/WAL 恢复通过；M5 附件-清理-备份 142/142；M2 338 项、M4 83 项在 schema 15 重跑通过；真实断电、Tauri 启动进程内 A03 注入未做 |
| M6-04 Windows 集成 | **部分通过** | 关闭隐藏到托盘、后台提醒重新显示、提醒时序/18:30 截止、Toast 默认关闭与授权披露、开机启动隔离与移动后路径修复均已由 M3 套件 82/82 验证（Debug + 注入时钟）；真实托盘菜单点击、Toast 桌面视觉、真实整机睡眠未验证 |
| M6-05 Win10 实机验收 | **部分完成** | 33 项 PRD 验收项已建立对应表；多数由历史验收或本轮自动化证据支撑；真实 DPI、最小窗口、原生文件对话框与完整人工流程未执行 |
| M6-06 发布记录 | **完成** | 便携 ZIP、使用说明、第三方许可证说明、发布记录、已知限制清单 |

**未发现需要返工的产品缺陷。** 本轮修改的唯一产品相关代码为零；改动集中在验证入口的 schema 15 适配、便携打包脚本和发布文档。

**状态登记：待测试**（不是「待独立审计」）。原因：M6 明确要求的真实断网、真实托盘点击、Toast 桌面显示、开机启动开关、原生文件对话框、DPI/最小窗口和 Tauri 启动进程内故障注入尚未在本轮完成，按规则不得写成通过。

---

## 2. 环境

| 项目 | 值 |
|---|---|
| 操作系统 | Windows 10 家庭中文版 10.0.19045（64 位） |
| PowerShell | 5.1.19041.6456（仓库验证脚本按 5.1 兼容要求执行） |
| Node.js / npm | 22.20.0 / 10.9.3 |
| Rust / Cargo | 1.100.0 |
| WebView2 Runtime | 158.0.4370.61（常青版，已安装） |
| 系统 TEMP | `E:\CodexData\temp`（已重定向到 E 盘，不在 C 盘） |
| 产品版本 | 0.1.0（来自 `src-tauri/tauri.conf.json`，未修改版本号） |
| 数据库 schema | 15（migration 0001～0015） |

所有测试数据位于 `D:\WorkManager-test-data\m6-*` 隔离目录；未读写 `D:\WorkManager`（该目录当前不存在），未使用任何真实工作数据。

---

## 3. M6-01 绿色便携包与目录移动

### 3.1 构建与产物

| 项目 | 值 |
|---|---|
| 命令 | `npm run tauri -- build --no-bundle` |
| 退出码 / 耗时 | 0 / 299 s |
| EXE | `target/release/workmanager.exe`，13,912,576 字节 |
| EXE SHA-256 | `14ACDFE3DD6A755C3D915AFA38563FFE0A812A1AA3D9BA75C1A9E654B02DF291` |
| 便携目录 | `target/release/portable/WorkManager-portable-0.1.0/` |
| ZIP | `target/release/WorkManager-portable-0.1.0.zip`，4,928,196 字节 |
| ZIP SHA-256 | `F2FFB54CB35F0AB7FE3A5E264FA1DC24DB6DA8DB08B03CC9FF87204FBFC44E44` |
| ZIP 内容 | `WorkManager.exe`、`使用说明.txt`、`第三方许可证说明.txt`（仅 3 个文件，无 `data/`、无数据库、无日志） |

新增 `scripts/release/build-portable.ps1`：从 `tauri.conf.json` 读取版本、核对 EXE 文件版本、复制说明文件、拒绝任何额外文件、生成目录与 ZIP 并输出 SHA-256 与 `release.json`。未新增依赖。

### 3.2 逐项结果（任务文档编号 A1～A7 ↔ 阶段编号 A01～A08）

| 编号 | 结果 | 证据 |
|---|---|---|
| A01 构建 | 通过 | 退出码 0；版本、大小、SHA-256 见 3.1 |
| A02 包完整性 | 通过 | 解压后 3 个文件；EXE 哈希与构建产物一致；无 `data/` |
| A03 首次启动 | 通过 | `verify-release-portable.ps1` case1：`data/` 及 7 个子目录、`work.db` 282,624 字节、`user_version=15`、15 条 migration 名称全匹配、`integrity_check=ok`、`foreign_key_check` 0 违规、WebView2 目录 24 条目；真实 `quit_app` 退出码 0 |
| A04 整目录移动 | 通过 | A 内用真实 IPC 创建 1 项目/2 事项/1 今日计划/1 进度 → 退出码 0 → 整目录移动到 B → B 读到 A/B 数据并新建第 3 项 → 重启后 A/B/C 全在；移动前后 `work.db` SHA-256 同为 `772F5AB9…`；A 目录不再存在 |
| A05 便携路径边界 | 通过（本次运行范围） | 应用自报 `dataRoot`/`databasePath`/`webview2DataDir` 全在 B；`%LOCALAPPDATA%`、`%APPDATA%` 下 `com.workmanager.portable` 不存在 |
| A06 现有验证入口 | 通过（含 1 WARN） | `VerifyCommon.ps1` schema 13→15 并补 0014/0015；实跑 TOTAL=107、PASS=91、FAIL=0、WARN=1、INFO=15、OVERALL=PASS、退出码 0。WARN：`C:\Users\<user>\AppData\Local\EBWebView` 为验证前已存在目录（创建 2024-07-15，最后写入 2026-12-04），本次未变化，来源未确认 |
| A07 质量门禁 | 通过 | `cargo fmt --all -- --check`=0；`npm run check`=0；`npm run build`=0；`git diff --check`=0 |

---

## 4. M6-02 断网运行与 D 盘写入检查

| 编号 | 结果 | 证据与边界 |
|---|---|---|
| A09 断网启停 | **部分通过** | 未断开网络、未修改防火墙（超出授权且影响用户）。Release 实机启动/退出/重启均 exit 0；外部网络请求为 0 |
| A10 断网核心流程 | **部分通过** | 在真实 Release 进程内通过 typed IPC 完成：创建项目、创建工作事项、安排今日、追加进度、读取总览、读取复盘快照、读取设置，全部 `ok=true`。Multi-project batch、子任务、切换、复盘、报表等由 M6-03 的 M2/M4/M5 套件覆盖（Debug）。未在真正断链环境执行 |
| A11 不依赖远程 | 通过 | `cargo tree -e normal --offline` 退出码 0，解析图中无 `reqwest`/`hyper`（二者仅作为 tauri 的 Android/iOS 目标依赖出现在 Cargo.lock）；CSP `connect-src` 仅 `ipc:` 与 `http://ipc.localhost`；`index.html` 无外部资源 |
| A12 不上传个人数据 | 通过 | CDP `Network` 域捕获整轮 28 个请求：27 个 `http://ipc.localhost`（本地 IPC）、1 个 `http://tauri.localhost/favicon.ico`（应用自身本地资源协议）；外部网络请求 0；无遥测/账号代码 |
| A13 实际写入检查 | 通过（目录快照法） | 运行前后 `%LOCALAPPDATA%`、`%APPDATA%` 顶层新条目均为 0；`%TEMP%` 中无 WorkManager 产生的条目（仅一个与本产品无关的 `openpyxl.*` 目录）；6 个 msedgewebview2 子进程的 `--user-data-dir` 全部指向 D 盘 `data/cache/webview2/EBWebView`，无任何子进程使用 C 盘 AppData。**限制：**未使用 ProcMon/ETW 做逐进程文件归因，不能证明不存在任何瞬态系统级写入 |
| A14 工作数据在 D 盘 | 通过 | `data/{database,config,logs,cache,temp,backups}` 全部位于 D 盘便携目录；C 盘便携回退目录不存在 |
| A15 不可用时不回退 | 通过 | ①`data` 被同名文件占用：出现原生对话框「WorkManager 启动失败」，关闭后退出码 1，未创建数据目录，无 C 盘回退；②`data` 目录用可逆 ACL 拒绝写入：同样出现「WorkManager 启动失败」、退出码 1、未创建数据库、无 C 盘回退；ACL 已恢复且写探针成功 |

DEC-029 的 TOCTOU 残余风险保持原记录，未在 M6 启动路径安全重构。

---

## 5. M6-03 数据完整性、异常退出与备份恢复

### 5.1 数据库与迁移

| 编号 | 结果 | 证据 |
|---|---|---|
| A16 完整性 | 通过 | Release 新建库与迁移后库均 `integrity_check=ok`、`foreign_key_check` 0 违规、`user_version=15`、`schema_migrations` 15 条名称连续匹配 |
| A17 旧版本升级 | 通过 | `seed-m5.py` 建立真实 schema 13 库（5 个虚构事项、3 计划、2 复盘、3 快照）→ 应用启动迁移到 15：事项 5→5、日志 1→1、计划 3→3、复盘 2→2，`attachments` 表新建（0 行），migration 13→15，完整性 ok。日报快照 3→5 为启动补齐的预期行为 |
| A18 迁移失败回滚 | 通过 | `verify-t1-04-migration-failure.ps1`：真实 Release 启动显示「WorkManager 启动失败」，退出码 1；数据库保持 `user_version=3`、`version4_rows=0`、无 0004 表、`integrity_check=ok`；`MIGRATION_FAILURE_ROLLBACK=PASS` |
| A19 损坏库保护 | 通过 | 将 `work.db` 覆写为 4,096 字节非 SQLite 内容后启动：显示「WorkManager 启动失败」，退出码 1，数据库 SHA-256 前后完全一致（`8166470A…`），未生成空库或 `.bak` 覆盖，无 C 盘回退 |
| A20 异常结束已提交数据 | 通过 | 真实 IPC 写入后强制结束进程（`Stop-Process -Force`）；重启后可读到原项目与 2 个事项，`integrity_check=ok`、外键 0 违规。**边界：**为强制结束进程，不是操作系统级断电 |
| A21 WAL 恢复 | 通过 | 强制结束时存在 160,712 字节 `-wal`；重启后 WAL 恢复、数据完整、schema 15、可继续写入并正常退出（exit 0） |

### 5.2 附件、清理与备份（M5 套件在 schema 15 重跑）

`verify-m5-ui.ps1`（Debug EXE，真实 WebView2）：**142/142 PASS，退出码 0**。

| 编号 | 结果 | 证据 |
|---|---|---|
| A22 附件关联/打开 | **部分通过** | 通过界面按钮完成添加、打开；打开使用真实命令，但“选择文件”走 `WORKMANAGER_TEST_ATTACHMENT_PATH` 测试接缝，**未使用真实 Windows 文件对话框** |
| A23 失效重选 | 通过 | 原文件被测试删除后打开返回 `attachment-file-missing` 并提示重读；重选后同一条附件记录 ID 不变、路径更新、新文件哈希不变 |
| A24 不删除原始文件 | 通过 | 清理只删除数据库记录；重选后的磁盘文件存在且 SHA-256 `9385701c…` 不变 |
| A25 三个月到期（含到期日） | 通过 | 2026-09-14 完成 → 到期日 2026-12-14（当天）进入清理范围；ABANDONED 同类到期 |
| A26 未完成/进行中不误删 | 通过 | OPEN 事项（2 年前更新）保留；清理后仍可查询 |
| A27 每日数据独立一年 | 通过 | 12 个月前的 O 日数据被清理、11 个月的 K 日保留；清理后日报/周报/月报与历史仍可正确读取；重启后 O 不重新生成 |
| A28 预览/复核/回滚 | 通过 | 预览显示范围与 10 条明细计数；注入 SQLite 触发器使删除失败时返回 `database-sqlite-error`、清理未部分生效、预览保留；移除触发器后重试成功 |
| A29 手动备份 5 份 | 通过 | 创建手动备份成功；备份列表仅包含可恢复文件；未启用自动备份 |
| A30 备份独立可用 | 通过 | 备份为普通 SQLite 文件，恢复时 schema 15 校验通过 |
| A31 恢复前披露 | 通过 | 恢复结果显示备份文件名、schema、恢复前副本名称与保留规则清理结果 |
| A32 恢复前保留当前库 | 通过 | 生成 `workmanager-prerestore-*.db` 并出现在备份列表 |
| A33 恢复后立即清理 | 通过 | 恢复消息明确“恢复后立即按保留规则清理”，过期项未重新出现 |
| A34 异常备份保护 | 通过 | 损坏备份返回 `backup-invalid` 且当前库仍可用；旧 schema 备份恢复时自动迁移到 15；恢复后数据可读 |
| A35 Tauri 启动进程内 A03 注入 | **未验证** | 本轮未在真实 Tauri 启动进程内注入“回滚状态持久化失败”；M5 的子进程级注入证据不替代该要求 |
| A36 M1～M4 验证脚本 schema 15 | **部分通过** | 已适配并通过：`verify-m2-ui.ps1`（338 项 PASS / 1 SKIP，DB 探针 schema 15）、`verify-m4-ui.ps1`（83/83 PASS，含 1/5/5/1 四口径）、`inspect-m1-02/03`、`inspect-m2-ui/min-window` 的 schema 断言与迁移清单已更新并通过语法检查；`verify-m3-ui.ps1` 见第 6 节。**未执行：**`inspect-m1-01-ui.mjs`、`verify-m3-toast.ps1`、`verify-t1-04-ui.ps1` 等历史入口未在本轮全部重跑 |

M2 套件关键证据：schema 8 夹具升级到 15 后，事项 7→19、状态历史、子任务 2/1、创建组 1/2、评分/截止/链接字段全部保留；关闭隐藏、主动退出、标题栏按钮与最小化均通过。

M4 套件关键证据：同一事项连续五天安排执行、最终完成一次时，周报与月报四项统计均为 **1/5/5/1**；清理后历史与报表仍保留完成事实。

---

## 6. M6-04 Windows 系统集成

| 编号 | 结果 | 证据与边界 |
|---|---|---|
| A37 关闭隐藏到托盘 | 通过 | 向真实主窗口发送 `WM_CLOSE`：进程存活、主窗口 `IsWindowVisible=False`；M2 套件同样断言 `window.close.hidesToTray` |
| A38 托盘菜单重新打开 | **未验证** | 未做通知区域图标真实点击（无 UI Automation 托盘驱动） |
| A39 托盘退出进程结束 | **未验证** | 主动退出只验证了应用内 `quit_app`（exit 0），未点击托盘菜单退出 |
| A40 隐藏期间触发提醒 | 通过（Debug 隔离） | M3 套件：点击关闭后 pid 存活、主窗口隐藏；后台提醒重新显示主窗口，复盘进度保留，提醒为通用文案。Release 隐藏期间提醒未单独验证 |
| A41 提醒时序 | 通过（Debug + 注入时钟） | M3 套件 82/82：09:00 计划、5 分钟间隔、18:29 提醒、18:30 后不再提醒（`lastSent` 停在 18:29）、完成后停止、下一工作日续接、最早未完成优先 |
| A42 睡眠恢复补发 | **部分通过** | 本轮 M3 套件：短睡眠恢复信号只补发一次、下一次独立唤醒仍补发、`NtSuspend` 模拟挂起/恢复成功；**未让整机进入睡眠**，也未复跑真实 Windows 恢复消息注入以外的整机场景 |
| A43 开机启动默认与开关 | 通过（Debug 隔离） | 默认值 false；开启后 `HKCU\...\Run` 指向隔离 EXE、安装归属写入 `HKCU\Software\WorkManager`、Toast 快捷方式按安装归属创建；关闭后全部清理（`CLEANUP_KEEP_AUTOSTART reason=no-current-owner`）。正式配置哨兵前后未变化 |
| A44 移动后修复自启路径 | 通过（Debug 隔离） | M3 套件：启动修复便携移动后的开机启动路径；可确认归属的旧标记被迁移并修复；无法确认归属的旧标记与启动项保持原样；正式版启动项、快捷方式和安装归属全程未被修改 |
| A45 Toast 默认关闭 | 通过 | `settings` 表只有 `installation_id`，`toast_enabled` 默认 false；开始菜单无 WorkManager 快捷方式 |
| A46 Toast 真实显示 | **部分通过** | 默认关闭、开启前披露快捷方式路径与用途、开启后按安装归属创建快捷方式、关闭后清理均已由 M3 套件验证；**未截图确认通知中心实际弹出**，未在 Release 验证 |
| A47 通知不含工作信息 | 通过（代码级） | `scheduler.rs` 固定文案 `有一项上一工作日复盘待处理`，不含标题/客户/项目；未做桌面显示验证 |
| A48 Debug/Release 实例隔离 | 通过（Debug + 正式哨兵） | M3 套件用 `WorkManagerFormalSentinel` 模拟正式安装：Debug 实例开启/关闭 Toast 与开机启动后，正式版 Run 值、快捷方式 SHA-256、安装归属均未变化；未构造两通道同时运行的竞争场景 |
| A49 原生文件对话框 | **未验证** | 附件选择走测试接缝；未操作真实 Windows 文件选择对话框 |

---

## 7. M6-05 Windows 10 实机验收（PRD-AT-01～33）

验收依据：`docs/requirements/PRD.md` 第 11 节。状态含义：
- **本轮**：本轮在真实 Windows 环境实际执行并有证据；
- **历史**：M0～M5 已有独立审计/用户验收证据，本轮未重跑；
- **部分**：只覆盖部分路径；
- **未验证**：本轮与历史均无充分证据。

| 编号 | 验收项 | 状态 | 证据 |
|---|---|---|---|
| PRD-AT-01 | 新建工作默认待安排 | 本轮 + 历史 | 本轮 `create_work_item` 返回 `lifecycleStatus=pending`；M2 套件 |
| PRD-AT-02 | 多项目独立副本 | 历史 | M1-03/T1-04 验收与审计；M2 DB 探针创建组 1/2 保留 |
| PRD-AT-03 | 全局优先级与每日计划分离 | 本轮 + 历史 | M2 套件 `a1.globalOrderUnchanged`、每日顺序独立 |
| PRD-AT-04 | 同一时刻单一当前工作 | 本轮 + 历史 | M2 套件 `a5.currentWork.uniqueDom`、切换/跳过 |
| PRD-AT-05 | 跳过保留状态与进度 | 本轮 + 历史 | M2 套件 `a5.skip.BStillInProgress`、`a5.skip.BFollowUp` |
| PRD-AT-06 | 周一复盘周五 | 历史 | M3 用户验收与 R8 复核 |
| PRD-AT-07 | 复盘提醒时序 | 通过（Debug + 注入时钟） | M3 套件：09:00、5 分钟、18:30 截止、完成停止、下一工作日续接；Release 未验证 |
| PRD-AT-08 | 昨天没有工作只记当日 | 历史 | M3 验收 |
| PRD-AT-09 | 整日跳过不改状态 | 历史 | M3 验收 |
| PRD-AT-10 | 报表区分事项数与次数 | 本轮 + 历史 | M4 套件 1/5/5/1；M5 周报 `unique/plans/executions` |
| PRD-AT-11 | 清理不动原文件 | 本轮 | M5 套件文件哈希不变 |
| PRD-AT-12 | D 盘便携数据边界 | 本轮 | M6-01/02；WebView2 子进程 D 盘 profile |
| PRD-AT-13 | 第一版不加密范围 | 设计事实 | 无密码/SQLCipher/DPAPI 代码；使用说明明示未加密 |
| PRD-AT-14 | 普通 SQLite + 事务/migration | 本轮 | A16～A19 |
| PRD-AT-15 | 快捷方式与 Toast 授权 | 部分 | 默认无快捷方式；M3 已验证开启前披露、按归属创建、关闭清理；未验证桌面实际显示 |
| PRD-AT-16 | 断网可用、不上传 | 部分 | 零外部请求 + 无 HTTP 客户端；未真实断网 |
| PRD-AT-17 | 链接字段与状态可追溯 | 历史 | M1-02 验收；M2 探针评分/链接字段保留 |
| PRD-AT-18 | 放弃后恢复 | 本轮 + 历史 | M2 套件 `a13.transition.restore`、恢复后重新安排 |
| PRD-AT-19 | 置顶五项能力 | 本轮 + 历史 | M2 套件置顶/排序/完成清置顶 |
| PRD-AT-20 | 多日期安排互不影响 | 本轮 + 历史 | M2 套件 A1 多日期与顺序隔离 |
| PRD-AT-21 | 跳过待跟进与进度追加 | 本轮 + 历史 | M2 套件补录与两条追加日志顺序 |
| PRD-AT-22 | 四个真实数据页面 | 本轮 | M2 套件 overview/today/upcoming/pending 页面断言 + 截图 |
| PRD-AT-23 | 工作日历与节假日 | 本轮 + 历史 | M3 套件：官方日历 106 天、周末手动覆盖为工作日、改休息日后未完成复盘仍可续接；法定节假日/调休数据本身沿用 M3 |
| PRD-AT-24 | 到岗与计划时间分开 | 历史 | M3 验收 |
| PRD-AT-25 | 未完成复盘最早优先 | 历史 | M4 套件 `p1.reviewDate` 最早未完成 |
| PRD-AT-26 | 托盘常驻/退出/开机启动 | 部分 | 关闭隐藏、后台提醒重开、开机启动开关与路径修复通过（Debug）；**托盘菜单退出未验证** |
| PRD-AT-27 | 历史查询与报表口径 | 本轮 + 历史 | M4 83/83、M5 历史稳定；四口径 1/5/5/1 |
| PRD-AT-28 | 第一版明确排除项 | 设计事实 | 无对应实现 |
| PRD-AT-29 | 仅关联未归档项目 | 历史 | T1-02 审计与验收 |
| PRD-AT-30 | 多项目批量原子提交 | 历史 | T1-04 第六轮审计 |
| PRD-AT-31 | 附件只存路径/打开/重选 | 本轮（对话框除外） | M5 142/142；A22/A23 |
| PRD-AT-32 | 保留期/预览/事务清理 | 本轮 | M5 142/142；A25～A28 |
| PRD-AT-33 | 手动备份 5 份与恢复保护 | 本轮 | M5 142/142；A29～A34 |

**标题栏（DEC-036）本轮实测：** 标题字号 19 px、控件位于右上（right=1092 / viewport 1100）、三个按钮各 42×30 px、均含 SVG 图标与 aria 标签、最大化 1100→1920、还原 1920→1100、最小化由 Win32 `IsIconic=True` 断言；拖动为源码证据。**未验证：** 100%/125%/150% DPI、860×640 最小窗口本轮未重跑。

---

## 8. 质量门禁（最终代码基线）

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `npm run check` | 0 | svelte-check 0 错误 0 警告；Bridge/Design Token 测试通过（Design Token 49/49） |
| `npm run build` | 0 | 225 modules，dist 生成 |
| `npm run tauri -- build --no-bundle` | 0 | Release EXE 13,912,576 字节 |
| `git diff --check` | 0 | 无空白错误 |
| `cargo check --workspace --all-targets` | 0 | 11.02 s，无错误 |
| `cargo test --workspace --no-fail-fast` | 0 | 38 个套件，**362 passed / 0 failed / 2 ignored** |

以上均在最终代码基线上执行。

---

## 9. 最终验证命令汇总

| 命令 | 退出码 | 结果 |
|---|---|---|
| `verify-release-portable.ps1` | 0 | 107 项，91 PASS / 0 FAIL / 1 WARN |
| `verify-t1-04-migration-failure.ps1` | 0 | 回滚 PASS，退出码 1 错误对话框 |
| `verify-m5-ui.ps1` | 0 | 142/142 PASS |
| `verify-m2-ui.ps1` | 0 | 338 PASS / 1 SKIP，DB 探针 schema 15 |
| `verify-m4-ui.ps1` | 0 | 83/83 PASS |
| `verify-m3-ui.ps1` | 0 | 82/82 PASS（含提醒、托盘隐藏/重开、18:30 截止、Toast 授权、开机启动隔离与路径修复） |
| `cargo check --workspace --all-targets` | 0 | 无错误 |
| `cargo test --workspace --no-fail-fast` | 0 | 362 passed / 0 failed / 2 ignored（38 套件） |

---

## 10. 发现并修复的问题

| 编号 | 问题 | 处理 |
|---|---|---|
| M6-B01 | `VerifyCommon.ps1` 期望 schema 13，实际 15，导致 Release 便携验证无法在 schema 15 通过 | 更新为 15 并补 0014/0015 迁移名；其他断言未放宽 |
| M6-B02 | `probe-m2-db.py` 只接受 `(8, 14)`，M2 套件在 schema 15 会被探针门禁拒绝 | 改为 `(8, 15)` |
| M6-B03 | `verify-m2-ui.ps1`、`verify-m3-ui.ps1`、`verify-m4-ui.ps1` 与 M1/M2 检查器的 schema 断言停留在 12/13 | 更新为 15，并补齐检查器迁移清单；实跑验证 |
| M6-B04 | 无便携打包入口，ZIP 需要手工拼装且无 SHA 校验 | 新增 `build-portable.ps1`，强制版本一致与内容白名单 |
| M6-B05 | 发布说明与许可证说明缺失 | 新增中文使用说明与第三方许可证说明 |
| M6-B06 | M3/M4 套件的中文显示标签仍写 schema 12/13，与实际断言 15 不一致 | 仅修正显示标签，不改断言；M3/M4 已实跑通过 |

**未发现需要修改产品 Rust/Svelte 代码的缺陷。**

---

## 11. 已知限制与未验证项（不得写成通过）

1. **真实断网未执行**：未断开网络、未改防火墙；A09/A10 只是“无外部请求”的间接证据。
2. **未做逐进程文件归因**：没有 ProcMon/ETW；A13 是目录快照 + WebView2 命令行证据。
3. **未做真实断电**：A20/A21 是强制结束进程；A35 未在 Tauri 启动进程内注入 A03 故障。
4. **托盘菜单未真实点击**：A38/A39 未验证；A40/A41 由 M3 Debug 注入时钟验证，A42 只做恢复消息注入与 `NtSuspend`，不是整机睡眠。
5. **Toast 未真实显示**：A46 未验证；A45/A47 仅为默认态与代码级证据。
6. **开机启动未真实开关**：A43 只验证默认无配置；A44 未验证。
7. **原生文件对话框未验证**：A22/A49 使用测试接缝。
8. **DPI 与最小窗口未在本轮重跑**：仅历史证据；860×640 与 100/125/150% 未实测。
9. **M3 套件为 Debug + 注入时钟**：不能写成 Release 已通过。
10. **A36 未覆盖全部历史入口**：`inspect-m1-01`、`verify-m3-toast`、`verify-t1-04-ui` 等未在本轮执行。
11. **M0-06-SUP-01 仍缺独立审计记录**：历史合并不等于审计通过，保留在最终发布待处理清单。
12. **DEC-029 TOCTOU 残余风险**保持原记录，未在 M6 重构路径安全架构。

---

## 12. 证据索引

| 证据 | 位置 |
|---|---|
| M6-01 汇总 | `docs/testing/reports/M6-assets/m6-01/evidence.json` |
| M6-02 汇总 | `docs/testing/reports/M6-assets/m6-02/evidence.json` |
| M6-03 汇总 | `docs/testing/reports/M6-assets/m6-03/evidence.json` |
| 原始运行目录（不提交） | `D:\WorkManager-test-data\m6-*` |
| Release 便携验证原始汇总 | `D:\WorkManager-test-data\m6-01-portable-verify-20261214-1209\summary.json` |
| M5 套件汇总 | `D:\WorkManager-test-data\m6-03-m5ui-20261214\evidence\m5-e2e-summary.json` |
| M2 套件汇总 | `D:\WorkManager-test-data\m6-03-m2ui-20261214\evidence\run-summary.json` |
| M4 套件汇总 | `D:\WorkManager-test-data\m6-03-m4ui-20261214\evidence\m4-e2e-summary.json` |

---

## 13. 交给独立审计的条件

- 已完成：M6-01 全项、M6-02 静态与运行时证据、M6-03 A16～A21/A23～A34、A36 的 M2/M4 部分、M6-06 交付文件。
- 未完成：真实断网、真实托盘点击、Toast 实显、开机启动开关与迁移修复、原生文件对话框、DPI/最小窗口、A35 启动进程内故障注入、A36 其余历史入口。
- 因此当前状态为 **「待测试」**，不具备直接交给独立审计宣布通过的条件；补齐上述实机项后可转为「待独立审计」。
