CREATE TABLE saved_searches (
    search_id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE CHECK (length(name) BETWEEN 1 AND 60),
    spec TEXT NOT NULL CHECK (length(spec) <= 8192),
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 19)
) STRICT;
CREATE INDEX saved_searches_order ON saved_searches(position, search_id);
