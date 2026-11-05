CREATE TABLE download_preferences (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    variant TEXT NOT NULL CHECK (variant IN ('preview', 'sample', 'jpeg', 'original'))
);
INSERT INTO download_preferences(singleton, variant) VALUES (1, 'preview');
