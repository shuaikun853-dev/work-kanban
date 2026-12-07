-- WorkManager schema migration 0010：状态历史每日工作事件类型
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 SQL；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 只重建 work_item_history 的 event_type CHECK，增加 daily plan 安排（planned）与
--    开始当前工作（started）两类真实状态变化；原 completed / abandoned / restored 行
--    原样复制，write_order 与 occurred_at 不变，不补写历史。
-- 4. 重建后的索引与旧表一致，并增加按事件类型与发生时间查询的索引（“今日已完成”口径）。
-- 5. 表内容与顺序由事务保证：任何一步失败时整个 migration 回滚，旧表和数据保持不变。

CREATE TABLE work_item_history_new (
    write_order  INTEGER PRIMARY KEY,
    id           TEXT NOT NULL UNIQUE,
    work_item_id TEXT NOT NULL
                 REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    event_type   TEXT NOT NULL
                 CHECK (event_type IN
                     ('completed', 'abandoned', 'restored', 'planned', 'started')),
    old_status   TEXT NOT NULL CHECK (old_status IN
                     ('pending', 'not_started', 'in_progress', 'completed', 'abandoned')),
    new_status   TEXT NOT NULL CHECK (new_status IN
                     ('pending', 'not_started', 'in_progress', 'completed', 'abandoned')),
    occurred_at  TEXT NOT NULL
) STRICT;

INSERT INTO work_item_history_new
    (write_order, id, work_item_id, event_type, old_status, new_status, occurred_at)
    SELECT write_order, id, work_item_id, event_type, old_status, new_status, occurred_at
    FROM work_item_history;

DROP TABLE work_item_history;

ALTER TABLE work_item_history_new RENAME TO work_item_history;

CREATE INDEX idx_work_item_history_item_order
    ON work_item_history (work_item_id, write_order);

CREATE INDEX idx_work_item_history_event_time
    ON work_item_history (event_type, occurred_at);
