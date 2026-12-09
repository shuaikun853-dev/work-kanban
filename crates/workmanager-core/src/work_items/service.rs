//! 工作事项应用服务：业务规则与事务边界。
//!
//! Rust Core 是工作事项状态的唯一权威来源：
//! - 创建操作在 [`crate::database::Database::write_transaction`] 的 `IMMEDIATE` 事务内完成；
//! - 项目存在性与归档状态（DEC-033）与工作事项插入处于同一事务，前端过滤不是安全边界；
//! - 工作事项 ID 由 Rust Core 生成（UUID v4），前端不得自行构造工作事项业务身份；
//! - 创建后的状态固定为 `pending`（待安排），不伪造重要程度/紧急程度/日期等未设置字段；
//! - 待安排查询只返回数据库中的真实 `pending` 记录（含关联归档项目的历史工作）；
//! - 多项目批量创建采用**整批原子提交**（DEC-034）：同一 `IMMEDIATE` 事务内验证全部项目、
//!   写入创建组与全部独立副本及成员关系、事务内读回验证；任一步失败整批回滚，
//!   不允许部分成功、静默跳过或补偿删除；
//! - 批量创建组 ID 直接复用客户端生成的规范 UUID `requestId`（用于幂等重试，不新增
//!   schema 字段）；每个工作事项副本 ID 仍由 Rust Core 生成，二者不得混淆。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::{NaiveDate, SecondsFormat, Utc};
use rusqlite::Transaction;
use uuid::Uuid;

use crate::database::Database;

use super::error::WorkItemError;
use super::model::{
    CreatedWorkItemCopies, PendingWorkItem, StatusNeutralEvent, Subtask, WORK_ITEM_EVENT_ABANDONED,
    WORK_ITEM_EVENT_COMPLETED, WORK_ITEM_EVENT_PROGRESSED, WORK_ITEM_EVENT_RESTORED,
    WORK_ITEM_STATUS_ABANDONED, WORK_ITEM_STATUS_COMPLETED, WORK_ITEM_STATUS_IN_PROGRESS,
    WORK_ITEM_STATUS_NOT_STARTED, WORK_ITEM_STATUS_PENDING, WorkItem, WorkItemAction,
    WorkItemHistory, WorkItemUpdate, normalize_title, parse_lifecycle_status,
};
use super::repository;

/// 工作事项应用服务（无状态）。
pub struct WorkItemService;

impl WorkItemService {
    /// 创建工作事项并返回数据库中的最终记录。
    ///
    /// 规则：
    /// - 标题首尾空白规范化，空标题返回 `work-item-title-empty`；
    /// - `project_id = None` 表示未归属项目，允许创建；
    /// - 指定项目时，在同一个 `IMMEDIATE` 写事务内校验项目存在且未归档：
    ///   不存在返回 `project-not-found`，已归档返回 `project-archived`；
    /// - 相同标题不去重，每次创建都是独立记录。
    pub fn create(
        database: &mut Database,
        raw_title: &str,
        project_id: Option<&str>,
    ) -> Result<WorkItem, WorkItemError> {
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            Self::insert_new_in_transaction(
                transaction,
                &database_path,
                raw_title,
                project_id,
                &timestamp,
            )
        })
    }

    /// 在已有事务内创建一个待安排工作事项（M3 复盘补录复用）。
    ///
    /// 与 [`Self::create`] 使用完全相同的标题规范化、项目归档校验（DEC-033）与读回验证。
    pub(crate) fn insert_new_in_transaction(
        transaction: &Transaction<'_>,
        database_path: &Path,
        raw_title: &str,
        project_id: Option<&str>,
        timestamp: &str,
    ) -> Result<WorkItem, WorkItemError> {
        let title = normalize_title(raw_title)?;
        if let Some(project_id) = project_id {
            match repository::project_is_archived(transaction, database_path, project_id)? {
                None => return Err(WorkItemError::ProjectNotFound),
                Some(true) => return Err(WorkItemError::ProjectArchived),
                Some(false) => {}
            }
        }
        let work_item = WorkItem {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.map(str::to_string),
            title,
            lifecycle_status: WORK_ITEM_STATUS_PENDING.to_string(),
            importance: None,
            urgency: None,
            due_date: None,
            description: None,
            work_link: None,
            created_at: timestamp.to_string(),
            updated_at: timestamp.to_string(),
        };
        repository::insert(transaction, database_path, &work_item)?;
        repository::find(transaction, database_path, &work_item.id)?
            .ok_or(WorkItemError::PersistenceVerificationFailed)
    }

    /// 按稳定 ID 读取一项工作的完整字段。
    pub fn get(database: &Database, work_item_id: &str) -> Result<WorkItem, WorkItemError> {
        repository::find(
            database.connection(),
            database.database_path(),
            work_item_id,
        )?
        .ok_or(WorkItemError::NotFound)
    }

    /// 保存一项已有工作的可编辑字段，并返回数据库中的最终记录。
    ///
    /// 规则：
    /// - 只更新当前 ID；不改生命周期状态、创建时间，也不改其他工作副本或创建组；
    /// - 标题沿用创建时的首尾空白规则，空标题拒绝且不写库；
    /// - 重要程度、紧急程度留空为 NULL，已填写时必须是 1～5；
    /// - 截止日期、描述、工作链接留空或纯空白为 NULL；截止日期已填写时必须是有效公历 `YYYY-MM-DD`；
    /// - 工作链接只保存修剪后的文本；
    /// - 项目留空表示未归属；改到另一个项目时，在同一写事务内要求该项目存在且未归档；
    /// - 项目 ID 未变化时，即使该项目已归档也保留原关联；
    /// - 校验失败或写入失败时事务回滚，原记录保持完整。
    pub fn update(
        database: &mut Database,
        work_item_id: &str,
        input: &WorkItemUpdate,
    ) -> Result<WorkItem, WorkItemError> {
        let fields = normalize_update(input)?;
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();
        let work_item_id = work_item_id.to_string();

        database.write_transaction(move |transaction| {
            let existing = repository::find(transaction, &database_path, &work_item_id)?
                .ok_or(WorkItemError::NotFound)?;
            if let Some(project_id) = fields.project_id.as_deref() {
                if existing.project_id.as_deref() != Some(project_id) {
                    match repository::project_is_archived(transaction, &database_path, project_id)?
                    {
                        None => return Err(WorkItemError::ProjectNotFound),
                        Some(true) => return Err(WorkItemError::ProjectArchived),
                        Some(false) => {}
                    }
                }
            }

            let updated = WorkItem {
                project_id: fields.project_id,
                title: fields.title,
                importance: fields.importance,
                urgency: fields.urgency,
                due_date: fields.due_date,
                description: fields.description,
                work_link: fields.work_link,
                updated_at: timestamp,
                ..existing
            };
            repository::update(transaction, &database_path, &updated)?;
            let stored = repository::find(transaction, &database_path, &updated.id)?
                .ok_or(WorkItemError::PersistenceVerificationFailed)?;
            if stored != updated {
                return Err(WorkItemError::PersistenceVerificationFailed);
            }
            Ok(stored)
        })
    }

    /// 查询全部待安排工作事项（`lifecycle_status = 'pending'`）。
    pub fn list_pending(database: &Database) -> Result<Vec<PendingWorkItem>, WorkItemError> {
        Self::list_by_status(database, WORK_ITEM_STATUS_PENDING)
    }

    /// 按一个合法生命周期状态查询工作事项，供「查看 / 编辑」找到离开待安排的记录。
    ///
    /// 状态不是 schema 中的合法值时返回 `work-item-status-invalid`，不执行查询。
    /// 排序仍由 Rust 决定（创建时间倒序、稳定 ID），前端不得自行排序。
    pub fn list_by_status(
        database: &Database,
        lifecycle_status: &str,
    ) -> Result<Vec<PendingWorkItem>, WorkItemError> {
        let lifecycle_status = parse_lifecycle_status(lifecycle_status)?;
        repository::list_by_lifecycle_status(
            database.connection(),
            database.database_path(),
            lifecycle_status,
        )
    }

    /// 为多个项目批量创建互相独立的工作事项副本，整批原子提交（DEC-034）。
    ///
    /// 幂等语义（T104-02；M1-01 补正后按创建当时的参数判断）：
    /// - `request_id` 是客户端为一次逻辑创建操作生成的规范 UUID，并直接复用为
    ///   `work_item_creation_groups.id`；
    /// - 身份是创建当时的请求标识、标题（`source_title`）和项目集合（`source_project_id`）。
    ///   副本后来改标题、改派项目或清空归属，都不改变这三项；
    /// - 同一请求标识 + 相同创建标题 + 相同创建项目集合：在真实 `IMMEDIATE` 写事务内返回
    ///   既有批次和既有副本，不重复创建。返回的是已经保存的副本，包含后来的编辑。
    ///   即使项目后来已归档，仍返回已提交的既有结果；
    /// - 同一请求标识 + 不同创建标题或不同创建项目集合：返回稳定的
    ///   `work-item-create-request-conflict`，不得覆盖或追加；
    /// - 不同请求标识允许使用相同标题创建新的独立批次；
    /// - 并发相同请求标识由 SQLite `IMMEDIATE` 写事务串行化，只允许一个批次。
    ///
    /// 业务规则：
    /// - 标题首尾空白规范化，空标题返回 `work-item-title-empty`；
    /// - 项目数量必须 >= 2，否则返回 `work-item-copies-too-few`；
    /// - 项目 ID 不得重复（不静默去重），否则返回 `work-item-copies-duplicate-project`；
    /// - 在同一 `IMMEDIATE` 写事务内**先验证全部项目**（存在且未归档），再写入创建组、
    ///   全部工作副本与全部成员关系，最后在事务内读回验证；
    /// - 任一项目不存在（`project-not-found`）、已归档（`project-archived`）、
    ///   任一条写入失败（数据库错误）或读回验证不一致
    ///   （`work-item-persistence-verification-failed`）时整批回滚。
    pub fn create_copies(
        database: &mut Database,
        request_id: &str,
        raw_title: &str,
        project_ids: &[String],
    ) -> Result<CreatedWorkItemCopies, WorkItemError> {
        // 1. 标题规范化与校验（与 T1-03 单条创建规则一致）。
        let title = normalize_title(raw_title)?;
        // 2. 批量项目数量与去重校验（在任何数据库写入之前拒绝）。
        validate_copy_batch(project_ids)?;
        // 3. 客户端请求标识必须是规范 UUID；它同时作为创建组主键。
        let group_id = normalize_request_id(request_id)?;

        // 4. 生成每个项目独立的工作副本身份；时间戳统一使用同一 UTC 时刻。
        //    幂等重试时这些候选身份不会落库：事务内先按请求标识返回既有批次。
        let timestamp = now_utc();
        let work_items: Vec<WorkItem> = project_ids
            .iter()
            .map(|project_id| WorkItem {
                id: Uuid::new_v4().to_string(),
                project_id: Some(project_id.clone()),
                title: title.clone(),
                lifecycle_status: WORK_ITEM_STATUS_PENDING.to_string(),
                importance: None,
                urgency: None,
                due_date: None,
                description: None,
                work_link: None,
                created_at: timestamp.clone(),
                updated_at: timestamp.clone(),
            })
            .collect();
        let database_path = database.database_path().to_path_buf();

        // 5. 整批原子事务：先幂等查重 → 验证全部项目 → 写创建组 → 写全部副本
        //    → 写全部成员关系 → 读回验证。
        database.write_transaction(move |transaction| {
            // 5.1 相同请求标识的已提交批次必须返回既有副本；创建时的标题或项目集合不一致则稳定拒绝。
            if let Some(existing) =
                find_existing_batch(transaction, &database_path, &group_id, &title, project_ids)?
            {
                return Ok(existing);
            }

            // 5.2 先验证全部项目；此循环结束前不写入任何记录。
            // 不得只校验第一个项目：任一项目不存在/已归档都导致整批失败。
            for work_item in &work_items {
                let Some(project_id) = work_item.project_id.as_deref() else {
                    // 批量创建的副本必须关联项目；构造阶段已保证 Some，防御性处理。
                    return Err(WorkItemError::CopiesTooFewProjects);
                };
                match repository::project_is_archived(transaction, &database_path, project_id)? {
                    None => return Err(WorkItemError::ProjectNotFound),
                    Some(true) => return Err(WorkItemError::ProjectArchived),
                    Some(false) => {}
                }
            }

            // 5.3 创建组：主键直接复用客户端 requestId（已校验为规范 UUID），
            //     写入来源标题与创建时间；不新增 request_id 字段或 schema 版本。
            repository::insert_creation_group(
                transaction,
                &database_path,
                &group_id,
                &title,
                &timestamp,
            )?;

            // 5.4 全部独立工作副本。
            for work_item in &work_items {
                repository::insert(transaction, &database_path, work_item)?;
            }

            // 5.5 全部成员关系。
            for work_item in &work_items {
                let Some(source_project_id) = work_item.project_id.as_deref() else {
                    return Err(WorkItemError::CopiesTooFewProjects);
                };
                repository::insert_creation_group_member(
                    transaction,
                    &database_path,
                    &group_id,
                    &work_item.id,
                    source_project_id,
                )?;
            }

            // 5.6 事务内读回验证：任何不一致都视为持久化验证失败并整批回滚。
            let stored_group =
                repository::find_creation_group(transaction, &database_path, &group_id)?
                    .ok_or(WorkItemError::PersistenceVerificationFailed)?;
            if stored_group.source_title != title || stored_group.created_at != timestamp {
                return Err(WorkItemError::PersistenceVerificationFailed);
            }

            let stored_members =
                repository::list_creation_group_members(transaction, &database_path, &group_id)?;
            if stored_members.len() != work_items.len() {
                return Err(WorkItemError::PersistenceVerificationFailed);
            }

            let expected_item_ids: HashSet<&str> = work_items
                .iter()
                .map(|work_item| work_item.id.as_str())
                .collect();
            for member in &stored_members {
                if member.group_id != group_id
                    || !expected_item_ids.contains(member.work_item_id.as_str())
                {
                    return Err(WorkItemError::PersistenceVerificationFailed);
                }
            }

            let mut verified_work_items = Vec::with_capacity(work_items.len());
            for work_item in &work_items {
                let stored = repository::find(transaction, &database_path, &work_item.id)?
                    .ok_or(WorkItemError::PersistenceVerificationFailed)?;
                if stored != *work_item {
                    return Err(WorkItemError::PersistenceVerificationFailed);
                }
                let matching_members: Vec<&repository::CreationGroupMemberRow> = stored_members
                    .iter()
                    .filter(|member| member.work_item_id == work_item.id)
                    .collect();
                if matching_members.len() != 1 {
                    return Err(WorkItemError::PersistenceVerificationFailed);
                }
                if matching_members[0].project_id != work_item.project_id
                    || matching_members[0].source_project_id.as_deref()
                        != work_item.project_id.as_deref()
                {
                    return Err(WorkItemError::PersistenceVerificationFailed);
                }
                verified_work_items.push(stored);
            }

            Ok(CreatedWorkItemCopies {
                group_id,
                work_items: verified_work_items,
            })
        })
    }

    /// 用户明确完成、放弃或恢复一项工作，并在同一事务内追加状态历史。
    ///
    /// - 完成、放弃只接受待安排、未开始、进行中；
    /// - 恢复只接受已放弃，新状态固定为待安排；
    /// - 已放弃记录保留，恢复只追加一条新历史；
    /// - 安排到日期、自动排序和子任务不在这里实现。
    pub fn transition(
        database: &mut Database,
        work_item_id: &str,
        action: WorkItemAction,
    ) -> Result<WorkItem, WorkItemError> {
        let timestamp = now_utc();
        let database_path = database.database_path().to_path_buf();
        let work_item_id = work_item_id.to_string();

        database.write_transaction(move |transaction| {
            Self::apply_action_in_transaction(
                transaction,
                &database_path,
                &work_item_id,
                action,
                &timestamp,
            )
        })
    }

    /// 在已有事务内应用一次完成/放弃/恢复动作（M3 复盘确认完成时复用）。
    ///
    /// 校验、状态更新、历史追加、M2 置顶/当前工作联动与事务内读回验证与
    /// [`Self::transition`] 完全一致。
    pub(crate) fn apply_action_in_transaction(
        transaction: &Transaction<'_>,
        database_path: &Path,
        work_item_id: &str,
        action: WorkItemAction,
        timestamp: &str,
    ) -> Result<WorkItem, WorkItemError> {
        let existing = repository::find(transaction, database_path, work_item_id)?
            .ok_or(WorkItemError::NotFound)?;
        let (event_type, new_status) = apply_action(&existing.lifecycle_status, action)?;
        repository::update_lifecycle(
            transaction,
            database_path,
            &existing.id,
            &existing.lifecycle_status,
            new_status,
            timestamp,
        )?;
        let history = WorkItemHistory {
            id: Uuid::new_v4().to_string(),
            work_item_id: existing.id.clone(),
            event_type: event_type.to_string(),
            old_status: existing.lifecycle_status.clone(),
            new_status: new_status.to_string(),
            occurred_at: timestamp.to_string(),
        };
        repository::insert_history(transaction, database_path, &history)?;
        // M2 联动：完成/放弃时清除手动置顶、必要时清空当前工作指针并追加结束事件；
        // 待补充进度事件保留，事项结束后仍可从待跟进补录；全部与状态更新处于同一事务。
        if new_status == WORK_ITEM_STATUS_COMPLETED || new_status == WORK_ITEM_STATUS_ABANDONED {
            crate::daily_work::on_work_item_closed(
                transaction,
                database_path,
                &existing.id,
                timestamp,
            )?;
        }

        let stored = repository::find(transaction, database_path, &existing.id)?
            .ok_or(WorkItemError::PersistenceVerificationFailed)?;
        if stored.lifecycle_status != new_status
            || stored.updated_at != timestamp
            || stored.created_at != existing.created_at
            || stored.title != existing.title
            || stored.project_id != existing.project_id
        {
            return Err(WorkItemError::PersistenceVerificationFailed);
        }
        let stored_history = repository::list_history(transaction, database_path, &existing.id)?;
        if !stored_history.iter().any(|row| row == &history) {
            return Err(WorkItemError::PersistenceVerificationFailed);
        }
        Ok(stored)
    }

    /// 复盘确认“有推进”时把待安排/未开始事项更新为进行中，并追加 `progressed` 历史。
    ///
    /// 已经是进行中/已完成/已放弃时保持原状；不清理置顶、不改变当前工作指针。
    pub(crate) fn mark_progressed_in_transaction(
        transaction: &Transaction<'_>,
        database_path: &Path,
        work_item_id: &str,
        timestamp: &str,
    ) -> Result<WorkItem, WorkItemError> {
        let existing = repository::find(transaction, database_path, work_item_id)?
            .ok_or(WorkItemError::NotFound)?;
        if !matches!(
            existing.lifecycle_status.as_str(),
            WORK_ITEM_STATUS_PENDING | WORK_ITEM_STATUS_NOT_STARTED
        ) {
            return Ok(existing);
        }
        repository::update_lifecycle(
            transaction,
            database_path,
            &existing.id,
            &existing.lifecycle_status,
            WORK_ITEM_STATUS_IN_PROGRESS,
            timestamp,
        )?;
        let history = WorkItemHistory {
            id: Uuid::new_v4().to_string(),
            work_item_id: existing.id.clone(),
            event_type: WORK_ITEM_EVENT_PROGRESSED.to_string(),
            old_status: existing.lifecycle_status.clone(),
            new_status: WORK_ITEM_STATUS_IN_PROGRESS.to_string(),
            occurred_at: timestamp.to_string(),
        };
        repository::insert_history(transaction, database_path, &history)?;

        let stored = repository::find(transaction, database_path, &existing.id)?
            .ok_or(WorkItemError::PersistenceVerificationFailed)?;
        if stored.lifecycle_status != WORK_ITEM_STATUS_IN_PROGRESS || stored.updated_at != timestamp
        {
            return Err(WorkItemError::PersistenceVerificationFailed);
        }
        let stored_history = repository::list_history(transaction, database_path, &existing.id)?;
        if !stored_history.iter().any(|row| row == &history) {
            return Err(WorkItemError::PersistenceVerificationFailed);
        }
        Ok(stored)
    }

    /// 读取一项工作的状态历史。事项不存在时返回 `work-item-not-found`，不返回空列表冒充成功。
    pub fn list_history(
        database: &Database,
        work_item_id: &str,
    ) -> Result<Vec<WorkItemHistory>, WorkItemError> {
        let database_path = database.database_path();
        if repository::find(database.connection(), database_path, work_item_id)?.is_none() {
            return Err(WorkItemError::NotFound);
        }
        repository::list_history(database.connection(), database_path, work_item_id)
    }

    /// 读取一项工作的子任务清单。事项不存在时返回 `work-item-not-found`，不返回空列表冒充成功。
    ///
    /// 顺序由 SQLite 持久化的 `sort_order` 决定，前端不得自行重排。
    pub fn list_subtasks(
        database: &Database,
        work_item_id: &str,
    ) -> Result<Vec<Subtask>, WorkItemError> {
        let database_path = database.database_path();
        if repository::find(database.connection(), database_path, work_item_id)?.is_none() {
            return Err(WorkItemError::NotFound);
        }
        repository::list_subtasks(database.connection(), database_path, work_item_id)
    }

    /// 为一项工作追加子任务，返回数据库读回的记录。
    ///
    /// - 标题沿用工作标题的首尾空白规则；空白标题返回 `subtask-title-empty`；
    /// - 主事项不存在时返回 `work-item-not-found`，不得写入孤儿子任务；
    /// - `sort_order` 在同一 `IMMEDIATE` 写事务内按当前最大值追加；
    /// - 子任务不改变父事项状态，也不写状态历史。
    pub fn create_subtask(
        database: &mut Database,
        work_item_id: &str,
        raw_title: &str,
    ) -> Result<Subtask, WorkItemError> {
        let title = normalize_title(raw_title).map_err(|_| WorkItemError::SubtaskTitleEmpty)?;
        let work_item_id = work_item_id.to_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            if repository::find(transaction, &database_path, &work_item_id)?.is_none() {
                return Err(WorkItemError::NotFound);
            }
            let sort_order =
                repository::next_subtask_sort_order(transaction, &database_path, &work_item_id)?;
            let subtask = Subtask {
                id: Uuid::new_v4().to_string(),
                work_item_id,
                title,
                is_completed: false,
            };
            repository::insert_subtask(transaction, &database_path, &subtask, sort_order)?;
            let stored = repository::find_subtask(
                transaction,
                &database_path,
                &subtask.work_item_id,
                &subtask.id,
            )?
            .ok_or(WorkItemError::PersistenceVerificationFailed)?;
            if stored != subtask {
                return Err(WorkItemError::PersistenceVerificationFailed);
            }
            Ok(stored)
        })
    }

    /// 勾选或取消勾选一条子任务，返回数据库读回的记录。
    ///
    /// 先在同一写事务内按父事项 ID 和子任务 ID 同时匹配记录；不匹配时返回
    /// `subtask-not-found`，不写任何行。只改子任务自己的 `is_completed`；
    /// 父事项状态、更新时间与状态历史保持不变。
    pub fn set_subtask_completed(
        database: &mut Database,
        work_item_id: &str,
        subtask_id: &str,
        completed: bool,
    ) -> Result<Subtask, WorkItemError> {
        let work_item_id = work_item_id.to_string();
        let subtask_id = subtask_id.to_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let changed = repository::update_subtask_completed(
                transaction,
                &database_path,
                &work_item_id,
                &subtask_id,
                completed,
            )?;
            if changed != 1 {
                return Err(WorkItemError::SubtaskNotFound);
            }
            let stored =
                repository::find_subtask(transaction, &database_path, &work_item_id, &subtask_id)?
                    .ok_or(WorkItemError::SubtaskNotFound)?;
            if stored.is_completed != completed {
                return Err(WorkItemError::PersistenceVerificationFailed);
            }
            Ok(stored)
        })
    }

    /// 删除一条子任务。先在同一写事务内按父事项 ID 和子任务 ID 同时匹配记录；
    /// 不匹配时返回 `subtask-not-found`，不删除任何行。
    pub fn delete_subtask(
        database: &mut Database,
        work_item_id: &str,
        subtask_id: &str,
    ) -> Result<(), WorkItemError> {
        let work_item_id = work_item_id.to_string();
        let subtask_id = subtask_id.to_string();
        let database_path = database.database_path().to_path_buf();

        database.write_transaction(move |transaction| {
            let changed = repository::delete_subtask(
                transaction,
                &database_path,
                &work_item_id,
                &subtask_id,
            )?;
            if changed != 1 {
                return Err(WorkItemError::SubtaskNotFound);
            }
            Ok(())
        })
    }

    /// 暂时跳过和“没做”保留原状态，不追加状态历史。
    pub fn record_status_neutral_event(
        database: &Database,
        work_item_id: &str,
        event: StatusNeutralEvent,
    ) -> Result<WorkItem, WorkItemError> {
        match event {
            StatusNeutralEvent::Skipped | StatusNeutralEvent::NotExecuted => {}
        }
        Self::get(database, work_item_id)
    }
}

/// 在写事务内按客户端请求标识查找既有批次。
///
/// 返回 `Ok(None)` 表示请求标识尚未处理，可创建新批次；
/// 返回 `Ok(Some(..))` 表示幂等重试，返回既有副本的当前内容，不写入任何行。
/// 副本后来的生命周期状态原样返回，不要求仍是待安排。
/// 相同请求标识对应不同创建标题或不同创建项目集合时返回 [`WorkItemError::CreateRequestConflict`]。
/// 批次内部数据不一致时 fail-closed 返回持久化验证失败，绝不静默重建。
fn find_existing_batch(
    transaction: &rusqlite::Transaction<'_>,
    database_path: &std::path::Path,
    request_id: &str,
    title: &str,
    project_ids: &[String],
) -> Result<Option<CreatedWorkItemCopies>, WorkItemError> {
    let Some(stored_group) =
        repository::find_creation_group(transaction, database_path, request_id)?
    else {
        return Ok(None);
    };
    if stored_group.source_title != title {
        return Err(WorkItemError::CreateRequestConflict);
    }

    let stored_members =
        repository::list_creation_group_members(transaction, database_path, request_id)?;
    let member_row_count =
        repository::count_creation_group_members(transaction, database_path, request_id)?;
    if member_row_count != stored_members.len() as i64 {
        // 成员关系表有行但 JOIN 不到工作副本/创建组：数据不一致，不得当作重试成功。
        return Err(WorkItemError::PersistenceVerificationFailed);
    }
    if stored_members.len() != project_ids.len() {
        return Err(WorkItemError::CreateRequestConflict);
    }

    // 身份使用创建时写入的 source_project_id。副本当前项目可以已改派或已清空。
    let mut members_by_source: HashMap<String, repository::CreationGroupMemberRow> =
        HashMap::with_capacity(stored_members.len());
    for member in stored_members {
        if member.group_id != request_id {
            return Err(WorkItemError::PersistenceVerificationFailed);
        }
        let Some(project_id) = member.source_project_id.clone() else {
            return Err(WorkItemError::CreateRequestConflict);
        };
        if members_by_source.insert(project_id, member).is_some() {
            return Err(WorkItemError::PersistenceVerificationFailed);
        }
    }

    let mut work_items = Vec::with_capacity(project_ids.len());
    for project_id in project_ids {
        let Some(member) = members_by_source.remove(project_id) else {
            return Err(WorkItemError::CreateRequestConflict);
        };
        let stored = repository::find(transaction, database_path, &member.work_item_id)?
            .ok_or(WorkItemError::PersistenceVerificationFailed)?;
        work_items.push(stored);
    }
    if !members_by_source.is_empty() {
        return Err(WorkItemError::CreateRequestConflict);
    }

    Ok(Some(CreatedWorkItemCopies {
        group_id: request_id.to_string(),
        work_items,
    }))
}

/// 校验客户端请求标识：必须是规范小写连字符 UUID。
fn normalize_request_id(raw_request_id: &str) -> Result<String, WorkItemError> {
    let parsed =
        Uuid::parse_str(raw_request_id).map_err(|_| WorkItemError::InvalidCreateRequestId)?;
    let canonical = parsed.hyphenated().to_string();
    if canonical != raw_request_id {
        return Err(WorkItemError::InvalidCreateRequestId);
    }
    Ok(canonical)
}

/// 批量创建请求校验：至少两个项目，且项目 ID 不得重复。
///
/// 校验发生在开启写事务之前：无效输入不会触碰数据库。
fn validate_copy_batch(project_ids: &[String]) -> Result<(), WorkItemError> {
    if project_ids.len() < 2 {
        return Err(WorkItemError::CopiesTooFewProjects);
    }
    let mut seen = HashSet::with_capacity(project_ids.len());
    for project_id in project_ids {
        if !seen.insert(project_id.as_str()) {
            return Err(WorkItemError::CopiesDuplicateProject);
        }
    }
    Ok(())
}

struct NormalizedUpdate {
    title: String,
    project_id: Option<String>,
    importance: Option<i64>,
    urgency: Option<i64>,
    due_date: Option<String>,
    description: Option<String>,
    work_link: Option<String>,
}

/// 在打开写事务之前规范化编辑输入。空白可选字段变成 NULL，非法评分或日期直接拒绝。
fn normalize_update(input: &WorkItemUpdate) -> Result<NormalizedUpdate, WorkItemError> {
    Ok(NormalizedUpdate {
        title: normalize_title(&input.title)?,
        project_id: blank_to_none(input.project_id.as_deref()),
        importance: normalize_score(input.importance, WorkItemError::InvalidImportance)?,
        urgency: normalize_score(input.urgency, WorkItemError::InvalidUrgency)?,
        due_date: normalize_due_date(input.due_date.as_deref())?,
        description: blank_to_none(input.description.as_deref()),
        work_link: blank_to_none(input.work_link.as_deref()),
    })
}

fn blank_to_none(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn normalize_score(
    value: Option<i64>,
    invalid: WorkItemError,
) -> Result<Option<i64>, WorkItemError> {
    match value {
        None => Ok(None),
        Some(score) if (1..=5).contains(&score) => Ok(Some(score)),
        Some(_) => Err(invalid),
    }
}

fn normalize_due_date(value: Option<&str>) -> Result<Option<String>, WorkItemError> {
    let Some(trimmed) = blank_to_none(value) else {
        return Ok(None);
    };
    match NaiveDate::parse_from_str(&trimmed, "%Y-%m-%d") {
        Ok(date) => Ok(Some(date.format("%Y-%m-%d").to_string())),
        Err(_) => Err(WorkItemError::InvalidDueDate),
    }
}

/// 把明确动作映射成事件类型和新状态。不合法的组合不写库。
fn apply_action(
    current: &str,
    action: WorkItemAction,
) -> Result<(&'static str, &'static str), WorkItemError> {
    let open = matches!(
        current,
        WORK_ITEM_STATUS_PENDING | WORK_ITEM_STATUS_NOT_STARTED | WORK_ITEM_STATUS_IN_PROGRESS
    );
    match (action, open, current) {
        (WorkItemAction::Complete, true, _) => {
            Ok((WORK_ITEM_EVENT_COMPLETED, WORK_ITEM_STATUS_COMPLETED))
        }
        (WorkItemAction::Abandon, true, _) => {
            Ok((WORK_ITEM_EVENT_ABANDONED, WORK_ITEM_STATUS_ABANDONED))
        }
        (WorkItemAction::Restore, _, WORK_ITEM_STATUS_ABANDONED) => {
            Ok((WORK_ITEM_EVENT_RESTORED, WORK_ITEM_STATUS_PENDING))
        }
        _ => Err(WorkItemError::InvalidStatusTransition),
    }
}

/// 工作事项时间戳统一使用 UTC RFC3339（毫秒精度），展示时由前端转换为业务时区。
fn now_utc() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
