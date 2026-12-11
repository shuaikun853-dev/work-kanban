//! `attachments` 表 SQL 访问（只允许由 Rust Core 调用）。
//!
//! 本模块只维护“路径记录”，不读取文件正文、不复制文件、不调用任何删除/移动 API。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::database::connection::map_sqlite_error;

use super::error::AttachmentError;

/// 数据库行（`exists` 由服务层按文件系统实时计算，不落库）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttachmentRow {
    pub id: String,
    pub work_item_id: String,
    pub original_path: String,
    pub display_name: String,
    pub added_at: String,
}

const ATTACHMENT_COLUMNS: &str = "id, work_item_id, original_path, display_name, added_at";

pub(crate) fn work_item_exists(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<bool, AttachmentError> {
    connection
        .query_row(
            "SELECT 1 FROM work_items WHERE id = ?1",
            params![work_item_id],
            |_| Ok(()),
        )
        .optional()
        .map(|row| row.is_some())
        .map_err(|error| map_error("检查工作事项", database_path, error))
}

pub(crate) fn list_for_work_item(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Vec<AttachmentRow>, AttachmentError> {
    let sql = format!(
        "SELECT {ATTACHMENT_COLUMNS} FROM attachments \
         WHERE work_item_id = ?1 ORDER BY added_at, id"
    );
    let mut statement = connection
        .prepare(&sql)
        .map_err(|error| map_error("准备附件查询", database_path, error))?;
    let rows = statement
        .query_map(params![work_item_id], map_row)
        .map_err(|error| map_error("查询附件列表", database_path, error))?;
    let mut attachments = Vec::new();
    for row in rows {
        attachments.push(row.map_err(|error| map_error("读取附件行", database_path, error))?);
    }
    Ok(attachments)
}

pub(crate) fn find(
    connection: &Connection,
    database_path: &Path,
    attachment_id: &str,
) -> Result<Option<AttachmentRow>, AttachmentError> {
    let sql = format!("SELECT {ATTACHMENT_COLUMNS} FROM attachments WHERE id = ?1");
    connection
        .query_row(&sql, params![attachment_id], map_row)
        .optional()
        .map_err(|error| map_error("查询附件记录", database_path, error))
}

/// 同一工作事项下是否已有相同路径（`exclude_id` 用于重新选择时排除自身）。
pub(crate) fn path_taken(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
    original_path: &str,
    exclude_id: &str,
) -> Result<bool, AttachmentError> {
    connection
        .query_row(
            "SELECT 1 FROM attachments \
             WHERE work_item_id = ?1 AND original_path = ?2 AND id <> ?3",
            params![work_item_id, original_path, exclude_id],
            |_| Ok(()),
        )
        .optional()
        .map(|row| row.is_some())
        .map_err(|error| map_error("检查重复附件路径", database_path, error))
}

pub(crate) fn insert(
    transaction: &Transaction<'_>,
    database_path: &Path,
    row: &AttachmentRow,
) -> Result<(), AttachmentError> {
    transaction
        .execute(
            "INSERT INTO attachments (id, work_item_id, original_path, display_name, added_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                row.id,
                row.work_item_id,
                row.original_path,
                row.display_name,
                row.added_at
            ],
        )
        .map_err(|error| map_error("写入附件关联", database_path, error))?;
    Ok(())
}

pub(crate) fn update_path(
    transaction: &Transaction<'_>,
    database_path: &Path,
    attachment_id: &str,
    original_path: &str,
    display_name: &str,
) -> Result<usize, AttachmentError> {
    transaction
        .execute(
            "UPDATE attachments SET original_path = ?2, display_name = ?3 WHERE id = ?1",
            params![attachment_id, original_path, display_name],
        )
        .map_err(|error| map_error("更新附件路径", database_path, error))
}

pub(crate) fn delete(
    transaction: &Transaction<'_>,
    database_path: &Path,
    attachment_id: &str,
) -> Result<usize, AttachmentError> {
    transaction
        .execute(
            "DELETE FROM attachments WHERE id = ?1",
            params![attachment_id],
        )
        .map_err(|error| map_error("解除附件关联", database_path, error))
}

fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AttachmentRow> {
    Ok(AttachmentRow {
        id: row.get(0)?,
        work_item_id: row.get(1)?,
        original_path: row.get(2)?,
        display_name: row.get(3)?,
        added_at: row.get(4)?,
    })
}

fn map_error(
    context: &'static str,
    database_path: &Path,
    error: rusqlite::Error,
) -> AttachmentError {
    AttachmentError::Database(map_sqlite_error(context, database_path, error))
}
