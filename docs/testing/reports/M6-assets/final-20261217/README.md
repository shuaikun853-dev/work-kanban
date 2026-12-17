# M6 最终收口证据（2026-12-17，Asia/Shanghai）

本目录记录 A13 根因修复后的合并前最终候选验证。当前状态与用户授权/豁免见 [M6 测试报告](../../M6-REPORT.md) 新增的 2026-12-17 收口节和 [DECISIONS.md](../../../../decisions/DECISIONS.md) DEC-043。机器可读摘要见 [evidence.json](evidence.json)。

## 受测版本与隔离

- 代码提交：`9a2e5db4c3780dbeb65c0e537e2d634a7399b927`；树：`55a856296a0311e94c8ef332a51207bd84894b0b`。
- 受测包为候选 ZIP `target/release/WorkManager-portable-0.1.0.zip` 的全新解压副本（D 盘隔离目录）。
- 候选 EXE：13,914,112 字节，SHA-256 `891F38C361EF7E9D9128C18E28D7A6857CF80552A40A1BB2CAD2D2C197E9EF53`。
- 候选 ZIP：4,928,635 字节，SHA-256 `B97A5C3F66475AD687990A5E453E986149375F64A8DAE2DA7DD572C9E9DF0E92`。
- 原始日志、JSON 与隔离数据位于 `D:\WorkManager-test-data\M6-release-20261217-01\`；未读取、运行或覆盖 `D:\WorkManager` 的真实工作数据。
- ZIP 解压后仅有 `WorkManager.exe`、`使用说明.txt`、`第三方许可证说明.txt` 三个文件，无 `data/`、数据库、日志或测试数据。

## A13 根因修复与运行时证据

修复在 `src-tauri/src/lib.rs` 与 `crates/workmanager-core/src/portable_paths.rs`：先解析便携路径并校验/创建全部目录（包含 `data\temp` 写探针），然后在 `tauri::Builder`/WebView2 首次初始化之前对当前进程设置 `TEMP`、`TMP`；仅影响当前进程及后续子进程，不修改用户级或系统级环境变量。启动失败会在设置环境变量前退出。Rust 1.100 的 `std::env::set_var` 文档明确 Windows 上单线程和多线程均 sound；实际调用仍位于 WebView2/子进程创建之前。

- **错误继承值对照测试（移动前，23/23 通过）**：测试把子进程继承的 `TEMP`/`TMP` 故意设为 D 盘隔离的诱饵目录；真实 Release 启动后，通过只读 PEB 探针测得 WorkManager 进程的 `TEMP`/`TMP` 为 EXE 同级 `data\temp`，6/6 个 WebView2 子进程同样为 `data\temp`。诱饵目录始终 0 文件、元数据未变；`data\temp` 运行中观察到 1 个 `DeleteOnClose` UUID `.tmp` 瞬态文件，正常退出后消失（0 文件）。用户级/系统级 `TEMP`/`TMP` 前后不变。`data` 下 6 个一级目录及 `cache\webview2`、数据库均创建；退出码 0；schema 15、`integrity_check=ok`、外键 0 违规、15 条 migration。
- **整目录 A→B 移动（40/40 必须检查通过）**：真实 Release 在 A 创建项目、工作事项、子任务、每日计划、当前工作、进度、附件记录和手动备份；正常退出（0）后整目录移动到 B；B 读取全部数据后新增事项并退出（0）；B 重启再次读取（0）。A 原路径消失，数据根、数据库与 WebView2 路径均指向 B；外部附件原件哈希不变。实现见原始 `move-test\evidence\move-summary.json`。
- **移动后（23/23 通过）**：在移动后的 B 路径再次以错误继承 TEMP/TMP 启动；WorkManager 进程与 6/6 个 WebView2 子进程的 `TEMP`/`TMP` 均自动指向 B 的 `data\temp`；诱饵 0 文件，B 的 `data\temp` 观察到 1 个瞬态 UUID `.tmp`，退出后 0 文件；数据库 schema 15、完整性与外键检查正常。
- **`data\temp` 不可写异常路径（18/18 通过）**：对已初始化隔离副本的 `data\temp` 临时施加当前用户拒绝写 ACL，以错误继承 TEMP/TMP 启动。应用在初始化 WebView2 前显示原生错误对话框「WorkManager 启动失败」，错误码 `directory-inspect-failed`（真实存储位置检查因 ACL 拒绝访问），说明「便携数据目录不可用，已停止启动」并定位 `data\temp`；进程退出码 1，0 个子进程，数据库字节/SHA-256 未变化，应用进程环境仍是继承的诱饵值（证明未先改 TEMP/TMP 再校验），ACL 已在 finally 恢复且可重新写入。

## 2026-12-17 其他自动化结果（同一候选）

| 项目 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo check --workspace --all-targets` | 退出码 0 |
| `cargo test --workspace --no-fail-fast` | 退出码 0；364 passed / 0 failed / 2 ignored；含新增回归（`database_fail_closed` 9/9、`process_temp_env` 1/1） |
| `npm run check` | 退出码 0；svelte-check 0 错误/0 警告；Node 契约与 Design Token 测试 163 项通过；Design Token 静态扫描 42 文件 0 违规 |
| `npm run build` | 退出码 0 |
| `verify-release-portable.ps1`（解压 ZIP 的 EXE） | 退出码 0；107 = 91 PASS + 0 FAIL + 1 WARN + 15 INFO；schema 15、完整性 ok、外键 0；WARN 仍为验证前已存在的 C 盘 `EBWebView` 目录未归因，不写成 PASS |
| `verify-release-faults.ps1`（解压 ZIP 的 EXE） | 退出码 0；73 = 64 PASS + 0 FAIL + 0 WARN + 9 INFO；覆盖损坏库、零字节库、路径阻塞、数据库路径为目录、数据库目录 ACL 拒绝 |
| `git diff --check`（相对远端基线 `6439b95`） | 退出码 0 |
| 2026-12-16 同代码提交的 A10 真实验证复用 | 断网 53/53、网络恢复后 23/23、总编排 21/21，全部通过；本轮未重新切换 Wi-Fi/网络状态，也未冒充本轮新跑 |
| A42 及其他人工项 | 按 DEC-043 用户豁免，不作为本轮自动化通过；历史短睡眠等证据仅按其适用版本保留 |

## 证据保留与边界

- 根目录 `D:\WorkManager-test-data\M6-release-20261217-01\logs\` 保存构建、测试与脚本运行日志；`release-portable\summary.json`、`release-faults\summary.json`、`move-test\evidence\move-summary.json`、`temp-boundary-before-move-02\evidence\temp-boundary-summary.json`、`temp-boundary-after-move\evidence\temp-boundary-summary.json`、`temp-unwritable-test-02\evidence\temp-unwritable-summary.json` 为各脚本原始结果。
- 过程中保留两次测试脚本自身问题的原始记录：`temp-boundary-before-move` 首次因 PowerShell 将环境探针数组包成 `{value,Count}` 导致形状断言失败（实际 6 个 WebView2 环境均已正确），修正探针结果展开后 `temp-boundary-before-move-02` 通过；`temp-unwritable-test` 首次把合法错误集合写窄为仅 `directory-not-writable`，产品实际 fail-closed 为 `directory-inspect-failed`，按相同的 `directory-not-writable|directory-create-failed|directory-inspect-failed` 稳定错误集合修正后 `temp-unwritable-test-02` 通过。均为测试脚本问题，不计为产品失败或伪造通过。
- 未重新执行管理员级 ProcMon 全事件采集（当前会话非管理员，需要 UAC 人工确认；按 DEC-043 豁免并明确披露）。本轮自动化验证未预先给应用设置正确的 TEMP/TMP：测试开头故意注入错误 D 诱饵路径，由产品自身改正；并通过进程 PEB 环境读取与诱饵/便携目录实际写入观察交叉验证。
- 旧 2026-12-16 独立审计对 `6439b953` 的 A13 BLOCKED 结论保留为历史，不改写成通过；修复后未进行重复独立审计，按用户豁免由自动化回归与代码自查完成。所有合并后正式构建的实际文件哈希以 GitHub Release v0.1.0 及其校验文件为准。
