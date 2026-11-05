-- 原文件格式单独持久化；旧记录保持JPEG，不改历史路径、修订或任务序号。
ALTER TABLE downloads ADD COLUMN format TEXT NOT NULL DEFAULT 'jpeg'
    CHECK (format IN ('jpeg','png') AND (format='jpeg' OR (variant='original' AND site='yandere')));
