# Release 运行时验证脚本（T1-01 / T1-02 / T1-03 / T1-04）

本目录保存 WorkManager 正式 Release 构建的**运行时**验证工具。单元/集成测试由
`cargo test` 覆盖，这里验证“真实 EXE + 真实 WebView2 窗口 + 真实便携目录”的行为。

## 前置条件

- Windows 10，已执行 `npm run tauri build -- --no-bundle`，产物为
  `target\release\workmanager.exe`（Tauri `--no-bundle` 产出为 Cargo 包名小写；
  用例会复制并重命名为 `WorkManager.exe` 以模拟正式便携包形态）。
- 系统 Python 3（含标准库 `sqlite3`）在 `PATH` 中，用于只读校验数据库。
- 测试数据只能放在 D 盘隔离目录（默认 `D:\WorkManager-test-data`），
  绝不允许写入正式运行目录 `D:\WorkManager` 或 C 盘。

## 脚本

| 文件 | 用途 |
|---|---|
| `VerifyCommon.ps1` | 公共库：进程启动/停止、主窗口等待、UI Automation 读取并关闭原生错误对话框、截图、目录快照、SHA-256、python SQLite 只读探针、summary/report 汇总。当前 schema 期望版本为 **15**，迁移名称为 `0001_initial_foundation` 至 `0015_focus_events_independent_retention`。`Stop-AppProcess` 先断言关闭窗口后进程存活/窗口隐藏，再通过真实 `quit_app` IPC 验证明确退出；强制结束只作为失败清理。 |
| `verify-release-portable.ps1` | 成功路径（107 项检查）：便携目录创建、WebView2 `EBWebView` profile、SQLite PRAGMA/版本/完整性、正常关闭、重启持久化（虚构 canary）、Release 忽略 `WORKMANAGER_TEST_PORTABLE_ROOT`、C 盘边界抽查。schema 版本期望为 **15**，并核对上述完整迁移名称。 |
| `verify-release-faults.ps1` | 异常路径（73 项检查）：垃圾数据库文件、`data` 被文件阻塞、`work.db` 为同名目录、数据库目录 ACL 拒绝写入。要求启动失败、显示“WorkManager 启动失败”对话框、退出码非 0、原文件字节不变、无初始化临时文件残留。 |
| `inspect-release-ui.mjs` | T1-01 诊断页回归：通过 CDP 从应用壳进入“设置 → 数据库诊断”，读取渲染后 DOM、调用 `get_database_health` IPC、截图并输出 JSON 断言（24 项；schema 期望 13，migrations 1–13 且名称与内置列表一致）。 |
| `verify-t1-02-ui.ps1` | **T1-02 真实 Release UI/IPC 端到端编排**：启动 Release → 主检查（73 项）→ 调整到最小窗口 860×640 → 最小窗口检查（12 项，含关闭按钮断言）→ 断言关闭隐藏/进程存活 → 通过真实 `quit_app` 验证明确退出；从证据 JSON 汇总断言数量并输出截图与 JSON 证据。任一检查失败退出码为 1。 |
| `inspect-t1-02-ui.mjs` | T1-02 主 UI/IPC 检查（由编排脚本调用）：先等待 reload 新文档 boot marker、应用壳和 IPC 就绪，再验证 loading/空/错误态、真实 UI 创建/编辑/归档、长名称、归档后操作消失、诊断页、CSP、最大化/还原窗口 API；项目管理空状态断言改为“Loading 确定性结束后再判断终态”，失败时写页面状态/IPC/异常/截图诊断 JSON。schema 断言为 13，诊断页 migrationRows 期望 1–13 且名称与内置列表一致。 |
| `inspect-t1-02-min-window.mjs` | T1-02 最小窗口检查（由编排脚本调用）：视口/布局无横向溢出、弹窗完整可见；点击红色关闭圆点后由 Node 进程把包含 `minWindow.closeButtonClicked` 的 **12 项断言**写入证据 JSON，关闭后由编排脚本断言隐藏与进程存活，再通过真实 `quit_app` 验证明确退出。 |
| `verify-t1-03-ui.ps1` | **T1-03 真实 Release UI/IPC/持久化端到端编排**：启动 Release → 主检查（工作事项快速创建/待安排）→ 最小窗口 860×640 检查并真实关闭 → python 只读数据库探针 → **重新启动同一 UAT 目录**验证持久化 → 再次关闭并探针数据库；输出 `t1-03-ui-orchestration.json`。任一检查失败退出码为 1。P3-02 起会先校验输出目录：只允许专用测试根目录下的新目录，拒绝正式目录/根目录外/`..` 越界/已含数据库/非空目录。**注意：** 该脚本以 T1-03 单项目 `<select>` 控件为交互基线；T1-04 把项目选择器改为多选控件后，本脚本不适用于整合分支的 UI，保留为 T1-03 历史证据工具（T1-03 历史证据不修改），T1-03 业务规则回归由 Rust 测试与 `verify-t1-04-ui.ps1` 内的 T1-03 回归场景覆盖。 |
| `inspect-t1-03-ui.mjs` | T1-03 主 UI/IPC 检查（由编排脚本调用）：六项一级导航不变、今日工作 → 待安排次级视图、loading/empty/list、真实 UI 创建未归属/关联未归档项目工作、**P3-01 创建/刷新成功/刷新失败三态与无重复创建**、重复提交保护、**项目归档竞态被 Core 拒绝（project-archived）**、绕过 UI 直接 IPC 的后端校验、**P2-02 严格 10 字段 DTO 校验**、CDP 故障注入（列表加载失败/重试、Bridge 运行时契约违规）、长标题布局、CSP 与截图。 |
| `inspect-t1-03-min-window.mjs` | T1-03 最小窗口检查：待安排列表/长标题/按钮在 860×640 下无横向溢出和裁切，快速创建对话框完整可见，最后点击真实关闭按钮（进程退出由编排脚本验证）。 |
| `inspect-t1-03-persistence.mjs` | T1-03 关闭重开持久化检查：同一 UAT 便携目录重启 Release，验证 5 条虚构待安排工作仍存在、归档项目历史关联保留且显示“项目已归档”、选择器仍只展示未归档项目、重启后仍可创建新工作，最后真实关闭。 |
| `probe-t1-03-db.py` | T1-03 数据库只读探针（标准库 sqlite3）：`user_version`、完整性、journal_mode、`schema_migrations`、项目/工作事项行数、生命周期状态分布、`project_id` NULL/归档关联计数、`foreign_key_check`；不修改任何数据。 |
| `T1-03UatPath.ps1` | T1-03 UAT 输出目录安全校验模块（P3-02 + 第四轮 F1/F2 + 本轮 F1/F2）：`GetFullPath` 规范化、限定 `D:\WorkManager-test-data\`、拒绝正式应用目录/根目录外/`..` 越界/已含数据库/非空未知目录；`Assert-T103UatTrustedTestRoot` 信任锚在任何写操作前用 Windows 原生句柄验证真实测试根目录；`Invoke-T103FailClosedSandboxCleanup` 清理前复验沙箱身份、逐个删除并复验链接、扫描未预期 reparse point、身份再复验，任一失败停止递归删除并保留现场；本轮新增 `Assert-T103EvidenceWritePath` / `Write-T103EvidenceFile`（证据写入真实身份/祖先链/严格边界/单硬链接校验）与 `Get-T103EntryNativeState` / `Invoke-T103SandboxCleanupEntrypoint`（沙箱入口原生检查，不再使用 `Test-Path` 判断存在性）。T1-04 的 `T1-04UatPath.ps1` / `guard-t1-04-*.ps1` 复用本模块（T1-04 分支基于第四轮版本，未修改本文件）。 |
| `test-t1-03-uat-path.ps1` | T1-03 UAT 路径安全专项测试（第六轮 128 项）：原 115 项全部保留；第六轮新增 F2 外部跟踪链接（真实 `sandbox\evil(Junction)->external` + `external\victim-link(Junction)->victim-target`，必须删除前 fail closed、外部 Canary 不变）、P4 递归删除部分失败 started/completed/partial 语义、F1 证据写入启动身份必需、P3 最终摘要写入守卫（Junction 替换/目录身份变化拒绝）与 B5 `<uat-root>` 占位检查；1 项 Symbolic Link 场景因权限限制明确记录 SKIP、不计 PASS。 |
| `probe-round6-red.ps1` | 第六轮可重复执行 Red 探针：`git archive e8205cae` 解压修复前基线并用 git blob SHA 校验后，在真实 Windows 文件系统对象上复现 F1 越界写入/覆盖 Canary、F2 穿过未跟踪 Junction 删除外部链接、P4 部分删除语义失真；输出机器可读 JSON + 脱敏原始命令输出；仅使用虚构文件与专用测试目录。 |
| `T1-04UatPath.ps1` | **T1-04 路径安全扩展（第六轮 R2-01/R2-02 + R6-02）**：复用 T1-03 原生句柄与信任锚；额外校验数据库文件自身、父目录/全部祖先、SQLite sidecar、UAT 根目录、卷身份、最终路径；证据目录固定为 `<uat-root>\evidence`；新增安全创建目标校验（`Assert-T104UatPlannedDirectory` / `Assert-T104UatPlannedDatabaseFile` / `Assert-T104UatPlannedEvidenceDirectory` / `Assert-T104UatEvidenceFileWithinUatRoot`）、正式目录只读身份快照与目录身份摘要；R6-02 新增 `Get-T104UatEntryState` / `Get-T104UatReparseKind`，用原生句柄区分 absent / 普通目录 / 文件 / Junction / Symbolic Link / 其他 reparse point，不依赖 `Test-Path`。只读校验，不创建/删除文件。 |
| `guard-t1-04-path.ps1` | 上述模块的 CLI 守卫：`test-root`（测试根信任锚）/ `uat-root` / `uat-root-target` / `database` / `database-target` / `evidence-dir` / `evidence-dir-target` / `evidence-file` / `screenshot-file` / `formal-root-status`；stdout 只输出结构化 JSON（含身份摘要与 targetExists/planned），失败退出码 3，供 Python 在创建目录、连接 SQLite、写文件前调用。`evidence-file` 仍只接受 JSON。`screenshot-file` 只接受隔离目录下尚不存在的直接 `.png` 子文件。 |
| `guard-t1-04-cleanup.ps1` | **第六轮新增** fail-closed 清理守卫 CLI：清理前复验测试根信任锚与沙箱身份（卷序列号 + 文件 ID + 最终路径），逐个删除并复验跟踪链接、扫描未预期重解析点、再次复验身份；任一项不满足即拒绝删除并保留现场，退出码 3。复用 T1-03 `Invoke-T103FailClosedSandboxCleanup`。 |
| `t1_04_path_guard.py` | Python 适配层：调用 PowerShell 原生守卫与 fail-closed 清理；进程失败/超时/JSON 无法解析/缺少 `ok=true` 全部 fail-closed，抛 `PathGuardError`。 |
| `t1_04_path_test_support.py` | **第六轮新增** 路径安全专项测试支持代码：信任锚/目录创建前后守卫/Junction 创建与删除/Canary 快照/证据目标/沙箱注册表，全部委托原生守卫。 |
| `test-t1-04-path.py` | **第六轮重写** Windows 真实 Junction/重解析点专项（**58 项 / 0 FAIL / 1 SKIP**）：任何创建前验证测试根信任锚；测试根被 Junction 重定向/祖先 Junction、UAT 根/数据库目录/证据目录被替换、清理前身份变化、守卫执行失败不创建/不连接/不写入/不删除、外部 Canary 前后一致；证据写入固定 `<UAT根>\evidence\<file>.json` 且写入前后守卫；文件符号链接无权限时显式 SKIP。 |
| `test-t1-04-migration-path.py` | **第六轮新增** Migration Fixture 路径安全专项（**31 项 / 0 FAIL**）：fixture setup/probe 正常路径与父目录 Junction/文件重解析点/守卫执行失败；真实 PowerShell 迁移脚本拒绝输出目录祖先 Junction、测试根外/正式目录路径；清理身份变化拒绝删除；外部 Canary 不变。 |
| `T1-04MigrationCleanup.ps1` | **R6-02 Migration 清理核心**：清理入口先由原生句柄识别 absent / 普通目录 / 文件 / Junction / Symbolic Link / 其他 reparse point；悬空 Junction 返回 `danglingJunction` 并 fail-closed；`Test-Path` 只作为交叉检查；只有普通目录且身份记录、UAT 根身份全部复验通过才调用 T1-03 fail-closed 递归清理；清理后再次原生确认入口消失；不删除 UAT 根与 evidence。 |
| `test-t1-04-migration-cleanup.ps1` | **R6-02 真实 Windows 故障注入测试**：信任锚后创建唯一测试根；真实普通目录清理、已不存在、真实悬空 Junction、真实存活 Junction、文件入口、缺失身份记录、Symbolic Link（无权限时显式 SKIP）与 reparse tag 分类；Canary 前后 SHA-256 一致；不访问正式目录。 |
| `verify-t1-04-migration-failure.ps1` | **Release migration 失败回滚专项（第六轮 R2-02 原生守卫化 + R6-02 清理原生识别）**：信任锚 → 规划期 UAT 根/数据库目标/证据目录守卫 → 创建后身份复验 → 复制 EXE/启动 Release 前复验 → 真实 schema 3 + 真实 0004 同名冲突索引 → 原生启动失败对话框、非零退出码、回滚后 user_version=3、无新表/version 4、历史数据不变；清理只删除 `migration-failure-uat` 子目录，委托 `T1-04MigrationCleanup.ps1` 做原生入口识别与 fail-closed 身份复验；`t1-04-migration-fixture.py` 在 SQLite 连接前执行原生守卫；支持 `-EvidencePath` 写入受守卫证据 JSON。 |
| `verify-t1-04-ui.ps1` | **T1-04 真实 Release UI/IPC/原子回滚/持久化端到端编排**：启动 Release → 多项目 E2E 主检查（107 项）→ 最小窗口 860×640（11 项，含真实关闭按钮）→ 关闭 → 原生路径守卫后数据库只读探针 → 关闭时向 UAT 数据库安装真实 SQLite trigger 制造第二条副本插入失败 → 重新启动验证整批回滚且无残留（13 项）→ 移除 trigger → 再次启动验证 14 条记录/创建组持久化并再批量创建（15 项）→ 关闭 → 最终探针（62 项数据库检查）。故障注入只作用于 D 盘独立 UAT 数据库，不进入正式数据目录。 |
| `inspect-t1-04-ui.mjs` | T1-04 主 UI/IPC 检查（由编排脚本调用）：应用壳/导航不变、多项目选择对话框、两项目/三项目真实 UI 批量创建、T1-03 回归、真实 IPC 响应异常后的 requestId 幂等重试、重复提交保护与提交中锁定、归档竞态整批失败、绕过 UI 直接 IPC、Bridge 严格契约违规、创建成功但刷新失败三态、CSP 实际采集/异常/截图。待安排行数只统计 `article[data-work-item-id]`，不把查看/编辑对话框算进列表。最小窗口、故障重启和持久化冷重启脚本使用同一选择器。 |
| `inspect-m1-01-ui.mjs` | M1-01 待安排查看/编辑：Debug 进程需设置 `WORKMANAGER_TEST_PORTABLE_ROOT` 与 WebView2 远程调试端口。第一轮检查单条与多项目副本的字段、保存后列表刷新、空标题提示保留输入，以及直接 IPC 拒绝无效更新。`--restart` 在同一数据库上读回已保存值。两轮分别写入 `m1-01-ui.json` 与 `m1-01-ui-restart.json`。写 PNG 前用 `screenshot-file` 守卫确认隔离目录和目标文件，并独占创建，拒绝已有目标。 |
| `inspect-m1-02-ui.mjs` | M1-02 状态动作与历史（真实界面 + IPC）：第一轮在「进行中」筛选找到隔离数据进行中的虚构事项，用 WebView 内故障注入只让动作后的 `list_work_item_history` 失败，验证详情立即显示「已放弃」、原筛选移除事项、旧按钮消失、历史区域明确提示状态已保存并可「重读历史」；重读成功后只有一条放弃历史，再在「已放弃」筛选找到它并恢复为待安排，确认回到「待安排」。`--restart` 验证重启后事项仍在、放弃+恢复两条历史可读，编辑字段不改状态，明确完成，在「已完成」筛选仍能找到并查看三条历史，非法动作/非法筛选被 Core 拒绝，多项目批量副本流转后重试原请求仍返回原批次和原 ID。`--final-restart` 再次重启验证完成状态、三条历史和批量重试持久化。写 PNG 前用 `screenshot-file` 守卫确认隔离目录和目标文件，并独占创建，拒绝已有目标。 |
| `seed-m1-02-in-progress.py` | M1-02 隔离测试夹具：只向 `D:\WorkManager-test-data` 下 schema 15（当前迁移版本）的既有 UAT 数据库插入一条进行中的虚构工作事项（界面没有把事项放进进行中的入口，属 M2 前的测试夹具）。连接 SQLite 前把原始绝对路径交给现有 `database` 原生守卫，校验测试根、数据库父目录、数据库文件和已存在的 sidecar；随后用 SQLite `mode=rw` 打开，不自动创建缺失数据库。 |
| `inspect-m1-03-ui.mjs` | M1-03 轻量子任务（真实 Debug 界面 + IPC + SQLite）：**运行前要求输出目录已存在并通过原生路径守卫，脚本不创建输出目录**。第一轮先验证 schema 7 旧事项升级到 15 后仍可打开、字段与两条历史可读；A1 在详情内新增两条子任务、勾选/取消、删除并核对完成情况，另用同批两份副本传错父事项 ID 验证勾选/删除被拒绝且两份副本读回不变；A2 全部勾选后父事项仍为待安排且历史不新增，多项目副本子任务互相隔离；A3 组字期间回车不新增、选词完成后普通回车只新增一条中文子任务；A4 同一事项编辑字段、放弃、恢复并核对历史顺序。`--restart` 验证子任务、勾选状态、完成情况、字段、历史与副本独立性持久化。写 PNG 前用 `screenshot-file` 守卫确认隔离目录和目标文件，并独占创建。 |
| `seed-m1-03-schema7.py` | M1-03 升级夹具：在隔离 UAT 根目录创建真实 schema 7 数据库（执行现有 0001～0007 SQL），写入虚构项目、一条带放弃+恢复历史的旧工作事项和两条多项目批量副本；创建前后调用原生路径守卫，目标已存在时拒绝覆盖。 |
| `test-m1-02-seed-guard.py` | M1-02 seed 夹具路径守卫定向测试：合规隔离库可插入虚构事项；测试根外目标、数据库父目录 Junction、`-wal` sidecar Junction、缺失数据库、相对路径均在写入前拒绝；拒绝前后无新增文件或记录；目录符号链接因本机无权限显式 SKIP，不伪造 PASS。 |
| `inspect-t1-04-min-window.mjs` | T1-04 最小窗口检查：等待窗口尺寸变化真实传播到 WebView2 布局；待安排列表无横向溢出、多项目选择对话框完整可见；最后点击真实关闭按钮（进程退出由编排脚本验证）。 |
| `inspect-t1-04-fault.mjs` | T1-04 原子回滚证据：UAT 数据库已安装真实 SQLite trigger（项目 C 的第二条工作副本插入真实 ABORT），通过真实 UI 批量创建 A+C 必须整批失败、UI 显示数据库错误、标题/选择保留、无部分记录。 |
| `inspect-t1-04-persistence.mjs` | T1-04 重启持久化：同一 UAT 目录重启后 14 条记录与创建组持久化、归档历史关联保留、选择器只含未归档项目；重启后再批量创建 A+B（16 工作 / 6 组 / 13 成员）；最后真实关闭。 |
| `probe-t1-04-db.py` | T1-04 数据库只读探针：schema/完整性/schema_migrations、创建组与成员关系行数、组成员数量分布、孤儿成员、多组工作事项、外键违规；不输出标题/项目名称/绝对路径；不修改任何数据；先经原生路径守卫。 |
| `control-t1-04-fault.py` | T1-04 UAT 故障注入控制器：仅在 `D:\WorkManager-test-data\` 下独立 UAT 安装/移除测试 trigger；先经原生路径守卫，拒绝正式目录；不进入产品代码、不是生产故障开关。 |
| `seed-m2-schema8.py` | **M2 阶段联测夹具**：在 `D:\WorkManager-test-data\` 下新建隔离数据根目录，按仓库真实 migration 0001～0008 创建 schema 8 SQLite，写入虚构 2 项目 / 7 工作事项（含完成→放弃→恢复历史、多项目批量副本）/ 2 子任务 / 1 创建组 2 成员；创建目录与连接 SQLite 前后走原生路径守卫，目标已存在拒绝覆盖。Debug 应用启动时执行 0009～0015 migration 升级到 schema 15（A10 基线）。 |
| `probe-m2-db.py` | **M2 只读数据库探针**：支持 schema 8/15；输出 user_version、integrity_check、journal_mode、schema_migrations、work_items 生命周期分布、pinned_rank（仅 ID+rank）、daily_plans/daily_plan_items 每日顺序（含每条计划行的 `restore_watermark`、按当前代码规则计算的 `active` 与每天 `active_item_ids`，用于区分活跃计划与恢复后保留的历史快照行）、focus_state 单行与当前工作、focus_switch_events 事件/待补充/已解决计数、work_logs write_order 顺序、subtasks/创建组计数、foreign_key_check；不输出标题/项目名/描述/正文/绝对路径；连接前经原生守卫。 |
| `inspect-m2-ui.mjs` | **M2 Debug 真实 UI/IPC 检查**（由编排脚本调用）：首轮 `--upgrade` 校验 schema 8→15 升级与既有事项/历史/子任务/批量副本；A1 多日期计划（含今日订单、未来 7 天/全局优先级行真实「安排日期」入口与合成拖动）、A2 置顶排序、A3 取消置顶/完成清置顶、A4 自动排序与截止日期不影响顺序、A5 开始/切换/跳过、A6 待跟进补录与两条进度追加、A7 四页面真实数据与当前工作不重复、A9 标题栏普通窗口（真实点击最大化/还原/最小化）；审计修复轮 A13 恢复后只激活本次选择日期、A14 延迟旧读取不覆盖当前工作 + 过期跳过被拒、A15 完成/放弃后从待跟进补录；独立复核轮新增 A16 两次恢复同时间/时钟回拨后只显示新安排、A17 跨页旧快照与写结果时序；`--restart` 验证 A8 持久化并在最后真实点击关闭。写 JSON/PNG 前经 evidence-file/screenshot-file 原生守卫。 |
| `inspect-m2-min-window.mjs` | **M2 最小窗口 860×640 检查**：标题栏三按钮完整可见/尺寸≥40×28/elementFromPoint 可点、标题字号≥18px、四页面无横向溢出且按钮不裁切、记录进度对话框在视口内（860×640 下内容高于 90vh 时提交按钮需滚动，记录为观察项）；截图 min-window-titlebar/page.png；最后真实点击关闭。 |
| `patch-m2-restore-time.py` | **M2 恢复排期时钟定向夹具（仅测试）**：连接 SQLite 前经现有 database 原生守卫；只把指定虚构事项最后一次 restored 历史的 occurred_at 改成与第一次相同（same）或早于第一次 1 小时（rollback），不改 write_order、计划行或状态；用于证明活跃计划判定不依赖系统时钟。成功输出一行 JSON，守卫拒绝退出码 3，夹具状态失败退出码 2。 |
| `close-m2-window.mjs` | 编排脚本 CDP 兜底：普通窗口关闭消息无效时才使用。点击前必须核对页面仍是应用页、`get_database_health` 的 `runtimeMode === 'debug-test'` 且 `dataRoot`/`databasePath` 与本轮 UAT 隔离目录逐字一致；身份不匹配返回 3 且绝不点击，CDP/按钮不可用返回 2，`--verify-only` 只核对身份；页面临时 about:blank 时只在该模式导航回应用入口。 |
| `test-m2-close-target.ps1` | **关闭兜底隔离专项验收**：启动两个独立虚构 Debug 实例（不同 `WORKMANAGER_TEST_PORTABLE_ROOT` 与 CDP 端口），覆盖“正确端口 + 错误隔离库身份 → helper 拒绝、实例不被关闭”和“正确目标 → 真实退出码 0”。创建目录/复制 EXE/启动实例前复用 `guard-t1-04-path.ps1` 校验 `-OutputDir`（test-root + uat-root-target），创建后记录卷序列号/文件 ID/最终路径/身份摘要，启动前与递归清理前再复验；越界或父级目录联接在任何写入或启动前拒绝，身份不一致时停止清理并保留现场。只清理本次自建的 `D:\WorkManager-test-data\m2-close-target-*` 目录，输出 PASS/FAIL 汇总，退出码 0/1。 |
| `test-m2-close-target-guard.ps1` | **关闭专项 OutputDir 负向验收**：在专用测试根下创建真实 Junction 作为自定义 `-OutputDir` 的父级，调用 `test-m2-close-target.ps1`，断言其在创建目录/复制 EXE/启动实例之前 fail-closed：子进程退出码 1、输出 `FAIL setup.outputDirPlannedPathGuard` 与 `SETUP_GUARD_REJECTED`、OutputDir 与 Junction 真实目标均无写入、无 instance 目录与沙箱进程；只清理本次沙箱。 |
| `verify-m2-ui.ps1` | **M2 Debug UI/数据库端到端编排**：默认用 `seed-m2-schema8.py` 建 schema 8 基线并启动前探针 → 启动 Debug（`WORKMANAGER_TEST_PORTABLE_ROOT` + CDP 端口）→ 首轮 `inspect-m2-ui.mjs --upgrade` → Win32 IsIconic 断言最小化并还原 → `-MinWindow` 下 SetWindowPos 860×640 + 最小窗口脚本（真实关闭）→ schema 15 探针 → 重启 `--restart`（关闭隐藏 + 明确退出）→ 再探针 → 汇总 `<UatRoot>\evidence\m2-ui-orchestration.json` 与 `<UatRoot>\evidence\run-summary.json`；两者 `exePath`/`exe.path`：仓库内 EXE 写仓库相对路径（如 `target/debug/workmanager.exe`），仓库外自定义 EXE 写 `<external-exe>`（不写机器绝对路径；SHA-256/size/mtime/真实结果保留）；`run-summary.json` 的 `command` 同样脱敏 EXE 参数。关闭兜底只操作本轮隔离实例。期望状态经 `m2-expected.json` 交叉核对，退出码 0/1/2。**当前 schema 期望为 15，并已在 2026-12-14 复跑通过。** |
| `seed-m3.py` | **M3 阶段联测种子**：只接受 `D:\WorkManager-test-data` 下已存在、schema 15、业务表为空的隔离数据库；写入虚构项目 / 两个事项 / 2026-12-04 计划 / 上班时间 09:00；`mode=rw` 打开，不创建缺失数据库，不删除数据库文件。 |
| `probe-m3-db.py` | **M3 只读数据库探针**：输出 schema 15、完整性、migration 名称、到岗记录、复盘状态/条目结果、工作事项状态、历史事件、进度记录日期与长度、设置、提醒状态和日历计数；不输出标题/正文/SQL 参数。 |
| `verify-m3-ui.ps1` | **M3 Debug 阶段联测编排**：隔离数据根目录 + 可控时钟 + CDP；先完成只读原生路径/用例根新旧/Debug 系统配置预检，再创建目录、复制 EXE、写正式配置哨兵；预检失败终端-only，运行失败只清理本轮归属资源 → 首次启动建库并 seed → 09:00 到岗/启动补发/5 分钟节奏 → 挂起进程模拟睡眠恢复 → 逐项复盘 + 补录 → 关闭隐藏/后台提醒重显 → 重启续接/完成 → 设置页 Toast/开机启动/工作日历 → 篡改启动项并重启验证路径修复 → 清理 → 18:29/18:31 截止与「昨天没有工作」；输出现行 `m3-e2e-summary.json`（82 项）与阶段证据。R8 起预检拒绝原因输出 `M3_E2E_FAIL_CLOSED_CODE`、`M3_TEST_FAIL_CLOSED=PASS`、`M3_TEST_CONFIG_ISOLATION=PASS`，阶段成功输出 `M3_TEST_STAGE=PASS stage=...`，时钟拒绝编排输出 `M3_TEST_CLOCK_HALTED=PASS`。 |
| `inspect-m3-ui.mjs` | **M3 CDP 检查器**：阶段 `first` / `short-resume` / `resume` / `tray-reminder` / `restart` / `settings-cleanup` / `cutoff` / `empty-review` / `empty-review-restart` / `calendar-partial` / `calendar-resume` / `toast-smoke`；写证据/截图前复用原生守卫，启动后核对本轮 Debug 身份；写时钟前绑定本轮 `<uat-root>\clock.txt` 并拒绝重解析点/硬链接；通过真实 DOM 操作检查复盘、到岗、提醒、托盘隐藏、设置和日历，并截图写 JSON。R8 起 `settings-cleanup` 必须等 `get_app_settings` 异步数据落地（autostart 可用、无“读取中…”）后再读取清理前状态，10s 超时明确失败。 |
| `M3VerifyCommon.ps1` | M3 脚本公共库：预检/用例根新旧/时钟写入/原生路径守卫/实例身份/正式配置哨兵/按本轮安装 ID 清理，M3 UI 与 Toast 共用。R8 起实例身份不匹配通过异常 `Data['M3IdentityMismatch']` 识别，不再匹配中文异常文本。 |
| `m3-clock.mjs` | M3 时钟写入守卫：首次独占创建，后续校验路径/重解析点/硬链接数/打开后文件身份；R7 起对部分写入循环写完整、每次校验进度并 `fsync`，所有 I/O 异常统一为 `ClockRejectedError`。 |
| `m3-clock.test.mjs` | **R7 时钟写入回归**：真实部分写入、零字节进度、CLI 不输出成功标记、`open/write/fsync/close/ftruncate/fstat` EIO 注入；`node --test` **16 项**，不新增测试框架依赖。R8 新增后续更新 `fstatSync` EIO：拒绝后不执行 `ftruncateSync`/`writeSync`、原内容不变、描述符关闭、替身全部恢复。 |
| `request-app-exit.mjs` | 通过真实 `quit_app` IPC 验证“明确退出后进程结束”；调用前核对 dataRoot/databasePath 与本轮 UAT 一致。 |
| `test-m3-isolation.ps1` | M3 联测隔离专项（97 项，R7/R8）：真实 Junction 根目录、旧目录（旧 DB/汇总/时钟）必须 fail-closed 且内容不变；已有 Debug 自启/Toast 使用隔离测试键与替身且拒绝后原值保留、只输出终端汇总，夹具哨兵只撤回仍属于本轮的值；配置命名空间预检；本轮系统资源故障清理（先证明已创建再注入失败）；清理归属当前安装优先、旧标记仅作辅助证据；其他用例时钟、重解析点、硬链接目标拒绝且不写入，检查器拒绝后编排停止后续写入；R7 新增时钟部分写入/零字节/EIO 回归、只读时钟 UI 拒绝、Toast 冲突阶段时钟拒绝；同一 EXE 的对照实例全程存活。R8 起跨进程断言只匹配 ASCII 标记/错误码，不再匹配中文输出；预期拒绝场景断言 `M3_TEST_CONFIG_ISOLATION`/`M3_TEST_CLOCK_HALTED`/`M3_TEST_STAGE`/`TOAST_STAGE` 标记。 |
| `verify-m3-toast.ps1` | **M3 Toast 授权专项**：先做只读预检，再隔离 Debug 实例中检查默认关闭、披露路径/用途、开启创建快捷方式并发送测试通知、关闭清理；输出 `m3-toast-summary.json`（32 项）。 |

## 用法

```powershell
# 成功路径 + 异常路径（默认使用仓库相对路径的 Release EXE）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-release-portable.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-release-faults.ps1

# 自定义 EXE / 输出目录（输出目录必须在 D 盘）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-release-portable.ps1 `
    -ExePath D:\path\to\workmanager.exe `
    -OutputDir D:\WorkManager-test-data\release-verify-manual
```

UI/IPC 检查需要先以远程调试参数启动 Release 进程：

```powershell
$appDir = 'D:\WorkManager-test-data\ui-check\app'
New-Item -ItemType Directory -Path $appDir -Force | Out-Null
Copy-Item target\release\workmanager.exe (Join-Path $appDir 'WorkManager.exe') -Force
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9333'
$process = Start-Process -FilePath (Join-Path $appDir 'WorkManager.exe') -WorkingDirectory $appDir -PassThru
node scripts\verify\inspect-release-ui.mjs 9333 D:\WorkManager-test-data\ui-check\evidence
$null = $process.CloseMainWindow(); $process.WaitForExit(20000)
```

T1-02 / T1-04 完整 Release UI/IPC 验证（一条命令编排，包含截图、最小窗口与关闭按钮退出检查）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-t1-02-ui.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-t1-04-ui.ps1
# 也可指定：-ExePath <path> -OutputDir D:\WorkManager-test-data\t1-04-ui-manual -Port 9355
# T1-04 后续实例使用 Port+1 / Port+2（默认 9356 / 9357）作为远程调试端口。
# -OutputDir 必须是专用测试根目录 D:\WorkManager-test-data\ 下的新目录/空目录；
# 已存在的非空目录、含数据库目录、正式目录、根目录外路径都会被拒绝（退出码 2）。
```

M2 每日工作管理完整 Debug UI/IPC/数据库/重启验证（默认生成新 UAT 目录与 schema 8 基线，包含最小窗口与标题栏检查）：

```powershell
# 前置：npm run tauri -- build --debug --no-bundle 生成 target\debug\workmanager.exe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow
# 可选：-ExePath <debug exe> -OutputDir D:\WorkManager-test-data\m2-ui-manual -Port 9360
```

M3 每日复盘与提醒完整 Debug 阶段联测（自动创建隔离目录、首次启动建库并 seed、可控时钟与睡眠/重启模拟；约 10～15 分钟）：

```powershell
# 前置：npm run tauri -- build --debug --no-bundle 生成 target\debug\workmanager.exe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-ui.ps1
# 可选：-Exe <debug exe> -Root D:\WorkManager-test-data\m3-e2e-manual
# Toast 授权专项（默认关闭 → 披露 → 开启/测试通知 → 关闭清理）：
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-toast.ps1
```

说明：Windows PowerShell 5.1 读取无 BOM 的 UTF-8 脚本时可能误解析中文；本目录新增/修改的 `.ps1` 均以 UTF-8 with BOM 保存（修改后必须保留 BOM，否则 PowerShell 5.1 会按本地代码页解码并破坏脚本结构）。

## Design Token 静态检查（P2-01 门禁）

`src/lib/ui/tokens.css` 是颜色的唯一来源；Feature 页面、通用 UI 组件和相关 UI CSS 不得散落原始颜色。

| 命令 | 用途 |
|---|---|
| `node scripts/quality/check-design-tokens.mjs` | 扫描 `src/**/*.svelte` 的 `<style>` 块与静态内联 `style="..."`、`src/**/*.css`（中央 Token 文件除外），识别 HEX/RGB/RGBA/HSL/HSLA 原始颜色；发现违规则退出码 1，检查无法执行退出码 2。不允许忽略整个 Feature/UI 目录。 |
| `node --test scripts/quality/design-tokens.test.mjs` | 静态检查自身的正反向测试：违规 HEX/RGB/RGBA/HSL 必须失败、使用 Token 必须通过、Token 定义文件不得误报、目录不得整体豁免、真实仓库必须通过。 |
| `node --test scripts/quality/work-item-bridge.test.mjs` | 工作事项 Bridge 运行时严格契约测试（**49 项**，原 35 项全部保留；R6-01 新增 Unicode `White_Space` 场景；M1-01 补正改为查看/保存接受全部合法生命周期状态，批量重试接受已保存的标题和项目）：完整 11 字段 DTO、五个可空字段 NULL/合法值（含 `workLink`）、缺字段、数字/可空字段类型错误、创建与待安排列表仍只接受 pending、未知字段、列表语义一致性、批量响应请求上下文/数量/ID 唯一/全部 pending、非法请求项目列表与非法 requestId；拒绝时抛 `ipc-contract-violation`。直接加载 `src/lib/bridge/workItemValidation.ts` 与 `contracts/workItemTitle.ts`，不新增前端测试框架依赖。 |
| `node --test scripts/quality/work-item-title-cross-contract.test.mjs` | **R6-01 真实 Rust / Bridge 交叉契约**：Node 把原始标题传给 Rust 集成执行器，由真实 `WorkItemService::create_copies` + SQLite 保存/读回；Node 再将 Rust 实际返回交给 Bridge 解析。10 个标题场景，同一 requestId 重试返回原批次。 |
| `npm run check` | 依次执行 `svelte-check`、工作事项 Bridge 契约测试、R6-01 交叉契约测试、Design Token 静态检查与上述正反向测试；任一失败则质量门禁失败。 |

可选参数：`--root <repoRoot>` 指定扫描根目录，`--report <file>` 输出机器可读 JSON（`filesScanned`、`scannedFiles`、`violations`、`pass`）。检查结论与截图证据见 `docs/testing/reports/T1-02-AUDIT-FIX-assets/`。

退出码约定：`0` = 全部检查通过（允许 WARN/INFO）；`1` = 存在 FAIL；`2` = 前置条件不满足
（EXE 不存在、python 不可用、输出目录非法）。脚本不会伪造 PASS：无法执行的检查会
如实记录为 FAIL/INFO，并保留可复核证据。

## 当前验证结果

本分支为 M0-04 整合分支（T1-03 `dde939e` + T1-04 `ed414cb`）。以下先记录整合分支自身的验证结果，再保留 T1-04 第五轮和 T1-03 第六轮的历史记录。历史记录描述的是各自分支当时的 Release 产物，不是整合分支的产物；该历史批次的 schema 版本期望为 **4**，当前脚本期望为 **15**（0001 foundation ～ 0015_focus_events_independent_retention）。

### M2 独立审计修复联测（2026-12-04）

审计基线 `5f8e91c`；修复产品代码 `ed29cf6`、验证脚本与 E2E `08885ee`。新 Debug EXE `target\debug\workmanager.exe`，16,771,072 字节、SHA-256 `FA33D9000AA0A6E0DB959DB23B892C59425D39AD9EDC696529B81600B59610FC`。

| 命令 | 退出码 | 结果 |
|---|---|---|
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow` | 0 | `M2_DEBUG_UI_E2E=PASS`：首轮 **266 PASS / 0 FAIL / 1 SKIP**（新增 A13 恢复排期 19 项、A14 旧读取/过期跳过 21 项、A15 终态补录 32 项）；最小窗口 37 PASS / 1 SKIP；重启轮 41 PASS；DB 探针 **75 PASS / 0 FAIL**；关闭退出码 0/0 |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m2-close-target.ps1` | 0 | **29 PASS / 0 FAIL**：正确端口+错误身份 → helper 3 且实例存活；正确身份 → helper 0 且真实退出码 0 |
| `python -X utf8 scripts/verify/test-m1-02-seed-guard.py` | 0 | 11 PASS / 1 SKIP（符号链接场景无权限，不计 PASS） |

证据：[run-summary.json](../../docs/testing/reports/M2-assets/e2e-20261204-080622/run-summary.json)、[m2-ui.json](../../docs/testing/reports/M2-assets/e2e-20261204-080622/evidence/m2-ui.json)、[m2-ui-restart.json](../../docs/testing/reports/M2-assets/e2e-20261204-080622/evidence/m2-ui-restart.json)、[m2-min-window.json](../../docs/testing/reports/M2-assets/e2e-20261204-080622/evidence/m2-min-window.json)、[m2-ui-orchestration.json](../../docs/testing/reports/M2-assets/e2e-20261204-080622/evidence/m2-ui-orchestration.json)、[截图目录](../../docs/testing/reports/M2-assets/e2e-20261204-080622/screenshots/)。两份汇总证据的 exe 路径均为仓库相对 `target/debug/workmanager.exe`；本轮为 Debug 端到端，未运行 Release。

### M2 每日工作管理 Debug 联测（开发自测基线 929d3ea，2026-12-04）

分支 `task/M2-daily-work-management`，HEAD `929d3ea`，Debug EXE 16,734,720 字节、SHA-256 `487F654A6032764C0B12B74BF2239037542E44ED6C95A69E62E4D9ADBDFB3FA2`。命令 `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1 -MinWindow`，退出码 **0**。

| 阶段 | 退出码 | 结果 |
|---|---|---|
| 首轮 UI（`inspect-m2-ui.mjs --upgrade`，含 A10 升级、A1～A7/A9） | 0 | **190 PASS / 0 FAIL / 1 SKIP**（最小化状态由 Win32 IsIconic 断言） |
| 最小窗口 860×640（`inspect-m2-min-window.mjs`） | 0 | **37 PASS / 0 FAIL / 1 SKIP**（视口 844×632；WorkLogDialog 内容高于 90vh 时提交按钮需滚动，记录为 UX 观察项） |
| 重启轮（`inspect-m2-ui.mjs --restart`，A8） | 0 | **41 PASS / 0 FAIL** |
| 数据库只读探针（升级前 schema 8、首轮后/重启后 schema 10） | 0 | **71 PASS / 0 FAIL**：migrations 1～10 名称、既有 7 事项/9 历史行/2 子任务/1 组 2 成员保留、pinned 顺序、focus 单行、今日/未来每日顺序、work_logs 追加顺序、待跟进已解决 |
| 关闭退出码（首轮最小窗口脚本真实关闭 / 重启轮真实关闭） | 0 / 0 | 进程真实退出码均为 0；`IsIconic=True`、最大化 1100→1920、还原 1100 |

证据：[run-summary.json](../../docs/testing/reports/M2-assets/e2e-20261204-001253/run-summary.json)、[m2-ui.json](../../docs/testing/reports/M2-assets/e2e-20261204-001253/evidence/m2-ui.json)、[m2-ui-restart.json](../../docs/testing/reports/M2-assets/e2e-20261204-001253/evidence/m2-ui-restart.json)、[m2-min-window.json](../../docs/testing/reports/M2-assets/e2e-20261204-001253/evidence/m2-min-window.json)、[m2-ui-orchestration.json](../../docs/testing/reports/M2-assets/e2e-20261204-001253/evidence/m2-ui-orchestration.json)、[截图目录](../../docs/testing/reports/M2-assets/e2e-20261204-001253/screenshots/)。说明：本轮为 Debug 端到端，未运行 Release。

### M1-03 轻量子任务（2026-12-03）

分支 `task/M1-03-subtasks`，开工基线 `4f5aa8a`，独立审计补正基线 `39ad529`，补正提交 `23077d8`（PR #19 尚未合并，本分支不发布 main PR 结论）。Debug 构建 `npm run tauri -- build --debug --no-bundle` 退出码 0。

| 脚本 | 退出结果 | 结果 |
|---|---|---|
| `inspect-m1-03-ui.mjs`（首轮，补正后） | 0 | **72/72 PASS**：schema 7 旧事项升级后可打开、字段与两条历史可读；A1 新增/勾选/取消/删除与完成情况；甲父 ID + 乙子任务 ID 的勾选/删除返回 `subtask-not-found` 且两份副本读回不变，正确父 ID 的勾选/取消/删除后端读回正确；A3 组字回车零后端新增、普通回车只新增一条中文标题；A2 全部勾选不改父状态、不写历史；A4 编辑字段、放弃、恢复，历史顺序 abandoned→restored；多项目副本子任务隔离 |
| `inspect-m1-03-ui.mjs --restart`（补正后） | 0 | **23/23 PASS**：重启后读回子任务、勾选状态、完成情况、字段、两条历史；旧事项仍可打开；副本 A 的子任务存在、副本 B 仍为空 |
| 路径前置拒绝（缺失参数 / 缺失目录 / 测试根外路径 / 测试根外既有目录） | 2 / 2 / 2 / 2 | 均在连接 CDP 和写入前 fail-closed；缺失和根外虚构目标运行后仍不存在 |
| `cargo test --workspace` | 0 | 212 passed / 0 failed / 2 ignored（ignored 不是 PASS） |
| `npm run check` / `npm run build` | 0 / 0 | svelte-check 0 errors 0 warnings；Bridge 55 项；Design Token 49 项 |

证据：[M1-03-REPORT.md](../../docs/testing/reports/M1-03-REPORT.md)、[m1-03-ui.json](../../docs/testing/reports/M1-03-assets/correction-20261203/evidence/m1-03-ui.json)、[m1-03-ui-restart.json](../../docs/testing/reports/M1-03-assets/correction-20261203/evidence/m1-03-ui-restart.json)。

### M0-04 整合分支（2026-12-01）

验证日 2026-12-01。Release EXE 10,464,768 字节，SHA-256 `DAABCEDC312935E5BCB7D2257C7CB9973EEB539965EBFC9898D7B4C3B5DB55D5`。完整命令、日志时间和未重跑项见 `docs/testing/reports/M0-04-REPORT.md`。

| 脚本 | 退出结果 | 结果 |
|---|---|---|
| `test-t1-04-path.py` | 汇总 failed=0 | **58 / 0 FAIL / 1 SKIP**。日志 15:55:24，晚于脚本 15:39:29 的四项清理断言 |
| `verify-t1-04-ui.ps1` | 脚本打印 PASS | 主 UI **107/107**；最小窗口 **11/11**；原子回滚 **13/13**；持久化 **15/15**；数据库探针 **62/62**；三次关闭退出码 0 |
| `verify-release-faults.ps1` | 0 | TOTAL=73 PASS=64 FAIL=0 WARN=0 INFO=9 |
| `verify-t1-02-ui.ps1` | 脚本打印 PASS | 主 UI **73/73**；最小窗口 **12/12**；关闭退出码 0 |
| `verify-release-portable.ps1` | 0（核对既有 summary，本次未重跑） | TOTAL=106 PASS=90 FAIL=0 WARN=1 INFO=15 |
| `test-t1-03-uat-path.ps1` | 0（15:38 日志） | **128 / FAILED=0 / SKIPPED=1** |
| `test-t1-04-migration-path.py` | 汇总 failed=0 | **31 / 0 FAIL / 0 SKIP** |

`cargo test --workspace` 沿用本轮已确认的 183 passed / 0 failed / 2 ignored；ignored 不是 PASS。`npm run check` 与 `npm run build` 沿用本轮已确认的通过结果。migration cleanup 的 8/0/1 与 migration failure rollback 的 PASS 本次未重跑。未创建 PR，未合并 PR #8。

### T1-04（2026-11-24 第五轮开发自测记录；后续第六轮独立审计通过，2026-11-30 用户验收通过）

Release 产物（T1-04 分支当时构建）：`target\release\workmanager.exe`，**10,457,600 字节**，
SHA-256 `0bbe1dc43f59644e51126aeb277abd98cb124e506f69f25d35ef767010ab4166`。

| 脚本 | 退出码 | 结果 |
|---|---|---|
| `verify-t1-04-ui.ps1`（UAT `<uat-root>`） | 0 | 主 UI/IPC **107/107**；最小窗口 **11/11**；真实 SQLite trigger 原子回滚 **13/13**；重启持久化 **15/15**；数据库只读探针 **62/62**；三次真实关闭退出码 **0/0/0**；CSP 实际采集 0；未捕获异常 0 |
| `test-t1-04-path.py`（真实 Junction） | 0 | 9 PASS / 0 FAIL / 1 SKIP（文件符号链接权限不足，显式记录） |
| Release migration failure（真实 schema 3 + 0004 索引冲突） | 1（预期失败） | 原生“WorkManager 启动失败”对话框；回滚后 user_version=3、无新表/version 4、历史数据不变；验证脚本判定 PASS/退出码 0 |
| `verify-release-portable.ps1`（继承回归） | 0 | TOTAL=106 PASS=90 FAIL=0 WARN=1（保留既有 WARN） INFO=15 |
| `verify-release-faults.ps1`（继承回归） | 0 | TOTAL=73 PASS=64 FAIL=0 WARN=0 INFO=9 |
| `verify-t1-02-ui.ps1`（继承回归） | 0 | 主 UI/IPC **73/73**；最小窗口 **12/12**；关闭按钮后进程退出码 0；CSP 0；页面异常 0 |
| `scripts/quality/work-item-bridge.test.mjs` | 0 | **27/27** Bridge 严格契约测试通过（R6-01 后扩展为 48 项，见上表） |
| `scripts/quality/check-design-tokens.mjs` | 0 | 0 违规（22 文件，由 `npm run check` 执行） |
| `scripts/quality/design-tokens.test.mjs` | 0 | 49/49 正反向测试通过 |

数据库探针：主检查后 14 工作 / 5 创建组 / 11 成员；故障回滚后完全一致；重启并再次批量创建后 16 / 6 / 13；schema 4、完整性 ok、外键 0 违规。真实 IPC 响应异常后同 requestId 重试仍为 1 个创建组 / 2 个副本 / 2 条成员关系。

### T1-03（2026-11-27 第六轮 P1–P4/B1–B5 定向补正后的开发自测记录；独立审计由用户明确豁免，2026-11-27 用户验收通过）

该轮 Release 产物为 T1-03 分支构建（10,352,128 字节，SHA-256 `f46c9b0cb3c9d094475cab6abd8276276126f2ea0d2e5b38b6d6a4fbf92b2b68`；工作区原有二进制为 schema 4/T1-04 构建，与 T1-03 schema 3 不符）。下表为该分支当时的结果，schema 期望为 3：

| 脚本 | 退出码 | 结果 |
|---|---|---|
| `verify-t1-03-ui.ps1`（UAT `t1-03-ui-r6f-20261127-071753`） | 0 | 主 UI/IPC **84/84**；最小窗口 **12/12**；重启持久化 **17/17**；数据库探针 **25/25**；两次真实关闭退出码 **0/0**；CSP 0；未捕获异常 0；最终摘要 `PASS summary.writeGuard`。共 5 次真实尝试，1 次并发负载渲染超时 + 2 次窗口尺寸时序竞态如实记录、不计入通过；验证脚本有限重试加固后连续 2 次 PASS |
| `test-t1-03-uat-path.ps1`（第六轮 `evidence/round6-remediation/green/`） | 0 | UAT 路径安全 **128 项：FAILED=0、SKIPPED=1**（原 115 项全部保留；第六轮 12 项目标检查 + 汇总自校验全部通过；Symbolic Link 因权限限制 SKIP、不计 PASS）；主套件清理 SAFE（15 步、无遗留） |
| `probe-round6-red.ps1`（修复前基线 e8205ca） | 0 | `R6_RED_PROBE=PASS`、`redConfirmed=true`：F1 越界写入/覆盖 Canary、F2 穿过 Junction 删除外部链接、P4 部分删除语义失真全部真实复现；Red 证据与 Green 证据分开保存 |
| `verify-t1-02-ui.ps1`（继承回归） | 0 | 主 UI/IPC **73/73**；最小窗口 **12/12**；关闭按钮后进程退出码 0；CSP 0；页面异常 0（首次执行环境性失败，无并发负载重跑通过） |
| `verify-release-portable.ps1`（继承回归） | 0 | TOTAL=106 PASS=90 FAIL=0 **WARN=1（保留既有 WARN）** INFO=15 |
| `verify-release-faults.ps1`（继承回归） | 0 | TOTAL=73 PASS=64 FAIL=0 WARN=0 INFO=9 |
| `scripts/quality/check-design-tokens.mjs` | 0 | 0 违规（22 文件，由 `npm run check` 执行） |
| `scripts/quality/design-tokens.test.mjs` | 0 | 49/49 正反向测试通过 |
| `scripts/quality/work-item-bridge.test.mjs` | 0 | 17/17 工作事项 Bridge 严格契约测试通过 |

说明：应用会在数据库目录保留跨进程初始化锁文件 `.work.db.init.lock`（仅 PID/时间戳诊断），异常路径检查允许该文件存在；`.work.db.init-*` 临时数据库仍必须为空。

T1-03 的截图、脱敏 JSON 证据与脱敏说明见 `docs/testing/reports/T1-03-assets/`（第四轮证据位于 `evidence/round4/`，不覆盖第三轮证据）；原始命令日志按 P2-01 要求不进入仓库。详细结果与遗留风险见 `docs/testing/reports/T1-03-REPORT.md`。T1-04 的截图、脱敏 JSON 证据见 `docs/testing/reports/T1-04-assets/`；T1-02 历史证据保留在 `docs/testing/reports/T1-02-assets/` 与 `docs/testing/reports/T1-02-AUDIT-FIX-assets/`。

### 2026-12-15 A13 收口与 schema 文案修正

- 管理员 ProcMon 4.21 已在最终 Release 隔离副本上完成 A13 逐进程文件写入审计（完整流程 47/47）；WorkManager 业务数据均在 D，C 盘实际写入为 WeType/NVIDIA 第三方运行时，WebView2 运行时继承系统 TEMP 的瞬态文件和 NTFS 元数据单列。证据见 [A13 收口说明](../../docs/testing/reports/M6-assets/final-20261215-02/a13-admin/README.md) 与 [M6 报告第 4.3 节](../../docs/testing/reports/M6-REPORT.md)。
- 本轮把 `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs`、`inspect-m2-min-window.mjs` 的 schema 失败提示，`inspect-m2-ui.mjs` 的头部/A10 标签，`probe-m2-db.py` 的支持版本/异常提示，`verify-m2-ui.ps1`/`verify-m4-ui.ps1` 的注释，`seed-m2-schema8.py` 的 8→13/0009～0011/user_version=11 说明，以及本 README 的旧 schema/migration 描述统一到 schema 15（migration 0001～0015）；测试断言、夹具 SQL 和迁移夹具未改。`inspect-release-ui.mjs`、`inspect-t1-02-ui.mjs` 仍保留已知的旧 schema 13 入口边界，未修改、未重新执行。
