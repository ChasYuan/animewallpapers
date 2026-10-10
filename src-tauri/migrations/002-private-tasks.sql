-- 私有业务状态按账号隔离，不包含任何凭据或任意响应 JSON。
CREATE TABLE account_mirror (
    site TEXT NOT NULL CHECK (site IN ('yandere', 'konachan')),
    remote_user_id INTEGER NOT NULL CHECK (remote_user_id > 0),
    post_id INTEGER NOT NULL CHECK (post_id > 0),
    my_vote INTEGER,
    favorite INTEGER CHECK (favorite IN (0, 1)),
    PRIMARY KEY (site, remote_user_id, post_id)
) STRICT;
CREATE TABLE sync_operations (
    operation_id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL CHECK (site IN ('yandere', 'konachan')),
    remote_user_id INTEGER NOT NULL CHECK (remote_user_id > 0),
    post_id INTEGER NOT NULL CHECK (post_id > 0),
    target_vote INTEGER NOT NULL,
    base_vote INTEGER,
    state TEXT NOT NULL CHECK (state IN ('pending', 'submitting', 'unknown', 'confirmed', 'failed', 'conflict', 'paused'))
) STRICT;
CREATE INDEX sync_operations_account_queue ON sync_operations(site, remote_user_id, state, operation_id);
CREATE TABLE downloads (
    task_id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL CHECK (site IN ('yandere', 'konachan')),
    post_id INTEGER NOT NULL CHECK (post_id > 0),
    destination TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'transferring', 'paused', 'completed', 'failed')),
    committed_bytes INTEGER NOT NULL DEFAULT 0 CHECK (committed_bytes >= 0)
) STRICT;
CREATE INDEX downloads_state_page ON downloads(state, task_id);
