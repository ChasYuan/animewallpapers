ALTER TABLE settings ADD COLUMN last_search TEXT CHECK (last_search IS NULL OR length(last_search) <= 8192);
