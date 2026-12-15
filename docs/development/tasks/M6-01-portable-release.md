# M6-01：绿色便携包与目录移动

## 任务与基线

- **任务 ID：** M6-01
- **所属阶段：** M6 发布与最终验收
- **目标：** 产出可在 Windows 10 上解压即用的绿色便携包，并用真实 Release EXE 验证整个应用目录移动后，数据库和 WebView2 数据仍跟随 EXE 所在目录。
- **任务分支：** `task/M6-01-portable-release`
- **固定开工基线：** main / `6d67d56d598475885770947be7715a92568cfdeb`
- **前置条件：** M5 PR #27 已合并至 main。M5 第三轮最终独立审计通过；用户于 2026-12-14 明确豁免 M5 单独手工验收并授权合并。豁免不是 M5 用户验收通过。
- **PR：** [#28](https://github.com/shuaikun853-dev/work-kanban/pull/28)，本 PR 承载整个 M6（M6-01～M6-06），当前未合并。
- **当前 schema：** 15（migration 0014、0015 已在 main）。

> **2026-12-15 最终复核更新：** 本文件是 M6-01 任务说明及阶段执行记录。最终复核的 A1/A2 构建哈希和 A4 整目录移动证据已更新；M6-02～M6-06 的扩展复核结果以 [M6-REPORT.md](../../testing/reports/M6-REPORT.md) 为准。本文件原“本次范围/明确排除”是 M6-01 当时的边界，不限制后续 M6 阶段联测。

## 阶段执行授权（2026-12-14，取代原“单任务停止”规则）

用户 2026-12-14 明确授权：由本次整阶段授权覆盖原任务说明中“完成 M6-01 后停止、单独审计、等待授权再启动 M6-02”的执行方式。

- M6-01 的功能要求和验收标准保持不变，仍按本文档执行。
- M6-01 完成后直接继续 M6-02，依次执行到 M6-06，不需要每个子任务等待确认。
- 整个 M6 只创建一个 PR；完成后统一交给一个独立审计对话审计 M6。
- 本任务分支 `task/M6-01-portable-release` 承载整个 M6 阶段，保留已有提交。
- 本文件同时作为 M6 阶段的执行记录；逐项结果写入各验收表，阶段汇总写入 `docs/testing/reports/M6-REPORT.md`。

## 强制开发理念与 Skill

本任务必须遵循根目录 `AGENTS.md` 第 0、8 节、`docs/development/DEVELOPMENT_PHILOSOPHY.md` 和 `docs/development/DEVELOPMENT_TASK_TEMPLATE.md`。

代码开发开始前必须实际加载：
- Ponytail（full）：<https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md>
- Matt Pocock Implement：<https://github.com/mattpocock/skills/blob/main/skills/engineering/implement/SKILL.md>

按实际需要加载 TDD、Bug 诊断或 Code Review Skill。不能读取时如实记录，不得虚报已加载。DeepSeek Harness 负责代码实现、自测和提交；独立审计由独立审计对话负责。不得自行宣布独立审计通过或合并 PR。

WorkManager 是个人自用的 Windows 本地软件。先理解现有实现和调用链，优先复用；只做本任务必要的最小完整实现，不增加安装器、自动更新、云同步、账号体系、通用发布框架或其他未确认功能。

## 当前代码事实（以本任务固定基线为准）

| 位置 | 已有事实 |
|---|---|
| `src-tauri/tauri.conf.json` | 当前版本为 `0.1.0`；`bundle.active=false`，当前 Release 通过 `--no-bundle` 生成 EXE，不生成 MSI/NSIS 安装器 |
| `crates/workmanager-core/src/portable_paths.rs` | Release 数据根目录为 EXE 同级 `data/`；仅允许 D 盘本地路径；数据库、缓存、日志、配置、临时、备份和 WebView2 目录均位于该数据根目录；路径异常时 fail-closed，不回退 AppData、系统 Temp 或其他盘 |
| `src-tauri/src/lib.rs` | 在创建主窗口前解析并验证便携路径；通过 WebView2 `data_directory` 指向 EXE 旁的绝对便携目录 |
| `scripts/verify/verify-release-portable.ps1` | 已有真实 Release 便携运行验证，覆盖首次启动、数据目录、WebView2 profile、SQLite 完整性与持久化、环境变量隔离和 C 盘目录基线；先检查其 schema 期望是否适配 schema 15 |
| `scripts/verify/verify-release-faults.ps1` | 已有 Release 启动异常路径验证；是否属于本任务必要回归，先依据本次改动范围决定，不要无差别重跑全部历史脚本 |

Release 构建命令：`npm run tauri build -- --no-bundle`。现有产物为 `target/release/workmanager.exe`。产品版本、文件名和最终包布局必须以仓库真实配置核对，不得伪造版本或假设产物名称。

## 本次范围

1. 检查当前 Release 构建和现有便携验证链路，确认它们在 schema 15 下的真实状态。
2. 产出一个清晰、可复制的绿色便携发布目录及 ZIP 包。建议输出到 `target/release/portable/WorkManager-portable-<version>/`，并生成 `target/release/WorkManager-portable-<version>.zip`；版本号从当前 Tauri 配置读取，不得硬编码旧版本。默认不带用户数据的 `data/` 目录；首次运行由程序在 EXE 同级创建数据目录。包内只放运行所需文件和简短使用说明，构建产物留在 gitignored 的 `target/` 下，不提交二进制。
3. 不启用 MSI、NSIS 或其他安装器；不改为系统安装模式；不增加运行时依赖。
4. 用真实 Release EXE 在 D 盘隔离目录执行首次启动和目录移动验证：在路径 A 启动并写入虚构测试数据，正常关闭后将整个应用目录移动到路径 B，再从 B 启动，确认原有数据可读、新写入可持久化，数据库与 WebView2 数据目录均跟随新 EXE 路径。
5. 复用现有 `verify-release-portable.ps1`。若发现它对 schema 15 的期望确实过时，只修正本任务所需的最小位置并实跑验证；不得把机械改常量当作通过证据。
6. 如现有实现已经满足要求，不要为了“做点改动”而改写 `PortablePaths` 或 Tauri 启动逻辑。

## 明确排除

- 不执行完整断网测试和 ProcMon / D 盘写入审计（M6-02）。
- 不完成全部数据库损坏、Migration 故障、强制结束、备份恢复和真实断电测试（M6-03）。
- 不处理托盘、提醒、Toast、开机启动、原生文件选择器、DPI 和最小窗口完整验收（M6-04 / M6-05）。
- 不重跑或机械修改所有 M1～M4 历史验证脚本；统一由 M6-03 / M6-05 安排。
- 不修改 M5 业务功能、schema 或已合并 migration，除非本任务中发现可直接复现且阻断便携发布的真实缺陷；发现后先说明影响和最小修复方案。
- 不触碰用户正式目录 `D:\WorkManager`，不读取或复制用户真实工作数据，不在测试中操作真实附件。

## 逐项验收

| 编号 | 用户操作或检查 | 预期结果 | 状态 | 实际证据 |
|---|---|---|---|---|
| A1 | 从固定基线构建 Release | `npm run tauri -- build --no-bundle` 成功；记录版本、EXE 路径、大小和 SHA-256 | 通过 | 最终复核构建退出码 0，版本 0.1.0；`target/release/workmanager.exe` 13,912,576 字节，SHA-256 `9BF5306ABA8B6C3220DA096FD21F1BE9DA9AB09BBE72F10ECE9E69F33D849337`；Debug 最终复核构建退出码 0（A35 用） |
| A2 | 检查绿色便携包 | 解压后有可直接双击的 EXE 和简短使用说明；不需要安装器；包内不包含用户数据或历史测试数据 | 通过 | 由 `scripts/release/build-portable.ps1` 生成；最终 ZIP 4,928,195 字节，SHA-256 `7AD4BD63E60F2FB5FAFFA2431D0E996D99C3B80BB73F22A613BA6D6D90F85120`；解压后仅 3 个文件（EXE、使用说明、第三方许可证说明），无 `data/`、无数据库、无日志；ZIP 内 EXE SHA-256 与构建产物一致 |
| A3 | 首次启动便携包 | 在 D 盘隔离目录启动真实 Release EXE；自动创建 EXE 同级 `data/`、数据库和 WebView2 目录；数据库 schema 为 15；应用可正常打开和退出 | 通过 | `verify-release-portable.ps1` case1：`data/` 及 7 个子目录创建，`work.db` 282,624 字节，`user_version=15`、migration 1～15 名称全部匹配、integrity_check=ok、foreign_key_check 无违规；WebView2 目录 24 个条目；真实 quit_app 退出码 0 |
| A4 | 整目录移动 | 在隔离目录路径 A 写入虚构数据并关闭应用；将整个应用目录移动到路径 B；从 B 启动后原数据可读、新数据可写且重启后仍存在；路径记录指向 B，不依赖 A | 通过 | 2026-12-15 最终 Release：A 创建 1 个项目、1 个工作事项、子任务、今日计划、当前工作、进度、附件和手动备份；A 退出码 0 后整目录移动到 B；B 可读上述数据、附件、备份和 WebView2 profile，新增工作事项后退出码 0；B 重启再验证退出码 0；A 路径消失且父目录为空；移动前后数据库字节/SHA-256 一致（F1AAEFB5…），附件磁盘文件哈希不变。原始证据见 `D:\WorkManager-test-data\M6-audit-20261215-01\move-test-2\evidence\move-summary.json` |
| A5 | 便携路径边界 | 数据库、缓存、日志、临时、备份和 WebView2 数据均位于 B 下的 `data/`；没有因本次运行新增的 AppData、LocalAppData、系统 Temp 或其他盘回退 | 通过（范围为本次运行核查） | 应用自报 `dataRoot`/`databasePath`/`webview2DataDir` 均在 B；`data/{database,config,logs,cache,temp,backups}` 全部存在，WebView2 profile 位于 B 的 `data/cache/webview2/EBWebView`；`%LOCALAPPDATA%\com.workmanager.portable` 与 `%APPDATA%\com.workmanager.portable` 均不存在。AppData\Local\EBWebView 为验证前已存在的目录，来源未确认，已在 A6 WARN 中披露；完整 C 盘写入审计由 M6-02 负责 |
| A6 | 现有 Release 便携验证 | `verify-release-portable.ps1` 在 schema 15 下真实执行；PASS/FAIL/WARN 按实际结果记录，不能把 WARN 写成 PASS | 通过（含 1 项 WARN） | 修正 `VerifyCommon.ps1` 的 schema 期望 13→15 并补 `0014_attachments`、`0015_focus_events_independent_retention`，未放宽其他断言；实跑 TOTAL=107、PASS=91、FAIL=0、WARN=1、INFO=15、OVERALL=PASS、退出码 0。WARN：`C:\Users\<user>\AppData\Local\EBWebView` 在验证前已存在（创建 2024-07-15，最后写入 2026-12-04），本次未变化，来源需人工确认；如实保留为 WARN |
| A7 | 变更质量门禁 | 若改动代码/脚本，运行受影响测试、`cargo fmt --all -- --check`、`npm run check`、`npm run build` 和 `git diff --check`；无关门禁不为凑数量而重复执行 | 通过 | `cargo fmt --all -- --check`=0；`npm run check`=0（svelte-check 0 错误 0 警告、Design Token 49/49）；`npm run build`=0；`git diff --check`=0 |

## 测试数据与安全约束

- 所有实机验证只使用 `D:\WorkManager-test-data\m6-01-<unique>` 下的隔离目录和虚构数据。
- 严禁在正式目录 `D:\WorkManager` 中运行测试、覆盖文件或创建测试数据。
- 只操作本任务创建的隔离目录和进程；清理前核对路径与本轮身份，不能清理用户目录或其他测试任务目录。
- 目录移动测试必须使用可丢弃的虚构数据库，不使用真实工作数据。
- 不得删除、移动、覆盖或重命名任何真实附件文件。
- 不得声称已完成全面 C 盘写入审计；M6-02 负责更严格的离线与 D 盘写入审计。
- 如果发现路径安全问题，优先停止并保留现场，不得通过静默回退路径“修复”。

## 交付与下一步

交付时必须提供：
- Release 版本、EXE SHA-256、包目录结构和 ZIP 路径。
- A1～A7 每项的实际状态（通过 / 失败 / 未验证）及可复核证据。
- 目录 A → B 移动前后数据库与 WebView2 实际路径、虚构数据读写结果。
- 运行过的命令、退出码、完整测试汇总和证据目录。
- Skill 实际加载记录及上游 commit SHA；无法读取时说明原因。
- 修改文件清单、Git 基线/最终 HEAD、工作区状态和 PR 链接。
- 未完成事项、风险、影响、回滚方式；不得把 M6-02～M6-05 的工作混入本任务。

按 2026-12-14 整阶段授权，本任务完成后直接继续 M6-02，不再单任务停止。整个 M6 完成后统一交给独立审计；开发代理不自行宣布审计通过、不代替用户验收、不自行合并 PR。
