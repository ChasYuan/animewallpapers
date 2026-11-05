-- 历史生产任务均为受控预览；新版明确记录Sample，不能根据任意路径猜变体。
ALTER TABLE downloads ADD COLUMN variant TEXT NOT NULL DEFAULT 'preview' CHECK (variant IN ('preview','sample') AND (variant <> 'sample' OR site='yandere'));
