//! 工作事项相关的结构化错误。
//!
//! 错误码供 Tauri IPC 与前端稳定映射；消息面向用户，不包含工作标题、项目名称或
//! SQL 参数值。数据库错误直接透传 T1-01 的结构化错误码，保持错误分类一致。

use thiserror::Error;

use crate::error::DatabaseError;

/// 工作事项领域错误。
#[derive(Debug, Error)]
pub enum WorkItemError {
    /// 工作标题为空或只包含空白字符。
    #[error("工作标题不能为空，请填写工作标题。")]
    EmptyTitle,

    /// 指定的项目 ID 不存在。
    #[error("所选项目不存在或已被删除。请刷新项目列表后重试。")]
    ProjectNotFound,

    /// 项目已归档，不允许新建工作事项关联。
    ///
    /// DEC-033：新建工作只能关联未归档项目；已存在工作事项的历史关联不受影响。
    #[error("所选项目已归档，不能再关联新工作。请选择其他项目或不选择项目。")]
    ProjectArchived,

    /// 多项目批量创建时项目数量少于 2。
    ///
    /// 批量创建接口只接受 2 个及以上项目；0 / 1 个项目应使用 T1-03 单条创建接口。
    #[error("批量创建至少需要两个不同的项目。")]
    CopiesTooFewProjects,

    /// 多项目批量创建时项目 ID 出现重复。
    ///
    /// 不得静默去重后继续创建：去重会改变用户在界面上确认的预计创建数量。
    #[error("所选项目存在重复，请重新选择项目后提交。")]
    CopiesDuplicateProject,

    /// 客户端批量创建请求标识不是规范 UUID。
    ///
    /// 请求标识用于跨 IPC 失败/重试的服务端幂等识别，必须是客户端生成的规范 UUID；
    /// 无效标识在开启写事务之前拒绝，错误消息不得回显用户输入。
    #[error("创建请求标识无效，请重新发起创建。")]
    InvalidCreateRequestId,

    /// 相同请求标识被用于不同标题或不同项目列表。
    ///
    /// 服务端不得把不同业务操作错误地当成同一批次重试，也不得覆盖既有批次。
    #[error("该创建请求与已处理的内容不一致，请重新发起创建。")]
    CreateRequestConflict,

    /// 创建事务提交后无法按 ID 读回刚写入的记录（不应发生的内部一致性错误）。
    #[error("工作事项已写入但无法读取，请重试或检查数据库状态。")]
    PersistenceVerificationFailed,

    /// 要查看或编辑的工作事项不存在。
    #[error("找不到这项工作，请刷新列表后重试。")]
    NotFound,

    /// 重要程度已填写但不在 1～5。
    #[error("重要程度只能是 1 到 5，或留空。")]
    InvalidImportance,

    /// 紧急程度已填写但不在 1～5。
    #[error("紧急程度只能是 1 到 5，或留空。")]
    InvalidUrgency,

    /// 截止日期已填写但不是有效公历日期。
    #[error("截止日期格式不正确，请使用有效日期或留空。")]
    InvalidDueDate,

    /// 当前状态不允许这个动作，或动作本身不是完成、放弃、恢复。
    #[error("这项工作当前不能这样改变状态。请刷新后再试。")]
    InvalidStatusTransition,

    /// 按状态筛选列表时传入了 schema 之外的状态。
    #[error("工作事项状态筛选值无效。")]
    InvalidLifecycleStatus,

    /// 子任务标题为空或只包含空白字符。
    #[error("子任务标题不能为空，请填写子任务标题。")]
    SubtaskTitleEmpty,

    /// 要勾选、取消勾选或删除的子任务不存在。
    #[error("找不到这个子任务，请刷新清单后重试。")]
    SubtaskNotFound,

    /// 底层数据库错误（SQLite 打开、写入、完整性等）。
    #[error("{0}")]
    Database(#[from] DatabaseError),
}

impl WorkItemError {
    /// 稳定的错误码，供 IPC 与测试断言使用。
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmptyTitle => "work-item-title-empty",
            Self::ProjectNotFound => "project-not-found",
            Self::ProjectArchived => "project-archived",
            Self::CopiesTooFewProjects => "work-item-copies-too-few",
            Self::CopiesDuplicateProject => "work-item-copies-duplicate-project",
            Self::InvalidCreateRequestId => "work-item-create-request-id-invalid",
            Self::CreateRequestConflict => "work-item-create-request-conflict",
            Self::PersistenceVerificationFailed => "work-item-persistence-verification-failed",
            Self::NotFound => "work-item-not-found",
            Self::InvalidImportance => "work-item-importance-invalid",
            Self::InvalidUrgency => "work-item-urgency-invalid",
            Self::InvalidDueDate => "work-item-due-date-invalid",
            Self::InvalidStatusTransition => "work-item-status-transition-invalid",
            Self::InvalidLifecycleStatus => "work-item-status-invalid",
            Self::SubtaskTitleEmpty => "subtask-title-empty",
            Self::SubtaskNotFound => "subtask-not-found",
            Self::Database(error) => error.code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WorkItemError;

    #[test]
    fn error_messages_do_not_echo_business_content() {
        for error in [
            WorkItemError::EmptyTitle,
            WorkItemError::ProjectNotFound,
            WorkItemError::ProjectArchived,
            WorkItemError::CopiesTooFewProjects,
            WorkItemError::CopiesDuplicateProject,
            WorkItemError::InvalidCreateRequestId,
            WorkItemError::CreateRequestConflict,
            WorkItemError::PersistenceVerificationFailed,
            WorkItemError::NotFound,
            WorkItemError::InvalidImportance,
            WorkItemError::InvalidUrgency,
            WorkItemError::InvalidDueDate,
            WorkItemError::InvalidStatusTransition,
            WorkItemError::InvalidLifecycleStatus,
            WorkItemError::SubtaskTitleEmpty,
            WorkItemError::SubtaskNotFound,
        ] {
            let message = error.to_string();
            assert!(!message.contains("整理中核商品数据"));
            assert!(!message.contains("虚构项目"));
            assert!(!message.contains("SELECT"));
        }
    }

    #[test]
    fn stable_error_codes_are_exposed() {
        assert_eq!(WorkItemError::EmptyTitle.code(), "work-item-title-empty");
        assert_eq!(WorkItemError::ProjectNotFound.code(), "project-not-found");
        assert_eq!(WorkItemError::ProjectArchived.code(), "project-archived");
        assert_eq!(
            WorkItemError::CopiesTooFewProjects.code(),
            "work-item-copies-too-few"
        );
        assert_eq!(
            WorkItemError::CopiesDuplicateProject.code(),
            "work-item-copies-duplicate-project"
        );
        assert_eq!(
            WorkItemError::InvalidCreateRequestId.code(),
            "work-item-create-request-id-invalid"
        );
        assert_eq!(
            WorkItemError::CreateRequestConflict.code(),
            "work-item-create-request-conflict"
        );
        assert_eq!(
            WorkItemError::PersistenceVerificationFailed.code(),
            "work-item-persistence-verification-failed"
        );
        assert_eq!(WorkItemError::NotFound.code(), "work-item-not-found");
        assert_eq!(
            WorkItemError::InvalidImportance.code(),
            "work-item-importance-invalid"
        );
        assert_eq!(
            WorkItemError::InvalidUrgency.code(),
            "work-item-urgency-invalid"
        );
        assert_eq!(
            WorkItemError::InvalidDueDate.code(),
            "work-item-due-date-invalid"
        );
        assert_eq!(
            WorkItemError::InvalidStatusTransition.code(),
            "work-item-status-transition-invalid"
        );
        assert_eq!(
            WorkItemError::InvalidLifecycleStatus.code(),
            "work-item-status-invalid"
        );
        assert_eq!(
            WorkItemError::SubtaskTitleEmpty.code(),
            "subtask-title-empty"
        );
        assert_eq!(WorkItemError::SubtaskNotFound.code(), "subtask-not-found");
    }
}
