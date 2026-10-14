-- 旧任务无可信文件摘要，保留并暂停，禁止自动重放或猜测完成。
ALTER TABLE downloads ADD COLUMN revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0);
ALTER TABLE downloads ADD COLUMN expected_bytes INTEGER NOT NULL DEFAULT 0 CHECK (expected_bytes >= 0);
ALTER TABLE downloads ADD COLUMN sha256 TEXT;
ALTER TABLE downloads ADD COLUMN width INTEGER;
ALTER TABLE downloads ADD COLUMN height INTEGER;
ALTER TABLE downloads ADD COLUMN needs_verification INTEGER NOT NULL DEFAULT 1 CHECK (needs_verification IN (0,1));
ALTER TABLE downloads ADD COLUMN error_code TEXT;
UPDATE downloads SET state='paused' WHERE state IN ('pending','transferring');
