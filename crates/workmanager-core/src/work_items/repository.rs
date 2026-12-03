//! `work_items` 表 SQL 访问（只允许由 Rust Core 调用）。
//!
//! 所有 SQL 均使用参数绑定；仓储层不决定事务边界，事务由
//! [`super::service::WorkItemService`] 通过 [`crate::database::Database::write_transaction`] 建立。

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::database::connection::map_sqlite_error;

use super::error::WorkItemError;
use super::model::{PendingWorkItem, Subtask, WorkItem, WorkItemHistory};

/// 工作事项表查询列顺序，必须与 [`map_work_item_row`] 一致。
const WORK_ITEM_COLUMNS: &str = "id, project_id, title, lifecycle_status, importance, urgency, \
                                 due_date, description, work_link, created_at, updated_at";

/// 在同一写事务内读取项目归档状态。
///
/// 返回：
/// - `None`：项目不存在；
/// - `Some(false)`：项目存在且未归档，允许关联；
/// - `Some(true)`：项目已归档，按 DEC-033 拒绝关联。
///
/// 该查询必须与工作事项插入处于同一个 `IMMEDIATE` 事务，防止“项目列表加载后、
/// 提交前项目被归档”的竞态只由前端过滤兜底。
pub(crate) fn project_is_archived(
    transaction: &Transaction<'_>,
    database_path: &Path,
    project_id: &str,
) -> Result<Option<bool>, WorkItemError> {
    transaction
        .query_row(
            "SELECT is_archived FROM projects WHERE id = ?1",
            params![project_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map(|value| value.map(|flag| flag != 0))
        .map_err(|error| map_error("校验工作事项关联项目", database_path, error))
}

/// 插入新工作事项。
pub(crate) fn insert(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item: &WorkItem,
) -> Result<(), WorkItemError> {
    transaction
        .execute(
            "INSERT INTO work_items (\
                 id, project_id, title, lifecycle_status, importance, urgency, \
                 due_date, description, work_link, created_at, updated_at\
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                work_item.id,
                work_item.project_id,
                work_item.title,
                work_item.lifecycle_status,
                work_item.importance,
                work_item.urgency,
                work_item.due_date,
                work_item.description,
                work_item.work_link,
                work_item.created_at,
                work_item.updated_at
            ],
        )
        .map_err(|error| map_error("创建工作事项", database_path, error))?;
    Ok(())
}

/// 按稳定工作事项 ID 查询单条记录。
pub(crate) fn find(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Option<WorkItem>, WorkItemError> {
    let sql = format!("SELECT {WORK_ITEM_COLUMNS} FROM work_items WHERE id = ?1");
    connection
        .query_row(&sql, params![work_item_id], map_work_item_row)
        .optional()
        .map_err(|error| map_error("查询工作事项", database_path, error))
}

/// 更新一项工作的可编辑字段。不改 `id`、`lifecycle_status` 或 `created_at`。
pub(crate) fn update(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item: &WorkItem,
) -> Result<(), WorkItemError> {
    let changed = transaction
        .execute(
            "UPDATE work_items SET \
                 project_id = ?2, \
                 title = ?3, \
                 importance = ?4, \
                 urgency = ?5, \
                 due_date = ?6, \
                 description = ?7, \
                 work_link = ?8, \
                 updated_at = ?9 \
             WHERE id = ?1",
            params![
                work_item.id,
                work_item.project_id,
                work_item.title,
                work_item.importance,
                work_item.urgency,
                work_item.due_date,
                work_item.description,
                work_item.work_link,
                work_item.updated_at
            ],
        )
        .map_err(|error| map_error("更新工作事项", database_path, error))?;
    if changed != 1 {
        return Err(WorkItemError::PersistenceVerificationFailed);
    }
    Ok(())
}

/// 只更新生命周期和更新时间。调用方必须已经确认旧状态，避免误改字段。
pub(crate) fn update_lifecycle(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
    old_status: &str,
    new_status: &str,
    updated_at: &str,
) -> Result<(), WorkItemError> {
    let changed = transaction
        .execute(
            "UPDATE work_items SET lifecycle_status = ?2, updated_at = ?3 \
             WHERE id = ?1 AND lifecycle_status = ?4",
            params![work_item_id, new_status, updated_at, old_status],
        )
        .map_err(|error| map_error("更新工作事项状态", database_path, error))?;
    if changed != 1 {
        return Err(WorkItemError::InvalidStatusTransition);
    }
    Ok(())
}

/// 追加一条状态历史。失败时由外层事务回滚状态更新。
pub(crate) fn insert_history(
    transaction: &Transaction<'_>,
    database_path: &Path,
    history: &WorkItemHistory,
) -> Result<(), WorkItemError> {
    transaction
        .execute(
            "INSERT INTO work_item_history (\
                 id, work_item_id, event_type, old_status, new_status, occurred_at\
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                history.id,
                history.work_item_id,
                history.event_type,
                history.old_status,
                history.new_status,
                history.occurred_at
            ],
        )
        .map_err(|error| map_error("写入工作事项状态历史", database_path, error))?;
    Ok(())
}

/// 按数据库持久化的写入顺序返回一项工作的全部状态历史。
///
/// `occurred_at` 只用于展示，不参与排序：同一毫秒内先放弃再恢复时，按时间再加
/// 随机 UUID 排序可能把恢复显示在放弃之前。
pub(crate) fn list_history(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Vec<WorkItemHistory>, WorkItemError> {
    let mut statement = connection
        .prepare(
            "SELECT id, work_item_id, event_type, old_status, new_status, occurred_at \
             FROM work_item_history \
             WHERE work_item_id = ?1 \
             ORDER BY write_order ASC",
        )
        .map_err(|error| map_error("查询工作事项状态历史", database_path, error))?;
    let rows = statement
        .query_map(params![work_item_id], map_history_row)
        .map_err(|error| map_error("读取工作事项状态历史", database_path, error))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| map_error("解析工作事项状态历史", database_path, error))
}

/// 创建组事务内读回行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreationGroupRow {
    pub source_title: String,
    pub created_at: String,
}

/// 成员关系事务内读回行（含工作事项真实 `project_id`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreationGroupMemberRow {
    pub group_id: String,
    pub work_item_id: String,
    /// 工作副本当前的项目。编辑后可以和创建时不同，也可以为空。
    pub project_id: Option<String>,
    /// 创建批次时的项目。幂等身份用这列，不用当前项目。
    pub source_project_id: Option<String>,
}

/// 插入创建组（T1-04 多项目批量创建来源记录）。
pub(crate) fn insert_creation_group(
    transaction: &Transaction<'_>,
    database_path: &Path,
    group_id: &str,
    source_title: &str,
    created_at: &str,
) -> Result<(), WorkItemError> {
    transaction
        .execute(
            "INSERT INTO work_item_creation_groups (id, source_title, created_at) \
             VALUES (?1, ?2, ?3)",
            params![group_id, source_title, created_at],
        )
        .map_err(|error| map_error("写入工作事项创建组", database_path, error))?;
    Ok(())
}

/// 插入创建组与工作副本的成员关系。
pub(crate) fn insert_creation_group_member(
    transaction: &Transaction<'_>,
    database_path: &Path,
    group_id: &str,
    work_item_id: &str,
    source_project_id: &str,
) -> Result<(), WorkItemError> {
    transaction
        .execute(
            "INSERT INTO work_item_creation_group_members \
                 (group_id, work_item_id, source_project_id) \
             VALUES (?1, ?2, ?3)",
            params![group_id, work_item_id, source_project_id],
        )
        .map_err(|error| map_error("写入工作事项创建组成员关系", database_path, error))?;
    Ok(())
}

/// 在写事务内按 ID 读回创建组，用于提交前的持久化验证。
pub(crate) fn find_creation_group(
    transaction: &Transaction<'_>,
    database_path: &Path,
    group_id: &str,
) -> Result<Option<CreationGroupRow>, WorkItemError> {
    transaction
        .query_row(
            "SELECT source_title, created_at FROM work_item_creation_groups WHERE id = ?1",
            params![group_id],
            |row| {
                Ok(CreationGroupRow {
                    source_title: row.get(0)?,
                    created_at: row.get(1)?,
                })
            },
        )
        .optional()
        .map_err(|error| map_error("读回工作事项创建组", database_path, error))
}

/// 在写事务内读回创建组全部成员关系，并 JOIN 工作副本取真实 `project_id`。
pub(crate) fn list_creation_group_members(
    transaction: &Transaction<'_>,
    database_path: &Path,
    group_id: &str,
) -> Result<Vec<CreationGroupMemberRow>, WorkItemError> {
    let mut statement = transaction
        .prepare(
            "SELECT m.group_id, m.work_item_id, w.project_id, m.source_project_id \
             FROM work_item_creation_group_members m \
             JOIN work_items w ON w.id = m.work_item_id \
             WHERE m.group_id = ?1 \
             ORDER BY m.work_item_id",
        )
        .map_err(|error| map_error("准备读回创建组成员关系", database_path, error))?;
    let rows = statement
        .query_map(params![group_id], |row| {
            Ok(CreationGroupMemberRow {
                group_id: row.get(0)?,
                work_item_id: row.get(1)?,
                project_id: row.get(2)?,
                source_project_id: row.get(3)?,
            })
        })
        .map_err(|error| map_error("读回创建组成员关系", database_path, error))?;

    let mut members = Vec::new();
    for row in rows {
        members.push(row.map_err(|error| map_error("解析创建组成员关系", database_path, error))?);
    }
    Ok(members)
}

/// 在写事务内统计创建组成员关系行数（不 JOIN），用于与 JOIN 读回结果交叉校验。
pub(crate) fn count_creation_group_members(
    transaction: &Transaction<'_>,
    database_path: &Path,
    group_id: &str,
) -> Result<i64, WorkItemError> {
    transaction
        .query_row(
            "SELECT COUNT(*) FROM work_item_creation_group_members WHERE group_id = ?1",
            params![group_id],
            |row| row.get(0),
        )
        .map_err(|error| map_error("统计工作事项创建组成员关系", database_path, error))
}

/// 按生命周期状态查询工作事项：有/无项目均返回，项目归档后历史关联继续展示。
///
/// 排序固定为创建时间倒序、稳定 ID 次级键；T1-03 不实现手动排序或优先级排序。
pub(crate) fn list_by_lifecycle_status(
    connection: &Connection,
    database_path: &Path,
    lifecycle_status: &str,
) -> Result<Vec<PendingWorkItem>, WorkItemError> {
    let mut statement = connection
        .prepare(
            "SELECT w.id, w.project_id, p.name, p.is_archived, w.title, \
                    w.lifecycle_status, w.created_at, w.updated_at \
             FROM work_items w \
             LEFT JOIN projects p ON p.id = w.project_id \
             WHERE w.lifecycle_status = ?1 \
             ORDER BY w.created_at DESC, w.id DESC",
        )
        .map_err(|error| map_error("查询工作事项列表", database_path, error))?;

    let mut rows = statement
        .query_map(params![lifecycle_status], map_pending_work_item_row)
        .map_err(|error| map_error("读取工作事项列表", database_path, error))?;

    let mut work_items = Vec::new();
    for row in rows.by_ref() {
        work_items.push(row.map_err(|error| map_error("解析工作事项记录", database_path, error))?);
    }
    Ok(work_items)
}

/// 子任务查询列顺序，必须与 [`map_subtask_row`] 一致。`sort_order` 只在数据库内部排序，
/// 不进入 DTO。
const SUBTASK_COLUMNS: &str = "id, work_item_id, title, is_completed";

/// 按父事项和子任务两个稳定 ID 查询一条子任务。
pub(crate) fn find_subtask(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
    subtask_id: &str,
) -> Result<Option<Subtask>, WorkItemError> {
    let sql = format!("SELECT {SUBTASK_COLUMNS} FROM subtasks WHERE work_item_id = ?1 AND id = ?2");
    connection
        .query_row(&sql, params![work_item_id, subtask_id], map_subtask_row)
        .optional()
        .map_err(|error| map_error("查询子任务", database_path, error))
}

/// 按新增顺序返回一项工作的全部子任务。
pub(crate) fn list_subtasks(
    connection: &Connection,
    database_path: &Path,
    work_item_id: &str,
) -> Result<Vec<Subtask>, WorkItemError> {
    let sql = format!(
        "SELECT {SUBTASK_COLUMNS} FROM subtasks \
         WHERE work_item_id = ?1 ORDER BY sort_order ASC, id ASC"
    );
    let mut statement = connection
        .prepare(&sql)
        .map_err(|error| map_error("查询子任务清单", database_path, error))?;
    let rows = statement
        .query_map(params![work_item_id], map_subtask_row)
        .map_err(|error| map_error("读取子任务清单", database_path, error))?;

    let mut subtasks = Vec::new();
    for row in rows {
        subtasks.push(row.map_err(|error| map_error("解析子任务", database_path, error))?);
    }
    Ok(subtasks)
}

/// 写事务内的追加排序号：当前最大值 + 1；清单为空时从 1 开始。
pub(crate) fn next_subtask_sort_order(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
) -> Result<i64, WorkItemError> {
    transaction
        .query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM subtasks WHERE work_item_id = ?1",
            params![work_item_id],
            |row| row.get(0),
        )
        .map_err(|error| map_error("计算子任务顺序", database_path, error))
}

/// 插入子任务。调用方必须在同一写事务里完成父事项存在性检查并取得 `sort_order`。
pub(crate) fn insert_subtask(
    transaction: &Transaction<'_>,
    database_path: &Path,
    subtask: &Subtask,
    sort_order: i64,
) -> Result<(), WorkItemError> {
    transaction
        .execute(
            "INSERT INTO subtasks (id, work_item_id, title, is_completed, sort_order) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                subtask.id,
                subtask.work_item_id,
                subtask.title,
                subtask.is_completed,
                sort_order
            ],
        )
        .map_err(|error| map_error("新增子任务", database_path, error))?;
    Ok(())
}

/// 只更新勾选状态。返回受影响行数，由调用方区分“不存在”和成功。
///
/// 父事项 ID 和子任务 ID 同时参与匹配：写事务内没有同时匹配的记录就不写。
pub(crate) fn update_subtask_completed(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
    subtask_id: &str,
    completed: bool,
) -> Result<usize, WorkItemError> {
    transaction
        .execute(
            "UPDATE subtasks SET is_completed = ?3 WHERE work_item_id = ?1 AND id = ?2",
            params![work_item_id, subtask_id, completed],
        )
        .map_err(|error| map_error("更新子任务完成状态", database_path, error))
}

/// 删除一条子任务。返回受影响行数，由调用方区分“不存在”和成功。
pub(crate) fn delete_subtask(
    transaction: &Transaction<'_>,
    database_path: &Path,
    work_item_id: &str,
    subtask_id: &str,
) -> Result<usize, WorkItemError> {
    transaction
        .execute(
            "DELETE FROM subtasks WHERE work_item_id = ?1 AND id = ?2",
            params![work_item_id, subtask_id],
        )
        .map_err(|error| map_error("删除子任务", database_path, error))
}

fn map_subtask_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Subtask> {
    let completed: i64 = row.get(3)?;
    Ok(Subtask {
        id: row.get(0)?,
        work_item_id: row.get(1)?,
        title: row.get(2)?,
        is_completed: completed != 0,
    })
}

fn map_history_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkItemHistory> {
    Ok(WorkItemHistory {
        id: row.get(0)?,
        work_item_id: row.get(1)?,
        event_type: row.get(2)?,
        old_status: row.get(3)?,
        new_status: row.get(4)?,
        occurred_at: row.get(5)?,
    })
}

fn map_work_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkItem> {
    Ok(WorkItem {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        lifecycle_status: row.get(3)?,
        importance: row.get(4)?,
        urgency: row.get(5)?,
        due_date: row.get(6)?,
        description: row.get(7)?,
        work_link: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn map_pending_work_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PendingWorkItem> {
    let project_archive_flag: Option<i64> = row.get(3)?;
    Ok(PendingWorkItem {
        id: row.get(0)?,
        project_id: row.get(1)?,
        project_name: row.get(2)?,
        // LEFT JOIN：未归属项目时 is_archived 为 NULL，统一映射为 false。
        project_is_archived: project_archive_flag.map(|flag| flag != 0).unwrap_or(false),
        title: row.get(4)?,
        lifecycle_status: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn map_error(context: &'static str, database_path: &Path, error: rusqlite::Error) -> WorkItemError {
    WorkItemError::Database(map_sqlite_error(context, database_path, error))
}
