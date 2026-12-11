-- WorkManager schema migration 0015：执行事件独立保留（M5-A02 审计修复）
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL/DML；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 工作档案保留 3 个日历月，执行事件（focus_switch_events）独立保留 1 年；删除到期工作
--    档案不得级联删除未满一年的执行事件。旧表对 from_work_item_id / to_work_item_id 的
--    ON DELETE CASCADE 会提前删除执行事件，因此重建表并去掉这两个外键。
-- 4. 保留原始工作事项 ID：事件仍需可追溯到来源事项；删除档案后 ID 保持原值。写入前的工作
--    事项存在性、状态校验由 Rust Core 在同一写事务内完成。
-- 5. 不得改成 ON DELETE SET NULL：现有 CHECK 要求 started / switched 的 to_work_item_id
--    非空、其他事件 from_work_item_id 非空，置 NULL 会让事件失效。
-- 6. 保留全部已有执行事件及其 write_order、occurred_at、待补充进度和解决状态；表内容与写入
--    顺序不变。resolved_by_work_log_id 仍关联 work_logs 并在日志删除时置 NULL。
-- 7. 原有索引按原定义重建；全部使用 STRICT 表。

CREATE TABLE focus_switch_events_new (
    write_order             INTEGER PRIMARY KEY,
    id                      TEXT NOT NULL UNIQUE,
    event_type              TEXT NOT NULL
                            CHECK (event_type IN ('started', 'switched', 'skipped', 'ended')),
    from_work_item_id       TEXT,
    to_work_item_id         TEXT,
    occurred_at             TEXT NOT NULL,
    pending_follow_up       INTEGER NOT NULL DEFAULT 0
                            CHECK (pending_follow_up IN (0, 1)),
    resolved_at             TEXT,
    resolved_by_work_log_id TEXT
                            REFERENCES work_logs(id) ON DELETE SET NULL ON UPDATE RESTRICT,
    -- 开始/切换必须有目标工作；跳过/结束没有目标工作。
    CHECK ((event_type IN ('started', 'switched')) = (to_work_item_id IS NOT NULL)),
    -- 开始表示此前没有当前工作；切换/跳过/结束都从某个当前工作离开。
    CHECK (event_type <> 'started' OR from_work_item_id IS NULL),
    CHECK (event_type = 'started' OR from_work_item_id IS NOT NULL),
    -- 只有暂时跳过会派生待补充进度。
    CHECK (pending_follow_up = 0 OR event_type = 'skipped'),
    CHECK (resolved_by_work_log_id IS NULL OR pending_follow_up = 1),
    CHECK (resolved_at IS NULL OR pending_follow_up = 1)
) STRICT;

INSERT INTO focus_switch_events_new
    (write_order, id, event_type, from_work_item_id, to_work_item_id, occurred_at,
     pending_follow_up, resolved_at, resolved_by_work_log_id)
    SELECT write_order, id, event_type, from_work_item_id, to_work_item_id, occurred_at,
           pending_follow_up, resolved_at, resolved_by_work_log_id
    FROM focus_switch_events;

DROP TABLE focus_switch_events;

ALTER TABLE focus_switch_events_new RENAME TO focus_switch_events;

CREATE INDEX idx_focus_events_from_order
    ON focus_switch_events (from_work_item_id, write_order);

CREATE INDEX idx_focus_events_pending
    ON focus_switch_events (pending_follow_up, write_order);
