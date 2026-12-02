-- WorkManager schema migration 0006：记住批量创建时的项目集合
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 SQL；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 成员关系仍只表示“这个副本属于这个创建组”。source_project_id 只记录创建当时的项目，
--    供同一 requestId 的幂等判断使用。之后查看或编辑改变副本标题、项目或清空归属，
--    都不改这列，也不改创建组的 source_title。
-- 4. 已有批次在升级时按当时 work_items.project_id 回填。没有改过项目的批次因此仍能按
--    原始项目集合重试。已经改派的旧副本无法区分，回填的是改派后的项目。
--    已经清空归属的旧行保持 NULL。这两种旧行再用创建时的项目集合重试会冲突，
--    不把升级写成失败，也不覆盖工作副本。
-- 5. 不重建表，不改已有主键和外键。

ALTER TABLE work_item_creation_group_members ADD COLUMN source_project_id TEXT;

UPDATE work_item_creation_group_members
SET source_project_id = (
    SELECT project_id
    FROM work_items
    WHERE work_items.id = work_item_creation_group_members.work_item_id
)
WHERE source_project_id IS NULL;
