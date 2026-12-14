//! 编号 SQL migration：`PRAGMA user_version` + `schema_migrations` 审计表。
//!
//! 规则（T1-01 要求）：
//! - migration 从 1 开始按编号连续递增，按顺序执行；
//! - 每个 migration 在独立事务中执行，失败立即回滚，`user_version` 不得前进；
//! - 版本高于应用支持的数据库 fail-closed，绝不自动降级或覆盖；
//! - 不引入 ORM 或第三方 migration crate，保持简单可测试。

use std::path::Path;

use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, TransactionBehavior, params};

use super::connection::map_sqlite_error;
use crate::error::DatabaseError;

/// 当前应用支持的最新 schema 版本。
pub const LATEST_SCHEMA_VERSION: i64 = 15;

/// 一个编号 SQL migration。
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// 内置 migration 列表；SQL 在编译期嵌入可执行文件，运行时不需要外部文件。
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_initial_foundation",
        sql: include_str!("../../migrations/0001_initial_foundation.sql"),
    },
    Migration {
        version: 2,
        name: "0002_projects",
        sql: include_str!("../../migrations/0002_projects.sql"),
    },
    Migration {
        version: 3,
        name: "0003_work_items",
        sql: include_str!("../../migrations/0003_work_items.sql"),
    },
    Migration {
        version: 4,
        name: "0004_work_item_creation_groups",
        sql: include_str!("../../migrations/0004_work_item_creation_groups.sql"),
    },
    Migration {
        version: 5,
        name: "0005_work_item_work_link",
        sql: include_str!("../../migrations/0005_work_item_work_link.sql"),
    },
    Migration {
        version: 6,
        name: "0006_creation_group_source_project",
        sql: include_str!("../../migrations/0006_creation_group_source_project.sql"),
    },
    Migration {
        version: 7,
        name: "0007_work_item_status_history",
        sql: include_str!("../../migrations/0007_work_item_status_history.sql"),
    },
    Migration {
        version: 8,
        name: "0008_subtasks",
        sql: include_str!("../../migrations/0008_subtasks.sql"),
    },
    Migration {
        version: 9,
        name: "0009_daily_work_management",
        sql: include_str!("../../migrations/0009_daily_work_management.sql"),
    },
    Migration {
        version: 10,
        name: "0010_work_item_history_daily_events",
        sql: include_str!("../../migrations/0010_work_item_history_daily_events.sql"),
    },
    Migration {
        version: 11,
        name: "0011_daily_plan_restore_watermark",
        sql: include_str!("../../migrations/0011_daily_plan_restore_watermark.sql"),
    },
    Migration {
        version: 12,
        name: "0012_daily_review_and_calendar",
        sql: include_str!("../../migrations/0012_daily_review_and_calendar.sql"),
    },
    Migration {
        version: 13,
        name: "0013_daily_report_snapshots",
        sql: include_str!("../../migrations/0013_daily_report_snapshots.sql"),
    },
    Migration {
        version: 14,
        name: "0014_attachments",
        sql: include_str!("../../migrations/0014_attachments.sql"),
    },
    Migration {
        version: 15,
        name: "0015_focus_events_independent_retention",
        sql: include_str!("../../migrations/0015_focus_events_independent_retention.sql"),
    },
];

/// 一次 migration 执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationOutcome {
    pub previous_version: i64,
    pub current_version: i64,
    pub applied_versions: Vec<i64>,
}

impl MigrationOutcome {
    pub fn applied_anything(&self) -> bool {
        !self.applied_versions.is_empty()
    }
}

/// 读取 `PRAGMA user_version`。
pub fn read_schema_version(
    connection: &Connection,
    database_path: &Path,
) -> Result<i64, DatabaseError> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .map_err(|error| map_sqlite_error("读取 schema 版本", database_path, error))
}

/// 按顺序应用尚未执行的 migration。
///
/// 每个 migration 使用 `IMMEDIATE` 事务。取得写锁后重新读取 `user_version`：
/// 其他连接已经提交的版本不再执行 SQL。尚未执行的版本仍按顺序执行。
/// 成功时先写 SQL，再写 `schema_migrations`，最后更新 `user_version`，然后提交。
/// 任一步失败都回滚该 migration。
pub fn apply_migrations(
    connection: &mut Connection,
    database_path: &Path,
    migrations: &[Migration],
    latest_schema_version: i64,
) -> Result<MigrationOutcome, DatabaseError> {
    validate_migration_set(migrations, latest_schema_version)?;

    let previous_version = read_schema_version(connection, database_path)?;
    if previous_version > latest_schema_version {
        return Err(DatabaseError::SchemaVersionTooNew {
            found: previous_version,
            supported: latest_schema_version,
        });
    }

    #[cfg(test)]
    race_gate::after_observed_version(previous_version);

    let mut applied_versions = Vec::new();
    for migration in migrations
        .iter()
        .filter(|migration| migration.version > previous_version)
    {
        if apply_one_migration(connection, database_path, migration, latest_schema_version)? {
            applied_versions.push(migration.version);
        }
    }

    let current_version = read_schema_version(connection, database_path)?;
    if current_version > latest_schema_version {
        return Err(DatabaseError::SchemaVersionTooNew {
            found: current_version,
            supported: latest_schema_version,
        });
    }
    if current_version != latest_schema_version {
        return Err(DatabaseError::MigrationFailed {
            version: latest_schema_version,
            name: "final-schema-version-check".to_string(),
            detail: format!(
                "migration 执行结束后 schema 版本为 {current_version}，期望 {latest_schema_version}"
            ),
        });
    }

    Ok(MigrationOutcome {
        previous_version,
        current_version,
        applied_versions,
    })
}

fn apply_one_migration(
    connection: &mut Connection,
    database_path: &Path,
    migration: &Migration,
    latest_schema_version: i64,
) -> Result<bool, DatabaseError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| map_sqlite_error("开启 migration 事务", database_path, error))?;

    let apply_result = (|| -> Result<bool, DatabaseError> {
        let current_version = transaction
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .map_err(|error| map_sqlite_error("读取 schema 版本", database_path, error))?;
        if current_version > latest_schema_version {
            return Err(DatabaseError::SchemaVersionTooNew {
                found: current_version,
                supported: latest_schema_version,
            });
        }
        if current_version >= migration.version {
            return Ok(false);
        }
        if current_version != migration.version - 1 {
            return Err(migration_error(
                migration,
                format!(
                    "取得写锁后 schema 版本为 {current_version}，不能执行版本 {}",
                    migration.version
                ),
            ));
        }

        #[cfg(test)]
        race_gate::after_lock_held(current_version);

        transaction
            .execute_batch(migration.sql)
            .map_err(|error| migration_error(migration, format!("SQL 执行失败：{error}")))?;

        transaction
            .execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![migration.version, migration.name, now_utc_rfc3339()],
            )
            .map_err(|error| {
                migration_error(migration, format!("写入 schema_migrations 失败：{error}"))
            })?;

        transaction
            .pragma_update(None, "user_version", migration.version)
            .map_err(|error| {
                migration_error(migration, format!("更新 user_version 失败：{error}"))
            })?;

        Ok(true)
    })();

    match apply_result {
        Ok(true) => transaction
            .commit()
            .map_err(|error| {
                migration_error(migration, format!("提交 migration 事务失败：{error}"))
            })
            .map(|()| true),
        Ok(false) => transaction
            .rollback()
            .map_err(|error| {
                migration_error(
                    migration,
                    format!("结束已完成 migration 的写事务失败：{error}"),
                )
            })
            .map(|()| false),
        Err(error) => {
            // 显式回滚，确保后续检查能看到未前进的 user_version 与未产生的表。
            let _ = transaction.rollback();
            Err(error)
        }
    }
}

fn migration_error(migration: &Migration, detail: String) -> DatabaseError {
    DatabaseError::MigrationFailed {
        version: migration.version,
        name: migration.name.to_string(),
        detail,
    }
}

/// 校验 migration 定义：从 1 开始连续、无重复、与声明的最新版本一致。
fn validate_migration_set(
    migrations: &[Migration],
    latest_schema_version: i64,
) -> Result<(), DatabaseError> {
    if latest_schema_version < 1 {
        return Err(DatabaseError::InvalidMigrationSet {
            detail: format!("最新 schema 版本必须 >= 1，实际 {latest_schema_version}"),
        });
    }

    for (index, migration) in migrations.iter().enumerate() {
        let expected = index as i64 + 1;
        if migration.version != expected {
            return Err(DatabaseError::InvalidMigrationSet {
                detail: format!(
                    "migration 版本必须从 1 开始连续递增；第 {index} 项期望 {expected}，实际 {}",
                    migration.version
                ),
            });
        }
        if migration.sql.trim().is_empty() {
            return Err(DatabaseError::InvalidMigrationSet {
                detail: format!(
                    "migration {}（{}）SQL 为空",
                    migration.version, migration.name
                ),
            });
        }
    }

    let defined_latest = migrations.len() as i64;
    if defined_latest != latest_schema_version {
        return Err(DatabaseError::InvalidMigrationSet {
            detail: format!(
                "migration 定义共 {defined_latest} 个版本，但声明的最新 schema 版本为 {latest_schema_version}"
            ),
        });
    }

    Ok(())
}

fn now_utc_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// 测试用同步点：只在调用线程主动武装后触发，生产构建不包含。
#[cfg(test)]
mod race_gate {
    use std::cell::Cell;
    use std::sync::{Arc, Mutex};

    thread_local! {
        static ARMED: Cell<bool> = const { Cell::new(false) };
        static PAUSE_WHILE_LOCK_HELD: Cell<bool> = const { Cell::new(false) };
    }

    static OBSERVED: Mutex<Option<Arc<dyn Fn(i64) + Send + Sync>>> = Mutex::new(None);
    static LOCK_HELD: Mutex<Option<Arc<dyn Fn(i64) + Send + Sync>>> = Mutex::new(None);

    pub fn arm() {
        ARMED.set(true);
    }

    pub fn pause_while_lock_held(pause: bool) {
        PAUSE_WHILE_LOCK_HELD.set(pause);
    }

    pub fn install_observed(hook: impl Fn(i64) + Send + Sync + 'static) {
        *OBSERVED.lock().expect("migration race gate") = Some(Arc::new(hook));
    }

    pub fn install_lock_held(hook: impl Fn(i64) + Send + Sync + 'static) {
        *LOCK_HELD.lock().expect("migration race gate") = Some(Arc::new(hook));
    }

    pub fn clear() {
        *OBSERVED.lock().expect("migration race gate") = None;
        *LOCK_HELD.lock().expect("migration race gate") = None;
    }

    pub fn after_observed_version(version: i64) {
        fire(&OBSERVED, version);
    }

    pub fn after_lock_held(version: i64) {
        if !PAUSE_WHILE_LOCK_HELD.with(Cell::get) {
            return;
        }
        fire(&LOCK_HELD, version);
    }

    fn fire(slot: &Mutex<Option<Arc<dyn Fn(i64) + Send + Sync>>>, version: i64) {
        if !ARMED.with(Cell::get) {
            return;
        }
        let hook = slot.lock().expect("migration race gate").clone();
        if let Some(hook) = hook {
            hook(version);
        }
    }
}

#[cfg(test)]
mod m0_06_migration_race_tests {
    use std::cell::Cell;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use rusqlite::Connection;

    use super::super::connection::{run_foreign_key_check, run_integrity_check};
    use super::race_gate;
    use crate::database::{Migration, apply_migrations, read_schema_version};

    struct IsolatedDir {
        path: PathBuf,
    }

    impl IsolatedDir {
        fn new(label: &str) -> Self {
            let base = PathBuf::from(r"D:\WorkManager-test-data");
            fs::create_dir_all(&base).expect("create test base");
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let path = base.join(format!("{label}-{}-{unique}", std::process::id()));
            fs::create_dir_all(&path).expect("create isolated dir");
            Self { path }
        }
    }

    impl Drop for IsolatedDir {
        fn drop(&mut self) {
            let text = self.path.to_string_lossy().to_lowercase();
            if text.starts_with(r"d:\workmanager-test-data\") {
                let _ = fs::remove_dir_all(&self.path);
            }
        }
    }

    struct HookGuard;

    impl Drop for HookGuard {
        fn drop(&mut self) {
            race_gate::clear();
        }
    }

    thread_local! {
        static IS_LEADER: Cell<bool> = const { Cell::new(false) };
    }

    fn migration(version: i64, name: &'static str, sql: &'static str) -> Migration {
        Migration { version, name, sql }
    }

    fn count(connection: &Connection, sql: &str) -> i64 {
        connection
            .query_row(sql, [], |row| row.get(0))
            .expect("count")
    }

    /// 同一操作系统进程里的两个连接。不能把它写成跨进程测试。
    #[test]
    fn peer_commit_is_not_replayed_and_pending_migration_still_runs() {
        let dir = IsolatedDir::new("migration-race");
        let database_path = dir.path.join("race.db");
        let first = migration(
            1,
            "0001_base",
            "CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                applied_at TEXT NOT NULL
            );
            CREATE TABLE base_marker (id INTEGER PRIMARY KEY);",
        );
        let second = migration(
            2,
            "0002_step",
            "CREATE TABLE step_two (id INTEGER PRIMARY KEY);
            INSERT INTO step_two (id) VALUES (1);",
        );
        let third = migration(
            3,
            "0003_step",
            "CREATE TABLE step_three (id INTEGER PRIMARY KEY);
            INSERT INTO step_three (id) VALUES (1);",
        );

        let mut setup = Connection::open(&database_path).expect("create database");
        setup
            .busy_timeout(Duration::from_secs(5))
            .expect("busy timeout");
        let mode: String = setup
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .expect("journal mode");
        assert!(mode.eq_ignore_ascii_case("wal"));
        apply_migrations(&mut setup, &database_path, &[first], 1).expect("apply version 1");
        assert_eq!(read_schema_version(&setup, &database_path).expect("v1"), 1);
        drop(setup);

        let gate = Arc::new((
            Mutex::new(Gate {
                arrived: 0,
                versions: Vec::new(),
                leader_holding_lock: false,
                locked_version: None,
                follower_blocked: false,
            }),
            Condvar::new(),
        ));
        let _hook = HookGuard;
        race_gate::install_observed({
            let gate = Arc::clone(&gate);
            move |version| {
                let (lock, cv) = &*gate;
                let mut state = lock.lock().expect("gate");
                state.arrived += 1;
                state.versions.push(version);
                while state.arrived < 2 {
                    let (next, timeout) = cv
                        .wait_timeout(state, Duration::from_secs(15))
                        .expect("wait for both reads");
                    state = next;
                    if timeout.timed_out() && state.arrived < 2 {
                        panic!("两个连接没有都读到旧 schema 版本");
                    }
                }
                cv.notify_all();
                if IS_LEADER.with(Cell::get) {
                    return;
                }
                while !state.leader_holding_lock {
                    let (next, timeout) = cv
                        .wait_timeout(state, Duration::from_secs(15))
                        .expect("wait for lock");
                    state = next;
                    if timeout.timed_out() && !state.leader_holding_lock {
                        panic!("先执行的连接没有在写事务内停住");
                    }
                }
            }
        });
        race_gate::install_lock_held({
            let gate = Arc::clone(&gate);
            move |version| {
                let (lock, cv) = &*gate;
                let mut state = lock.lock().expect("gate");
                state.leader_holding_lock = true;
                state.locked_version = Some(version);
                cv.notify_all();
                while !state.follower_blocked {
                    let (next, timeout) = cv
                        .wait_timeout(state, Duration::from_secs(15))
                        .expect("wait for follower lock");
                    state = next;
                    if timeout.timed_out() && !state.follower_blocked {
                        panic!("后执行的连接没有堵在写锁上");
                    }
                }
            }
        });

        let leader_path = database_path.clone();
        let follower_path = database_path.clone();
        let leader_gate = Arc::clone(&gate);
        let follower_gate = Arc::clone(&gate);

        let leader = thread::spawn(move || {
            migrate_after_peer(&leader_path, &[first, second], 2, &leader_gate, true)
        });
        let follower = thread::spawn(move || {
            migrate_after_peer(
                &follower_path,
                &[first, second, third],
                3,
                &follower_gate,
                false,
            )
        });

        let leader_outcome = leader
            .join()
            .expect("leader thread")
            .expect("leader migration");
        let follower_outcome = follower
            .join()
            .expect("follower thread")
            .expect("follower migration");

        let (lock, _) = &*gate;
        let state = lock.lock().expect("gate state");
        assert_eq!(
            state.versions,
            vec![1, 1],
            "两个连接最初必须读到同一个旧版本"
        );
        assert_eq!(state.locked_version, Some(1));
        assert!(state.follower_blocked, "后一个连接必须先堵在写锁上");
        drop(state);

        let mut applied = vec![
            leader_outcome.applied_versions.clone(),
            follower_outcome.applied_versions.clone(),
        ];
        applied.sort();
        assert_eq!(applied, vec![vec![2], vec![3]]);
        assert_eq!(leader_outcome.previous_version, 1);
        assert_eq!(follower_outcome.previous_version, 1);

        let check = Connection::open(&database_path).expect("reopen");
        assert_eq!(
            read_schema_version(&check, &database_path).expect("final"),
            3
        );
        assert_eq!(count(&check, "SELECT COUNT(*) FROM schema_migrations"), 3);
        assert_eq!(
            count(
                &check,
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 2"
            ),
            1,
            "已提交的 migration 不得重复记录"
        );
        assert_eq!(count(&check, "SELECT COUNT(*) FROM step_two"), 1);
        assert_eq!(count(&check, "SELECT COUNT(*) FROM step_three"), 1);
        assert_eq!(
            run_integrity_check(&check, &database_path).expect("integrity"),
            "ok"
        );
        run_foreign_key_check(&check, &database_path).expect("foreign keys");
    }

    struct Gate {
        arrived: usize,
        versions: Vec<i64>,
        leader_holding_lock: bool,
        locked_version: Option<i64>,
        follower_blocked: bool,
    }

    fn migrate_after_peer(
        database_path: &Path,
        migrations: &[Migration],
        latest: i64,
        gate: &Arc<(Mutex<Gate>, Condvar)>,
        leader: bool,
    ) -> Result<crate::database::MigrationOutcome, crate::error::DatabaseError> {
        IS_LEADER.set(leader);
        race_gate::arm();
        race_gate::pause_while_lock_held(leader);
        let mut connection = Connection::open(database_path).expect("open racer");
        if !leader {
            let gate = Arc::clone(gate);
            connection
                .busy_handler(Some(move |_attempts| {
                    let (lock, cv) = &*gate;
                    let mut state = lock.lock().expect("follower blocked");
                    state.follower_blocked = true;
                    cv.notify_all();
                    true
                }))
                .expect("busy handler");
        }
        apply_migrations(&mut connection, database_path, migrations, latest)
    }

    const RACE_ROLE_ENV: &str = "WM_M0_06_RACE_ROLE";
    const RACE_DB_ENV: &str = "WM_M0_06_RACE_DB";
    const RACE_MARKER_ENV: &str = "WM_M0_06_RACE_MARKERS";

    /// 独立进程入口。没有角色环境变量时立即返回，避免普通 `cargo test` 把它当成失败。
    #[test]
    fn m0_06_race_child() {
        let Ok(role) = std::env::var(RACE_ROLE_ENV) else {
            return;
        };
        let database_path = PathBuf::from(std::env::var(RACE_DB_ENV).expect("race db"));
        let markers = PathBuf::from(std::env::var(RACE_MARKER_ENV).expect("race markers"));
        let result = match role.as_str() {
            "leader" => run_process_leader(&database_path, &markers),
            "follower" => run_process_follower(&database_path, &markers),
            other => panic!("unknown race role: {other}"),
        };
        if let Err(error) = result {
            eprintln!("m0-06-race {role} failed: {error}");
            std::process::exit(2);
        }
        std::process::exit(0);
    }

    #[test]
    fn two_processes_do_not_replay_a_committed_migration() {
        let dir = IsolatedDir::new("migration-race-process");
        let database_path = dir.path.join("race.db");
        let markers = dir.path.join("markers");
        fs::create_dir_all(&markers).expect("markers");
        prepare_version_one(&database_path);

        let mut leader = spawn_race_child("leader", &database_path, &markers);
        let mut follower = spawn_race_child("follower", &database_path, &markers);
        let leader_exit = leader.wait_with_timeout(Duration::from_secs(30));
        let follower_exit = follower.wait_with_timeout(Duration::from_secs(30));
        assert!(
            leader_exit.status.success(),
            "leader 进程失败：{}\n{}",
            leader_exit.status,
            leader_exit.stderr
        );
        assert!(
            follower_exit.status.success(),
            "follower 进程失败：{}\n{}",
            follower_exit.status,
            follower_exit.stderr
        );

        assert_eq!(marker_text(&markers.join("leader-observed")), "1");
        assert_eq!(marker_text(&markers.join("follower-observed")), "1");
        assert_eq!(marker_text(&markers.join("leader-holding")), "1");
        assert!(
            markers.join("follower-blocked").is_file(),
            "进程 B 必须在 SQLite 写锁竞争时留下标记"
        );

        let check = Connection::open(&database_path).expect("reopen");
        assert_eq!(
            read_schema_version(&check, &database_path).expect("final"),
            3
        );
        assert_eq!(count(&check, "SELECT COUNT(*) FROM schema_migrations"), 3);
        assert_eq!(
            count(
                &check,
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 2"
            ),
            1
        );
        assert_eq!(
            count(
                &check,
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 3"
            ),
            1
        );
        assert_eq!(count(&check, "SELECT COUNT(*) FROM step_two"), 1);
        assert_eq!(count(&check, "SELECT COUNT(*) FROM step_three"), 1);
        assert_eq!(
            run_integrity_check(&check, &database_path).expect("integrity"),
            "ok"
        );
        run_foreign_key_check(&check, &database_path).expect("foreign keys");
    }

    fn prepare_version_one(database_path: &Path) {
        let mut setup = Connection::open(database_path).expect("create database");
        setup
            .busy_timeout(Duration::from_secs(5))
            .expect("busy timeout");
        let mode: String = setup
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .expect("journal mode");
        assert!(mode.eq_ignore_ascii_case("wal"));
        apply_migrations(&mut setup, database_path, &[base_migration()], 1).expect("version 1");
    }

    fn base_migration() -> Migration {
        migration(
            1,
            "0001_base",
            "CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                applied_at TEXT NOT NULL
            );
            CREATE TABLE base_marker (id INTEGER PRIMARY KEY);",
        )
    }

    fn step_two() -> Migration {
        migration(
            2,
            "0002_step",
            "CREATE TABLE step_two (id INTEGER PRIMARY KEY);
            INSERT INTO step_two (id) VALUES (1);",
        )
    }

    fn step_three() -> Migration {
        migration(
            3,
            "0003_step",
            "CREATE TABLE step_three (id INTEGER PRIMARY KEY);
            INSERT INTO step_three (id) VALUES (1);",
        )
    }

    fn run_process_leader(
        database_path: &Path,
        markers: &Path,
    ) -> Result<crate::database::MigrationOutcome, crate::error::DatabaseError> {
        race_gate::arm();
        race_gate::pause_while_lock_held(true);
        race_gate::install_observed({
            let markers = markers.to_path_buf();
            move |version| {
                fs::write(markers.join("leader-observed"), version.to_string())
                    .expect("leader observed");
                assert!(
                    wait_for_marker(&markers.join("follower-observed"), Duration::from_secs(20)),
                    "leader 没有等到 follower 读到旧版本"
                );
            }
        });
        race_gate::install_lock_held({
            let markers = markers.to_path_buf();
            move |version| {
                fs::write(markers.join("leader-holding"), version.to_string())
                    .expect("leader holding");
                assert!(
                    wait_for_marker(&markers.join("follower-blocked"), Duration::from_secs(20)),
                    "leader 没有等到 follower 的写锁竞争"
                );
            }
        });
        let mut connection = Connection::open(database_path).expect("leader open");
        connection
            .busy_timeout(Duration::from_secs(5))
            .expect("busy timeout");
        apply_migrations(
            &mut connection,
            database_path,
            &[base_migration(), step_two()],
            2,
        )
    }

    fn run_process_follower(
        database_path: &Path,
        markers: &Path,
    ) -> Result<crate::database::MigrationOutcome, crate::error::DatabaseError> {
        race_gate::arm();
        race_gate::pause_while_lock_held(false);
        race_gate::install_observed({
            let markers = markers.to_path_buf();
            move |version| {
                fs::write(markers.join("follower-observed"), version.to_string())
                    .expect("follower observed");
                assert!(
                    wait_for_marker(&markers.join("leader-holding"), Duration::from_secs(20)),
                    "follower 在 leader 取得写锁前就继续了"
                );
            }
        });
        let mut connection = Connection::open(database_path).expect("follower open");
        let markers = markers.to_path_buf();
        connection
            .busy_handler(Some(move |_attempts| {
                let _ = fs::write(
                    markers.join("follower-blocked"),
                    format!("{}", std::process::id()),
                );
                true
            }))
            .expect("busy handler");
        apply_migrations(
            &mut connection,
            database_path,
            &[base_migration(), step_two(), step_three()],
            3,
        )
    }

    fn wait_for_marker(path: &Path, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            if path.is_file() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        path.is_file()
    }

    fn marker_text(path: &Path) -> String {
        fs::read_to_string(path)
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    struct RaceChild {
        child: Option<std::process::Child>,
        stderr_path: PathBuf,
    }

    impl RaceChild {
        fn wait_with_timeout(&mut self, timeout: Duration) -> RaceExit {
            let deadline = std::time::Instant::now() + timeout;
            let status = loop {
                let child = self.child.as_mut().expect("child");
                match child.try_wait().expect("try_wait") {
                    Some(status) => break status,
                    None if std::time::Instant::now() >= deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        panic!("race child timed out");
                    }
                    None => std::thread::sleep(Duration::from_millis(20)),
                }
            };
            RaceExit {
                status,
                stderr: fs::read_to_string(&self.stderr_path).unwrap_or_default(),
            }
        }
    }

    impl Drop for RaceChild {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    struct RaceExit {
        status: std::process::ExitStatus,
        stderr: String,
    }

    fn spawn_race_child(role: &str, database_path: &Path, markers: &Path) -> RaceChild {
        let stderr_path = markers.join(format!("{role}.stderr.log"));
        let stdout_path = markers.join(format!("{role}.stdout.log"));
        let mut command = std::process::Command::new(std::env::current_exe().expect("test exe"));
        command.args([
            "--exact",
            "database::migrations::m0_06_migration_race_tests::m0_06_race_child",
            "--nocapture",
        ]);
        command.env(RACE_ROLE_ENV, role);
        command.env(RACE_DB_ENV, database_path);
        command.env(RACE_MARKER_ENV, markers);
        command.stdout(std::process::Stdio::from(
            std::fs::File::create(&stdout_path).expect("stdout"),
        ));
        command.stderr(std::process::Stdio::from(
            std::fs::File::create(&stderr_path).expect("stderr"),
        ));
        let child = command.spawn().expect("spawn race child");
        RaceChild {
            child: Some(child),
            stderr_path,
        }
    }
}
