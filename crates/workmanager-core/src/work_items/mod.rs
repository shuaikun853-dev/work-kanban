//! 工作事项领域模块（T1-03 / T1-04）。
//!
//! 结构：
//! - [`model`]：工作事项实体、待安排读模型、批量创建结果与标题规范化；
//! - [`repository`]：`work_items` / 创建组 / 成员关系表参数化 SQL；
//! - [`service`]：业务规则与事务边界（创建时在同一 IMMEDIATE 事务内校验项目状态；
//!   多项目批量创建一次性原子提交创建组、工作副本与成员关系）；
//! - [`error`]：稳定的工作事项错误码。
//!
//! 本模块属于 `workmanager-core`，不依赖 Tauri；数据库连接与 SQL 不会暴露给前端。
//! 创建仍只写入 `pending`。状态动作和历史由 M1-02 追加，不改创建与编辑字段。

mod error;
pub(crate) mod model;
pub(crate) mod repository;
mod service;

pub use error::WorkItemError;
pub use model::{
    CreatedWorkItemCopies, PendingWorkItem, StatusNeutralEvent, Subtask, WORK_ITEM_EVENT_ABANDONED,
    WORK_ITEM_EVENT_COMPLETED, WORK_ITEM_EVENT_PLANNED, WORK_ITEM_EVENT_PROGRESSED,
    WORK_ITEM_EVENT_RESTORED, WORK_ITEM_EVENT_STARTED, WORK_ITEM_STATUS_ABANDONED,
    WORK_ITEM_STATUS_COMPLETED, WORK_ITEM_STATUS_IN_PROGRESS, WORK_ITEM_STATUS_NOT_STARTED,
    WORK_ITEM_STATUS_PENDING, WorkItem, WorkItemAction, WorkItemHistory, WorkItemUpdate,
    participates_in_automatic_order,
};
pub use service::WorkItemService;
