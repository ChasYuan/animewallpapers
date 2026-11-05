-- Konachan复用既有下载任务；保留所有记录、格式、修订及AUTOINCREMENT高水位。
CREATE TABLE downloads_new (
    task_id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL CHECK (site IN ('yandere','konachan')),
    post_id INTEGER NOT NULL CHECK (post_id>0),
    destination TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending','transferring','paused','completed','failed')),
    committed_bytes INTEGER NOT NULL DEFAULT 0 CHECK (committed_bytes>=0),
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision>=0),
    expected_bytes INTEGER NOT NULL DEFAULT 0 CHECK (expected_bytes>=0),
    sha256 TEXT,
    width INTEGER,
    height INTEGER,
    needs_verification INTEGER NOT NULL DEFAULT 1 CHECK (needs_verification IN (0,1)),
    error_code TEXT,
    variant TEXT NOT NULL DEFAULT 'preview' CHECK (variant IN ('preview','sample','jpeg','original')),
    format TEXT NOT NULL DEFAULT 'jpeg' CHECK (format IN ('jpeg','png') AND (format='jpeg' OR variant='original'))
) STRICT;
INSERT INTO downloads_new SELECT task_id,site,post_id,destination,state,committed_bytes,revision,expected_bytes,sha256,width,height,needs_verification,error_code,variant,format FROM downloads;
UPDATE sqlite_sequence SET seq=max(seq,coalesce((SELECT seq FROM sqlite_sequence WHERE name='downloads'),0)) WHERE name='downloads_new';
INSERT INTO sqlite_sequence(name,seq) SELECT 'downloads_new',seq FROM sqlite_sequence WHERE name='downloads' AND NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name='downloads_new');
DROP TABLE downloads;
ALTER TABLE downloads_new RENAME TO downloads;
CREATE INDEX downloads_state_page ON downloads(state,task_id);
