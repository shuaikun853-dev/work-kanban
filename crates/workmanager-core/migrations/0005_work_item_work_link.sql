-- WorkManager schema migration 0005：工作事项工作链接
--
-- 约定：
-- 1. 本文件只描述单个 migration 的 DDL；事务与 user_version 由 Rust migration 引擎负责。
-- 2. 不得在本文件写入 BEGIN / COMMIT / ROLLBACK。
-- 3. 只补技术设计 5.1 中 work_items 尚缺的 work_link。不改已有列、不重建表、不改写旧行。
-- 4. work_link 可空：未填写为 NULL。已有工作事项升级后该列为 NULL，其余字段保持原值。
-- 5. 工作链接只保存文本，不抓取页面、不校验可访问性，也不建立索引。

ALTER TABLE work_items ADD COLUMN work_link TEXT;
