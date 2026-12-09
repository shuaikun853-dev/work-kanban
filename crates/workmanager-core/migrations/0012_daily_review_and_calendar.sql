-- WorkManager schema migration 0012：工作日历、到岗、每日复盘与提醒状态（M3）
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL/DML；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 工作日历只保存“官方例外”和“用户手动覆盖”；普通日期按周历规则在 Rust Core 内推断，
--    source 只有 official / manual，default 是推断结果，不落库。
-- 4. 到岗记录按业务日期唯一；planned_start_at 是到岗时对设置的计划上班时间的快照，
--    与 actual_arrival_at 分开保存，互不覆盖。
-- 5. 复盘结果（daily_review_items）与工作事项生命周期分离；结果只记录某工作日的执行事实。
--    计划项快照保留标题/项目名，底层事项或计划项被清理后仍可读。
-- 6. reminder_state 固定单行，持久化最后一次提醒时间，避免重启后重复提醒或丢失节奏。
-- 7. 重建 work_item_history 的 event_type CHECK，新增 progressed（复盘确认有推进）；
--    原行按 write_order / occurred_at 原样复制，不回填、不重写既有数据。
-- 8. 全部使用 STRICT 表；任意一步失败由 migration 事务整体回滚。

CREATE TABLE calendar_days (
    calendar_date TEXT NOT NULL
                  CHECK (calendar_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    source        TEXT NOT NULL CHECK (source IN ('official', 'manual')),
    day_type      TEXT NOT NULL CHECK (day_type IN ('workday', 'restday')),
    note          TEXT,
    updated_at    TEXT NOT NULL,
    -- 官方数据与手动覆盖分别存储：清除手动覆盖后仍能回退到官方数据。
    PRIMARY KEY (calendar_date, source)
) STRICT;

CREATE INDEX idx_calendar_days_type
    ON calendar_days (day_type, calendar_date);

CREATE TABLE attendance_records (
    work_date          TEXT PRIMARY KEY NOT NULL
                       CHECK (work_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    planned_start_at   TEXT,
    actual_arrival_at  TEXT NOT NULL,
    recorded_at        TEXT NOT NULL
) STRICT;

CREATE TABLE daily_reviews (
    work_date          TEXT PRIMARY KEY NOT NULL
                       CHECK (work_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status             TEXT NOT NULL
                       CHECK (status IN ('pending', 'in_progress', 'completed', 'skipped')),
    no_work_confirmed  INTEGER NOT NULL DEFAULT 0
                       CHECK (no_work_confirmed IN (0, 1)),
    started_at         TEXT,
    completed_at       TEXT,
    skipped_at         TEXT,
    updated_at         TEXT NOT NULL,
    -- “昨天没有工作”只能作为完成复盘的一种方式。
    CHECK (no_work_confirmed = 0 OR status = 'completed')
) STRICT;

CREATE INDEX idx_daily_reviews_status
    ON daily_reviews (status, work_date);

CREATE TABLE daily_review_items (
    id                    TEXT PRIMARY KEY NOT NULL,
    work_date             TEXT NOT NULL
                          REFERENCES daily_reviews(work_date) ON DELETE CASCADE ON UPDATE RESTRICT,
    plan_item_id          TEXT
                          REFERENCES daily_plan_items(id) ON DELETE SET NULL ON UPDATE RESTRICT,
    work_item_id          TEXT
                          REFERENCES work_items(id) ON DELETE SET NULL ON UPDATE RESTRICT,
    title_snapshot        TEXT NOT NULL CHECK (length(trim(title_snapshot)) > 0),
    project_name_snapshot TEXT,
    source                TEXT NOT NULL CHECK (source IN ('planned', 'unplanned')),
    result                TEXT CHECK (result IS NULL OR result IN
                              ('completed', 'progressed', 'not_executed')),
    sort_order            INTEGER NOT NULL CHECK (sort_order >= 1),
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL,
    -- 同一复盘中同一计划项只允许一条结果。
    UNIQUE (work_date, plan_item_id),
    -- 补录项没有计划项，且必须直接带一个结果。
    CHECK (source = 'planned' OR (plan_item_id IS NULL AND result IS NOT NULL))
) STRICT;

CREATE INDEX idx_daily_review_items_order
    ON daily_review_items (work_date, sort_order);

CREATE TABLE reminder_state (
    singleton_id            INTEGER PRIMARY KEY NOT NULL CHECK (singleton_id = 1),
    last_sent_at            TEXT,
    last_sent_for_work_date TEXT,
    updated_at              TEXT NOT NULL
) STRICT;

INSERT INTO reminder_state (singleton_id, last_sent_at, last_sent_for_work_date, updated_at)
    VALUES (1, NULL, NULL, '1970-01-01T00:00:00.000Z');

CREATE TABLE work_item_history_new (
    write_order  INTEGER PRIMARY KEY,
    id           TEXT NOT NULL UNIQUE,
    work_item_id TEXT NOT NULL
                 REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    event_type   TEXT NOT NULL
                 CHECK (event_type IN
                     ('completed', 'abandoned', 'restored', 'planned', 'started', 'progressed')),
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
