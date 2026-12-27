use crate::{core::AppError, providers};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch};

const GIB_BYTES: usize = 1024 * 1024 * 1024;
pub const DISK_ENTRIES: usize = 65_536;
const QUEUE_LIMIT: usize = 32;
const WRITE_BUDGET: usize = providers::sample::MAX_ORIGINAL_BYTES;
// 与 user_version=2 表约束 CHECK(bytes<=16777216) 对齐，保持回退兼容且避免超限写入触发约束失败。
const MAX_INDEXED_BYTES: usize = 16 * 1024 * 1024;
// 小图也占最低份额，为读取和清理留出队列空间。
const MIN_WRITE_CHARGE: usize = 8 * 1024 * 1024;
const SCAN_LIMIT: usize = 131_072;
type CacheResult<T> = Result<T, AppError>;

fn failure<E>(_: E) -> AppError {
    AppError::new("preview_cache", "图片磁盘缓存不可用，业务数据未被清理")
}

fn digest(body: &[u8]) -> String {
    format!("{:x}", Sha256::digest(body))
}
fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|value| value.is_ascii_digit() || (b'a'..=b'f').contains(&value))
}
fn valid_url(url: &str) -> bool {
    url.len() <= 4096
        && (providers::site::valid_cached_preview(url)
            || url
                .strip_prefix("viewer-jpeg-")
                .or_else(|| url.strip_prefix("viewer-png-"))
                .is_some_and(valid_digest))
}

pub(super) fn viewer_key(key: &str, format: crate::core::image::FileFormat) -> String {
    format!(
        "viewer-{}-{}",
        if format == crate::core::image::FileFormat::Png {
            "png"
        } else {
            "jpeg"
        },
        digest(key.as_bytes())
    )
}
fn body_limit(key: &str) -> usize {
    if key.starts_with("viewer-jpeg-") || key.starts_with("viewer-png-") {
        providers::sample::MAX_ORIGINAL_BYTES
    } else {
        providers::MAX_PREVIEW_BYTES
    }
}
fn body_matches(key: &str, body: &[u8]) -> bool {
    body.starts_with(if key.starts_with("viewer-png-") {
        b"\x89PNG\r\n\x1a\n"
    } else {
        b"\xff\xd8\xff"
    })
}
fn filename(url: &str, checksum: &str) -> String {
    format!("{}-{checksum}.jpg", digest(url.as_bytes()))
}
fn owned_file(name: &str) -> bool {
    let Some(stem) = name
        .strip_suffix(".jpg")
        .or_else(|| name.strip_suffix(".part"))
    else {
        return false;
    };
    let Some((key, checksum)) = stem.split_once('-') else {
        return false;
    };
    valid_digest(key) && valid_digest(checksum)
}

// 只删除本缓存命名范围内的普通文件或链接本身，不递归、不跟随链接。
fn remove_file(path: &Path) -> CacheResult<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() || metadata.file_type().is_symlink() => {
            fs::remove_file(path).map_err(failure)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(failure(())),
    }
}

struct PartFile(PathBuf);
impl Drop for PartFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

struct FileCache {
    directory: PathBuf,
    index: fs::Metadata,
    connection: Connection,
    max_bytes: usize,
    max_entries: usize,
    // SQLite连接与文件清理结束后才关闭目录FD。
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    grant: std::sync::Arc<crate::platform::files::DirectoryGrant>,
}

fn private_regular(path: &Path) -> CacheResult<Option<fs::Metadata>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failure(error)),
    };
    if !metadata.is_file() || crate::platform::files::is_symlink_or_reparse(&metadata) {
        return Err(failure(()));
    }
    #[cfg(any(unix, windows))]
    {
        let id = crate::platform::files::path_identity(path).map_err(failure)?;
        if id.links != 1 {
            return Err(failure(()));
        }
    }
    Ok(Some(metadata))
}

fn check_index_files(directory: &Path) -> CacheResult<()> {
    for name in [
        "index.sqlite3",
        "index.sqlite3-journal",
        "index.sqlite3-wal",
        "index.sqlite3-shm",
    ] {
        private_regular(&directory.join(name))?;
    }
    Ok(())
}

impl FileCache {
    fn open(directory: PathBuf, max_bytes: usize, max_entries: usize) -> CacheResult<Self> {
        fs::create_dir_all(&directory).map_err(failure)?;
        if !fs::symlink_metadata(&directory).map_err(failure)?.is_dir() {
            return Err(failure(()));
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let grant = crate::platform::files::DirectoryGrant::open(&directory).map_err(failure)?;
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let directory = grant.access().map_err(failure)?;
        check_index_files(&directory)?;
        let journal = directory.join("index.sqlite3-journal");
        if private_regular(&journal)?.is_some() {
            // 缓存也不使用ATTACH；沿用业务库已核对的外部super-journal拒绝规则。
            crate::storage::self_contained_journal(&journal).map_err(failure)?;
        }
        let index = directory.join("index.sqlite3");
        let connection = Connection::open(index).map_err(failure)?;
        // 只保存inode身份；额外打开／关闭同一SQLite文件的FD会干扰Unix进程锁。
        let index =
            private_regular(&directory.join("index.sqlite3"))?.ok_or_else(|| failure(()))?;
        connection
            .busy_timeout(Duration::from_millis(100))
            .map_err(failure)?;
        // 检查版本和迁移共用独占事务，避免等待锁期间另一个版本已更新索引。
        // 磁盘缓存为可重建加速层（含 SHA-256 校验，损坏自动降级未命中），采用 EXCLUSIVE + WAL + NORMAL 避免每次命中建删回滚日志或全量 fsync。
        connection
            .execute_batch(
                "PRAGMA locking_mode=EXCLUSIVE; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; BEGIN EXCLUSIVE;",
            )
            .map_err(failure)?;
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(failure)?;
        if version > 2 {
            return Err(AppError::new(
                "cache_newer",
                "图片缓存来自较新版本，已保留并停止使用",
            ));
        }
        if version < 0 {
            return Err(failure(()));
        }
        if version == 0 {
            let objects: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*'",
                    [],
                    |row| row.get(0),
                )
                .map_err(failure)?;
            if objects != 0 {
                return Err(failure(()));
            }
        }
        if version == 0 {
            connection
                .execute_batch(
                    "CREATE TABLE previews (
                url TEXT PRIMARY KEY CHECK(length(url)<=4096),
                checksum TEXT NOT NULL CHECK(length(checksum)=64),
                bytes INTEGER NOT NULL CHECK(bytes>0 AND bytes<=16777216),
                touched INTEGER NOT NULL CHECK(touched>0)
            ) STRICT;
            CREATE INDEX previews_lru ON previews(touched, url);
            PRAGMA user_version=2;",
                )
                .map_err(failure)?;
        }
        if version == 1 {
            connection
                .execute_batch(
                    "CREATE TABLE previews_v2 (
                url TEXT PRIMARY KEY CHECK(length(url)<=4096),
                checksum TEXT NOT NULL CHECK(length(checksum)=64),
                bytes INTEGER NOT NULL CHECK(bytes>0 AND bytes<=16777216),
                touched INTEGER NOT NULL CHECK(touched>0)
            ) STRICT;
            INSERT INTO previews_v2 SELECT url,checksum,bytes,touched FROM previews;
            DROP TABLE previews;
            ALTER TABLE previews_v2 RENAME TO previews;
            CREATE INDEX previews_lru ON previews(touched,url);
            PRAGMA user_version=2;",
                )
                .map_err(failure)?;
        }
        connection.execute_batch("COMMIT;").map_err(failure)?;
        // 独占连接内维护配额，避免每写一张图片就扫描整个索引。
        // TEMP 统计随连接重建，触发器与正文索引变更一起提交／回滚，不改变磁盘格式。
        connection
            .execute_batch(
                "CREATE TEMP TABLE cache_usage(bytes INTEGER NOT NULL, entries INTEGER NOT NULL);
            INSERT INTO cache_usage SELECT COALESCE(SUM(bytes),0), COUNT(*) FROM previews;
            CREATE TEMP TRIGGER cache_usage_insert AFTER INSERT ON main.previews BEGIN
                UPDATE cache_usage SET bytes=bytes+NEW.bytes, entries=entries+1;
            END;
            CREATE TEMP TRIGGER cache_usage_delete AFTER DELETE ON main.previews BEGIN
                UPDATE cache_usage SET bytes=bytes-OLD.bytes, entries=entries-1;
            END;
            CREATE TEMP TRIGGER cache_usage_update AFTER UPDATE OF bytes ON main.previews BEGIN
                UPDATE cache_usage SET bytes=bytes-OLD.bytes+NEW.bytes;
            END;",
            )
            .map_err(failure)?;
        let mut cache = Self {
            directory,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            grant,
            index,
            connection,
            max_bytes,
            max_entries,
        };
        cache.check_paths()?;
        cache.reconcile()?;
        cache.trim(0, 0)?;
        Ok(cache)
    }

    fn check_paths(&self) -> CacheResult<()> {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.grant.access().map_err(failure)?;
        check_index_files(&self.directory)?;
        let index_path = self.directory.join("index.sqlite3");
        let current = private_regular(&index_path)?.ok_or_else(|| failure(()))?;
        let opened = &self.index;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (current.dev(), current.ino()) != (opened.dev(), opened.ino()) || opened.nlink() != 1
            {
                return Err(failure(()));
            }
        }
        #[cfg(not(unix))]
        if !current.is_file() || !opened.is_file() {
            return Err(failure(()));
        }
        Ok(())
    }

    fn records(&self) -> CacheResult<Vec<(String, String, i64)>> {
        let mut query = self
            .connection
            .prepare("SELECT url, checksum, bytes FROM previews LIMIT ?1")
            .map_err(failure)?;
        let records = query
            .query_map([SCAN_LIMIT as i64 + 1], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(failure)?;
        let records = records
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(failure)?;
        if records.len() > SCAN_LIMIT {
            return Err(failure(()));
        }
        Ok(records)
    }

    fn files(&self) -> CacheResult<Vec<PathBuf>> {
        let mut result = Vec::new();
        for entry in fs::read_dir(&self.directory)
            .map_err(failure)?
            .take(SCAN_LIMIT + 1)
        {
            let entry = entry.map_err(failure)?;
            result.push(entry.path());
        }
        if result.len() > SCAN_LIMIT {
            return Err(failure(()));
        }
        Ok(result)
    }

    fn reconcile(&mut self) -> CacheResult<()> {
        let mut keep = HashSet::new();
        let mut stale = Vec::new();
        for (url, checksum, bytes) in self.records()? {
            let name = filename(&url, &checksum);
            let valid = valid_url(&url)
                && valid_digest(&checksum)
                && bytes > 0
                && bytes <= body_limit(&url) as i64
                && fs::symlink_metadata(self.directory.join(&name))
                    .is_ok_and(|metadata| metadata.is_file() && metadata.len() == bytes as u64);
            if valid {
                keep.insert(name);
            } else {
                stale.push(url);
            }
        }
        if !stale.is_empty() {
            let tx = self.connection.transaction().map_err(failure)?;
            {
                let mut delete = tx
                    .prepare("DELETE FROM previews WHERE url=?1")
                    .map_err(failure)?;
                for url in stale {
                    delete.execute([url]).map_err(failure)?;
                }
            }
            tx.commit().map_err(failure)?;
        }
        for path in self.files()? {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if owned_file(name) && !keep.contains(name) {
                remove_file(&path)?;
            }
        }
        Ok(())
    }

    fn tick(&self) -> CacheResult<i64> {
        self.connection
            .query_row(
                "SELECT COALESCE(MAX(touched), 0)+1 FROM previews",
                [],
                |row| row.get(0),
            )
            .map_err(failure)
    }

    fn remove(&self, url: &str, checksum: &str) -> CacheResult<()> {
        self.connection
            .execute("DELETE FROM previews WHERE url=?1", [url])
            .map_err(failure)?;
        if valid_digest(checksum) {
            remove_file(&self.directory.join(filename(url, checksum)))?;
        }
        Ok(())
    }
    fn remove_key(&self, key: &str) -> CacheResult<()> {
        self.check_paths()?;
        let checksum: Option<String> = self
            .connection
            .query_row("SELECT checksum FROM previews WHERE url=?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failure)?;
        if let Some(checksum) = checksum {
            self.remove(key, &checksum)?;
        }
        Ok(())
    }

    fn trim(&self, extra_bytes: usize, extra_entries: usize) -> CacheResult<()> {
        self.trim_replacing(extra_bytes, extra_entries, None)
    }

    fn trim_replacing(
        &self,
        extra_bytes: usize,
        extra_entries: usize,
        replacing: Option<&str>,
    ) -> CacheResult<()> {
        self.check_paths()?;
        let (mut bytes, mut count): (i64, i64) = self
            .connection
            .query_row("SELECT bytes, entries FROM cache_usage", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(failure)?;
        if let Some(url) = replacing {
            let previous: i64 = self
                .connection
                .query_row("SELECT bytes FROM previews WHERE url=?1", [url], |row| {
                    row.get(0)
                })
                .map_err(failure)?;
            bytes -= previous;
            count -= 1;
        }
        if bytes.saturating_add(extra_bytes as i64) <= self.max_bytes as i64
            && count.saturating_add(extra_entries as i64) <= self.max_entries as i64
        {
            return Ok(());
        }
        // 一次收缩只提交一次索引事务；失败回滚后，缺失正文仍按缓存未命中恢复。
        let transaction = self.connection.unchecked_transaction().map_err(failure)?;
        loop {
            if bytes.saturating_add(extra_bytes as i64) <= self.max_bytes as i64
                && count.saturating_add(extra_entries as i64) <= self.max_entries as i64
            {
                break;
            }
            let (url, checksum, removed): (String, String, i64) = self
                .connection
                .query_row(
                    "SELECT url, checksum, bytes FROM previews WHERE (?1 IS NULL OR url<>?1) ORDER BY touched, url LIMIT 1",
                    [replacing],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(failure)?;
            self.remove(&url, &checksum)?;
            bytes -= removed;
            count -= 1;
        }
        transaction.commit().map_err(failure)
    }

    fn get(&self, url: &str) -> CacheResult<Option<Vec<u8>>> {
        self.check_paths()?;
        if !valid_url(url) {
            return Err(failure(()));
        }
        let record: Option<(String, i64)> = self
            .connection
            .query_row(
                "SELECT checksum, bytes FROM previews WHERE url=?1",
                [url],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(failure)?;
        let Some((checksum, expected)) = record else {
            return Ok(None);
        };
        if !valid_digest(&checksum) || expected <= 0 || expected > body_limit(url) as i64 {
            self.remove(url, &checksum)?;
            return Ok(None);
        }
        let path = self.directory.join(filename(url, &checksum));
        let body = (|| {
            let metadata = fs::symlink_metadata(&path).map_err(failure)?;
            if !metadata.is_file() || metadata.len() != expected as u64 {
                return Err(failure(()));
            }
            let mut body = Vec::with_capacity(expected as usize);
            File::open(path)
                .map_err(failure)?
                .take(body_limit(url) as u64 + 1)
                .read_to_end(&mut body)
                .map_err(failure)?;
            if body.len() as i64 != expected
                || !body_matches(url, &body)
                || digest(&body) != checksum
            {
                return Err(failure(()));
            }
            Ok(body)
        })();
        match body {
            Ok(body) => {
                // 缓存正文已通过完整性与 SHA-256 校验；更新 LRU 时间戳若因瞬时 ENOSPC 等失败，不应丢弃已命中正文或瘫痪缓存。
                if let Ok(tick) = self.tick() {
                    let _ = self.connection.execute(
                        "UPDATE previews SET touched=?1 WHERE url=?2",
                        params![tick, url],
                    );
                }
                Ok(Some(body))
            }
            Err(_) => {
                let _ = self.remove(url, &checksum);
                Ok(None)
            }
        }
    }

    fn put(&mut self, url: &str, body: &[u8], mut valid: impl FnMut() -> bool) -> CacheResult<()> {
        self.check_paths()?;
        if !valid() {
            return Err(AppError::cancelled());
        }
        if !valid_url(url) || !body_matches(url, body) || body.len() > body_limit(url) {
            return Err(failure(()));
        }
        if body.len() > self.max_bytes || body.len() > MAX_INDEXED_BYTES || self.max_entries == 0 {
            return Ok(());
        }
        let checksum = digest(body);
        let mut old: Option<String> = self
            .connection
            .query_row("SELECT checksum FROM previews WHERE url=?1", [url], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failure)?;
        if old.as_deref() == Some(&checksum) {
            if self.get(url)?.is_some() {
                return Ok(());
            }
            // 校验失败的 get 已删除坏索引，后续按新增条目计配额。
            old = None;
        }
        self.trim_replacing(body.len(), 1, old.as_ref().map(|_| url))?;
        if !valid() {
            return Err(AppError::cancelled());
        }
        let name = filename(url, &checksum);
        let final_path = self.directory.join(&name);
        let part = self.directory.join(name.replace(".jpg", ".part"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(failure)?;
        let _cleanup = PartFile(part.clone());
        file.write_all(body).map_err(failure)?;
        drop(file);
        if !valid() {
            return Err(AppError::cancelled());
        }
        fs::rename(&part, &final_path).map_err(failure)?;
        let mut indexed = false;
        let publish = (|| {
            if !valid() {
                return Err(AppError::cancelled());
            }
            self.connection.execute("INSERT INTO previews(url, checksum, bytes, touched) VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(url) DO UPDATE SET checksum=excluded.checksum, bytes=excluded.bytes, touched=excluded.touched", params![url, checksum, body.len() as i64, self.tick()?]).map_err(failure)?;
            indexed = true;
            if !valid() {
                self.remove(url, &checksum)?;
                return Err(AppError::cancelled());
            }
            Ok(())
        })();
        if publish.is_err() {
            remove_file(&final_path)?;
        }
        if indexed && let Some(old) = old.filter(|old| old != &checksum && valid_digest(old)) {
            remove_file(&self.directory.join(filename(url, &old)))?;
        }
        publish
    }

    fn clear(&mut self) -> CacheResult<()> {
        self.check_paths()?;
        self.connection
            .execute("DELETE FROM previews", [])
            .map_err(failure)?;
        for path in self.files()? {
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(owned_file)
            {
                remove_file(&path)?;
            }
        }
        Ok(())
    }
}

pub struct WriteValidity {
    pub generation: watch::Receiver<u64>,
    pub expected: u64,
    pub active: watch::Receiver<bool>,
}
impl WriteValidity {
    fn valid(&self) -> bool {
        *self.generation.borrow() == self.expected
            && *self.active.borrow()
            && self.generation.has_changed().is_ok()
            && self.active.has_changed().is_ok()
    }
}

enum Action {
    Shutdown,
    Check,
    Get(String),
    Put(String, Vec<u8>, WriteValidity, Option<OwnedSemaphorePermit>),
    Clear,
    Trim,
    Remove(String),
}
struct Request {
    action: Action,
    reply: Option<oneshot::Sender<CacheResult<Option<Vec<u8>>>>>,
}

pub struct DiskCache {
    sender: mpsc::SyncSender<Request>,
    stopping: Arc<std::sync::atomic::AtomicBool>,
    write_budget: Arc<Semaphore>,
    limit: Arc<AtomicUsize>,
    worker: std::sync::Mutex<Option<std::thread::JoinHandle<()>>>,
}
impl DiskCache {
    pub fn start(directory: PathBuf, limit_gib: u32) -> CacheResult<Self> {
        if !(1..=100).contains(&limit_gib) {
            return Err(AppError::contract());
        }
        let initial_limit = limit_gib as usize * GIB_BYTES;
        let (sender, receiver) = mpsc::sync_channel::<Request>(QUEUE_LIMIT);
        let stopping = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stopping = stopping.clone();
        let limit = Arc::new(AtomicUsize::new(initial_limit));
        let current_limit = limit.clone();
        let worker = std::thread::Builder::new()
            .name("wallpaper-preview-cache".into())
            .spawn(move || {
                let mut cache = FileCache::open(directory, initial_limit, DISK_ENTRIES);
                let mut reported = false;
                while let Ok(request) = receiver.recv() {
                    if matches!(request.action, Action::Shutdown) {
                        break;
                    }
                    let cancelled = || {
                        request
                            .reply
                            .as_ref()
                            .is_some_and(oneshot::Sender::is_closed)
                    };
                    if cancelled() {
                        if worker_stopping.load(Ordering::Acquire) {
                            break;
                        }
                        continue;
                    }
                    let is_put = matches!(request.action, Action::Put(..));
                    let result = match &mut cache {
                        Ok(cache) => {
                            let limit = current_limit.load(Ordering::Acquire);
                            let resized = if cache.max_bytes != limit {
                                cache.max_bytes = limit;
                                cache.trim(0, 0)
                            } else {
                                Ok(())
                            };
                            resized.and_then(|()| match request.action {
                                Action::Shutdown => unreachable!(),
                                Action::Check => {
                                    cache.check_paths()?;
                                    cache
                                        .connection
                                        .query_row("SELECT 1 FROM previews LIMIT 1", [], |row| {
                                            row.get::<_, i32>(0)
                                        })
                                        .optional()
                                        .map(|_| None)
                                        .map_err(failure)
                                }
                                Action::Get(url) => cache.get(&url),
                                Action::Put(url, body, validity, _budget) => cache
                                    .put(&url, &body, || !cancelled() && validity.valid())
                                    .map(|()| None),
                                Action::Clear => cache.clear().map(|()| None),
                                Action::Trim => Ok(None),
                                Action::Remove(key) => cache.remove_key(&key).map(|()| None),
                            })
                        }
                        Err(error) => Err(error.clone()),
                    };
                    if let Err(error) = &result
                        && error.code != "cancelled"
                    {
                        // 单次后台写入失败（如瞬时磁盘满）在缓存目录/索引仍完好时不永久瘫痪整套缓存。
                        let fatal = !is_put
                            || cache
                                .as_ref()
                                .is_ok_and(|healthy| healthy.check_paths().is_err());
                        if fatal {
                            if !reported {
                                eprintln!("预览磁盘缓存不可用；读取可继续使用内存缓存或网络");
                                reported = true;
                            }
                            cache = Err(error.clone());
                        }
                    }
                    if let Some(reply) = request.reply {
                        let _ = reply.send(result);
                    }
                    if worker_stopping.load(Ordering::Acquire) {
                        break;
                    }
                }
                if let Ok(ref db) = cache {
                    let _ = db
                        .connection
                        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
                }
                drop(cache);
            })
            .map_err(failure)?;
        Ok(Self {
            sender,
            stopping,
            write_budget: Arc::new(Semaphore::new(WRITE_BUDGET)),
            limit,
            worker: std::sync::Mutex::new(Some(worker)),
        })
    }
    pub(crate) fn shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
        let _ = self.sender.try_send(Request {
            action: Action::Shutdown,
            reply: None,
        });
    }
    pub(crate) fn take_worker_handle(&self) -> Option<std::thread::JoinHandle<()>> {
        self.worker.lock().ok().and_then(|mut guard| guard.take())
    }
    async fn request(&self, action: Action) -> CacheResult<Option<Vec<u8>>> {
        let (reply, result) = oneshot::channel();
        self.sender
            .try_send(Request {
                action,
                reply: Some(reply),
            })
            .map_err(failure)?;
        result.await.map_err(failure)?
    }
    pub async fn get(&self, url: String) -> CacheResult<Option<Vec<u8>>> {
        self.request(Action::Get(url)).await
    }
    pub fn enqueue_write(&self, url: String, body: &[u8], validity: WriteValidity) {
        if !validity.valid() || body.len() > WRITE_BUDGET || body.len() > MAX_INDEXED_BYTES {
            return;
        }
        let charge = body.len().max(MIN_WRITE_CHARGE) as u32;
        if let Ok(budget) = self.write_budget.clone().try_acquire_many_owned(charge) {
            let _ = self.sender.try_send(Request {
                action: Action::Put(url, body.to_vec(), validity, Some(budget)),
                reply: None,
            });
        }
    }
    #[cfg(test)]
    pub async fn put(
        &self,
        url: String,
        body: Vec<u8>,
        validity: WriteValidity,
    ) -> CacheResult<()> {
        self.request(Action::Put(url, body, validity, None))
            .await
            .map(|_| ())
    }
    pub async fn clear(&self) -> CacheResult<()> {
        self.request(Action::Clear).await.map(|_| ())
    }
    pub async fn check(&self) -> CacheResult<()> {
        // 在同一有界工作线程确认索引可用，不读取图片或触发网络。
        self.request(Action::Check).await.map(|_| ())
    }
    pub async fn set_limit_gib(&self, limit: u32) -> CacheResult<()> {
        if !(1..=100).contains(&limit) {
            return Err(AppError::new(
                "invalid_input",
                "缓存大小须为 1–100 GB 的整数",
            ));
        }
        self.limit
            .store(limit as usize * GIB_BYTES, Ordering::Release);
        self.request(Action::Trim).await.map(|_| ())
    }
    pub async fn remove(&self, key: String) -> CacheResult<()> {
        self.request(Action::Remove(key)).await.map(|_| ())
    }

    #[cfg(test)]
    pub(super) fn stop(self) {
        let worker = self.take_worker_handle();
        drop(self.sender);
        if let Some(worker) = worker {
            worker.join().unwrap();
        }
    }
}

#[cfg(test)]
pub(super) struct TestDirectory(pub PathBuf);
#[cfg(test)]
impl TestDirectory {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-previews-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
#[cfg(test)]
impl Drop for TestDirectory {
    fn drop(&mut self) {
        crate::platform::files::remove_test_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "定向缓存索引性能测量，不代表真实图片或端到端帧时间"]
    fn measure_quota_lookup_at_entry_limit() {
        let directory = TestDirectory::new();
        let cache = open(&directory, 5 * GIB_BYTES, DISK_ENTRIES);
        let tx = cache.connection.unchecked_transaction().unwrap();
        {
            let mut insert = tx
                .prepare("INSERT INTO previews VALUES (?1,?2,4096,?3)")
                .unwrap();
            let checksum = digest(&body(1));
            for id in 0..DISK_ENTRIES {
                insert
                    .execute(params![url(id as u64), checksum, (id + 1) as i64])
                    .unwrap();
            }
        }
        tx.commit().unwrap();
        assert_usage(&cache);
        let measure = |sql: &str| {
            let mut query = cache.connection.prepare(sql).unwrap();
            let start = std::time::Instant::now();
            for _ in 0..1000 {
                let usage: (i64, i64) = query
                    .query_row([], |row| Ok((row.get(0)?, row.get(1)?)))
                    .unwrap();
                std::hint::black_box(usage);
            }
            start.elapsed().as_micros()
        };
        let scan = measure("SELECT COALESCE(SUM(bytes),0),COUNT(*) FROM previews");
        let cached = measure("SELECT bytes,entries FROM cache_usage");
        eprintln!(
            "quota_lookup: entries={DISK_ENTRIES}, iterations=1000, scan_us={scan}, cached_us={cached}"
        );
    }
    fn assert_usage(cache: &FileCache) {
        let usage: (i64, i64) = cache
            .connection
            .query_row("SELECT bytes,entries FROM cache_usage", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        let actual: (i64, i64) = cache
            .connection
            .query_row(
                "SELECT COALESCE(SUM(bytes),0), COUNT(*) FROM previews",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(usage, actual);
    }

    #[test]
    fn replacing_at_capacity_preserves_unrelated_entries_and_exact_budget() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 8, 2);
        cache.put(&url(1), &body(1), || true).unwrap();
        cache.put(&url(2), &body(2), || true).unwrap();
        // 被替换条目可以是最旧的；不能因为重复计算容量而淘汰另一个条目。
        cache.put(&url(1), &body(9), || true).unwrap();
        assert_eq!(cache.get(&url(2)).unwrap(), Some(body(2)));
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(9)));
        assert_usage(&cache);
        let mut bigger = body(7);
        bigger.push(0);
        cache.put(&url(1), &bigger, || true).unwrap();
        assert_eq!(cache.get(&url(2)).unwrap(), None);
        assert_eq!(cache.get(&url(1)).unwrap(), Some(bigger));
        assert_usage(&cache);
    }

    #[test]
    fn quota_tracks_rollback_corruption_cancellation_clear_and_restart() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        let tx = cache.connection.unchecked_transaction().unwrap();
        tx.execute("DELETE FROM previews", []).unwrap();
        assert_usage(&cache);
        tx.rollback().unwrap();
        assert_usage(&cache);
        let path = cache.directory.join(filename(&url(1), &digest(&body(1))));
        fs::write(path, body(9)).unwrap();
        // 同摘要候选的旧文件损坏时，put 内部 get 会先删坏索引，再重新添加。
        cache.put(&url(1), &body(1), || true).unwrap();
        assert_usage(&cache);
        let mut calls = 0;
        assert!(
            cache
                .put(&url(2), &body(2), || {
                    calls += 1;
                    calls < 5
                })
                .is_err()
        );
        assert_usage(&cache);
        drop(cache);
        let mut cache = open(&directory, 100, 10);
        assert_usage(&cache);
        cache.clear().unwrap();
        assert_usage(&cache);
    }

    #[test]
    fn failed_batch_trim_rolls_back_quota_and_missing_bodies_are_recoverable() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        cache.put(&url(2), &body(2), || true).unwrap();
        let path = cache.directory.join(filename(&url(2), &digest(&body(2))));
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        cache.max_bytes = 0;
        assert!(cache.trim(0, 0).is_err());
        assert_eq!(cache.records().unwrap().len(), 2);
        assert_usage(&cache);
        fs::remove_dir(path).unwrap();
        assert_eq!(cache.get(&url(1)).unwrap(), None);
        assert_eq!(cache.get(&url(2)).unwrap(), None);
        assert_usage(&cache);
    }
    #[test]
    fn v1_index_migrates_without_discarding_previews_or_unknown_files() {
        let directory = TestDirectory::new();
        let root = directory.0.join("previews");
        fs::create_dir(&root).unwrap();
        let db = Connection::open(root.join("index.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE previews(url TEXT PRIMARY KEY,checksum TEXT NOT NULL,bytes INTEGER NOT NULL CHECK(bytes>0 AND bytes<=524288),touched INTEGER NOT NULL) STRICT; CREATE INDEX previews_lru ON previews(touched,url); PRAGMA user_version=1;").unwrap();
        db.execute(
            "INSERT INTO previews VALUES (?1,?2,?3,1)",
            params![url(1), digest(&body(1)), body(1).len() as i64],
        )
        .unwrap();
        fs::write(root.join(filename(&url(1), &digest(&body(1)))), body(1)).unwrap();
        fs::write(root.join("user-notes.txt"), b"keep").unwrap();
        drop(db);
        let cache = open(&directory, 100, 10);
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
        assert_eq!(
            cache
                .connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            2
        );
        assert_eq!(fs::read(root.join("user-notes.txt")).unwrap(), b"keep");
    }

    #[test]
    fn previews_jpeg_and_png_share_one_budget_and_shrinking_evicts_oldest() {
        use crate::core::image::FileFormat;
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 20, 10);
        let jpeg = viewer_key("declaration-a", FileFormat::Jpeg);
        let png = viewer_key("declaration-a", FileFormat::Png);
        assert_ne!(jpeg, png);
        assert_ne!(jpeg, viewer_key("declaration-b", FileFormat::Jpeg));
        cache.put(&url(1), &body(1), || true).unwrap();
        cache.put(&jpeg, &body(2), || true).unwrap();
        let png_body = b"\x89PNG\r\n\x1a\n";
        cache.put(&png, png_body, || true).unwrap();
        cache.get(&url(1)).unwrap();
        cache.max_bytes = 12;
        cache.trim(0, 0).unwrap();
        assert_eq!(cache.get(&jpeg).unwrap(), None);
        assert_eq!(cache.get(&png).unwrap(), Some(png_body.to_vec()));
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
        drop(cache);
        let cache = open(&directory, 12, 10);
        assert_eq!(cache.get(&png).unwrap(), Some(png_body.to_vec()));
        assert!(cache.get("viewer-png-../../outside").is_err());
    }

    #[tokio::test]
    async fn worker_applies_new_limit_before_next_read_and_rejects_invalid_sizes() {
        let directory = TestDirectory::new();
        let mut files = open(&directory, 100, 10);
        files.put(&url(1), &body(1), || true).unwrap();
        files.put(&url(2), &body(2), || true).unwrap();
        drop(files);
        let cache = DiskCache::start(directory.0.join("previews"), 5).unwrap();
        assert!(cache.set_limit_gib(0).await.is_err());
        assert!(cache.set_limit_gib(101).await.is_err());
        cache.limit.store(4, Ordering::Release);
        assert_eq!(cache.get(url(1)).await.unwrap(), None);
        assert_eq!(cache.get(url(2)).await.unwrap(), Some(body(2)));
        cache.stop();
    }
    fn url(id: u64) -> String {
        format!("https://assets.yande.re/data/preview/{id}.jpg")
    }
    fn body(id: u8) -> Vec<u8> {
        vec![0xff, 0xd8, 0xff, id]
    }
    fn open(directory: &TestDirectory, bytes: usize, entries: usize) -> FileCache {
        FileCache::open(directory.0.join("previews"), bytes, entries).unwrap()
    }

    #[test]
    fn restart_reuses_verified_body_and_exact_url_key() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        drop(cache);
        let cache = open(&directory, 100, 10);
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
        assert_eq!(cache.get(&url(2)).unwrap(), None);
        assert_eq!(cache.records().unwrap().len(), 1);
    }

    #[test]
    fn byte_and_entry_budgets_evict_lru_and_remain_bounded_after_replacement() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 8, 2);
        cache.put(&url(1), &body(1), || true).unwrap();
        cache.put(&url(2), &body(2), || true).unwrap();
        cache.get(&url(1)).unwrap();
        cache.put(&url(3), &body(3), || true).unwrap();
        assert_eq!(cache.get(&url(2)).unwrap(), None);
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
        cache.put(&url(1), &body(9), || true).unwrap();
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(9)));
        for id in 4..100 {
            cache.put(&url(id), &body(id as u8), || true).unwrap();
            assert!(cache.records().unwrap().len() <= 2);
            let files: Vec<_> = cache
                .files()
                .unwrap()
                .into_iter()
                .filter(|file| file.extension().is_some_and(|ext| ext == "jpg"))
                .collect();
            assert!(files.len() <= 2);
            assert!(
                files
                    .iter()
                    .map(|file| fs::metadata(file).unwrap().len())
                    .sum::<u64>()
                    <= 8
            );
        }
        drop(cache);
        let cache = open(&directory, 4, 1);
        assert_eq!(cache.records().unwrap().len(), 1);
        assert_eq!(cache.get(&url(99)).unwrap(), Some(body(99)));
    }

    #[test]
    fn corrupt_truncated_or_missing_body_is_a_miss_and_can_be_replaced() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        for id in 1..=3 {
            cache.put(&url(id), &body(id as u8), || true).unwrap();
            let path = cache
                .directory
                .join(filename(&url(id), &digest(&body(id as u8))));
            match id {
                1 => fs::write(path, body(99)).unwrap(), // 长度和 JPEG 前缀保持，仍须拒绝摘要不匹配。
                2 => fs::write(path, [0xff]).unwrap(),
                _ => fs::remove_file(path).unwrap(),
            }
            assert_eq!(cache.get(&url(id)).unwrap(), None);
            cache.put(&url(id), &body(id as u8), || true).unwrap();
            assert_eq!(cache.get(&url(id)).unwrap(), Some(body(id as u8)));
        }
    }

    #[test]
    fn crash_leftovers_and_dangling_index_recover_without_deleting_unknown_files() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        let root = directory.0.join("previews");
        fs::remove_file(root.join(filename(&url(1), &digest(&body(1))))).unwrap();
        let orphan = root.join(filename(&url(2), &digest(&body(2))));
        fs::write(&orphan, body(2)).unwrap();
        let part = root.join(filename(&url(3), &digest(&body(3))).replace(".jpg", ".part"));
        fs::write(&part, [0xff]).unwrap();
        fs::write(root.join("user.jpg"), b"keep").unwrap();
        fs::write(root.join("download.part"), b"keep").unwrap();
        drop(cache);
        let cache = open(&directory, 100, 10);
        assert!(cache.records().unwrap().is_empty());
        assert!(!orphan.exists() && !part.exists());
        assert_eq!(fs::read(root.join("user.jpg")).unwrap(), b"keep");
        assert_eq!(fs::read(root.join("download.part")).unwrap(), b"keep");
    }

    #[test]
    fn cancellation_at_each_publication_stage_leaves_no_body_or_index() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        for cancel_at in 1..=5 {
            let mut calls = 0;
            assert_eq!(
                cache
                    .put(&url(1), &body(1), || {
                        calls += 1;
                        calls < cancel_at
                    })
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            assert!(cache.records().unwrap().is_empty());
            assert!(cache.files().unwrap().iter().all(|path| {
                !path
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .ends_with(".jpg")
                    && !path
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .ends_with(".part")
            }));
        }
    }

    #[test]
    fn clear_preserves_business_siblings_unknown_files_and_index_schema() {
        let directory = TestDirectory::new();
        for name in [
            "wallpaper.sqlite3",
            "favorite.jpg",
            "wallpaper.jpg",
            "download.jpg",
        ] {
            fs::write(directory.0.join(name), b"business").unwrap();
        }
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        fs::write(cache.directory.join("user-notes.txt"), b"keep").unwrap();
        cache.clear().unwrap();
        assert_eq!(cache.get(&url(1)).unwrap(), None);
        assert_eq!(
            fs::read(cache.directory.join("user-notes.txt")).unwrap(),
            b"keep"
        );
        for name in [
            "wallpaper.sqlite3",
            "favorite.jpg",
            "wallpaper.jpg",
            "download.jpg",
        ] {
            assert_eq!(fs::read(directory.0.join(name)).unwrap(), b"business");
        }
        cache.put(&url(2), &body(2), || true).unwrap();
        assert_eq!(cache.get(&url(2)).unwrap(), Some(body(2)));
    }

    #[test]
    fn invalid_urls_bodies_and_oversized_entries_do_not_evict_good_cache() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 4, 1);
        cache.put(&url(1), &body(1), || true).unwrap();
        for invalid in [
            "../../secret",
            "https://assets.yande.re/data/preview/a.jpg?key=secret",
            "https://evil.test/a.jpg",
        ] {
            assert!(cache.put(invalid, &body(1), || true).is_err());
        }
        assert!(cache.put(&url(2), b"html", || true).is_err());
        let mut oversized = body(2);
        oversized.resize(providers::MAX_PREVIEW_BYTES + 1, 0);
        assert!(cache.put(&url(2), &oversized, || true).is_err());
        cache
            .put(&url(2), &[0xff, 0xd8, 0xff, 1, 2], || true)
            .unwrap();
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
    }

    #[test]
    fn newer_corrupt_or_unknown_index_is_preserved() {
        let directory = TestDirectory::new();
        let root = directory.0.join("newer");
        fs::create_dir(&root).unwrap();
        let db = Connection::open(root.join("index.sqlite3")).unwrap();
        db.execute_batch("PRAGMA user_version=3; CREATE TABLE future(value TEXT); INSERT INTO future VALUES ('keep');").unwrap();
        drop(db);
        assert!(
            matches!(FileCache::open(root.clone(), 100, 10), Err(error) if error.code == "cache_newer")
        );
        let db = Connection::open(root.join("index.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("SELECT value FROM future", [], |row| row
                .get::<_, String>(0))
                .unwrap(),
            "keep"
        );
        let root = directory.0.join("corrupt");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("index.sqlite3"), b"corrupt-original").unwrap();
        assert!(FileCache::open(root.clone(), 100, 10).is_err());
        assert_eq!(
            fs::read(root.join("index.sqlite3")).unwrap(),
            b"corrupt-original"
        );
        let root = directory.0.join("unknown");
        fs::create_dir(&root).unwrap();
        let db = Connection::open(root.join("index.sqlite3")).unwrap();
        db.execute_batch(
            "CREATE TABLE business(value TEXT); INSERT INTO business VALUES ('keep');",
        )
        .unwrap();
        drop(db);
        assert!(FileCache::open(root.clone(), 100, 10).is_err());
        let db = Connection::open(root.join("index.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("SELECT value FROM business", [], |row| row
                .get::<_, String>(0))
                .unwrap(),
            "keep"
        );
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE name='previews'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }

    #[test]
    fn second_process_cannot_compete_for_cache_files() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        assert!(FileCache::open(cache.directory.clone(), 100, 10).is_err());
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
        drop(cache);
        assert_eq!(
            open(&directory, 100, 10).get(&url(1)).unwrap(),
            Some(body(1))
        );
    }

    #[cfg(unix)]
    #[test]
    fn hard_linked_index_is_rejected_before_modifying_another_file() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        drop(cache);
        let index = directory.0.join("previews/index.sqlite3");
        let outside = directory.0.join("protected.sqlite3");
        fs::hard_link(&index, &outside).unwrap();
        let before = fs::read(&outside).unwrap();
        assert!(FileCache::open(directory.0.join("previews"), 100, 10).is_err());
        assert_eq!(fs::read(&outside).unwrap(), before);
    }

    #[test]
    fn external_super_journal_marker_is_rejected_without_sqlite_recovery_or_cleanup() {
        let directory = TestDirectory::new();
        drop(open(&directory, 100, 10));
        let root = directory.0.join("previews");
        let before = fs::read(root.join("index.sqlite3")).unwrap();
        let mut journal = vec![0; 64];
        journal.extend_from_slice(&1u32.to_be_bytes());
        journal.extend_from_slice(&0u32.to_be_bytes());
        journal.extend_from_slice(&[0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]);
        fs::write(root.join("index.sqlite3-journal"), &journal).unwrap();
        assert!(FileCache::open(root.clone(), 100, 10).is_err());
        assert_eq!(fs::read(root.join("index.sqlite3")).unwrap(), before);
        assert_eq!(
            fs::read(root.join("index.sqlite3-journal")).unwrap(),
            journal
        );
    }

    #[cfg(unix)]
    #[test]
    fn linked_sidecars_and_links_added_after_open_disable_cache_without_touching_targets() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        let root = directory.0.join("previews");
        let outside = directory.0.join("protected");
        for suffix in ["-journal", "-wal", "-shm"] {
            let path = root.join(format!("index.sqlite3{suffix}"));
            // EXCLUSIVE模式可能保留自己的journal；只新增其别名，不替换活动journal。
            let owned = path.exists();
            if owned {
                fs::hard_link(&path, &outside).unwrap();
            } else {
                fs::write(&outside, b"keep-sidecar").unwrap();
                fs::hard_link(&outside, &path).unwrap();
            }
            let before = fs::read(&outside).unwrap();
            assert!(cache.get(&url(1)).is_err());
            assert!(cache.put(&url(2), &body(2), || true).is_err());
            assert!(cache.clear().is_err());
            assert_eq!(fs::read(&outside).unwrap(), before);
            if !owned {
                fs::remove_file(path).unwrap();
            }
            fs::remove_file(&outside).unwrap();
        }
        fs::hard_link(root.join("index.sqlite3"), &outside).unwrap();
        let before = fs::read(&outside).unwrap();
        assert!(cache.clear().is_err());
        assert_eq!(fs::read(&outside).unwrap(), before);
        fs::remove_file(&outside).unwrap();
        assert_eq!(cache.get(&url(1)).unwrap(), Some(body(1)));
        drop(cache);
        fs::write(&outside, b"keep-sidecar").unwrap();
        for suffix in ["-journal", "-wal", "-shm"] {
            let path = root.join(format!("index.sqlite3{suffix}"));
            fs::hard_link(&outside, &path).unwrap();
            assert!(FileCache::open(root.clone(), 100, 10).is_err());
            assert_eq!(fs::read(&outside).unwrap(), b"keep-sidecar");
            fs::remove_file(path).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn replaced_index_is_rejected_even_when_the_new_file_is_regular() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        let root = directory.0.join("previews");
        let original = root.join("original.sqlite3");
        fs::rename(root.join("index.sqlite3"), &original).unwrap();
        fs::write(root.join("index.sqlite3"), b"replacement").unwrap();
        let before = fs::read(&original).unwrap();
        assert!(cache.get(&url(1)).is_err());
        assert!(cache.put(&url(2), &body(2), || true).is_err());
        assert!(cache.clear().is_err());
        assert_eq!(fs::read(&original).unwrap(), before);
        assert_eq!(
            fs::read(root.join("index.sqlite3")).unwrap(),
            b"replacement"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn directory_replacement_during_put_never_overwrites_replacement_files() {
        let directory = TestDirectory::new();
        // 既有索引重开后再写，避免只覆盖初始化时已打开journal的情况。
        drop(open(&directory, 100, 10));
        let mut cache = open(&directory, 100, 10);
        let root = directory.0.join("previews");
        let saved = directory.0.join("original");
        let name = filename(&url(1), &digest(&body(1)));
        let mut calls = 0;
        let _result = cache.put(&url(1), &body(1), || {
            calls += 1;
            if calls == 2 {
                fs::rename(&root, &saved).unwrap();
                fs::create_dir(&root).unwrap();
                fs::write(root.join(&name), b"replacement-body").unwrap();
                fs::write(
                    root.join(name.replace(".jpg", ".part")),
                    b"replacement-part",
                )
                .unwrap();
                fs::write(root.join("index.sqlite3"), b"replacement-index").unwrap();
            }
            true
        });
        assert!(calls >= 2);
        assert_eq!(fs::read(root.join(&name)).unwrap(), b"replacement-body");
        assert_eq!(
            fs::read(root.join(name.replace(".jpg", ".part"))).unwrap(),
            b"replacement-part"
        );
        assert_eq!(
            fs::read(root.join("index.sqlite3")).unwrap(),
            b"replacement-index"
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        assert!(cache.clear().is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replaced_cache_directory_cannot_read_or_clear_the_replacement() {
        let directory = TestDirectory::new();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        let root = directory.0.join("previews");
        fs::rename(&root, directory.0.join("original")).unwrap();
        fs::create_dir(&root).unwrap();
        let sentinel = root.join(filename(&url(1), &digest(&body(1))));
        fs::write(&sentinel, body(1)).unwrap();
        assert!(cache.get(&url(1)).is_err());
        assert!(cache.clear().is_err());
        assert_eq!(fs::read(&sentinel).unwrap(), body(1));
        assert!(
            directory
                .0
                .join("original")
                .join(sentinel.file_name().unwrap())
                .exists()
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_roots_index_and_body_are_not_followed() {
        use std::os::unix::fs::symlink;
        let directory = TestDirectory::new();
        fs::write(directory.0.join("outside"), body(1)).unwrap();
        let mut cache = open(&directory, 100, 10);
        cache.put(&url(1), &body(1), || true).unwrap();
        let path = cache.directory.join(filename(&url(1), &digest(&body(1))));
        fs::remove_file(&path).unwrap();
        symlink(directory.0.join("outside"), &path).unwrap();
        assert_eq!(cache.get(&url(1)).unwrap(), None);
        assert_eq!(fs::read(directory.0.join("outside")).unwrap(), body(1));
        let root = directory.0.join("linked-root");
        symlink(&cache.directory, &root).unwrap();
        assert!(FileCache::open(root, 100, 10).is_err());
        let root = directory.0.join("linked-index");
        fs::create_dir(&root).unwrap();
        symlink(directory.0.join("outside"), root.join("index.sqlite3")).unwrap();
        assert!(FileCache::open(root, 100, 10).is_err());
        assert_eq!(fs::read(directory.0.join("outside")).unwrap(), body(1));
    }

    #[tokio::test]
    async fn worker_queue_is_bounded_and_recovers_without_waiting_for_capacity() {
        let (sender, receiver) = mpsc::sync_channel(QUEUE_LIMIT);
        let cache = DiskCache {
            sender,
            stopping: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            write_budget: Arc::new(Semaphore::new(WRITE_BUDGET)),
            limit: Arc::new(AtomicUsize::new(5 * GIB_BYTES)),
            worker: std::sync::Mutex::new(None),
        };
        for _ in 0..QUEUE_LIMIT {
            let (reply, _) = oneshot::channel();
            cache
                .sender
                .try_send(Request {
                    action: Action::Clear,
                    reply: Some(reply),
                })
                .unwrap();
        }
        assert!(cache.get(url(1)).await.is_err());
        let _ = receiver.recv().unwrap();
        let (reply, _) = oneshot::channel();
        assert!(
            cache
                .sender
                .try_send(Request {
                    action: Action::Clear,
                    reply: Some(reply),
                })
                .is_ok()
        );
    }

    #[test]
    fn background_writes_leave_room_for_control_and_return_budget_when_dropped() {
        let (sender, receiver) = mpsc::sync_channel(QUEUE_LIMIT);
        let cache = DiskCache {
            sender,
            stopping: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            write_budget: Arc::new(Semaphore::new(WRITE_BUDGET)),
            limit: Arc::new(AtomicUsize::new(GIB_BYTES)),
            worker: std::sync::Mutex::new(None),
        };
        let (generation, current) = watch::channel(1);
        let (active, lease) = watch::channel(true);
        let enqueue = || {
            cache.enqueue_write(
                url(1),
                &body(1),
                WriteValidity {
                    generation: current.clone(),
                    expected: 1,
                    active: lease.clone(),
                },
            );
        };
        let limit = WRITE_BUDGET / MIN_WRITE_CHARGE;
        assert!(limit < QUEUE_LIMIT);
        for _ in 0..=limit {
            enqueue();
        }
        drop(receiver.try_recv().unwrap());
        enqueue();
        let writes: Vec<_> = receiver.try_iter().collect();
        assert_eq!(writes.len(), limit);
        active.send_replace(false);
        for request in writes {
            let Action::Put(_, _, validity, _budget) = request.action else {
                panic!("预期缓存写入");
            };
            assert!(!validity.valid());
        }
        assert_eq!(cache.write_budget.available_permits(), WRITE_BUDGET);
        assert_eq!(*generation.borrow(), 1);
    }

    #[test]
    fn queued_write_validity_rejects_release_generation_change_and_closed_session() {
        let (generation, current) = watch::channel(1);
        let (active, session) = watch::channel(true);
        let validity = WriteValidity {
            generation: current,
            expected: 1,
            active: session,
        };
        assert!(validity.valid());
        active.send_replace(false);
        assert!(!validity.valid());
        active.send_replace(true);
        generation.send_replace(2);
        assert!(!validity.valid());
        generation.send_replace(1);
        drop(active);
        assert!(!validity.valid());
    }

    #[tokio::test]
    async fn oversized_viewer_entry_is_skipped_without_poisoning_disk_cache() {
        use crate::core::image::FileFormat;
        let directory = TestDirectory::new();
        let cache = DiskCache::start(directory.0.join("previews"), 1).unwrap();
        let (generation, current) = watch::channel(1);
        let (active, lease) = watch::channel(true);
        let validity = || WriteValidity {
            generation: current.clone(),
            expected: 1,
            active: lease.clone(),
        };
        let mut oversized = vec![0u8; MAX_INDEXED_BYTES + 1024];
        oversized[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
        let big_key = viewer_key("huge-viewer", FileFormat::Jpeg);
        cache.enqueue_write(big_key.clone(), &oversized, validity());
        cache.put(url(1), body(1), validity()).await.unwrap();
        assert_eq!(cache.get(url(1)).await.unwrap(), Some(body(1)));
        assert_eq!(cache.get(big_key).await.unwrap(), None);
        assert!(cache.check().await.is_ok());
        drop((generation, active));
    }
}
