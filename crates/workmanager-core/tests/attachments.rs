//! M5-01 附件路径关联测试。
//!
//! 覆盖：只保存原始路径与展示名、打开路径、路径失效、重新选择、解除关联，以及所有操作后
//! 磁盘原始文件仍存在且内容不变。清理与解除关联都不得触碰磁盘文件。

mod support;

use std::fs;

use support::{TestDir, count, file_sha256, insert_work_item, sha256_hex};
use workmanager_core::{AttachmentService, Database};

const ITEM_ID: &str = "8a000000-0000-4000-8000-000000000001";
const ITEM_TWO_ID: &str = "8a000000-0000-4000-8000-000000000002";

fn prepare(dir: &TestDir) -> (Database, std::path::PathBuf) {
    let paths = dir.release_paths();
    let database = Database::initialize(&paths).expect("初始化测试数据库");
    let attachment = dir.join("虚构附件-核销清单.txt");
    fs::write(&attachment, b"fictional attachment content for M5-01").expect("写入虚构附件");
    let connection = database.connection();
    insert_work_item(
        connection,
        ITEM_ID,
        None,
        "虚构附件关联工作",
        "in_progress",
        "2026-01-01T00:00:00.000Z",
        "2026-01-01T00:00:00.000Z",
    );
    insert_work_item(
        connection,
        ITEM_TWO_ID,
        None,
        "虚构第二项工作",
        "pending",
        "2026-01-01T00:00:00.000Z",
        "2026-01-01T00:00:00.000Z",
    );
    (database, attachment)
}

#[test]
fn add_list_open_and_remove_never_modify_the_original_file() {
    let dir = TestDir::new("m5-attachments-basic");
    let (mut database, attachment) = prepare(&dir);
    let before = file_sha256(&attachment).expect("附件哈希");

    let added = AttachmentService::add(&mut database, ITEM_ID, &attachment.display().to_string())
        .expect("关联附件");
    assert_eq!(added.work_item_id, ITEM_ID);
    assert_eq!(added.original_path, attachment.display().to_string());
    assert_eq!(added.display_name, "虚构附件-核销清单.txt");
    assert!(added.exists, "刚选择的文件必须存在");

    let listed = AttachmentService::list(&database, ITEM_ID).expect("读取附件列表");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, added.id);
    assert!(listed[0].exists);

    let path = AttachmentService::path_for_open(&database, &added.id).expect("取得打开路径");
    assert_eq!(path, attachment.display().to_string());
    assert_eq!(file_sha256(&attachment).as_deref(), Some(before.as_str()));
    assert!(attachment.is_file(), "打开检查不得删除或改名原文件");

    AttachmentService::remove(&mut database, &added.id).expect("解除关联");
    assert!(
        AttachmentService::list(&database, ITEM_ID)
            .expect("解除后列表")
            .is_empty()
    );
    assert!(attachment.is_file(), "解除关联绝不删除磁盘原始文件");
    assert_eq!(file_sha256(&attachment).as_deref(), Some(before.as_str()));
}

#[test]
fn invalid_paths_and_duplicates_are_rejected_with_stable_codes() {
    let dir = TestDir::new("m5-attachments-invalid");
    let (mut database, attachment) = prepare(&dir);
    let item_exists_before = count(
        database.connection(),
        "SELECT count(*) FROM attachments",
        &[],
    );

    let relative = AttachmentService::add(&mut database, ITEM_ID, "虚构相对路径.txt")
        .expect_err("相对路径必须拒绝");
    assert_eq!(relative.code(), "attachment-path-invalid");
    let missing = AttachmentService::add(
        &mut database,
        ITEM_ID,
        &dir.join("不存在的虚构附件.txt").display().to_string(),
    )
    .expect_err("不存在的路径必须拒绝");
    assert_eq!(missing.code(), "attachment-file-missing");
    let directory =
        AttachmentService::add(&mut database, ITEM_ID, &dir.path().display().to_string())
            .expect_err("目录必须拒绝");
    assert_eq!(directory.code(), "attachment-not-a-file");
    let unknown = AttachmentService::add(
        &mut database,
        "8a000000-0000-4000-8000-00000000ffff",
        &attachment.display().to_string(),
    )
    .expect_err("不存在的工作事项必须拒绝");
    assert_eq!(unknown.code(), "attachment-work-item-not-found");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM attachments",
            &[]
        ),
        item_exists_before,
        "失败路径不得写入附件记录"
    );

    AttachmentService::add(&mut database, ITEM_ID, &attachment.display().to_string())
        .expect("首次关联");
    let duplicate =
        AttachmentService::add(&mut database, ITEM_ID, &attachment.display().to_string())
            .expect_err("同一事项重复路径必须拒绝");
    assert_eq!(duplicate.code(), "attachment-duplicate");

    // 同一文件可以关联到另一个工作事项（多项目副本各自独立）。
    AttachmentService::add(
        &mut database,
        ITEM_TWO_ID,
        &attachment.display().to_string(),
    )
    .expect("同一文件可关联其他事项");
}

#[test]
fn missing_file_is_reported_and_relink_updates_the_same_record() {
    let dir = TestDir::new("m5-attachments-relink");
    let (mut database, attachment) = prepare(&dir);
    let added = AttachmentService::add(&mut database, ITEM_ID, &attachment.display().to_string())
        .expect("关联附件");

    let replacement = dir.join("虚构附件-重新选择.txt");
    fs::write(&replacement, b"replacement fictional attachment").expect("写入重选附件");
    let replacement_before = file_sha256(&replacement).expect("重选附件哈希");

    // 先删除旧文件，模拟路径失效：列表显示 exists=false，打开返回稳定错误码。
    fs::remove_file(&attachment).expect("移除旧文件模拟失效");
    let listed = AttachmentService::list(&database, ITEM_ID).expect("失效后列表");
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].exists, "路径失效必须显式报告");
    let open_error =
        AttachmentService::path_for_open(&database, &added.id).expect_err("失效路径打开必须失败");
    assert_eq!(open_error.code(), "attachment-file-missing");

    let relinked =
        AttachmentService::relink(&mut database, &added.id, &replacement.display().to_string())
            .expect("重新选择路径");
    assert_eq!(relinked.id, added.id, "重新选择必须更新同一关联记录");
    assert_eq!(relinked.original_path, replacement.display().to_string());
    assert_eq!(relinked.display_name, "虚构附件-重新选择.txt");
    assert!(relinked.exists);
    assert!(replacement.is_file());
    assert_eq!(
        file_sha256(&replacement).as_deref(),
        Some(replacement_before.as_str())
    );
    assert!(
        !attachment.exists(),
        "重新选择不得复活或重建旧路径指向的文件"
    );
    assert_eq!(
        AttachmentService::list(&database, ITEM_ID)
            .expect("重选后列表")
            .len(),
        1
    );
}

#[test]
fn deleting_the_work_item_cascades_only_database_rows() {
    let dir = TestDir::new("m5-attachments-cascade");
    let (mut database, attachment) = prepare(&dir);
    let before = file_sha256(&attachment).expect("附件哈希");
    AttachmentService::add(&mut database, ITEM_ID, &attachment.display().to_string())
        .expect("关联附件");

    database
        .connection()
        .execute("DELETE FROM work_items WHERE id = ?1", [ITEM_ID])
        .expect("删除工作事项");
    assert_eq!(
        count(
            database.connection(),
            "SELECT count(*) FROM attachments",
            &[]
        ),
        0,
        "工作档案删除时只删除数据库内附件关联"
    );
    assert!(attachment.is_file(), "级联删除不得触碰磁盘文件");
    assert_eq!(file_sha256(&attachment).as_deref(), Some(before.as_str()));

    let missing = AttachmentService::list(&database, ITEM_ID).expect_err("事项已删除");
    assert_eq!(missing.code(), "attachment-work-item-not-found");
}

/// 附件内容不参与任何摘要计算：证明程序没有把正文写回或改写文件。
#[test]
fn stored_metadata_contains_no_file_content() {
    let dir = TestDir::new("m5-attachments-metadata");
    let (mut database, attachment) = prepare(&dir);
    let content = "虚构正文不得进入数据库";
    fs::write(&attachment, content.as_bytes()).expect("写入正文");
    let expected = sha256_hex(content.as_bytes());
    AttachmentService::add(&mut database, ITEM_ID, &attachment.display().to_string())
        .expect("关联附件");
    let stored: String = database
        .connection()
        .query_row(
            "SELECT original_path || display_name FROM attachments",
            [],
            |row| row.get(0),
        )
        .expect("读取存储字段");
    assert!(!stored.contains(content), "数据库不得保存附件正文");
    assert_eq!(file_sha256(&attachment).expect("哈希"), expected);
}
