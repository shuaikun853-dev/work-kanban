-- WorkManager schema migration 0014：附件路径关联（M5-01）
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 只保存用户原始文件的绝对路径、展示名和必要关联信息；不复制文件内容、不读取正文、
--    不上传、不在数据库中保存文件字节。
-- 4. work_item_id 显式 ON DELETE CASCADE：工作档案按三个月规则清理时，只删除数据库内
--    的附件关联/路径记录，绝不删除、移动、覆盖或重命名磁盘原始文件。
-- 5. 同一工作事项下同一路径不重复关联；同一文件可以关联到多个工作事项（多项目副本）。
-- 6. 全部使用 STRICT 表。

CREATE TABLE attachments (
    id            TEXT PRIMARY KEY NOT NULL,
    work_item_id  TEXT NOT NULL
                  REFERENCES work_items(id) ON DELETE CASCADE ON UPDATE RESTRICT,
    original_path TEXT NOT NULL CHECK (length(trim(original_path)) > 0),
    display_name  TEXT NOT NULL CHECK (length(trim(display_name)) > 0),
    added_at      TEXT NOT NULL,
    UNIQUE (work_item_id, original_path)
) STRICT;

CREATE INDEX idx_attachments_work_item
    ON attachments (work_item_id, added_at);
