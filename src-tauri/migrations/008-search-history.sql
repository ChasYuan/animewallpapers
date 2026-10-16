CREATE TABLE search_history (
    history_id INTEGER PRIMARY KEY AUTOINCREMENT,
    spec TEXT NOT NULL UNIQUE CHECK (length(spec) <= 8192)
) STRICT;
INSERT INTO search_history(spec) SELECT last_search FROM settings WHERE last_search IS NOT NULL;
