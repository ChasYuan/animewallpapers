-- 单图核验只更新发出请求时读取的版本，避免迟到响应覆盖集合刷新。
ALTER TABLE account_mirror ADD COLUMN observation_revision INTEGER NOT NULL DEFAULT 0
    CHECK (observation_revision >= 0);
