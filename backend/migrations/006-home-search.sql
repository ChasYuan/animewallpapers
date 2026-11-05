ALTER TABLE settings ADD COLUMN home_search_id INTEGER
    REFERENCES saved_searches(search_id) ON DELETE SET NULL
    CHECK (home_search_id IS NULL OR home_search_id > 0);
