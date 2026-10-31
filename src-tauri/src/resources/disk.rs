use crate::{
    core::{AppError, Site},
    providers,
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};
use tokio::sync::{oneshot, watch};

pub const DISK_BYTES: usize = 128 * 1024 * 1024;
pub const DISK_ENTRIES: usize = 1024;
const QUEUE_LIMIT: usize = 32;
const SCAN_LIMIT: usize = 4096;
type CacheResult<T> = Result<T, AppError>;

fn failure<E>(_: E) -> AppError {
    AppError::new("preview_cache", "预览磁盘缓存不可用，业务数据未被清理")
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
    url.len() <= 4096 && providers::validate_preview(Site::Yandere, url).is_ok()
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
    #[cfg(target_os = "linux")]
    grant: std::sync::Arc<crate::downloads::directory::DirectoryGrant>,
}

fn private_regular(path: &Path) -> CacheResult<Option<fs::Metadata>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failure(error)),
    };
    if !metadata.is_file() {
        return Err(failure(()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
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
        #[cfg(target_os = "linux")]
        let grant =
            crate::downloads::directory::DirectoryGrant::open(&directory).map_err(failure)?;
        #[cfg(target_os = "linux")]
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
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(failure)?;
        if version > 1 {
            return Err(AppError::new(
                "cache_newer",
                "预览缓存来自较新版本，已保留并停止使用",
            ));
        }
        if version == 0 {
            let tables: i64 = connection.query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'",
                [], |row| row.get(0),
            ).map_err(failure)?;
            if tables != 0 {
                return Err(failure(()));
            }
        }
        // 此专用索引持有独占锁；第二个进程降为无磁盘缓存，不竞争文件提交／清理。
        connection
            .execute_batch(
                "PRAGMA locking_mode=EXCLUSIVE; PRAGMA synchronous=FULL; BEGIN EXCLUSIVE;",
            )
            .map_err(failure)?;
        if version == 0 {
            connection
                .execute_batch(
                    "CREATE TABLE previews (
                url TEXT PRIMARY KEY CHECK(length(url)<=4096),
                checksum TEXT NOT NULL CHECK(length(checksum)=64),
                bytes INTEGER NOT NULL CHECK(bytes>0 AND bytes<=524288),
                touched INTEGER NOT NULL CHECK(touched>0)
            ) STRICT;
            CREATE INDEX previews_lru ON previews(touched, url);
            PRAGMA user_version=1;",
                )
                .map_err(failure)?;
        }
        connection.execute_batch("COMMIT;").map_err(failure)?;
        let mut cache = Self {
            directory,
            #[cfg(target_os = "linux")]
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
        #[cfg(target_os = "linux")]
        self.grant.access().map_err(failure)?;
        check_index_files(&self.directory)?;
        let current =
            private_regular(&self.directory.join("index.sqlite3"))?.ok_or_else(|| failure(()))?;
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
        for (url, checksum, bytes) in self.records()? {
            let name = filename(&url, &checksum);
            let valid = valid_url(&url)
                && valid_digest(&checksum)
                && bytes > 0
                && bytes <= providers::MAX_PREVIEW_BYTES as i64
                && fs::symlink_metadata(self.directory.join(&name))
                    .is_ok_and(|metadata| metadata.is_file() && metadata.len() == bytes as u64);
            if valid {
                keep.insert(name);
            } else {
                self.connection
                    .execute("DELETE FROM previews WHERE url=?1", [url])
                    .map_err(failure)?;
            }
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

    fn trim(&self, extra_bytes: usize, extra_entries: usize) -> CacheResult<()> {
        loop {
            let (bytes, count): (i64, i64) = self
                .connection
                .query_row(
                    "SELECT COALESCE(SUM(bytes),0), COUNT(*) FROM previews",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(failure)?;
            if bytes.saturating_add(extra_bytes as i64) <= self.max_bytes as i64
                && count.saturating_add(extra_entries as i64) <= self.max_entries as i64
            {
                return Ok(());
            }
            let (url, checksum): (String, String) = self
                .connection
                .query_row(
                    "SELECT url, checksum FROM previews ORDER BY touched, url LIMIT 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(failure)?;
            self.remove(&url, &checksum)?;
        }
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
        if !valid_digest(&checksum)
            || expected <= 0
            || expected > providers::MAX_PREVIEW_BYTES as i64
        {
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
                .take(providers::MAX_PREVIEW_BYTES as u64 + 1)
                .read_to_end(&mut body)
                .map_err(failure)?;
            if body.len() as i64 != expected
                || !body.starts_with(&[0xff, 0xd8, 0xff])
                || digest(&body) != checksum
            {
                return Err(failure(()));
            }
            Ok(body)
        })();
        match body {
            Ok(body) => {
                self.connection
                    .execute(
                        "UPDATE previews SET touched=?1 WHERE url=?2",
                        params![self.tick()?, url],
                    )
                    .map_err(failure)?;
                Ok(Some(body))
            }
            Err(_) => {
                self.remove(url, &checksum)?;
                Ok(None)
            }
        }
    }

    fn put(&mut self, url: &str, body: &[u8], mut valid: impl FnMut() -> bool) -> CacheResult<()> {
        self.check_paths()?;
        if !valid() {
            return Err(AppError::cancelled());
        }
        if !valid_url(url)
            || !body.starts_with(&[0xff, 0xd8, 0xff])
            || body.len() > providers::MAX_PREVIEW_BYTES
        {
            return Err(failure(()));
        }
        if body.len() > self.max_bytes || self.max_entries == 0 {
            return Ok(());
        }
        let checksum = digest(body);
        let old: Option<String> = self
            .connection
            .query_row("SELECT checksum FROM previews WHERE url=?1", [url], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failure)?;
        if old.as_deref() == Some(&checksum) && self.get(url)?.is_some() {
            return Ok(());
        }
        self.trim(body.len(), 1)?;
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
        file.sync_all().map_err(failure)?;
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
    pub authority: Option<std::sync::Arc<crate::accounts::AccountPreviewScope>>,
    pub generation: watch::Receiver<u64>,
    pub expected: u64,
    pub active: watch::Receiver<bool>,
}
impl WriteValidity {
    fn valid(&self) -> bool {
        *self.generation.borrow() == self.expected
            && self
                .authority
                .as_ref()
                .is_none_or(|scope| scope.is_current())
            && *self.active.borrow()
            && self.generation.has_changed().is_ok()
            && self.active.has_changed().is_ok()
    }
}

enum Action {
    Get(String),
    Put(String, Vec<u8>, WriteValidity),
    Clear,
}
struct Request {
    action: Action,
    reply: oneshot::Sender<CacheResult<Option<Vec<u8>>>>,
}

pub struct DiskCache {
    sender: mpsc::SyncSender<Request>,
    _worker: Option<std::thread::JoinHandle<()>>,
}
impl DiskCache {
    pub fn start(directory: PathBuf) -> CacheResult<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Request>(QUEUE_LIMIT);
        let worker = std::thread::Builder::new()
            .name("wallpaper-preview-cache".into())
            .spawn(move || {
                let mut cache = FileCache::open(directory, DISK_BYTES, DISK_ENTRIES);
                let mut reported = false;
                while let Ok(request) = receiver.recv() {
                    if request.reply.is_closed() {
                        continue;
                    }
                    let result = match &mut cache {
                        Ok(cache) => match request.action {
                            Action::Get(url) => cache.get(&url),
                            Action::Put(url, body, validity) => cache
                                .put(&url, &body, || {
                                    !request.reply.is_closed() && validity.valid()
                                })
                                .map(|()| None),
                            Action::Clear => cache.clear().map(|()| None),
                        },
                        Err(error) => Err(error.clone()),
                    };
                    if result
                        .as_ref()
                        .is_err_and(|error| error.code != "cancelled")
                        && !reported
                    {
                        eprintln!("预览磁盘缓存不可用；读取可继续使用内存缓存或网络");
                        reported = true;
                    }
                    if let Err(error) = &result
                        && error.code != "cancelled"
                    {
                        cache = Err(error.clone());
                    }
                    let _ = request.reply.send(result);
                }
            })
            .map_err(failure)?;
        Ok(Self {
            sender,
            _worker: Some(worker),
        })
    }
    async fn request(&self, action: Action) -> CacheResult<Option<Vec<u8>>> {
        let (reply, result) = oneshot::channel();
        self.sender
            .try_send(Request { action, reply })
            .map_err(failure)?;
        result.await.map_err(failure)?
    }
    pub async fn get(&self, url: String) -> CacheResult<Option<Vec<u8>>> {
        self.request(Action::Get(url)).await
    }
    pub async fn put(
        &self,
        url: String,
        body: Vec<u8>,
        validity: WriteValidity,
    ) -> CacheResult<()> {
        self.request(Action::Put(url, body, validity))
            .await
            .map(|_| ())
    }
    pub async fn clear(&self) -> CacheResult<()> {
        self.request(Action::Clear).await.map(|_| ())
    }

    #[cfg(test)]
    pub(super) fn stop(self) {
        drop(self.sender);
        if let Some(worker) = self._worker {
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
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        db.execute_batch("PRAGMA user_version=2; CREATE TABLE future(value TEXT); INSERT INTO future VALUES ('keep');").unwrap();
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
            _worker: None,
        };
        for _ in 0..QUEUE_LIMIT {
            let (reply, _) = oneshot::channel();
            cache
                .sender
                .try_send(Request {
                    action: Action::Clear,
                    reply,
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
                    reply
                })
                .is_ok()
        );
    }

    #[test]
    fn queued_write_validity_rejects_release_generation_change_and_closed_session() {
        let (generation, current) = watch::channel(1);
        let (active, session) = watch::channel(true);
        let validity = WriteValidity {
            authority: None,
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
    async fn queued_account_write_is_invalid_after_logout_even_if_image_lease_is_active() {
        use crate::{
            accounts::AccountCollections,
            auth::{AccountIdentity, IdentityEvidence},
            core::{Rating, Site},
            storage::{Storage, mirror::MirrorQuery},
        };
        let folder = TestDirectory::new();
        let manager = AccountCollections::new(Storage::start(folder.0.join("database")).unwrap());
        let attempt = manager.begin_login(Site::Yandere, Some(101)).await.unwrap();
        manager
            .complete_login(
                attempt,
                IdentityEvidence::Authenticated(AccountIdentity {
                    site: Site::Yandere,
                    remote_user_id: 101,
                }),
            )
            .await
            .unwrap();
        let (_, scope) = manager
            .preview_page(
                Site::Yandere,
                MirrorQuery {
                    rating: Rating::All,
                    favorites_only: true,
                    before: None,
                    limit: 24,
                },
            )
            .await
            .unwrap();
        let (_generation, current) = watch::channel(1);
        let (_active, session) = watch::channel(true);
        let validity = WriteValidity {
            authority: Some(scope),
            generation: current,
            expected: 1,
            active: session,
        };
        assert!(validity.valid());
        manager.logout(Site::Yandere).await.unwrap();
        assert!(!validity.valid());
    }
}
