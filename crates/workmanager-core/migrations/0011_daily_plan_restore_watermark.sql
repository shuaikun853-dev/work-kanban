-- WorkManager schema migration 0011：每日计划行的恢复水位（M2 独立复核修复 1）
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL/DML；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 计划行是否仍活跃不能依赖 occurred_at / updated_at 的系统时钟先后：两件事可能落在
--    同一毫秒，系统时钟也可能回拨。restore_watermark 保存“写入该计划行时该事项最近一次
--    restored 历史事件的 write_order（SQLite 持久化写入顺序）”，0 表示当时从未恢复。
--    活跃条件改为该值与当前最新 restored 事件 write_order 相等；恢复后的新安排刷新该值，
--    恢复前安排的旧计划行保留为历史快照（不删除、不改快照）。
-- 4. 旧库升级时按旧规则做一次性回填，保证升级前后计划行可见性不变：
--    旧规则为“存在 occurred_at >= updated_at 的 restored 事件即隐藏”。可迁移为
--    CASE 判断，而不是直接取 occurred_at < updated_at 的最大 write_order（时钟回拨时两者不等价）。
-- 5. 不回填、不重写既有工作事项、状态历史、子任务、创建组或批量副本数据。

ALTER TABLE daily_plan_items ADD COLUMN restore_watermark INTEGER NOT NULL DEFAULT 0
    CHECK (restore_watermark >= 0);

UPDATE daily_plan_items
SET restore_watermark = CASE
    WHEN work_item_id IS NULL THEN 0
    WHEN NOT EXISTS (
        SELECT 1
        FROM work_item_history rh
        WHERE rh.work_item_id = daily_plan_items.work_item_id
          AND rh.event_type = 'restored'
          AND rh.occurred_at >= daily_plan_items.updated_at
    ) THEN COALESCE(
        (
            SELECT MAX(rh.write_order)
            FROM work_item_history rh
            WHERE rh.work_item_id = daily_plan_items.work_item_id
              AND rh.event_type = 'restored'
        ),
        0
    )
    ELSE 0
END;
