# A13 逐进程文件写入审计（最终 Release，2026-12-15）

**结论（开发自测）：PASS，仅限 WorkManager 业务数据边界。**

管理员权限下的 ProcMon 真实采集已完成；WorkManager 的业务数据、数据库/WAL/SHM、备份、日志/临时写探针、配置探测和 WebView2 Profile 均在 D 盘便携目录内。便携目录之外没有发现 WorkManager 业务数据写入。C 盘、继承的系统 TEMP、NTFS 卷元数据中的其他写入均已按真实路径单独列出，不作为“WorkManager 业务数据”混算。

**这不是独立审计结论，也不代表用户验收。**

## 受测产物

- 版本：WorkManager 0.1.0
- EXE：`D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\app\WorkManager-portable-0.1.0\WorkManager.exe`
- EXE SHA-256：`9BF5306ABA8B6C3220DA096FD21F1BE9DA9AB09BBE72F10ECE9E69F33D849337`
- 来源 ZIP SHA-256：`7AD4BD63E60F2FB5FAFFA2431D0E996D99C3B80BB73F22A613BA6D6D90F85120`
- 隔离目录：`D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`
- 测试数据：`seed-a10.py` 写入的虚构项目/工作事项/到期档案；未访问 `D:\WorkManager` 正式目录，未读取真实用户数据。

## 方法与执行过程

- 管理员：通过 Windows UAC 将 ProcMon 包装脚本提升；ProcMon 版本 **4.21**。
- 采集：官方 Sysinternals Process Monitor，`/AcceptEula /Quiet /Minimized /NoFilter /BackingFile` 全事件采集，结束后 `/Terminate`，再以 `/OpenLog ... /SaveAs ...` 导出 CSV。采集前后均保留自检记录。
- 采集窗口：`2026-12-15 19:39:37` 至 `19:39:55`（Asia/Shanghai）；应用在采集开始后启动，完整流程结束并正常退出。
- 流程：启动 → 创建虚构项目与两条工作事项 → 编辑并保存 → 关联并打开虚构附件（记事本）→ 安排今天 → 开始工作 → 切换当前工作 → 暂时跳过 → 创建手动备份 → 打开清理预览但不执行删除 → 关闭窗口隐藏到托盘 → 通过真实托盘图标重新打开 → 数据库完整性检查 → 完全退出。
- 流程自测结果：**47/47 PASS**；应用进程退出码 **0**；无强制结束。
- 托盘重新打开由真实托盘图标的 MSAA 默认动作完成（图标名 `WorkManager · 1 项复盘待处理`），不是直接调用窗口显示接口。

## 进程树（实际采集）

- WorkManager.exe：PID **22192**，父 PID 11872；可执行文件与最终 Release 副本一致。
- 其启动的 msedgewebview2.exe 子进程：
  - 浏览器进程 PID **38396**（父 PID 22192）；
  - 渲染/GPU/工具等子进程 PID 13264、19276、20268、27820、33232（父 PID 38396）。
  - 全部 6 个 WebView2 进程的命令行 `--user-data-dir` 均指向：`D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\app\WorkManager-portable-0.1.0\data\cache\webview2\EBWebView`。
- 打开附件产生的其他子进程：notepad.exe PID **32964**，父 PID 22192；命令行打开的是 `...\files\a13-fake-attachment.txt`。Notepad 是独立程序，不纳入 WorkManager/WebView2 文件写入主统计。
- 同一时刻另有 12 个 WebView2 进程（WeType 输入法相关，PID 14116、14148、14280、14288、14892、14904、14912、14992、15028、15140、15192、15364），其父进程和/或 profile 不属于 WorkManager，已按 PID/进程树排除，不作为 WorkManager 子进程统计。

证据：`evidence\a13-process-tree.json`、`evidence\a13-process-tree.csv`、`evidence\process-tree-snapshots.jsonl`（45 次进程快照）。

## 文件写入分类

### WorkManager 业务数据（全部 D 盘便携目录）

- 数据库目录：`data\database\`；采集期间实际出现并写入 `work.db`、`work.db-wal`、`work.db-shm`、`.work.db.init.lock`。
- 手动备份：`data\backups\workmanager-backup-20261215T113947091-ef8d.db`，282,624 字节。
- WebView2 Profile：`data\cache\webview2\EBWebView\`；采集期间 WebView2 的 4,160 个目标焦点文件事件（含创建/写入/重命名/属性）均在该目录内。
- 日志、缓存、临时、配置写探测：
  - `data\logs\.workmanager-write-probe-22192-...`
  - `data\temp\.workmanager-write-probe-22192-...`
  - `data\cache\.workmanager-write-probe-22192-...`
  - `data\backups\.workmanager-write-probe-22192-...`
  - `data\database\.workmanager-write-probe-22192-...`
  - `data\config`（仅创建/探测目录，未发现持久化文件；业务设置保存在 SQLite）。
  这些探针文件在启动可写性检查中使用，均在便携目录内。
- 附件：原始文件只读打开，路径为 `...\files\a13-fake-attachment.txt`；流程前后 SHA-256 均为 `7D9BB397029BA9B85269A5E6A45D68C889E872B66DA250848E147042D7A9B85B`，未修改。
- 退出后数据库复核：`integrity_check=ok`，外键违规 0，`user_version=15`，15 条 migration 齐全。
- 退出后、postflight 只读探针前的目录列举中只有 `work.db` 与 `.work.db.init.lock`；采集期间 ProcMon 明确记录 `data\database\work.db-wal`、`data\database\work.db-shm` 的创建和写入；postflight 只读探针后又观察到 SQLite 侧车文件，侧车最终存在状态受探针影响，采集期间的逐进程路径以 ProcMon 事件为准。

### C 盘（全部为第三方或共享运行时写入，未发现 WorkManager 业务数据）

- `C:\Users\<user>\AppData\Local\EBWebView` **未被** WorkManager 或任何已归属的 WebView2 进程访问；其创建时间仍为 2024-07-15，最后修改时间仍为 2026-12-04。
- `C:\Users\<user>\AppData\Local\WorkManager`、`C:\Users\<user>\AppData\Local\com.workmanager.portable`、`C:\Users\<user>\AppData\Roaming\WorkManager`、`C:\Users\<user>\AppData\Roaming\com.workmanager.portable` 均不存在。
- 实际 `WriteFile` 事件共 **14** 个，全部为第三方运行时：
  - `C:\Users\<user>\AppData\LocalLow\Tencent\WeType\MM_TIP_20261215.xlog`：12 个（WorkManager.exe PID 22192 5 个，msedgewebview2.exe PID 38396 7 个）。进程已加载 WeType TSF 模块 `C:\Windows\System32\wetype_tip.dll`、`C:\Program Files\Tencent\WeType\WetypeCore_3.0.1.35\x64\wetype_tip_core.dll`、`CrashRpt1500.dll`；该路径属于 WeType 输入法自身日志，不是 WorkManager 业务数据。
  - `C:\ProgramData\NVIDIA Corporation\Drs\nvAppTimestamps`：2 个（msedgewebview2.exe GPU 进程 PID 13264）。进程已加载 NVIDIA 驱动模块 `nvldumdx.dll`、`nvwgf2umx.dll`、`nvgpucomp64.dll`（路径位于 `C:\Windows\System32\DriverStore\FileRepository\nvltsig.inf_amd64_...`）；该路径属于 NVIDIA 驱动状态。
- 另外存在带写意图的 `CreateFile`（包括目录探测、NVIDIA DXCache/DRS 缓存打开和 WeType 日志路径打开），这些不是 WorkManager 业务数据写入；详见 `evidence\a13-c-drive-events.csv` 与 `evidence\a13-write-like-outside-portable.csv`。
- 未观察到 WorkManager 或已归属 WebView2 进程在 C 盘创建/写入任何 WorkManager 项目、工作事项、数据库、备份、设置或附件记录。

### 系统 TEMP（WebView2 运行时，单列边界）

- 测试进程继承的 `TEMP/TMP` 为 `<inherited-TEMP>`（DSH 运行环境；不是当前用户的默认 C 盘 Temp）。
- msedgewebview2.exe PID 38396 在 `2026-12-15 19:39:41` 于继承 TEMP 中创建/覆盖了一个 `DeleteOnClose` 临时文件：
  `<inherited-TEMP>\084657ee-7cb3-4907-aaaf-2ebcaa4425e3.tmp`。
- 该文件由 WebView2 运行时使用，退出后已不存在；没有 WorkManager 业务数据写入该路径。按原 M6 人工步骤“Windows/WebView2 运行时本身的共享组件写入单独标明”的口径，该事件单独记录为运行时边界。
- **边界提示：** 在普通 Windows 用户环境中，`%TEMP%` 通常在 `C:\Users\<用户>\AppData\Local\Temp`；如果独立审计或最终验收要求 WebView2 运行时的所有临时文件也必须物理落在便携 `data\temp`，则需要产品侧另行设置 WebView2/进程 TEMP，并重建 Release 复测。本轮未修改产品代码。

### D 盘便携目录之外

- 除上述 C 盘/系统 TEMP 项外，D 盘便携目录之外没有 WorkManager 业务数据写入。
- 采集到 D 盘 NTFS 卷元数据写入事件：`D:\$LogFile` 409、`D:\$ConvertToNonresident` 108、`D:\$Mft` 75（合计 592 个 `WriteFile` 事件）。这是文件系统卷元数据，不是应用创建的业务文件；`evidence\a13-write-like-outside-portable.csv` 保留原始事件。
- D 盘目录枚举/路径探测事件（如 `a13-admin`、`files` 目录）为只读/目录打开，不构成业务数据写入。

## 证据路径与哈希

原始证据根：`D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`

- 原始 PML：`procmon\a13-full.pml`，446,702,494 字节，SHA-256 `73FBD733EE2CE46F68283BAFA1A05A80BA55FCC72149CA63088FEC55CE7CAB7F`
- 原始 CSV：`procmon\a13-full.csv`，156,102,228 字节，SHA-256 `0AA0E347410B1F1292D4AAF7990C7B16E2B8D22882367FF52166066F3D54363B`
- 采集前自检：`procmon\a13-selftest.pml`、`procmon\a13-selftest.csv`
- 采集与导出记录：`procmon\capture-result.json`
- 流程证据：`evidence\a13-flow.json`、`evidence\a13-session.json`、`evidence\a13-health-before.json`、`evidence\a13-health-after-reopen.json`、`evidence\a13-tray-helper.stdout.json`
- 进程树：`evidence\a13-process-tree.json`、`evidence\a13-process-tree.csv`、`evidence\process-tree-snapshots.jsonl`
- 文件事件明细：`evidence\a13-target-file-events.csv`、`evidence\a13-required-ops-events.csv`、`evidence\a13-c-drive-events.csv`、`evidence\a13-write-like-outside-portable.csv`
- 分析与第三方模块：`evidence\a13-analysis.json`、`evidence\a13-raw-facts.json`、`evidence\a13-postflight.json`、`evidence\a13-verdict.json`
- 截图：`evidence\a13-after-cleanup-preview.png`、`evidence\a13-after-tray-reopen.png`
- 证据清单：`RAW-EVIDENCE-SHA256SUMS-A13.txt`（本目录相对路径）

## 采集历史（保留，不覆盖）

- `attempt-01-uac-canceled\`：第一次 UAC 请求被系统返回“操作已被用户取消”，未启动应用、未采集；保留证据。
- `attempt-02-flow-check-failed\`：第二次管理员 ProcMon 采集成功，但测试脚本错误地把 `open_attachment` 的 `Result<()>` 返回值 `null` 判定为失败，流程在打开附件后中止；原始 PML/CSV、应用数据和失败流程被保留。该失败是测试工具断言错误，不是产品缺陷。修正检查后未重写失败记录。
- `dryrun-01\`：无 ProcMon 的完整流程预演，47/47 PASS；仅作为流程稳定性预检。
- `tray-test-app\`、`tray-test-app2\`：托盘自动化预检副本。

## 结论边界

- **A13（开发自测）通过：** WorkManager 业务数据、数据库/WAL/SHM、备份、WebView2 Profile、写探测文件和附件读取路径均在 D 盘便携目录；便携目录之外没有 WorkManager 业务数据写入。
- **未关闭的运行时边界：** WebView2 运行时在继承的系统 TEMP 创建瞬态文件；正常用户环境的 `%TEMP%` 通常位于 C 盘。WeType 输入法和 NVIDIA 驱动在自身进程上下文中写入各自 C 盘日志/缓存也均已单列。
- **独立审计、用户验收和最终合并授权：** 均未进行；本文件不构成独立审计通过或用户验收通过。

## 仓库内证据副本说明

- 本目录是 A13 证据的脱敏阅读副本；完整原始证据保存在 `D:\WorkManager-test-data\M6-final-20261215-02\a13-admin\`。
- 原始证据清单 `RAW-EVIDENCE-SHA256SUMS-A13.txt` 覆盖 D 原始根目录内的 956 个文件，清单 SHA-256：`F8C8C865D3B18EFE4FF1ED85A5D1ED84E9FEAA1B072234E38C47EB2C518E1DE1`。
- 仓库内 JSON/CSV 副本对 `C:\Users\<user>`、继承 TEMP 等本机路径做了脱敏，其 SHA-256 可能与 D 原始文件不同；原始文件完整性以 D 原始清单为准。
- 原始 PML/CSV、完整 WebView2 Profile、失败尝试和预检目录未全部复制到仓库；原始清单和 D 目录保留全部文件。
- 旧 `final-20261215-02/SHA256SUMS`、`RAW-EVIDENCE-SHA256SUMS.txt` 和 `final-collation-summary.json` 保持原样，作为上一轮历史证据，不因本轮 A13 收口改写。
