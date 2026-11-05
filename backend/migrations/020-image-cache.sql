ALTER TABLE settings ADD COLUMN cache_limit_gib INTEGER NOT NULL DEFAULT 5
    CHECK (cache_limit_gib BETWEEN 1 AND 100);
