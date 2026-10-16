-- 仅持久化业务镜像及扫描进度；会话代次不是认证凭据，重启必须重新确认身份。
ALTER TABLE account_mirror ADD COLUMN snapshot TEXT CHECK (snapshot IS NULL OR length(snapshot) <= 131072);
ALTER TABLE account_mirror ADD COLUMN snapshot_rating TEXT NOT NULL DEFAULT 'unknown'
    CHECK (snapshot_rating IN ('safe', 'questionable', 'explicit', 'unknown'));
ALTER TABLE account_mirror ADD COLUMN last_scan_id INTEGER CHECK (last_scan_id IS NULL OR last_scan_id > 0);
ALTER TABLE account_mirror ADD COLUMN needs_verification INTEGER NOT NULL DEFAULT 1 CHECK (needs_verification IN (0, 1));
CREATE INDEX account_mirror_page ON account_mirror(site, remote_user_id, favorite, snapshot_rating, post_id DESC);

CREATE TABLE account_read_sessions (
    site TEXT PRIMARY KEY CHECK (site IN ('yandere', 'konachan')),
    remote_user_id INTEGER CHECK (remote_user_id IS NULL OR remote_user_id > 0),
    generation INTEGER NOT NULL DEFAULT 0 CHECK (generation >= 0)
) STRICT;
INSERT INTO account_read_sessions(site) VALUES ('yandere'), ('konachan');

CREATE TABLE account_scans (
    scan_id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL CHECK (site IN ('yandere', 'konachan')),
    remote_user_id INTEGER NOT NULL CHECK (remote_user_id > 0),
    generation INTEGER NOT NULL CHECK (generation > 0),
    coverage TEXT NOT NULL CHECK (coverage IN ('unfiltered', 'filtered')),
    next_page INTEGER NOT NULL DEFAULT 1 CHECK (next_page BETWEEN 1 AND 1001),
    state TEXT NOT NULL CHECK (state IN ('scanning', 'paused', 'complete', 'limited')),
    UNIQUE (site, remote_user_id)
) STRICT;
CREATE TABLE account_scan_seen (
    scan_id INTEGER NOT NULL,
    post_id INTEGER NOT NULL CHECK (post_id > 0),
    PRIMARY KEY (scan_id, post_id),
    FOREIGN KEY (scan_id) REFERENCES account_scans(scan_id) ON DELETE CASCADE
) STRICT;
