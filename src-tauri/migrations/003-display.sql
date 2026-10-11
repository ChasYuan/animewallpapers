ALTER TABLE settings ADD COLUMN show_info INTEGER NOT NULL DEFAULT 1 CHECK (show_info IN (0, 1));
ALTER TABLE settings ADD COLUMN theme TEXT NOT NULL DEFAULT 'system' CHECK (theme IN ('system', 'light', 'dark'));
ALTER TABLE settings ADD COLUMN density TEXT NOT NULL DEFAULT 'standard' CHECK (density IN ('compact', 'standard', 'spacious'));
