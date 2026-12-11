/**
 * M5-02 / M5-03 数据保留清理与备份恢复 IPC 契约（前端唯一契约来源）。
 *
 * 字段必须与 Rust `maintenance` 读模型及 `src-tauri/src/commands/maintenance.rs`
 * 的 serde camelCase 输出逐字段一致。
 */

export const PREVIEW_CLEANUP_COMMAND = 'preview_cleanup' as const;
export const EXECUTE_CLEANUP_COMMAND = 'execute_cleanup' as const;
export const LIST_BACKUPS_COMMAND = 'list_backups' as const;
export const CREATE_BACKUP_COMMAND = 'create_backup' as const;
export const RESTORE_BACKUP_COMMAND = 'restore_backup' as const;

/** 一份即将被清理的工作档案摘要。 */
export interface CleanupWorkItemDto {
  readonly id: string;
  readonly title: string;
  readonly projectName: string | null;
  readonly lifecycleStatus: 'completed' | 'abandoned';
  /** 进入当前状态的业务日期（YYYY-MM-DD）。 */
  readonly enteredOn: string;
  /** 按日历月计算的到期日；业务日期到达该日即视为到期。 */
  readonly dueOn: string;
}

/** 清理范围中的记录数量。 */
export interface CleanupCountsDto {
  readonly workItems: number;
  readonly workLogs: number;
  readonly historyEvents: number;
  readonly attachments: number;
  readonly subtasks: number;
  readonly creationGroupMembers: number;
  readonly workFocusEvents: number;
  readonly emptyCreationGroups: number;
  readonly dailyPlans: number;
  readonly dailyReviewItems: number;
  readonly expiredFocusEvents: number;
  readonly reportSnapshots: number;
  readonly total: number;
}

/** 清理预览。 */
export interface CleanupPreviewDto {
  readonly previewedOn: string;
  readonly dailyCutoff: string;
  readonly retentionMonths: number;
  readonly workItems: readonly CleanupWorkItemDto[];
  readonly counts: CleanupCountsDto;
  readonly snapshotDates: number;
  readonly snapshotsToRefresh: number;
}

/** 清理执行结果。 */
export interface CleanupResultDto {
  readonly dailyCutoff: string;
  readonly deleted: CleanupCountsDto;
  readonly refreshedSnapshots: number;
}

/** 一份备份文件。 */
export interface BackupEntryDto {
  readonly fileName: string;
  readonly sizeBytes: number;
  readonly modifiedAt: string;
  readonly isPreRestore: boolean;
}

/** 备份目录列表。 */
export interface BackupListDto {
  readonly backupDir: string;
  readonly keepLimit: number;
  readonly entries: readonly BackupEntryDto[];
}

/** 恢复结果。 */
export interface RestoreResultDto {
  readonly fileName: string;
  readonly schemaVersion: number;
  readonly migrated: boolean;
  readonly preRestoreFile: string;
  readonly cleanup: CleanupResultDto;
}
