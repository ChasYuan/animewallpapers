//! 数据库快照与隔离恢复演练；不包含图片文件，不提供覆盖恢复入口。
use super::{Database, MIGRATIONS, Storage, storage_error};
use crate::core::AppError;
pub use crate::core::recovery::SnapshotSummary;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
pub mod files;
pub mod profiles;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_SNAPSHOTS: usize = 8;
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotManifest {
    pub format_version: u32,
    pub id: String,
    pub created_at: u64,
    pub schema_version: u32,
    pub bytes: u64,
    pub sha256: String,
}
pub(super) trait SnapshotSource {
    fn snapshot_id(&self) -> &str;
    fn matches(&self, manifest: &SnapshotManifest) -> bool;
}
impl SnapshotSource for SnapshotManifest {
    fn snapshot_id(&self) -> &str {
        &self.id
    }
    fn matches(&self, manifest: &SnapshotManifest) -> bool {
        self == manifest
    }
}
// 既有存储单元夹具按ID定位；生产入口必须携带完整快照基线。
#[cfg(test)]
impl SnapshotSource for str {
    fn snapshot_id(&self) -> &str {
        self
    }
    fn matches(&self, manifest: &SnapshotManifest) -> bool {
        self == manifest.id
    }
}
#[cfg(test)]
impl SnapshotSource for String {
    fn snapshot_id(&self) -> &str {
        self
    }
    fn matches(&self, manifest: &SnapshotManifest) -> bool {
        self == &manifest.id
    }
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotReceipt {
    #[serde(flatten)]
    pub manifest: SnapshotManifest,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<SnapshotSummary>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotRehearsal {
    pub id: String,
    pub sha256: String,
    pub source_schema_version: u32,
    pub restored_schema_version: u32,
    pub summary: SnapshotSummary,
    pub sessions_revoked: bool,
    pub work_paused: bool,
    pub temporary_copy_removed: bool,
}

pub(super) fn summary(connection: &Connection) -> Result<SnapshotSummary, AppError> {
    let transaction = connection
        .unchecked_transaction()
        .map_err(|_| error("snapshot_corrupt"))?;
    let count = |sql| {
        transaction
            .query_row(sql, [], |row| row.get::<_, i64>(0))
            .map_err(|_| error("snapshot_corrupt"))
            .and_then(|value| u64::try_from(value).map_err(|_| error("snapshot_corrupt")))
    };
    let found = SnapshotSummary {
        local_favorites: count("SELECT count(*) FROM local_favorites")?,
        search_history: count("SELECT count(*) FROM search_history")?,
        view_history: count("SELECT count(*) FROM view_history")?,
        saved_searches: count("SELECT count(*) FROM saved_searches")?,
        mirror_records: count("SELECT count(*) FROM account_mirror")?,
        sync_records: count("SELECT count(*) FROM sync_operations")?,
        download_records: count("SELECT count(*) FROM downloads")?,
    };
    transaction
        .commit()
        .map_err(|_| error("snapshot_corrupt"))?;
    Ok(found)
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotList {
    pub items: Vec<SnapshotReceipt>,
    pub incomplete_count: u32,
    pub unreadable_count: u32,
}
fn error(code: &'static str) -> AppError {
    AppError::new(
        code,
        "数据库快照未确认完成；原数据和已有快照保留，请刷新列表或核验",
    )
}
fn valid_id(id: &str) -> bool {
    if id.len() > 64 {
        return false;
    }
    let parts: Vec<_> = id.split('-').collect();
    parts.len() == 3
        && parts[0] == "snapshot"
        && (1..=16).contains(&parts[1].len())
        && (1..=20).contains(&parts[2].len())
        && parts[1..]
            .iter()
            .all(|value| value.bytes().all(|c| c.is_ascii_digit()))
}
fn private_directory(path: &Path) -> Result<(), AppError> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && !metadata.file_type().is_dir()
    {
        return Err(error("snapshot_path"));
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|_| error("snapshot_file"))
}
fn new_file(path: &Path) -> Result<File, AppError> {
    let mut options = File::options();
    options.write(true).read(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|_| error("snapshot_file"))
}
fn regular(path: &Path, limit: u64) -> Result<(), AppError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| error("snapshot_file"))?;
    if !metadata.file_type().is_file()
        || crate::platform::files::is_symlink_or_reparse(&metadata)
        || metadata.len() > limit
    {
        return Err(error("snapshot_path"));
    }
    #[cfg(any(unix, windows))]
    {
        let id = crate::platform::files::path_identity(path).map_err(|_| error("snapshot_path"))?;
        if id.links != 1 {
            return Err(error("snapshot_path"));
        }
    }
    Ok(())
}
fn directory(path: &Path) -> Result<(), AppError> {
    if !fs::symlink_metadata(path)
        .map_err(|_| error("snapshot_file"))?
        .file_type()
        .is_dir()
    {
        return Err(error("snapshot_path"));
    }
    Ok(())
}
fn hash(path: &Path) -> Result<String, AppError> {
    regular(path, MAX_BYTES)?;
    let mut file = File::open(path).map_err(|_| error("snapshot_file"))?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut bytes = 0;
    loop {
        let read = file.read(&mut buffer).map_err(|_| error("snapshot_file"))?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        if bytes > MAX_BYTES {
            return Err(error("snapshot_limit"));
        }
        digest.update(&buffer[..read]);
    }
    Ok(format!("{:x}", digest.finalize()))
}
fn inspect(path: &Path, version: u32) -> Result<(), AppError> {
    regular(path, MAX_BYTES)?;
    standalone_database(path)?;
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| error("snapshot_corrupt"))?;
    let check: String = connection
        .pragma_query_value(None, "quick_check", |r| r.get(0))
        .map_err(|_| error("snapshot_corrupt"))?;
    let found: u32 = connection
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|_| error("snapshot_corrupt"))?;
    let mut statement = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(|_| error("snapshot_corrupt"))?;
    if check != "ok"
        || found != version
        || statement
            .query([])
            .map_err(|_| error("snapshot_corrupt"))?
            .next()
            .map_err(|_| error("snapshot_corrupt"))?
            .is_some()
    {
        return Err(error("snapshot_corrupt"));
    }
    Ok(())
}
fn standalone_database(path: &Path) -> Result<(), AppError> {
    // 回执只签认单个主文件，不能悄悄合并未纳入摘要的 WAL／恢复日志。
    let mut header = [0; 20];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| error("snapshot_corrupt"))?;
    if &header[..16] != b"SQLite format 3\0" || header[18] != 1 || header[19] != 1 {
        return Err(error("snapshot_corrupt"));
    }
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        match fs::symlink_metadata(PathBuf::from(name)) {
            Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(error("snapshot_corrupt")),
        }
    }
    Ok(())
}
fn receipt(root: &Path, id: &str) -> Result<SnapshotReceipt, AppError> {
    if !valid_id(id) {
        return Err(error("invalid_input"));
    }
    directory(root)?;
    let folder = root.join(id);
    directory(&folder)?;
    let metadata = folder.join("receipt.json");
    regular(&metadata, 4096)?;
    let mut bytes = Vec::new();
    File::open(&metadata)
        .map_err(|_| error("snapshot_file"))?
        .take(4097)
        .read_to_end(&mut bytes)
        .map_err(|_| error("snapshot_file"))?;
    if bytes.len() > 4096 {
        return Err(error("snapshot_limit"));
    }
    let manifest: SnapshotManifest =
        serde_json::from_slice(&bytes).map_err(|_| error("snapshot_corrupt"))?;
    let database = folder.join("database.sqlite3");
    regular(&database, MAX_BYTES)?;
    if manifest.id != id
        || manifest.format_version != 1
        || manifest.schema_version == 0
        || manifest.schema_version as usize > MIGRATIONS.len()
        || manifest.created_at > 9_007_199_254_740_991
        || manifest.bytes == 0
        || manifest.bytes > MAX_BYTES
        || fs::metadata(&database)
            .map_err(|_| error("snapshot_file"))?
            .len()
            != manifest.bytes
        || manifest.sha256.len() != 64
        || !manifest
            .sha256
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(error("snapshot_corrupt"));
    }
    Ok(SnapshotReceipt {
        manifest,
        summary: None,
        path: database
            .to_str()
            .ok_or_else(|| error("snapshot_path"))?
            .into(),
    })
}
pub(super) fn list(root: &Path) -> Result<SnapshotList, AppError> {
    if !root.is_absolute() {
        return Err(error("snapshot_path"));
    }
    if matches!(fs::symlink_metadata(root),Err(error) if error.kind()==std::io::ErrorKind::NotFound)
    {
        return Ok(SnapshotList {
            items: vec![],
            incomplete_count: 0,
            unreadable_count: 0,
        });
    }
    directory(root)?;
    let mut items = Vec::new();
    let mut incomplete_count = 0;
    let mut unreadable_count = 0;
    let mut visited = 0;
    for entry in fs::read_dir(root).map_err(|_| error("snapshot_file"))? {
        visited += 1;
        if visited > 64 {
            return Err(error("snapshot_limit"));
        }
        let entry = entry.map_err(|_| error("snapshot_file"))?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| error("snapshot_path"))?;
        if !valid_id(name) {
            continue;
        }
        if directory(&entry.path()).is_err() {
            unreadable_count += 1;
        } else if entry
            .path()
            .join("receipt.json")
            .try_exists()
            .map_err(|_| error("snapshot_file"))?
        {
            match receipt(root, name) {
                Ok(found) => items.push(found),
                Err(_) => unreadable_count += 1,
            }
        } else {
            incomplete_count += 1;
        }
        if items.len() + incomplete_count as usize + unreadable_count as usize > MAX_SNAPSHOTS {
            return Err(error("snapshot_limit"));
        }
    }
    items.sort_by(|a, b| {
        b.manifest
            .created_at
            .cmp(&a.manifest.created_at)
            .then_with(|| b.manifest.id.cmp(&a.manifest.id))
    });
    Ok(SnapshotList {
        items,
        incomplete_count,
        unreadable_count,
    })
}
pub(super) fn verify(
    root: &Path,
    selected: &(impl SnapshotSource + ?Sized),
) -> Result<SnapshotReceipt, AppError> {
    let id = selected.snapshot_id();
    let mut found = receipt(root, id)?;
    if !selected.matches(&found.manifest) {
        return Err(error("snapshot_changed"));
    }
    let path = Path::new(&found.path);
    if hash(path)? != found.manifest.sha256 {
        return Err(error("snapshot_corrupt"));
    }
    inspect(path, found.manifest.schema_version)?;
    // 旧版本缺少部分业务表；不迁移备份，不把未检查的表冒称为空。
    // 13→14仅增加下载变体列，七类业务计数查询保持兼容，不迁移源快照。
    if found.manifest.schema_version >= 13
        && found.manifest.schema_version as usize <= MIGRATIONS.len()
    {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| error("snapshot_corrupt"))?;
        found.summary = Some(summary(&connection)?);
        // 摘要查询前后均校验回执摘要；外部修改时不发布核验结果。
        standalone_database(path)?;
        if hash(path)? != found.manifest.sha256 {
            return Err(error("snapshot_corrupt"));
        }
    }
    if receipt(root, id)?.manifest != found.manifest {
        return Err(error("snapshot_changed"));
    }
    Ok(found)
}

// 仅清理本次 create_new 建立的目录及已知 SQLite 文件；不递归删除其他内容。
struct RehearsalCopy {
    path: PathBuf,
    database_name: &'static str,
    removed: bool,
}
impl RehearsalCopy {
    fn remove(&mut self) -> Result<(), AppError> {
        if self.removed {
            return Ok(());
        }
        for name in [
            self.database_name.to_string(),
            format!("{}-wal", self.database_name),
            format!("{}-shm", self.database_name),
            format!("{}-journal", self.database_name),
        ] {
            match fs::remove_file(self.path.join(name)) {
                Ok(()) => {}
                Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(error("snapshot_rehearsal_cleanup")),
            }
        }
        match fs::remove_dir(&self.path) {
            Ok(()) => {
                self.removed = true;
                Ok(())
            }
            Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => {
                self.removed = true;
                Ok(())
            }
            Err(_) => Err(error("snapshot_rehearsal_cleanup")),
        }
    }
}
impl Drop for RehearsalCopy {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

pub(super) fn rehearse(
    root: &Path,
    selected: &(impl SnapshotSource + ?Sized),
) -> Result<SnapshotRehearsal, AppError> {
    if !root.is_absolute() {
        return Err(error("snapshot_path"));
    }
    let source = verify(root, selected)?;
    let folder = root.join(format!(
        ".rehearsal-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&folder)
        .map_err(|_| error("snapshot_file"))?;
    let mut temporary = RehearsalCopy {
        path: folder,
        database_name: "database.sqlite3",
        removed: false,
    };
    let path = temporary.path.join("database.sqlite3");
    let result = (|| {
        let mut input = File::open(&source.path)
            .map_err(|_| error("snapshot_file"))?
            .take(MAX_BYTES + 1);
        let mut output = new_file(&path)?;
        let bytes = std::io::copy(&mut input, &mut output).map_err(|_| error("snapshot_file"))?;
        output.sync_all().map_err(|_| error("snapshot_file"))?;
        drop(output);
        if bytes != source.manifest.bytes || hash(&path)? != source.manifest.sha256 {
            return Err(error("snapshot_corrupt"));
        }
        inspect(&path, source.manifest.schema_version)?;
        // 在副本上走真实启动迁移／中断恢复，不启动资源／网络／账号工作器。
        let database = Database::open(&path).map_err(|_| error("snapshot_rehearsal_failed"))?;
        let connection = &database.connection;
        // 恢复演练副本不继承外部目录权限；原始快照与源数据库保持不变。
        database
            .save_download_directory_permission(None)
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        if database
            .download_directory_permission()
            .map_err(|_| error("snapshot_rehearsal_failed"))?
            .is_some()
        {
            return Err(error("snapshot_rehearsal_failed"));
        }
        let version: u32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let check: String = connection
            .pragma_query_value(None, "quick_check", |row| row.get(0))
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let has_foreign_error = connection
            .prepare("PRAGMA foreign_key_check")
            .map_err(|_| error("snapshot_rehearsal_failed"))?
            .exists([])
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let active_sessions: i64 = connection
            .query_row(
                "SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let active_work: i64 = connection.query_row("SELECT (SELECT count(*) FROM account_scans WHERE state='scanning') + (SELECT count(*) FROM sync_operations WHERE state IN ('pending','submitting')) + (SELECT count(*) FROM downloads WHERE state IN ('pending','transferring') OR (state='completed' AND needs_verification=0))", [], |row| row.get(0)).map_err(|_| error("snapshot_rehearsal_failed"))?;
        let restored_summary = summary(connection)?;
        if check != "ok"
            || has_foreign_error
            || version as usize != MIGRATIONS.len()
            || active_sessions != 0
            || active_work != 0
            || source
                .summary
                .as_ref()
                .is_some_and(|before| before != &restored_summary)
        {
            return Err(error("snapshot_rehearsal_failed"));
        }
        database
            .settings()
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        drop(database);
        // 演练期间源文件发生变化则不宣称该快照可恢复。
        let confirmed = verify(root, selected)?;
        if confirmed.manifest != source.manifest {
            return Err(error("snapshot_corrupt"));
        }
        Ok(SnapshotRehearsal {
            id: source.manifest.id,
            sha256: source.manifest.sha256,
            source_schema_version: source.manifest.schema_version,
            restored_schema_version: version,
            summary: restored_summary,
            sessions_revoked: true,
            work_paused: true,
            temporary_copy_removed: true,
        })
    })();
    // 清理失败不能发布成功；丢弃 Future 也由实际存储线程完成收尾。
    temporary.remove()?;
    result
}
impl Database {
    pub(super) fn create_snapshot(&mut self, root: &Path) -> Result<SnapshotReceipt, AppError> {
        if !root.is_absolute() {
            return Err(error("snapshot_path"));
        }
        private_directory(root)?;
        let existing = list(root)?;
        if existing.items.len()
            + existing.incomplete_count as usize
            + existing.unreadable_count as usize
            >= MAX_SNAPSHOTS
        {
            return Err(error("snapshot_capacity"));
        }
        let pages: i64 = self
            .connection
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .map_err(storage_error)?;
        let size: i64 = self
            .connection
            .pragma_query_value(None, "page_size", |r| r.get(0))
            .map_err(storage_error)?;
        if pages <= 0
            || size <= 0
            || pages
                .checked_mul(size)
                .is_none_or(|bytes| bytes > MAX_BYTES as i64)
        {
            return Err(error("snapshot_limit"));
        }
        let timestamp = u64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| error("snapshot_file"))?
                .as_millis(),
        )
        .map_err(|_| error("snapshot_file"))?;
        if timestamp > 9_007_199_254_740_991 {
            return Err(error("snapshot_file"));
        }
        let id = format!(
            "snapshot-{timestamp}-{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = root.join(&id);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&folder)
            .map_err(|_| error("snapshot_file"))?;
        let database = folder.join("database.sqlite3");
        let pending = folder.join(".receipt.pending");
        let published = folder.join("receipt.json");
        let result = (|| {
            let file = new_file(&database)?;
            self.connection
                .execute(
                    "VACUUM main INTO ?1",
                    [database.to_str().ok_or_else(|| error("snapshot_path"))?],
                )
                .map_err(|_| error("snapshot_file"))?;
            file.sync_all().map_err(|_| error("snapshot_file"))?;
            let version: u32 = self
                .connection
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(storage_error)?;
            inspect(&database, version)?;
            let manifest = SnapshotManifest {
                format_version: 1,
                id: id.clone(),
                created_at: timestamp,
                schema_version: version,
                bytes: file.metadata().map_err(|_| error("snapshot_file"))?.len(),
                sha256: hash(&database)?,
            };
            let mut output = new_file(&pending)?;
            output
                .write_all(&serde_json::to_vec(&manifest).map_err(|_| error("snapshot_file"))?)
                .map_err(|_| error("snapshot_file"))?;
            output.sync_all().map_err(|_| error("snapshot_file"))?;
            drop(output);
            crate::platform::files::publish_no_replace(&pending, &published)
                .map_err(|_| error("snapshot_file"))?;
            // 成功发布后只删本次临时名字；不删除或覆盖既有快照。
            match fs::remove_file(&pending) {
                Ok(()) => (),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err(error("snapshot_unknown")),
            }
            crate::platform::files::sync_directory(&folder)
                .map_err(|_| error("snapshot_unknown"))?;
            crate::platform::files::sync_directory(root).map_err(|_| error("snapshot_unknown"))?;
            receipt(root, &id)
        })();
        if result.is_err() && fs::symlink_metadata(&published).is_err() {
            let _ = fs::remove_file(&pending);
            let _ = fs::remove_file(&database);
            let _ = fs::remove_dir(&folder);
        }
        result
    }
}

impl Storage {
    async fn run_snapshot_blocking<T, F>(
        &self,
        failure_code: &'static str,
        work: F,
    ) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, AppError> + Send + 'static,
    {
        let permit = self
            .snapshots
            .clone()
            .try_acquire_owned()
            .map_err(|_| error("snapshot_busy"))?;
        // 快照核验与演练不访问在线业务库，移至独立阻塞线程避免阻塞单存储线程的日常读写。
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|_| error(failure_code))?
    }
    pub async fn rehearse_snapshot(
        &self,
        root: PathBuf,
        expected: SnapshotManifest,
    ) -> Result<SnapshotRehearsal, AppError> {
        if !valid_id(&expected.id) {
            return Err(error("invalid_input"));
        }
        self.run_snapshot_blocking("snapshot_rehearsal_failed", move || {
            rehearse(&root, &expected)
        })
        .await
    }
    pub async fn create_snapshot(&self, root: PathBuf) -> Result<SnapshotReceipt, AppError> {
        let permit = self
            .snapshots
            .clone()
            .try_acquire_owned()
            .map_err(|_| error("snapshot_busy"))?;
        match self
            .request(super::Action::SnapshotCreate(root, permit))
            .await?
        {
            super::Response::Snapshot(found) => Ok(found),
            _ => Err(error("storage_contract")),
        }
    }
    pub async fn snapshots(&self, root: PathBuf) -> Result<SnapshotList, AppError> {
        tokio::task::spawn_blocking(move || list(&root))
            .await
            .map_err(|_| error("snapshot_file"))?
    }
    pub async fn verify_snapshot(
        &self,
        root: PathBuf,
        expected: SnapshotManifest,
    ) -> Result<SnapshotReceipt, AppError> {
        if !valid_id(&expected.id) {
            return Err(error("invalid_input"));
        }
        self.run_snapshot_blocking("snapshot_corrupt", move || verify(&root, &expected))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn changed_selected_snapshot_is_rejected_before_copy_or_publication() {
        let dir = Directory::new();
        let root = dir.0.join("snapshots");
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let original = database.create_snapshot(&root).unwrap();
        let metadata = root.join(&original.manifest.id).join("receipt.json");
        let storage = Storage::start(dir.0.join("consumer")).unwrap();
        for change_content in [false, true] {
            let mut replacement = original.manifest.clone();
            if !change_content {
                replacement.created_at += 1;
            }
            if change_content {
                let connection = Connection::open(&original.path).unwrap();
                connection
                    .execute("UPDATE settings SET rating='explicit'", [])
                    .unwrap();
                drop(connection);
                replacement.sha256 = hash(Path::new(&original.path)).unwrap();
                replacement.bytes = fs::metadata(&original.path).unwrap().len();
            }
            let receipt_bytes = serde_json::to_vec(&replacement).unwrap();
            fs::write(&metadata, &receipt_bytes).unwrap();
            assert_eq!(verify(&root, &replacement).unwrap().manifest, replacement);
            let expected = original.manifest.clone();
            assert_eq!(
                storage
                    .verify_snapshot(root.clone(), expected.clone())
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            assert_eq!(
                storage
                    .rehearse_snapshot(root.clone(), expected.clone())
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            assert_eq!(
                storage
                    .preview_backup(
                        root.clone(),
                        expected.clone(),
                        Some(dir.0.join("saved-previews"))
                    )
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            assert_eq!(
                storage
                    .preview_backup(root.clone(), expected.clone(), None)
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            assert_eq!(
                storage
                    .rehearse_preview_backup(root.clone(), expected.clone())
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            let profiles = dir.0.join("new-profiles");
            assert_eq!(
                storage
                    .create_recovery_profile(
                        root.clone(),
                        profiles.clone(),
                        expected.clone(),
                        "test.app".into()
                    )
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            assert_eq!(
                storage
                    .create_database_recovery_profile(
                        root.clone(),
                        profiles.clone(),
                        expected,
                        "test.app".into()
                    )
                    .await
                    .unwrap_err()
                    .code,
                "snapshot_changed"
            );
            assert!(!profiles.exists());
            assert!(!root.join(&replacement.id).join("preview-backup").exists());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
            assert_eq!(fs::read(&metadata).unwrap(), receipt_bytes);
            assert_eq!(hash(Path::new(&original.path)).unwrap(), replacement.sha256);
            storage
                .rehearse_snapshot(root.clone(), replacement)
                .await
                .unwrap();
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        }
    }
    #[test]
    fn rehearsal_upgrades_every_supported_version_without_changing_snapshots_or_business_ids() {
        let dir = Directory::new();
        for version in 1..=MIGRATIONS.len() {
            let connection = Connection::open_in_memory().unwrap();
            for sql in &MIGRATIONS[..version] {
                connection.execute_batch(sql).unwrap();
            }
            connection
                .pragma_update(None, "user_version", version as u32)
                .unwrap();
            connection.execute_batch("INSERT INTO posts VALUES ('yandere',1,32,24,'synthetic','safe',3); INSERT INTO local_favorites(favorite_id,site,post_id) VALUES (42,'yandere',1); UPDATE settings SET rating='safe';").unwrap();
            let mut database = Database { connection };
            if version >= 18 {
                database
                    .save_download_directory_permission(Some(
                        super::super::download_directory::DirectoryIdentity {
                            path: "/never/access/directory".into(),
                            device: 1,
                            inode: 2,
                        },
                    ))
                    .unwrap();
            }
            let root = dir.0.join(format!("version-{version}"));
            let snapshot = database.create_snapshot(&root).unwrap();
            let bytes = fs::read(&snapshot.path).unwrap();
            let report = rehearse(&root, &snapshot.manifest.id).unwrap();
            assert_eq!(report.source_schema_version, version as u32);
            assert_eq!(report.restored_schema_version, MIGRATIONS.len() as u32);
            assert_eq!(report.summary.local_favorites, 1);
            assert!(report.sessions_revoked && report.work_paused && report.temporary_copy_removed);
            assert_eq!(fs::read(&snapshot.path).unwrap(), bytes);
            if version >= 18 {
                assert!(database.download_directory_permission().unwrap().is_some());
            }
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
            let copied =
                Connection::open_with_flags(&snapshot.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .unwrap();
            assert_eq!(
                copied
                    .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                    .unwrap(),
                version as u32
            );
            assert_eq!(
                database
                    .connection
                    .query_row("SELECT favorite_id FROM local_favorites", [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                42
            );
        }
    }
    #[test]
    fn rehearsal_revokes_sessions_and_pauses_work_only_in_copy_and_never_reads_download_paths() {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        database.connection.execute_batch("INSERT INTO posts VALUES ('yandere',1,32,24,'synthetic','safe',3); INSERT INTO local_favorites(site,post_id) VALUES ('yandere',1); UPDATE account_read_sessions SET remote_user_id=11,generation=4 WHERE site='yandere'; INSERT INTO account_scans(site,remote_user_id,generation,coverage,state) VALUES ('yandere',11,4,'filtered','scanning'); INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',11,1,3,1); INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,state) VALUES ('yandere',11,1,3,'submitting'),('yandere',11,2,3,'pending'); INSERT INTO downloads(site,post_id,destination,state,needs_verification) VALUES ('yandere',1,'/never/read/or/write/image.jpg','completed',0),('yandere',2,'/never/read/or/write/image2.jpg','transferring',1);").unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let report = rehearse(&root, &snapshot.manifest.id).unwrap();
        assert_eq!(report.summary.sync_records, 2);
        assert_eq!(report.summary.download_records, 2);
        assert_eq!(report.summary.mirror_records, 1);
        assert_eq!(
            database
                .connection
                .query_row(
                    "SELECT remote_user_id FROM account_read_sessions WHERE site='yandere'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            11
        );
        assert_eq!(
            database
                .connection
                .query_row("SELECT state FROM account_scans", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "scanning"
        );
        assert_eq!(
            database
                .connection
                .query_row(
                    "SELECT count(*) FROM sync_operations WHERE state IN ('submitting','pending')",
                    [],
                    |row| row.get::<_, u32>(0)
                )
                .unwrap(),
            2
        );
        assert_eq!(database.connection.query_row("SELECT count(*) FROM downloads WHERE state='transferring' OR needs_verification=0", [], |row| row.get::<_, u32>(0)).unwrap(), 2);
        assert_eq!(
            verify(&root, &snapshot.manifest.id)
                .unwrap()
                .summary
                .unwrap(),
            report.summary
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }
    #[test]
    fn rehearsal_failure_cleans_only_owned_copy_and_preserves_source_and_unrelated_files() {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        // SQLite完整性通过，但业务结构缺失；必须拒绝恢复而不是生成空摘要。
        database
            .connection
            .execute_batch("DROP TABLE saved_searches;")
            .unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let saved = fs::read(&snapshot.path).unwrap();
        assert!(rehearse(&root, &snapshot.manifest.id).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(fs::read(&snapshot.path).unwrap(), saved);
        // 在旧版本路径中让真实启动迁移失败，覆盖副本创建之后的清理。
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(MIGRATIONS[0]).unwrap();
        connection
            .execute_batch("CREATE TABLE account_mirror (unrelated INTEGER);")
            .unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();
        let mut old = Database { connection };
        let old_snapshot = old.create_snapshot(&root).unwrap();
        let old_bytes = fs::read(&old_snapshot.path).unwrap();
        assert_eq!(
            rehearse(&root, &old_snapshot.manifest.id).unwrap_err().code,
            "snapshot_rehearsal_failed"
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        assert_eq!(fs::read(&old_snapshot.path).unwrap(), old_bytes);
        let private = root.join(".synthetic-rehearsal");
        fs::create_dir(&private).unwrap();
        fs::write(private.join("user-file"), b"preserve").unwrap();
        let mut copy = RehearsalCopy {
            path: private.clone(),
            database_name: "database.sqlite3",
            removed: false,
        };
        assert_eq!(
            copy.remove().unwrap_err().code,
            "snapshot_rehearsal_cleanup"
        );
        drop(copy);
        assert_eq!(fs::read(private.join("user-file")).unwrap(), b"preserve");
        assert_eq!(
            rehearse(&root, "../source.sqlite3").unwrap_err().code,
            "invalid_input"
        );
    }
    #[test]
    fn unreceipted_sidecars_and_wal_header_are_rejected_and_preserved() {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        for suffix in ["-wal", "-shm", "-journal"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", snapshot.path));
            fs::write(&sidecar, b"unreceipted-sidecar").unwrap();
            assert!(verify(&root, &snapshot.manifest.id).is_err());
            assert_eq!(fs::read(&sidecar).unwrap(), b"unreceipted-sidecar");
            fs::remove_file(sidecar).unwrap();
        }
        assert!(verify(&root, &snapshot.manifest.id).is_ok());
        let mut bytes = fs::read(&snapshot.path).unwrap();
        bytes[18] = 2;
        bytes[19] = 2;
        fs::write(&snapshot.path, &bytes).unwrap();
        // 即使回执主文件摘要有效，也不能把它当独立、不依赖WAL的快照。
        let mut manifest = snapshot.manifest;
        manifest.sha256 = hash(Path::new(&snapshot.path)).unwrap();
        fs::write(
            root.join(&manifest.id).join("receipt.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(verify(&root, &manifest.id).is_err());
        assert_eq!(fs::read(&snapshot.path).unwrap(), bytes);
    }
    #[test]
    fn old_snapshot_verifies_without_migration_or_false_empty_summary() {
        let dir = Directory::new();
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(MIGRATIONS[0]).unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();
        let mut database = Database { connection };
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        assert_eq!(snapshot.manifest.schema_version, 1);
        assert!(
            verify(&root, &snapshot.manifest.id)
                .unwrap()
                .summary
                .is_none()
        );
        let source =
            Connection::open_with_flags(&snapshot.path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(
            source
                .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            1
        );
        assert!(source.prepare("SELECT * FROM account_mirror").is_err());
        assert_eq!(
            hash(Path::new(&snapshot.path)).unwrap(),
            snapshot.manifest.sha256
        );
    }
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "animewallpaper-snapshot-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn wal_snapshot_preserves_business_ids_and_private_queue_without_mutating_source_and_restores_in_isolation()
     {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        database.connection.execute_batch("INSERT INTO posts VALUES ('yandere',1,32,24,'synthetic','safe',3); INSERT INTO local_favorites(favorite_id,site,post_id) VALUES (42,'yandere',1); INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',11,1,3,1); INSERT INTO sync_operations(operation_id,site,remote_user_id,post_id,target_vote,state) VALUES (7,'yandere',11,1,3,'submitting'); INSERT INTO downloads(task_id,site,post_id,destination,state) VALUES (9,'yandere',1,'/synthetic/old-preview.jpg','transferring');").unwrap();
        database.save_rating(crate::core::Rating::Safe).unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        assert_eq!(snapshot.manifest.schema_version, MIGRATIONS.len() as u32);
        assert!(snapshot.summary.is_none());
        assert!(list(&root).unwrap().items[0].summary.is_none());
        let summary = verify(&root, &snapshot.manifest.id)
            .unwrap()
            .summary
            .unwrap();
        assert_eq!(
            (
                summary.local_favorites,
                summary.mirror_records,
                summary.sync_records,
                summary.download_records
            ),
            (1, 1, 1, 1)
        );
        assert_eq!(
            (
                summary.search_history,
                summary.view_history,
                summary.saved_searches
            ),
            (0, 0, 0)
        );
        assert_eq!(
            verify(&root, &snapshot.manifest.id)
                .unwrap()
                .manifest
                .sha256,
            snapshot.manifest.sha256
        );
        let source_state: String = database
            .connection
            .query_row(
                "SELECT state FROM sync_operations WHERE operation_id=7",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(source_state, "submitting");
        let copied =
            Connection::open_with_flags(&snapshot.path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(
            copied
                .query_row("SELECT favorite_id FROM local_favorites", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            42
        );
        assert_eq!(
            copied
                .query_row(
                    "SELECT my_vote FROM account_mirror WHERE remote_user_id=11",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            3
        );
        assert_eq!(
            copied
                .query_row(
                    "SELECT state FROM sync_operations WHERE operation_id=7",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "submitting"
        );
        database.save_rating(crate::core::Rating::All).unwrap();
        assert_eq!(
            copied
                .query_row("SELECT rating FROM settings", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "safe"
        );
        let restored = dir.0.join("restored.sqlite3");
        fs::copy(&snapshot.path, &restored).unwrap();
        let restored = Database::open(&restored).unwrap();
        assert_eq!(
            restored.settings().unwrap().rating,
            crate::core::Rating::Safe
        );
        assert_eq!(
            restored
                .connection
                .query_row(
                    "SELECT state FROM sync_operations WHERE operation_id=7",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "unknown"
        );
        assert_eq!(
            restored
                .connection
                .query_row("SELECT state FROM downloads WHERE task_id=9", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            "paused"
        );
        assert_eq!(
            restored
                .connection
                .query_row(
                    "SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert_eq!(
            fs::read_dir(root.join(&snapshot.manifest.id))
                .unwrap()
                .count(),
            2
        );
        assert_eq!(
            hash(Path::new(&snapshot.path)).unwrap(),
            snapshot.manifest.sha256
        );
    }
    #[test]
    fn capacity_counts_incomplete_and_unreadable_without_overwriting_or_hiding_valid_snapshots() {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let root = dir.0.join("snapshots");
        let first = database.create_snapshot(&root).unwrap();
        let saved = fs::read(&first.path).unwrap();
        fs::create_dir(root.join("snapshot-1-0")).unwrap();
        let bad = root.join("snapshot-2-0");
        fs::create_dir(&bad).unwrap();
        fs::write(bad.join("receipt.json"), b"invalid-json").unwrap();
        let found = list(&root).unwrap();
        assert_eq!(
            (
                found.items.len(),
                found.incomplete_count,
                found.unreadable_count
            ),
            (1, 1, 1)
        );
        for _ in 0..5 {
            database.create_snapshot(&root).unwrap();
        }
        assert_eq!(
            database.create_snapshot(&root).unwrap_err().code,
            "snapshot_capacity"
        );
        assert_eq!(fs::read(first.path).unwrap(), saved);
        assert_eq!(fs::read(bad.join("receipt.json")).unwrap(), b"invalid-json");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 8);
    }
    #[test]
    fn changed_snapshot_is_rejected_without_deletion_and_invalid_ids_paths_and_symlinks_are_not_read()
     {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let root = dir.0.join("snapshots");
        let found = database.create_snapshot(&root).unwrap();
        let mut bytes = fs::read(&found.path).unwrap();
        bytes[0] = 0;
        fs::write(&found.path, &bytes).unwrap();
        assert_eq!(
            verify(&root, &found.manifest.id).unwrap_err().code,
            "snapshot_corrupt"
        );
        assert_eq!(fs::read(&found.path).unwrap(), bytes);
        for id in [
            "../source.sqlite3",
            "snapshot-1-0/..",
            "snapshot-1-0'",
            "snapshot-a-1",
            "",
        ] {
            assert_eq!(verify(&root, id).unwrap_err().code, "invalid_input");
        }
        assert_eq!(
            database
                .create_snapshot(Path::new("relative"))
                .unwrap_err()
                .code,
            "snapshot_path"
        );
        let blocked = dir.0.join("blocked");
        fs::write(&blocked, b"preserve").unwrap();
        assert_eq!(
            database.create_snapshot(&blocked).unwrap_err().code,
            "snapshot_path"
        );
        assert_eq!(fs::read(&blocked).unwrap(), b"preserve");
        #[cfg(unix)]
        {
            let alias = dir.0.join("alias");
            std::os::unix::fs::symlink(&root, &alias).unwrap();
            assert_eq!(
                database.create_snapshot(&alias).unwrap_err().code,
                "snapshot_path"
            );
            let file = Path::new(&found.path);
            fs::remove_file(file).unwrap();
            std::os::unix::fs::symlink(dir.0.join("source.sqlite3"), file).unwrap();
            assert_eq!(
                verify(&root, &found.manifest.id).unwrap_err().code,
                "snapshot_path"
            );
            assert_eq!(list(&root).unwrap().unreadable_count, 1);
        }
    }
    #[tokio::test]
    async fn closed_rehearsal_request_keeps_permit_until_worker_finishes_and_removes_copy() {
        let dir = Directory::new();
        let root = dir.0.join("snapshots");
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let snapshot = database.create_snapshot(&root).unwrap();
        let (sender, _receiver) = std::sync::mpsc::sync_channel(32);
        let storage = Storage {
            sender,
            stopping: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            worker: std::sync::Arc::new(std::sync::Mutex::new(None)),
            snapshots: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            exports: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            identity: std::sync::Arc::new(()),
        };
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let copy = storage.clone();
        let path = root.clone();
        let expected = snapshot.manifest.clone();
        let pending = tokio::spawn(async move {
            copy.run_snapshot_blocking("snapshot_rehearsal_failed", move || {
                let _ = entered_tx.send(());
                let _ = release_rx.recv_timeout(std::time::Duration::from_secs(2));
                let result = rehearse(&path, &expected);
                let _ = done_tx.send(
                    result
                        .as_ref()
                        .is_ok_and(|item| item.temporary_copy_removed),
                );
                result
            })
            .await
        });
        tokio::task::spawn_blocking(move || {
            entered_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .await
        .unwrap();
        pending.abort();
        let _ = pending.await;
        assert_eq!(
            storage
                .create_snapshot(root.clone())
                .await
                .unwrap_err()
                .code,
            "snapshot_busy"
        );
        let _ = release_tx.send(());
        let removed = tokio::task::spawn_blocking(move || {
            done_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        })
        .await
        .unwrap();
        assert!(removed);
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while storage.snapshots.clone().try_acquire_owned().is_err() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(
            hash(Path::new(&snapshot.path)).unwrap(),
            snapshot.manifest.sha256
        );
    }
    #[tokio::test]
    async fn abandoned_queued_snapshot_keeps_worker_permit_until_actual_request_is_consumed() {
        let dir = Directory::new();
        let root = dir.0.join("snapshots");
        let (sender, receiver) = std::sync::mpsc::sync_channel(32);
        let storage = Storage {
            sender,
            stopping: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            worker: std::sync::Arc::new(std::sync::Mutex::new(None)),
            snapshots: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            exports: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            identity: std::sync::Arc::new(()),
        };
        let copy = storage.clone();
        let path = root.clone();
        let pending = tokio::spawn(async move { copy.create_snapshot(path).await });
        let request = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if let Ok(request) = receiver.try_recv() {
                    break request;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        pending.abort();
        let _ = pending.await;
        assert_eq!(
            storage
                .create_snapshot(root.clone())
                .await
                .unwrap_err()
                .code,
            "snapshot_busy"
        );
        match request.action {
            super::super::Action::SnapshotCreate(path, _permit) => {
                let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
                database.create_snapshot(&path).unwrap();
                assert!(storage.snapshots.clone().try_acquire_owned().is_err());
            }
            _ => panic!("错误请求"),
        }
        assert!(storage.snapshots.clone().try_acquire_owned().is_ok());
        assert_eq!(list(&root).unwrap().items.len(), 1);
    }
    #[test]
    fn failed_foreign_key_validation_does_not_publish_or_modify_existing_snapshot_or_source() {
        let dir = Directory::new();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let root = dir.0.join("snapshots");
        let good = database.create_snapshot(&root).unwrap();
        let saved = fs::read(&good.path).unwrap();
        database.connection.execute_batch("PRAGMA foreign_keys=OFF; INSERT INTO local_favorites(site,post_id) VALUES ('yandere',999);").unwrap();
        assert_eq!(
            database.create_snapshot(&root).unwrap_err().code,
            "snapshot_corrupt"
        );
        assert_eq!(fs::read(good.path).unwrap(), saved);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        assert_eq!(
            database
                .connection
                .query_row("SELECT post_id FROM local_favorites", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            999
        );
    }
}
