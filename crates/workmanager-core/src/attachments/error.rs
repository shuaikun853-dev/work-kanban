//! M5-01 附件路径关联的稳定错误码。
//!
//! 错误消息不包含用户工作标题、项目名或附件正文，只说明路径记录层面的问题。

use thiserror::Error;

use crate::error::DatabaseError;

#[derive(Debug, Error)]
pub enum AttachmentError {
    #[error("工作事项不存在，无法关联附件")]
    WorkItemNotFound,
    #[error("附件记录不存在或已被解除关联")]
    NotFound,
    #[error("附件路径无效：必须是文件的绝对路径")]
    InvalidPath,
    #[error("附件路径指向的文件不存在，请重新选择")]
    FileMissing,
    #[error("附件路径不是普通文件")]
    NotAFile,
    #[error("读取附件路径状态失败")]
    FileSystemFailed,
    #[error("同一工作事项已关联该路径")]
    Duplicate,
    #[error("数据库错误")]
    Database(#[from] DatabaseError),
}

impl AttachmentError {
    /// 前端和测试使用的稳定错误码。
    pub fn code(&self) -> &'static str {
        match self {
            Self::WorkItemNotFound => "attachment-work-item-not-found",
            Self::NotFound => "attachment-not-found",
            Self::InvalidPath => "attachment-path-invalid",
            Self::FileMissing => "attachment-file-missing",
            Self::NotAFile => "attachment-not-a-file",
            Self::FileSystemFailed => "attachment-file-system-failed",
            Self::Duplicate => "attachment-duplicate",
            Self::Database(_) => "database-sqlite-error",
        }
    }
}
