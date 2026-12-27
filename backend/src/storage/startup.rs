//! 在可写打开前核验现有数据库及旁文件，失败时保留原始恢复材料。
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const NAMES: [&str; 4] = [
    "database.sqlite3",
    "database.sqlite3-wal",
    "database.sqlite3-shm",
    "database.sqlite3-journal",
];
static NEXT: AtomicU64 = AtomicU64::new(0);
fn failure(code: &'static str) -> AppError {
    AppError::new(
        code,
        "数据库启动预检未通过，原数据与旁文件保留；请使用已有快照或匹配版本恢复",
    )
}
fn source_failure(error: std::io::Error) -> AppError {
    failure(if error.kind() == std::io::ErrorKind::NotFound {
        "storage_preflight_changed"
    } else {
        "storage_preflight"
    })
}
struct Scratch {
    path: PathBuf,
    removed: bool,
}
impl Scratch {
    fn new() -> Result<Self, AppError> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| failure("storage_preflight"))?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-startup-check-{}-{stamp}-{}",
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
            .create(&path)
            .map_err(|_| failure("storage_preflight"))?;
        Ok(Self {
            path,
            removed: false,
        })
    }
    fn remove(&mut self) -> Result<(), AppError> {
        if self.removed {
            return Ok(());
        }
        for name in NAMES {
            match fs::remove_file(self.path.join(name)) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err(failure("storage_preflight_cleanup")),
            }
        }
        fs::remove_dir(&self.path).map_err(|_| failure("storage_preflight_cleanup"))?;
        self.removed = true;
        Ok(())
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}
fn regular(path: &Path) -> Result<fs::Metadata, AppError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        failure(if error.kind() == std::io::ErrorKind::NotFound {
            "storage_preflight_changed"
        } else {
            "storage_preflight"
        })
    })?;
    if !metadata.file_type().is_file() || crate::platform::files::is_symlink_or_reparse(&metadata) {
        return Err(failure("storage_preflight"));
    }
    #[cfg(any(unix, windows))]
    {
        let id = crate::platform::files::path_identity(path)
            .map_err(|_| failure("storage_preflight"))?;
        if id.links != 1 {
            return Err(failure("storage_preflight"));
        }
    }
    if metadata.len() > MAX_FILE {
        return Err(failure("storage_preflight_limit"));
    }
    Ok(metadata)
}
fn unchanged(before: &fs::Metadata, after: &fs::Metadata) -> bool {
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return false;
        }
    }
    true
}
fn copy(source: &Path, target: &Path, limit: u64) -> Result<([u8; 32], fs::Metadata), AppError> {
    let before = regular(source)?;
    if before.len() > limit {
        return Err(failure("storage_preflight_limit"));
    }
    let mut input = fs::File::open(source).map_err(source_failure)?;
    if !unchanged(
        &before,
        &input.metadata().map_err(|_| failure("storage_preflight"))?,
    ) {
        return Err(failure("storage_preflight_changed"));
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut output = options
        .open(target)
        .map_err(|_| failure("storage_preflight"))?;
    let mut buffer = [0; 64 * 1024];
    let mut bytes = 0u64;
    let mut digest = Sha256::new();
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|_| failure("storage_preflight"))?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        if bytes > MAX_FILE.min(limit) {
            return Err(failure("storage_preflight_limit"));
        }
        output
            .write_all(&buffer[..count])
            .map_err(|_| failure("storage_preflight"))?;
        digest.update(&buffer[..count]);
    }
    if bytes != before.len() || !unchanged(&before, &regular(source)?) {
        return Err(failure("storage_preflight_changed"));
    }
    Ok((digest.finalize().into(), before))
}
fn confirm_source(
    path: &Path,
    expected: &[u8; 32],
    metadata: &fs::Metadata,
) -> Result<(), AppError> {
    if !unchanged(metadata, &regular(path)?) {
        return Err(failure("storage_preflight_changed"));
    }
    let mut input = fs::File::open(path)
        .map_err(source_failure)?
        .take(MAX_FILE + 1);
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut bytes = 0u64;
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|_| failure("storage_preflight"))?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        digest.update(&buffer[..count]);
    }
    let found: [u8; 32] = digest.finalize().into();
    if bytes != metadata.len() || &found != expected || !unchanged(metadata, &regular(path)?) {
        return Err(failure("storage_preflight_changed"));
    }
    Ok(())
}

pub(crate) fn self_contained_journal(path: &Path) -> Result<(), AppError> {
    let mut file = fs::File::open(path).map_err(|_| failure("storage_preflight"))?;
    let size = file
        .metadata()
        .map_err(|_| failure("storage_preflight"))?
        .len();
    if size < 16 {
        return Ok(());
    }
    let mut trailer = [0; 16];
    file.seek(SeekFrom::End(-16))
        .and_then(|_| file.read_exact(&mut trailer))
        .map_err(|_| failure("storage_preflight"))?;
    // 与锁定SQLite的readSuperJournal／writeSuperJournal尾部格式核对。
    // 本应用从不ATTACH，不将副本中的路径交给SQLite访问外部super-journal。
    // 对带尾标记且名称非空的材料保守拒绝，校验和损坏也不尝试猜测修复。
    if trailer[8..] == [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7] && trailer[..4] != [0; 4] {
        return Err(failure("storage_preflight_journal_scope"));
    }
    Ok(())
}

pub(super) fn preflight_sidecars(path: &Path) -> Result<(), AppError> {
    preflight_with(path, &|_| Ok(())).map(|_| ())
}
#[cfg(any(target_os = "linux", test))]
pub(super) fn review_summary(path: &Path) -> Result<Option<snapshots::SnapshotSummary>, AppError> {
    preflight_with(path, &|database| snapshots::summary(&database.connection))
}
fn preflight_with<T>(
    path: &Path,
    inspect: &impl Fn(&Database) -> Result<T, AppError>,
) -> Result<Option<T>, AppError> {
    let original = match fs::symlink_metadata(path) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(failure("storage_preflight")),
    };
    for attempt in 0..3 {
        if let Some(before) = &original {
            let now = fs::symlink_metadata(path).map_err(source_failure)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if before.dev() != now.dev() || before.ino() != now.ino() {
                    return Err(failure("storage_preflight_changed"));
                }
            }
            #[cfg(not(unix))]
            if !unchanged(before, &now) {
                return Err(failure("storage_preflight_changed"));
            }
            super::preflight_database(path)?;
        }
        match preflight_once(path, original.is_none(), inspect) {
            Err(error)
                if error.code == "storage_preflight_changed"
                    && attempt < 2
                    && original.is_some() =>
            {
                // 只等旧连接完成checkpoint／关闭；单连接存储线程内最多等待20ms。
                std::thread::sleep(Duration::from_millis(10));
            }
            result => return result,
        }
    }
    Err(failure("storage_preflight_changed"))
}
fn read_header(path: &Path) -> Result<Option<[u8; 100]>, AppError> {
    let mut header = [0u8; 100];
    let mut file = fs::File::open(path).map_err(source_failure)?;
    match file.read_exact(&mut header) {
        Ok(()) => Ok(Some(header)),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
        Err(_) => Err(failure("storage_preflight")),
    }
}

fn header_version(header: &[u8; 100]) -> Option<usize> {
    if &header[..16] != b"SQLite format 3\0"
        || !matches!(header[18], 1 | 2)
        || !matches!(header[19], 1 | 2)
    {
        return None;
    }
    let version = u32::from_be_bytes([header[60], header[61], header[62], header[63]]);
    Some(version as usize)
}

fn has_any_sidecar(path: &Path) -> Result<bool, AppError> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut candidate = path.as_os_str().to_os_string();
        candidate.push(suffix);
        match fs::symlink_metadata(PathBuf::from(candidate)) {
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(failure("storage_preflight_changed")),
        }
    }
    Ok(false)
}

fn validate_database<T>(
    database: &Database,
    inspect: &impl Fn(&Database) -> Result<T, AppError>,
) -> Result<T, AppError> {
    database.settings()?;
    database.download_preference()?;
    // 校验所有核心业务表及恢复依赖列存在（LIMIT 0 仅做 schema 与列编译校验，避免表缺失绕过只读预检后半途改写原库）。
    for probe in [
        "SELECT site, post_id FROM posts LIMIT 0",
        "SELECT site, post_id, tag FROM post_tags LIMIT 0",
        "SELECT favorite_id, site, post_id FROM local_favorites LIMIT 0",
        "SELECT history_id, spec FROM search_history LIMIT 0",
        "SELECT history_id, site, post_id FROM view_history LIMIT 0",
        "SELECT search_id, name, position FROM saved_searches LIMIT 0",
        "SELECT site, remote_user_id, post_id, needs_verification FROM account_mirror LIMIT 0",
        "SELECT site, remote_user_id, generation FROM account_read_sessions LIMIT 0",
        "SELECT scan_id, site, state FROM account_scans LIMIT 0",
        "SELECT scan_id, post_id FROM account_scan_seen LIMIT 0",
        "SELECT operation_id, site, remote_user_id, post_id, state FROM sync_operations LIMIT 0",
        "SELECT task_id, site, post_id, state, needs_verification FROM downloads LIMIT 0",
        "SELECT singleton, identity FROM download_directory_permission LIMIT 0",
    ] {
        database
            .connection
            .prepare(probe)
            .map_err(|_| failure("storage_preflight"))?;
    }
    let check: String = database
        .connection
        .pragma_query_value(None, "quick_check", |row| row.get(0))
        .map_err(storage_error)?;
    let foreign_error = database
        .connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(storage_error)?
        .exists([])
        .map_err(storage_error)?;
    if check != "ok" || foreign_error {
        return Err(failure("storage_preflight"));
    }
    inspect(database)
}

fn immutable_readonly_uri(path: &Path) -> Option<String> {
    let raw = path.to_str()?;
    let normalized = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    if normalized.starts_with("//")
        || normalized.starts_with(r"\\")
        || normalized.starts_with("UNC\\")
        || normalized.starts_with("unc\\")
    {
        return None;
    }
    let bytes = normalized.as_bytes();
    let is_windows_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let mut encoded = String::with_capacity(normalized.len() + 24);
    if is_windows_drive {
        encoded.push_str("file:///");
    } else if normalized.starts_with('/') {
        encoded.push_str("file://");
    } else {
        encoded.push_str("file:");
    }
    for ch in normalized.chars() {
        match ch {
            '\\' if is_windows_drive => encoded.push('/'),
            '%' => encoded.push_str("%25"),
            '?' => encoded.push_str("%3F"),
            '#' => encoded.push_str("%23"),
            other => encoded.push(other),
        }
    }
    encoded.push_str("?immutable=1");
    Some(encoded)
}

/// 干净关闭（无任何旁文件且 schema 已是当前版本）时，直接以只读不可变模式执行完整性与契约校验，
/// 避免每次启动将整个业务库复制到临时目录并做二次全盘 SHA-256 校验，且不创建任何 `-shm`/`-wal` 旁文件。
/// 若路径无法表示为只读 URI，返回 `Ok(None)` 交由私有副本路径兜底。
fn preflight_clean_readonly<T>(
    path: &Path,
    inspect: &impl Fn(&Database) -> Result<T, AppError>,
) -> Result<Option<T>, AppError> {
    let before = regular(path)?;
    let Some(header_before) = read_header(path)? else {
        return Ok(None);
    };
    if header_version(&header_before) != Some(MIGRATIONS.len()) {
        return Ok(None);
    }
    let Some(uri) = immutable_readonly_uri(path) else {
        return Ok(None);
    };
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        | rusqlite::OpenFlags::SQLITE_OPEN_URI
        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(connection) = Connection::open_with_flags(&uri, flags) else {
        return Ok(None);
    };
    let validated = (|| {
        connection
            .busy_timeout(Duration::from_millis(500))
            .map_err(storage_error)?;
        connection
            .execute_batch("PRAGMA query_only=ON; PRAGMA foreign_keys=ON;")
            .map_err(storage_error)?;
        let version: u32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(storage_error)?;
        if version as usize != MIGRATIONS.len() {
            return Err(failure("storage_preflight_changed"));
        }
        let database = Database { connection };
        validate_database(&database, inspect)
    })();
    // 先释放只读连接，再核验源文件与旁文件未被修改，杜绝并发写入导致的撕裂读通过校验。
    let after = regular(path)?;
    let header_after = read_header(path)?;
    if !unchanged(&before, &after)
        || header_after.as_ref() != Some(&header_before)
        || has_any_sidecar(path)?
    {
        return Err(failure("storage_preflight_changed"));
    }
    validated.map(Some)
}

fn preflight_once<T>(
    path: &Path,
    allow_new: bool,
    inspect: &impl Fn(&Database) -> Result<T, AppError>,
) -> Result<Option<T>, AppError> {
    let mut sources = vec![(path.to_path_buf(), NAMES[0])];
    for (suffix, name) in ["-wal", "-shm", "-journal"].into_iter().zip(&NAMES[1..]) {
        let mut candidate = path.as_os_str().to_os_string();
        candidate.push(suffix);
        let candidate = PathBuf::from(candidate);
        match fs::symlink_metadata(&candidate) {
            Ok(_) => sources.push((candidate, *name)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(failure("storage_preflight")),
        }
    }
    match fs::symlink_metadata(path) {
        // 只有真正的新库才可跳过；已有库即使没有旁文件，也须先验设置／完整性。
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound && allow_new && sources.len() == 1 =>
        {
            return Ok(None);
        }
        Err(error) => return Err(source_failure(error)),
        Ok(_) => (),
    }
    let mut total = 0;
    for (path, _) in &sources {
        total += regular(path)?.len();
    }
    if total > MAX_TOTAL {
        return Err(failure("storage_preflight_limit"));
    }
    if sources.len() == 1
        && let Some(result) = preflight_clean_readonly(path, inspect)?
    {
        return Ok(Some(result));
    }
    let mut scratch = Scratch::new()?;
    let result = (|| {
        let mut originals = Vec::new();
        let mut remaining = MAX_TOTAL;
        for (path, name) in &sources {
            let (digest, metadata) = copy(path, &scratch.path.join(name), remaining)?;
            remaining -= metadata.len();
            originals.push((path, digest, metadata));
        }
        if sources.iter().any(|(_, name)| *name == NAMES[3]) {
            self_contained_journal(&scratch.path.join(NAMES[3]))?;
        }
        // 仅验证本次私有副本；SQLite可在这里重放journal／WAL并运行真实迁移。
        let validated = (|| {
            let database = Database::open_validated(&scratch.path.join(NAMES[0]))?;
            let result = validate_database(&database, inspect)?;
            drop(database);
            Ok(Some(result))
        })();
        for (path, digest, metadata) in originals {
            confirm_source(path, &digest, &metadata)?;
        }
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut candidate = path.as_os_str().to_os_string();
            candidate.push(suffix);
            let candidate = PathBuf::from(candidate);
            let expected = sources.iter().any(|(source, _)| source == &candidate);
            let present = match fs::symlink_metadata(candidate) {
                Ok(_) => true,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                Err(_) => return Err(failure("storage_preflight_changed")),
            };
            if present != expected {
                return Err(failure("storage_preflight_changed"));
            }
        }
        validated
    })();
    scratch.remove()?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-startup-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn summary_of_every_supported_schema_migrates_only_private_copy() {
        let fixture = Fixture::new();
        for version in 1..=MIGRATIONS.len() {
            let path = fixture.0.join(format!("schema-{version}.sqlite3"));
            let mut connection = Connection::open(&path).unwrap();
            migrate(&mut connection, &MIGRATIONS[..version]).unwrap();
            drop(connection);
            let original = fs::read(&path).unwrap();
            let summary = review_summary(&path).unwrap().unwrap();
            assert_eq!(
                summary,
                snapshots::SnapshotSummary {
                    local_favorites: 0,
                    search_history: 0,
                    view_history: 0,
                    saved_searches: 0,
                    mirror_records: 0,
                    sync_records: 0,
                    download_records: 0
                }
            );
            assert_eq!(
                fs::read(&path).unwrap(),
                original,
                "source schema {version} changed"
            );
            let connection =
                Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .unwrap();
            assert_eq!(
                connection
                    .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                    .unwrap(),
                version as u32
            );
        }
    }
    #[test]
    fn summary_reads_committed_wal_without_changing_any_source_material() {
        let fixture = Fixture::new();
        let path = fixture.0.join("source.sqlite3");
        let database = Database::open(&path).unwrap();
        database.connection.execute_batch("PRAGMA wal_autocheckpoint=0; PRAGMA wal_checkpoint(TRUNCATE); INSERT INTO posts VALUES ('yandere',1,32,24,'synthetic','safe',3); INSERT INTO local_favorites(favorite_id,site,post_id) VALUES (42,'yandere',1);").unwrap();
        let names: Vec<_> = ["", "-wal", "-shm"]
            .iter()
            .map(|suffix| PathBuf::from(format!("{}{suffix}", path.display())))
            .collect();
        let originals: Vec<_> = names.iter().map(|path| fs::read(path).unwrap()).collect();
        assert!(!originals[1].is_empty());
        let summary = review_summary(&path).unwrap().unwrap();
        assert_eq!(summary.local_favorites, 1);
        for (path, original) in names.iter().zip(originals) {
            assert_eq!(fs::read(path).unwrap(), original);
        }
        drop(database);
    }
    #[test]
    fn absent_summary_does_not_create_database_and_orphan_material_is_never_an_empty_target() {
        let fixture = Fixture::new();
        let path = fixture.0.join("absent.sqlite3");
        assert!(review_summary(&path).unwrap().is_none());
        assert!(!path.exists());
        let wal = fixture.0.join("absent.sqlite3-wal");
        fs::write(&wal, b"preserve-orphan").unwrap();
        assert!(review_summary(&path).is_err());
        assert_eq!(fs::read(wal).unwrap(), b"preserve-orphan");
        assert!(!path.exists());
    }
    #[test]
    fn source_changes_during_private_inspection_never_return_an_approved_result() {
        let fixture = Fixture::new();
        let path = fixture.0.join("changing.sqlite3");
        let live = std::cell::RefCell::new(Database::open(&path).unwrap());
        live.borrow()
            .connection
            .execute_batch("PRAGMA wal_autocheckpoint=0; PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        let calls = std::cell::Cell::new(0);
        let result = preflight_with(&path, &|_| {
            calls.set(calls.get() + 1);
            live.borrow_mut().save_rating(if calls.get() % 2 == 0 {
                Rating::All
            } else {
                Rating::Safe
            })?;
            Ok(())
        });
        assert_eq!(result.unwrap_err().code, "storage_preflight_changed");
        assert_eq!(calls.get(), 3);
        assert_eq!(live.borrow().settings().unwrap().rating, Rating::Safe);
    }
    #[test]
    fn crashed_wal_fixture_child() {
        let Some(folder) = std::env::var_os("ANIMEWALLPAPER_TEST_STARTUP_WAL") else {
            return;
        };
        let folder = PathBuf::from(folder);
        assert!(
            folder
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("animewallpaper-startup-")
        );
        let database = Database::open(&folder.join("database.sqlite3")).unwrap();
        database.connection.execute_batch("PRAGMA wal_autocheckpoint=0; PRAGMA wal_checkpoint(TRUNCATE); INSERT INTO posts VALUES ('yandere',1,32,24,'synthetic','safe',3); INSERT INTO local_favorites(favorite_id,site,post_id) VALUES (42,'yandere',1);").unwrap();
        if std::env::var("ANIMEWALLPAPER_TEST_WAL_FUTURE").as_deref() == Ok("true") {
            database
                .connection
                .pragma_update(None, "user_version", (MIGRATIONS.len() + 1) as u32)
                .unwrap();
        }
        // 本测试子进程特意不运行SQLite析构，模拟进程终止留下真实WAL。
        std::process::exit(0);
    }

    #[test]
    fn hot_journal_fixture_child() {
        let Some(folder) = std::env::var_os("ANIMEWALLPAPER_TEST_STARTUP_JOURNAL") else {
            return;
        };
        let folder = PathBuf::from(folder);
        assert!(
            folder
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("animewallpaper-startup-")
        );
        let path = folder.join("database.sqlite3");
        let database = Database::open(&path).unwrap();
        database.connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; CREATE TABLE recovery_marker(id INTEGER PRIMARY KEY, payload TEXT NOT NULL); WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<64) INSERT INTO recovery_marker SELECT i,printf('%01024d',i) FROM n; UPDATE settings SET rating='safe';").unwrap();
        if std::env::var("ANIMEWALLPAPER_TEST_JOURNAL_BAD_SETTINGS").as_deref() == Ok("true") {
            database
                .connection
                .execute_batch(
                    "PRAGMA ignore_check_constraints=ON; UPDATE settings SET rating='broken';",
                )
                .unwrap();
        }
        let before = fs::read(&path).unwrap();
        fs::write(
            folder.join("before-main.sha256"),
            format!("{:x}", Sha256::digest(&before)),
        )
        .unwrap();
        database.connection.execute_batch("PRAGMA cache_size=1; PRAGMA cache_spill=ON; BEGIN IMMEDIATE; UPDATE settings SET rating='questionable'; UPDATE recovery_marker SET payload=printf('%01024d',-id); INSERT INTO posts VALUES('yandere',77,32,24,'uncommitted','safe',3); INSERT INTO local_favorites(site,post_id) VALUES('yandere',77);").unwrap();
        let after = fs::read(&path).unwrap();
        assert_ne!(before, after, "没有脏页溢出，不能称为热回滚样本");
        let journal = fs::read(folder.join("database.sqlite3-journal")).unwrap();
        assert!(journal.len() > 512);
        assert_eq!(
            &journal[..8],
            &[0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]
        );
        // 不COMMIT，不析构SQLite连接；父进程读取前没有其他连接替其回滚。
        std::process::exit(0);
    }

    fn hot_journal(bad_settings: bool) -> Fixture {
        let fixture = Fixture::new();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "storage::startup::tests::hot_journal_fixture_child",
            ])
            .env("ANIMEWALLPAPER_TEST_STARTUP_JOURNAL", &fixture.0)
            .env(
                "ANIMEWALLPAPER_TEST_JOURNAL_BAD_SETTINGS",
                if bad_settings { "true" } else { "false" },
            )
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            fixture
                .0
                .join("database.sqlite3-journal")
                .metadata()
                .unwrap()
                .len()
                > 512
        );
        fixture
    }

    #[test]
    fn real_hot_journal_is_preflighted_without_source_mutation_then_rolls_back_uncommitted_business()
     {
        let fixture = hot_journal(false);
        let path = fixture.0.join("database.sqlite3");
        let journal = fixture.0.join("database.sqlite3-journal");
        let main_before = fs::read(&path).unwrap();
        let journal_before = fs::read(&journal).unwrap();
        preflight_sidecars(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), main_before);
        assert_eq!(fs::read(&journal).unwrap(), journal_before);
        let database = Database::open(&path).unwrap();
        assert_eq!(database.settings().unwrap().rating, Rating::Safe);
        let count: i64 = database
            .connection
            .query_row(
                "SELECT count(*) FROM recovery_marker WHERE payload=printf('%01024d',id)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 64);
        for table in ["posts", "local_favorites"] {
            let count: i64 = database
                .connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0);
        }
        assert!(!journal.exists());
    }

    #[test]
    fn failed_hot_journal_recovery_keeps_original_main_and_real_journal() {
        let fixture = hot_journal(true);
        let paths = [
            fixture.0.join("database.sqlite3"),
            fixture.0.join("database.sqlite3-journal"),
        ];
        let originals = paths.each_ref().map(|p| fs::read(p).unwrap());
        assert!(Database::open(&paths[0]).is_err());
        for (path, original) in paths.iter().zip(originals) {
            assert_eq!(fs::read(path).unwrap(), original);
        }
    }

    #[test]
    fn journal_with_external_super_journal_reference_is_rejected_before_sqlite_opens_it() {
        let fixture = hot_journal(false);
        let path = fixture.0.join("database.sqlite3");
        let journal = fixture.0.join("database.sqlite3-journal");
        let sentinel = fixture.0.join("foreign-super-journal");
        fs::write(&sentinel, b"preserve-foreign-file").unwrap();
        let name = sentinel.to_str().unwrap().as_bytes();
        let mut bytes = fs::read(&journal).unwrap();
        bytes.extend_from_slice(&0u32.to_be_bytes());
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(&(name.len() as u32).to_be_bytes());
        bytes.extend_from_slice(
            &name
                .iter()
                .map(|b| u32::from(*b))
                .sum::<u32>()
                .to_be_bytes(),
        );
        bytes.extend_from_slice(&[0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]);
        fs::write(&journal, &bytes).unwrap();
        let main = fs::read(&path).unwrap();
        let error = preflight_sidecars(&path).unwrap_err();
        assert_eq!(error.code, "storage_preflight_journal_scope");
        assert_eq!(fs::read(&path).unwrap(), main);
        assert_eq!(fs::read(journal).unwrap(), bytes);
        assert_eq!(fs::read(sentinel).unwrap(), b"preserve-foreign-file");
    }

    #[test]
    fn existing_database_without_sidecars_rejects_bad_settings_before_business_recovery_writes() {
        let fixture = Fixture::new();
        let path = fixture.0.join("database.sqlite3");
        drop(Database::open(&path).unwrap());
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA ignore_check_constraints=ON; UPDATE settings SET rating='broken'; INSERT INTO downloads(site,post_id,destination,state) VALUES('yandere',1,'untrusted-test-record','pending');").unwrap();
        drop(connection);
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!fixture.0.join(format!("database.sqlite3{suffix}")).exists());
        }
        let before = fs::read(&path).unwrap();
        let opened = Database::open(&path);
        assert!(
            opened.is_err(),
            "无旁文件时不得先恢复业务再发现启动设置无效"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!fixture.0.join(format!("database.sqlite3{suffix}")).exists());
        }
    }

    #[test]
    fn existing_database_without_sidecars_checks_deeper_btree_before_opening_original() {
        let fixture = Fixture::new();
        let path = fixture.0.join("database.sqlite3");
        drop(Database::open(&path).unwrap());
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch("PRAGMA journal_mode=DELETE;")
            .unwrap();
        let page: i64 = connection
            .query_row(
                "SELECT rootpage FROM sqlite_master WHERE name='posts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let size: i64 = connection
            .pragma_query_value(None, "page_size", |row| row.get(0))
            .unwrap();
        drop(connection);
        let mut bytes = fs::read(&path).unwrap();
        bytes[((page - 1) * size) as usize] = 255;
        fs::write(&path, &bytes).unwrap();
        assert!(
            Database::open(&path).is_err(),
            "不得漏检尚未被启动查询访问的坏B-tree"
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!fixture.0.join(format!("database.sqlite3{suffix}")).exists());
        }
    }
    fn crashed(future: bool) -> Fixture {
        let fixture = Fixture::new();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "storage::startup::tests::crashed_wal_fixture_child",
            ])
            .env("ANIMEWALLPAPER_TEST_STARTUP_WAL", &fixture.0)
            .env(
                "ANIMEWALLPAPER_TEST_WAL_FUTURE",
                if future { "true" } else { "false" },
            )
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(
            fixture
                .0
                .join("database.sqlite3-wal")
                .metadata()
                .unwrap()
                .len()
                > 32
        );
        fixture
    }
    #[test]
    fn future_version_only_in_crashed_wal_preserves_main_wal_and_shm() {
        let f = crashed(true);
        let originals: Vec<_> = [
            "database.sqlite3",
            "database.sqlite3-wal",
            "database.sqlite3-shm",
        ]
        .into_iter()
        .map(|name| (f.0.join(name), fs::read(f.0.join(name)).unwrap()))
        .collect();
        let error = match Database::open(&f.0.join("database.sqlite3")) {
            Ok(_) => panic!("future WAL accepted"),
            Err(error) => error,
        };
        assert_eq!(error.code, "database_newer");
        for (path, bytes) in originals {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }
    #[test]
    fn valid_crashed_wal_replays_committed_business_records() {
        let f = crashed(false);
        let database = Database::open(&f.0.join("database.sqlite3")).unwrap();
        assert_eq!(
            database
                .connection
                .query_row("SELECT favorite_id FROM local_favorites", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            42
        );
        assert_eq!(database.settings().unwrap().rating, Rating::All);
    }
    #[test]
    fn scratch_cleans_only_known_files_and_preserves_unknown_residue() {
        let mut scratch = Scratch::new().unwrap();
        fs::write(scratch.path.join(NAMES[0]), b"owned").unwrap();
        let unknown = scratch.path.join("unexpected-file");
        fs::write(&unknown, b"preserve").unwrap();
        assert_eq!(
            scratch.remove().unwrap_err().code,
            "storage_preflight_cleanup"
        );
        assert_eq!(fs::read(&unknown).unwrap(), b"preserve");
        assert!(!scratch.path.join(NAMES[0]).exists());
        fs::remove_file(unknown).unwrap();
        scratch.remove().unwrap();
        assert!(!scratch.path.exists());
    }
    #[test]
    fn private_scratch_and_copy_permissions_are_restricted() {
        let mut scratch = Scratch::new().unwrap();
        let f = Fixture::new();
        let source = f.0.join("source");
        fs::write(&source, b"private").unwrap();
        copy(&source, &scratch.path.join(NAMES[0]), MAX_TOTAL).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&scratch.path).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                fs::metadata(scratch.path.join(NAMES[0]))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        scratch.remove().unwrap();
        assert!(!scratch.path.exists());
    }
    #[tokio::test]
    async fn immediate_storage_actor_restart_keeps_committed_settings_after_old_thread_closes() {
        for _ in 0..8 {
            let f = Fixture::new();
            let first = Storage::start(f.0.clone()).unwrap();
            first.save_rating(Rating::Safe).await.unwrap();
            drop(first);
            let second = Storage::start(f.0.clone()).unwrap();
            assert_eq!(second.settings().await.unwrap().rating, Rating::Safe);
        }
    }
    #[test]
    fn oversized_source_changed_file_and_insufficient_copy_budget_are_rejected() {
        let f = Fixture::new();
        let source = f.0.join("source");
        let output = f.0.join("copy");
        fs::write(&source, b"preserve").unwrap();
        assert_eq!(
            copy(&source, &output, 2).unwrap_err().code,
            "storage_preflight_limit"
        );
        assert!(!output.exists());
        let (digest, metadata) = copy(&source, &output, MAX_TOTAL).unwrap();
        fs::write(&source, b"changed!").unwrap();
        assert_eq!(
            confirm_source(&source, &digest, &metadata)
                .unwrap_err()
                .code,
            "storage_preflight_changed"
        );
        let file = fs::File::create(f.0.join("oversize")).unwrap();
        file.set_len(MAX_FILE + 1).unwrap();
        assert_eq!(
            regular(&f.0.join("oversize")).unwrap_err().code,
            "storage_preflight_limit"
        );
    }
    #[test]
    fn immutable_readonly_uri_handles_posix_and_windows_drive_paths_while_rejecting_unc() {
        assert_eq!(
            immutable_readonly_uri(Path::new("/tmp/data#1/db?v=100%.sqlite3")).as_deref(),
            Some("file:///tmp/data%231/db%3Fv=100%25.sqlite3?immutable=1")
        );
        assert_eq!(
            immutable_readonly_uri(Path::new(r"C:\Users\me\data#1\wallpaper.sqlite3")).as_deref(),
            Some("file:///C:/Users/me/data%231/wallpaper.sqlite3?immutable=1")
        );
        assert_eq!(
            immutable_readonly_uri(Path::new(r"\\?\D:\anime\wallpaper.sqlite3")).as_deref(),
            Some("file:///D:/anime/wallpaper.sqlite3?immutable=1")
        );
        assert!(immutable_readonly_uri(Path::new(r"\\server\share\wallpaper.sqlite3")).is_none());
        assert!(
            immutable_readonly_uri(Path::new(r"\\?\UNC\server\share\wallpaper.sqlite3")).is_none()
        );
        assert!(immutable_readonly_uri(Path::new("//server/share/wallpaper.sqlite3")).is_none());
    }
    #[cfg(unix)]
    #[test]
    fn sidecar_links_and_source_links_never_authorize_external_reads() {
        use std::os::unix::fs::symlink;
        let f = Fixture::new();
        let target = f.0.join("target");
        fs::write(&target, b"preserve").unwrap();
        let path = f.0.join("database.sqlite3");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch("CREATE TABLE marker(value TEXT);")
            .unwrap();
        drop(connection);
        symlink(&target, f.0.join("database.sqlite3-wal")).unwrap();
        assert_eq!(
            preflight_sidecars(&path).unwrap_err().code,
            "storage_preflight"
        );
        assert_eq!(fs::read(target).unwrap(), b"preserve");
        let alias = f.0.join("source-alias");
        fs::hard_link(&path, &alias).unwrap();
        assert_eq!(
            copy(&alias, &f.0.join("must-not-copy"), MAX_TOTAL)
                .unwrap_err()
                .code,
            "storage_preflight"
        );
        assert!(!f.0.join("must-not-copy").exists());
    }
    #[test]
    fn valid_header_with_truncation_or_corrupt_btree_preserves_original_journal() {
        for truncate in [true, false] {
            let f = Fixture::new();
            let path = f.0.join("database.sqlite3");
            let connection = Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "CREATE TABLE marker(value TEXT); INSERT INTO marker VALUES ('preserve');",
                )
                .unwrap();
            drop(connection);
            let mut bytes = fs::read(&path).unwrap();
            if truncate {
                bytes.truncate(150);
            } else {
                bytes[100] = 255;
            }
            fs::write(&path, &bytes).unwrap();
            let journal = f.0.join("database.sqlite3-journal");
            fs::write(&journal, b"preserve-original-journal").unwrap();
            assert!(Database::open(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert_eq!(fs::read(journal).unwrap(), b"preserve-original-journal");
        }
    }

    #[test]
    fn clean_wal_database_uses_readonly_fast_path_without_sidecars_and_rejects_corruption() {
        let f = Fixture::new();
        let path = f.0.join("database.sqlite3");
        {
            let mut db = Database::open(&path).unwrap();
            db.save_rating(Rating::Safe).unwrap();
        }
        // 正常关闭后 WAL 模式不应残留旁文件。
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!f.0.join(format!("database.sqlite3{suffix}")).exists());
        }
        let header = read_header(&path).unwrap().unwrap();
        assert_eq!(header[18], 2, "应保持 WAL 格式头");
        assert_eq!(header_version(&header), Some(MIGRATIONS.len()));
        let before = fs::read(&path).unwrap();
        let summary = preflight_clean_readonly(&path, &|db| snapshots::summary(&db.connection))
            .unwrap()
            .expect("干净关闭的最新版本库应命中只读零拷贝快速路径");
        assert_eq!(summary.local_favorites, 0);
        assert_eq!(fs::read(&path).unwrap(), before);
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!f.0.join(format!("database.sqlite3{suffix}")).exists());
        }

        // 破坏深层 B-tree 后，只读快速路径仍必须拒收且不改原文件、不留旁文件。
        let connection = Connection::open(&path).unwrap();
        let page: i64 = connection
            .query_row(
                "SELECT rootpage FROM sqlite_master WHERE name='posts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let size: i64 = connection
            .pragma_query_value(None, "page_size", |row| row.get(0))
            .unwrap();
        drop(connection);
        let mut corrupt = fs::read(&path).unwrap();
        corrupt[((page - 1) * size) as usize] = 255;
        fs::write(&path, &corrupt).unwrap();
        assert!(preflight_clean_readonly(&path, &|_| Ok(())).is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!f.0.join(format!("database.sqlite3{suffix}")).exists());
        }

        // 确认放宽后的体积上限（> 64 MiB，<= 512 MiB）不再触发误拒。
        let large = f.0.join("large-valid");
        let file = fs::File::create(&large).unwrap();
        file.set_len(65 * 1024 * 1024).unwrap();
        assert!(regular(&large).is_ok());
    }
}
