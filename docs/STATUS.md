# WorkManager 开发状态

**更新日期：** 2026-11-30
**当前阶段：** 阶段 1：基础架构与工作事项  
**最近完成任务：** T1-02 项目创建、编辑、归档（用户验收完成，PR #7 已合并）  
**T1-04 任务：** 多项目独立副本创建（**第六轮独立代码审计已通过；Windows Release 构建、自动化验证及 2026-11-30 UI 辅助验收执行完成，等待用户明确确认**）：用户 2026-11-24 确认整批原子提交（DEC-034 / PRD-AT-18）；分支 `task/T1-04-multi-project-copies` 从 T1-03 最新 HEAD `e8205cae…a61dee3` 堆叠创建；T104-01～T104-06、R2-01～R2-04 与 R6-01～R6-03 已定向修复；未修改 main / T1-03 分支、未合并 PR #8、未创建 T1-04 main PR；开发代理不自行宣布审计/验收通过。
**当前任务：** T1-04 多项目独立副本创建（**第六轮独立代码审计已通过；Windows Release 构建、自动化验证及 2026-11-30 UI 辅助验收执行完成，等待用户明确确认**）；T1-03 工作事项快速创建和待安排区域仍为 PR #8 Open、未合并，尚未完成独立审计，其 P2-01 仍开放并等待 GitHub Support 服务端清理。T1-04 与 T1-03 的审计/验收状态不得混写。
**总体状态：** 阶段 0 已放行；阶段 1 进行中。T1-01、T1-02 均已完成用户验收并合并到 `main`。T1-03 第一轮独立审计未通过后已完成三轮定向修复；第三轮独立审计未通过，阻塞项为 F1（测试根目录未验证就创建沙箱）与 F2（Junction 清理失败仍递归删除）。第四轮已修复 F1/F2：测试根目录在任何写操作前用 Windows 原生句柄验证并在失败时 fail closed（不自动创建）；清理在链接删除失败/链接仍存在/未预期 reparse point/身份变化时停止整个沙箱递归删除并保留现场；其中删除失败由受控 FaultHook 模拟、未修改 Windows ACL；路径安全专项 **93 项（第三轮 60 项全部保留 + 第四轮新增 31 项）、FAILED=0、SKIPPED=1（显式记录）**。第四轮还按重新扫描结果修正了第三轮遗留的 UAT 目录、资产数、分支提交数、PR 正文/评论数不一致。P2-01 当前证据与分支增量复扫具体机器标识 0 命中，但旧提交 `2342828852abee43ab56610e7d1fa91a02310bfe` 仍可经 GitHub API 读取（9 个原始日志仍可列出/下载），GitHub Support 服务端清理未完成（需仓库所有者提交工单），**P2-01 仍未关闭**。PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open，main 未修改。开发代理不自行宣布审计/验收通过。T1-04 已按用户 2026-11-24 授权堆叠开发；第五轮针对第二轮独立审计 T104-01～T104-06 完成定向修复（路径原生守卫、真实 IPC 幂等重试、TDD/迁移/并发测试证据、CSP 实际采集、文档状态统一），第六轮针对第五轮修复后的独立复审 R2-01～R2-04 完成定向修复（路径安全测试自身信任锚与 fail-closed 清理、Migration 验证工具原生守卫、Bridge 业务契约校验、创建组 ID 来源文档/注释/契约统一）；第六轮独立审计后针对 R6-01～R6-03 完成小范围补正（Rust/TypeScript 标题 Unicode White_Space 规范化统一、Migration 清理悬空 Junction 原生识别与 fail-closed、Bridge 注释和任务文档状态同步）；第六轮独立审计已通过；2026-11-30 固定 Release 的 UI 辅助验收执行完成，双/三项目创建、归档冲突整批拒绝、关闭重启持久化通过，复选框视觉状态仍待用户确认；等待用户明确验收；PR #8 未合并前不创建 T1-04 main PR。T1-05 未启动。TOCTOU 仍按 DEC-029 接受并延期至独立安全加固 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)，未修复，不作绝对 C 盘写入保证。

## 最新产品决策

2026-11-19，用户确认采用 DEC-033：新建工作事项只能关联未归档项目；项目选择器不展示归档项目，Rust Core 在创建事务内拒绝已归档项目 ID；不归属项目仍允许创建，已有工作历史关联保留。

2026-11-24，用户确认采用 DEC-034：多项目批量创建采用**整批原子提交**。一次选择 2 个及以上项目时，Rust Core 必须在同一个 `IMMEDIATE` 写事务内先验证全部项目存在且未归档，再写入创建组、全部独立工作副本与全部成员关系并完成事务内读回验证；任意无效项目或任意写入/验证失败，整批回滚；不允许部分成功、静默跳过或补偿删除。0/1 个项目沿用 T1-03 单条创建语义。PRD 同步新增 PRD-AT-18。

2026-11-17，用户确认采用 DEC-028：

- 第一版取消六位数字应用密码、SQLCipher 和 DPAPI。
- 使用普通 SQLite，不对数据库文件提供应用层加密。
- 保留 D 盘便携本地存储，不上传工作数据。
- 保留数据库事务、版本化 migration、异常保护和备份恢复。
- 接受普通 SQLite 文件可被拥有文件访问权限的人直接读取的风险。

2026-11-18，用户确认 DEC-029：接受当前路径校验与后续路径字符串写入之间的 TOCTOU 残余风险，T1-01 不实施完整句柄相对改造/custom SQLite VFS；该风险转入[独立安全加固 Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)。风险未修复，程序不得宣称绝对不会写入 C 盘；禁止静默回退 C 盘和已检测违规 fail-closed 规则不变。R3-01/R3-02 已经修复并通过第四轮独立审计；用户于 2026-11-18 明确验收 T1-01。

## UI 设计基线（DEC-030，2026-11-18）

- 用户已确认简洁 Apple 风格、Windows 原生桌面 UI 原型；以工作总览和今日工作作为两个核心页面。
- 设计规范：[UI 设计规范](design/UI-DESIGN-SPEC.md)；原型图：[workmanager-ui-prototype.svg](design/assets/workmanager-ui-prototype.svg)。PR #4 已于 2026-11-18 合并到 main，合并提交 `938f21c`。
- 首页优先展示今日要做、今日已完成、当前工作；复盘与待跟进降为次级信息；禁止堆叠统计图表和无关指标。
- 前端组件分层、Design Tokens、typed Bridge、CSS 隔离和 UI 回归规则已写入 UI 规范、技术架构和 AGENTS.md。
- **T1-02 已进入开发：项目 CRUD + UI 基础应用壳/导航 + 项目管理页面。**
- **T1-02 已验收完成并合并。** 第二轮独立审计通过；用户于 2026-11-19 明确接受；PR #7 合并提交 `ab6aba32a94d7d091b20f0ab49b25badf26377c4`。详见 [第二轮独立审计报告](testing/reports/T1-02-SECOND-INDEPENDENT-AUDIT-REPORT.md)、[机器可读审计证据](testing/reports/T1-02-SECOND-INDEPENDENT-AUDIT-evidence.json) 和 [用户验收记录](testing/reports/T1-02-USER-ACCEPTANCE.md)。
- **T1-03 第三轮独立审计未通过；第四轮 F1/F2 定向修复完成，等待第四轮独立审计。** 任务说明：[T1-03-Quick-Work-Item-Creation.md](development/tasks/T1-03-Quick-Work-Item-Creation.md)；开发设计：[T1-03-Implementation-Design.md](development/tasks/T1-03-Implementation-Design.md)；分支 `task/T1-03-quick-create-pending`；第一轮实现提交 `be8d9c2`；第二轮修复提交 `12b1bdf`（P2-02）、`2d91c92`（P3-01/P3-02）；P2-01 历史清理提交 `b6cf344`；第三轮修复提交 `b6a54591b783049142cbbffecd107ec9086723eb`；第三轮审计基准 HEAD `489d8689484c2cf744893bd3ee08dc7b25b5c8b8`；第四轮 F1/F2 修复提交 `d82bdd47ae7c3c27fb4383d72ee16a131c89036d`（随后为第四轮证据/文档同步提交，分支相对 main 共 22 个提交）。F1/F2 已修复并通过真实文件系统故障注入；路径安全专项 93 项（第三轮 60 项全部保留）；P2-01 旧提交 `2342828` 仍可经 GitHub API 读取、GitHub Support 服务端清理未完成，**P2-01 未关闭**；PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open。报告：[T1-03-REPORT.md](testing/reports/T1-03-REPORT.md)；证据：[T1-03-assets/](testing/reports/T1-03-assets/README.md)、第四轮汇总 [round4-verification-summary.json](testing/reports/T1-03-assets/evidence/round4/round4-verification-summary.json)。

## 阶段 0：技术验证

| 编号 | 验证内容 | 当前结论 | 遗留事项 |
|---|---|---|---|
| T0-01 | Tauri 2 + Svelte 5 Windows 桌面壳 | 通过 | 正式工程中仍需复用并回归构建/IPC |
| T0-02 | EXE 路径解析与 D 盘便携数据根目录 | 基础通过并放行 | 正式 D:/WorkManager 路径、物理拔盘和管理员审计放在发布阶段补测 |
| T0-03 | WebView2 绝对数据目录 | 基础通过并放行 | Process Monitor 级审计放在发布阶段补测 |
| T0-04 | SQLCipher Windows 构建和加密验证 | 取消 | 第一版不使用 SQLCipher；既有验证报告保留为历史记录 |
| T0-05 | DPAPI CurrentUser 密钥保护 | 取消 | 第一版不使用 DPAPI |
| T0-06 | 断网与 Windows 集成可行性 | 延期至阶段 6 | 由 T6-04（完整断网验收）和 T6-07（托盘、开机启动、单实例、通知）完成最终验收 |

阶段 0 放行说明：

- T0-01 已在 Windows 10 实机完成桌面窗口、Svelte 页面、Rust IPC、关闭和重启验证。
- T0-02/T0-03 已完成便携目录、WebView2 绝对路径、持久化、目录移动及多种异常路径验证。
- 物理拔除 D 盘、正式 D:/WorkManager 路径实跑和 Process Monitor 级文件审计尚未完成；这些不再阻塞业务开发，纳入阶段 6 发布验收。
- SQLCipher 和 DPAPI 已由用户明确取消，不再是阶段门禁。
- T0-06 延期到阶段 6，不阻塞 SQLite 和业务模块开发。

## 阶段 1：基础架构与工作事项

| 任务 | 内容 | 状态 |
|---|---|---|
| T1-01 | 正式工程骨架、便携路径接入与 SQLite 基础设施 | **验收完成**（用户 2026-11-18 确认；PR #1 已合并到 main，commit `260e6c0`；TOCTOU 按 DEC-029 接受并延期至 Issue #2） |
| T1-02 | 项目创建、编辑、归档 | **验收完成，PR #7 已合并** |
| T1-03 | 工作事项快速创建和待安排区域 | **第三轮独立审计未通过；第四轮 F1/F2 定向修复完成，等待第四轮独立审计**（F1 测试根目录信任锚、F2 清理 fail-closed 已修复并通过真实文件系统对象场景与受控删除失败注入（未修改 Windows ACL、未执行实际 `Access Denied` 测试）；P2-01 仍开放，待 GitHub Support 服务端清理；第四轮修复提交 `d82bdd4`，随后证据/文档同步提交；PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open，未合并） |
| T1-04 | 多项目独立副本创建 | **第六轮独立代码审计通过；Release 构建、自动化验证及 UI 辅助验收执行完成，等待用户明确确认**（双/三项目创建、归档冲突整批拒绝、关闭重启持久化已执行；复选框视觉状态有待用户确认；用户验收清单保持未勾选；PR #8 未合并，未创建 T1-04 main PR） |
| T1-05 | 工作事项状态流转和历史记录 | 未开始 |
| T1-06 | 六位数字应用密码与锁屏 | 取消 |
| T1-07 | 首次初始化与 SQLite 异常保护 | 未开始 |

**当前交付物：** [T1-01 开发任务说明](development/tasks/T1-01-SQLite-Foundation.md)、[T1-02 开发任务说明](development/tasks/T1-02-Project-Management.md)、[T1-02 测试与交付报告](testing/reports/T1-02-REPORT.md)、[T1-02 机器可读证据](testing/reports/T1-02-evidence.json)、[T1-02 返工修复报告](testing/reports/T1-02-AUDIT-FIX-REPORT.md)、[T1-02 返工修复机器可读证据](testing/reports/T1-02-AUDIT-FIX-evidence.json)、[T1-02 第二轮独立审计报告](testing/reports/T1-02-SECOND-INDEPENDENT-AUDIT-REPORT.md)、[T1-02 第二轮审计机器证据](testing/reports/T1-02-SECOND-INDEPENDENT-AUDIT-evidence.json)、[T1-02 用户验收清单](testing/reports/T1-02-USER-ACCEPTANCE.md)、[T1-03 开发任务说明](development/tasks/T1-03-Quick-Work-Item-Creation.md)、[T1-03 开发设计](development/tasks/T1-03-Implementation-Design.md)、[T1-03 测试与交付报告](testing/reports/T1-03-REPORT.md)、[T1-03 截图与机器可读证据](testing/reports/T1-03-assets/README.md)、[T1-03 第四轮机器可读汇总](testing/reports/T1-03-assets/evidence/round4/round4-verification-summary.json)、[T1-03 PR #8](https://github.com/shuaikun853-dev/work-kanban/pull/8)、[R3 专项修复报告](testing/reports/T1-01-R3-FIX-REPORT.md)、[R3 机器可读证据](testing/reports/T1-01-R3-FIX-evidence.json)、第二轮返工报告与证据、[第三轮独立审计报告](testing/reports/T1-01-THIRD-AUDIT-REPORT.md)、[TOCTOU 后续安全加固 Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)、历史审计/返工报告、[Pull Request #1](https://github.com/shuaikun853-dev/work-kanban/pull/1)（T1-01 已用户验收并合并）；[第四轮独立审计报告](testing/reports/T1-01-FOURTH-AUDIT-REPORT.md)、[T1-01 用户验收记录](testing/reports/T1-01-USER-ACCEPTANCE.md)。

### T1-01 历史交付摘要（2026-11-17，第二轮返工后；R3 最终结果见下文）

- 正式 Tauri 2 + Svelte 5 + TypeScript + Vite 工程可构建；`workmanager-core`（Rust Core，不依赖 Tauri）与 `src-tauri`（Tauri 适配层）职责分离。
- Release 数据目录跟随 EXE：`<exe目录>/data/database/work.db`；WebView2 绝对数据目录 `<data>/cache/webview2`；仅 D 盘、无 C 盘/AppData/Temp 回退；已实现 Win32 真实最终路径和目标卷身份校验，实测拒绝 D→C Junction，并实测 SUBST Q:→C: 场景。**截至该历史快照，D 根卷自身的独立信任锚验证仍有 R3-01 待修复；该问题已在 R3 后续修复并经第四轮独立审计通过。映射网络盘、真实跨卷挂载点仍未实机验证。**
- 普通 bundled SQLite 3.54.1：WAL、`foreign_keys=ON`、`synchronous=FULL`、`busy_timeout=5000`、`temp_store=MEMORY`；启动时完整性检查与外键检查；已有数据库先做只读预检查（版本/完整性/外键/兼容性）后才应用持久化 PRAGMA。
- schema 版本 1（`schema_migrations`、`settings`）；`PRAGMA user_version` + 编号 SQL migration，每个 migration 独立事务、失败回滚；首次初始化临时库 + 硬链接原子安装 + 跨进程初始化锁；0 字节库/孤儿 WAL/journal 均 fail-closed 且保留原文件。
- 最小健康检查窗口已实现并通过真实 Release WebView2 端到端验证（页面渲染 + 异步 `get_database_health` IPC 返回 + 截图 + CSP 0 违规）。
- 已执行（第二轮返工后）：`cargo fmt --check` / `cargo check` / `cargo test --workspace`（**62 项通过**，新增 10 项）/ `npm run check` / `npm run build` / `npm run tauri build -- --no-bundle`（成功，EXE **9,980,928 字节**，SHA-256 **`849E803D…019E`**）/ Release 运行时专项验证（便携 106 项 PASS 90 / FAIL 0；异常注入 **73 项** PASS 64 / FAIL 0）/ 真实窗口 UI/IPC/CSP 21/21 / 重启持久化 / Release 忽略测试环境变量 / D 盘真实卷身份与 SUBST 卷别名测试。
- 新增专项：R2-01 确定性真实双进程“等待锁进程遇到活动 WAL”测试；R2-02 正式目录 Junction 别名绕过测试（resolve / ensure_directories / Database::initialize 三阶段拒绝）；R2-03 卷 GUID 与 NT 设备卷身份交叉核验 + 真实 SUBST→C 实机测试。
- **未实现**：项目与工作事项 CRUD、每日计划、复盘、日报/周报、附件、自动备份、密码/锁屏/SQLCipher/DPAPI。T1-01 只是基础设施，不代表业务功能已实现。
- **已接受的残余风险（DEC-029）：** R2-03 TOCTOU 未关闭，用户接受 T1-01 暂不实施句柄相对改造，并转入[Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)。这不是修复；不得宣称任何情况下都不会写入 C 盘。该历史快照形成时仍需修复 R3-01 P1、补强 R3-02 P2；两项后续均已修复并经第四轮独立审计通过，用户已验收 T1-01。

### T1-01 第一轮独立审计问题（2026-11-17，第一轮返工已完成；第二轮复审发现新问题）

独立审计对 PR #1（返工前基线 `682ba04`）提出以下问题，已全部修复并补充专项测试（详见 [修复报告](testing/reports/T1-01-AUDIT-FIX-REPORT.md)）：

| 优先级 | 问题 | 修复状态 |
|---|---|---|
| P1 | 已存在的 0 字节 `work.db` 可能被 SQLite 当作空库并自动迁移 | 已修复：`database-empty-existing-file` / `database-orphaned-sidecar` fail-closed，原文件与 WAL 字节不变；6 项专项测试 |
| P1 | 便携路径只校验盘符字符串，未验证实际目标卷与重解析点 | 已修复：Win32 句柄真实最终路径 + 卷类型校验；D→C Junction 在写入前拒绝；4 项 Windows 实机测试 |
| P2 | 打开已有数据库时在兼容性/完整性检查前就设置 `journal_mode=WAL` | 已修复：严格预检查顺序；被拒数据库 SHA-256 与 DELETE 模式不变；3 项专项测试 |
| P2 | 每次启动无条件清理 `.work.db.init-*`，未考虑活动进程 | 已修复：`LockFileEx` 跨进程初始化锁；仅持锁清理；真实双进程并发测试通过 |
| P2 | `get_database_health` 为同步命令，完整完整性检查可能阻塞 UI 主线程 | 已修复：async 命令 + `spawn_blocking`；DTO 契约不变；真实 async runtime 单测 + Release CDP 通过 |
| 可选 | `tauri.conf.json` 中 `csp = null` | 已实施生产 CSP + devCsp；Release WebView2 重载后 0 条 CSP 违规，UI/IPC 正常 |

上述内容记录第一轮返工对原始问题的修复，不代表最新代码已经通过审计。

### T1-01 第二轮独立审计返工结果（2026-11-17）

依据 [第二轮独立审计报告](testing/reports/T1-01-SECOND-AUDIT-REPORT.md)（审计基准 `892b25f`）完成返工，修复代码提交 `a148f0d10eda994d21bb088984228b4e9d6b97ce`，详见 [第二轮返工修复报告](testing/reports/T1-01-SECOND-AUDIT-FIX-REPORT.md) 与 [返工后机器可读证据](testing/reports/T1-01-AUDIT-FIX-evidence.json)。

| 优先级 | 审计问题 | 返工结论 | 关键证据 |
|---|---|---|---|
| P1 | 初始化锁后先检查孤儿 WAL，再重检正式数据库，可能误判有效数据库的活动 WAL | **已修复**：取得锁后先重检主库，只有主库确实缺失才检查非空 WAL/journal；保留 0 字节库与孤儿 sidecar 保护 | 确定性真实双进程测试 3 项 PASS；零字节/孤儿 sidecar 回归 6 项 PASS |
| P1 | Debug/Test 正式目录保护仅比较字符串，同卷 Junction 可指向正式目录绕过保护 | **已修复**：字符串 + 真实最终路径双重比较；受保护根目录可注入测试；创建目录/写探针/锁/数据库之前拒绝 | `tests/formal_root_protection.rs` 5 项 PASS；真实 `D:\WorkManager` 零触碰 |
| P1 | 真实卷身份与路径 TOCTOU 尚未充分关闭；SUBST/卷挂载点未专门验证 | **部分修复**：目标卷身份比较已实现；TOCTOU 未修复，用户按 DEC-029 接受并延期到 Issue #2；D 根信任锚另有 R3-01 P1 待修复 | D 盘卷身份两 API 交叉核验 PASS；SUBST→C 实测 PASS；跨卷挂载点/映射网络盘标注未验证 |
| P2 | PR 描述、旧 evidence JSON、STATUS 风险描述过期；测试原始日志只在开发机 | **已修复**：旧 evidence 标记 historical；新增机器可读证据与脱敏日志；更新 STATUS/计划/任务说明/PR 描述 | 本轮文档与 `docs/testing/reports/T1-01-assets/second-audit-fix/` |

**门禁（第二轮返工历史记录）：** TOCTOU 已按 DEC-029 接受并延期；R3-01/R3-02 已在第三轮返工中处理（见下节）。

### T1-01 第三轮独立审计 R3 返工结果（2026-11-18）

依据 [第三轮独立审计报告](testing/reports/T1-01-THIRD-AUDIT-REPORT.md)（审计对象 PR #1 HEAD `eaf6ef7`）与 DEC-029 完成返工，修复代码提交：R3-01 `ae1eb65a00e0d36907f8769d1421aef17a73023f`、R3-02 `4942eb0c60bf43fd3d1371fbf427f5b0d043ebc1`；详见 [R3 专项修复报告](testing/reports/T1-01-R3-FIX-REPORT.md) 与 [R3 机器可读证据](testing/reports/T1-01-R3-FIX-evidence.json)。

| 优先级 | 审计问题 | 返工结论 | 关键证据 |
|---|---|---|---|
| P1 | R3-01 D 盘根卷作为信任锚但自身未独立验证 | **已修复**：生产路径独立验证 D 根为真实卷挂载点（`GetVolumeNameForVolumeMountPointW`）、挂载点 GUID 与根目录句柄 `VOLUME_NAME_GUID` 一致、`QueryDosDeviceW` 映射必须是真实 NT 设备卷且与句柄 `VOLUME_NAME_NT` 一致、D 根与 C 根不同卷；任一步失败 `path-root-trust-anchor-invalid` fail-closed，且在创建目录/写探针/初始化锁/数据库之前生效 | 专项测试 6 项 PASS：真实 D 盘（D 挂载点 GUID=`\\?\volume{519fbe4e-…}` 与句柄一致、NT=`\device\harddiskvolume4`、D≠C）；真实 SUBST Q:→C: 候选根在信任锚阶段拒绝；注入模拟 GUID 不一致/D==C/ DOS 别名拒绝；API 失败 fail-closed |
| P2 | R3-02 真实双进程初始化锁测试同步确定性不足 | **已修复**：waiter 只有底层 `LockFileEx` 明确返回锁竞争后才发 `b-lock-contention`，并改用完整 `Database::initialize()`；creator 收到竞争确认后才创建数据库与活动 WAL；父进程确认后才放锁。观察点仅 `#[cfg(test)]` 存在，不进入生产、不是 IPC、不改变锁语义 | 专项测试 3 项 PASS；**10/10 连续多轮真实进程运行通过**；`main_db_bytes=20480`、`wal_bytes=8272`、`orphaned_sidecar=false`、`integrity=ok`、`migrations=1` |
| — | TOCTOU 残余风险 | 按 DEC-029 **已接受并延期，未修复**：不在 T1-01 内实施完整句柄相对改造/custom SQLite VFS，转入 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)；不得宣称任何情况下都不会写入 C 盘 | DEC-029；本轮未扩大修改范围 |

**回归结果（R3 返工后）：** `cargo test --workspace` **68 passed / 0 failed**（上轮 62，新增 6 项）；Release 便携验证 **106 项 PASS 90 / FAIL 0**；异常注入 **73 项 PASS 64 / FAIL 0**；真实窗口 UI/IPC/CSP **21/21、CSP 0 违规**；Release EXE **9,993,216 字节**，SHA-256 **`41A8F6B4759107625487FE605820FAABF20D312A560AE9765949027D100F7800`**。

**第三轮审计当时的门禁（历史记录）：** 当时 T1-01 尚待独立审计；第四轮复核及用户验收现已通过，T1-01 当前为验收完成。PR #1 仍未合并，main 未修改；T1-02 未开始。TOCTOU 按 DEC-029 作为已接受但未修复的残余风险单独追踪。

- [ ] 阶段 2：计划、优先级与当前工作。
- [ ] 阶段 3：每日复盘与提醒。
- [ ] 阶段 4：日志、搜索与报表。
- [ ] 阶段 5：附件、数据清理与备份恢复。
- [ ] 阶段 6：发布与最终验收（含新增 T6-07 Windows 系统集成验收）。

## 当前风险与注意事项

1. 普通 SQLite 不提供数据库文件加密；应避免把数据库放入公开共享目录，并依赖 Windows 账户/磁盘访问权限保护本地文件。
2. 备份频率、轮转数量和自动备份默认策略仍待确认；在策略确认前不得声称自动备份已实现。
3. SQLite WAL 模式下不得简单复制正在使用的主数据库文件作为可靠备份；备份实现应使用 SQLite 在线备份 API 或经过验证的一致性快照流程。
4. 正式应用目录移动、物理拔除 D 盘、D:/WorkManager 正式路径实跑和管理员 Process Monitor 审计需在阶段 6 发布验收补测。
5. T0-06 并未取消：完整断网流程由 T6-04 验收；托盘、开机启动、单实例和通知由 T6-07 验收。
6. 业务功能尚未实现；T1-01 只完成基础设施，技术验证与自测通过不等于业务功能完成或独立审计通过。
7. Release 产物当前为 `target/release/workmanager.exe`（Tauri `--no-bundle` 不改名）；正式便携包中 `WorkManager.exe` 的命名与目录组装属于 T6-01，T1-01 运行时验证采用复制重命名后运行。
8. 应用级单实例保护尚未实现（规划在 T6-07），因此允许多个 WorkManager 实例运行。数据库首次初始化已由 `LockFileEx` 跨进程锁串行化；R2-01 修复等待锁进程的 WAL 误判，R3-02 进一步用“底层锁竞争确认信号 + 完整 `Database::initialize()` + 10/10 多轮真实双进程测试”补强测试证据。应用级单实例仍待 T6-07。
9. 启动时执行完整 `PRAGMA integrity_check`；数据库规模增大后启动耗时会增长，后续性能任务需评估改为 `quick_check` 或按需检查。
10. 正常退出时已显式关闭 SQLite 连接（触发 WAL checkpoint 并清理 `-wal`/`-shm`，实测关闭后仅剩 `work.db`）；进程被强制结束（任务管理器/断电）时无法执行该逻辑，依赖 SQLite WAL 恢复与下次启动完整性检查兜底。
11. `%LOCALAPPDATA%\EBWebView` 在本机验证开始前已存在（创建于 2024 年，本次运行前后时间戳与条目未变化）；WorkManager 专属 C 盘目录 `%LOCALAPPDATA%\com.workmanager.portable`、`%APPDATA%\com.workmanager.portable` 不存在。该共享目录的历史来源需在发布阶段审计确认。
12. **【已接受残余风险 DEC-029】路径校验 TOCTOU 未关闭：** 真实最终路径/卷身份校验与后续目录创建、写探针、初始化锁、SQLite 按路径打开之间仍非原子，存在理论竞争窗口。用户于 2026-11-18 明确接受该风险在 T1-01 内不彻底关闭，转入[独立安全加固 Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)。当前实现的前置校验、创建后复验和数据库初始化前复验仍保留；但不得宣称“任何情况下都不会写入 C 盘”，也不得静默回退 C 盘。后续加固需先提交句柄相对操作 + SQLite VFS/受控折衷方案设计和 PoC，未经用户另行授权不得启动。
13. **D 根卷信任锚已独立验证（R3-01 已修复）：** 生产路径现在用 `GetVolumeNameForVolumeMountPointW` 验证 D: 是真实卷挂载点、与 D 根目录句柄 `VOLUME_NAME_GUID` 一致、`QueryDosDeviceW("D:")` 映射为真实 NT 设备卷且与句柄 `VOLUME_NAME_NT` 一致、D 根与 C 根不同卷；任一步失败返回 `path-root-trust-anchor-invalid` 并在写入前 fail-closed。实测：正常 D 盘（D 挂载点 GUID=`\\?\volume{519fbe4e-…}`，NT=`\device\harddiskvolume4`，QueryDosDevice=`\Device\HarddiskVolume4`，C 盘为不同卷）、真实 SUBST Q:→C: 候选根被拒绝。**未实机验证**：真实映射网络盘、D 盘路径下真实跨卷目录挂载点、真实 D:→C: SUBST（D: 为真实物理卷无法构造）；非 Windows 降级实现未交叉编译验证。
14. 既有安全规则未变：卷类型白名单、目标真实最终路径检查、目标句柄卷身份比较、Junction 检查、0 字节库/孤儿 sidecar/数据库边界 fail-closed 全部保留；R3 返工后 Release 异常注入 73 项回归无回归。

## 下一步安排

- T1-01 第四轮独立审计及用户验收均已通过，当前状态 **验收完成**；T1-01 代码与 UI 设计文档均已合并到 main。
- **T1-02 项目管理：已完成。** 第二轮独立审计通过、用户已于 2026-11-19 明确接受，PR #7 已合并到 main（`ab6aba32a94d7d091b20f0ab49b25badf26377c4`）。
- **T1-03 第三轮独立审计未通过；第四轮 F1/F2 定向修复完成，等待第四轮独立审计。** 分支 `task/T1-03-quick-create-pending`（第三轮前 HEAD `bad0688`；第三轮审计基准 `489d868`；第四轮修复提交 `d82bdd4`，随后证据/文档同步提交，`origin/main..HEAD` = 22）；第一轮实现提交 `be8d9c2`；第二轮修复提交 `12b1bdf`（P2-02）、`2d91c92`（P3-01/P3-02）；P2-01 证据脱敏与分支历史清理提交 `b6cf344`；第三轮修复提交 `b6a54591b783049142cbbffecd107ec9086723eb`。第四轮已修复 F1（测试根目录信任锚，写操作前 fail closed、不自动创建）与 F2（清理失败立即停止、不递归删除、保留现场）；路径安全专项 93 项（第三轮 60 项全部保留）、FAILED=0、SKIPPED=1；质量门禁/Release E2E/继承回归全部通过。P2-01 **仍未关闭**：旧提交 `2342828` 仍可经 GitHub API 读取（9 个原始日志仍可列出/下载），需仓库所有者提交 GitHub Support 工单完成服务端清理，之后必须做旧 SHA 暴露复检。PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open，不合并；详细测试与证据见 [T1-03-REPORT.md](testing/reports/T1-03-REPORT.md) 与 [第四轮机器可读汇总](testing/reports/T1-03-assets/evidence/round4/round4-verification-summary.json)。
- TOCTOU 残余风险按 DEC-029 接受并延期至[Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)，未修复、不得宣称绝不写入 C 盘；未经用户另行授权不得开始完整句柄相对改造/custom SQLite VFS。
- 备份策略（OPEN-001/002/003）未确认前，不实施、也不宣称自动备份。
- 最小化提醒/Toast、托盘、单实例等系统集成仍按计划在阶段 6（T6-07）验收。

## 进度口径

- 文档调整完成不等于代码实现完成。
- 代码完成不等于测试通过。
- 测试通过不等于独立审计通过。
- 每个任务只有在测试证据可复核、独立审计通过并同步更新开发计划后，才标记为验收完成。


## 第四轮独立审计结果（2026-11-18）

- [第四轮独立审计报告](testing/reports/T1-01-FOURTH-AUDIT-REPORT.md)：R3-01 P1 与 R3-02 P2 代码审查及已提交测试证据复核通过。
- R3-01：生产信任锚调用链、D/C 卷 GUID 比较、QueryDosDevice 映射检查及 fail-closed 顺序通过复核。
- R3-02：观察器仅在 `cfg(test)` 编译；仅底层 `LockFileEx` 明确返回锁竞争时通知；waiter 走完整 `Database::initialize()`；10/10 稳定性日志通过复核。
- 审计证据来自已提交 Windows 10 脱敏日志；本轮未在开发机独立重放，GitHub 当前无 Actions/status checks。
- **当前状态：T1-01 验收完成（用户于 2026-11-18 明确确认）。** PR #1 已合并到 main（commit `260e6c0`）；UI 设计文档 PR #4 已合并（commit `938f21c`）；T1-02 尚未开始。
- TOCTOU 按 DEC-029 接受并延期至 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)，未修复；其余未实机验证场景详见第四轮审计报告。


## T1-01 用户验收结果（2026-11-18）

- 用户明确回复“接受”，确认接受 T1-01 当前交付，包括第四轮独立审计结论及 DEC-029 中已接受但未修复的 TOCTOU 残余风险。
- **T1-01：验收完成。** 验收记录见 [T1-01-USER-ACCEPTANCE.md](testing/reports/T1-01-USER-ACCEPTANCE.md)。
- 验收记录形成时 PR #1 仍为 Open、未合并；之后 PR #1 于 2026-11-18 合并到 main（commit `260e6c0`）。
- T1-02 已启动，当前处于开发中；完成后进入待审计。
- TOCTOU 继续由 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2) 跟踪，仍未修复；不得宣称绝对不会写入 C 盘。


## T1-01 PR 合并结果（2026-11-18）

- T1-01 用户验收完成后，PR #1 于 2026-11-18 10:07（北京时间）合并到 main。
- 合并提交：`260e6c07802a297529d8bda1e2d9239fca90fc10`。
- **T1-01 代码现已进入 main；T1-02 已于 2026-11-18 启动开发。**

## T1-02 交付结果（2026-11-19，独立审计、用户验收及 PR 合并全部完成）

**任务：** 项目创建、编辑、归档。  
**分支：** `task/T1-02-project-management`（基于 main `0cafde6`）；[PR #7](https://github.com/shuaikun853-dev/work-kanban/pull/7)，**已合并**；合并提交 `ab6aba32a94d7d091b20f0ab49b25badf26377c4`。  
**状态：** **验收完成**。第二轮独立审计通过；用户于 2026-11-19 明确接受；PR #7 已合并到 main。T1-03 尚未开始，等待单独启动指示。

### 实现范围

- **Migration：** 新增 `0002_projects.sql`，schema version 1 → 2；`projects(id, name, is_archived, created_at, updated_at)`；沿用 T1-01 的 `user_version` + 事务化 migration，未修改 0001 历史。
- **Rust Core：** `crates/workmanager-core/src/projects/`（model/repository/service/error）；`Database::write_transaction` 提供 `IMMEDIATE` 写事务与失败回滚；项目 ID 由 Core 生成 UUID；归档为 UPDATE 标记，不删除记录；已归档项目只读并保留在列表。
- **Tauri IPC：** `list_projects`、`create_project`、`update_project`、`archive_project`，typed 请求/响应 DTO + 稳定 `{code,message}` 错误；无任意 SQL / 任意文件接口。
- **前端：** Design Tokens、AppShell、Sidebar、navigation、typed Bridge/DTO Contracts；设置 → 项目管理页面含列表、新建、编辑、归档、loading/空/错误状态、长名称处理；数据库诊断页迁移后功能保留；工作总览/今日工作为结构页并明确标注业务数据未接入（不展示虚构数据）。
- **保留整合：** 会话开始前工作区未提交的 DEC-032 自定义标题栏实现已纳入分支并在 Release 实测（最大化/还原、关闭按钮真实退出）。
- **未实现：** T1-03 / T1-04 / T1-05、每日计划、复盘、报表、附件、备份恢复、TOCTOU 加固。

### 第一轮独立审计问题修复（2026-11-18）

- **P2-01：** 审计点名 9 处 + 静态检查覆盖范围内 23 处，共 **32 处**组件/UI CSS 原始颜色收敛为语义 Design Token（新增 20 个 Token，取值与修改前一致，视觉不变）；新增 `scripts/quality/check-design-tokens.mjs` 与 8 项正反向自测并接入 `npm run check`（18 文件 / 0 违规 / 8/8 PASS）。
- **P3-01：** `src-tauri/src/lib.rs` 过期命令注释已更新为数据库健康检查 + 项目 CRUD；未改命令注册、IPC 或 DTO。
- **P3-02：** Release UI E2E 改为确定性等待（reload 新文档 boot marker、应用壳 + Tauri IPC 就绪、项目 Loading 终态）并保留失败诊断；只改测试脚本，不改产品业务逻辑，空状态与最小窗口断言保留。
- **统计口径：** 主检查 73 项正确；最小窗口实际执行 12 项（旧证据 JSON 因关闭按钮前写盘只持久化 11 项，审计报告 12/12 正确）；返工后 12 项全部写入证据 JSON，并由编排记录进程真实退出码。
- **修复提交：** `881e755`（P2-01 Design Token）、`c3593e6`（P3-01 过期注释）、`a9e4198`（P3-02 E2E 稳定性）、`8e215f8`（证据与文档）。
- 详细证据：[T1-02-AUDIT-FIX-REPORT.md](testing/reports/T1-02-AUDIT-FIX-REPORT.md)、[T1-02-AUDIT-FIX-evidence.json](testing/reports/T1-02-AUDIT-FIX-evidence.json)、[T1-02-AUDIT-FIX-assets/](testing/reports/T1-02-AUDIT-FIX-assets/README.md)。

### 验证结果（详见 [T1-02-REPORT.md](testing/reports/T1-02-REPORT.md)）

| 项目 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --all-targets` | PASS（无 warning） |
| `cargo test --workspace` | **90 passed / 0 failed** |
| `npm run check` | svelte-check 0 errors / 0 warnings；Design Token 检查 18 文件 / 0 违规；Token 自测 8/8 |
| `npm run build` | PASS |
| `npm run tauri build -- --no-bundle` | PASS |
| Release UI/IPC（真实窗口 + 真实 IPC，连续 5 次） | **每次 主检查 73/73 + 最小窗口 12/12**，关闭按钮真实退出（退出码 0），CSP 0，未捕获异常 0 |
| 继承便携验证 | **106 项，90 PASS / 0 FAIL / 1 WARN（既有 EBWebView 历史目录）** |
| 继承异常注入 | **73 项，64 PASS / 0 FAIL** |
| T1-01 诊断页 UI 回归（新 EXE） | 24/24 |
| Release EXE | **10,230,784 字节**；SHA-256 `51BBBA8DD17103D742E1BD4A85B83377F7578D34584F2206F30EDFEC8D3DC7F6` |

### 已知风险 / 未覆盖

- 第一轮独立审计首次失败运行（`projects empty state` 超时）的原始日志不在仓库中；本次基线复现尝试 2/2 通过、未能复现，P3-02 按测试等待策略问题处理，未发现产品逻辑缺陷。
- 项目名称唯一性、删除/恢复、排序偏好等 PRD 未定义行为未实现。
- 归档历史关联测试使用测试探针表模拟未来 work_items；正式关联属于 T1-03。
- 仓库仍无前端组件测试/视觉回归框架；UI 证据来自真实 Release CDP 脚本与截图。
- Design Token 静态检查不覆盖 Svelte `style:` 指令与脚本动态颜色（当前代码无此用法）。
- TOCTOU 按 DEC-029 未修复，延期至 Issue #2；普通 SQLite 未加密；备份策略未确认。
- **T1-03 未开始。**


## T1-02 第二轮独立审计结论（2026-11-19）

- **独立审计结论：通过。** 审计代码基线 `8123e0354bc3d3393944a323ecd59f709ac3b051`；P2-01 第五轮专项复核通过，组件 `style` prop 不再误报，原生 HTML 大小写属性与条件分支回归未退化。
- **独立回归：** `cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo test --workspace`（90/90）、`npm run check`（0 errors / 0 warnings，18 文件 0 违规，49/49）、`npm run build`（156 modules）均通过；Release UI E2E 连续 5/5 通过，每次主检查 73/73、最小窗口 12/12、CSP 0、页面未捕获异常 0、关闭进程退出码 0。
- **当时门禁：** 第二轮独立审计通过后进入待用户验收；用户随后于 2026-11-19 明确接受，PR #7 已合并。当前 T1-02 验收完成；T1-03 尚未启动。
- 审计报告：[T1-02 第二轮独立审计报告](testing/reports/T1-02-SECOND-INDEPENDENT-AUDIT-REPORT.md)；机器证据：[T1-02 第二轮审计证据](testing/reports/T1-02-SECOND-INDEPENDENT-AUDIT-evidence.json)；用户验收清单：[T1-02-USER-ACCEPTANCE.md](testing/reports/T1-02-USER-ACCEPTANCE.md)。


## T1-02 用户验收结论（2026-11-19）

- **用户结论：接受 T1-02。** 用户于 2026-11-19 在当前对话明确回复“接受 T1-02”。
- **状态：** 用户验收通过，PR #7 已合并到 main，合并提交 `ab6aba32a94d7d091b20f0ab49b25badf26377c4`；T1-02 标记为验收完成。T1-03 尚未启动，等待用户单独指示。
- **验收记录：** [T1-02-USER-ACCEPTANCE.md](testing/reports/T1-02-USER-ACCEPTANCE.md)。用户整体接受结论已记录；对话未逐项回填清单，不伪造逐项操作记录。


## T1-02 最终交付状态（2026-11-19）

- **最终状态：验收完成。** 第二轮独立审计通过；用户明确回复“接受 T1-02”；PR #7 已合并。
- **合并提交：** `ab6aba32a94d7d091b20f0ab49b25badf26377c4`；当前 `main` HEAD 与该提交一致。
- **下一任务：** T1-03 工作事项快速创建和待安排区域，当前未开始；等待用户单独启动指示。


## T1-03 开发启动记录（2026-11-19）

- 用户已明确授权启动 T1-03「工作事项快速创建和待安排区域」。
- 开发分支：`task/T1-03-quick-create-pending`；基线 main：`018e851e8daf5835391a7b61caf881bc57c2ad42`。
- 任务说明：`docs/development/tasks/T1-03-Quick-Work-Item-Creation.md`。
- 当前状态：开发准备中；归档项目是否允许被新建工作选择待用户确认。确认前不擅自实现该规则。
- T1-04、T1-05 均未启动；本任务完成自测后进入独立审计，不自行合并 PR。


## T1-03 项目归属规则确认（2026-11-19）

用户明确确认：**新建工作事项不允许选择已归档项目**。已记录为 DEC-033，并同步更新 PRD V0.3.2 与 T1-03 任务说明。实现时，前端只展示未归档项目，Rust Core 必须在创建事务内拒绝已归档项目 ID；不归属项目仍可创建；既有工作事项的项目历史关联必须保留。

## T1-03 开发与自测结果（2026-11-19，待独立审计）

**任务：** 工作事项快速创建和待安排区域（T1-03）。
**分支：** `task/T1-03-quick-create-pending`（基线 `018e851`）；实现提交 `be8d9c2e9c78710690de189936d6ee65f48ed8df`；[PR #8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 指向 main，保持 **Open**。
**状态：** **待独立审计**。代码、自动化测试、Windows Release 实测与证据已完成；开发代理不自行宣布审计通过或用户验收完成；未合并 PR、未修改 main。

### 实现范围

- **Migration：** 新增 `0003_work_items.sql`，schema version 2 → 3；`work_items` 表含稳定 ID、可空 `project_id`（外键 `ON DELETE RESTRICT`）、标题 CHECK、生命周期五值 CHECK、可空 `importance/urgency`（1–5 或 NULL）、可空 `due_date/description`、时间戳与待安排索引；未修改 0001/0002。
- **Rust Core：** 新增 `crates/workmanager-core/src/work_items/`（model/repository/service/error）；标题 trim 后非空；Core 生成 UUID；默认 `pending`；相同标题独立记录；**DEC-033：项目存在性与 `is_archived = 0` 校验与插入在同一个 `IMMEDIATE` 事务内**；待安排查询只返回 `pending`，含未归属与归档项目历史关联；归档不改写既有 `project_id`。
- **Tauri IPC：** `create_work_item`、`list_pending_work_items`；serde camelCase、请求 `deny_unknown_fields`、`spawn_blocking`、结构化错误 `work-item-title-empty` / `project-not-found` / `project-archived`。
- **前端：** 今日工作页下“待安排”次级视图（**不新增一级导航**、未修改 AppShell/Sidebar/Design Tokens）+ 快速创建对话框（仅标题 + 可选未归档项目 + 保存/取消）；loading/empty/error/list 状态；重复提交保护；创建成功后从后端重新读取；归档竞态错误提示并刷新选项；归档项目历史关联显示“项目已归档”。
- **验证工具：** T1-03 Release E2E（主检查 70 项、最小窗口 12 项、重启持久化 17 项、数据库探针 25 项）、Bridge 运行时契约 Node 测试 10 项（接入 `npm run check`）。

### 验证结果

| 项目 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | PASS（退出码 0） |
| `cargo check --workspace --all-targets` | PASS（退出码 0） |
| `cargo test --workspace` | **123 passed / 0 failed**（基线 90 + 新增 33） |
| `npm run check` | PASS（svelte-check 0/0；Bridge 10/10；Design Token 49/49） |
| `npm run build` | PASS |
| T1-03 Release 主 UI/IPC | **70/70 PASS** |
| T1-03 最小窗口 860×640 + 真实关闭 | **12/12 PASS**，进程退出码 **0** |
| T1-03 关闭重开持久化 | **17/17 PASS**，进程退出码 **0** |
| T1-03 数据库只读探针 | **25/25 PASS**（关闭后/重启后） |
| 继承便携验证 | **106 项，90 PASS / 0 FAIL / 1 WARN** |
| 继承异常注入 | **73 项，64 PASS / 0 FAIL** |
| 继承 T1-02 Release UI E2E | 主 73/73；最小窗口 12/12；关闭退出码 0 |
| Release EXE | **10,351,616 字节**；SHA-256 `22af942fe2817388596118fc7cb66f34fce4e8c5e2367fe1a2942dc13dd66b23` |

### 证据

- 测试报告：[T1-03-REPORT.md](testing/reports/T1-03-REPORT.md)
- 证据索引与截图：[T1-03-assets/](testing/reports/T1-03-assets/README.md)
- 预编码设计：[T1-03-Implementation-Design.md](development/tasks/T1-03-Implementation-Design.md)
- PR：[#8](https://github.com/shuaikun853-dev/work-kanban/pull/8)

### 遗留风险 / 未覆盖

- 普通 SQLite 未加密（DEC-028 已接受）；TOCTOU 按 DEC-029 未修复并延期至 [Issue #2](https://github.com/shuaikun853-dev/work-kanban/issues/2)。
- 待安排排序固定为 `created_at DESC, id DESC`；手动排序/优先级/状态流转/计划/复盘/附件/报表/备份恢复属于后续任务，本任务未实现。
- 继承验证脚本仅更新 schema 版本断言（2 → 3），未改变产品行为。
- **下一步：** 等待独立审计；审计通过前不合并 PR、不开始 T1-04/T1-05。

## T1-03 第二轮定向修复结果（2026-11-19，等待第二轮独立审计）

**任务：** T1-03 工作事项快速创建和待安排区域 — 第一轮独立审计四项问题定向修复。
**当前状态：** **第二轮定向修复完成，等待第二轮独立审计**。PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open；main 未修改。

### 修复内容

| 审计问题 | 修复 | 验证 |
|---|---|---|
| **P2-01** 原始日志与机器信息提交 | 删除 `T1-03-assets/logs/`（9 个原始日志）；11 个 JSON 证据脱敏；新增 `SANITIZATION.md`；重写本任务分支 docs/evidence 提交并 `--force-with-lease` 推送（旧 HEAD `2342828` → 新 HEAD `b6cf344`；本地恢复分支/bundle 保留） | 当前证据扫描 0 命中；脱敏前后结构一致性 11/11；分支新增历史深度扫描 0 命中 |
| **P2-02** Rust / TS DTO 契约不一致 | `WorkItemDto` 统一为 Rust 实际 10 字段；Bridge 严格拒绝缺字段/类型错误/非法状态/未知字段；Rust 完整序列化测试；Node 契约测试 17 项 | Rust 124/124；Bridge 17/17；真实 E2E 创建响应严格校验通过 |
| **P3-01** 创建成功提示时机不准确 | 创建成功/列表刷新成功/刷新失败三态分离；刷新成功后才提示已更新；失败显示 warning + 重试；不重复创建 | E2E 中间态/成功态/失败/重试/无重复创建断言；2 张新截图 |
| **P3-02** UAT 脚本缺少数据库复用保护 | 新增 `T1-03UatPath.ps1`：规范化路径、限定专用测试根目录、拒绝正式目录/根目录外/`..` 越界/已知数据库/非空目录；不删除/不覆盖 | 路径安全专项 23/23 PASS；不安全目录编排退出码 2 |

### 验证结果

| 项目 | 结果 |
|---|---|
| `cargo fmt --all -- --check` / `cargo check --workspace --all-targets` | PASS（退出码 0） |
| `cargo test --workspace` | **124 passed / 0 failed** |
| `npm run check` | PASS（svelte-check 0/0；Bridge 17/17；Design Token 49/49） |
| `npm run build` | PASS |
| Bridge DTO 专项（`node --test scripts/quality/work-item-bridge.test.mjs`） | **17/17 PASS** |
| UAT 路径安全专项（`test-t1-03-uat-path.ps1`） | **23/23 PASS** |
| T1-03 Release 主 UI/IPC（新 EXE） | **84/84 PASS** |
| T1-03 最小窗口 + 真实关闭 | **12/12 PASS**，退出码 0 |
| T1-03 关闭重开持久化 | **17/17 PASS**，退出码 0 |
| T1-03 数据库只读探针 | **25/25 PASS**（main 后 5 条 / 重启后 6 条；外键 0 违规） |
| 继承便携验证 | **106 项，90 PASS / 0 FAIL / 1 WARN 保留** |
| 继承异常注入 | **73 项，64 PASS / 0 FAIL** |
| 继承 T1-02 UI E2E | 主 73/73；最小窗口 12/12；关闭退出码 0 |
| Release EXE | **10,352,128 字节**；SHA-256 `3f12bbce1c8abb2244d65e814264662f56a982caf1875103a821cb17e8bfa9e3` |

### 证据与 Git

- 报告：[T1-03-REPORT.md](testing/reports/T1-03-REPORT.md)
- 证据：[T1-03-assets/](testing/reports/T1-03-assets/README.md)（19 张截图、11 个脱敏 JSON、脱敏说明）
- 第二轮修复提交：`12b1bdf`（P2-02）、`2d91c92`（P3-01/P3-02）；历史清理提交 `b6cf344`
- PR：[#8](https://github.com/shuaikun853-dev/work-kanban/pull/8)（Open，不合并）

### 遗留风险

- 尚未第二轮独立审计/用户验收；普通 SQLite 未加密（DEC-028）；TOCTOU 按 DEC-029 延期至 Issue #2。
- 仓库基线 main 中既有 T1-01/T1-02 历史证据仍含同类机器信息（非本 PR 新增，未扩大修改）。
- GitHub 不可达对象可能保留有限缓存；不能宣称服务端立即物理删除。

## T1-03 第三轮定向修复结果（2026-11-20，等待第三轮独立审计）

**任务：** T1-03 工作事项快速创建和待安排区域 — 第二轮独立审计仍未关闭的 P2-01/P3-02 定向修复。
**当前状态：** **第三轮定向修复完成，等待第三轮独立审计**。P3-02 已修复并完成本地验证；P2-01 **仍未关闭**（旧提交 `2342828` 仍可经 GitHub API 读取，GitHub Support 服务端清理未完成）。PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open；main 未修改；T1-04/T1-05 未启动；开发代理不自行宣布审计/验收通过。

### 修复内容

| 问题 | 修复 | 验证 |
|---|---|---|
| **P2-01** 机器信息/原始日志历史对象 | 复扫当前分支与 PR #8 文本：当前 assets 33 个文件（19 张 PNG）敏感值命中 0；分支增量 18 个提交 / 5,773 次文件树扫描，分支新增敏感命中 0；远端 18 个 ref、无 tag、无 ref 指向旧提交；PR #8 正文 2,091 字符/SHA-256 `4621bf70…f660`、2 条 issue 评论、0 review，敏感类别/旧日志文件名/抽样原始行命中 0。**旧提交 `2342828852abee43ab56610e7d1fa91a02310bfe` 仍可经 GitHub API 读取（HTTP 200），其 9 个原始 T1-03 命令日志仍可列出/下载（共 147,009 字节）**；GitHub Support 服务端清理未执行（工单材料已准备，需仓库所有者提交） | 分支历史/PR 文本复扫通过；旧 SHA 暴露检查未通过 → **P2-01 保持 OPEN/未关闭**；Support 清理完成后必须复检旧 SHA |
| **P3-02** UAT 路径安全（重解析点/最终路径/卷身份） | `scripts/verify/T1-03UatPath.ps1` 改用 Windows 原生句柄 API：`CreateFileW` + `GetFileInformationByHandleEx`（`FILE_ATTRIBUTE_TAG_INFO`/`FILE_ID_INFO`）+ `GetFinalPathNameByHandleW`，`FILE_FLAG_BACKUP_SEMANTICS` + `FILE_FLAG_OPEN_REPARSE_POINT`；拒绝测试根自身及每个已存在路径分量（盘符根→输出）上的未批准 Junction/符号链接/其他重解析点，校验真实最终路径在 `D:\WorkManager-test-data` 内、`D:\WorkManager` 外，校验卷序列号（FileIdInfo）与盘符根/测试根一致；拒绝 UNC/设备/相对/非法字符/保留名/末尾点或空格；缺失输出父目录仅在已校验安全存在祖先下允许；身份无法确认 fail-closed；批准重解析点白名单为空。`verify-t1-03-ui.ps1` 在创建 UAT 根后、创建应用目录后、复制 EXE 前后、每次应用启动前（数据库写入前）原生复验。TOCTOU 窗口已记录但**未消除**（DEC-029 / Issue #2 仍适用） | `test-t1-03-uat-path.ps1`：原 23 项保留 + 新增真实 Junction/重解析点/无副作用检查 = **60 项，FAILED=0；SKIPPED=1 显式记录且不计为 PASS**（非管理员进程无 SeCreateSymbolicLinkPrivilege、未启用开发者模式，`mklink /D` 退出码 1）；真实 `mklink /J` 覆盖测试根自身、测试根路径分量、中间分量、输出目录、指向正式根、指向 C 盘、指向测试根内部共 7 类全部拒绝（tag `0xA0000003`）；无副作用检查：canary/假 DB/EXE/编排产物不变、Junction 目标未被触碰、正式根未创建、清理仅删链接（非递归）；退出码 0 |

### 验证结果

| 项目 | 结果 |
|---|---|
| `cargo fmt --all -- --check` / `cargo check --workspace --all-targets` | PASS（退出码 0） |
| `cargo test --workspace` | **124 passed / 0 failed**（18 个测试套件） |
| `npm run check` | PASS（svelte-check 0 errors / 0 warnings；Bridge 17/17；Design Token 22 文件 / 0 违规；Token 自测 49/49） |
| `npm run build` / `git diff --check` | PASS（退出码 0） |
| 路径安全专项（`test-t1-03-uat-path.ps1`） | **60 项，FAILED=0；SKIPPED=1（已记录，不计 PASS）**，退出码 0 |
| T1-03 Release E2E（新 UAT 目录） | **主 UI/IPC 84/84；最小窗口 12/12；重启持久化 17/17；数据库探针 25/25**；两次真实关闭退出码 0；CSP 违规 0 |
| 继承便携验证 | **106 项，90 PASS / 0 FAIL / 1 WARN（既有 WARN 保留）/ 15 INFO**，退出码 0 |
| 继承异常注入 | **73 项，64 PASS / 0 FAIL / 9 INFO**，退出码 0 |
| 继承 T1-02 UI E2E | 主 73/73；最小窗口 12/12；关闭退出码 0 |
| Release EXE | **10,352,128 字节**；SHA-256 `3f12bbce1c8abb2244d65e814264662f56a982caf1875103a821cb17e8bfa9e3`（产品代码未变，与第二轮一致） |

### 证据与 Git

- 报告：[T1-03-REPORT.md](testing/reports/T1-03-REPORT.md)
- 证据：[T1-03-assets/](testing/reports/T1-03-assets/README.md)；路径安全证据 `docs/testing/reports/T1-03-assets/evidence/t1-03-uat-path-evidence.json`（60 项）；第三轮汇总 `docs/testing/reports/T1-03-assets/evidence/round3-verification-summary.json`
- 分支：`task/T1-03-quick-create-pending`；第三轮前 HEAD `bad0688ee9de5e07f769d64d7fc44e3f182a960d`；main 基线 `018e851e8daf5835391a7b61caf881bc57c2ad42`
- 第三轮修复提交：`b6a54591b783049142cbbffecd107ec9086723eb`（另有后续文档复核提交，PR #8 时间线可见）
- PR：[#8](https://github.com/shuaikun853-dev/work-kanban/pull/8)（Open，不合并）

### 遗留风险

- **P2-01 未关闭：** 旧提交 `2342828` 及其 9 个原始日志仍可经 GitHub API 读取，只有 GitHub Support 能清理服务端对象/缓存；仓库所有者提交工单并清理后必须复检旧 SHA 暴露。
- main 基线既有 T1-01/T1-02 历史证据仍含同类机器信息（属 main 既有内容、非本 PR 新增，未扩大修改，属独立修复范围）。
- TOCTOU 未消除：原生校验降低了窗口但校验与后续目录/EXE/数据库操作仍非原子（DEC-029 / Issue #2 仍适用）。
- 产品 SQLite 未加密（DEC-028）；备份策略未确认。

## T1-03 第四轮定向修复结果（2026-11-20，等待第四轮独立审计）

**任务：** T1-03 工作事项快速创建和待安排区域 — 第三轮独立审计阻塞项 F1/F2 定向修复及证据/文档一致性修复。
**当前状态：** **第四轮定向修复完成，等待第四轮独立审计**。F1/F2 已修复并通过真实文件系统故障注入；P2-01 **仍未关闭**（旧提交 `2342828` 仍可经 GitHub API 读取，GitHub Support 服务端清理未完成）。PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 保持 Open；main 未修改；T1-04/T1-05 未启动；开发代理不自行宣布审计/验收通过。

### 修复内容

| 问题 | 修复 | 验证 |
|---|---|---|
| **F1** 测试根目录未验证就创建测试沙箱 | `scripts/verify/test-t1-03-uat-path.ps1` 在任何写操作之前调用信任锚 `Assert-T103UatTrustedTestRoot`：原生句柄验证测试根存在、真实目录、全部已存在祖先组件、拒绝未批准重解析点、真实最终路径与预期一致、卷身份一致、不在正式目录内；缺失/身份无法确认时 fail closed，**绝不自动创建测试根目录**。新增真实 Junction 根替换 + 外部 Canary 的真实入口子进程测试；`-TestRootOverride` 仅用于故障注入且不能执行完整套件；`verify-t1-03-ui.ps1` 同样在任何写操作前验证信任锚 | F1 子进程 exit=2、拒绝执行；外部 Canary 内容/目录结构不变；无沙箱创建；未写默认证据；默认测试根目录未被触碰；测试根缺失场景未自动创建 |
| **F2** Junction 清理失败后仍递归删除 | 新增 fail-closed 沙箱清理：清理前复验沙箱身份（卷序列号 + 文件 ID + 真实最终路径），逐个删除并复验跟踪链接，扫描沙箱确认无未预期 reparse point，再次复验身份；任一条件不满足立即停止（不执行整个沙箱递归删除），保留沙箱与外部目标目录并输出可定位 WARN/FAIL；仅全部通过后执行逐条目校验的安全递归删除，绝不跟随链接进入外部目录 | 4 类故障注入（删除失败/链接重建/未跟踪链接/身份替换）全部停止且 `recursiveDeletePerformed=false`；沙箱与外部 Canary 保留；正常清理 SAFE；失败后 5 个 Canary 复检不变 |
| **证据一致性** | 重新采集当前分支 HEAD、main HEAD、提交数、分支增量扫描数量、T1-03-assets 实际文件数/PNG 数、PR 正文长度与 SHA-256、PR 评论数量与脱敏扫描、远程 refs、旧 SHA 可访问状态；统一 UAT 运行目录（第三轮 `081100`）、资产数（第四轮 62）、提交数（扫描时 22，含证据同步提交）、PR 评论数（4）等数据 | 文档、证据与 PR 文本使用同一轮真实扫描结果；第四轮证据位于 `evidence/round4/`，不覆盖第三轮证据 |

### 验证结果

| 项目 | 结果 |
|---|---|
| `cargo fmt --all -- --check` / `cargo check --workspace --all-targets` | PASS（退出码 0） |
| `cargo test --workspace` | **124 passed / 0 failed**（18 个测试套件） |
| `npm run check` | PASS（svelte-check 0/0；Bridge 17/17；Design Token 22 文件 0 违规、49/49） |
| `npm run build` / `git diff --check` | PASS（退出码 0，167 modules） |
| 路径安全专项（`test-t1-03-uat-path.ps1`，第四轮证据路径） | **93 项，FAILED=0；SKIPPED=1（已记录，不计 PASS）**；第三轮 60 项全部保留；F1/F2 新增 31 项全部存在；退出码 0；沙箱清理 SAFE |
| T1-03 Release E2E（新 UAT 目录 `t1-03-ui-r4-20261120-181549`） | **主 UI/IPC 84/84；最小窗口 12/12；重启持久化 17/17；数据库探针 25/25**；两次真实关闭退出码 0/0；CSP 违规 0；页面未捕获异常 0 |
| 继承便携验证 | **106 项，90 PASS / 0 FAIL / 1 WARN（既有 WARN 保留）/ 15 INFO**，退出码 0 |
| 继承异常注入 | **73 项，64 PASS / 0 FAIL / 9 INFO**，退出码 0 |
| 继承 T1-02 UI E2E | 主 73/73；最小窗口 12/12；关闭退出码 0（首次执行出现窗口尺寸/加载超时的环境性失败，无并发负载单独重跑通过；产品代码未修改） |
| Release EXE | **10,352,128 字节**；SHA-256 `3f12bbce1c8abb2244d65e814264662f56a982caf1875103a821cb17e8bfa9e3`（产品代码未变，与第二/三轮一致） |

### 证据与 Git

- 报告：[T1-03-REPORT.md](testing/reports/T1-03-REPORT.md)
- 证据：[T1-03-assets/](testing/reports/T1-03-assets/README.md)；第四轮路径安全证据 `docs/testing/reports/T1-03-assets/evidence/round4/t1-03-uat-path-evidence.json`（93 项）；第四轮汇总 `docs/testing/reports/T1-03-assets/evidence/round4/round4-verification-summary.json`；第四轮 UAT 证据与 19 张截图位于 `evidence/round4/`
- 分支：`task/T1-03-quick-create-pending`；第三轮审计基准 HEAD `489d8689484c2cf744893bd3ee08dc7b25b5c8b8`；第四轮修复提交 `d82bdd47ae7c3c27fb4383d72ee16a131c89036d`；随后为第四轮证据/文档同步提交（`origin/main..HEAD` = 22）；main 基线 `018e851e8daf5835391a7b61caf881bc57c2ad42`
- PR：[#8](https://github.com/shuaikun853-dev/work-kanban/pull/8)（Open，不合并；正文已更新为第四轮状态）

### 遗留风险

- **P2-01 未关闭：** 旧提交 `2342828` 及其 9 个原始日志（147,009 字节）仍可经 GitHub API 读取，只有 GitHub Support 能清理服务端对象/缓存；仓库所有者提交工单并清理后必须复检旧 SHA 暴露。
- main 基线既有 T1-01/T1-02 历史证据仍含同类机器信息（属 main 既有内容、非本 PR 新增，未扩大修改，属独立修复范围）。
- TOCTOU 未消除：F1/F2 降低了写前验证与清理风险，但校验与后续目录/EXE/数据库操作仍非原子（DEC-029 / Issue #2 仍适用）。
- 产品 SQLite 未加密（DEC-028）；备份策略未确认。
- 第四轮未修改产品代码；T1-02 UI E2E 首次执行的环境性失败已如实记录并在无并发负载下重跑通过。

## T1-04 第五轮定向修复结果（2026-11-24，等待独立代码审计）

**任务：** T1-04 多项目独立副本创建。
**当前状态：** **第五轮定向修复完成；开发与自测完成，等待独立代码审计**。开发代理不自行宣布独立审计或用户验收通过；T1-03 的审计/验收状态保持原样。
**第五轮修复提交：** 测试先行 `b4f641a`；实现与验证工具 `e6b3f22`；文档与证据提交见 Git 日志。未改写既有 T1-04 历史提交。
**分支与基线：** `task/T1-04-multi-project-copies`，从 T1-03 最新真实 HEAD `e8205cae22e98afce6480f5a5a0695543a61dee3` 堆叠创建；main 基线 `018e851e8daf5835391a7b61caf881bc57c2ad42` 未修改；PR #8 Open、未合并。
**Pull Request：** 未创建指向 main 的 T1-04 PR（PR #8 未合并，直接创建会把 T1-03 变更重复带入）；仅推送独立任务分支。
**报告与证据：** [T1-04-REPORT.md](testing/reports/T1-04-REPORT.md)；[T1-04-assets/](testing/reports/T1-04-assets/README.md)；设计：[T1-04-Implementation-Design.md](development/tasks/T1-04-Implementation-Design.md)。

### 第二轮独立审计问题逐项结果

| 编号 | 原问题 | 本轮修复 | 证据 |
|---|---|---|---|
| T104-01 | UAT 故障注入/数据库探针仅用 `abspath()` 字符串前缀，不能防 Junction/符号链接/重解析点 | 新增 `T1-04UatPath.ps1` + `guard-t1-04-path.ps1`，复用 T1-03 Windows 原生句柄/信任锚/卷身份/最终路径校验；Python 脚本在 `sqlite3.connect()` 与写文件前调用原生守卫；证据目录固定为 `<uat-root>\evidence` 的直接 `.json` 文件；探针移除标题/路径等不必要输出 | Junction 专项 9 PASS / 0 FAIL / 1 SKIP（文件符号链接权限不足）；正常、祖先 Junction、叶子重解析点、证据目录 Junction、失败不连接数据库、失败不写外部文件均覆盖 |
| T104-02 | IPC 已提交但响应异常时用户重试会重复创建 | 客户端为一次逻辑批量操作生成 UUID `requestId`，与标题/项目顺序绑定并在不确定结果时复用；Rust Core 在同一 `IMMEDIATE` 写事务内直接复用 `work_item_creation_groups.id` 作为请求标识，返回既有批次或稳定冲突；无新增 migration | Rust 24 项（含并发同请求标识/标题冲突/项目列表冲突/归档后重试）；真实 Release IPC 响应替换 + 同 requestId 重试：仍 1 组 / 2 副本 / 2 成员 |
| T104-03 | TDD Red/Green 证据不足 | 先提交测试 `b4f641a`；先记录编译 Red 与 6 项行为 Red，再实现；保留完整命令/退出码/原始输出 | `T104-03-*` 证据；Green Rust 158 passed / 0 failed |
| T104-04 | Migration 与原子性测试覆盖不足 | 新增创建组 INSERT 真实 trigger 回滚测试；新增真实 0004 索引名冲突失败回滚测试（创建两张表后因索引冲突失败），验证 user_version 仍 3、表不存在、无 version 4、历史行不变，删除冲突索引后成功升级 4 | `creation_groups_migration` 6/6；`work_item_copies` 24/24 |
| T104-05 | STATUS 与 DEVELOPMENT_PLAN 的 T1-04 状态不一致 | 两文档统一为“第五轮定向修复完成；开发与自测完成，等待独立代码审计”；未标记审计/验收通过，未修改 T1-03 状态 | 本文与 [DEVELOPMENT_PLAN.md](development/DEVELOPMENT_PLAN.md) |
| T104-06 | `cspViolations = null` 但报告声明 0 违规 | 在导航/刷新前安装 `securitypolicyviolation` 监听器；证据写实际数组；采集失败记录 `collection-failed`，不再伪造 0；页面异常与 CSP 分别记录；重新执行 Release E2E | CSP 实际采集 `[]`，`cspCapture.status=captured`；页面异常 0；证据 `T104-06-csp-evidence.json` |

### TDD 与质量门禁（真实执行，退出码 0）

- 测试先行提交：`b4f641a`（新增幂等、创建组 trigger、并发同步、真实 0004 migration 测试；未先改生产行为）。
- Red：先记录缺少 4 参数 API 的编译失败；加入最小接口骨架后 **18 passed / 6 failed**，6 项失败均为待实现幂等语义（同请求标识返回既有批次、冲突、归档后重试、并发、非法标识）。
- Green：`work_item_copies` **24 passed**；`creation_groups_migration` **6 passed**。
- `cargo fmt --all -- --check`、`cargo check --workspace --all-targets`：退出码 0。
- `cargo test --workspace`：**158 passed / 0 failed / 0 ignored（20 套件）**。
- `npm run check`：svelte-check **0 errors / 0 warnings**；Bridge **27/27**；Design Token 22 文件 0 违规、**49/49**。
- `npm run build`：退出码 0（167 modules）。
- `git diff --check`：退出码 0（最终提交前复核）。

### Windows Release E2E（第五轮，独立 UAT，虚构数据）

- Release EXE：**10,457,600 字节**，SHA-256 `0bbe1dc43f59644e51126aeb277abd98cb124e506f69f25d35ef767010ab4166`。
- 主 UI/IPC：**107/107 PASS**；最小窗口：**11/11 PASS**（视口 844×632）；真实 SQLite trigger 原子回滚：**13/13 PASS**；重启持久化：**15/15 PASS**；数据库只读探针：**62/62 PASS**。
- 三次真实关闭退出码 **0/0/0**；CSP 实际采集 0 违规；页面未捕获异常 0。
- 探针：主阶段 14 工作 / 5 组 / 11 成员；故障回滚后完全一致；重启并再次创建后 16 工作 / 6 组 / 13 成员；外键 0 违规、无孤儿成员、无多组副本。
- Release migration 失败回滚：真实 schema 3 数据库 + 与 0004 同名冲突索引启动 Release EXE → 原生错误对话框显示 `migration-failed`，退出码 1；回滚后 `user_version=3`、无 version 4、无两个新表、历史项目/工作事项不变、完整性 ok。证据 `T104-04-release-migration-rollback.txt`。
- 真实 IPC 幂等重试：第一次请求真实提交 2 个项目批次，传输层将响应替换为异常载荷，UI 保留输入；第二次保存复用同一 `requestId`，数据库仍为 1 个创建组 / 2 个副本 / 2 条成员关系。
- 继承回归：T1-01 便携 **106 项（PASS 90 / FAIL 0 / WARN 1 / INFO 15）**；T1-01 异常注入 **73 项（PASS 64 / FAIL 0 / INFO 9）**；T1-02 UI **73/73 + 12/12**；全部退出码 0。

### 证据与 Git

- 第五轮证据：[evidence/round5](testing/reports/T1-04-assets/evidence/round5/)；截图：[screenshots/round5](testing/reports/T1-04-assets/screenshots/round5/)；不覆盖历史证据。
- 分支：`task/T1-04-multi-project-copies`；堆叠基线 `e8205cae22e98afce6480f5a5a0695543a61dee3`；main 基线 `018e851e8daf5835391a7b61caf881bc57c2ad42`。
- PR：未创建 T1-04 main PR（PR [#8](https://github.com/shuaikun853-dev/work-kanban/pull/8) 仍 Open、未合并）。

### 遗留风险 / 未完成项

- **T1-04 未独立审计、未用户验收；本轮仅开发代理自测结果。**
- **T1-03 状态未改变：** 尚未完成独立审计；PR #8 Open；P2-01 仍等待 GitHub Support，旧提交 `2342828` 仍可经 GitHub API 读取，不得宣称已关闭。
- **DEC-029 / Issue #2 TOCTOU 并发路径替换风险仍按原决策延期**；本轮只治理静态 Junction/重解析点/路径身份校验，不宣称解决并发替换。
- PR #8 未合并前不创建 T1-04 main PR；T1-05 及后续任务未开始。
- 普通 SQLite 未加密；文件符号链接场景因当前进程无 `SeCreateSymbolicLinkPrivilege` 显式 SKIP，未伪造 PASS。

## T1-04 第六轮定向修复结果（2026-11-24，等待独立代码审计）

**任务：** T1-04 多项目独立副本创建。
**当前状态：** **T1-04 第六轮定向修复完成；开发与自测完成，等待独立代码审计**。开发代理不自行宣布独立审计或用户验收通过；T1-03 的审计/验收状态保持原样。
**修复范围：** 仅处理第五轮修复后独立复审提出的四项问题（R2-01 路径安全测试自身信任锚与 fail-closed 清理、R2-02 Migration 验证工具绕过原生路径守卫、R2-03 Bridge 响应业务契约校验不足、R2-04 创建组 ID 来源描述不一致）；未重新开发 T1-04、未改变 DEC-034 整批原子事务语义、未新增数据库字段或 migration。
**分支与基线：** `task/T1-04-multi-project-copies`；修复前 HEAD `775496591275be833c688397f323d1990367e4d3`；T1-03 堆叠基线 `e8205cae22e98afce6480f5a5a0695543a61dee3`；main 基线 `018e851e8daf5835391a7b61caf881bc57c2ad42` 未修改；PR #8 Open、未合并；未创建 T1-04 main PR。
**修复提交：** `aefa0f6b80fbc0184be74b48dd8bd465c8e19965`（代码 + 测试 + 验证工具 + 证据 + 技术/任务/报告文档；未 rebase / reset / squash / 强制推送；未改写历史提交）。
**报告与证据：** [T1-04-REPORT.md](testing/reports/T1-04-REPORT.md) 第 11 节；[T1-04-assets/](testing/reports/T1-04-assets/README.md)（`evidence/round6/`）；设计：[T1-04-Implementation-Design.md](development/tasks/T1-04-Implementation-Design.md) 第 12.2 节。

### 四项问题逐项结果

| 编号 | 问题 | 结果 |
|---|---|---|
| R2-01 | 路径安全测试自身信任锚与 fail-closed 清理 | `test-t1-04-path.py` 在任何创建前调用 `test-root` 原生守卫（测试根自身 + 全部祖先 + 重解析点 + 卷身份 + 文件 ID + 真实最终路径）；测试根 / UAT 根 / 数据库目录 / 证据目录创建前后原生复验；新增真实 Junction 重定向测试根/祖先场景；清理复用 `guard-t1-04-cleanup.ps1`（T1-03 fail-closed 安全清理），身份变化/重解析点/守卫失败拒绝删除；证据写入固定 `<UAT根>\evidence\<file>.json` 且写入前后守卫；`formalRootTouched` 硬编码字段替换为正式目录只读身份快照 + 守卫拒绝正式路径证据，无法读取时标记证据不足。专项 **58 项、0 FAIL、1 SKIP（文件符号链接权限不足，显式记录）**，退出码 0 |
| R2-02 | Migration 验证工具绕过原生路径守卫 | `verify-t1-04-migration-failure.ps1` 移除 `GetFullPath().StartsWith` 字符串判断，改为信任锚 → 规划期 UAT 根/数据库目标/证据目录守卫 → 创建后身份复验 → 复制 EXE/启动 Release 前复验；清理只删除 `migration-failure-uat` 子目录并复用 fail-closed 身份复验，证据目录保留写入证据；`t1-04-migration-fixture.py` setup 在 `sqlite3.connect()` 前执行 `database-target` 守卫、独占创建文件后再执行 `database` 守卫，probe 只读连接前执行 `database` 守卫且失败不降级。专项 **31 项、0 FAIL**，退出码 0；真实 Release migration 失败回滚测试保留并通过（schema 3、真实 0004 索引冲突、启动失败对话框、退出码 1、user_version=3、无 version 4/新表、历史数据不变、integrity ok），脚本退出码 0 |
| R2-03 | Bridge 对批量创建响应业务契约校验不足 | `parseCreatedWorkItemCopies(raw, request)` 接收完整请求上下文（requestId/title/projectIds），新增 `groupId === requestId` 与每个副本 `title === request.title.trim()` 校验；Bridge 传入完整上下文；原有 27 项契约测试全部保留并扩展为 **35/35 PASS**；Red 证据为 35 项中 11 项失败（缺失检查），Green 35/35、退出码 0 |
| R2-04 | 技术设计 / Rust 注释 / TypeScript 契约对创建组 ID 来源描述不一致 | 统一为“客户端生成规范 UUID requestId；Rust Core 在 IMMEDIATE 写事务内校验并直接作为创建组主键；工作事项副本 ID 由 Rust Core 生成；相同 requestId 相同业务参数返回既有批次、不同业务参数稳定冲突、不同 requestId 可创建新批次；不新增数据库字段或 migration”。同步 `TECHNICAL_DESIGN.md` 5.4.1、Rust `model.rs`/`service.rs` 注释、`contracts/workItems.ts`、`bridge` 注释、T1-04 设计/任务文档与报告；未改变 DEC-034 语义 |

### 质量门禁与 Release E2E（真实执行，退出码 0）

- `cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo test --workspace --no-fail-fast`、`npm run check`、`npm run build`、`git diff --check` 全部通过（详细计数见 [T1-04-REPORT.md](testing/reports/T1-04-REPORT.md) 第 11 节）。
- Windows Release E2E（Rebuild 后 Release EXE）：主 UI/IPC、最小窗口、SQLite trigger 原子回滚、重启持久化、数据库只读探针、Release migration 失败回滚全部通过；三次真实关闭退出码 0/0/0；CSP 实际采集、页面未捕获异常 0。
- 继承回归：T1-01 便携、T1-01 异常注入、T1-02 UI E2E、T1-03 路径安全专项（`test-t1-03-uat-path.ps1`）全部通过；未修改 T1-03 历史提交与证据。

### 安全证据

- 正式运行目录 `D:\WorkManager`：本机不存在；测试仅做只读身份快照（前后一致），未打开、未修改、未写入。
- 测试根目录信任锚：每项写操作前重新验证（自身 + 全部祖先 + 重解析点 + 卷身份 + 文件 ID + 真实最终路径），测试根本身从不被替换。
- Junction 被拒绝的原始证据、Canary 前后对比、清理 fail-closed 拒绝删除证据、SQLite 连接前原生守卫证据均在 `T1-04-assets/evidence/round6/`。
- 残余风险：DEC-029 / Issue #2 TOCTOU 并发路径替换窗口仍存在，本轮只治理静态 Junction / 重解析点 / 路径身份校验，不宣称消除并发替换；普通 SQLite 未加密。

### 遗留风险 / 未完成项

- **T1-04 未独立审计、未用户验收；本轮仅开发代理自测结果。**
- **T1-03 状态未改变：** 尚未完成独立审计；PR #8 Open；P2-01 仍等待 GitHub Support（旧提交 `2342828` 仍可经 GitHub API 读取），不得宣称已关闭。
- **DEC-029 / Issue #2 TOCTOU 并发路径替换风险仍按原决策延期**，本轮不实施 custom SQLite VFS、不设计新的 Windows 文件系统安全架构。
- PR #8 未合并前不创建 T1-04 main PR；T1-05、用户验收及后续任务未开始。
- 文件符号链接场景因当前进程无 `SeCreateSymbolicLinkPrivilege` 显式 SKIP，未伪造 PASS。

## T1-04 第六轮独立审计后定向补正结果（2026-11-24，R6-01～R6-03，等待独立代码审计）

**任务：** T1-04 多项目独立副本创建。
**当前状态：** **R6-01～R6-03 定向补正完成；开发与自测完成，等待独立代码审计**。开发代理不自行宣布独立审计或用户验收通过；T1-03 的审计/验收状态保持原样。
**修复范围：** 仅处理第六轮独立审计确认的三项残余问题（R6-01 标题 Unicode 空白规范化、R6-02 Migration 清理悬空 Junction 防护、R6-03 注释与任务文档状态）；未重新开发 T1-04、未改变 DEC-034 整批原子事务语义/requestId 幂等设计/创建组 ID 来源、未新增数据库字段或 migration、未修改 T1-03 历史实现/证据。
**分支与基线：** `task/T1-04-multi-project-copies`；修复前 HEAD `de8f6221d66d0b4240f93a8a4737f8d85b4b1e84`；修复前基线 `775496591275be833c688397f323d1990367e4d3`；T1-03 堆叠基线 `e8205cae22e98afce6480f5a5a0695543a61dee3`；远程 main `018e851e8daf5835391a7b61caf881bc57c2ad42` 未修改；PR #8 Open、未合并；未创建 T1-04 main PR。
**报告与证据：** [T1-04-REPORT.md](testing/reports/T1-04-REPORT.md) 第 12 节；[T1-04-assets/](testing/reports/T1-04-assets/README.md)（`evidence/round6-remediation/`，不覆盖 `round6/`）；设计：[T1-04-Implementation-Design.md](development/tasks/T1-04-Implementation-Design.md) 第 3.2.1 / 12.3 节。
**修复提交：** `ada85906c033a98b2e942bd5ff37e09ec119e723`（证据同步提交见 Git 日志；未改写历史提交）。

### 三项问题逐项结果

| 编号 | 问题 | 结果 |
|---|---|---|
| R6-01 | Rust/JavaScript 标题 Unicode 空白规范化不一致 | 新增 `contracts/workItemTitle.ts`，Rust/TS 固定 Unicode `White_Space` 25 字符集合；U+0085 删除、U+FEFF 保留、内部空白/大小写/NFC 不变；对话框、requestId 幂等绑定、Bridge 全部使用同一函数；Rust 逐标量全量断言 + 真实 Rust SQLite 保存/读回 → Bridge 交叉契约 10 场景通过。Bridge **48/48**，交叉契约 **1/1** |
| R6-02 | Migration 清理悬空 Junction 存在性判断不安全 | 新增 `T1-04MigrationCleanup.ps1` 与原生 `Get-T104UatEntryState`；清理前识别 absent/普通目录/文件/Junction/Symbolic Link/其他 reparse point；悬空 Junction 返回 `danglingJunction` 并 fail-closed，`Test-Path` 仅作交叉检查；清理后原生复检，保留 UAT 根/evidence。真实故障注入 **8 PASS / 0 FAIL / 1 SKIP**（Symbolic Link 无权限，显式 SKIP）；Canary 前后一致 |
| R6-03 | Bridge 注释与任务文档状态过期 | 修正创建组 ID 来源注释为“客户端 requestId 经 Rust 校验后直接复用，工作事项 ID 由 Rust Core 生成”；任务状态更新为第六轮独立审计后补正完成、等待独立审计；设计文档新增 Unicode `White_Space` 契约；历史轮次记录保留 |

### 质量门禁与 Release E2E

- `cargo fmt` / `cargo check` / `cargo test --workspace --no-fail-fast` / `npm run check` / `npm run build` / `git diff --check` 全部退出码 0；Rust **162 passed / 0 failed / 1 ignored**（交叉执行器由 Node 调用并通过）；Bridge **48/48**、交叉契约 **1/1**、Design Token **49/49**。
- T1-04 路径安全专项 **58 项 / 0 FAIL / 1 SKIP**；Migration 路径专项 **31 项 / 0 FAIL**。
- Release E2E（最终重建 EXE，SHA-256 `4487b3e1…e7d1`）：主 UI/IPC **107/107**、最小窗口 **11/11**、真实 SQLite trigger 回滚 **13/13**、重启持久化 **15/15**、数据库只读探针 **62/62**；三次真实关闭退出码 **0/0/0**；CSP/页面异常 0。
- 真实 Release migration 失败回滚：原生启动失败对话框、Release 退出码 1、回滚后 `user_version=3`、无 version 4/新表、历史数据不变、完整性 ok；`ROLLBACK/CLEANUP/EVIDENCE` 全 PASS，脚本退出码 0。

### 安全边界 / 遗留

- **正式目录 `D:\WorkManager` 未访问、未修改、未写入**；所有 R6-02 写入均位于经信任锚验证的 `D:\WorkManager-test-data` 唯一测试根。
- 悬空 Junction 为真实对象；当前 Windows 10 19045 的 `Test-Path` 对本次悬空 Junction 返回 `True`，未复现“`Test-Path` false → alreadyAbsent”的具体分支，已在报告中如实记录；未使用模拟对象冒充真实 Junction。Symbolic Link 无权限时显式 SKIP。
- **T1-04 未独立审计、未用户验收；本轮仅开发代理自测结果。** Release EXE 10,458,112 字节，SHA-256 `4487b3e134d479eb4c71671f561c3008a5b97f72bf7728cf6d08a8ad9d62e7d1`。
- **T1-03 状态未改变：** 尚未完成独立审计；PR #8 Open；P2-01 仍等待 GitHub Support（旧提交 `2342828` 仍可经 GitHub API 读取），不得宣称已关闭。
- **DEC-029 / Issue #2 TOCTOU 并发路径替换风险仍按原决策延期**；本轮只修复静态悬空 Junction 存在性判断，不宣称消除并发替换。
- PR #8 未合并前不创建 T1-04 main PR；T1-05、用户验收及后续任务未开始。

## T1-04 Windows Release 与自动化验证（2026-11-30，等待用户验收）

上面 2026-11-24 的段落是当时的自测快照，保留不改。用户随后确认第六轮独立代码审计已经通过。该审计覆盖固定代码基线 `4bd69f1e4c715410490496bc9fbe8e2a60623a0f` 的 T1-04 代码，不代表当时已经完成本次 Windows UAT。

**当前状态：** **Release 构建及自动化验证完成，等待用户验收。** 用户尚未验收，不得标记为验收完成。

**构建：** 独立 worktree `task/T1-04-multi-project-copies`，HEAD 与远端分支均为 `4bd69f1e4c715410490496bc9fbe8e2a60623a0f`。未改产品代码。`npm run tauri build -- --no-bundle` 退出码 0，`Finished release profile [optimized] target(s) in 6m 45s`。EXE `target\release\workmanager.exe`，10,458,112 字节，SHA-256 `a33927a83e35c797a5fa328c23ea100349e65ce3d329d78c730ca4803441c348`。验收副本在 `D:\WorkManager-UAT-T1-04-20261130\WorkManager.exe`，哈希与构建产物一致。

**本次自动化结果（Windows 10.0.19045，Node 22.20.0，Rust 1.100.0）：**

| 项目 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | PASS |
| `cargo check --workspace --all-targets` | 0 | PASS |
| `cargo test --workspace --no-fail-fast` | 0 | 162 passed / 0 failed / 1 ignored |
| `npm run check` | 0 | svelte-check 0/0；Bridge 48/48；交叉契约 1/1；Design Token 49/49 |
| `npm run build` | 0 | 168 modules |
| `test-t1-04-path.py` | 0 | 58 checks / 0 failed / 1 SKIP |
| `test-t1-04-migration-path.py` | 0 | 31 checks / 0 failed |
| `test-t1-04-migration-cleanup.ps1` | 0 | 8 PASS / 0 FAIL / 1 SKIP |
| `verify-t1-04-ui.ps1` | 0 | 主检查 107/107；最小窗口 11/11；原子回滚 13/13；重启持久化 15/15；数据库探针 62/62；三次关闭退出码 0/0/0 |
| `verify-t1-04-migration-failure.ps1` | 0 | 启动失败对话框；程序退出码 1；回滚后 user_version=3、无 version 4、历史数据不变、integrity ok |

会话默认把 `LOCALAPPDATA` 指到 E 盘时，`subst_drive_to_c_volume_is_detected_by_handle_volume_identity` 失败 1 项，整库退出码 101。同一测试在真实 `C:\Users\13013\AppData\Local` 下通过；上表的 162 passed 是这次重跑结果。未改测试，也未把失败记成通过。

本次没有重跑 `verify-release-portable.ps1` 和 `verify-release-faults.ps1`。正式目录 `D:\WorkManager` 不存在，本次未创建。`com.workmanager.portable` 未出现在 C 盘 AppData。测试数据只在 `D:\WorkManager-test-data\t1-04-ui-20261130-1508` 与 `D:\WorkManager-test-data\t1-04-migration-20261130-1508`。

验收清单：[T1-04-USER-ACCEPTANCE.md](testing/reports/T1-04-USER-ACCEPTANCE.md)。未创建 T1-04 main PR，未合并 PR，未开始 T1-05。T1-03 已接受交付 `7e317585` 的历史记录不在本次改写范围内。
