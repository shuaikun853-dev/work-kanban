//! M5-01 附件路径关联。
//!
//! 只保存用户原始文件路径和展示名；不复制、不读取正文、不上传，也绝不删除、移动、
//! 覆盖或重命名磁盘原始文件（DEC-021 / PRD 9.3 / TD 12）。

mod error;
mod model;
mod repository;
mod service;

pub use error::AttachmentError;
pub use model::Attachment;
pub use service::AttachmentService;
