# M6 测试报告：发布与最终验收

> **2026-12-17 当前状态：** M6 已按用户 2026-12-17 [DEC-043](../../decisions/DECISIONS.md) 专项授权与豁免收口，WorkManager V1（0.1.0）正式发布。当前技术核验以本节及第 15 节为准；下方原来的 2026-12-15/16 报告全部作为历史快照保留，不改写其原始版本、哈希与当时结论。

## 15. 2026-12-17 最终收口（当前有效）

### 15.1 用户专项授权、豁免与核验口径

- 用户 2026-12-17 以 DEC-043 专项授权：修复 A13；修改必要代码/测试/文档；提交并推送现有 `task/M6-01-portable-release` 分支；在必要自动化验证通过后直接以 **Merge Commit** 合并 PR #28 到 `main`；从最终合并提交构建、核验正式绿色便携版，创建正式 Tag 与 GitHub Release 并上传 ZIP 和 SHA-256 校验文件。授权仅限本次 M6，不扩展其他任务；不强推、不绕过 PR 或 GitHub 保护。
- **独立审计豁免：** 用户明确豁免本次修复后的重复独立审计，由自动化回归与代码自查完成最终技术核验。**这不是独立审计通过。** 2026-12-16 独立审计针对旧提交 `6439b953851b71f909a24db9749499bc1fb89c47` 的 A13 BLOCKED 结论保留为历史；旧管理员 ProcMon 采集针对旧候选 `9BF5306A…`，不写成新候选重跑。
- **人工验收豁免：** 用户明确豁免 A42 人工睡眠/唤醒、五分钟真实长睡眠、人工观察提醒横幅/托盘、真实多次唤醒；DPI 100%/125%/150% 人工视觉、Toast 视觉、真实托盘菜单点击、原生文件对话框人工确认、开机启动人工验证、人工拖动窗口、人工断电、真实磁盘卸载、用户本人逐条操作验收清单及其他需本人操作的非核心验证。既有证据按其版本复用；未覆盖边界与豁免统一记为「用户豁免」，**不改成 PASS，也不宣称完整人工验收通过**。
- **A10：** 沿用既有同一修复代码提交 `9a2e5db` 的 2026-12-16 真实验证（断网 53/53、网络恢复 23/23、总编排 21/21，`pass=true`）。本轮不要求用户关闭 Wi-Fi，**未主动改变本机网络状态**，未把旧运行写成 2026-12-17 重新执行。
- **管理员级 ProcMon：** 当前会话非管理员，重新进行管理员级 ProcMon 全事件采集须人工确认 UAC；按 DEC-043 豁免该项重复采集并明确披露未重新完成管理员级全事件采集。使用当前权限可完成的真实 Release 进程/子进程环境读取、临时文件与目录观察、ACL 异常路径和整目录移动自动化证据。
- **本轮未重做：** 未重新开展 M0～M5 全阶段审计或全量历史套件，未重新打开已关闭历史问题，未修改数据库 schema 或业务功能。未发现已确认的数据丢失、数据损坏、错误删除或新的跨盘应用数据写入。

### 15.2 A13 根因与最小修复

**旧缺陷（2026-12-16 独立审计确认）：** Windows `WebView2` 子进程继承应用进程的系统 `TEMP`，在 `E:\CodexData\temp`（非便携 `data\temp`）创建 `DeleteOnClose` 瞬态文件；普通用户环境的系统 TEMP 可能在 C 盘，违反 D 盘绿色便携路径要求。

**修复（提交 `9a2e5db4c3780dbeb65c0e537e2d634a7399b927`）：**

- `crates/workmanager-core/src/portable_paths.rs`：仅新增 `PortablePaths::apply_process_temp_environment()`，把当前进程 `TEMP`、`TMP` 设置为已解析、已校验的 EXE 同级绝对 `data\temp`。不新增依赖，不改写路径解析/信任边界/数据库/备份/附件逻辑。
- `src-tauri/src/lib.rs`：把便携路径解析和 `ensure_directories()`（包含全部目录创建、真实存储位置校验及 `data\temp` 写探针）从 `.setup` 提前到 `run()`；**完成之后、`tauri::Builder::default()` 与 WebView2 首次初始化之前** 调用设置；`setup_app(app, paths)` 通过 move 闭包接收已验证路径，之后的事件循环、数据库、托盘、调度器逻辑保持原顺序。
- **失败语义：** `ensure_directories()` 对 `data\temp` 写入探针；目录已被文件阻塞、真实路径检查失败或 ACL 拒绝写入时，在设置 `TEMP`/`TMP` 之前由既有 `startup_error::fatal` 显示「WorkManager 启动失败」并退出，不回退到系统 Temp、C 盘、AppData 或其他盘。
- **线程安全与 Windows：** 使用 Rust 1.100 的 `std::env::set_var`（edition 2024 需 `unsafe`）；其标准库文档明确该函数在 Windows 的单线程与多线程程序中均 sound。实现仍放在任何 WebView2/子进程创建之前，并只写当前进程环境块；不调用系统/用户级环境 API，后续子进程自然继承，整目录移动后由新 EXE 位置重新解析并重新设置。
- **回归测试：** 新增 `crates/workmanager-core/tests/process_temp_env.rs`（当前进程 TEMP/TMP 等于便携 temp，`cmd.exe` 子进程继承）；`database_fail_closed.rs` 新增 `data\temp` ACL 拒绝写时 `ensure_directories()` fail-closed、恢复 ACL 后可写的回归。早期 Red 记录（旧实现缺方法导致回归测试编译失败）保留在 `D:\WorkManager-test-data\M6-tempfix-red.log`；修复后 Green 及各阶段日志保留。

### 15.3 本轮实际验证

| 项目 | 实际结果（2026-12-17，合并前最终候选） | 原始证据 |
|---|---|---|
| 定向 Rust 回归 | 退出码 0；`database_fail_closed` 9/9（含新增 temp ACL）、`process_temp_env` 1/1 | `logs\cargo-test-workspace.log` 与定向输出 |
| Rust 质量门禁 | `cargo fmt --all -- --check` 退出码 0；`cargo check --workspace --all-targets` 退出码 0；`cargo test --workspace --no-fail-fast` 退出码 0，**364 passed / 0 failed / 2 ignored** | `logs\cargo-check.log`、`logs\cargo-test-workspace.log` |
| 前端 | `npm run check` 退出码 0：svelte-check 0 错误/0 警告；Node 契约与 Design Token 测试 163 项通过；Design Token 静态扫描 42 文件 0 违规。`npm run build` 退出码 0 | 本轮命令输出（`logs\npm-build.log`） |
| Release 构建 | `npm run tauri -- build --no-bundle` 退出码 0（331.6 秒），版本 0.1.0；候选 EXE 13,914,112 字节，SHA-256 `891F38C361EF7E9D9128C18E28D7A6857CF80552A40A1BB2CAD2D2C197E9EF53` | `logs\build-release-candidate.log` |
| 绿色便携包 | `build-portable.ps1` 退出码 0；ZIP 4,928,635 字节，SHA-256 `B97A5C3F66475AD687990A5E453E986149375F64A8DAE2DA7DD572C9E9DF0E92`；全新解压只含 `WorkManager-portable-0.1.0/` 下 EXE、使用说明、第三方许可证说明三文件；无 `data`、数据库、日志、测试数据；ZIP 内 EXE 哈希一致 | `logs\build-portable-candidate.log`、`target/release/WorkManager-portable-0.1.0.release.json` |
| Release 便携验证（解压 ZIP 的 EXE） | 退出码 0；TOTAL=107、PASS=91、FAIL=0、WARN=1、INFO=15、OVERALL=PASS；首次运行/重启、schema 15、15 条 migration、integrity_check=ok、外键 0；WARN 仍为验证前已存在且本次未变化的 C 盘 `EBWebView`，来源未归因，不写成 PASS | `release-portable\summary.json` |
| Release 启动异常路径（解压 ZIP 的 EXE） | 退出码 0；TOTAL=73、PASS=64、FAIL=0、WARN=0、INFO=9；损坏库、零字节库、data 被文件阻塞、work.db 为目录、数据库目录 ACL 拒绝与原文件保护均通过 | `release-faults\summary.json` |
| A13 运行时进程环境 — 移动前 | 23/23 通过。测试故意将继承的 `TEMP`/`TMP` 设为 D 盘诱饵目录（**未预设正确便携 TEMP**）；真实 Release 启动后只读 PEB 探针显示 WorkManager 1/1 进程及 **6/6 个 WebView2 子进程**的 `TEMP`/`TMP` 均为 `...\data\temp`；诱饵目录 0 文件且元数据不变；便携 temp 观察到 1 个 `DeleteOnClose` UUID `.tmp` 瞬态文件，正常退出后 0 文件；用户级/系统级环境变量前后不变；data 下 backups/cache/config/database/logs/temp 及 cache\webview2 均创建；退出码 0；DB schema 15 / ok / 外键 0 | `temp-boundary-before-move-02\evidence\temp-boundary-summary.json`、同目录 `health.json`、日志 |
| A13 运行时进程环境 — A→B 移动后 | 23/23 通过。移动后的 WorkManager 1/1 进程与 6/6 个 WebView2 子进程的 `TEMP`/`TMP` 均为 **B 路径下新的 `data\temp`**；诱饵 0 文件；B 的 `data\temp` 观察到 1 个瞬态 `.tmp`，退出后 0 文件；退出码 0；DB schema 15 / integrity ok / 外键 0；全局环境变量不变 | `temp-boundary-after-move\evidence\temp-boundary-summary.json` |
| `data\temp` 不可写异常 | 18/18 通过。对已初始化隔离副本的 temp 目录施加当前用户拒绝写 ACL 后以错误继承 TEMP/TMP 启动：应用在创建 WebView2 前显示原生「WorkManager 启动失败」对话框，错误码 `directory-inspect-failed`（真实路径检查因 ACL 拒绝访问），明确说明便携数据目录不可用并指向 `data\temp`；退出码 1，0 个子进程，数据库字节/SHA-256 未变，应用进程仍保持继承的诱饵 TEMP/TMP（证明显式失败在设置环境前），ACL 在 finally 恢复且写能力恢复 | `temp-unwritable-test-02\evidence\temp-unwritable-summary.json`、`failure-stdout.log`、`failure-stderr.log` |
| 整目录 A→B 移动与持久化 | `move-test` 40/40 必须检查通过；A 创建项目、工作事项、子任务、今日计划、当前工作、进度、附件和手动备份并退出 0；移后 B 通过真实 Release IPC 读回附件/数据，新增工作并退出 0；B 重启再次读回并退出 0；A 原路径消失，dataRoot/databasePath/webview2DataDir 均为 B；外部附件原件哈希前后不变 | `move-test\evidence\move-summary.json` |
| 数据库 | 新建/移动/重启后的隔离数据库均 schema **15**、15 条 migration、`integrity_check=ok`、外键违规 **0**；无空库覆盖/新回退路径 | 各 summary 的 databaseProbe 与 `move-test` 阶段结果 |
| A10 离线回归复用 | 同一修复代码提交 `9a2e5db` 的 2026-12-16 真实 WLAN 关闭验证：断网 53/53、恢复网络后 23/23、及外层检查 21/21 全通过，`pass=true`；本轮不改动 Wi-Fi 状态 | 历史原始根 `D:\WorkManager-test-data\M6-final-20261216-01\a10-offline-01\evidence\a10-offline-summary.json`（哈希 `15C63866…` 为当时候选构建，不冒充本轮重建 EXE） |
| Git/包含内容 | `git diff --check 6439b95..HEAD` 退出码 0；提交范围仅 A13 修复 4 文件加文档/证据；ZIP 白名单检查通过；未包含密钥、个人数据库、附件、日志或源码 | Git 历史、`logs\build-portable-candidate.log` |

**测试工具问题（非产品缺陷，原始记录保留）：** `temp-boundary-before-move` 首次运行仅因 PowerShell 将 Python 环境探针的 JSON 数组包装为 `{value,Count}` 导致形状断言失败；当时 6 个 WebView2 的实际 TEMP/TMP 已正确。修正结果展开后 `-02` 通过 23/23。`temp-unwritable-test` 首次把合法 fail-closed 错误集合写窄为只接受 `directory-not-writable`，产品实际返回同一既有集合中的 `directory-inspect-failed`；按单元测试同一集合修正后 `-02` 通过 18/18。两次均未修改产品代码或放宽真实行为，只修正验证脚本自身检查；未伪造成通过。

### 15.4 候选与正式产物

- 合并前最终候选（用于合并门禁）位于 `target/release/WorkManager-portable-0.1.0.zip` 与 `target/release/workmanager.exe`；EXE `891F38C361EF7E9D9128C18E28D7A6857CF80552A40A1BB2CAD2D2C197E9EF53`（13,914,112 字节），ZIP `B97A5C3F66475AD687990A5E453E986149375F64A8DAE2DA7DD572C9E9DF0E92`（4,928,635 字节）。本机重建可能造成哈希变化，**此两值仅标识合并前验证候选，不冒称合并后正式发布包**。
- 按 DEC-043，PR #28 以 Merge Commit 合并后，从**最终 main 合并提交**重新执行 Release 构建与 `build-portable.ps1`，对最终 ZIP 再做解压启动冒烟、ZIP 三文件白名单/EXE 内哈希、数据库 schema 15/完整性/外键与 SHA-256 校验；正式 EXE/ZIP 的权威 SHA-256、最终 main 合并提交 SHA、Tag 与 Release 链接记录在 GitHub Release **v0.1.0**（中文说明、ZIP 与 `.sha256` 文件）及本 PR 的发布收口记录。正式版本保持 **0.1.0**，不擅自改版本号；Tag/Release 非 Draft、非 Pre-release。

### 15.5 最终状态、豁免与剩余边界

- **M6 状态：** 按用户 DEC-043 的专项授权、自动化验证和豁免收口；**用户豁免项目不记 PASS，独立审计未重新通过，A42 等人工覆盖边界仍如实披露。** WorkManager V1 0.1.0 可按授权用于个人日常使用；合并/正式发布实际状态、最终 SHA、Release URL、正式哈希与回下载复核见 GitHub 记录和最终交付表。
- **已修复与确认：** A13 的 WebView2 继承系统 TEMP 根因已修复，并有真实 Release 进程/子进程环境与临时文件写入、移动后、不可写路径自动化证据；未再观察到应用/WebView2 临时文件写入诱饵或便携目录之外。核心 Release 启动、读写、备份/移动/重启持久化正常；schema 15 完整性和外键检查正常；未发现已确认的数据丢失/损坏/错误删除风险。
- **仍保留的已知限制/风险：** 普通 SQLite 未加密；DEC-029 路径校验→写入 TOCTOU 残余窗口仍按既有决定跟踪、未声称彻底消除；C 盘既有 `%LOCALAPPDATA%\EBWebView` 目录来源未归因、验证中保留 WARN；未重复管理员级 ProcMon 全事件，不能宣称对系统/第三方运行时所有写入彻底归因（历史旧候选采集中有第三方输入法/GPU运行时自有写入与 NTFS 元数据）；A42 仅有历史真实短睡眠约 24 秒/唤醒记录，长睡眠/隐藏前状态/多次唤醒等未覆盖并已由用户豁免；DPI/Toast/托盘点击/原生对话框/开机启动/拖动/断电/卸载/逐条清单等人工项按用户豁免；历史 Debug 专用或旧 schema 入口边界、M0-06 只读核验未关闭等历史限制仍保留。DEC-043 仅适用本次 M6，不豁免其他任务或后续发现的真实数据安全/核心功能故障。
- **证据索引：** [final-20261217 说明](M6-assets/final-20261217/README.md)、[机器可读摘要](M6-assets/final-20261217/evidence.json)；原始隔离根 `D:\WorkManager-test-data\M6-release-20261217-01\`（D 盘，仅虚构数据）；未访问真实目录 `D:\WorkManager`，未操作真实数据库/附件。

---

## 2026-12-15/16 历史报告快照（非当前状态；保留原始证据与当时结论）

**阶段：** M6（M6-01～M6-06）
**固定基线：** main `6d67d56d598475885770947be7715a92568cfdeb`（M5 PR #27 合并提交）
**任务分支：** `task/M6-01-portable-release`（承载整个 M6）
**PR：** [#28](https://github.com/shuaikun853-dev/work-kanban/pull/28)（OPEN；未合并、未创建正式 Release）
**初始开发自测：** 2026-12-14
**最终复核与最终收尾：** 2026-12-15（业务时区 Asia/Shanghai）；A13 管理员 ProcMon 收口采集于 2026-12-15 19:39–19:40（Asia/Shanghai）
**执行者：** DeepSeek Harness 开发代理（开发自测；不代表独立审计，也不代表用户验收）
**最终复核代码基线：** `9cbcf7bca0c6b6583c9499035ab34854c527790e`
**产品代码事实：** PR 未修改 `src/`、`src-tauri/`、`crates/`；相对 main 的产品代码 diff 为空。最终候选 EXE 由该产品代码构建。

**状态：待独立审计（A13 管理员 ProcMon 采集与完整流程已完成；A42 保留 NOT_VERIFIED；独立审计和用户验收均未进行）。**

---

## 0. 最终结论

- **M6-01 便携包与目录移动：通过。** 最终 Release 构建、便携目录、ZIP、首次启动、整目录 A→B 移动和 Release 便携验证均通过。最终 ZIP 为 `7AD4BD63…`，EXE 为 `9BF5306A…`。
- **M6-02 真实断网与文件写入：A10 完整流程已通过；A13 已由管理员 ProcMon 完成。** 2026-12-15 最终收尾轮在最终 Release 上真实关闭 WLAN 后补齐创建后编辑、多项目批量、当前工作切换、暂时跳过、复盘开始/逐项确认/完成、周报/月报、附件关联和清理预览；断网 53 项、恢复后 23 项和编排 21 项检查全通过。A13 管理员采集的 47/47 流程检查通过；WorkManager 业务数据均在 D，系统/第三方运行时写入单独列明（见 4.3）。
- **M6-03 数据安全：A35 已补齐，A36 覆盖矩阵已完成。** Release 故障路径、A35 Debug 真实启动注入、备份恢复均通过；A36 明确区分 Debug 专用与 Release 兼容入口、映射等价 Release 证据；仅 Debug 专属的历史边界保留披露，不写成 Release 重跑。
- **M6-04 Windows 集成：A37～A41、A43～A49 已有真实 Release 证据；A42 真实整机睡眠未验证。** 托盘菜单、后台提醒、Toast、开机启动、目录移动后启动项修复和原生文件对话框均已实机验证。A48 保留历史 Debug + 正式 Sentinel 证据；原验收未要求 Debug 与 Release 同时运行的竞争场景，本轮不扩大范围。
- **M6-05：** DPI 100%/125%/150% 已实测并恢复 100%；860×640 最小窗口在 100% DPI 已由 T1-04 Release 验证；原生文件对话框已实测。**用户本人验收尚未进行。**
- **M6-06：** 发布说明、使用说明、第三方许可证说明、用户验收操作清单和 [M6 遗留人工验证步骤](../../release/M6-遗留人工验证步骤.md) 已准备；发布状态为「待独立审计」，尚未合并或发布。
- **产品代码改动为零。** 2026-12-15 A13 收口轮仅修正验证脚本中的过时 schema/migration 文案、补充 A13 证据和文档；未修改 `src/`、`src-tauri/`、`crates/`，未修改产品业务代码。测试工具本身的问题及失败记录已保留。
- **M0-06-SUP-01 审计记录已同步：** 审计统筹方对合并提交 `ab57bcf` 的独立源代码审查结论为通过，保留已披露的环境验证限制（见 M0-06-SUP-01-REPORT 第 11 节）。本轮没有在 PR #13 新增 GitHub Review/评论，也没有重新执行全部测试；原「独立审计记录缺失」阻塞项解除。M0-06 原只读核验仍未关闭，不因本记录自动关闭。
- **仍未验证：** A42 真实整机睡眠/唤醒（用户 2026-12-15 明确表示本轮无法现场配合，未执行整机睡眠；保留 NOT_VERIFIED 与人工步骤）。A13 已完成管理员 ProcMon 采集；C 盘/系统 TEMP 的第三方运行时写入和 NTFS 元数据写入已单列（见 4.3），不混算为 WorkManager 业务数据。

**能否使用：** 便携版 Release 在已验证的 Windows 10 路径（启动、持久化、退出、目录移动、故障路径、断网核心子集、托盘/提醒/Toast/开机启动、原生附件、DPI）可以使用；但 M6 整体验收未全部完成，不能对外宣称完成验收。

**能否进入最终独立审计：** A13 已完成管理员 ProcMon 采集与证据收口，A10、A36、审计记录同步和证据收口也已完成，可作为独立最终审计的输入；A42 真实整机睡眠仍为 NOT_VERIFIED，需用户现场另行配合。独立审计和用户验收均尚未进行；是否接受 A42 边界由独立审计方和用户决定。M0-06 原只读核验仍未关闭。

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
| 管理员权限 | 会话默认非管理员（`IsAdmin=False`）；A13 收口时通过 UAC 临时提升 ProcMon 4.21 |
| 产品版本 | 0.1.0 |
| 数据库 schema | 15（migration 0001～0015） |
| 最终构建 HEAD | `9cbcf7bca0c6b6583c9499035ab34854c527790e` |
| 最终收尾轮开始 PR HEAD | `d55ab5452626d56d8bba46148ce44c0bddb90320`（本轮只新增/更新验证证据与文档，最终 HEAD 以 PR #28 为准） |
| PR | https://github.com/shuaikun853-dev/work-kanban/pull/28 |

**隔离数据：** 2026-12-15 最终复核和最终收尾轮全部测试使用 `D:\WorkManager-test-data\M6-audit-20261215-01`、`M6-t1-04-release-20261215-01` 及 `M6-final-20261215-02` 下的虚构数据，未访问正式目录 `D:\WorkManager`，未读取真实工作数据库或附件。测试会话使用 D 盘临时目录，未写入 C 盘项目文件。

**证据提交约定：**
- 2026-12-15 的最终证据和脱敏截图在 `docs/testing/reports/M6-assets/final-20261215/`，机器可读汇总为 `evidence.json`。
- 2026-12-15 最终收尾轮新增证据和脱敏截图在 `docs/testing/reports/M6-assets/final-20261215-02/`；原始 A10 日志、数据库、完整构建目录和一次性脚本留在 `D:\WorkManager-test-data\M6-final-20261215-02\`，不提交仓库。
- 2026-12-15 A13 管理员 ProcMon 采集的脱敏阅读副本在 `docs/testing/reports/M6-assets/final-20261215-02/a13-admin/`；原始 PML/CSV、进程快照、数据库、失败尝试和预检目录保留在 `D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`。原始证据清单 `RAW-EVIDENCE-SHA256SUMS-A13.txt` 覆盖该原始根目录内 956 个文件，清单 SHA-256 为 `F8C8C865D3B18EFE4FF1ED85A5D1ED84E9FEAA1B072234E38C47EB2C518E1DE1`。
- 原始日志、数据库、构建产物和未裁剪截图留在 D 盘审计目录，**不提交仓库**。
- 本轮新增的一次性审计辅助脚本位于 `D:\WorkManager-test-data\M6-audit-20261215-01\scripts\`（包含本机隔离路径与过程性诊断代码），**未提交仓库**；仓库内只提交既有验证入口的 schema 15 适配、文档和脱敏证据。
- A13 收口轮的一次性脚本、ProcMon 工具和自检日志位于 `D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`，**不提交仓库**；仓库内只提交脱敏摘要、筛选事件、进程树、流程证据、截图和清单。
- 最终收尾轮的一次性脚本位于 `D:\WorkManager-test-data\M6-final-20261215-02\scripts\`；其中 `offline-full-test.ps1`、`offline-full-flow.mjs`、`seed-a10.py` 等包含隔离路径，未提交仓库。前两轮 A10 失败记录保留在 `a10-offline-01` 与 `a10-offline-02`，未删除。
- 2026-12-14 的 `M6-assets/m6-01`～`m6-04/evidence.json` 是上一轮初始自测历史快照；本报告、`final-20261215/` 和 `final-20261215-02/` 是最终状态依据。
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

### 4.1 真实断网复核（2026-12-15 两轮 Release）

**第一轮核心子集（历史保留）：** 在 Windows 设置的 WLAN 页面用真实 UIA 控件关闭 Wi-Fi，确认 ToggleState 从 On 变 Off、对 `223.5.5.5` 的 ping 失败；断网期间未 Mock 网络、未拦截 HTTP、未修改 hosts/代理、未使用测试接缝替代断网。已预热的 Release 实例窗口先隐藏，断网后通过真实 IPC 执行核心流程；隐藏窗口在 08:20:01 的定时提醒后重新显示并出现内嵌提醒横幅；主进程退出码 0；持续断网时再次启动验证持久化，重启进程退出码 0；最后恢复网络。已完成：断网启动/退出/重启、创建项目/工作事项/子任务/今日计划/当前工作/工作记录、读取复盘快照、历史查询、日报、手动备份与恢复、恢复后写入、后台提醒、重启后数据可读。

**最终收尾轮 A10 全清单（2026-12-15，`a10-offline-03`）：**

- **受测 Release：** 最终 ZIP 解压副本，EXE SHA-256 `9BF5306A…`，数据根在 D 盘独立测试目录。
- **真实断网：** 通过 Windows 设置 WLAN 页面真实 UIA Toggle 关闭；ToggleState On→Off，`ping 223.5.5.5` 退出码 1（General failure）。没有 Mock 网络、拦截 HTTP、修改 hosts/代理或使用测试接缝代替断网。
- **夹具边界：** 启动前在隔离 SQLite 中写入上一个工作日（2026-12-14）的两条虚构计划和一条四个月前已完成的虚构档案，分别用于触发真实复盘和清理预览。夹具不经正式目录，不含真实数据；产品业务操作由真实 Release 界面和 IPC 完成。
- **测试流程：** 断网后在真实界面创建并编辑工作事项、多项目批量创建、安排今日、开始并切换当前工作、暂时跳过、在复盘对话框开始/逐项确认/完成复盘、在报告页查看周报/月报、通过 IPC 关联真实 D 盘附件并在编辑对话框读回、在设置页生成清理预览。清理仅预览，从未点击确认执行清理，也从未调用 `execute_cleanup`。
- **结果：** 断网期间 53/53 检查通过，恢复后 23/23 检查通过；最终总编排 21/21 检查通过（含真实 WLAN 关闭、ping 失败、离线流程退出码 0、恢复网络后 ping 成功、重启读回和数据库完整性）。受测应用进程每次正常退出码 0；数据库探针在断网后和恢复后均为 schema 15、`integrity_check=ok`、外键 0 违规。
- **恢复后：** 重新开启 Wi-Fi 并确认 ping 成功；再次启动 Release，读回编辑后的工作事项、批量副本、当前工作已清空且待跟进保留、附件路径与磁盘文件、复盘完成状态、周报/月报和清理预览；再通过真实界面新增一项虚构工作，证明恢复网络后应用仍正常读写。
- **原始证据：** `D:\WorkManager-test-data\M6-final-20261215-02\a10-offline-03\evidence\`；脱敏副本见 `M6-assets/final-20261215-02/`。

| A10 子项 | 断网下的操作方式 | 结果 | 关键验证 |
|---|---|---|---|
| 1. 创建后编辑工作事项 | 真实界面新建，再打开编辑标题/项目/描述 | PASS | 数据库读回标题、项目、描述均更新；状态仍为待安排 |
| 2. 多项目批量创建 | 真实界面选择两个项目并提交 | PASS | 数据中两条独立副本，各归属一个项目；界面显示两条 |
| 3. 当前工作切换 | 界面开始 itemA，再用「切换工作」选 copyA | PASS | 当前工作从 A 切到 copyA，原工作保持进行中 |
| 4. 暂时跳过当前工作 | 界面点击「暂时跳过」 | PASS | 当前工作清空；copyA 仍为进行中并进入待跟进；重启后仍保留 |
| 5. 每日复盘开始 | 工作总览「开始复盘」打开逐项复盘对话框 | PASS | 读取上一个工作日两条计划；状态进入未完成复盘 |
| 6. 每日复盘逐项确认 | 界面逐项点击「已完成」/「有推进，未完成」 | PASS | 两项分别保存为 completed/progressed；生命周期据此变化 |
| 7. 每日复盘完成 | 界面点击「完成复盘」 | PASS | 复盘关闭；`get_review_snapshot` 无未完成复盘；日报为已确认完成 |
| 8. 周报生成 | IPC 读取 + 报告页周报 Tab 渲染核对 | PASS | 周报 API 与界面四项统计一致；范围 2026-12-14～2026-12-20 |
| 9. 月报生成 | IPC 读取 + 报告页月报 Tab 渲染核对 | PASS | 月报 API 与界面四项统计一致；范围 2026-12-01～2026-12-31 |
| 10. 附件关联 | IPC 关联真实 D 盘虚构文件，编辑对话框读回 | PASS | 附件记录存在且界面显示；原始文件哈希前后一致（本轮此前同产品代码已单独完成原生文件选择器验证） |
| 11. 数据清理预览 | 设置页点击「生成清理预览」 | PASS | 预览显示 1 项到期档案、合计 2 条记录；未出现清理完成结果；预览前后到期记录仍存在 |

**A10 测试工具问题（不是产品缺陷）：** `a10-offline-01` 因一次性 DOM 校验脚本把属性值写成文本值而停在创建阶段；`a10-offline-02` 断网流程 53/53 实际通过，但 PowerShell 5.1 以 ANSI 读取 UTF-8 JSON，导致外层汇总误判为失败。两次均在 `D:\WorkManager-test-data\M6-final-20261215-02\` 保留原始记录，未删除或改写。修正测试工具后 `a10-offline-03` 全部通过；没有修改产品代码。

**首次失败记录：** 第一次离线测试因验证脚本把进行中事项错误地要求出现在待安排列表而失败；回滚和恢复本身没有失败。失败汇总保留在 `offline-test-summary-first-attempt-failed.json`；修正测试断言后通过。另有一次测试夹具选错 pre-restore 备份（按文件名校验未过滤 `isPreRestore`），也是测试脚本问题，不是产品失败。

### 4.2 A09～A15 结果

| 编号 | 结果 | 证据与边界 |
|---|---|---|
| A09 断网启停 | 通过（Release） | 真实断网启动、退出码 0、重启退出码 0、重新开启 Wi-Fi 后网络恢复 |
| A10 断网完整流程 | **通过（最终 Release）** | 第一轮核心子集 + 最终收尾轮 11 项全清单均在真实 Wi-Fi 关闭下完成；断网 53 项、恢复后 23 项、编排 21 项全通过；清理只预览未删除（见 4.1） |
| A11 不依赖远程 | 通过 | 2026-12-14 静态检查：无 HTTP 客户端正常依赖；CSP 仅本地 IPC；应用无联网下载。新断网运行没有出现远程依赖失败 |
| A12 不上传个人数据 | 通过 | 运行期请求为本地 IPC/本地 favicon，零外部请求；无遥测/账号代码；工作数据本地保存 |
| A13 逐进程文件写入 | **通过（最终 Release，管理员 ProcMon；开发自测）** | 2026-12-15 通过 UAC 临时提升 ProcMon 4.21，在最终 Release 隔离副本上采集完整流程（47/47，应用退出码 0）；WorkManager 业务数据、数据库/WAL/SHM、备份、WebView2 Profile 和写探测均在 D；C 盘无 EBWebView 或 WorkManager 业务数据写入；C 盘实际 `WriteFile` 14 件均为 WeType/NVIDIA 运行时，WebView2 运行时在继承 TEMP 创建瞬态文件、WeType/NVIDIA 写入和 NTFS 元数据均单列。详见 4.3 |
| A14 工作数据在 D 盘 | 通过 | 最终 Release 和 A→B 移动后 dataRoot、数据库、备份、WebView2 profile 均在 D 的便携目录 |
| A15 C 盘回退阻止 | 通过 | 最终 Release 故障路径：`data` 被同名文件阻塞、数据库路径为目录、ACL 拒绝写入等均出现「WorkManager 启动失败」并退出码 1；未创建空库、未覆盖原文件、未回退 C 盘；ACL 在 finally 恢复 |

### 4.3 A13 管理员 ProcMon 逐进程文件写入审计（2026-12-15 收口）

**结论（开发自测）：PASS，仅限 WorkManager 业务数据边界。** 管理员权限下的 ProcMon 真实采集完成；A13 不是独立审计，也不代表用户验收。

- **执行条件与产物：** UAC 临时提升 Windows PowerShell，再启动官方 Sysinternals ProcMon 4.21；受测 EXE 为最终 Release 隔离副本，SHA-256 `9BF5306A…`，来源 ZIP SHA-256 `7AD4BD63…`。采集时间 2026-12-15 19:39:37–19:39:55（Asia/Shanghai），全事件捕获并导出 CSV。
- **完整流程：** 启动 → 创建虚构项目和两条工作事项 → 编辑保存 → 关联并打开虚构附件（记事本子进程）→ 安排今天 → 开始/切换/暂时跳过 → 手动备份 → 清理预览（不执行删除）→ 关闭隐藏到托盘 → 通过真实托盘图标重新打开 → 数据库完整性检查 → 完全退出。流程检查 **47/47 PASS**；应用退出码 **0**，无强制结束。
- **进程树：** WorkManager.exe PID 22192；其启动的 WebView2 浏览器进程 PID 38396，子进程 PID 13264、19276、20268、27820、33232；全部 6 个 WebView2 进程的 `--user-data-dir` 均指向隔离目录的 `data\cache\webview2\EBWebView`。同一时刻另有 12 个 WeType 相关 WebView2 进程（PID 14116 等，父进程/profile 不属于 WorkManager），已按 PID 和进程树排除。打开虚构附件产生 notepad.exe PID 32964（父 PID 22192）。
- **D 盘：** 业务数据全部在便携目录：数据库 `data\database\work.db` 及采集期间的 WAL/SHM、手动备份 `data\backups\workmanager-backup-20261215T113947091-ef8d.db`、WebView2 Profile `data\cache\webview2\EBWebView`、`data\logs`/`data\temp`/`data\cache`/`data\backups`/`data\database` 写探测，以及 `data\config` 目录探测；未发现业务数据写入 D 盘其他位置。附件原始文件 SHA-256 前后一致（`7D9BB397…`）。退出后数据库 `user_version=15`、`integrity_check=ok`、外键违规 0、15 条 migration 齐全。
- **C 盘：** `%LOCALAPPDATA%\EBWebView` 未被目标进程访问，创建/修改时间保持 2024-07-15 / 2026-12-04；`Local\WorkManager`、`Local\com.workmanager.portable`、`Roaming\WorkManager`、`Roaming\com.workmanager.portable` 均不存在。实际 `WriteFile` 事件 14 个：WeType 输入法日志 `...\AppData\LocalLow\Tencent\WeType\MM_TIP_20261215.xlog` 12 个（WorkManager 5、WebView2 7），NVIDIA `...\ProgramData\NVIDIA Corporation\Drs\nvAppTimestamps` 2 个（WebView2 GPU 进程）。ProcMon 记录到 WorkManager/WebView2 进程加载 WeType TSF 模块（`wetype_tip.dll`、`wetype_tip_core.dll` 等）和 NVIDIA 驱动模块（`nvldumdx.dll`、`nvwgf2umx.dll`、`nvgpucomp64.dll`），这些是第三方共享运行时写入，不是 WorkManager 业务数据。另记录到对 NVIDIA DXCache/DRS 缓存、WeType 日志路径和目录的带写意图 `CreateFile`；无 WorkManager 项目/工作事项/数据库/备份/设置/附件记录写入 C 盘。
- **其他边界：** WebView2 运行时在继承的系统 TEMP（本次为 `E:\CodexData\temp`，非 C）创建/覆盖了一个 `DeleteOnClose` 瞬态文件 `084657ee-…tmp`，退出后不存在；普通用户环境的 `%TEMP%` 通常在 C。该运行时临时文件、第三方 IME/GPU 写入和 D 盘 NTFS 卷元数据（`D:\$LogFile` 409、`D:\$Mft` 75、`D:\$ConvertToNonresident` 108）均单列，不混算为 WorkManager 业务数据。若独立审计要求 WebView2 运行时临时文件也必须物理落在便携 `data\temp`，需另行产品修复并重建 Release；本轮未修改产品代码。
- **证据：** 原始 PML `446,702,494` 字节，SHA-256 `73FBD733EE2CE46F68283BAFA1A05A80BA55FCC72149CA63088FEC55CE7CAB7F`；原始 CSV `156,102,228` 字节，SHA-256 `0AA0E347410B1F1292D4AAF7990C7B16E2B8D22882367FF52166066F3D54363B`；原始根 `D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`；原始证据清单 956 个文件，SHA-256 `F8C8C865D3B18EFE4FF1ED85A5D1ED84E9FEAA1B072234E38C47EB2C518E1DE1`。仓库内脱敏阅读副本：[a13-admin/README.md](M6-assets/final-20261215-02/a13-admin/README.md)、[a13-verdict.json](M6-assets/final-20261215-02/a13-admin/a13-verdict.json)。
- **采集历史：** 第一次 UAC 被取消（`attempt-01-uac-canceled`）；第二次采集成功但测试脚本错误地把 `open_attachment` 的 `Result<()>` 返回值 `null` 判成失败（`attempt-02-flow-check-failed`），原始 PML/CSV 和应用数据保留；修正检查后无 ProcMon 预演 47/47，最终管理员采集与流程 47/47。两次失败均为测试工具/授权过程问题，不是产品缺陷。上一轮 `final-collation-summary.json` 中的 A13 `NOT_VERIFIED` 保留为历史快照，不因新证据改写；旧清单哈希保持有效。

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

**覆盖矩阵（2026-12-15 最终收尾轮审计）：**

| 历史入口/套件 | 通道与 schema 兼容性 | 实际验证的业务行为 | Release 等价证据 | 本轮结论 |
|---|---|---|---|---|
| `inspect-m1-01-ui.mjs` | **Debug 专用**：强制 `runtimeMode=debug-test`，使用 `WORKMANAGER_TEST_PORTABLE_ROOT` | 待安排查看/编辑字段、保存、空标题校验、重启读回、多项目副本只改自身 | 最终 Release 的 `inspect-m1-01-release.mjs`（34+25 检查）和 A10 断网创建后编辑 | 不重复运行；等价 Release 证据已覆盖主要行为 |
| `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs` | **Debug 专用**；实际 schema 断言为 15，本轮已将错误提示和头部注释中的旧 schema/migration 描述修正为 15，断言未改 | 生命周期动作与历史、放弃/恢复、子任务增删勾选；故障注入 | A10 复盘「已完成」覆盖一次生命周期完成和状态历史；最终 Release 未重跑放弃/恢复和子任务全路径 | 历史 Debug 证据保留；完整状态动作/子任务路径未宣称 Release 重跑 |
| `verify-m3-toast.ps1`、M3 Toast 隔离专项 | **Debug 专用**；使用隔离 A/B 安装、Debug 通道、测试快捷方式和时钟 | Toast 默认关闭、授权披露、创建/替换/关闭本安装快捷方式；同通道安装冲突、后台写入超时 | 最终 Release 的 Windows 集成测试已覆盖默认关闭、开启前披露、创建快捷方式、真实定时 Toast、关闭清理；未在本轮捕获开启时即时测试通知 | 主验收路径已有 Release 证据；冲突/超时/隔离专项仅历史 Debug，不能写成 Release 重跑 |
| M2 历史套件（`verify-m2-ui.ps1`、`inspect-m2-ui.mjs`、最小窗口、seed/probe） | **Debug 专用**；schema 15 断言已适配；seed 从 schema 8 升级 | 多日期计划、全局置顶/排序、自动排序、当前工作、跳过/待跟进、进度、四页面、最小窗口、关闭栏 | T1-04 Release 多项目/最小窗口/持久化，M1-01 Release 编辑，A10 断网安排今日/当前工作切换/跳过/待跟进；2026-12-14 M2 Debug 338 PASS / 1 SKIP | 核心路径已有 Release 等价证据；多日期/置顶/自动排序/真实拖动等高级场景仍为历史 Debug 证据 |
| M3 历史套件（`verify-m3-ui.ps1`、`inspect-m3-ui.mjs`、probe、隔离/时钟专项） | **Debug 专用**；可控时钟、睡眠消息注入、短 tick 和隔离系统配置只在 Debug 可用；schema 15 断言已适配 | 到岗、复盘、5 分钟提醒、18:30 截止、跨重启续接、托盘/隐藏、Toast、开机启动、工作日历、睡眠恢复消息 | A10 断网复盘全流程；Release 真实断网后台提醒、托盘点击/退出、定时 Toast、开机启动与移动后修复；A42 真实整机睡眠仍为 NOT_VERIFIED | Release 覆盖核心交互；18:30 截止/注入时钟/恢复消息/睡眠等边界保留历史 Debug 或未验证；不写成全部 Release 重跑 |
| M4 历史套件（`verify-m4-ui.ps1`、`inspect-m4-ui.mjs`、seed/probe） | **Debug 专用**；seed 构造固定 schema 15 历史和报告数据 | 历史四维筛选、日报/周报/月报、1/5/5/1 口径、清理后快照和稳定 ID | A10 断网周报/月报 API 与报告页渲染；M1-01 Release 历史/报告页；2026-12-14 M4 Debug 83/83 | 主要报表路径已有 Release 证据；固定夹具的归档后快照等边界仍为历史 Debug |
| M5 历史套件（`verify-m5-ui.ps1`、`inspect-m5-ui.mjs`、seed/probe、rollback 场景） | **Debug 专用**；seed 构造旧 schema/备份、文件选择和清理夹具；schema 15 断言已适配 | 附件新增/打开/重选/失效、清理预览与执行、失败回滚、备份/恢复/轮转、恢复前披露 | 最终 Release 原生文件对话框、A10 附件关联和清理预览、最终 Release 断网手动备份/恢复；2026-12-14 M5 Debug 142/142 | 附件/预览/备份恢复主路径已有 Release 证据；清理实际执行、清理失败回滚、5 份轮转等仍为历史 Debug |
| `inspect-release-ui.mjs`、`inspect-t1-02-ui.mjs`（T1 历史 Release 入口） | Release；**仍含 schema 13 断言**，不属于本轮 M1～M5 指定矩阵 | 诊断页、项目管理和 T1-02 UI | 后续 T1-04 Release 已覆盖项目管理和多项目批量 UI 主路径；未重新执行这两个旧入口 | **遗留工具项：**本轮未修正、未执行，不能写成通过；仅保留为已知历史入口边界 |
| `verify-t1-04-ui.ps1` 及 T1-04 Release 检查器 | Release；schema 15 已适配 | 多项目批量、最小窗口、故障回滚、持久化、DB 探针 | 2026-12-15 最终 Release 107/11/13/15/71 全部通过 | 已作为最终 Release 门禁执行；无需重复 |

**schema 断言核对：** 没有机械替换 schema 常量。`inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs`、`inspect-m2-min-window.mjs` 的实际断言已是 15，本轮把失败提示文字从 schema 13 修正为 schema 15；`inspect-m2-ui.mjs` 的头部/A10 标签、`verify-m2-ui.ps1` 注释、`verify-m4-ui.ps1` 的 schema 描述、`probe-m2-db.py` 的支持版本说明/异常提示、`seed-m2-schema8.py` 的头部/升级说明（原 schema 8→13、0009/0010/0011、user_version=11 描述）和 README 中旧 schema/migration 文案，已按当前 migration 0001～0015（schema 15）修正；所有测试断言、夹具 SQL 和迁移夹具未改（`seed-m2-schema8.py` 仍只创建 schema 8）。M2/M3/M4/M5 历史套件在 2026-12-14 的 schema 15 结果保留为 Debug 证据。`inspect-release-ui.mjs`、`inspect-t1-02-ui.mjs` 的 schema 13 断言是已知的旧 T1 Release 入口边界，本轮未修改、未执行，明确保留为边界；README 已把这两个入口的实际 schema 期望文档化为 13。

**结论：A36 覆盖审计通过（入口清单、通道分类、业务行为和 Release 等价证据已核对）；不代表全部历史脚本已在最终 Release 重跑。** 只依赖历史 Debug 或仍为 NOT_VERIFIED 的边界已逐项列出，不把 Debug 证据写成 Release 证据。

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
| A42 真实整机睡眠 | **NOT_VERIFIED** | 系统仅支持 S3（S1/S2/S0 低电量待机不支持，休眠未启用）；`powercfg /waketimers` 需要管理员权限；2026-12-15 用户明确表示本轮无法现场配合，未执行整机睡眠，未修改系统唤醒策略。真实睡眠/唤醒必须由用户现场手动执行，步骤见 [M6-遗留人工验证步骤](../../release/M6-遗留人工验证步骤.md)。已有 Debug 恢复消息注入/进程挂起证据只覆盖逻辑，不替代真实睡眠 |
| A43 开机启动开关 | 通过（Release） | 默认关闭；真实开关写/删 `HKCU\...\Run\WorkManager`；开启时写入安装归属；重复开启保留同一安装 ID；关闭时清理；未修改其他 Run 值 |
| A44 移动后修复自启 | 通过（Release） | A→B 移动后启动 B，日志出现 `autostart_path_repaired`，Run 值自动指向 B，owner 保留，其他 Run 值未变；随后真实关闭时清理 |
| A45 Toast 默认关闭 | 通过（Release） | 初始无 WorkManager 快捷方式，设置中未开启 |
| A46 Toast 真实显示 | 通过（有观察项） | 开启前披露快捷方式路径和用途；开启后创建归属快捷方式；真实 5 分钟定时提醒 Toast 在桌面显示并被捕获；Toast 应用名为 WorkManager、文案为通用文案；关闭后删除快捷方式。**开启时的即时测试通知没有被屏幕捕获**，该现象尚未定位，不据此判缺陷 |
| A47 通知不含工作信息 | 通过 | 真实 Toast 文本固定「有一项上一工作日复盘待处理」；代码中也是固定常量，不含标题/项目/客户/进度正文 |
| A48 Debug/Release 隔离 | **通过（历史 Debug + 正式 Sentinel 证据；本轮未重跑）** | 2026-12-14 M3 套件：Debug 开启/关闭 Toast 与开机启动后，正式安装的 Run 值、快捷方式哈希和安装归属均未变化。原始验收关注的是通道隔离，不要求 Debug 与 Release 同时运行的竞争场景；本轮不扩大范围构造并发，竞争场景保持未验证边界。产品代码相对 main 未变化，历史证据保留 |
| A49 原生文件对话框 | 通过（Release） | 已实测真实 Windows 文件选择器打开、取消、重新选择，并通过默认程序打开 |

**Toast 即时测试通知的边界：** 日志中有 `[toast] enable_start → shortcut_ready → test_sent → enabled_saved`，但启用后的即时测试通知未出现在捕获的桌面画面中；随后 5 分钟定时提醒的真实 Windows Toast 已捕获（见 `toast-reminder.png`）。因此不把「即时测试通知已显示」写成已经验证；A46 的判定依据是真实定时 Toast 显示。

**A48 的边界：** Debug/正式安装隔离和正式 Sentinel 是上一轮 Debug 证据，产品代码没有变化。原始验收未要求两个通道同时运行的并发竞争，因此本轮保留历史证据、不扩大范围构造并发场景；并发竞争保持“未验证边界”，但不作为 A48 原验收的缺项。不得把历史 Sentinel 证据写成新一轮 Release 实测。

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
| PRD-AT-16 | **通过（Release 真实断网全清单）** | 最终 Release 真实 WLAN 关闭下完成 A10 全 11 项；第一轮核心子集含断网启动/重启；恢复网络后重启读回并新增工作；无远程依赖 |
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
- 发布状态为「待独立审计」；独立审计与用户验收均未进行。未创建 GitHub Release，未合并 PR。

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
| `offline-full-test.ps1 -Root ...\a10-offline-03 -PortMain 9751 -PortVerify 9752`（真实 WLAN 关闭/恢复、最终 Release） | 0 | A10 11 项全清单：断网 53/53、恢复后 23/23、编排 21/21；真实 WLAN Toggle Off/On、ping 失败/成功、重启读回与新增工作；清理仅预览 |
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

### 9.3 A36 历史入口边界与本轮未执行项

- `inspect-m1-01-ui.mjs`、`verify-m3-toast.ps1`、`inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs` 和 M2/M3/M4/M5 历史套件为 **Debug 专用入口**，本轮未运行；其等价 Release 证据和残余边界见 5.3 的覆盖矩阵。历史 Debug 结果仍按 2026-12-14 证据引用。
- M2 的多日期/置顶/自动排序/真实拖动、M3 的受控时钟/睡眠消息注入/Toast 同通道冲突和超时、M4 的固定夹具/归档后快照、M5 的清理执行/失败回滚/五份轮转仍只有历史 Debug 证据或未被最终 Release 重跑；不写成 Release 通过。
- `inspect-m1-02-ui.mjs`、`inspect-m1-03-ui.mjs`、`inspect-m2-min-window.mjs` 的实际 schema 断言为 15；A13 收口轮已把失败提示文字从旧 schema 数字修正为 15，未改变断言。
- `inspect-release-ui.mjs`、`inspect-t1-02-ui.mjs` 仍含 schema 13 断言，本轮未修、未执行；它们是已知的旧 T1 Release 入口边界，不写成通过。
- A13 已由管理员 ProcMon 采集完成（开发自测 PASS，运行时边界见 4.3）；A42 仍为 NOT_VERIFIED。A48 未构造并发竞争场景，原验收未要求并发。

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
| M6-B13（最终收尾轮测试工具） | A10 第一次尝试用文本内容读取 `data-selected-project-count` 属性，等待“1”超时 | 改为读取属性值后重跑；`a10-offline-01` 证据保留，未改产品代码 |
| M6-B14（最终收尾轮测试工具） | A10 第二次尝试断网流程 53/53 通过，但 PowerShell 5.1 以 ANSI 读取 UTF-8 JSON 导致外层汇总误判失败 | 汇总读取改用 `-Encoding UTF8`；`a10-offline-02` 原始记录保留；`a10-offline-03` 全部通过。未改产品代码 |
| M6-B15（A13 收口轮文案） | M1-02/M1-03/M2 最小窗口失败提示仍写 schema 13；M2 头部/A10 标签、M2 探针支持说明/异常提示、seed-m2-schema8.py 的 8→13/0009～0011/user_version=11 说明、verify-m2/verify-m4 注释和 README 中仍有旧 schema/migration 描述 | 只修正文案、注释和错误提示到 schema 15 / migration 0009～0015；实际断言、夹具 SQL 和迁移夹具未改；Node/Python/PowerShell 语法与 `git diff --check` 通过；`inspect-release-ui.mjs`/`inspect-t1-02-ui.mjs` 的旧 schema 13 入口未动 |
| M6-B16（A13 收口轮测试工具） | A13 第一次 UAC 被取消；第二次管理员采集成功，但测试脚本错误地把 `open_attachment` 的 `Result<()>` 返回值 `null` 判为失败，流程在打开附件后中止 | 失败证据和原始 PML/CSV 保留；修正测试检查后 dry-run 47/47、最终管理员采集 47/47；未改产品代码 |

---

## 11. 已知限制、未验证项与风险

1. **M0-06-SUP-01 审计记录已同步，M0-06 仍未关闭：** 独立源代码审查对象为合并提交 `ab57bcf`，结论为通过并保留环境验证限制；同步时 PR #13 仍为 0 review / 0 comment，未新增 GitHub Review 或评论，也未重新执行全部测试。原「独立审计记录缺失」阻塞项已解除；M0-06 只读核验仍独立管理、尚未关闭。
2. **A42 真实整机睡眠：NOT_VERIFIED。** 当前系统仅支持 S3（S1/S2/S0 低电量待机不支持，休眠未启用）；`powercfg /waketimers` 需提升；2026-12-15 用户明确表示本轮无法现场配合，未让机器进入睡眠，也未修改唤醒策略。已有 Debug 恢复信号注入/进程挂起恢复只覆盖逻辑，不替代真实睡眠。用户现场步骤见 [M6-遗留人工验证步骤](../../release/M6-遗留人工验证步骤.md)。
3. **A13 已完成（开发自测通过），但系统/第三方运行时边界保留。** 2026-12-15 管理员 ProcMon 4.21 采集与完整流程 47/47 已完成；WorkManager 业务数据、数据库/WAL/SHM、备份、WebView2 Profile 和写探测均在 D，C 盘 `%LOCALAPPDATA%\EBWebView` 未被触碰，WorkManager 未在 C 盘写入业务数据。C 盘实际 `WriteFile` 14 件全部为 WeType 输入法日志/NVIDIA 驱动状态，进程加载了相应第三方模块；WebView2 运行时在继承的系统 TEMP 创建了一个 `DeleteOnClose` 瞬态文件（本次为 `E:\CodexData\temp`，非 C；普通用户环境通常对应 C 用户 Temp），退出后已不存在；D 盘 NTFS 元数据写入 592 件单列。若独立审计要求所有 WebView2 运行时临时文件也必须在 D，需另行产品修复并重建 Release；本轮未修改产品代码。详见 4.3 与 [A13 证据](M6-assets/final-20261215-02/a13-admin/README.md)。
4. **A10 已完成，清理只验证预览：** 最终收尾轮断网完成 11 项全流程；清理功能只生成预览，没有点击确认或执行实际删除，符合本轮“清理只执行预览”的要求。离线启动/重启由第一轮真实断网核心子集覆盖；两轮合起来不重复执行已完成的子集。
5. **A36 覆盖审计完成但并非全部历史脚本已重跑：** Debug 专用入口、仅历史 Debug 的边界以及 `inspect-release-ui.mjs`/`inspect-t1-02-ui.mjs` 旧 schema 13 入口均已在 5.3/9.3 明列；不把 Debug 证据写成 Release 证据。原始验收未要求的历史并发场景同样不扩大范围。
6. **A17/A18/A20/A21/A22～A34 部分详细项复用旧证据：** 均为 2026-12-14 同一产品代码上的证据，部分为 Debug；最终重建二进制只重跑了 A16 完整性、A19 损坏库、A35、A29/A30/A31/A32 部分 Release 流程等。没有把旧测试写成本轮重新执行。
7. **A48 Debug/Release 隔离：** 依赖历史 Debug + 正式 Sentinel 证据，双通道并发竞争未验证；原 A48 验收要求是通道隔离而非并发竞争，本轮不扩大范围，也不把历史证据写成新一轮 Release 实测。
8. **Toast 即时测试通知未被捕获：** 真实 5 分钟定时 Toast 已显示并截图；即时测试通知现象未定位，未写成已验证。
9. **150% DPI 默认窗口物理高度略高于 1080 屏幕：** 约 1095px，可最大化/调整；无横向溢出。是否接受需要用户确认。
10. **DEC-029 TOCTOU 残余风险：** 延续既有记录，本轮未做路径安全架构重构。
11. **旧 M6 证据文件状态：** `M6-assets/m6-01`～`m6-04/evidence.json` 保留为历史快照；其中旧 A38/A39/A43/A44/A46/A49 的 NOT_VERIFIED 状态不代表 2026-12-15 最终复核结果，最终以本报告、`final-20261215/` 和 `final-20261215-02/` 为准。

---

## 12. 证据索引

### 12.1 仓库内最终证据

| 内容 | 位置 |
|---|---|
| 2026-12-15 最终证据汇总（JSON） | [final-20261215/evidence.json](M6-assets/final-20261215/evidence.json) |
| 最终脱敏截图与说明 | [final-20261215/README.md](M6-assets/final-20261215/README.md) |
| 2026-12-15 最终收尾轮 A10 汇总（JSON） | [final-20261215-02/a10-offline-summary.json](M6-assets/final-20261215-02/a10-offline-summary.json) |
| 2026-12-15 最终收尾轮 A10 脱敏截图与说明 | [final-20261215-02/README.md](M6-assets/final-20261215-02/README.md)、`a10-*.png` |
| 2026-12-15 A13 管理员 ProcMon 采集（脱敏阅读副本） | [final-20261215-02/a13-admin/README.md](M6-assets/final-20261215-02/a13-admin/README.md)、[a13-verdict.json](M6-assets/final-20261215-02/a13-admin/a13-verdict.json)、[a13-flow.json](M6-assets/final-20261215-02/a13-admin/a13-flow.json)、[a13-process-tree.json](M6-assets/final-20261215-02/a13-admin/a13-process-tree.json)、筛选事件 CSV 与截图 |
| 上一轮 A13/A42 能力限制证据（历史快照；脱敏） | [final-20261215-02/capability-observations.json](M6-assets/final-20261215-02/capability-observations.json) |
| 最终收尾轮证据哈希清单 | [final-20261215-02/SHA256SUMS](M6-assets/final-20261215-02/SHA256SUMS)、[final-20261215-02/RAW-EVIDENCE-SHA256SUMS.txt](M6-assets/final-20261215-02/RAW-EVIDENCE-SHA256SUMS.txt) |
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
| A10 最终收尾轮真实断网全清单 | `D:\WorkManager-test-data\M6-final-20261215-02\a10-offline-03\evidence` |
| A10 前两次测试工具失败（保留） | `D:\WorkManager-test-data\M6-final-20261215-02\a10-offline-01`、`a10-offline-02` |
| 上一轮 A13/A42 能力原始证据（历史快照） | `D:\WorkManager-test-data\M6-final-20261215-02\evidence\capability-observations.json` |
| A13 管理员 ProcMon 采集原始证据 | `D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`（PML 446,702,494 字节、CSV 156,102,228 字节；原始清单 956 个文件，SHA-256 `F8C8C865D3B18EFE4FF1ED85A5D1ED84E9FEAA1B072234E38C47EB2C518E1DE1`） |
| 最终收尾轮一次性脚本 | `D:\WorkManager-test-data\M6-final-20261215-02\scripts` |
| 原生文件对话框 | `D:\WorkManager-test-data\M6-audit-20261215-01\native-dialog\evidence` |
| DPI 复核 | `D:\WorkManager-test-data\M6-audit-20261215-01\dpi-test\evidence` |
| 管理员/睡眠/ProcMon 能力证据 | `D:\WorkManager-test-data\M6-audit-20261215-01\power-and-audit-evidence.txt` |
| 最终构建日志 | `D:\WorkManager-test-data\M6-audit-20261215-01\logs` |
| 旧 M6 证据目录（D 盘） | `D:\WorkManager-test-data\m6-03-m2ui-20261214`、`m6-03-m4ui-20261214`、`m6-03-m5ui-20261214`、`m6-04-m3ui-20261214` 等 |

### 12.3 历史报告

- [M0-06-SUP-01 报告](M0-06-SUP-01-REPORT.md)：第 11 节记录独立源代码审查通过（保留环境验证限制）；M0-06 只读核验仍未关闭
- 2026-12-14 M6 报告：Git 提交 `9cbcf7bca0c6b6583c9499035ab34854c527790e` 中的 `docs/testing/reports/M6-REPORT.md`
- PR #13：<https://github.com/shuaikun853-dev/work-kanban/pull/13>（MERGED；原正文写独立审计尚未进行，同步时仍无 GitHub Review/评论；独立审查记录见 M0-06-SUP-01 报告第 11 节）

---

## 13. 是否具备交给独立审计的条件

**最终收尾轮与 A13 收口轮已完成开发侧可完成的验证与证据收口，材料可作为独立最终审计的输入；独立审计尚未进行，这不等于审计通过或用户验收通过。** 已完成的工作：

- 最终 Release 构建、便携包、故障路径、目录移动；
- A10 真实断网 11 项完整流程、断网启动/退出/重启、后台提醒；
- A13 管理员 ProcMon 逐进程文件写入审计（完整流程 47/47，WorkManager 业务数据在 D；运行时边界单列）；
- A35 真实 Debug 启动进程内故障注入；
- 托盘菜单真实点击、Toast 实时显示、开机启动开关与移动后修复；
- 原生 Windows 文件选择器；
- DPI 100%/125%/150% 实测与恢复；
- 备份恢复、Minimal Window（100% DPI）、A→B 数据保留；
- A36 历史验证入口覆盖矩阵、M0-06-SUP-01 独立代码审查记录同步；
- 发布说明、用户验收清单、遗留人工验证步骤、脱敏证据。

**提交独立最终审计时必须连同以下未验证边界一并审阅：**

1. A13 已完成管理员 ProcMon 采集（开发自测通过）；WorkManager 业务数据在 D，C 盘实际写入为 WeType/NVIDIA 第三方运行时，WebView2 运行时在继承系统 TEMP 创建瞬态文件（本次非 C）、D 盘 NTFS 元数据写入均已单列。若独立审计要求 WebView2 运行时临时文件也必须在 D，需另行修复并重建 Release。
2. A42 真实整机睡眠为 NOT_VERIFIED，需要用户现场手动睡眠/唤醒，不要求 RTC 自动唤醒；未修改系统唤醒策略。
3. A36 覆盖审计已完成，但并非所有历史脚本都在最终 Release 重跑；仅 Debug 边界和旧 T1 schema 13 入口已明确列出。
4. M0-06 只读核验仍独立管理、尚未关闭；M0-06-SUP-01 审计记录不替代它。PR #13 无新增 GitHub Review/评论。
5. 用户本人验收尚未进行（操作清单和 A42 人工步骤已提供；A13 已完成开发侧采集）。
6. A17/A18/A20/A21 及部分 M5 清理/备份细节仍引用 2026-12-14 历史证据，未在最终重建二进制上全部重跑。

**当前 PR：** OPEN、非 Draft、mergeable；未合并。**未创建 GitHub Release。** 以上状态由开发代理自测提供，不代替独立审计或用户验收。

---

## 14. 用户可以直接打开哪个 EXE 验收

在用户确认后，可以从最终 ZIP 解压到 D 盘独立目录开始验收：

`D:\工作事项看板\target\release\WorkManager-portable-0.1.0.zip`

解压后为 `WorkManager.exe`、`使用说明.txt`、`第三方许可证说明.txt`。最终审计时实际使用的解压副本位于：

`D:\WorkManager-test-data\M6-audit-20261215-01\fresh-zip-20261215\WorkManager-portable-0.1.0\WorkManager.exe`

推荐用户使用 ZIP 重新解压到自己的验收目录，并核对 SHA-256
`7AD4BD63E60F2FB5FAFFA2431D0E996D99C3B80BB73F22A613BA6D6D90F85120`；不要把审计测试目录中的虚构数据当作正式使用数据。

A13 已完成管理员 ProcMon 采集，证据见 [A13 证据目录](M6-assets/final-20261215-02/a13-admin/README.md)。A42 真实睡眠/唤醒的手工步骤见 [M6-遗留人工验证步骤](../../release/M6-遗留人工验证步骤.md)。A42 可使用 `D:\WorkManager-test-data\M6-final-20261215-02\a10-offline-01\app\WorkManager-portable-0.1.0\WorkManager.exe` 这个保留的虚构待复盘测试副本（含 2026-12-14 待复盘记录）；若不在 2026-12-15 执行，需先为执行日上一工作日准备未完成复盘，且只用隔离测试数据，不接触正式数据。
