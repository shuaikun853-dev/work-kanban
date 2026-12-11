//! Tauri 应用状态：便携路径 + 单连接数据库（`Mutex` 串行化访问，TD 6.2）。
//!
//! 数据库健康检查执行完整 `PRAGMA integrity_check`，属于耗时阻塞操作；
//! 命令层通过 `spawn_blocking` 在阻塞线程池执行，不占用 UI/主线程（审计 P2）。
//! 这里只暴露“可跨线程克隆的上下文”，不向前端暴露 SQLite 连接。
//!
//! T1-02 新增项目上下文：命令层只通过 [`ProjectService`] 调用项目业务规则，
//! Tauri 适配层不包含项目业务判断，也不向前端暴露 SQL。
//!
//! T1-03 新增工作事项上下文：命令层只通过 [`WorkItemService`] 调用工作事项业务规则；
//! 标题校验、项目归档校验（DEC-033）与事务边界都在 Rust Core 中。

use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use workmanager_core::{
    AppSettings, Attachment, AttachmentError, AttachmentService, BackupList, BackupService,
    CalendarDay, CalendarMonth, CleanupPreview, CleanupResult, CreatedWorkItemCopies, DailyReport,
    DailyReviewService, DailyWorkError, DailyWorkService, Database, DatabaseError, DatabaseHealth,
    HistoryQuery, HistoryResult, HistoryWorkItem, MaintenanceError, PendingWorkItem, PeriodReport,
    PortablePaths, Project, ProjectError, ProjectService, ReminderMode, ReminderTick, ReportError,
    ReportsService, RestoreResult, RetentionService, ReviewError, ReviewSnapshot, SettingsError,
    SettingsService, Subtask, WorkItem, WorkItemAction, WorkItemError, WorkItemHistory,
    WorkItemService, WorkItemUpdate, WorkLog, WorkLogDraft, WorkspaceSnapshot,
};

use crate::APP_NAME;

/// 数据库健康检查命令响应。
///
/// 只包含运行时诊断信息（应用版本、便携路径、数据库状态）；
/// 不包含任何工作内容、客户信息、SQL 或用户数据。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseHealthResponse {
    pub app_name: &'static str,
    pub app_version: String,
    pub runtime_mode: String,
    pub data_root: String,
    pub database_path: String,
    pub webview2_data_dir: String,
    pub database: DatabaseHealth,
}

pub struct AppState {
    paths: Arc<PortablePaths>,
    database: Arc<Mutex<Option<Database>>>,
}

impl AppState {
    pub fn new(paths: PortablePaths, database: Database) -> Self {
        Self {
            paths: Arc::new(paths),
            database: Arc::new(Mutex::new(Some(database))),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的健康检查上下文。
    pub fn health_context(&self) -> DatabaseHealthContext {
        DatabaseHealthContext {
            paths: Arc::clone(&self.paths),
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的项目命令上下文。
    pub fn project_context(&self) -> ProjectContext {
        ProjectContext {
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的工作事项命令上下文。
    pub fn work_item_context(&self) -> WorkItemContext {
        WorkItemContext {
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的每日工作管理命令上下文。
    pub fn daily_work_context(&self) -> DailyWorkContext {
        DailyWorkContext {
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务或后台提醒线程中的 M3 上下文。
    pub fn review_context(&self) -> ReviewContext {
        ReviewContext {
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的 M4 历史与报表上下文。
    pub fn report_context(&self) -> ReportContext {
        ReportContext {
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的 M5 附件命令上下文。
    pub fn attachment_context(&self) -> AttachmentContext {
        AttachmentContext {
            database: Arc::clone(&self.database),
        }
    }

    /// 创建可移动到 `spawn_blocking` 任务中的 M5 清理与备份上下文。
    pub fn maintenance_context(&self) -> MaintenanceContext {
        MaintenanceContext {
            paths: Arc::clone(&self.paths),
            database: Arc::clone(&self.database),
        }
    }

    /// 应用正常退出时显式关闭 SQLite 连接。
    ///
    /// 关闭最后一个连接时 SQLite 会执行 WAL checkpoint 并删除 `-wal`/`-shm`
    /// 附属文件，避免残留未被 checkpoint 的 WAL 内容（虽然重启时 SQLite 也能
    /// 恢复，但显式关闭更容易审计且不留下多余文件）。
    ///
    /// 仅处理正常退出事件；进程被强制结束（任务管理器、断电）时无法执行，
    /// 此时依赖 SQLite WAL 的崩溃恢复能力，启动时仍会执行完整性检查。
    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.database.lock() {
            if let Some(database) = guard.take() {
                drop(database);
            }
        }
    }
}

/// 健康检查的线程安全上下文（`Send + 'static`，供 `spawn_blocking` 使用）。
#[derive(Clone)]
pub struct DatabaseHealthContext {
    paths: Arc<PortablePaths>,
    database: Arc<Mutex<Option<Database>>>,
}

impl DatabaseHealthContext {
    /// 同步执行健康检查；只应在阻塞线程池中调用。
    ///
    /// 锁中毒说明此前有数据库操作 panic；此处返回结构化错误，而不是继续使用可能
    /// 不一致的连接。应用退出后连接已被关闭，此时返回明确错误。
    pub fn run_health_check(&self) -> Result<DatabaseHealthResponse, DatabaseError> {
        let guard = self.database.lock().map_err(|_| DatabaseError::Sqlite {
            context: "数据库连接互斥锁",
            detail: "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager".to_string(),
        })?;
        let database = guard.as_ref().ok_or_else(|| DatabaseError::Sqlite {
            context: "数据库连接状态",
            detail: "数据库连接已关闭（应用正在退出），无法读取健康状态".to_string(),
        })?;
        let health = database.health_report()?;

        Ok(DatabaseHealthResponse {
            app_name: APP_NAME,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            runtime_mode: self.paths.mode.as_str().to_string(),
            data_root: self.paths.data_root.display().to_string(),
            database_path: self.paths.database_file.display().to_string(),
            webview2_data_dir: self.paths.webview2_dir.display().to_string(),
            database: health,
        })
    }
}

/// 项目命令的线程安全上下文（`Send + 'static`，供 `spawn_blocking` 使用）。
///
/// 命令层只能调用本上下文暴露的项目业务方法；不返回 SQLite 连接、不执行任意 SQL。
#[derive(Clone)]
pub struct ProjectContext {
    database: Arc<Mutex<Option<Database>>>,
}

impl ProjectContext {
    /// 查询项目列表（只读连接；未归档在前）。
    pub fn list_projects(&self) -> Result<Vec<Project>, ProjectError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| database_closed_error("查询项目列表"))?;
        ProjectService::list(database)
    }

    /// 创建项目。
    pub fn create_project(&self, name: &str) -> Result<Project, ProjectError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| database_closed_error("创建项目"))?;
        ProjectService::create(database, name)
    }

    /// 编辑项目名称。
    pub fn update_project(&self, project_id: &str, name: &str) -> Result<Project, ProjectError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| database_closed_error("编辑项目"))?;
        ProjectService::update(database, project_id, name)
    }

    /// 归档项目（非破坏性标记）。
    pub fn archive_project(&self, project_id: &str) -> Result<Project, ProjectError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| database_closed_error("归档项目"))?;
        ProjectService::archive(database, project_id)
    }

    fn lock_database(&self) -> Result<std::sync::MutexGuard<'_, Option<Database>>, ProjectError> {
        self.database.lock().map_err(|_| {
            database_unavailable_error(
                "数据库连接互斥锁",
                "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager",
            )
        })
    }
}

fn database_closed_error(context: &'static str) -> ProjectError {
    database_unavailable_error(
        context,
        "数据库连接已关闭（应用正在退出），无法处理项目请求",
    )
}

fn database_unavailable_error(context: &'static str, detail: &str) -> ProjectError {
    ProjectError::Database(DatabaseError::Sqlite {
        context,
        detail: detail.to_string(),
    })
}

/// 工作事项命令的线程安全上下文（`Send + 'static`，供 `spawn_blocking` 使用）。
///
/// 命令层只能调用本上下文暴露的业务方法；不返回 SQLite 连接、不执行任意 SQL。
#[derive(Clone)]
pub struct WorkItemContext {
    database: Arc<Mutex<Option<Database>>>,
}

impl WorkItemContext {
    /// 创建工作事项（标题校验与项目归档校验在 Rust Core 事务内完成）。
    pub fn create_work_item(
        &self,
        title: &str,
        project_id: Option<&str>,
    ) -> Result<WorkItem, WorkItemError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("创建工作事项"))?;
        WorkItemService::create(database, title, project_id)
    }

    /// 按稳定 ID 读取一项工作的完整字段。
    pub fn get_work_item(&self, work_item_id: &str) -> Result<WorkItem, WorkItemError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| work_item_database_closed_error("查询工作事项"))?;
        WorkItemService::get(database, work_item_id)
    }

    /// 保存一项已有工作的可编辑字段。
    pub fn update_work_item(
        &self,
        work_item_id: &str,
        input: &WorkItemUpdate,
    ) -> Result<WorkItem, WorkItemError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("更新工作事项"))?;
        WorkItemService::update(database, work_item_id, input)
    }

    /// 查询待安排工作事项（只读连接）。
    pub fn list_pending_work_items(&self) -> Result<Vec<PendingWorkItem>, WorkItemError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| work_item_database_closed_error("查询待安排工作列表"))?;
        WorkItemService::list_pending(database)
    }

    /// 为多个项目批量创建独立工作副本（整批原子提交在 Rust Core 事务内完成）。
    ///
    /// `request_id` 是客户端为一次逻辑创建操作生成的规范 UUID；Rust Core 在真实写事务内
    /// 以它识别幂等重试并返回既有批次。
    pub fn create_work_item_copies(
        &self,
        request_id: &str,
        title: &str,
        project_ids: &[String],
    ) -> Result<CreatedWorkItemCopies, WorkItemError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("批量创建工作事项副本"))?;
        WorkItemService::create_copies(database, request_id, title, project_ids)
    }

    /// 用户明确完成、放弃或恢复。非法动作在进入写事务前拒绝。
    pub fn transition_work_item(
        &self,
        work_item_id: &str,
        action: &str,
    ) -> Result<WorkItem, WorkItemError> {
        let action = WorkItemAction::parse(action)?;
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("变更工作事项状态"))?;
        WorkItemService::transition(database, work_item_id, action)
    }

    /// 读取一项工作的状态历史。事项不存在时由 Core 返回未找到。
    pub fn list_work_item_history(
        &self,
        work_item_id: &str,
    ) -> Result<Vec<WorkItemHistory>, WorkItemError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| work_item_database_closed_error("查询工作事项状态历史"))?;
        WorkItemService::list_history(database, work_item_id)
    }

    /// 按状态读取工作事项，供界面找到离开待安排的记录。状态非法时由 Core 拒绝。
    pub fn list_work_items_by_status(
        &self,
        lifecycle_status: &str,
    ) -> Result<Vec<PendingWorkItem>, WorkItemError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| work_item_database_closed_error("按状态查询工作事项"))?;
        WorkItemService::list_by_status(database, lifecycle_status)
    }

    /// 读取一项工作的子任务清单。顺序由 Rust Core 决定。
    pub fn list_subtasks(&self, work_item_id: &str) -> Result<Vec<Subtask>, WorkItemError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| work_item_database_closed_error("查询子任务清单"))?;
        WorkItemService::list_subtasks(database, work_item_id)
    }

    /// 为一项工作追加子任务。
    pub fn create_subtask(
        &self,
        work_item_id: &str,
        title: &str,
    ) -> Result<Subtask, WorkItemError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("新增子任务"))?;
        WorkItemService::create_subtask(database, work_item_id, title)
    }

    /// 勾选或取消勾选一条子任务；同时核对父事项 ID，不改变父事项状态。
    pub fn set_subtask_completed(
        &self,
        work_item_id: &str,
        subtask_id: &str,
        completed: bool,
    ) -> Result<Subtask, WorkItemError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("变更子任务完成状态"))?;
        WorkItemService::set_subtask_completed(database, work_item_id, subtask_id, completed)
    }

    /// 删除一条子任务；同时核对父事项 ID。
    pub fn delete_subtask(
        &self,
        work_item_id: &str,
        subtask_id: &str,
    ) -> Result<(), WorkItemError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| work_item_database_closed_error("删除子任务"))?;
        WorkItemService::delete_subtask(database, work_item_id, subtask_id)
    }

    fn lock_database(&self) -> Result<std::sync::MutexGuard<'_, Option<Database>>, WorkItemError> {
        self.database.lock().map_err(|_| {
            work_item_database_error(
                "数据库连接互斥锁",
                "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager",
            )
        })
    }
}

fn work_item_database_closed_error(context: &'static str) -> WorkItemError {
    work_item_database_error(
        context,
        "数据库连接已关闭（应用正在退出），无法处理工作事项请求",
    )
}

fn work_item_database_error(context: &'static str, detail: &str) -> WorkItemError {
    WorkItemError::Database(DatabaseError::Sqlite {
        context,
        detail: detail.to_string(),
    })
}

/// 每日工作管理命令的线程安全上下文（`Send + 'static`，供 `spawn_blocking` 使用）。
///
/// 命令层只能调用本上下文暴露的 M2 业务方法；不返回 SQLite 连接、不执行任意 SQL。
#[derive(Clone)]
pub struct DailyWorkContext {
    database: Arc<Mutex<Option<Database>>>,
}

impl DailyWorkContext {
    /// 四个页面共用的权威快照。
    pub fn snapshot(&self) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| daily_work_database_closed_error("读取工作台快照"))?;
        DailyWorkService::snapshot(database)
    }

    /// 安排一项工作到某个工作日期。
    pub fn plan_work_item(
        &self,
        work_item_id: &str,
        work_date: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("安排工作日期"))?;
        DailyWorkService::plan_work_item(database, work_item_id, work_date)
    }

    /// 保存某个日期的计划顺序。
    pub fn reorder_daily_plan(
        &self,
        work_date: &str,
        item_ids: &[String],
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("调整每日计划顺序"))?;
        DailyWorkService::reorder_daily_plan(database, work_date, item_ids)
    }

    /// 手动置顶。
    pub fn pin_work_item(&self, work_item_id: &str) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("置顶工作"))?;
        DailyWorkService::pin_work_item(database, work_item_id)
    }

    /// 取消置顶。
    pub fn unpin_work_item(&self, work_item_id: &str) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("取消置顶"))?;
        DailyWorkService::unpin_work_item(database, work_item_id)
    }

    /// 保存置顶顺序。
    pub fn reorder_pinned_work_items(
        &self,
        ids: &[String],
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("调整置顶顺序"))?;
        DailyWorkService::reorder_pinned_work_items(database, ids)
    }

    /// 开始或切换当前工作。
    pub fn set_focus_work_item(
        &self,
        work_item_id: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("设置当前工作"))?;
        DailyWorkService::set_focus_work_item(database, work_item_id)
    }

    /// 暂时跳过当前工作；`work_item_id` 是点击时看到的当前工作 ID，事务内核验后才跳过。
    pub fn skip_focus_work_item(
        &self,
        work_item_id: &str,
    ) -> Result<WorkspaceSnapshot, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("暂时跳过当前工作"))?;
        DailyWorkService::skip_focus_work_item(database, work_item_id)
    }

    /// 追加工作进度记录。
    pub fn append_work_log(&self, draft: &WorkLogDraft) -> Result<WorkLog, DailyWorkError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| daily_work_database_closed_error("追加工作进度"))?;
        DailyWorkService::append_work_log(database, draft)
    }

    /// 读取一项工作的全部进度记录。
    pub fn list_work_logs(&self, work_item_id: &str) -> Result<Vec<WorkLog>, DailyWorkError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| daily_work_database_closed_error("读取工作进度记录"))?;
        DailyWorkService::list_work_logs(database, work_item_id)
    }

    fn lock_database(&self) -> Result<std::sync::MutexGuard<'_, Option<Database>>, DailyWorkError> {
        self.database.lock().map_err(|_| {
            daily_work_database_error(
                "数据库连接互斥锁",
                "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager",
            )
        })
    }
}

fn daily_work_database_closed_error(context: &'static str) -> DailyWorkError {
    daily_work_database_error(
        context,
        "数据库连接已关闭（应用正在退出），无法处理每日工作请求",
    )
}

fn daily_work_database_error(context: &'static str, detail: &str) -> DailyWorkError {
    DailyWorkError::Database(DatabaseError::Sqlite {
        context,
        detail: detail.to_string(),
    })
}

/// M3 复盘、到岗、工作日历与提醒的命令/后台线程上下文。
///
/// 与 M2 共用同一把数据库锁，保证所有命令与提醒线程串行访问同一个 SQLite 连接。
#[derive(Clone)]
pub struct ReviewContext {
    database: Arc<Mutex<Option<Database>>>,
}

impl ReviewContext {
    /// 工作总览/复盘页快照。
    pub fn snapshot(&self) -> Result<ReviewSnapshot, ReviewError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| review_database_closed_error("读取复盘快照"))?;
        DailyReviewService::snapshot(database)
    }

    /// 按指定业务日期读取快照（仅测试/调度注入使用）。
    #[allow(dead_code)]
    pub fn snapshot_as_of(&self, today: NaiveDate) -> Result<ReviewSnapshot, ReviewError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| review_database_closed_error("读取复盘快照"))?;
        DailyReviewService::snapshot_as_of(database, today)
    }

    /// 启动/提醒线程：自动创建上个工作日待复盘。
    #[allow(dead_code)]
    pub fn ensure_due_review(&self) -> Result<bool, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("创建待复盘"))?;
        DailyReviewService::ensure_due_review(database)
    }

    /// 开始或继续复盘。
    pub fn start_review(&self, work_date: &str) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("开始复盘"))?;
        DailyReviewService::start_review(database, work_date)
    }

    /// 保存逐项结果。
    pub fn confirm_item(
        &self,
        review_item_id: &str,
        result: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("保存复盘结果"))?;
        DailyReviewService::confirm_item(database, review_item_id, result)
    }

    /// 补录计划外工作。
    pub fn add_unplanned_item(
        &self,
        work_date: &str,
        title: &str,
        project_id: Option<&str>,
        what_done: &str,
        result: &str,
    ) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("补录计划外工作"))?;
        DailyReviewService::add_unplanned_item(
            database, work_date, title, project_id, what_done, result,
        )
    }

    /// 完成复盘。
    pub fn complete_review(&self, work_date: &str) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("完成复盘"))?;
        DailyReviewService::complete_review(database, work_date)
    }

    /// 昨天没有工作。
    pub fn confirm_no_work(&self, work_date: &str) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("确认昨天没有工作"))?;
        DailyReviewService::confirm_no_work(database, work_date)
    }

    /// 整日跳过复盘。
    pub fn skip_review(&self, work_date: &str) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("跳过复盘"))?;
        DailyReviewService::skip_review(database, work_date)
    }

    /// 我已到工位。
    pub fn record_arrival(&self) -> Result<ReviewSnapshot, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("记录到岗"))?;
        DailyReviewService::record_arrival(database)
    }

    /// 后台提醒检查。
    pub fn reminder_tick(
        &self,
        now: DateTime<Utc>,
        mode: ReminderMode,
    ) -> Result<ReminderTick, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("提醒检查"))?;
        DailyReviewService::reminder_tick(database, now, mode)
    }

    /// 读取业务设置。
    pub fn settings(&self) -> Result<AppSettings, SettingsError> {
        let guard = self.lock_database_settings()?;
        let database = guard.as_ref().ok_or_else(|| {
            SettingsError::Database(DatabaseError::Sqlite {
                context: "读取应用设置",
                detail: "数据库连接已关闭（应用正在退出）".to_string(),
            })
        })?;
        SettingsService::load(database)
    }

    /// 读取（必要时生成）本安装的稳定标识，用于开机启动项归属校验。
    pub fn installation_id(&self) -> Result<String, SettingsError> {
        let mut guard = self.lock_database_settings()?;
        let database = guard.as_mut().ok_or_else(|| {
            SettingsError::Database(DatabaseError::Sqlite {
                context: "读取安装标识",
                detail: "数据库连接已关闭（应用正在退出）".to_string(),
            })
        })?;
        SettingsService::ensure_installation_id(database)
    }

    /// 保存/清除上班时间。
    pub fn set_work_start_time(&self, time: Option<&str>) -> Result<AppSettings, SettingsError> {
        let mut guard = self.lock_database_settings()?;
        let database = guard.as_mut().ok_or_else(|| {
            SettingsError::Database(DatabaseError::Sqlite {
                context: "保存上班时间",
                detail: "数据库连接已关闭（应用正在退出）".to_string(),
            })
        })?;
        SettingsService::set_work_start_time(database, time)
    }

    /// 保存 Toast 授权状态。
    pub fn set_toast_enabled(&self, enabled: bool) -> Result<AppSettings, SettingsError> {
        let mut guard = self.lock_database_settings()?;
        let database = guard.as_mut().ok_or_else(|| {
            SettingsError::Database(DatabaseError::Sqlite {
                context: "保存 Toast 设置",
                detail: "数据库连接已关闭（应用正在退出）".to_string(),
            })
        })?;
        SettingsService::set_toast_enabled(database, enabled)
    }

    /// 读取月度工作日历。
    pub fn calendar_month(&self, year: i32, month: u32) -> Result<CalendarMonth, ReviewError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| review_database_closed_error("读取工作日历"))?;
        workmanager_core::CalendarService::month(database, year, month).map_err(ReviewError::from)
    }

    /// 保存手动覆盖。
    pub fn set_calendar_override(
        &self,
        date: &str,
        day_type: &str,
        note: Option<&str>,
    ) -> Result<CalendarDay, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("保存工作日历覆盖"))?;
        workmanager_core::CalendarService::set_override(database, date, day_type, note)
            .map_err(ReviewError::from)
    }

    /// 清除手动覆盖。
    pub fn clear_calendar_override(&self, date: &str) -> Result<CalendarDay, ReviewError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| review_database_closed_error("清除工作日历覆盖"))?;
        workmanager_core::CalendarService::clear_override(database, date).map_err(ReviewError::from)
    }

    fn lock_database(&self) -> Result<std::sync::MutexGuard<'_, Option<Database>>, ReviewError> {
        self.database.lock().map_err(|_| {
            ReviewError::Database(DatabaseError::Sqlite {
                context: "数据库连接互斥锁",
                detail: "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager"
                    .to_string(),
            })
        })
    }

    fn lock_database_settings(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, Option<Database>>, SettingsError> {
        self.database.lock().map_err(|_| {
            SettingsError::Database(DatabaseError::Sqlite {
                context: "数据库连接互斥锁",
                detail: "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager"
                    .to_string(),
            })
        })
    }
}

fn review_database_closed_error(context: &'static str) -> ReviewError {
    ReviewError::Database(DatabaseError::Sqlite {
        context,
        detail: "数据库连接已关闭（应用正在退出），无法处理复盘请求".to_string(),
    })
}

/// M4 历史查询与报表的命令上下文。
///
/// 与 M2/M3 共用同一把数据库锁，保证日报补齐和查询串行访问同一个 SQLite 连接。
#[derive(Clone)]
pub struct ReportContext {
    database: Arc<Mutex<Option<Database>>>,
}

impl ReportContext {
    /// 读取（必要时生成）某工作日日报。
    pub fn daily(&self, work_date: &str) -> Result<DailyReport, ReportError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| report_database_closed_error("读取日报"))?;
        ReportsService::daily(database, work_date)
    }

    /// 读取自然周或自然月报告。
    pub fn period(&self, period: &str, anchor_date: &str) -> Result<PeriodReport, ReportError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| report_database_closed_error("读取周报或月报"))?;
        ReportsService::period(database, period, anchor_date)
    }

    /// 历史查询（按事项、项目、日期、状态）。
    pub fn history(&self, query: &HistoryQuery) -> Result<HistoryResult, ReportError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| report_database_closed_error("查询历史记录"))?;
        ReportsService::history(database, query)
    }

    /// 历史筛选的工作事项选项。
    pub fn history_work_items(&self) -> Result<Vec<HistoryWorkItem>, ReportError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| report_database_closed_error("读取历史筛选项"))?;
        ReportsService::history_work_items(database)
    }

    fn lock_database(&self) -> Result<std::sync::MutexGuard<'_, Option<Database>>, ReportError> {
        self.database.lock().map_err(|_| {
            ReportError::Database(DatabaseError::Sqlite {
                context: "数据库连接互斥锁",
                detail: "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager"
                    .to_string(),
            })
        })
    }
}

fn report_database_closed_error(context: &'static str) -> ReportError {
    ReportError::Database(DatabaseError::Sqlite {
        context,
        detail: "数据库连接已关闭（应用正在退出），无法处理历史与报表请求".to_string(),
    })
}
#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use workmanager_core::{Database, LATEST_SCHEMA_VERSION, PortablePaths, RuntimeMode};

    fn unique_test_data_root() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::path::PathBuf::from(format!(
            r"D:\WorkManager-test-data\src-tauri-async-health-{}-{nanos}",
            std::process::id()
        ))
    }

    fn assert_send<T: Send>(_: &T) {}

    /// 审计 P2：健康检查必须能在 Tauri 阻塞线程池执行，且 IPC DTO 契约保持不变。
    #[test]
    fn health_check_runs_on_blocking_pool_and_returns_unchanged_contract() {
        let data_root = unique_test_data_root();
        std::fs::create_dir_all(&data_root).expect("create D-drive test data root");
        let exe_path = data_root.join("WorkManager.exe");
        let paths = PortablePaths::resolve(RuntimeMode::DebugTest, &exe_path, Some(&data_root))
            .expect("resolve test portable paths");
        paths.ensure_directories().expect("ensure portable layout");
        let database = Database::initialize(&paths).expect("initialize database");

        let state = AppState::new(paths.clone(), database);
        let context = state.health_context();
        assert_send(&context);

        // 真实使用 Tauri async runtime 的 spawn_blocking，验证线程安全上下文与 DTO。
        let join_handle = tauri::async_runtime::spawn_blocking(move || context.run_health_check());
        let response = tauri::async_runtime::block_on(join_handle)
            .expect("blocking task must join")
            .expect("health check must succeed");

        assert_eq!(response.app_name, "WorkManager");
        assert_eq!(response.app_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(response.runtime_mode, "debug-test");
        assert_eq!(response.database.status, "ok");
        assert_eq!(response.database.schema_version, LATEST_SCHEMA_VERSION);
        assert_eq!(response.database.journal_mode, "wal");
        assert!(response.database.foreign_keys);
        assert_eq!(response.database.busy_timeout_ms, 5000);
        assert_eq!(
            response.database_path,
            paths.database_file.display().to_string()
        );
        assert_eq!(
            response.database.database_path,
            paths.database_file.display().to_string()
        );

        // 正常退出关闭连接后，只清理本测试创建的 D 盘隔离目录。
        state.shutdown();
        let _ = std::fs::remove_dir_all(&data_root);
    }

    /// T1-02：项目命令上下文必须通过 Rust Core 完成真实 CRUD，
    /// 且错误以稳定错误码返回；不向命令层泄露 SQLite 连接。
    #[test]
    fn project_context_runs_real_project_lifecycle_against_database() {
        let data_root = unique_test_data_root();
        std::fs::create_dir_all(&data_root).expect("create D-drive test data root");
        let exe_path = data_root.join("WorkManager.exe");
        let paths = PortablePaths::resolve(RuntimeMode::DebugTest, &exe_path, Some(&data_root))
            .expect("resolve test portable paths");
        paths.ensure_directories().expect("ensure portable layout");
        let database = Database::initialize(&paths).expect("initialize database");

        let state = AppState::new(paths.clone(), database);
        let context = state.project_context();
        assert_send(&context);

        assert!(
            context
                .list_projects()
                .expect("empty project list")
                .is_empty(),
            "新数据库不应包含项目"
        );

        let created = context
            .create_project("  虚构 IPC 项目  ")
            .expect("create project via context");
        assert_eq!(created.name, "虚构 IPC 项目");
        assert!(!created.is_archived);

        let listed = context.list_projects().expect("list projects via context");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, created.id);

        let updated = context
            .update_project(&created.id, "虚构 IPC 项目（编辑）")
            .expect("update project via context");
        assert_eq!(updated.name, "虚构 IPC 项目（编辑）");

        let archived = context
            .archive_project(&created.id)
            .expect("archive project via context");
        assert!(archived.is_archived);
        assert_eq!(
            context.list_projects().expect("list after archive").len(),
            1,
            "归档不得删除项目记录"
        );

        let error = context
            .update_project(&created.id, "不应成功")
            .expect_err("已归档项目必须拒绝编辑");
        assert_eq!(error.code(), "project-archived");

        let error = context.create_project("   ").expect_err("空白名称必须失败");
        assert_eq!(error.code(), "project-name-empty");

        // 应用退出关闭连接后，项目命令必须返回结构化错误而不是 panic。
        state.shutdown();
        let error = context
            .list_projects()
            .expect_err("数据库关闭后必须返回结构化错误");
        assert_eq!(error.code(), "database-sqlite-error");

        let _ = std::fs::remove_dir_all(&data_root);
    }

    /// T1-03：工作事项命令上下文必须通过 Rust Core 完成真实创建/查询，
    /// 并在事务内遵守 DEC-033（归档项目拒绝新关联，历史关联保留）。
    #[test]
    fn work_item_context_runs_real_lifecycle_against_database() {
        let data_root = unique_test_data_root();
        std::fs::create_dir_all(&data_root).expect("create D-drive test data root");
        let exe_path = data_root.join("WorkManager.exe");
        let paths = PortablePaths::resolve(RuntimeMode::DebugTest, &exe_path, Some(&data_root))
            .expect("resolve test portable paths");
        paths.ensure_directories().expect("ensure portable layout");
        let database = Database::initialize(&paths).expect("initialize database");

        let state = AppState::new(paths.clone(), database);
        let work_item_context = state.work_item_context();
        assert_send(&work_item_context);
        let project_context = state.project_context();

        assert!(
            work_item_context
                .list_pending_work_items()
                .expect("empty pending list")
                .is_empty(),
            "新数据库不应包含工作事项"
        );

        // 未归属工作：仅标题即可创建，默认 pending。
        let unassigned = work_item_context
            .create_work_item("  整理中核商品数据  ", None)
            .expect("create unassigned work item");
        assert_eq!(unassigned.title, "整理中核商品数据");
        assert_eq!(unassigned.lifecycle_status, "pending");
        assert_eq!(unassigned.project_id, None);
        assert_ne!(unassigned.id, "");
        assert_eq!(unassigned.created_at, unassigned.updated_at);

        // 相同标题产生独立记录。
        let duplicate = work_item_context
            .create_work_item("整理中核商品数据", None)
            .expect("create duplicate title work item");
        assert_ne!(duplicate.id, unassigned.id);

        // 有效未归档项目关联成功。
        let project = project_context
            .create_project("虚构 IPC 项目")
            .expect("create project");
        let linked = work_item_context
            .create_work_item("关联项目的工作", Some(&project.id))
            .expect("create linked work item");
        assert_eq!(linked.project_id.as_deref(), Some(project.id.as_str()));

        // 归档项目后：既有工作关联保留；新建关联被拒绝（DEC-033）。
        project_context
            .archive_project(&project.id)
            .expect("archive project");
        let pending = work_item_context
            .list_pending_work_items()
            .expect("list pending work items");
        assert_eq!(pending.len(), 3);
        let archived_link = pending
            .iter()
            .find(|item| item.id == linked.id)
            .expect("archived linked item must remain in pending list");
        assert_eq!(
            archived_link.project_name.as_deref(),
            Some("虚构 IPC 项目"),
            "历史关联必须保留项目名称"
        );
        assert!(archived_link.project_is_archived);

        let error = work_item_context
            .create_work_item("不应创建的工作", Some(&project.id))
            .expect_err("已归档项目必须拒绝");
        assert_eq!(error.code(), "project-archived");

        let error = work_item_context
            .create_work_item("不存在项目的工作", Some("missing-project-id"))
            .expect_err("不存在项目必须拒绝");
        assert_eq!(error.code(), "project-not-found");

        let error = work_item_context
            .create_work_item("   ", None)
            .expect_err("空白标题必须拒绝");
        assert_eq!(error.code(), "work-item-title-empty");

        // 应用退出关闭连接后，工作事项命令必须返回结构化错误而不是 panic。
        state.shutdown();
        let error = work_item_context
            .list_pending_work_items()
            .expect_err("数据库关闭后必须返回结构化错误");
        assert_eq!(error.code(), "database-sqlite-error");

        let _ = std::fs::remove_dir_all(&data_root);
    }

    /// T1-04：多项目批量创建必须通过 Rust Core 在同一事务内完成；
    /// 归档项目导致整批失败，不得留下任何部分记录。
    #[test]
    fn work_item_context_batch_creates_copies_and_rolls_back_whole_batch() {
        let data_root = unique_test_data_root();
        std::fs::create_dir_all(&data_root).expect("create D-drive test data root");
        let exe_path = data_root.join("WorkManager.exe");
        let paths = PortablePaths::resolve(RuntimeMode::DebugTest, &exe_path, Some(&data_root))
            .expect("resolve test portable paths");
        paths.ensure_directories().expect("ensure portable layout");
        let database = Database::initialize(&paths).expect("initialize database");

        let state = AppState::new(paths.clone(), database);
        let work_item_context = state.work_item_context();
        let project_context = state.project_context();
        assert_send(&work_item_context);

        let project_a = project_context
            .create_project("虚构 IPC 批量项目甲")
            .expect("create project A");
        let project_b = project_context
            .create_project("虚构 IPC 批量项目乙")
            .expect("create project B");
        let batch_ids = vec![project_a.id.clone(), project_b.id.clone()];
        let request_id = "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a030";

        let created = work_item_context
            .create_work_item_copies(request_id, "  IPC 批量创建  ", &batch_ids)
            .expect("batch create via context");
        assert_eq!(created.group_id, request_id, "创建组 ID 必须是请求标识");
        assert_eq!(created.work_items.len(), 2);
        assert_eq!(created.work_items[0].title, "IPC 批量创建");
        assert_eq!(created.work_items[0].lifecycle_status, "pending");
        let pending = work_item_context
            .list_pending_work_items()
            .expect("list pending after batch");
        assert_eq!(pending.len(), 2);

        // 同一请求标识的幂等重试必须返回既有批次，不重复创建。
        let retried = work_item_context
            .create_work_item_copies(request_id, "IPC 批量创建", &batch_ids)
            .expect("idempotent retry via context");
        assert_eq!(retried, created);
        assert_eq!(
            work_item_context
                .list_pending_work_items()
                .expect("pending after retry")
                .len(),
            2
        );

        // 同一请求标识对应不同标题必须稳定拒绝。
        let conflict = work_item_context
            .create_work_item_copies(request_id, "IPC 修改后的标题", &batch_ids)
            .expect_err("same request id with different title must conflict");
        assert_eq!(conflict.code(), "work-item-create-request-conflict");

        // 归档项目乙后：既有请求仍可幂等返回；新的请求标识必须整批失败，
        // 不得为甲写入部分副本。
        project_context
            .archive_project(&project_b.id)
            .expect("archive project B");
        let archived_retry = work_item_context
            .create_work_item_copies(request_id, "IPC 批量创建", &batch_ids)
            .expect("idempotent retry after archive must return existing batch");
        assert_eq!(archived_retry, created);
        let error = work_item_context
            .create_work_item_copies(
                "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a031",
                "整批失败工作",
                &batch_ids,
            )
            .expect_err("archived project must fail whole batch");
        assert_eq!(error.code(), "project-archived");
        let pending = work_item_context
            .list_pending_work_items()
            .expect("list pending after failed batch");
        assert_eq!(pending.len(), 2, "失败批次不得留下部分记录");
        assert!(
            !pending.iter().any(|item| item.title == "整批失败工作"),
            "失败批次标题不得落库"
        );

        // 少于两个项目属于 Rust Core 业务校验。
        let error = work_item_context
            .create_work_item_copies(
                "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a032",
                "单项目批量请求",
                &[project_a.id.clone()],
            )
            .expect_err("too few projects must fail");
        assert_eq!(error.code(), "work-item-copies-too-few");

        // 应用退出关闭连接后，批量创建必须返回结构化错误而不是 panic。
        state.shutdown();
        let error = work_item_context
            .create_work_item_copies(
                "9d1c0f6a-5f5e-4a41-9f4b-0f2fc7d1a033",
                "数据库关闭后的批量请求",
                &batch_ids,
            )
            .expect_err("database closed must fail with structured error");
        assert_eq!(error.code(), "database-sqlite-error");

        let _ = std::fs::remove_dir_all(&data_root);
    }

    /// M2：每日工作上下文必须通过 Rust Core 完成真实 M2 业务
    /// （快照、安排日期、置顶、当前工作、暂时跳过、进度记录），并返回稳定错误。
    #[test]
    fn daily_work_context_runs_real_m2_flow_against_database() {
        let data_root = unique_test_data_root();
        std::fs::create_dir_all(&data_root).expect("create D-drive test data root");
        let exe_path = data_root.join("WorkManager.exe");
        let paths = PortablePaths::resolve(RuntimeMode::DebugTest, &exe_path, Some(&data_root))
            .expect("resolve test portable paths");
        paths.ensure_directories().expect("ensure portable layout");
        let database = Database::initialize(&paths).expect("initialize database");

        let state = AppState::new(paths.clone(), database);
        let work_item_context = state.work_item_context();
        let daily_work_context = state.daily_work_context();
        assert_send(&daily_work_context);

        let empty = daily_work_context.snapshot().expect("empty snapshot");
        assert_eq!(empty.business_date, DailyWorkService::business_today());
        assert_eq!(empty.upcoming_days.len(), 7);
        assert!(empty.today_plan.is_empty());
        assert!(empty.current_work.is_none());
        assert!(empty.completed_today.is_empty());
        assert!(empty.follow_ups.is_empty());
        assert!(empty.global_priority.is_empty());
        assert!(empty.pending_work_items.is_empty());

        let item = work_item_context
            .create_work_item("虚构 M2 上下文工作", None)
            .expect("create work item");
        let planned = daily_work_context
            .plan_work_item(&item.id, &empty.business_date)
            .expect("plan work item via context");
        assert_eq!(planned.today_plan.len(), 1);
        assert_eq!(
            planned.today_plan[0].work_item_id.as_deref(),
            Some(item.id.as_str())
        );
        assert!(planned.pending_work_items.is_empty());

        let pinned = daily_work_context
            .pin_work_item(&item.id)
            .expect("pin work item via context");
        assert!(pinned.global_priority[0].is_pinned);

        let focused = daily_work_context
            .set_focus_work_item(&item.id)
            .expect("set focus via context");
        assert_eq!(focused.current_work_id(), Some(item.id.as_str()));
        let skipped = daily_work_context
            .skip_focus_work_item(&item.id)
            .expect("skip focus via context");
        assert!(skipped.current_work.is_none());
        assert_eq!(skipped.follow_ups.len(), 1);

        let log = daily_work_context
            .append_work_log(&WorkLogDraft {
                work_item_id: item.id.clone(),
                what_done: "上下文虚构进度".to_string(),
                current_progress: Some("完成一半".to_string()),
                problem: None,
                solution: None,
                next_step: None,
            })
            .expect("append work log via context");
        assert_eq!(log.what_done, "上下文虚构进度");
        let after_log = daily_work_context.snapshot().expect("snapshot after log");
        assert!(after_log.follow_ups.is_empty(), "补录后待跟进解决");
        assert_eq!(
            daily_work_context
                .list_work_logs(&item.id)
                .expect("list logs via context")
                .len(),
            1
        );

        // 应用退出关闭连接后，M2 命令必须返回结构化错误而不是 panic。
        state.shutdown();
        let error = daily_work_context
            .snapshot()
            .expect_err("database closed must fail with structured error");
        assert_eq!(error.code(), "database-sqlite-error");

        let _ = std::fs::remove_dir_all(&data_root);
    }
}

/// M5-01 附件命令的线程安全上下文（`Send + 'static`，供 `spawn_blocking` 使用）。
///
/// 只暴露附件路径记录的读取与写入；不提供任意文件读写，也不返回 SQLite 连接。
#[derive(Clone)]
pub struct AttachmentContext {
    database: Arc<Mutex<Option<Database>>>,
}

impl AttachmentContext {
    /// 读取某工作事项的附件路径关联（含实时存在性检查）。
    pub fn list(&self, work_item_id: &str) -> Result<Vec<Attachment>, AttachmentError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| attachment_closed_error("读取附件列表"))?;
        AttachmentService::list(database, work_item_id)
    }

    /// 关联一个已存在的原始文件路径。
    pub fn add(&self, work_item_id: &str, path: &str) -> Result<Attachment, AttachmentError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| attachment_closed_error("关联附件"))?;
        AttachmentService::add(database, work_item_id, path)
    }

    /// 路径失效后重新选择，更新同一关联记录。
    pub fn relink(&self, attachment_id: &str, path: &str) -> Result<Attachment, AttachmentError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| attachment_closed_error("重新选择附件路径"))?;
        AttachmentService::relink(database, attachment_id, path)
    }

    /// 解除附件关联（只删除数据库记录）。
    pub fn remove(&self, attachment_id: &str) -> Result<(), AttachmentError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| attachment_closed_error("解除附件关联"))?;
        AttachmentService::remove(database, attachment_id)
    }

    /// 取得可交给系统默认程序打开的原始文件路径。
    pub fn open_path(&self, attachment_id: &str) -> Result<String, AttachmentError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| attachment_closed_error("打开附件"))?;
        AttachmentService::path_for_open(database, attachment_id)
    }

    fn lock_database(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, Option<Database>>, AttachmentError> {
        self.database.lock().map_err(|_| {
            attachment_database_error(
                "数据库连接互斥锁",
                "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager",
            )
        })
    }
}

fn attachment_closed_error(context: &'static str) -> AttachmentError {
    attachment_database_error(
        context,
        "数据库连接已关闭（应用正在退出），无法处理附件请求",
    )
}

fn attachment_database_error(context: &'static str, detail: &str) -> AttachmentError {
    AttachmentError::Database(DatabaseError::Sqlite {
        context,
        detail: detail.to_string(),
    })
}

/// M5-02 / M5-03 清理与备份命令的线程安全上下文。
///
/// 备份目录来自便携路径；恢复会显式关闭并重新打开唯一数据库连接。
#[derive(Clone)]
pub struct MaintenanceContext {
    paths: Arc<PortablePaths>,
    database: Arc<Mutex<Option<Database>>>,
}

impl MaintenanceContext {
    /// 生成清理预览（只读）。
    pub fn preview_cleanup(&self) -> Result<CleanupPreview, MaintenanceError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| maintenance_closed_error("生成清理预览"))?;
        RetentionService::preview(database)
    }

    /// 执行清理；事务内复核到期条件与当前状态。
    pub fn execute_cleanup(
        &self,
        previewed_on: &str,
        work_item_ids: &[String],
    ) -> Result<CleanupResult, MaintenanceError> {
        let mut guard = self.lock_database()?;
        let database = guard
            .as_mut()
            .ok_or_else(|| maintenance_closed_error("执行清理"))?;
        RetentionService::execute(database, previewed_on, work_item_ids)
    }

    /// 读取备份目录列表。
    pub fn list_backups(&self) -> Result<BackupList, MaintenanceError> {
        BackupService::list(&self.paths)
    }

    /// 立即创建一份手动备份。
    pub fn create_backup(&self) -> Result<BackupList, MaintenanceError> {
        let guard = self.lock_database()?;
        let database = guard
            .as_ref()
            .ok_or_else(|| maintenance_closed_error("创建备份"))?;
        BackupService::create(database, &self.paths)
    }

    /// 从备份恢复数据库（恢复期间会关闭并重新打开连接）。
    pub fn restore_backup(&self, file_name: &str) -> Result<RestoreResult, MaintenanceError> {
        let mut guard = self.lock_database()?;
        BackupService::restore(&self.paths, &mut guard, file_name)
    }

    fn lock_database(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, Option<Database>>, MaintenanceError> {
        self.database.lock().map_err(|_| {
            maintenance_database_error(
                "数据库连接互斥锁",
                "数据库连接锁已中毒（前一次操作发生 panic），请重启 WorkManager",
            )
        })
    }
}

fn maintenance_closed_error(context: &'static str) -> MaintenanceError {
    maintenance_database_error(
        context,
        "数据库连接已关闭（应用正在退出），无法处理数据维护请求",
    )
}

fn maintenance_database_error(context: &'static str, detail: &str) -> MaintenanceError {
    MaintenanceError::Database(DatabaseError::Sqlite {
        context,
        detail: detail.to_string(),
    })
}
