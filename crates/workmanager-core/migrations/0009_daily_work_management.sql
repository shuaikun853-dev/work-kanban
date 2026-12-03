-- WorkManager schema migration 0009：每日工作管理（M2-01 ～ M2-04）
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL/DML；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 只新增 M2 需要的列和表，不改写既有工作事项、状态历史、子任务、创建组或批量副本数据。
-- 4. pinned_rank 只允许未开始/进行中事项拥有（业务规则由 Rust Core 校验）；部分唯一索引
--    保证置顶顺序不冲突。待安排事项不参与自动排序，置顶也不参与。
-- 5. 每日计划顺序保存在 daily_plan_items.sort_order，每个工作日期独立；同一事项可安排到多个
--    日期。计划保存标题/项目快照，工作事项或项目以后缺失时仍可还原计划内容。
-- 6. 进度记录只追加（write_order 由 SQLite 持久化递增），不覆盖旧记录；work_date 为
--    Asia/Shanghai 业务日期。
-- 7. focus_state 固定单行（singleton_id = 1），最多一个当前工作；focus_switch_events 只追加。
--    暂时跳过通过未解决的 skipped 事件派生“待补充进度”，不新增生命周期状态。
-- 8. 全部使用 STRICT 表，尽早拒绝类型不匹配的数据。

ALTER TABLE work_items ADD COLUMN pinned_rank INTEGER
    CHECK (pinned_rank IS NULL OR pinned_rank >= 1);

CREATE UNIQUE INDEX idx_work_items_pinned_rank
    ON work_items (pinned_rank)
    WHERE pinned_rank IS NOT NULL;

CREATE INDEX idx_work_items_auto_priority
    ON work_items (lifecycle_status, importance, urgency);

CREATE TABLE daily_plans (
    id         TEXT PRIMARY KEY NOT NULL,
    work_date  TEXT NOT NULL UNIQUE
               CHECK (work_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE daily_plan_items (
    id                    TEXT PRIMARY KEY NOT NULL,
    daily_plan_id         TEXT NOT NULL
                          REFERENCES daily_plans(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    work_item_id          TEXT
                          REFERENCES work_items(id) ON DELETE SET NULL ON UPDATE RESTRICT,
    project_id            TEXT
                          REFERENCES projects(id) ON DELETE SET NULL ON UPDATE RESTRICT,
    work_title_snapshot   TEXT NOT NULL CHECK (length(trim(work_title_snapshot)) > 0),
    project_name_snapshot TEXT,
    sort_order            INTEGER NOT NULL CHECK (sort_order >= 1),
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL,
    UNIQUE (daily_plan_id, work_item_id)
) STRICT;

CREATE INDEX idx_daily_plan_items_order
    ON daily_plan_items (daily_plan_id, sort_order);

CREATE TABLE work_logs (
    write_order      INTEGER PRIMARY KEY,
    id               TEXT NOT NULL UNIQUE,
    work_item_id     TEXT NOT NULL
                     REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    work_date        TEXT NOT NULL
                     CHECK (work_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    what_done        TEXT NOT NULL CHECK (length(trim(what_done)) > 0),
    current_progress TEXT,
    problem          TEXT,
    solution         TEXT,
    next_step        TEXT,
    created_at       TEXT NOT NULL
) STRICT;

CREATE INDEX idx_work_logs_item_order
    ON work_logs (work_item_id, write_order);

CREATE TABLE focus_state (
    singleton_id         INTEGER PRIMARY KEY NOT NULL CHECK (singleton_id = 1),
    current_work_item_id TEXT
                         REFERENCES work_items(id) ON DELETE SET NULL ON UPDATE RESTRICT,
    changed_at           TEXT NOT NULL
) STRICT;

INSERT INTO focus_state (singleton_id, current_work_item_id, changed_at)
    VALUES (1, NULL, '1970-01-01T00:00:00.000Z');

CREATE TABLE focus_switch_events (
    write_order             INTEGER PRIMARY KEY,
    id                      TEXT NOT NULL UNIQUE,
    event_type              TEXT NOT NULL
                            CHECK (event_type IN ('started', 'switched', 'skipped', 'ended')),
    from_work_item_id       TEXT
                            REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    to_work_item_id         TEXT
                            REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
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

CREATE INDEX idx_focus_events_from_order
    ON focus_switch_events (from_work_item_id, write_order);

CREATE INDEX idx_focus_events_pending
    ON focus_switch_events (pending_follow_up, write_order);
