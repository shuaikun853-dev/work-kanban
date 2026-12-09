//! 安装标识回归：同一便携数据目录稳定复用，新建安装互不相同，损坏值 fail-closed。

mod support;

use rusqlite::params;
use support::TestDir;
use workmanager_core::{Database, SettingsService};

fn open(label: &str) -> (TestDir, Database) {
    let dir = TestDir::new(label);
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化测试数据库");
    (dir, database)
}

#[test]
fn installation_id_is_stable_per_data_directory_and_unique_per_install() {
    let (_first_dir, mut first) = open("installation-id-first");
    let first_id = SettingsService::ensure_installation_id(&mut first).expect("生成安装标识");
    assert!(uuid_like(&first_id), "{first_id}");
    let repeated = SettingsService::ensure_installation_id(&mut first).expect("读取安装标识");
    assert_eq!(first_id, repeated);

    drop(first);
    let (_second_dir, mut second) = open("installation-id-second");
    let second_id = SettingsService::ensure_installation_id(&mut second).expect("第二个安装标识");
    assert_ne!(first_id, second_id);
    assert!(uuid_like(&second_id), "{second_id}");
}

#[test]
fn corrupted_installation_id_is_not_silently_replaced() {
    let (_dir, mut database) = open("installation-id-corrupt");
    database
        .connection()
        .execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES ('installation_id', ?1, ?2)",
            params!["\"not-a-uuid\"", "2026-12-01T00:00:00.000Z"],
        )
        .expect("写入损坏值");
    let error = SettingsService::ensure_installation_id(&mut database).expect_err("拒绝损坏值");
    assert_eq!(error.code(), "settings-value-invalid");
    let raw: String = database
        .connection()
        .query_row(
            "SELECT value_json FROM settings WHERE key = 'installation_id'",
            [],
            |row| row.get(0),
        )
        .expect("读取损坏值");
    assert_eq!(raw, "\"not-a-uuid\"");
}

fn uuid_like(value: &str) -> bool {
    value.len() == 36
        && value
            .chars()
            .enumerate()
            .all(|(index, character)| match index {
                8 | 13 | 18 | 23 => character == '-',
                _ => character.is_ascii_hexdigit(),
            })
}
