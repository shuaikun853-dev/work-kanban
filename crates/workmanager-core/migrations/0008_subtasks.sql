-- WorkManager schema migration 0008：轻量子任务
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 SQL；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 只新增子任务表；不改 work_items 现有行，也不为旧事项补写子任务。
-- 4. 子任务只是简单清单：标题、完成标记、排序号。完成子任务不改父事项状态，也不写状态历史。
-- 5. 工作事项删除时子任务随外键级联删除；应用本身不提供删除工作事项的命令。
-- 6. sort_order 由 Rust Core 在同一写事务内按当前最大值追加，读回按它排序。

CREATE TABLE subtasks (
    id            TEXT PRIMARY KEY NOT NULL,
    work_item_id  TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    title         TEXT NOT NULL CHECK (length(trim(title)) > 0),
    is_completed  INTEGER NOT NULL DEFAULT 0 CHECK (is_completed IN (0, 1)),
    sort_order    INTEGER NOT NULL CHECK (sort_order >= 1)
) STRICT;

CREATE INDEX idx_subtasks_work_item_order
    ON subtasks (work_item_id, sort_order, id);
