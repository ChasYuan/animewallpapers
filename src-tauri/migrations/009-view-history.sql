CREATE TABLE view_history (
    history_id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL CHECK (site IN ('yandere', 'konachan')),
    post_id INTEGER NOT NULL CHECK (post_id > 0),
    snapshot TEXT NOT NULL CHECK (length(snapshot) <= 131072),
    UNIQUE (site, post_id)
) STRICT;
CREATE INDEX view_history_site_page ON view_history(site, history_id DESC);
