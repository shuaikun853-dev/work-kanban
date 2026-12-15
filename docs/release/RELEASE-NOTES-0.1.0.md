# WorkManager 0.1.0 发布说明（M6）

**版本：** 0.1.0（来自 `src-tauri/tauri.conf.json`，未修改）
**发布阶段：** M6-06
**发布类型：** Windows 10 绿色便携版（解压即用，无安装器、无自动更新）
**产品代码基线：** main `6d67d56d598475885770947be7715a92568cfdeb`（PR #28 未修改 `src/`、`src-tauri/`、`crates/`，产品代码 diff 为空）
**最终构建 HEAD：** `9cbcf7bca0c6b6583c9499035ab34854c527790e`
**固定基线：** main `6d67d56d598475885770947be7715a92568cfdeb`
**PR：** [#28](https://github.com/shuaikun853-dev/work-kanban/pull/28)（OPEN，未合并）

## 产物

| 项目 | 值 |
|---|---|
| 构建命令 | `npm run tauri -- build --no-bundle` |
| 目标平台 | Windows 10 x86_64 |
| EXE | `WorkManager.exe`，13,912,576 字节 |
| EXE SHA-256 | `9BF5306ABA8B6C3220DA096FD21F1BE9DA9AB09BBE72F10ECE9E69F33D849337` |
| 便携目录 | `target/release/portable/WorkManager-portable-0.1.0/`（EXE、使用说明、第三方许可证说明） |
| ZIP | `target/release/WorkManager-portable-0.1.0.zip`，4,928,195 字节 |
| ZIP SHA-256 | `7AD4BD63E60F2FB5FAFFA2431D0E996D99C3B80BB73F22A613BA6D6D90F85120` |
| 候选文件位置 | D 盘仓库内 `target/release/`（构建产物被 Git 忽略，不提交仓库） |

2026-12-14 初始构建记录的 EXE `14ACDFE3…` / ZIP `F2FFB54C…` 是重建前的哈希；2026-12-15 在相同产品代码上重新构建后的最终候选为上述 `9BF5306A…` / `7AD4…`。最终 Release 实机验证均使用最终 ZIP 解压副本，详见 [M6 测试报告](../testing/reports/M6-REPORT.md)。

## 数据与运行前提

- 数据根目录为 EXE 同级 `data/`；数据库 `data/database/work.db`，备份 `data/backups`。
- 只允许 D 盘本地目录；路径异常或不可写时显示「WorkManager 启动失败」并退出，不回退 C 盘。
- 需要 Microsoft Edge WebView2 Runtime（常青版）；本包不联网下载、不捆绑。
- 数据库为普通 SQLite，**未加密**。

## 本轮最终复核摘要（2026-12-15）

- Release 便携验证：`107 = 91 PASS + 0 FAIL + 1 WARN + 15 INFO`，`overall=PASS`，退出码 0。15 个 INFO 是环境/前置/证据记录，不是 SKIP；WARN 是 C 盘既有 `EBWebView` 目录来源未确认，保留为 WARN。
- Release 故障路径：`73 = 64 PASS + 0 FAIL + 9 INFO`，`overall=PASS`，退出码 0；覆盖损坏库、零字节库、`data` 被同名文件阻塞、数据库路径为目录、ACL 拒绝写入及恢复。
- 最终 Release 目录 A→B 移动：数据、子任务、计划、当前工作、进度、附件、手动备份和 WebView2 profile 保留；A/B/B 重启退出码均为 0；附件原文件哈希不变。
- 最终 Release T1-04：主 UI 107/107、最小窗口 11/11、故障 13/13、持久化 15/15、DB 探针 71/71，子进程退出码全 0。
- 最终 Release M1-01：真实 UI 创建/编辑/校验、退出重启持久化、历史页、报表页通过（main 34 + restart 25 检查）。
- 真实断网：第一轮真实关闭 Wi-Fi 后完成 Release 启动、核心子集读写、手动备份/恢复、退出重启和后台提醒；最终收尾轮在最终 Release 上真实关闭 WLAN 后补齐 A10 全部 11 项（创建后编辑、多项目批量、当前工作切换、暂时跳过、复盘开始/逐项确认/完成、周报/月报、附件关联、清理预览），断网 53 项、恢复后 23 项、编排 21 项检查全通过；恢复网络后重启读回并新增工作。清理只预览，未执行删除。
- A35：最终 Debug 真实启动进程内故障注入：恢复失败后停止写入、只读回滚状态保留、重启恢复并可继续写入（三个进程退出码均 0）。Release 无该后门。
- A13：2026-12-15 通过 UAC 临时提升 ProcMon 4.21，在最终 Release 隔离副本上采集完整流程 47/47（应用退出码 0）；WorkManager 业务数据、数据库/WAL/SHM、备份、WebView2 Profile 和写探测均在 D；C 盘无 EBWebView/WorkManager 业务数据写入，C 盘实际 `WriteFile` 14 件仅由 WeType 输入法/NVIDIA 驱动运行时写入；WebView2 运行时继承系统 TEMP 的瞬态文件（本次非 C，普通用户环境通常对应 C 用户 Temp）、第三方模块写入和 D 盘 NTFS 元数据单列。
- Windows 集成：真实鼠标关闭隐藏、托盘打开/退出、真实定时 Toast、开机启动开关及目录移动后路径修复、原生 Windows 文件选择器和默认程序打开均实机验证。
- DPI：100%/125%/150% 下 `devicePixelRatio=1/1.25/1.5`，主要页面无横向溢出；测试后恢复 100%（DPR=1、窗口 DPI 96）。
- 2026-12-14 同产品代码的 M5 142/142、M2 338 PASS/1 SKIP、M3 82/82、M4 83/83、迁移失败回滚和 WAL 恢复等作为历史证据引用；本轮未全部在最终重建二进制上重跑。
- A36 历史验证入口覆盖矩阵已完成：Debug 专用入口、Release 等价证据和残余历史边界逐项列明，不把 Debug 证据写成 Release 重跑。
- M0-06-SUP-01 独立源代码审查记录已同步：审查对象为合并提交 `ab57bcf`，结论为通过并保留环境验证限制；未在 PR #13 新增 GitHub Review 或评论，M0-06 只读核验仍未关闭。
- 质量门禁（历史同产品代码）：`cargo fmt --all -- --check`、`npm run check`、`npm run build`、`cargo check --workspace --all-targets`、`cargo test --workspace --no-fail-fast`（38 套件，362 passed / 0 failed / 2 ignored）均通过；本轮重新执行 Release/Debug 构建和 `git diff --check`。

## 已知限制与未验证项

完整列表及边界见 [M6 测试报告](../testing/reports/M6-REPORT.md) 第 11 节。当前仍包括：

- A42 真实整机睡眠/唤醒仍为 **NOT_VERIFIED**：2026-12-15 用户明确表示本轮无法现场配合，未执行睡眠或修改唤醒策略。需要用户现场按 [M6 遗留人工验证步骤](M6-遗留人工验证步骤.md) 手动测试。
- A13 已完成管理员 ProcMon 采集（开发自测 PASS，仅限 WorkManager 业务数据边界），但保留了运行时边界：WebView2 运行时在继承系统 TEMP（本次非 C）创建了 `DeleteOnClose` 瞬态文件，正常用户环境 `%TEMP%` 通常位于 C；WeType 输入法/NVIDIA 驱动在 WorkManager/WebView2 进程上下文中的自有写入也已单列。若独立审计要求所有 WebView2 运行时临时文件也必须在 D 便携 `data\temp`，需另行修复产品并重建 Release。详见 [A13 证据](M6-assets/final-20261215-02/a13-admin/README.md)。
- A36 覆盖矩阵已完成，但并非全部历史脚本在最终 Release 重跑；仅 Debug 专属边界和旧 T1 schema 13 入口仍保留为历史工具边界。
- A48 保留历史 Debug + 正式 Sentinel 证据；原验收未要求 Debug 与 Release 并发竞争，本轮不扩大范围。
- Toast 开启时的即时测试通知未被屏幕捕获；真实 5 分钟定时 Toast 已捕获。不能据此写成即时测试通知已通过。
- 150% DPI 下默认窗口物理高度约 1095px，略高于 1080px 屏幕，可最大化/调整；页面无横向溢出。
- M0-06 原只读核验仍独立管理、未关闭；M0-06-SUP-01 的独立代码审查记录不自动关闭 M0-06。

**当前状态：待独立审计（A42 真实整机睡眠仍为 NOT_VERIFIED）。** 独立审计和用户验收均未完成；未获用户授权前不合并 PR、不创建正式 GitHub Release，不宣布用户验收通过。

## 用户验收

- 用户验收操作清单：[用户验收操作清单](用户验收操作清单.md)
- 完整真实环境证据与边界：[M6 测试报告](../testing/reports/M6-REPORT.md)
- 2026-12-15 最终脱敏证据：[evidence.json](../testing/reports/M6-assets/final-20261215/evidence.json)
- 2026-12-15 最终收尾轮 A10/A42 历史证据（旧 A13 能力限制保留为历史）：[final-20261215-02/README.md](../testing/reports/M6-assets/final-20261215-02/README.md)
- 2026-12-15 A13 管理员 ProcMon 收口证据：[final-20261215-02/a13-admin/README.md](../testing/reports/M6-assets/final-20261215-02/a13-admin/README.md)
- 遗留人工验证步骤：[M6 遗留人工验证步骤](M6-遗留人工验证步骤.md)
