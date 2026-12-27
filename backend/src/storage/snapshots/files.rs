//! 为既有数据库快照补齐已完成预览的独立副本；不猜旧路径、不恢复原目录。
use super::{SnapshotReceipt, Storage, directory, new_file, regular, verify};
use crate::{
    core::AppError,
    downloads::{FileFormat, validate_image_bytes},
    storage::download_tasks::{self, DownloadTask},
};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

// 只由Rust下载协调器快照当前原生许可；历史destination和备份数据库不签发权限。
pub(crate) struct BackupDirectories {
    pub default: PathBuf,
    pub grants: Vec<Arc<crate::platform::files::DirectoryGrant>>,
}
impl BackupDirectories {
    fn source(
        &self,
        task: &DownloadTask,
    ) -> Result<(PathBuf, Option<Arc<crate::platform::files::DirectoryGrant>>), AppError> {
        let logical = Path::new(&task.destination);
        let parent = logical
            .parent()
            .ok_or_else(|| error("snapshot_backup_legacy"))?;
        let filename = task.filename()?;
        if parent.join(&filename) != logical {
            return Err(error("snapshot_backup_legacy"));
        }
        if parent == self.default {
            directory(&self.default)?;
            return Ok((self.default.join(filename), None));
        }
        let grant = self
            .grants
            .iter()
            .find(|grant| grant.path() == parent)
            .ok_or_else(|| error("snapshot_backup_directory_denied"))?;
        let access = grant
            .access()
            .map_err(|_| error("snapshot_backup_directory_denied"))?;
        Ok((access.join(filename), Some(grant.clone())))
    }
}

const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const MAX_TASKS: usize = 1000;
const MAX_RECEIPT_BYTES: u64 = 256 * 1024;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewBackup {
    pub id: String,
    pub database_sha256: String,
    pub included_count: u32,
    pub omitted_count: u32,
    pub bytes: u64,
    pub path: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRestore {
    pub id: String,
    pub database_sha256: String,
    pub restored_count: u32,
    pub omitted_count: u32,
    pub bytes: u64,
    pub summary: super::SnapshotSummary,
    pub sessions_revoked: bool,
    pub work_paused: bool,
    pub temporary_copy_removed: bool,
}
#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Entry {
    task_id: i64,
    bytes: u64,
    sha256: String,
    width: u32,
    height: u32,
    #[serde(default, skip_serializing_if = "jpeg_format")]
    format: FileFormat,
}
fn jpeg_format(format: &FileFormat) -> bool {
    *format == FileFormat::Jpeg
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Receipt {
    format_version: u32,
    id: String,
    database_sha256: String,
    omitted_count: u32,
    entries: Vec<Entry>,
}
fn error(code: &'static str) -> AppError {
    AppError::new(code, "预览文件备份未确认完成；源图片、数据库和已有备份保留")
}
fn tasks(snapshot: &SnapshotReceipt) -> Result<(Vec<DownloadTask>, u32), AppError> {
    // 旧版本没有可信正文元数据，不能把未提供的文件误报成完整备份。
    if snapshot.manifest.schema_version < 13
        || snapshot.manifest.schema_version as usize > super::MIGRATIONS.len()
    {
        return Err(error("snapshot_backup_legacy"));
    }
    let connection = Connection::open_with_flags(&snapshot.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| error("snapshot_corrupt"))?;
    let total: u32 = connection
        .query_row("SELECT count(*) FROM downloads", [], |row| row.get(0))
        .map_err(|_| error("snapshot_corrupt"))?;
    if total as usize > MAX_TASKS {
        return Err(error("snapshot_backup_limit"));
    }
    let select = if snapshot.manifest.schema_version == 13 {
        format!(
            "{},'preview' AS variant,'jpeg' AS format FROM downloads",
            download_tasks::SELECT_LEGACY
        )
    } else if snapshot.manifest.schema_version < 17 {
        format!(
            "{},variant,'jpeg' AS format FROM downloads",
            download_tasks::SELECT_LEGACY
        )
    } else {
        download_tasks::SELECT.to_owned()
    };
    let mut statement = connection
        .prepare(&format!(
            "{} WHERE state='completed' ORDER BY task_id LIMIT 1001",
            select
        ))
        .map_err(|_| error("snapshot_corrupt"))?;
    let records: Vec<_> = statement
        .query_map([], download_tasks::read)
        .map_err(|_| error("snapshot_corrupt"))?
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| error("snapshot_corrupt"))?;
    let omitted = total
        .checked_sub(records.len() as u32)
        .ok_or_else(|| error("snapshot_corrupt"))?;
    let mut bytes = 0u64;
    for task in &records {
        descriptor(task)?;
        bytes = bytes
            .checked_add(task.expected_bytes)
            .ok_or_else(|| error("snapshot_backup_limit"))?;
        if bytes > MAX_TOTAL_BYTES {
            return Err(error("snapshot_backup_limit"));
        }
    }
    Ok((records, omitted))
}
fn descriptor(task: &DownloadTask) -> Result<Entry, AppError> {
    let (max_bytes, max_dimension, max_pixels) = task.file_limits()?;
    let (width, height) = task
        .width
        .zip(task.height)
        .ok_or_else(|| error("snapshot_backup_legacy"))?;
    let sha256 = task
        .sha256
        .clone()
        .ok_or_else(|| error("snapshot_backup_legacy"))?;
    if task.task_id <= 0
        || task.post_id == 0
        || task.post_id > 9_007_199_254_740_991
        || task.expected_bytes == 0
        || task.expected_bytes > max_bytes
        || task.committed_bytes != task.expected_bytes
        || width == 0
        || height == 0
        || width > max_dimension
        || height > max_dimension
        || u64::from(width) * u64::from(height) > max_pixels
        || sha256.len() != 64
        || !sha256
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(error("snapshot_backup_legacy"));
    }
    Ok(Entry {
        task_id: task.task_id,
        bytes: task.expected_bytes,
        sha256,
        width,
        height,
        format: task.format,
    })
}
fn image(path: &Path, entry: &Entry, task: &DownloadTask) -> Result<Vec<u8>, AppError> {
    // 备份／恢复沿用具体任务的格式与变体预算，不能因原JPEG扩大而放开Sample或PNG。
    if &descriptor(task)? != entry {
        return Err(error("snapshot_backup_corrupt"));
    }
    let initial = match fs::symlink_metadata(path) {
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => {
            return Err(error("snapshot_backup_missing"));
        }
        Err(_) => return Err(error("snapshot_backup_file")),
        Ok(metadata) => metadata,
    };
    regular(path, task.file_limits()?.0)?;
    #[cfg(any(unix, windows))]
    let before_id = crate::platform::files::path_identity(path)
        .map_err(|_| error("snapshot_backup_corrupt"))?;
    let file = File::open(path).map_err(|_| error("snapshot_backup_file"))?;
    let opened = file.metadata().map_err(|_| error("snapshot_backup_file"))?;
    if !opened.is_file() || opened.len() != entry.bytes {
        return Err(error("snapshot_backup_corrupt"));
    }
    #[cfg(any(unix, windows))]
    {
        let open_id = crate::platform::files::file_identity(&file)
            .map_err(|_| error("snapshot_backup_corrupt"))?;
        if before_id.device != open_id.device
            || before_id.inode != open_id.inode
            || open_id.links != 1
        {
            return Err(error("snapshot_backup_corrupt"));
        }
    }
    let _ = initial;
    let mut bytes = Vec::with_capacity(entry.bytes as usize);
    file.take(entry.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error("snapshot_backup_file"))?;
    if bytes.len() as u64 != entry.bytes || format!("{:x}", Sha256::digest(&bytes)) != entry.sha256
    {
        return Err(error("snapshot_backup_corrupt"));
    }
    validate_image_bytes(&bytes, entry.format, (entry.width, entry.height))
        .map_err(|_| error("snapshot_backup_corrupt"))?;
    Ok(bytes)
}
fn filename(entry: &Entry) -> String {
    format!("task-{}.{}", entry.task_id, entry.format.extension())
}
fn output(
    snapshot: &SnapshotReceipt,
    entries: &[Entry],
    omitted: u32,
    folder: &Path,
) -> Result<PreviewBackup, AppError> {
    Ok(PreviewBackup {
        id: snapshot.manifest.id.clone(),
        database_sha256: snapshot.manifest.sha256.clone(),
        included_count: entries.len() as u32,
        omitted_count: omitted,
        bytes: entries.iter().map(|entry| entry.bytes).sum(),
        path: folder
            .to_str()
            .ok_or_else(|| error("snapshot_path"))?
            .into(),
    })
}
pub(super) fn check(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
) -> Result<PreviewBackup, AppError> {
    let id = selected.snapshot_id();
    let snapshot = verify(root, selected)?;
    let (records, omitted) = tasks(&snapshot)?;
    let folder = root.join(id).join("preview-backup");
    directory(&folder)?;
    let receipt = folder.join("receipt.json");
    regular(&receipt, MAX_RECEIPT_BYTES)?;
    let mut bytes = Vec::new();
    File::open(&receipt)
        .map_err(|_| error("snapshot_backup_file"))?
        .take(MAX_RECEIPT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error("snapshot_backup_file"))?;
    if bytes.len() as u64 > MAX_RECEIPT_BYTES {
        return Err(error("snapshot_backup_limit"));
    }
    let receipt: Receipt =
        serde_json::from_slice(&bytes).map_err(|_| error("snapshot_backup_corrupt"))?;
    if receipt.format_version != 1
        || receipt.id != id
        || receipt.database_sha256 != snapshot.manifest.sha256
        || receipt.omitted_count != omitted
        || receipt.entries.len() != records.len()
    {
        return Err(error("snapshot_backup_corrupt"));
    }
    let mut visited = 0;
    for entry in fs::read_dir(&folder).map_err(|_| error("snapshot_backup_file"))? {
        entry.map_err(|_| error("snapshot_backup_file"))?;
        visited += 1;
        if visited > records.len() + 1 {
            return Err(error("snapshot_backup_corrupt"));
        }
    }
    if visited != records.len() + 1 {
        return Err(error("snapshot_backup_corrupt"));
    }
    for (task, entry) in records.iter().zip(&receipt.entries) {
        if &descriptor(task)? != entry {
            return Err(error("snapshot_backup_corrupt"));
        }
        image(&folder.join(filename(entry)), entry, task)?;
    }
    if verify(root, selected)?.manifest != snapshot.manifest {
        return Err(error("snapshot_corrupt"));
    }
    output(&snapshot, &receipt.entries, omitted, &folder)
}
pub(super) fn create(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
    previews: &Path,
) -> Result<PreviewBackup, AppError> {
    create_authorized(
        root,
        selected,
        BackupDirectories {
            default: previews.to_owned(),
            grants: Vec::new(),
        },
    )
}
fn create_authorized(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
    sources: BackupDirectories,
) -> Result<PreviewBackup, AppError> {
    let id = selected.snapshot_id();
    if !root.is_absolute() || !sources.default.is_absolute() {
        return Err(error("snapshot_path"));
    }
    if sources.grants.len() > 16 {
        return Err(error("snapshot_backup_limit"));
    }
    let snapshot = verify(root, selected)?;
    let (records, omitted) = tasks(&snapshot)?;
    let folder = root.join(id).join("preview-backup");
    crate::platform::files::private_dir_builder()
        .create(&folder)
        .map_err(|cause| {
            error(if cause.kind() == std::io::ErrorKind::AlreadyExists {
                "snapshot_backup_exists"
            } else {
                "snapshot_backup_file"
            })
        })?;
    let mut created = Vec::new();
    let published = folder.join("receipt.json");
    let pending = folder.join(".receipt.pending");
    let result = (|| {
        let mut entries = Vec::new();
        let mut used_grants = Vec::new();
        for task in &records {
            let (expected, grant) = sources.source(task)?;
            let entry = descriptor(task)?;
            let bytes = image(&expected, &entry, task)?;
            if let Some(grant) = grant {
                grant
                    .access()
                    .map_err(|_| error("snapshot_backup_directory_denied"))?;
                used_grants.push(grant);
            }
            let path = folder.join(filename(&entry));
            let mut file = new_file(&path)?;
            created.push(path);
            file.write_all(&bytes)
                .and_then(|()| file.sync_all())
                .map_err(|_| error("snapshot_backup_file"))?;
            entries.push(entry);
        }
        if verify(root, selected)?.manifest != snapshot.manifest {
            return Err(error("snapshot_corrupt"));
        }
        for grant in used_grants {
            grant
                .access()
                .map_err(|_| error("snapshot_backup_directory_denied"))?;
        }
        let receipt = Receipt {
            format_version: 1,
            id: id.into(),
            database_sha256: snapshot.manifest.sha256.clone(),
            omitted_count: omitted,
            entries,
        };
        let bytes = serde_json::to_vec(&receipt).map_err(|_| error("snapshot_backup_file"))?;
        if bytes.len() as u64 > MAX_RECEIPT_BYTES {
            return Err(error("snapshot_backup_limit"));
        }
        let mut file = new_file(&pending)?;
        created.push(pending.clone());
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| error("snapshot_backup_file"))?;
        drop(file);
        crate::platform::files::publish_no_replace(&pending, &published)
            .map_err(|_| error("snapshot_backup_file"))?;
        match fs::remove_file(&pending) {
            Ok(()) => (),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(error("snapshot_unknown")),
        }
        crate::platform::files::sync_directory(&folder).map_err(|_| error("snapshot_unknown"))?;
        crate::platform::files::sync_directory(&root.join(id))
            .map_err(|_| error("snapshot_unknown"))?;
        check(root, selected)
    })();
    if result.is_err() && fs::symlink_metadata(&published).is_err() {
        for file in created {
            let _ = fs::remove_file(file);
        }
        if fs::remove_dir(&folder).is_err() {
            return Err(error("snapshot_backup_cleanup"));
        }
    }
    result
}
impl Storage {
    pub(crate) async fn preview_backup_authorized(
        &self,
        root: PathBuf,
        expected: super::SnapshotManifest,
        sources: BackupDirectories,
    ) -> Result<PreviewBackup, AppError> {
        if !super::valid_id(&expected.id) {
            return Err(error("invalid_input"));
        }
        self.run_preview_task(move || create_authorized(&root, &expected, sources))
            .await
    }
    pub async fn preview_backup(
        &self,
        root: PathBuf,
        expected: super::SnapshotManifest,
        previews: Option<PathBuf>,
    ) -> Result<PreviewBackup, AppError> {
        if !super::valid_id(&expected.id) {
            return Err(error("invalid_input"));
        }
        // 独立快照数据库与图像副本在blocking线程处理，不占用在线业务存储线程。
        self.run_preview_task(move || match previews {
            Some(path) => create(&root, &expected, &path),
            None => check(&root, &expected),
        })
        .await
    }
    pub async fn rehearse_preview_backup(
        &self,
        root: PathBuf,
        expected: super::SnapshotManifest,
    ) -> Result<PreviewRestore, AppError> {
        if !super::valid_id(&expected.id) {
            return Err(error("invalid_input"));
        }
        self.run_preview_task(move || rehearse(&root, &expected))
            .await
    }
    pub(super) async fn run_preview_task<F, T>(&self, task: F) -> Result<T, AppError>
    where
        F: FnOnce() -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        let permit = self
            .snapshots
            .clone()
            .try_acquire_owned()
            .map_err(|_| error("snapshot_busy"))?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            task()
        })
        .await
        .map_err(|_| error("snapshot_backup_file"))?
    }
}

struct RestoredImages {
    path: PathBuf,
    files: Vec<PathBuf>,
    removed: bool,
}
impl RestoredImages {
    fn remove(&mut self) -> Result<(), AppError> {
        if self.removed {
            return Ok(());
        }
        for file in &self.files {
            match fs::remove_file(file) {
                Ok(()) => {}
                Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(error("snapshot_backup_cleanup")),
            }
        }
        match fs::remove_dir(&self.path) {
            Ok(()) => {}
            Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(error("snapshot_backup_cleanup")),
        }
        self.removed = true;
        Ok(())
    }
}
impl Drop for RestoredImages {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}
pub(super) fn rehearse(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
) -> Result<PreviewRestore, AppError> {
    let folder = root.join(format!(
        ".rehearsal-files-{}-{}",
        std::process::id(),
        super::NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut prepared = prepare_copy(root, selected, folder, "database.sqlite3")?;
    prepared.images.remove()?;
    prepared.database.remove()?;
    prepared.report.temporary_copy_removed = true;
    Ok(prepared.report)
}

pub(super) struct PreparedCopy {
    pub report: PreviewRestore,
    images: RestoredImages,
    database: super::RehearsalCopy,
}
impl PreparedCopy {
    pub fn retain(mut self) -> PreviewRestore {
        self.images.removed = true;
        self.database.removed = true;
        self.report
    }
}
pub(super) fn prepare_copy(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
    folder: PathBuf,
    database_name: &'static str,
) -> Result<PreparedCopy, AppError> {
    prepare_copy_mode(root, selected, folder, database_name, true)
}
pub(super) fn prepare_database_copy(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
    folder: PathBuf,
    database_name: &'static str,
) -> Result<PreparedCopy, AppError> {
    prepare_copy_mode(root, selected, folder, database_name, false)
}
fn prepare_copy_mode(
    root: &Path,
    selected: &(impl super::SnapshotSource + ?Sized),
    folder: PathBuf,
    database_name: &'static str,
    include_images: bool,
) -> Result<PreparedCopy, AppError> {
    let id = selected.snapshot_id();
    if !root.is_absolute() {
        return Err(error("snapshot_path"));
    }
    // 仅数据库是明确选择，不在图片备份损坏时静默降级。
    let backup = if include_images {
        Some(check(root, selected)?)
    } else {
        None
    };
    let snapshot = verify(root, selected)?;
    let (records, mut omitted) = if include_images {
        tasks(&snapshot)?
    } else {
        (Vec::new(), 0)
    };
    if !folder.is_absolute() || !matches!(database_name, "database.sqlite3" | "wallpaper.sqlite3") {
        return Err(error("snapshot_path"));
    }
    let builder = crate::platform::files::private_dir_builder();
    builder
        .create(&folder)
        .map_err(|_| error("snapshot_backup_file"))?;
    let mut temporary = super::RehearsalCopy {
        path: folder,
        database_name,
        removed: false,
    };
    let mut images = RestoredImages {
        path: temporary.path.join("saved-previews"),
        files: Vec::new(),
        removed: false,
    };
    let result = (|| {
        builder
            .create(&images.path)
            .map_err(|_| error("snapshot_backup_file"))?;
        let path = temporary.path.join(database_name);
        let mut output = new_file(&path)?;
        let bytes = std::io::copy(
            &mut File::open(&snapshot.path)
                .map_err(|_| error("snapshot_backup_file"))?
                .take(super::MAX_BYTES + 1),
            &mut output,
        )
        .map_err(|_| error("snapshot_backup_file"))?;
        output
            .sync_all()
            .map_err(|_| error("snapshot_backup_file"))?;
        drop(output);
        if bytes != snapshot.manifest.bytes || super::hash(&path)? != snapshot.manifest.sha256 {
            return Err(error("snapshot_corrupt"));
        }
        super::inspect(&path, snapshot.manifest.schema_version)?;
        let mut database =
            super::Database::open(&path).map_err(|_| error("snapshot_rehearsal_failed"))?;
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
        if !include_images {
            let mut statement = database
                .connection
                .prepare(&format!(
                    "{} ORDER BY task_id LIMIT 1001",
                    download_tasks::SELECT
                ))
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            let tasks = statement
                .query_map([], download_tasks::read)
                .map_err(|_| error("snapshot_rehearsal_failed"))?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            if tasks.len() > MAX_TASKS {
                return Err(error("snapshot_backup_limit"));
            }
            omitted = tasks.len() as u32;
            let transaction = database
                .connection
                .unchecked_transaction()
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            for task in tasks {
                // 不探测旧路径；所有下载历史只绑定新的空目录，未恢复图片明确暂停。
                let destination = images.path.join(task.filename()?);
                transaction.execute("UPDATE downloads SET destination=?1, state=CASE WHEN state='completed' THEN 'paused' ELSE state END, error_code=CASE WHEN state='completed' THEN 'file_missing' ELSE error_code END, committed_bytes=0, needs_verification=0, revision=revision+1 WHERE task_id=?2", rusqlite::params![destination.to_str().ok_or_else(|| error("snapshot_path"))?,task.task_id]).map_err(|_| error("snapshot_rehearsal_failed"))?;
            }
            transaction
                .commit()
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
        }
        let mut restored_updates = Vec::with_capacity(records.len());
        for task in &records {
            let entry = descriptor(task)?;
            let bytes = image(
                &Path::new(
                    &backup
                        .as_ref()
                        .ok_or_else(|| error("snapshot_backup_missing"))?
                        .path,
                )
                .join(filename(&entry)),
                &entry,
                task,
            )?;
            let restored = images.path.join(task.filename()?);
            // 多条同图历史可共享已核验的同一副本；摘要／尺寸不同则拒绝。
            if images.files.contains(&restored) {
                image(&restored, &entry, task)?;
            } else {
                let mut output = new_file(&restored)?;
                images.files.push(restored.clone());
                output
                    .write_all(&bytes)
                    .and_then(|()| output.sync_all())
                    .map_err(|_| error("snapshot_backup_file"))?;
            }
            restored_updates.push((task.task_id, restored));
        }
        // 收集未包含在已恢复图片清单中的非完成（paused/failed 等）下载记录，一并重绑定到恢复目录，
        // 避免带图恢复的独立副本在重试旧暂停任务时写回原生产下载目录。
        let mut unbacked_updates = Vec::new();
        if include_images {
            let restored_ids: std::collections::HashSet<i64> =
                restored_updates.iter().map(|(id, _)| *id).collect();
            let mut statement = database
                .connection
                .prepare(&format!(
                    "{} ORDER BY task_id LIMIT 1001",
                    download_tasks::SELECT
                ))
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            let all_tasks = statement
                .query_map([], download_tasks::read)
                .map_err(|_| error("snapshot_rehearsal_failed"))?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            if all_tasks.len() > MAX_TASKS {
                return Err(error("snapshot_backup_limit"));
            }
            for task in all_tasks {
                if !restored_ids.contains(&task.task_id) {
                    unbacked_updates.push((task.task_id, images.path.join(task.filename()?)));
                }
            }
        }
        // 将全部恢复目标路径更新合并进单一事务，消除最高 1000 次串行 autocommit fsync。
        if !restored_updates.is_empty() || !unbacked_updates.is_empty() {
            let transaction = database
                .connection
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            {
                let mut update = transaction
                    .prepare("UPDATE downloads SET destination=?1 WHERE task_id=?2")
                    .map_err(|_| error("snapshot_rehearsal_failed"))?;
                for (task_id, restored) in &restored_updates {
                    update
                        .execute(rusqlite::params![
                            restored.to_str().ok_or_else(|| error("snapshot_path"))?,
                            task_id
                        ])
                        .map_err(|_| error("snapshot_rehearsal_failed"))?;
                }
                let mut rebind = transaction
                    .prepare("UPDATE downloads SET destination=?1, state=CASE WHEN state='completed' THEN 'paused' ELSE state END, error_code=CASE WHEN state='completed' THEN 'file_missing' ELSE error_code END, committed_bytes=0, needs_verification=0, revision=revision+1 WHERE task_id=?2")
                    .map_err(|_| error("snapshot_rehearsal_failed"))?;
                for (task_id, destination) in &unbacked_updates {
                    rebind
                        .execute(rusqlite::params![
                            destination.to_str().ok_or_else(|| error("snapshot_path"))?,
                            task_id
                        ])
                        .map_err(|_| error("snapshot_rehearsal_failed"))?;
                }
            }
            transaction
                .commit()
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
        }
        let mut select_restored = database
            .connection
            .prepare(&format!("{} WHERE task_id=?1", download_tasks::SELECT))
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        for (task_id, restored) in &restored_updates {
            let restored_task = select_restored
                .query_row([task_id], download_tasks::read)
                .map_err(|_| error("snapshot_rehearsal_failed"))?;
            if restored_task.state != "completed"
                || !restored_task.needs_verification
                || restored_task.destination
                    != restored.to_str().ok_or_else(|| error("snapshot_path"))?
            {
                return Err(error("snapshot_rehearsal_failed"));
            }
            image(restored, &descriptor(&restored_task)?, &restored_task)?;
        }
        drop(select_restored);
        let summary = super::summary(&database.connection)?;
        let integrity: String = database
            .connection
            .pragma_query_value(None, "quick_check", |row| row.get(0))
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let foreign_error = database
            .connection
            .prepare("PRAGMA foreign_key_check")
            .map_err(|_| error("snapshot_rehearsal_failed"))?
            .exists([])
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let active_sessions: i64 = database
            .connection
            .query_row(
                "SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        let active_work:i64=database.connection.query_row("SELECT (SELECT count(*) FROM account_scans WHERE state='scanning')+(SELECT count(*) FROM sync_operations WHERE state IN ('pending','submitting'))+(SELECT count(*) FROM downloads WHERE state IN ('pending','transferring') OR (state='completed' AND needs_verification=0))",[],|row|row.get(0)).map_err(|_|error("snapshot_rehearsal_failed"))?;
        if integrity != "ok"
            || foreign_error
            || snapshot
                .summary
                .as_ref()
                .is_some_and(|before| before != &summary)
            || active_sessions != 0
            || active_work != 0
        {
            return Err(error("snapshot_rehearsal_failed"));
        }
        database
            .settings()
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        // 保留的恢复副本发布为完整单文件，不依赖仍在打开的WAL连接。
        database
            .connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;")
            .map_err(|_| error("snapshot_rehearsal_failed"))?;
        drop(database);
        if backup.as_ref().is_some_and(|backup| {
            check(root, selected).map_or(true, |checked| {
                checked.database_sha256 != backup.database_sha256
            })
        }) || verify(root, selected)?.manifest != snapshot.manifest
        {
            return Err(error("snapshot_corrupt"));
        }
        Ok(PreviewRestore {
            id: id.into(),
            database_sha256: snapshot.manifest.sha256,
            restored_count: records.len() as u32,
            omitted_count: omitted,
            bytes: backup.as_ref().map_or(0, |backup| backup.bytes),
            summary,
            sessions_revoked: true,
            work_paused: true,
            temporary_copy_removed: false,
        })
    })();
    match result {
        Ok(report) => Ok(PreparedCopy {
            report,
            images,
            database: temporary,
        }),
        Err(cause) => {
            images.remove()?;
            temporary.remove()?;
            Err(cause)
        }
    }
}

pub(super) fn verify_profile_images(
    snapshot: &SnapshotReceipt,
    directory: &Path,
) -> Result<(u32, u32, u64), AppError> {
    let (records, omitted) = tasks(snapshot)?;
    let mut bytes = 0;
    let mut names = std::collections::HashSet::new();
    for task in &records {
        let path = directory.join(task.filename()?);
        if task.destination != path.to_str().ok_or_else(|| error("snapshot_path"))? {
            return Err(error("snapshot_path"));
        }
        let entry = descriptor(task)?;
        image(&path, &entry, task)?;
        bytes += entry.bytes;
        names.insert(path);
    }
    for entry in fs::read_dir(directory).map_err(|_| error("snapshot_backup_file"))? {
        if !names.contains(&entry.map_err(|_| error("snapshot_backup_file"))?.path()) {
            return Err(error("snapshot_backup_corrupt"));
        }
    }
    Ok((records.len() as u32, omitted, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Database;
    use rusqlite::params;
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-preview-backup-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn jpeg() -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
            .write_to(&mut buffer, image::ImageFormat::Jpeg)
            .unwrap();
        buffer.into_inner()
    }
    #[test]
    fn larger_original_jpeg_backup_restore_uses_its_task_budget_and_preserves_source() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let (bytes, (width, height)) = crate::downloads::large_jpeg_fixture();
        let path = previews.join("yandere-1-original.jpg");
        fs::write(&path, bytes).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        database.connection.execute("INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,variant,format) VALUES('yandere',1,?1,'completed',?2,?2,?3,?4,?5,'original','jpeg')",params![path.to_str().unwrap(),bytes.len() as i64,format!("{:x}",Sha256::digest(bytes)),width,height]).unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let backup = create(&root, &snapshot.manifest.id, &previews).unwrap();
        assert_eq!(backup.bytes, bytes.len() as u64);
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap().included_count,
            1
        );
        let restored = rehearse(&root, &snapshot.manifest.id).unwrap();
        assert_eq!(restored.restored_count, 1);
        assert!(restored.temporary_copy_removed);
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(
            fs::read(Path::new(&backup.path).join("task-1.jpg")).unwrap(),
            bytes
        );
        database
            .connection
            .execute("UPDATE downloads SET variant='sample' WHERE post_id=1", [])
            .unwrap();
        let limited = database.create_snapshot(&root).unwrap();
        assert_eq!(
            create(&root, &limited.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_legacy"
        );
    }
    fn completed(database: &Database, previews: &Path, id: i64, bytes: &[u8]) -> PathBuf {
        let path = previews.join(format!("yandere-{id}-preview.jpg"));
        fs::write(&path, bytes).unwrap();
        database.connection.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height) VALUES (?1,'yandere',?1,?2,'completed',?3,?3,?4,32,24)",params![id,path.to_str().unwrap(),bytes.len() as i64,format!("{:x}",Sha256::digest(bytes))]).unwrap();
        path
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn authorized_external_and_default_images_backup_independently_and_restore_without_granting_source_paths()
     {
        let dir = Directory::new();
        let default = dir.0.join("saved-previews");
        let external = dir.0.join("external");
        fs::create_dir(&default).unwrap();
        fs::create_dir(&external).unwrap();
        let grant = crate::platform::files::DirectoryGrant::open(&external).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        database
            .save_download_directory_permission(Some(grant.identity().unwrap()))
            .unwrap();
        let bytes = jpeg();
        let default_file = completed(&database, &default, 1, &bytes);
        let external_file = completed(&database, &external, 2, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let source_database = fs::read(&snapshot.path).unwrap();
        let result = create_authorized(
            &root,
            &snapshot.manifest.id,
            BackupDirectories {
                default,
                grants: vec![grant],
            },
        )
        .unwrap();
        assert_eq!(result.included_count, 2);
        assert_eq!(result.omitted_count, 0);
        assert_eq!(result.bytes, 2 * bytes.len() as u64);
        fs::remove_file(&default_file).unwrap();
        fs::remove_file(&external_file).unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap().included_count,
            2
        );
        let restored = rehearse(&root, &snapshot.manifest.id).unwrap();
        assert_eq!(restored.restored_count, 2);
        assert!(
            restored.sessions_revoked && restored.work_paused && restored.temporary_copy_removed
        );
        assert!(database.download_directory_permission().unwrap().is_some());
        assert_eq!(fs::read(&snapshot.path).unwrap(), source_database);
        assert_eq!(
            fs::read(Path::new(&result.path).join("task-2.jpg")).unwrap(),
            bytes
        );
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn history_and_persisted_permission_do_not_authorize_external_backup_without_current_grant() {
        let dir = Directory::new();
        let external = dir.0.join("external");
        fs::create_dir(&external).unwrap();
        let grant = crate::platform::files::DirectoryGrant::open(&external).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        database
            .save_download_directory_permission(Some(grant.identity().unwrap()))
            .unwrap();
        let bytes = jpeg();
        let file = completed(&database, &external, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        assert_eq!(
            create_authorized(
                &root,
                &snapshot.manifest.id,
                BackupDirectories {
                    default: dir.0.join("absent-default"),
                    grants: Vec::new()
                }
            )
            .unwrap_err()
            .code,
            "snapshot_backup_directory_denied"
        );
        assert!(
            !root
                .join(&snapshot.manifest.id)
                .join("preview-backup")
                .exists()
        );
        assert_eq!(fs::read(file).unwrap(), bytes);
        assert!(database.download_directory_permission().unwrap().is_some());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn replaced_authorized_directory_never_reads_replacement_or_publishes_partial_backup() {
        let dir = Directory::new();
        let external = dir.0.join("external");
        fs::create_dir(&external).unwrap();
        let grant = crate::platform::files::DirectoryGrant::open(&external).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        completed(&database, &external, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let moved = dir.0.join("original");
        fs::rename(&external, &moved).unwrap();
        fs::create_dir(&external).unwrap();
        let replacement = external.join("yandere-1-preview.jpg");
        fs::write(&replacement, b"replacement-user-data").unwrap();
        assert_eq!(
            create_authorized(
                &root,
                &snapshot.manifest.id,
                BackupDirectories {
                    default: dir.0.join("absent-default"),
                    grants: vec![grant]
                }
            )
            .unwrap_err()
            .code,
            "snapshot_backup_directory_denied"
        );
        assert!(
            !root
                .join(&snapshot.manifest.id)
                .join("preview-backup")
                .exists()
        );
        assert_eq!(fs::read(replacement).unwrap(), b"replacement-user-data");
        assert_eq!(
            fs::read(moved.join("yandere-1-preview.jpg")).unwrap(),
            bytes
        );
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn authorized_directory_does_not_authorize_symlinked_images_or_allow_overwriting_existing_backup()
     {
        let dir = Directory::new();
        let external = dir.0.join("external");
        fs::create_dir(&external).unwrap();
        let grant = crate::platform::files::DirectoryGrant::open(&external).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        let file = completed(&database, &external, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let saved = dir.0.join("user-image.jpg");
        fs::rename(&file, &saved).unwrap();
        std::os::unix::fs::symlink(&saved, &file).unwrap();
        let sources = || BackupDirectories {
            default: dir.0.join("absent-default"),
            grants: vec![grant.clone()],
        };
        assert!(create_authorized(&root, &snapshot.manifest.id, sources()).is_err());
        assert_eq!(fs::read(&saved).unwrap(), bytes);
        fs::remove_file(&file).unwrap();
        fs::rename(&saved, &file).unwrap();
        let report = create_authorized(&root, &snapshot.manifest.id, sources()).unwrap();
        assert_eq!(
            create_authorized(&root, &snapshot.manifest.id, sources())
                .unwrap_err()
                .code,
            "snapshot_backup_exists"
        );
        assert_eq!(
            fs::read(Path::new(&report.path).join("task-1.jpg")).unwrap(),
            bytes
        );
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
    #[test]
    fn integrated_restore_rebinds_only_copy_paths_keeps_unfinished_paused_and_removes_temporary_files()
     {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        let source = completed(&database, &previews, 1, &bytes);
        database
            .save_download_directory_permission(Some(
                crate::storage::download_directory::DirectoryIdentity {
                    path: if cfg!(windows) {
                        r"C:\never\access\external"
                    } else {
                        "/never/access/external"
                    }
                    .into(),
                    device: 1,
                    inode: 2,
                },
            ))
            .unwrap();
        database.connection.execute_batch("UPDATE account_read_sessions SET remote_user_id=11,generation=4 WHERE site='yandere'; INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,state) VALUES ('yandere',11,1,3,'submitting'); INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',2,'/never-read','transferring');").unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        create(&root, &snapshot.manifest.id, &previews).unwrap();
        fs::remove_file(&source).unwrap();
        let original = fs::read(&snapshot.path).unwrap();
        let report = rehearse(&root, &snapshot.manifest.id).unwrap();
        assert!(database.download_directory_permission().unwrap().is_some());
        assert_eq!(
            (report.restored_count, report.omitted_count, report.bytes),
            (1, 1, bytes.len() as u64)
        );
        assert!(report.sessions_revoked && report.work_paused && report.temporary_copy_removed);
        assert_eq!(report.summary.download_records, 2);
        assert_eq!(fs::read(&snapshot.path).unwrap(), original);
        assert!(!source.exists());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(
            database
                .connection
                .query_row(
                    "SELECT destination FROM downloads WHERE task_id=1",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            source.to_str().unwrap()
        );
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
            check(&root, &snapshot.manifest.id).unwrap().included_count,
            1
        );
    }
    #[test]
    fn same_image_history_restores_shared_copy_and_corruption_never_reports_success() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        completed(&database, &previews, 1, &bytes);
        database.connection.execute_batch("INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height) SELECT site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height FROM downloads WHERE task_id=1;").unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let backup = create(&root, &snapshot.manifest.id, &previews).unwrap();
        assert_eq!(
            rehearse(&root, &snapshot.manifest.id)
                .unwrap()
                .restored_count,
            2
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let archived = Path::new(&backup.path).join("task-2.jpg");
        fs::write(&archived, b"invalid-image").unwrap();
        assert_eq!(
            rehearse(&root, &snapshot.manifest.id).unwrap_err().code,
            "snapshot_backup_corrupt"
        );
        assert_eq!(fs::read(&archived).unwrap(), b"invalid-image");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let private = dir.0.join("owned-images");
        fs::create_dir(&private).unwrap();
        fs::write(private.join("user-file"), b"preserve").unwrap();
        let mut files = RestoredImages {
            path: private.clone(),
            files: vec![],
            removed: false,
        };
        assert_eq!(files.remove().unwrap_err().code, "snapshot_backup_cleanup");
        drop(files);
        assert_eq!(fs::read(private.join("user-file")).unwrap(), b"preserve");
    }
    #[tokio::test]
    async fn dropped_preview_task_keeps_actual_worker_permit_and_finishes_publication() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        completed(&database, &previews, 1, &jpeg());
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let storage = Storage::start(dir.0.join("live")).unwrap();
        let copy = storage.clone();
        let path = root.clone();
        let id = snapshot.manifest.id.clone();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (finished_tx, finished_rx) = tokio::sync::oneshot::channel();
        let pending = tokio::spawn(async move {
            copy.run_preview_task(move || {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                let result = create(&path, &id, &previews);
                finished_tx.send(result.as_ref().is_ok()).unwrap();
                result
            })
            .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), started_rx)
            .await
            .unwrap()
            .unwrap();
        pending.abort();
        let _ = pending.await;
        assert_eq!(
            storage
                .rehearse_preview_backup(root.clone(), snapshot.manifest.clone())
                .await
                .unwrap_err()
                .code,
            "snapshot_busy"
        );
        release_tx.send(()).unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(2), finished_rx)
                .await
                .unwrap()
                .unwrap()
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if let Ok(permit) = storage.snapshots.clone().try_acquire_owned() {
                    drop(permit);
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap().included_count,
            1
        );
        assert!(
            storage
                .rehearse_preview_backup(root, snapshot.manifest)
                .await
                .unwrap()
                .temporary_copy_removed
        );
    }
    #[test]
    fn backup_publishes_verified_independent_images_omits_unfinished_and_never_overwrites() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        let source = completed(&database, &previews, 1, &bytes);
        database.connection.execute_batch("INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',2,'/never-read','transferring');").unwrap();
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let database_bytes = fs::read(&snapshot.path).unwrap();
        let report = create(&root, &snapshot.manifest.id, &previews).unwrap();
        assert_eq!(
            (report.included_count, report.omitted_count, report.bytes),
            (1, 1, bytes.len() as u64)
        );
        let archived = Path::new(&report.path).join("task-1.jpg");
        assert_eq!(fs::read(&archived).unwrap(), bytes);
        assert_eq!(fs::read(&source).unwrap(), bytes);
        assert_eq!(
            create(&root, &snapshot.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_exists"
        );
        fs::remove_file(source).unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap().included_count,
            1
        );
        assert_eq!(fs::read(&snapshot.path).unwrap(), database_bytes);
        assert_eq!(fs::read(archived).unwrap(), bytes);
        assert_eq!(
            database
                .connection
                .query_row("SELECT state FROM downloads WHERE post_id=2", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "transferring"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&report.path).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
    }
    #[test]
    fn missing_changed_undecodable_and_foreign_paths_never_publish_and_preserve_sources() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        let source = completed(&database, &previews, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let folder = root.join(&snapshot.manifest.id).join("preview-backup");
        fs::remove_file(&source).unwrap();
        assert_eq!(
            create(&root, &snapshot.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_missing"
        );
        assert!(!folder.exists());
        let mut changed = bytes.clone();
        changed[10] ^= 1;
        fs::write(&source, &changed).unwrap();
        assert_eq!(
            create(&root, &snapshot.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_corrupt"
        );
        assert_eq!(fs::read(&source).unwrap(), changed);
        assert!(!folder.exists());
        database
            .connection
            .execute(
                "UPDATE downloads SET destination='/outside/private.jpg'",
                [],
            )
            .unwrap();
        let foreign = database.create_snapshot(&root).unwrap();
        assert_eq!(
            create(&root, &foreign.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_legacy"
        );
        database
            .connection
            .execute(
                "UPDATE downloads SET destination=?1,sha256=?2",
                params![
                    source.to_str().unwrap(),
                    format!("{:x}", Sha256::digest(b"not-jpeg"))
                ],
            )
            .unwrap();
        database
            .connection
            .execute(
                "UPDATE downloads SET expected_bytes=8,committed_bytes=8",
                [],
            )
            .unwrap();
        fs::write(&source, b"not-jpeg").unwrap();
        let malformed = database.create_snapshot(&root).unwrap();
        assert_eq!(
            create(&root, &malformed.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_corrupt"
        );
        assert_eq!(fs::read(source).unwrap(), b"not-jpeg");
    }
    #[test]
    fn altered_receipt_body_and_unregistered_files_are_rejected_without_deletion() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        completed(&database, &previews, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let report = create(&root, &snapshot.manifest.id, &previews).unwrap();
        let folder = Path::new(&report.path);
        let receipt_path = folder.join("receipt.json");
        let saved = fs::read(&receipt_path).unwrap();
        let mut receipt: Receipt = serde_json::from_slice(&saved).unwrap();
        receipt.database_sha256 = "a".repeat(64);
        fs::write(&receipt_path, serde_json::to_vec(&receipt).unwrap()).unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap_err().code,
            "snapshot_backup_corrupt"
        );
        fs::write(&receipt_path, &saved).unwrap();
        let extra = folder.join("user-file");
        fs::write(&extra, b"preserve").unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap_err().code,
            "snapshot_backup_corrupt"
        );
        assert_eq!(fs::read(&extra).unwrap(), b"preserve");
        fs::remove_file(extra).unwrap();
        let image = folder.join("task-1.jpg");
        let mut changed = bytes.clone();
        changed[10] ^= 1;
        fs::write(&image, &changed).unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap_err().code,
            "snapshot_backup_corrupt"
        );
        assert_eq!(fs::read(image).unwrap(), changed);
        assert_eq!(fs::read(receipt_path).unwrap(), saved);
    }
    #[test]
    fn empty_backup_is_explicit_and_limits_old_versions_and_crash_residue_are_preserved() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let root = dir.0.join("snapshots");
        database.connection.execute_batch("INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',1,'/never-read','paused');").unwrap();
        let snapshot = database.create_snapshot(&root).unwrap();
        let empty = create(&root, &snapshot.manifest.id, &previews).unwrap();
        assert_eq!(
            (empty.included_count, empty.omitted_count, empty.bytes),
            (0, 1, 0)
        );
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap().omitted_count,
            1
        );
        database
            .connection
            .execute_batch("DELETE FROM downloads;")
            .unwrap();
        for id in 1..=257 {
            database.connection.execute("INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height) VALUES ('yandere',?1,'/never-read','completed',524288,524288,?2,32,24)",params![id,"a".repeat(64)]).unwrap();
        }
        let large = database.create_snapshot(&root).unwrap();
        assert_eq!(
            create(&root, &large.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_limit"
        );
        assert!(
            !root
                .join(&large.manifest.id)
                .join("preview-backup")
                .exists()
        );
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(super::super::MIGRATIONS[0])
            .unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();
        let mut old = Database { connection };
        let old = old.create_snapshot(&root).unwrap();
        assert_eq!(
            create(&root, &old.manifest.id, &previews).unwrap_err().code,
            "snapshot_backup_legacy"
        );
        let folder = root.join(&snapshot.manifest.id).join("preview-backup");
        fs::write(folder.join(".receipt.pending"), b"preserve").unwrap();
        assert_eq!(
            create(&root, &snapshot.manifest.id, &previews)
                .unwrap_err()
                .code,
            "snapshot_backup_exists"
        );
        assert_eq!(
            fs::read(folder.join(".receipt.pending")).unwrap(),
            b"preserve"
        );
    }
    #[cfg(unix)]
    #[test]
    fn schema13_backup_stays_readonly_and_sample_jpeg_original_png_restore_their_own_filenames() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let connection = Connection::open(dir.0.join("old.sqlite3")).unwrap();
        for migration in &super::super::MIGRATIONS[..13] {
            connection.execute_batch(migration).unwrap();
        }
        connection.pragma_update(None, "user_version", 13).unwrap();
        let mut old = Database { connection };
        let bytes = jpeg();
        completed(&old, &previews, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = old.create_snapshot(&root).unwrap();
        assert_eq!(snapshot.manifest.schema_version, 13);
        create(&root, &snapshot.manifest.id, &previews).unwrap();
        assert_eq!(
            check(&root, &snapshot.manifest.id).unwrap().included_count,
            1
        );
        rehearse(&root, &snapshot.manifest.id).unwrap();
        let source =
            Connection::open_with_flags(&snapshot.path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(
            source
                .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            13
        );
        let mut current = Database::open(&dir.0.join("current.sqlite3")).unwrap();
        let previous = completed(&current, &previews, 2, &bytes);
        let sample = previews.join("yandere-2-sample.jpg");
        fs::rename(previous, &sample).unwrap();
        current
            .connection
            .execute(
                "UPDATE downloads SET variant='sample',destination=?1 WHERE task_id=2",
                [sample.to_str().unwrap()],
            )
            .unwrap();
        let jpeg_previous = completed(&current, &previews, 3, &bytes);
        let jpeg_path = previews.join("yandere-3-jpeg.jpg");
        fs::rename(jpeg_previous, &jpeg_path).unwrap();
        current
            .connection
            .execute(
                "UPDATE downloads SET variant='jpeg',destination=?1 WHERE task_id=3",
                [jpeg_path.to_str().unwrap()],
            )
            .unwrap();
        let previous = completed(&current, &previews, 4, &bytes);
        let original = previews.join("yandere-4-original.jpg");
        fs::rename(previous, &original).unwrap();
        current
            .connection
            .execute(
                "UPDATE downloads SET variant='original',destination=?1 WHERE task_id=4",
                [original.to_str().unwrap()],
            )
            .unwrap();
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(32, 24))
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        let png_bytes = cursor.into_inner();
        let previous = completed(&current, &previews, 5, &png_bytes);
        let png = previews.join("yandere-5-original.png");
        fs::rename(previous, &png).unwrap();
        current.connection.execute("UPDATE downloads SET variant='original',format='png',destination=?1 WHERE task_id=5",[png.to_str().unwrap()]).unwrap();
        let snapshot = current.create_snapshot(&root).unwrap();
        assert_eq!(
            snapshot.manifest.schema_version as usize,
            super::super::MIGRATIONS.len()
        );
        create(&root, &snapshot.manifest.id, &previews).unwrap();
        assert_eq!(
            rehearse(&root, &snapshot.manifest.id)
                .unwrap()
                .restored_count,
            4
        );
        assert_eq!(fs::read(sample).unwrap(), bytes);
        assert_eq!(fs::read(jpeg_path).unwrap(), bytes);
        assert_eq!(fs::read(original).unwrap(), bytes);
        assert_eq!(fs::read(png).unwrap(), png_bytes);
    }
    #[cfg(unix)]
    #[test]
    fn linked_directories_source_images_and_archive_images_are_not_followed() {
        let dir = Directory::new();
        let previews = dir.0.join("saved-previews");
        fs::create_dir(&previews).unwrap();
        let mut database = Database::open(&dir.0.join("source.sqlite3")).unwrap();
        let bytes = jpeg();
        let source = completed(&database, &previews, 1, &bytes);
        let root = dir.0.join("snapshots");
        let snapshot = database.create_snapshot(&root).unwrap();
        let outside = dir.0.join("outside.jpg");
        fs::write(&outside, &bytes).unwrap();
        fs::remove_file(&source).unwrap();
        std::os::unix::fs::symlink(&outside, &source).unwrap();
        assert!(create(&root, &snapshot.manifest.id, &previews).is_err());
        fs::remove_file(&source).unwrap();
        fs::hard_link(&outside, &source).unwrap();
        assert!(create(&root, &snapshot.manifest.id, &previews).is_err());
        fs::remove_file(&source).unwrap();
        fs::write(&source, &bytes).unwrap();
        let alias = dir.0.join("alias");
        std::os::unix::fs::symlink(&previews, &alias).unwrap();
        assert!(create(&root, &snapshot.manifest.id, &alias).is_err());
        let report = create(&root, &snapshot.manifest.id, &previews).unwrap();
        let archived = Path::new(&report.path).join("task-1.jpg");
        fs::remove_file(&archived).unwrap();
        std::os::unix::fs::symlink(&outside, &archived).unwrap();
        assert!(check(&root, &snapshot.manifest.id).is_err());
        assert_eq!(fs::read(outside).unwrap(), bytes);
    }
}
