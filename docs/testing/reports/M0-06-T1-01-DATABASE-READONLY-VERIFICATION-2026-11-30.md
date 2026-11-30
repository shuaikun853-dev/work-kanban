# M0-06：T1-01 数据库初始化与异常保护只读核验

**核验日期：** 2026-11-30  
**核验基线：** 9171fe35a7e080097991f547efe37ff5a504257c（main）  
**执行方式：** 只读源码、测试与历史审计证据核验；未修改产品代码、数据库或运行数据。  
**结果：** 核验完成，发现两个需要单独评估的补充任务候选。

## 1. Migration 边界

| 位置 | Schema 版本 | Migration |
|---|---:|---|
| main 9171fe35 | 2 | 0001_initial_foundation.sql、0002_projects.sql |
| T1-03 HEAD 7e317585 | 3 | 在 main 的基础上增加 0003_work_items.sql |
| T1-04 产品代码基线 4bd69f1 | 4 | 在 T1-03 的基础上增加 0004_work_item_creation_groups.sql |

main 的 LATEST_SCHEMA_VERSION 为 2。Migration 0003、0004 均未进入 main，不得把 Schema V3/V4 描述为 main 已有能力。

## 2. 已核验的现有实现

- 首次初始化先在临时数据库中创建 schema、执行完整性检查，再安装正式数据库。
- Migration 使用 PRAGMA user_version 和 schema_migrations 记录；每个 Migration 使用 IMMEDIATE 事务。
- Migration 失败会回滚，不推进 user_version。
- 打开已有数据库前检查文件状态、schema 版本和完整性；高版本或损坏数据库 fail-closed。
- 已有 0 字节数据库不会被当作首次安装并覆盖。
- 非空孤儿 WAL/Journal 有保护逻辑。
- 运行时启用 WAL、foreign_keys、synchronous、busy_timeout 等配置。
- 数据库健康检查覆盖 integrity_check 和 foreign_key_check。
- 首次初始化有跨进程锁和并发初始化测试。

## 3. 历史审计和测试证据

- T1-01 第四轮独立审计报告结论为通过，T1-01 用户验收完成。
- T1-02 第二轮独立审计通过，PR #7 已合并；Migration 0002 进入 main。
- 数据库相关测试文件包括：
  - database_lifecycle.rs
  - migration_rollback.rs
  - database_fail_closed.rs
  - database_precheck_order.rs
  - zero_byte_database.rs
  - foreign_keys.rs
  - init_concurrency.rs
- 历史日志有上述测试通过记录。本次未在 Windows 实机重新运行这些测试，不能将历史日志描述为本次新运行结果。

## 4. 补充任务候选 A：Sidecar 路径检查需要真正 fail-closed

源码位置：

- crates/workmanager-core/src/database/mod.rs：orphaned_sidecar_error()（约第 268～283 行）。
- 同文件：ensure_no_sqlite_sidecars()（约第 503～528 行）。
- crates/workmanager-core/src/database/connection.rs：现有 SQLite 打开标志没有显式 no-follow 保护。

当前两处 Sidecar 检查使用 fs::metadata。该 API 会跟随符号链接；代码还会把所有 metadata 错误都当成“未发现文件”，而不仅是 NotFound。

可能的风险路径：

1. 主数据库文件缺失，但 work.db-wal 存在空的或悬空的重解析点/符号链接。
2. fs::metadata 对空目标返回长度 0，或对悬空链接返回 NotFound。
3. orphaned_sidecar_error() 将其当成没有 Sidecar，继续首次初始化。
4. 后续 SQLite 打开/写入时可能跟随该 Sidecar 路径，触及数据库目录之外的目标。

这是静态代码路径风险；本次没有在 Windows 上构造 Sidecar Junction/Symbolic Link 或 ACL 拒绝场景，因此实际影响仍需定向复现确认。

建议补充任务：

- Sidecar 检查必须不跟随重解析点，拒绝非普通文件和任何 reparse point。
- 仅 NotFound 可表示 Sidecar 不存在；PermissionDenied、I/O 错误等全部 fail-closed。
- 对 WAL、Journal、SHM 使用一致的安全检查。
- 增加空目标链接、悬空链接、Junction 指向外部 Canary、权限拒绝等测试，确认外部 Canary 不被创建、覆盖或修改。

建议优先级：P1 候选；在完成 Windows 定向复现前，不将其表述为已实际利用的漏洞。

## 5. 补充任务候选 B：已有数据库 Migration 的跨进程竞争

源码位置：

- crates/workmanager-core/src/database/mod.rs：已有数据库初始化分支约第 97～108 行。
- crates/workmanager-core/src/database/migrations.rs：apply_migrations() 约第 78～154 行。
- crates/workmanager-core/src/database/init_lock.rs：try_acquire() 为非阻塞锁获取。

当前流程存在竞争窗口：

1. 两个进程同时打开旧 schema 数据库。
2. 第一个进程获得初始化锁；第二个进程拿不到锁，但仍继续打开数据库。
3. 两个进程都可能在 Migration 事务开始前读到相同的 previous_version。
4. 第一个进程完成迁移后，第二个进程仍按旧版本快照执行同一 Migration，可能因表/索引已存在而启动失败。

IMMEDIATE 事务可防止两个写事务同时修改数据库，但当前流程没有在取得写锁后重新核对版本，因此不能保证第二个进程识别“迁移已经完成”。

这更可能导致第二个实例启动失败；事务回滚仍可保护数据库不留下半迁移状态。

建议补充任务：

- 对需要升级 schema 的启动流程进行跨进程迁移串行化，或在 IMMEDIATE 事务内重新读取并核对当前 schema version。
- 增加两个真实进程同时从旧 schema 启动升级的确定性测试，验证最终只应用一次 Migration，两个实例均能正确启动或按明确策略等待/退出。

建议优先级：P2（启动可靠性）。

## 6. 本轮边界与结论

- 本轮只读核验，没有修改代码、数据库或运行数据。
- 不推翻 T1-01 历史第四轮独立审计和用户验收结论。
- 两个补充任务候选需要单独评估和授权；不得在 M0-06 中直接修改产品代码。
- Sidecar 路径检查候选建议在将 Migration 0003/0004 整合进 main 前优先处理；Migration 并发问题建议在后续 Migration 扩展前处理。
