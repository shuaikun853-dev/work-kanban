/**
 * M5-01 附件路径关联 IPC 契约（前端唯一契约来源）。
 *
 * 字段必须与 Rust `attachments::Attachment` 及 `src-tauri/src/commands/attachments.rs`
 * 的 serde camelCase 输出逐字段一致：恰好 6 个字段。
 *
 * 产品边界（DEC-021 / PRD 9.3）：只保存原始文件绝对路径、展示名和关联信息；
 * 不复制、不读取正文、不上传；解除关联和档案清理只删除数据库记录。
 */

export const LIST_ATTACHMENTS_COMMAND = 'list_attachments' as const;
export const ADD_ATTACHMENT_COMMAND = 'add_attachment' as const;
export const RELINK_ATTACHMENT_COMMAND = 'relink_attachment' as const;
export const REMOVE_ATTACHMENT_COMMAND = 'remove_attachment' as const;
export const OPEN_ATTACHMENT_COMMAND = 'open_attachment' as const;
export const PICK_ATTACHMENT_FILE_COMMAND = 'pick_attachment_file' as const;

/** 一条附件路径关联。 */
export interface AttachmentDto {
  readonly id: string;
  readonly workItemId: string;
  /** 用户原始文件的绝对路径；程序不得据此移动或删除文件。 */
  readonly originalPath: string;
  /** 展示名，由后端从路径推导。 */
  readonly displayName: string;
  /** UTC RFC3339 毫秒时间戳。 */
  readonly addedAt: string;
  /** 读取时对原始文件的实时存在性检查结果；false 表示路径失效。 */
  readonly exists: boolean;
}
