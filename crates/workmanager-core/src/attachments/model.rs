//! 附件路径关联领域模型（M5-01）。
//!
//! **产品约束（DEC-021 / PRD 9.3）：** 只保存用户原始文件的绝对路径、展示名和关联信息。
//! 不复制文件、不读取正文、不上传；不删除、移动、覆盖或重命名磁盘原始文件。

use serde::Serialize;

/// 一条附件路径关联。
///
/// **序列化契约（与 `src/lib/contracts/attachments.ts` 的 `AttachmentDto` 逐字段一致）：**
/// 恰好 6 个 camelCase 字段 `id`、`workItemId`、`originalPath`、`displayName`、`addedAt`、
/// `exists`。`exists` 是读取时对原始文件做的实时存在性检查结果，不落库，也不代表文件内容
/// 已被读取；`false` 表示路径失效，前端必须提示并允许重新选择。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub work_item_id: String,
    pub original_path: String,
    pub display_name: String,
    pub added_at: String,
    pub exists: bool,
}
