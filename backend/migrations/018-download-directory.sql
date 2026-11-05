-- 只记住用户明确授权的一个Linux目录；下载历史不赋予目录访问权限。
CREATE TABLE download_directory_permission (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    identity TEXT NOT NULL CHECK(length(identity) BETWEEN 1 AND 4096)
);
