-- 序列用于合并与迟到回执保护；旧队列原样保留，重启恢复由存储层执行。
ALTER TABLE sync_operations ADD COLUMN revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0);
CREATE INDEX sync_operations_post ON sync_operations(site, remote_user_id, post_id, operation_id);
