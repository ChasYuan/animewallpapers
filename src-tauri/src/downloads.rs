//! 下载文件事务；尚未接入源站传输、IPC、任务数据库或目录选择。
//! 文件系统操作只在专属线程执行，调用者只能提供 Rust 已批准的目录和元数据。
use crate::core::{AppError, Site};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, mpsc, oneshot};

// 原型传输预算，不能当作已测得的内存／下载竞争预算。
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const CHUNK_BYTES: usize = 64 * 1024;
const QUEUE_CHUNKS: usize = 4;
static WORKERS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(2)));
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy)]
pub enum FileFormat {
    Jpeg,
    Png,
}
#[derive(Clone, Copy)]
pub enum FileVariant {
    Jpeg,
    Original,
}

pub struct FileSpec {
    pub site: Site,
    pub post_id: u64,
    pub variant: FileVariant,
    pub format: FileFormat,
    pub expected_bytes: u64,
    pub expected_sha256: Option<String>,
}
impl FileSpec {
    fn filename(&self) -> Result<String, AppError> {
        if self.post_id == 0
            || self.post_id > 9_007_199_254_740_991
            || self.expected_bytes == 0
            || self.expected_bytes > MAX_FILE_BYTES
            || matches!(
                (self.variant, self.format),
                (FileVariant::Jpeg, FileFormat::Png)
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
        Ok(format!(
            "{}-{}-{}.{}",
            self.site.name(),
            self.post_id,
            match self.variant {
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReceipt {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub temporary_cleanup_failed: bool,
}
enum Message {
    Chunk(Vec<u8>),
    Commit,
}

pub struct FileTransaction {
    sender: Option<mpsc::Sender<Message>>,
    cancelled: Arc<AtomicBool>,
    completed: Option<oneshot::Receiver<Result<FileReceipt, AppError>>>,
    queued_bytes: u64,
    expected_bytes: u64,
}

impl FileTransaction {
    pub async fn start(directory: PathBuf, spec: FileSpec) -> Result<Self, AppError> {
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
        let worker_cancelled = cancelled.clone();
        std::thread::Builder::new()
            .name("download-file".into())
            .spawn(move || {
                // 许可跟随真实写盘线程，不因异步调用方取消而提前归还。
                let _permit = permit;
                let result = worker(
                    directory,
                    filename,
                    spec,
                    receiver,
                    worker_cancelled,
                    ready_tx,
                );
                let _ = completed_tx.send(result);
            })
            .map_err(|_| io_error())?;
        // 等待初始化时也由 RAII 持有发送端；start future 被丢弃会通知线程取消。
        let transaction = Self {
            sender: Some(sender),
            cancelled,
            completed: Some(completed_rx),
            queued_bytes: 0,
            expected_bytes,
        };
        ready_rx.await.map_err(|_| io_error())??;
        Ok(transaction)
    }

    pub async fn write(&mut self, chunk: &[u8]) -> Result<(), AppError> {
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
        self.sender
            .as_ref()
            .ok_or_else(AppError::cancelled)?
            .send(Message::Chunk(chunk.to_vec()))
            .await
            .map_err(|_| io_error())?;
        self.queued_bytes += chunk.len() as u64;
        Ok(())
    }

    pub async fn commit(mut self) -> Result<FileReceipt, AppError> {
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
impl Drop for FileTransaction {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.sender.take();
    }
}
fn io_error() -> AppError {
    AppError::new("download_file", "下载写盘失败，已有目标文件未被覆盖")
}

struct Partial {
    path: PathBuf,
    file: Option<File>,
    owned: bool,
}
impl Partial {
    fn cleanup(&mut self) -> bool {
        self.file.take();
        let failed = fs::remove_file(&self.path).is_err();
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

fn worker(
    directory: PathBuf,
    filename: String,
    spec: FileSpec,
    mut receiver: mpsc::Receiver<Message>,
    cancelled: Arc<AtomicBool>,
    ready: oneshot::Sender<Result<(), AppError>>,
) -> Result<FileReceipt, AppError> {
    let initialize = || -> Result<(Partial, PathBuf, File), AppError> {
        // 不接受符号链接目录，不创建任意父目录；后续目录选择由平台层授权。
        let metadata = fs::symlink_metadata(&directory).map_err(|_| io_error())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(io_error());
        }
        let directory = fs::canonicalize(&directory).map_err(|_| io_error())?;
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
            Err(_) => return Err(io_error()),
        }
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| io_error())?
            .as_nanos();
        let path = directory.join(format!(
            ".download-{}-{nonce}-{}.part",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let directory_file = File::open(directory).map_err(|_| io_error())?;
        let file = options.open(&path).map_err(|_| io_error())?;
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
    let result = stage(&mut partial, &target, &spec, &mut receiver, &cancelled);
    finish(result, &mut partial, &directory_file)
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
            if directory_file.sync_all().is_err() {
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
) -> Result<FileReceipt, AppError> {
    let mut bytes = 0u64;
    let mut hash = Sha256::new();
    let mut header = Vec::with_capacity(8);
    let mut tail = Vec::with_capacity(12);
    while let Some(message) = receiver.blocking_recv() {
        if cancelled.load(Ordering::Acquire) {
            return Err(AppError::cancelled());
        }
        match message {
            Message::Chunk(chunk) => {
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
                    .map_err(|_| io_error())?;
                hash.update(&chunk);
                bytes += chunk.len() as u64;
            }
            Message::Commit => {
                let checksum = format!("{:x}", hash.finalize());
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
                partial
                    .file
                    .as_mut()
                    .ok_or_else(io_error)?
                    .sync_all()
                    .map_err(|_| io_error())?;
                if cancelled.load(Ordering::Acquire) {
                    return Err(AppError::cancelled());
                }
                fs::hard_link(&partial.path, target).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::AlreadyExists {
                        AppError::new("download_exists", "目标文件已存在，未覆盖")
                    } else {
                        io_error()
                    }
                })?;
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
mod tests;
