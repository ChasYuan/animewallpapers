//! 下载文件事务与受控预览保存；高清传输和自选目录仍待契约验收。
//! 文件系统操作只在专属线程执行，调用者只能提供 Rust 已批准的目录和元数据。
use crate::core::{AppError, Site};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, mpsc, oneshot};
pub(crate) mod directory;
pub mod manager;

// 原型传输预算，不能当作已测得的内存／下载竞争预算。
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const CHUNK_BYTES: usize = 64 * 1024;
const QUEUE_CHUNKS: usize = 4;
/// IPC先以安全数字／规范字符串无损解码，再检查本地任务身份为正。
pub(crate) fn validate_ipc_task_id(id: i64) -> Result<(), AppError> {
    if id > 0 {
        Ok(())
    } else {
        Err(AppError::new("invalid_input", "下载任务标识无效"))
    }
}
#[cfg(test)]
pub(crate) fn large_jpeg_fixture() -> (&'static [u8], (u32, u32)) {
    static BODY: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let mut seed = 20261017u32;
        let image = image::RgbImage::from_fn(2400, 2000, |_, _| {
            image::Rgb(std::array::from_fn(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            }))
        });
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
            .encode_image(&image::DynamicImage::ImageRgb8(image))
            .unwrap();
        assert!(
            bytes.len() > crate::providers::sample::MAX_SAMPLE_BYTES
                && bytes.len() <= crate::providers::sample::MAX_ORIGINAL_BYTES
        );
        bytes
    });
    (BODY.as_slice(), (2400, 2000))
}
static WORKERS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(2)));
static NEXT: AtomicU64 = AtomicU64::new(1);

pub use crate::core::image::FileFormat;
#[derive(Clone, Copy, Debug)]
pub enum FileVariant {
    Preview,
    Sample,
    Jpeg,
    Original,
}

#[derive(Debug)]
pub struct FileSpec {
    pub source_filename: Option<String>,
    pub site: Site,
    pub post_id: u64,
    pub variant: FileVariant,
    pub format: FileFormat,
    pub expected_bytes: u64,
    pub expected_sha256: Option<String>,
    pub expected_dimensions: Option<(u32, u32)>,
    pub task_id: Option<i64>,
}
impl FileSpec {
    pub(crate) fn filename(&self) -> Result<String, AppError> {
        if self.post_id == 0
            || self.post_id > 9_007_199_254_740_991
            || self.expected_bytes == 0
            || self.expected_bytes > MAX_FILE_BYTES
            || self.task_id.is_some_and(|id| id <= 0)
            || self.expected_dimensions.is_some_and(|(w, h)| {
                w == 0
                    || h == 0
                    || w > 16384
                    || h > 16384
                    || u64::from(w) * u64::from(h) > 64 * 1024 * 1024
            })
            || matches!(
                (self.variant, self.format),
                (FileVariant::Jpeg | FileVariant::Sample, FileFormat::Png)
            )
            || self.expected_sha256.as_ref().is_some_and(|value| {
                value.len() != 64
                    || !value
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            })
        {
            return Err(AppError::new(
                "download_spec",
                "下载文件元数据无效或超过256MiB原型上限",
            ));
        }
        if let Some(name) = &self.source_filename {
            validate_filename(name, self.format)?;
            return Ok(name.clone());
        }
        Ok(format!(
            "{}-{}-{}.{}",
            self.site.name(),
            self.post_id,
            match self.variant {
                FileVariant::Preview => "preview",
                FileVariant::Sample => "sample",
                FileVariant::Jpeg => "jpeg",
                FileVariant::Original => "original",
            },
            match self.format {
                FileFormat::Jpeg => "jpg",
                FileFormat::Png => "png",
            }
        ))
    }
}

#[cfg(any(target_os = "windows", test))]
fn is_windows_forbidden_char(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
}

#[cfg(any(target_os = "windows", test))]
fn is_windows_reserved_stem(stem: &str) -> bool {
    let first = stem.split('.').next().unwrap_or("").trim_end();
    matches!(
        first.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Windows 源站文件名确定性安全清洗：替换 NTFS/exFAT 禁字符 `< > : " | ? *`、
/// 规避设备保留名与尾随点/空格，保持扩展名与最大长度约束（不改变 Linux 行为）。
#[cfg(any(target_os = "windows", test))]
pub(crate) fn sanitize_windows_filename(
    name: &str,
    format: FileFormat,
) -> Result<String, AppError> {
    let suffix = format!(".{}", format.extension());
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
        || !name.ends_with(&suffix)
    {
        return Err(AppError::new(
            "download_filename",
            "源站文件名无法完整保存，请检查文件名或文件系统限制",
        ));
    }
    let raw_stem = &name[..name.len() - suffix.len()];
    let mut stem: String = raw_stem
        .chars()
        .map(|c| if is_windows_forbidden_char(c) { '_' } else { c })
        .collect();
    if is_windows_reserved_stem(&stem) {
        stem.insert(0, '_');
    }
    if stem.is_empty() || stem.trim().is_empty() || stem.chars().all(|c| c == '.') {
        return Err(AppError::new(
            "download_filename",
            "源站文件名无法完整保存，请检查文件名或文件系统限制",
        ));
    }
    let cleaned = format!("{stem}{suffix}");
    if cleaned.len() > 255 || cleaned.encode_utf16().count() > 255 {
        return Err(AppError::new(
            "download_filename",
            "源站文件名无法完整保存，请检查文件名或文件系统限制",
        ));
    }
    Ok(cleaned)
}

pub(crate) fn validate_filename(name: &str, format: FileFormat) -> Result<(), AppError> {
    let suffix = format!(".{}", format.extension());
    let invalid_platform = {
        #[cfg(target_os = "windows")]
        {
            let stem = name.strip_suffix(&suffix).unwrap_or("");
            name.chars().any(is_windows_forbidden_char)
                || name.encode_utf16().count() > 255
                || is_windows_reserved_stem(stem)
                || stem.is_empty()
                || stem.trim().is_empty()
                || stem.chars().all(|c| c == '.')
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    };
    if name.is_empty()
        || name.len() > 255
        || name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
        || !name.ends_with(&suffix)
        || invalid_platform
    {
        return Err(AppError::new(
            "download_filename",
            "源站文件名无法完整保存，请检查文件名或文件系统限制",
        ));
    }
    Ok(())
}

pub(crate) fn source_filename(url: &str, format: FileFormat) -> Result<String, AppError> {
    let url = reqwest::Url::parse(url)
        .map_err(|_| AppError::new("download_filename", "源站文件名无效"))?;
    let raw = url
        .path_segments()
        .and_then(|mut parts| parts.next_back())
        .unwrap_or("");
    let mut bytes = Vec::with_capacity(raw.len());
    let mut input = raw.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let high = input.next().and_then(|c| (c as char).to_digit(16));
            let low = input.next().and_then(|c| (c as char).to_digit(16));
            let (Some(high), Some(low)) = (high, low) else {
                return Err(AppError::new("download_filename", "源站文件名编码无效"));
            };
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(byte);
        }
    }
    let name = String::from_utf8(bytes)
        .map_err(|_| AppError::new("download_filename", "源站文件名编码无效"))?;
    #[cfg(target_os = "windows")]
    let name = sanitize_windows_filename(&name, format)?;
    validate_filename(&name, format)?;
    Ok(name)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReceipt {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub temporary_cleanup_failed: bool,
}
#[derive(Debug, Clone)]
pub(crate) struct StagedFile {
    pub bytes: u64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

enum Message {
    Chunk(Vec<u8>),
    FinishStaging {
        expected_md5: Option<String>,
        require_md5: bool,
        max_dimension: u32,
        max_pixels: u64,
        reply: oneshot::Sender<Result<StagedFile, AppError>>,
    },
    Commit,
}

pub struct FileTransaction {
    sender: Option<mpsc::Sender<Message>>,
    cancelled: Arc<AtomicBool>,
    completed: Option<oneshot::Receiver<Result<FileReceipt, AppError>>>,
    queued_bytes: u64,
    expected_bytes: u64,
    written_bytes: Arc<AtomicU64>,
    terminal_error: Option<AppError>,
}

impl FileTransaction {
    pub async fn start(directory: PathBuf, spec: FileSpec) -> Result<Self, AppError> {
        Self::start_inner(directory, None, spec).await
    }

    pub(crate) async fn start_approved(
        grant: Arc<directory::DirectoryGrant>,
        spec: FileSpec,
    ) -> Result<Self, AppError> {
        Self::start_inner(grant.path().to_owned(), Some(grant), spec).await
    }

    async fn start_inner(
        directory: PathBuf,
        grant: Option<Arc<directory::DirectoryGrant>>,
        spec: FileSpec,
    ) -> Result<Self, AppError> {
        let filename = spec.filename()?;
        let expected_bytes = spec.expected_bytes;
        let permit = WORKERS
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::new("download_busy", "下载写盘任务已满"))?;
        let (sender, receiver) = mpsc::channel(QUEUE_CHUNKS);
        let (ready_tx, ready_rx) = oneshot::channel();
        let (completed_tx, completed_rx) = oneshot::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let written_bytes = Arc::new(AtomicU64::new(0));
        let worker_written = written_bytes.clone();
        let worker_cancelled = cancelled.clone();
        std::thread::Builder::new()
            .name("download-file".into())
            .spawn(move || {
                // 许可跟随真实写盘线程，不因异步调用方取消而提前归还。
                let result = worker(
                    directory,
                    grant,
                    filename,
                    spec,
                    receiver,
                    WorkerSignals {
                        cancelled: worker_cancelled,
                        written: worker_written,
                        ready: ready_tx,
                    },
                );
                complete_file_worker(permit, completed_tx, result);
            })
            .map_err(|_| io_error())?;
        // 等待初始化时也由 RAII 持有发送端；start future 被丢弃会通知线程取消。
        let transaction = Self {
            sender: Some(sender),
            cancelled,
            completed: Some(completed_rx),
            queued_bytes: 0,
            expected_bytes,
            written_bytes,
            terminal_error: None,
        };
        let error = match ready_rx.await {
            Ok(Ok(())) => return Ok(transaction),
            Ok(Err(error)) => error,
            Err(_) => io_error(),
        };
        // 初始化失败也等待实际文件线程收尾，再返回原始错误。
        let _ = transaction.cancel().await;
        Err(error)
    }
    pub(crate) fn written_counter(&self) -> Arc<AtomicU64> {
        self.written_bytes.clone()
    }

    pub async fn write(&mut self, chunk: &[u8]) -> Result<(), AppError> {
        if let Some(error) = &self.terminal_error {
            return Err(error.clone());
        }
        if chunk.is_empty() {
            return Ok(());
        }
        if chunk.len() > CHUNK_BYTES || chunk.len() as u64 > self.expected_bytes - self.queued_bytes
        {
            self.cancelled.store(true, Ordering::Release);
            return Err(AppError::new(
                "download_size",
                "下载分块或累计字节数超过允许范围",
            ));
        }
        let sent = self
            .sender
            .as_ref()
            .ok_or_else(AppError::cancelled)?
            .send(Message::Chunk(chunk.to_vec()))
            .await;
        if sent.is_err() {
            // 通道关闭可能是空间／权限／完整性失败；读取线程结果，不吞掉恢复原因。
            let error = match self.completed.take() {
                Some(completed) => match completed.await {
                    Ok(Err(error)) => error,
                    Ok(Ok(_)) => {
                        AppError::new("download_commit_unknown", "文件可能已提交，请核验后再重试")
                    }
                    Err(_) => io_error(),
                },
                None => io_error(),
            };
            self.terminal_error = Some(error.clone());
            return Err(error);
        }
        self.queued_bytes += chunk.len() as u64;
        Ok(())
    }

    pub(crate) async fn finish_staging(
        &mut self,
        require_md5: bool,
        expected_md5: Option<String>,
        max_dimension: u32,
        max_pixels: u64,
    ) -> Result<StagedFile, AppError> {
        if let Some(error) = &self.terminal_error {
            return Err(error.clone());
        }
        let (reply_tx, reply_rx) = oneshot::channel();
        let sent = self
            .sender
            .as_ref()
            .ok_or_else(AppError::cancelled)?
            .send(Message::FinishStaging {
                expected_md5,
                require_md5,
                max_dimension,
                max_pixels,
                reply: reply_tx,
            })
            .await;
        if sent.is_err() {
            let error = self.collect_terminal_error().await;
            self.terminal_error = Some(error.clone());
            return Err(error);
        }
        match reply_rx.await {
            Ok(Ok(staged)) => Ok(staged),
            Ok(Err(error)) => {
                // 等待文件线程完成 .part 清理并释放 WORKERS 槽后再返回。
                let _ = self.collect_terminal_error().await;
                self.terminal_error = Some(error.clone());
                Err(error)
            }
            Err(_) => {
                let error = self.collect_terminal_error().await;
                self.terminal_error = Some(error.clone());
                Err(error)
            }
        }
    }

    async fn collect_terminal_error(&mut self) -> AppError {
        match self.completed.take() {
            Some(completed) => match completed.await {
                Ok(Err(error)) => error,
                Ok(Ok(_)) => {
                    AppError::new("download_commit_unknown", "文件可能已提交，请核验后再重试")
                }
                Err(_) => io_error(),
            },
            None => io_error(),
        }
    }

    pub async fn commit(mut self) -> Result<FileReceipt, AppError> {
        if let Some(error) = self.terminal_error.take() {
            return Err(error);
        }
        // 若线程已因I/O错误退出，仍读取其原始结果，而非吞掉具体错误。
        let _ = self
            .sender
            .take()
            .ok_or_else(AppError::cancelled)?
            .send(Message::Commit)
            .await;
        self.completed
            .take()
            .ok_or_else(io_error)?
            .await
            .map_err(|_| io_error())?
    }

    pub async fn cancel(mut self) -> Result<(), AppError> {
        self.cancelled.store(true, Ordering::Release);
        self.sender.take();
        if let Some(error) = self.terminal_error.take() {
            return if error.code == "cancelled" {
                Ok(())
            } else {
                Err(error)
            };
        }
        match self
            .completed
            .take()
            .ok_or_else(io_error)?
            .await
            .map_err(|_| io_error())?
        {
            Err(error) if error.code == "cancelled" => Ok(()),
            Err(error) => Err(error),
            Ok(_) => Err(AppError::new(
                "download_commit_unknown",
                "文件可能已提交，需核验任务记录后再重试",
            )),
        }
    }
}

fn complete_file_worker(
    permit: tokio::sync::OwnedSemaphorePermit,
    completed: oneshot::Sender<Result<FileReceipt, AppError>>,
    result: Result<FileReceipt, AppError>,
) {
    // worker返回后文件析构／清理均已结束；完成通知不能先于容量恢复。
    drop(permit);
    let _ = completed.send(result);
}
impl Drop for FileTransaction {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.sender.take();
    }
}
fn io_error() -> AppError {
    AppError::new("download_file", "下载写盘失败，已有目标文件未被覆盖")
}
pub(crate) fn file_io_error(error: std::io::Error) -> AppError {
    use std::io::ErrorKind;
    // 原始OS错误可包含路径；只传播稳定、无路径的恢复分类。
    match error.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => AppError::new(
            "download_permission",
            "保存目录无写入权限或为只读，请修复后核验原任务",
        ),
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => AppError::new(
            "download_space",
            "保存目录空间或配额不足，请释放空间后核验原任务",
        ),
        _ => io_error(),
    }
}

struct Partial {
    path: PathBuf,
    file: Option<File>,
    owned: bool,
}
impl Partial {
    fn cleanup(&mut self) -> bool {
        self.file.take();
        let failed = match fs::remove_file(&self.path) {
            Ok(()) => false,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(_) => true,
        };
        if !failed {
            self.owned = false;
        }
        failed
    }
}
impl Drop for Partial {
    fn drop(&mut self) {
        self.file.take();
        if self.owned {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct WorkerSignals {
    cancelled: Arc<AtomicBool>,
    written: Arc<AtomicU64>,
    ready: oneshot::Sender<Result<(), AppError>>,
}
fn worker(
    directory: PathBuf,
    grant: Option<Arc<directory::DirectoryGrant>>,
    filename: String,
    spec: FileSpec,
    mut receiver: mpsc::Receiver<Message>,
    signals: WorkerSignals,
) -> Result<FileReceipt, AppError> {
    let WorkerSignals {
        cancelled,
        written,
        ready,
    } = signals;
    let logical_directory = directory.clone();
    let initialize = || -> Result<(Partial, PathBuf, File), AppError> {
        // 不接受符号链接目录，不创建任意父目录；后续目录选择由平台层授权。
        let metadata = fs::symlink_metadata(&directory).map_err(file_io_error)?;
        if !metadata.is_dir() || directory::is_symlink_or_reparse(&metadata) {
            return Err(io_error());
        }
        let directory = match &grant {
            Some(grant) => grant.access()?,
            None => directory::canonical_path(&directory).map_err(file_io_error)?,
        };
        let target = directory.join(filename);
        target.to_str().ok_or_else(io_error)?;
        match fs::symlink_metadata(&target) {
            Ok(_) => {
                return Err(AppError::new(
                    "download_exists",
                    "目标文件已存在，请选择重名策略；已有文件未被覆盖",
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(file_io_error(error)),
        }
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| io_error())?
            .as_nanos();
        let path = directory.join(match spec.task_id {
            Some(id) => format!(".download-task-{id}.part"),
            None => format!(
                ".download-{}-{nonce}-{}.part",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ),
        });
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let directory_file = directory::open_directory_handle(&directory).map_err(file_io_error)?;
        let file = options.open(&path).map_err(file_io_error)?;
        Ok((
            Partial {
                path,
                file: Some(file),
                owned: true,
            },
            target,
            directory_file,
        ))
    };
    let (mut partial, target, directory_file) = match initialize() {
        Ok(value) => {
            let _ = ready.send(Ok(()));
            value
        }
        Err(error) => {
            let _ = ready.send(Err(error.clone()));
            return Err(error);
        }
    };
    let result = stage(
        &mut partial,
        &target,
        &spec,
        &mut receiver,
        &cancelled,
        &written,
    )
    .map(|mut receipt| {
        // 内部描述符路径不进入持久记录或UI。
        receipt.path = logical_directory
            .join(target.file_name().expect("受控文件名"))
            .to_string_lossy()
            .into_owned();
        receipt
    });
    let result = finish(result, &mut partial, &directory_file);
    if result.is_ok() && grant.as_ref().is_some_and(|grant| grant.access().is_err()) {
        return Err(AppError::new(
            "download_commit_unknown",
            "文件已提交但保存目录已变化，请重新选择并核验；未重试",
        ));
    }
    result
}

fn finish(
    result: Result<FileReceipt, AppError>,
    partial: &mut Partial,
    directory_file: &File,
) -> Result<FileReceipt, AppError> {
    let cleanup_failed = partial.cleanup();
    match result {
        Ok(mut receipt) => {
            receipt.temporary_cleanup_failed = cleanup_failed;
            // 最终文件已提交；清理／目录同步失败不能误报为“未提交”。
            if directory::sync_directory_handle(directory_file).is_err() {
                return Err(AppError::new(
                    "download_commit_unknown",
                    "完整文件已提交，但目录持久性未确认，请核验后再重试",
                ));
            }
            Ok(receipt)
        }
        Err(_) if cleanup_failed => Err(AppError::new(
            "download_cleanup",
            "下载未完成且临时文件清理失败，请检查下载目录",
        )),
        Err(error) => Err(error),
    }
}

fn stage(
    partial: &mut Partial,
    target: &Path,
    spec: &FileSpec,
    receiver: &mut mpsc::Receiver<Message>,
    cancelled: &AtomicBool,
    written: &AtomicU64,
) -> Result<FileReceipt, AppError> {
    let mut bytes = 0u64;
    let mut hash = Some(Sha256::new());
    let mut md5 = Some(md5::Md5::new());
    let mut header = Vec::with_capacity(8);
    let mut tail = Vec::with_capacity(12);
    let mut staged_checksum: Option<String> = None;
    let mut staged_dimensions: Option<(u32, u32)> = None;
    let mut staged_validated = false;
    while let Some(message) = receiver.blocking_recv() {
        if cancelled.load(Ordering::Acquire) {
            return Err(AppError::cancelled());
        }
        match message {
            Message::Chunk(chunk) => {
                if staged_checksum.is_some() {
                    return Err(AppError::new("download_size", "下载分块顺序无效"));
                }
                if chunk.len() > CHUNK_BYTES || bytes + chunk.len() as u64 > spec.expected_bytes {
                    return Err(AppError::new("download_size", "下载正文超过声明大小"));
                }
                header.extend(chunk.iter().take(8 - header.len()));
                let header_valid = match spec.format {
                    FileFormat::Jpeg => header.len() < 3 || header.starts_with(&[0xff, 0xd8, 0xff]),
                    FileFormat::Png => b"\x89PNG\r\n\x1a\n".starts_with(&header),
                };
                if !header_valid {
                    return Err(AppError::new(
                        "download_integrity",
                        "下载正文不是声明的图片格式，未提交文件",
                    ));
                }
                if chunk.len() >= 12 {
                    tail.clear();
                    tail.extend_from_slice(&chunk[chunk.len() - 12..]);
                } else {
                    tail.extend_from_slice(&chunk);
                    if tail.len() > 12 {
                        tail.drain(..tail.len() - 12);
                    }
                }
                partial
                    .file
                    .as_mut()
                    .ok_or_else(io_error)?
                    .write_all(&chunk)
                    .map_err(file_io_error)?;
                if let Some(hasher) = hash.as_mut() {
                    hasher.update(&chunk);
                }
                if let Some(hasher) = md5.as_mut() {
                    hasher.update(&chunk);
                }
                bytes += chunk.len() as u64;
                written.store(bytes, Ordering::Release);
                #[cfg(all(test, target_os = "linux"))]
                manager::space_tests::consume_space_after_chunk(&partial.path, bytes);
            }
            Message::FinishStaging {
                expected_md5,
                require_md5,
                max_dimension,
                max_pixels,
                reply,
            } => {
                let staged = (|| -> Result<StagedFile, AppError> {
                    if staged_checksum.is_some() {
                        return Err(AppError::new("download_integrity", "重复提交暂存校验"));
                    }
                    let format_valid = match spec.format {
                        FileFormat::Jpeg => {
                            header.starts_with(&[0xff, 0xd8, 0xff]) && tail.ends_with(&[0xff, 0xd9])
                        }
                        FileFormat::Png => {
                            header == b"\x89PNG\r\n\x1a\n"
                                && tail == b"\x00\x00\x00\x00IEND\xae\x42\x60\x82"
                        }
                    };
                    if bytes != spec.expected_bytes || !format_valid {
                        return Err(AppError::new(
                            "download_integrity",
                            "下载大小、格式边界或摘要不符，未提交文件",
                        ));
                    }
                    let md5_hex = format!("{:x}", md5.take().ok_or_else(io_error)?.finalize());
                    if (require_md5 && expected_md5.is_none())
                        || expected_md5
                            .as_deref()
                            .is_some_and(|expected| expected != md5_hex)
                    {
                        return Err(AppError::new(
                            "download_integrity",
                            "原文件正文与源站摘要声明不符",
                        ));
                    }
                    let checksum = format!("{:x}", hash.take().ok_or_else(io_error)?.finalize());
                    if spec
                        .expected_sha256
                        .as_ref()
                        .is_some_and(|expected| expected != &checksum)
                    {
                        return Err(AppError::new(
                            "download_integrity",
                            "下载大小、格式边界或摘要不符，未提交文件",
                        ));
                    }
                    let mut cloned = partial
                        .file
                        .as_ref()
                        .ok_or_else(io_error)?
                        .try_clone()
                        .map_err(file_io_error)?;
                    cloned.seek(SeekFrom::Start(0)).map_err(|_| io_error())?;
                    let mut reader = image::ImageReader::with_format(
                        std::io::BufReader::new(cloned),
                        spec.format.decoder_format(),
                    );
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(max_dimension);
                    limits.max_image_height = Some(max_dimension);
                    limits.max_alloc = Some(256 * 1024 * 1024);
                    reader.limits(limits);
                    let (w, h) = reader
                        .into_dimensions()
                        .map_err(|_| AppError::new("download_integrity", "图片正文尺寸无法识别"))?;
                    if w == 0
                        || h == 0
                        || w > max_dimension
                        || h > max_dimension
                        || u64::from(w) * u64::from(h) > max_pixels
                    {
                        return Err(AppError::new("download_integrity", "图片尺寸超过限制"));
                    }
                    if spec
                        .expected_dimensions
                        .is_some_and(|(ew, eh)| ew != w || eh != h)
                    {
                        return Err(AppError::new(
                            "download_integrity",
                            "实际预览尺寸与源站声明不符",
                        ));
                    }
                    // 在 prepare_download 写入 needs_verification=1 之前完成全图解码校验与刷盘，
                    // 避免损坏图片或磁盘空间不足在尚未发布目标文件前污染下载任务状态。
                    validate_image(
                        partial
                            .file
                            .as_ref()
                            .ok_or_else(io_error)?
                            .try_clone()
                            .map_err(file_io_error)?,
                        spec.format,
                        (w, h),
                    )?;
                    partial
                        .file
                        .as_mut()
                        .ok_or_else(io_error)?
                        .sync_all()
                        .map_err(file_io_error)?;
                    staged_checksum = Some(checksum.clone());
                    staged_dimensions = Some((w, h));
                    staged_validated = true;
                    Ok(StagedFile {
                        bytes,
                        sha256: checksum,
                        width: w,
                        height: h,
                    })
                })();
                match staged {
                    Ok(value) => {
                        let _ = reply.send(Ok(value));
                    }
                    Err(error) => {
                        let _ = reply.send(Err(error.clone()));
                        return Err(error);
                    }
                }
            }
            Message::Commit => {
                let (checksum, dimensions) = if let Some(checksum) = staged_checksum.take() {
                    (checksum, staged_dimensions.or(spec.expected_dimensions))
                } else {
                    let checksum = format!("{:x}", hash.take().ok_or_else(io_error)?.finalize());
                    let format_valid = match spec.format {
                        FileFormat::Jpeg => {
                            header.starts_with(&[0xff, 0xd8, 0xff]) && tail.ends_with(&[0xff, 0xd9])
                        }
                        FileFormat::Png => {
                            header == b"\x89PNG\r\n\x1a\n"
                                && tail == b"\x00\x00\x00\x00IEND\xae\x42\x60\x82"
                        }
                    };
                    if bytes != spec.expected_bytes
                        || !format_valid
                        || spec
                            .expected_sha256
                            .as_ref()
                            .is_some_and(|expected| expected != &checksum)
                    {
                        return Err(AppError::new(
                            "download_integrity",
                            "下载大小、格式边界或摘要不符，未提交文件",
                        ));
                    }
                    (checksum, spec.expected_dimensions)
                };
                if !staged_validated {
                    if let Some(dimensions) = dimensions {
                        validate_image(
                            partial
                                .file
                                .as_ref()
                                .ok_or_else(io_error)?
                                .try_clone()
                                .map_err(file_io_error)?,
                            spec.format,
                            dimensions,
                        )?;
                    }
                    partial
                        .file
                        .as_mut()
                        .ok_or_else(io_error)?
                        .sync_all()
                        .map_err(file_io_error)?;
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err(AppError::cancelled());
                }
                crate::platform::files::publish_no_replace(&partial.path, target).map_err(
                    |error| {
                        if error.kind() == std::io::ErrorKind::AlreadyExists {
                            AppError::new("download_exists", "目标文件已存在，未覆盖")
                        } else {
                            file_io_error(error)
                        }
                    },
                )?;
                #[cfg(test)]
                crash_tests::exit_after_publication(target, spec, bytes, &checksum);
                return Ok(FileReceipt {
                    path: target.to_str().ok_or_else(io_error)?.into(),
                    bytes,
                    sha256: checksum,
                    temporary_cleanup_failed: false,
                });
            }
        }
    }
    Err(AppError::cancelled())
}

#[cfg(test)]
mod crash_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::TEST_GATE;

pub(crate) fn validate_image(
    file: File,
    format: FileFormat,
    expected: (u32, u32),
) -> Result<(), AppError> {
    validate_image_reader(std::io::BufReader::new(file), format, expected)
}
pub(crate) fn validate_image_bytes(
    bytes: &[u8],
    format: FileFormat,
    expected: (u32, u32),
) -> Result<(), AppError> {
    validate_image_reader(std::io::Cursor::new(bytes), format, expected)
}
fn validate_image_reader(
    mut source: impl std::io::BufRead + std::io::Seek,
    format: FileFormat,
    expected: (u32, u32),
) -> Result<(), AppError> {
    source
        .seek(std::io::SeekFrom::Start(0))
        .map_err(|_| io_error())?;
    let mut reader = image::ImageReader::with_format(
        source,
        match format {
            FileFormat::Jpeg => image::ImageFormat::Jpeg,
            FileFormat::Png => image::ImageFormat::Png,
        },
    );
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|_| AppError::new("download_integrity", "图片正文无法完整解码，未确认文件"))?;
    if (decoded.width(), decoded.height()) != expected {
        return Err(AppError::new(
            "download_integrity",
            "图片正文尺寸与声明不符",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod windows_filename_tests {
    use super::*;

    #[test]
    fn windows_filename_sanitization_replaces_forbidden_chars_and_prefixes_reserved_names() {
        assert_eq!(
            sanitize_windows_filename(
                "Konachan.com - 42 re:zero a?b*c|d\"e<f>g.jpg",
                FileFormat::Jpeg
            )
            .unwrap(),
            "Konachan.com - 42 re_zero a_b_c_d_e_f_g.jpg"
        );
        assert_eq!(
            sanitize_windows_filename("CON.jpg", FileFormat::Jpeg).unwrap(),
            "_CON.jpg"
        );
        assert_eq!(
            sanitize_windows_filename("nul.extra.png", FileFormat::Png).unwrap(),
            "_nul.extra.png"
        );
        assert_eq!(
            sanitize_windows_filename("com1 .jpg", FileFormat::Jpeg).unwrap(),
            "_com1 .jpg"
        );
        assert!(sanitize_windows_filename("bad/path.jpg", FileFormat::Jpeg).is_err());
        assert!(sanitize_windows_filename("bad\\path.jpg", FileFormat::Jpeg).is_err());
        assert!(sanitize_windows_filename("....jpg", FileFormat::Jpeg).is_err());
        assert!(sanitize_windows_filename("ok.png", FileFormat::Jpeg).is_err());
        let too_long = format!("{}.jpg", "a".repeat(252));
        assert!(sanitize_windows_filename(&too_long, FileFormat::Jpeg).is_err());
    }
}
