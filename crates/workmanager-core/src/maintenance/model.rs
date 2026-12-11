//! M5-02 清理与 M5-03 备份恢复的读模型。
//!
//! **产品规则（DEC-020 / DEC-021 / 用户 2026-12-11 确认）：**
//! - 已完成 / 已放弃工作保留 3 个日历月，到期日当天即视为到期；
//! - 未完成 / 进行中工作长期保留，不参与清理；
//! - 每日计划、复盘明细、执行日志和日报快照保留 1 年，到期清理；
//! - 手动备份保留最近 5 份；恢复前自动保留当前库，恢复成功后立即按保留规则清理；
//! - 清理只删除数据库记录，绝不删除、移动、覆盖或重命名磁盘原始附件。

use serde::Serialize;

/// 一份即将被清理的工作档案摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupWorkItem {
    pub id: String,
    pub title: String,
    pub project_name: Option<String>,
    pub lifecycle_status: String,
    /// 进入当前（已完成 / 已放弃）状态的业务日期。
    pub entered_on: String,
    /// 按日历月计算的到期日；业务日期到达该日即视为到期。
    pub due_on: String,
}

/// 清理范围中的记录数量；`total` 为各项之和。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupCounts {
    pub work_items: i64,
    pub work_logs: i64,
    pub history_events: i64,
    pub attachments: i64,
    pub subtasks: i64,
    pub creation_group_members: i64,
    pub work_focus_events: i64,
    pub empty_creation_groups: i64,
    pub daily_plans: i64,
    pub daily_review_items: i64,
    pub expired_focus_events: i64,
    pub report_snapshots: i64,
    pub total: i64,
}

impl CleanupCounts {
    pub(crate) fn recalculate_total(&mut self) {
        self.total = self.work_items
            + self.work_logs
            + self.history_events
            + self.attachments
            + self.subtasks
            + self.creation_group_members
            + self.work_focus_events
            + self.empty_creation_groups
            + self.daily_plans
            + self.daily_review_items
            + self.expired_focus_events
            + self.report_snapshots;
    }
}

/// 清理预览：范围、数量和到期规则。
///
/// **序列化契约（与 `src/lib/contracts/maintenance.ts` 一致）：**
/// `previewedOn`、`dailyCutoff`、`retentionMonths`、`workItems`、`counts`、
/// `snapshotDates`、`snapshotsToRefresh`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupPreview {
    /// 生成预览的业务日期；执行时若日期已变化必须重新预览。
    pub previewed_on: String,
    /// 每日数据（计划 / 复盘 / 日报快照 / 执行日志）的保留截止日：早于或等于该日的数据到期。
    pub daily_cutoff: String,
    /// 工作档案保留的日历月数。
    pub retention_months: u32,
    pub work_items: Vec<CleanupWorkItem>,
    pub counts: CleanupCounts,
    /// 受影响、需要刷新或核对日报快照的工作日期数量。
    pub snapshot_dates: usize,
    /// 预览时发现需要先补齐快照的日期数量。
    pub snapshots_to_refresh: usize,
}

/// 清理执行结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub daily_cutoff: String,
    pub deleted: CleanupCounts,
    /// 执行前为保护历史而刷新/补齐的日报快照数量。
    pub refreshed_snapshots: i64,
}

/// 一份备份文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub file_name: String,
    pub size_bytes: u64,
    /// 文件最后写入时间（UTC RFC3339 毫秒）。
    pub modified_at: String,
    /// 恢复前自动保留的当前库副本（不计入手动备份轮转）。
    pub is_pre_restore: bool,
}

/// 备份列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupList {
    pub backup_dir: String,
    pub keep_limit: u32,
    pub entries: Vec<BackupEntry>,
}

/// 恢复结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub file_name: String,
    pub schema_version: i64,
    /// 备份库的 schema 低于当前应用并已成功迁移。
    pub migrated: bool,
    /// 恢复前自动保留的当前库副本文件名。
    pub pre_restore_file: String,
    /// 恢复后按保留规则立即清理的结果（旧备份不能绕过保留规则）。
    pub cleanup: CleanupResult,
}
