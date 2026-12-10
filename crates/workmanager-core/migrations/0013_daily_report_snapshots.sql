-- WorkManager schema migration 0013：日报历史快照（M4-02 / M4-03）
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL/DML；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 每日快照是历史与报表的唯一稳定来源：每个工作日期最多一行，重复生成只更新该行。
-- 4. summary_json 保存生成当时的稳定事项 ID、标题、项目、来源、执行结果和简要进度；
--    不使用外键，工作档案清理后仍能还原历史并保持去重口径。
-- 5. review_status 缺省用 not_started 表示该日没有复盘记录；pending/in_progress 同样
--    视为“复盘未确认”，不得伪装成完整日报。
-- 6. generated_at 在首次生成后不再改写，updated_at 记录最后一次刷新时间。
-- 7. 全部使用 STRICT 表；json_valid 只接受可解析的 JSON 摘要。

CREATE TABLE daily_report_snapshots (
    work_date     TEXT PRIMARY KEY NOT NULL
                  CHECK (work_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    review_status TEXT NOT NULL
                  CHECK (review_status IN
                      ('not_started', 'pending', 'in_progress', 'completed', 'skipped')),
    summary_json  TEXT NOT NULL CHECK (json_valid(summary_json)),
    generated_at  TEXT NOT NULL,
    updated_at    TEXT NOT NULL
) STRICT;

CREATE INDEX idx_daily_report_snapshots_review
    ON daily_report_snapshots (review_status, work_date);
