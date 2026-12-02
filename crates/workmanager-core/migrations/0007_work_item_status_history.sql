-- WorkManager schema migration 0007：工作事项状态变化历史
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 SQL；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 只追加历史表。不改 work_items 已有行，也不为旧事项补写历史。
-- 4. 一条历史记录旧状态、新状态、发生时间和事件类型。后续流转只追加，不覆盖。
-- 5. 工作事项删除时历史随外键级联删除。应用本身在本任务不提供删除事项的命令。

CREATE TABLE work_item_history (
    id            TEXT PRIMARY KEY NOT NULL,
    work_item_id  TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    event_type    TEXT NOT NULL CHECK (event_type IN ('completed', 'abandoned', 'restored')),
    old_status    TEXT NOT NULL CHECK (old_status IN
                      ('pending', 'not_started', 'in_progress', 'completed', 'abandoned')),
    new_status    TEXT NOT NULL CHECK (new_status IN
                      ('pending', 'not_started', 'in_progress', 'completed', 'abandoned')),
    occurred_at   TEXT NOT NULL
) STRICT;

CREATE INDEX idx_work_item_history_item_time
    ON work_item_history (work_item_id, occurred_at, id);
