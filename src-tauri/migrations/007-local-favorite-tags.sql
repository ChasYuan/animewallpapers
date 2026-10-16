CREATE TABLE post_tags (
    site TEXT NOT NULL,
    post_id INTEGER NOT NULL,
    tag TEXT NOT NULL CHECK (length(tag) BETWEEN 1 AND 32768),
    PRIMARY KEY (site, post_id, tag),
    FOREIGN KEY (site, post_id) REFERENCES posts(site, post_id) ON DELETE CASCADE
) STRICT;
CREATE INDEX post_tags_search ON post_tags(site, tag, post_id);
