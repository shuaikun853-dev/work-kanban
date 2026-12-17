# M6-01：绿色便携包与目录移动

## 任务与基线

- **任务 ID：** M6-01
- **所属阶段：** M6 发布与最终验收
- **目标：** 产出可在 Windows 10 上解压即用的绿色便携包，并用真实 Release EXE 验证整个应用目录移动后，数据库和 WebView2 数据仍跟随 EXE 所在目录。
- **任务分支：** `task/M6-01-portable-release`
- **固定开工基线：** main / `6d67d56d598475885770947be7715a92568cfdeb`
- **前置条件：** M5 PR #27 已合并至 main。M5 第三轮最终独立审计通过；用户于 2026-12-14 明确豁免 M5 单独手工验收并授权合并。豁免不是 M5 用户验收通过。
- **PR：** [#28](https://github.com/shuaikun853-dev/work-kanban/pull/28)，本 PR 承载整个 M6（M6-01～M6-06）；用户于 2026-12-17 以 DEC-043 专项授权修复后合并并正式发布，合并提交/正式 Tag 与资产生效状态以 GitHub 实际记录为准。
- **当前 schema：** 15（migration 0014、0015 已在 main）。

> **2026-12-17 最终收口更新：** A13 WebView2 继承系统 TEMP 的根因已修复：在便携目录校验/创建成功后、Tauri/WebView2 首次初始化前，将当前进程的 `TEMP`/`TMP` 指向 EXE 同级 `data\temp`，子进程继承；不修改用户级/系统级环境变量。合并前最终候选 `9a2e5db` 已通过定向回归、全工作区测试、Release/便携/异常/整目录移动与进程环境自动化验证（证据 [final-20261217](../../testing/reports/M6-assets/final-20261217/README.md)）。用户以 [DEC-043](../../decisions/DECISIONS.md) 豁免本次修复后的重复独立审计与剩余人工验收并授权合并发布；豁免不记为 PASS。下方 A1～A7 已更新为 2026-12-17 候选结果；旧 2026-12-15/16 证据作为历史保留在 [M6-REPORT.md](../../testing/reports/M6-REPORT.md) 和历史提交中。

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
| A1 | 从固定基线构建 Release | `npm run tauri -- build --no-bundle` 成功；记录版本、EXE 路径、大小和 SHA-256 | 通过 | 2026-12-17 合并前候选 `9a2e5db` 构建退出码 0，版本 0.1.0；`target/release/workmanager.exe` 13,914,112 字节，SHA-256 `891F38C361EF7E9D9128C18E28D7A6857CF80552A40A1BB2CAD2D2C197E9EF53`。合并后正式构建哈希以 GitHub Release v0.1.0 为准 |
| A2 | 检查绿色便携包 | 解压后有可直接双击的 EXE 和简短使用说明；不需要安装器；包内不包含用户数据或历史测试数据 | 通过 | 2026-12-17 `scripts/release/build-portable.ps1` 生成 `target/release/WorkManager-portable-0.1.0.zip`，4,928,635 字节，SHA-256 `B97A5C3F66475AD687990A5E453E986149375F64A8DAE2DA7DD572C9E9DF0E92`；解压后仅 `WorkManager-portable-0.1.0/` 下 3 个文件（EXE、使用说明、第三方许可证说明），无 `data/`、无数据库、无日志、无测试数据；ZIP 内 EXE 哈希与构建产物一致 |
| A3 | 首次启动便携包 | 在 D 盘隔离目录启动真实 Release EXE；自动创建 EXE 同级 `data/`、数据库和 WebView2 目录；数据库 schema 为 15；应用可正常打开和退出 | 通过 | 2026-12-17 解压候选：`verify-release-portable.ps1` 退出码 0（107 = 91 PASS / 0 FAIL / 1 WARN / 15 INFO）；首次运行创建 `data` 及全部子目录，`work.db` 282,624 字节，user_version=15、15 条 migration、integrity_check=ok、外键 0 违规；应用正常退出码 0 |
| A4 | 整目录移动 | 在隔离目录路径 A 写入虚构数据并关闭应用；将整个应用目录移动到路径 B；从 B 启动后原数据可读、新数据可写且重启后仍存在；路径记录指向 B，不依赖 A | 通过 | 2026-12-17 候选：`move-test` 40/40 必须检查通过；A 创建项目、工作事项、子任务、今日计划、当前工作、进度、附件和手动备份，退出码 0；A→B 后 B 读回全部并新增事项、退出码 0；B 重启再验证退出码 0；A 路径消失，dataRoot/databasePath/webview2DataDir 均指向 B，附件磁盘文件哈希不变。详见 [final-20261217/evidence.json](../../testing/reports/M6-assets/final-20261217/evidence.json) |
| A5 | 便携路径边界 | 数据库、缓存、日志、临时、备份和 WebView2 数据均位于便携 `data/`；没有因本次运行新增的 AppData、LocalAppData、系统 Temp 或其他盘回退 | 通过（自动化进程环境与文件观察范围） | 2026-12-17 候选以**故意错误**的 D 盘继承 TEMP/TMP 启动：WorkManager 进程与 6/6 个 WebView2 子进程的 TEMP/TMP 均被产品指向 EXE 同级 `data/temp`；诱饵目录 0 文件；运行中 `data/temp` 观察到 1 个瞬态 UUID `.tmp`、退出后 0 文件；用户级/系统级环境变量不变；A→B 后同样 23/23 通过，路径自动跟随 B。未重采管理员级 ProcMon，按 DEC-043 豁免并披露；C 盘既有 `EBWebView` 仍按 A6 WARN 保留 |
| A6 | 现有 Release 便携验证 | `verify-release-portable.ps1` 在 schema 15 下真实执行；PASS/FAIL/WARN 按实际结果记录，不能把 WARN 写成 PASS | 通过（含 1 项 WARN） | 2026-12-17 解压候选实跑退出码 0：TOTAL=107、PASS=91、FAIL=0、WARN=1、INFO=15、OVERALL=PASS；WARN 仍是验证前已存在且本次未变化的 `%LOCALAPPDATA%\EBWebView`，来源未归因，不写成 PASS |
| A7 | 变更质量门禁 | 运行受影响测试、`cargo fmt --all -- --check`、`npm run check`、`npm run build` 和 `git diff --check` | 通过 | 2026-12-17：`cargo fmt --all -- --check`=0；`cargo check --workspace --all-targets`=0；`cargo test --workspace --no-fail-fast`=0（364 passed / 0 failed / 2 ignored）；`npm run check`=0（svelte-check 0 错误 0 警告，Node 契约/Design Token 163 项通过）；`npm run build`=0；`git diff --check`=0 |

## 2026-12-17 A13 增补验收

| 编号 | 用户操作或检查 | 预期结果 | 状态 | 实际证据 |
|---|---|---|---|---|
| A13-1 | 在错误继承 TEMP/TMP 下启动解压 Release；读取当前进程与 WebView2 子进程环境并观察目录 | 进程与子进程 TEMP/TMP 指向 EXE 同级 data/temp；诱饵目录无写入；便携 data/temp 出现并清理瞬态文件 | 通过（自动化） | WorkManager 1/1、WebView2 6/6 进程可读且 TEMP/TMP 均为便携 data/temp；诱饵 0 文件；便携 temp 1 个瞬态文件、退出后 0；23/23；证据 [final-20261217/README.md](../../testing/reports/M6-assets/final-20261217/README.md) |
| A13-2 | 整目录 A→B 后重复上述环境/临时文件检查 | 使用 B 的新便携 data/temp，不回退 A 或继承的系统 TEMP | 通过（自动化） | 移动后 23/23；1/1 应用进程与 6/6 WebView2 子进程的 TEMP/TMP 均为 B 的 data/temp；诱饵 0 文件；便携 temp 1 个瞬态文件；数据库 schema 15/完整性 ok/外键 0 |
| A13-3 | 已初始化隔离副本的 data/temp 被 ACL 拒绝写入时启动 | 启动前明确失败；不创建 WebView2；不改 TEMP/TMP 为先；数据库不变 | 通过（自动化） | 18/18；原生对话框「WorkManager 启动失败」，错误码 `directory-inspect-failed`（真实路径检查拒绝访问），退出码 1，0 个子进程，数据库哈希不变，应用仍为诱饵环境；ACL 已在 finally 恢复 |
| A13-4 | 管理员级 ProcMon 全事件重采 | 可无交互执行；若须人工 UAC 则按用户决定豁免并如实披露 | 用户豁免（不是 PASS） | 当前会话非管理员；未进行需人工 UAC 的管理员级重采。按 DEC-043 使用当前权限下的 PEB 环境读取、临时文件观察、ACL 异常路径和既有证据；旧管理员采集的对象是 2026-12-15 旧候选，不写成新候选重跑 |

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
