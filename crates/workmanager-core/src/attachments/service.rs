//! 附件路径关联应用服务（M5-01）。
//!
//! 只做路径记录的校验与持久化：
//! - 校验原始路径是绝对路径、指向一个已存在的普通文件（只读元数据，不读取正文）；
//! - 保存原始路径和展示名（展示名由后端从路径推导，前端不能伪造）；
//! - 解除关联只删除数据库记录；
//! - 任何路径都不执行删除、移动、覆盖或重命名。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use uuid::Uuid;

use crate::business_time;
use crate::database::Database;

use super::error::AttachmentError;
use super::model::Attachment;
use super::repository::{self, AttachmentRow};

/// 附件路径关联服务（无状态）。
pub struct AttachmentService;

impl AttachmentService {
    /// 读取某工作事项的附件路径关联；`exists` 按当前磁盘状态实时计算。
    pub fn list(
        database: &Database,
        work_item_id: &str,
    ) -> Result<Vec<Attachment>, AttachmentError> {
        let database_path = database.database_path();
        let connection = database.connection();
        if !repository::work_item_exists(connection, database_path, work_item_id)? {
            return Err(AttachmentError::WorkItemNotFound);
        }
        let rows = repository::list_for_work_item(connection, database_path, work_item_id)?;
        Ok(rows.into_iter().map(to_attachment).collect())
    }

    /// 关联一个已存在的原始文件路径；只写入路径记录。
    pub fn add(
        database: &mut Database,
        work_item_id: &str,
        raw_path: &str,
    ) -> Result<Attachment, AttachmentError> {
        let (original_path, display_name) = validate_file_path(raw_path)?;
        let database_path = database.database_path().to_path_buf();
        let work_item_id = work_item_id.to_string();
        let added_at = business_time::now_utc_string();
        let id = Uuid::new_v4().to_string();

        database.write_transaction(move |transaction| {
            if !repository::work_item_exists(transaction, &database_path, &work_item_id)? {
                return Err(AttachmentError::WorkItemNotFound);
            }
            if repository::path_taken(
                transaction,
                &database_path,
                &work_item_id,
                &original_path,
                "",
            )? {
                return Err(AttachmentError::Duplicate);
            }
            let row = AttachmentRow {
                id: id.clone(),
                work_item_id: work_item_id.clone(),
                original_path: original_path.clone(),
                display_name: display_name.clone(),
                added_at: added_at.clone(),
            };
            repository::insert(transaction, &database_path, &row)?;
            let stored = repository::find(transaction, &database_path, &row.id)?
                .ok_or(AttachmentError::NotFound)?;
            if stored.original_path != row.original_path
                || stored.display_name != row.display_name
                || stored.work_item_id != row.work_item_id
            {
                return Err(AttachmentError::NotFound);
            }
            Ok(to_attachment(stored))
        })
    }

    /// 路径失效后重新选择文件：更新同一附件记录的路径和展示名，不删除旧文件。
    pub fn relink(
        database: &mut Database,
        attachment_id: &str,
        raw_path: &str,
    ) -> Result<Attachment, AttachmentError> {
        let (original_path, display_name) = validate_file_path(raw_path)?;
        let database_path = database.database_path().to_path_buf();
        let attachment_id = attachment_id.to_string();

        database.write_transaction(move |transaction| {
            let existing = repository::find(transaction, &database_path, &attachment_id)?
                .ok_or(AttachmentError::NotFound)?;
            if repository::path_taken(
                transaction,
                &database_path,
                &existing.work_item_id,
                &original_path,
                &existing.id,
            )? {
                return Err(AttachmentError::Duplicate);
            }
            let changed = repository::update_path(
                transaction,
                &database_path,
                &existing.id,
                &original_path,
                &display_name,
            )?;
            if changed != 1 {
                return Err(AttachmentError::NotFound);
            }
            let stored = repository::find(transaction, &database_path, &existing.id)?
                .ok_or(AttachmentError::NotFound)?;
            if stored.original_path != original_path || stored.display_name != display_name {
                return Err(AttachmentError::NotFound);
            }
            Ok(to_attachment(stored))
        })
    }

    /// 解除关联：只删除数据库中的路径记录，绝不触碰磁盘文件。
    pub fn remove(database: &mut Database, attachment_id: &str) -> Result<(), AttachmentError> {
        let database_path = database.database_path().to_path_buf();
        let attachment_id = attachment_id.to_string();
        database.write_transaction(move |transaction| {
            let changed = repository::delete(transaction, &database_path, &attachment_id)?;
            if changed != 1 {
                return Err(AttachmentError::NotFound);
            }
            Ok(())
        })
    }

    /// 取得可交给系统默认程序打开的原始文件路径。
    ///
    /// 只校验存在性和普通文件属性；不打开、不读取文件内容。文件缺失时返回稳定错误码，
    /// 前端据此提示路径失效并允许重新选择。
    pub fn path_for_open(
        database: &Database,
        attachment_id: &str,
    ) -> Result<String, AttachmentError> {
        let database_path = database.database_path();
        let row = repository::find(database.connection(), database_path, attachment_id)?
            .ok_or(AttachmentError::NotFound)?;
        check_readable(&row.original_path)?;
        Ok(row.original_path)
    }
}

/// 校验当前磁盘状态：路径存在且是普通文件。
fn check_readable(raw_path: &str) -> Result<(), AttachmentError> {
    let path = Path::new(raw_path);
    if raw_path.trim().is_empty() || !path.is_absolute() {
        return Err(AttachmentError::InvalidPath);
    }
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(AttachmentError::NotAFile),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(AttachmentError::FileMissing),
        Err(_) => Err(AttachmentError::FileSystemFailed),
    }
}

/// 校验并规范化待保存的附件路径，返回（原始路径, 展示名）。
fn validate_file_path(raw_path: &str) -> Result<(String, String), AttachmentError> {
    check_readable(raw_path)?;
    let path = Path::new(raw_path);
    let display_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .filter(|name| !name.trim().is_empty())
        .ok_or(AttachmentError::InvalidPath)?;
    Ok((raw_path.to_string(), display_name))
}

fn to_attachment(row: AttachmentRow) -> Attachment {
    let exists = fs::metadata(Path::new(&row.original_path))
        .map(|metadata| metadata.is_file())
        .unwrap_or(false);
    Attachment {
        id: row.id,
        work_item_id: row.work_item_id,
        original_path: row.original_path,
        display_name: row.display_name,
        added_at: row.added_at,
        exists,
    }
}
