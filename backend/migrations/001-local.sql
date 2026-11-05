CREATE TABLE settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    rating TEXT NOT NULL CHECK (rating IN ('all', 'safe', 'questionable', 'explicit'))
) STRICT;
INSERT INTO settings VALUES (1, 'all');

CREATE TABLE posts (
    site TEXT NOT NULL CHECK (site IN ('yandere', 'konachan')),
    post_id INTEGER NOT NULL CHECK (post_id > 0),
    width INTEGER NOT NULL CHECK (width > 0),
    height INTEGER NOT NULL CHECK (height > 0),
    uploader TEXT NOT NULL,
    content_rating TEXT NOT NULL CHECK (content_rating IN ('safe', 'questionable', 'explicit', 'unknown')),
    aggregate_score INTEGER NOT NULL,
    PRIMARY KEY (site, post_id)
) STRICT;
CREATE TABLE local_favorites (
    favorite_id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL,
    post_id INTEGER NOT NULL,
    UNIQUE (site, post_id),
    FOREIGN KEY (site, post_id) REFERENCES posts(site, post_id)
) STRICT;
CREATE INDEX local_favorites_site_page ON local_favorites(site, favorite_id DESC);
