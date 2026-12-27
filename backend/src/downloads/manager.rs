//! 保存已注册的JPEG预览与已验证Sample；无IPC任意路径／URL，不携带账号凭据。
use super::{
    CHUNK_BYTES, FileFormat, FileSpec, FileTransaction, FileVariant, validate_image_bytes,
};
use crate::platform::files::{DirectoryGrant, denied as directory_denied};
use crate::{
    core::AppError,
    resources::Resources,
    storage::{
        Storage,
        download_tasks::{DownloadPage, DownloadTask},
    },
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::watch;
mod directories;
mod history;

mod progress;
mod recovery;
mod retry;
#[cfg(all(test, target_os = "linux"))]
pub(super) mod space_tests;

#[cfg(test)]
mod transport_tests;
pub use directories::DirectoryPreferences;
pub use history::DownloadHistoryPage;
pub use progress::DownloadActivity;
use progress::Progress;
pub use recovery::RecoveryStatus;

pub struct Downloads {
    storage: Storage,
    directory: PathBuf,
    directories: Mutex<DirectorySelection>,
    directory_updates: tokio::sync::Mutex<()>,
    active: Mutex<HashMap<i64, ActiveDownload>>,
    checks: Arc<tokio::sync::Semaphore>,
    openers: Arc<tokio::sync::Semaphore>,
    recovery: Mutex<RecoveryStatus>,
    recovery_started: std::sync::atomic::AtomicBool,
    recovery_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    recovery_holding_check: std::sync::atomic::AtomicBool,
    stopping: std::sync::atomic::AtomicBool,
    shutdown_notify: Arc<tokio::sync::Notify>,
    active_notify: Arc<tokio::sync::Notify>,
    history_reviews: Mutex<history::Reviews>,
}
struct ActiveDownload {
    cancel: watch::Sender<bool>,
    progress: Arc<Progress>,
    starting_scope: Option<StartingScope>,
}
struct StartingScope {
    site: crate::core::Site,
    post_id: u64,
    variant: String,
    destination: String,
}
impl StartingScope {
    fn matches(&self, task: &DownloadTask) -> bool {
        self.site == task.site
            && self.post_id == task.post_id
            && self.variant == task.variant
            && self.destination == task.destination
    }
}
struct SaveSource {
    image: Option<crate::providers::sample::Sample>,
    variant: FileVariant,
}
impl SaveSource {
    fn preview() -> Self {
        Self {
            image: None,
            variant: FileVariant::Preview,
        }
    }
}
#[derive(Default)]
struct DirectorySelection {
    confirmed: bool,
    selected: Option<Arc<DirectoryGrant>>,
    grants: HashMap<PathBuf, Arc<DirectoryGrant>>,
    revision: u64,
    restore_error: Option<String>,
}
impl Downloads {
    pub fn new(storage: Storage, directory: PathBuf) -> Self {
        Self {
            storage,
            directory,
            directories: Mutex::new(DirectorySelection::default()),
            directory_updates: tokio::sync::Mutex::new(()),
            active: Mutex::new(HashMap::new()),
            checks: Arc::new(tokio::sync::Semaphore::new(1)),
            openers: Arc::new(tokio::sync::Semaphore::new(1)),
            recovery: Mutex::new(RecoveryStatus::default()),
            recovery_started: std::sync::atomic::AtomicBool::new(false),
            recovery_task: Mutex::new(None),
            recovery_holding_check: std::sync::atomic::AtomicBool::new(false),
            stopping: std::sync::atomic::AtomicBool::new(false),
            shutdown_notify: Arc::new(tokio::sync::Notify::new()),
            active_notify: Arc::new(tokio::sync::Notify::new()),
            history_reviews: Mutex::new(history::Reviews::default()),
        }
    }
    pub fn directory(&self) -> Result<String, AppError> {
        let selection = self.directories.lock().expect("下载目录锁");
        selection
            .selected
            .as_ref()
            .map_or(self.directory.as_path(), |grant| grant.path())
            .to_str()
            .map(str::to_owned)
            .ok_or_else(file_error)
    }
    pub fn directory_confirmed(&self) -> bool {
        let selection = self.directories.lock().expect("下载目录锁");
        selection.confirmed || selection.selected.is_some()
    }
    pub fn begin_directory_selection(&self) -> u64 {
        let mut selection = self.directories.lock().expect("下载目录锁");
        selection.revision = selection.revision.wrapping_add(1);
        selection.revision
    }
    #[cfg(test)]
    async fn select_directory(&self, path: PathBuf) -> Result<String, AppError> {
        self.complete_directory_selection(path, self.begin_directory_selection())
            .await
    }
    pub async fn complete_directory_selection(
        &self,
        path: PathBuf,
        revision: u64,
    ) -> Result<String, AppError> {
        let grant = crate::runtime::spawn_blocking(move || DirectoryGrant::open(&path))
            .await
            .map_err(|_| directory_denied())??;
        let _update = self.directory_updates.lock().await;
        {
            let selection = self.directories.lock().expect("下载目录锁");
            if selection.revision != revision {
                return Err(AppError::cancelled());
            }
            if selection.grants.len() >= 16 && !selection.grants.contains_key(grant.path()) {
                return Err(AppError::new(
                    "download_directory_capacity",
                    "本次运行已选择16个目录，请重启后再选择",
                ));
            }
        }
        // 先撤销旧持久许可；调用中断也不能留下并非当前选择的永久授权。
        self.storage
            .save_download_directory_permission(None)
            .await?;
        let mut selection = self.directories.lock().expect("下载目录锁");
        if selection.revision != revision {
            return Err(AppError::cancelled());
        }
        if selection.grants.len() >= 16 && !selection.grants.contains_key(grant.path()) {
            return Err(AppError::new(
                "download_directory_capacity",
                "本次运行已选择16个目录，请重启后再选择",
            ));
        }
        let path = grant
            .path()
            .to_str()
            .ok_or_else(directory_denied)?
            .to_owned();
        selection
            .grants
            .insert(grant.path().to_owned(), grant.clone());
        selection.selected = Some(grant);
        selection.confirmed = true;
        selection.restore_error = None;
        Ok(path)
    }
    pub async fn use_default_directory(&self) -> Result<String, AppError> {
        let _update = self.directory_updates.lock().await;
        self.storage
            .save_download_directory_permission(None)
            .await?;
        {
            let mut selection = self.directories.lock().expect("下载目录锁");
            selection.revision = selection.revision.wrapping_add(1);
            selection.selected = None;
            selection.confirmed = true;
            selection.restore_error = None;
        }
        self.directory()
    }
    fn selected_directory(&self) -> PathBuf {
        self.directories
            .lock()
            .expect("下载目录锁")
            .selected
            .as_ref()
            .map_or_else(|| self.directory.clone(), |grant| grant.path().to_owned())
    }
    pub async fn page(&self, before: Option<i64>) -> Result<DownloadPage, AppError> {
        let page = self.storage.download_page(before, 24).await?;
        if page
            .items
            .iter()
            .all(|task| task.state != "transferring" || self.task_is_active(task))
        {
            return Ok(page);
        }
        // 与实际文件核验共用许可；不抢改一个正在核验或被丢弃调用仍在处理的修订。
        let Ok(_recovery) = self.checks.clone().try_acquire_owned() else {
            return Ok(page);
        };
        let mut refreshed = false;
        for task in &page.items {
            if task.state != "transferring" {
                continue;
            }
            let alive = self.task_is_active(task);
            if alive {
                continue;
            }
            // 单实例下已无本地工作可完成此修订；仅暂停，不猜文件结果或联网重放。
            match self
                .storage
                .finish_download(task.clone(), false, Some("interrupted".into()))
                .await
            {
                Ok(_) => refreshed = true,
                Err(error) if error.code == "cancelled" => refreshed = true,
                Err(error) => return Err(error),
            }
        }
        // 旧修订可能已由核验完成；最多补读一次，绝不递归或覆盖较新结果。
        if refreshed {
            self.storage.download_page(before, 24).await
        } else {
            Ok(page)
        }
    }
    pub fn activity(&self) -> Vec<DownloadActivity> {
        let active = self.active.lock().expect("下载状态锁");
        let mut items: Vec<_> = active
            .iter()
            .filter(|(id, _)| **id > 0)
            .map(|(id, task)| task.progress.snapshot(*id, *task.cancel.borrow()))
            .collect();
        items.sort_by_key(|item| item.task_id);
        items
    }
    // 调用方负责有界等待；提交中的文件保留真实回执，超时交由重启只读核验。
    pub async fn shutdown(&self) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::Release);
        self.shutdown_notify.notify_waiters();
        {
            let active = self.active.lock().expect("下载状态锁");
            for task in active.values() {
                task.cancel.send_replace(true);
            }
        }
        let recovery_task = self.recovery_task.lock().expect("下载恢复任务锁").take();
        if let Some(handle) = recovery_task {
            let _ = handle.await;
        }
        loop {
            let notified = self.active_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.active.lock().expect("下载状态锁").is_empty() {
                return;
            }
            let _ = tokio::time::timeout(std::time::Duration::from_millis(200), notified).await;
        }
    }
    pub async fn open_file(&self, id: i64) -> Result<(), AppError> {
        let permit = self
            .openers
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::new("download_busy", "已有打开操作尚未退出"))?;
        let task = self.verify(id).await?;
        if task.state != "completed" || task.needs_verification {
            return Err(AppError::new(
                "download_open_denied",
                "文件尚未核验为已保存，未打开外部程序",
            ));
        }
        let path = self.task_path(&task)?;
        let grant = self.directory_grant(path.parent().ok_or_else(file_error)?)?;
        crate::runtime::spawn_blocking(move || {
            let _permit = permit;
            if let Some(grant) = grant {
                grant.access()?;
            }
            crate::platform::open_local(&path, crate::platform::LocalTarget::File(task.format))
        })
        .await
        .map_err(|_| file_error())?
    }
    pub async fn open_directory(&self) -> Result<(), AppError> {
        let permit = self
            .openers
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::new("download_busy", "已有打开操作尚未退出"))?;
        let directory = self.selected_directory();
        let grant = self.directory_grant(&directory)?;
        crate::runtime::spawn_blocking(move || {
            let _permit = permit;
            if let Some(grant) = grant {
                grant.access()?;
            }
            crate::platform::open_local(&directory, crate::platform::LocalTarget::Directory)
        })
        .await
        .map_err(|_| file_error())?
    }
    fn task_path(&self, task: &DownloadTask) -> Result<PathBuf, AppError> {
        let path = PathBuf::from(&task.destination);
        let parent = path.parent().ok_or_else(directory_denied)?;
        if path.file_name() != Some(std::ffi::OsStr::new(&task.filename()?)) {
            return Err(AppError::new(
                "download_legacy",
                "旧记录不属于当前预览目录，保留原记录",
            ));
        }
        self.directory_grant(parent)?;
        Ok(path)
    }
    fn task_is_active(&self, task: &DownloadTask) -> bool {
        let active = self.active.lock().expect("下载状态锁");
        active.contains_key(&task.task_id)
            || active.values().any(|entry| {
                entry
                    .starting_scope
                    .as_ref()
                    .is_some_and(|scope| scope.matches(task))
            })
    }
    fn directory_grant(
        &self,
        directory: &std::path::Path,
    ) -> Result<Option<Arc<DirectoryGrant>>, AppError> {
        if directory == self.directory {
            return Ok(None);
        }
        self.directories
            .lock()
            .expect("下载目录锁")
            .grants
            .get(directory)
            .cloned()
            .map(Some)
            .ok_or_else(directory_denied)
    }
    pub async fn start(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        token: String,
    ) -> Result<DownloadTask, AppError> {
        self.start_file(resources, token, SaveSource::preview())
            .await
    }
    pub async fn start_sample(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        token: String,
    ) -> Result<DownloadTask, AppError> {
        let sample = resources.trusted_sample(&token)?;
        self.start_file(
            resources,
            token,
            SaveSource {
                image: Some(sample),
                variant: FileVariant::Sample,
            },
        )
        .await
    }
    pub async fn start_jpeg(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        token: String,
    ) -> Result<DownloadTask, AppError> {
        let image = resources.trusted_jpeg(&token)?;
        self.start_file(
            resources,
            token,
            SaveSource {
                image: Some(image),
                variant: FileVariant::Jpeg,
            },
        )
        .await
    }
    pub async fn start_original(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        token: String,
    ) -> Result<DownloadTask, AppError> {
        let image = resources.trusted_original(&token)?;
        self.start_file(
            resources,
            token,
            SaveSource {
                image: Some(image),
                variant: FileVariant::Original,
            },
        )
        .await
    }
    async fn start_file(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        token: String,
        source: SaveSource,
    ) -> Result<DownloadTask, AppError> {
        self.start_file_at(resources, token, source, None, None)
            .await
    }
    async fn start_file_at(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        token: String,
        source: SaveSource,
        destination: Option<PathBuf>,
        saved_post: Option<crate::resources::SavedPostOwner>,
    ) -> Result<DownloadTask, AppError> {
        let post = resources.trusted_live_post(&token)?;
        let preview = if matches!(source.variant, FileVariant::Preview) {
            Some(resources.download_preview(&token)?)
        } else {
            None
        };
        let variant = match source.variant {
            FileVariant::Preview => "preview",
            FileVariant::Sample => "sample",
            FileVariant::Jpeg => "jpeg",
            FileVariant::Original => "original",
        };
        let format = source
            .image
            .as_ref()
            .map_or(FileFormat::Jpeg, |image| image.format);
        let path = if let Some(destination) = destination {
            destination
        } else {
            let url = if let Some(image) = &source.image {
                image.request_key()
            } else {
                preview.as_ref().ok_or_else(file_error)?.source_url()?
            };
            self.selected_directory()
                .join(super::source_filename(url, format)?)
        };
        let grant = self.directory_grant(path.parent().ok_or_else(file_error)?)?;
        let (sender, mut cancelled) = watch::channel(false);
        let progress = Arc::new(Progress::new(
            source.image.as_ref().map(|sample| sample.bytes),
        ));
        // 用占位槽覆盖持久创建的等待窗口，最多两个任务，无无界等待队列。
        let slot;
        let destination = path.to_str().ok_or_else(file_error)?.to_owned();
        {
            let mut active = self.active.lock().expect("下载状态锁");
            if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
                return Err(AppError::cancelled());
            }
            if active.len() >= 2
                || active.values().any(|entry| {
                    entry.starting_scope.as_ref().is_some_and(|scope| {
                        scope.site == post.site && scope.post_id == post.post_id
                    })
                })
            {
                return Err(AppError::new(
                    "download_busy",
                    "最多同时保存两张图片，请等待当前任务结束",
                ));
            }
            // 两个启动槽只表示本地额度；图片身份仍由(site, post_id)及目标路径匹配。
            // 不能用负post_id作槽号，否则双站同ID会互相占用。
            slot = if active.contains_key(&-1) { -2 } else { -1 };
            active.insert(
                slot,
                ActiveDownload {
                    starting_scope: Some(StartingScope {
                        site: post.site,
                        post_id: post.post_id,
                        variant: variant.into(),
                        destination: destination.clone(),
                    }),
                    cancel: sender.clone(),
                    progress: progress.clone(),
                },
            );
        }
        struct Starting<'a> {
            downloads: &'a Downloads,
            slot: i64,
            active: bool,
        }
        impl Drop for Starting<'_> {
            fn drop(&mut self) {
                if self.active {
                    self.downloads
                        .active
                        .lock()
                        .expect("下载状态锁")
                        .remove(&self.slot);
                    self.downloads.active_notify.notify_waiters();
                }
            }
        }
        let mut starting = Starting {
            downloads: self,
            slot,
            active: true,
        };
        let task = if matches!(source.variant, FileVariant::Jpeg) {
            self.storage
                .create_jpeg_download(post.site, post.post_id, destination)
                .await
        } else if matches!(source.variant, FileVariant::Original) {
            self.storage
                .create_original_download_format(post.site, post.post_id, destination, format)
                .await
        } else if source.image.is_some() {
            self.storage
                .create_sample_download(post.site, post.post_id, destination)
                .await
        } else {
            self.storage
                .create_download(post.site, post.post_id, destination)
                .await
        };
        let task = task?;
        let mut active = self.active.lock().expect("下载状态锁");
        active.remove(&slot);
        // 在解锁前解除旧占位守卫，避免迟到Drop删除另一个任务复用的额度槽。
        starting.active = false;
        active.insert(
            task.task_id,
            ActiveDownload {
                starting_scope: None,
                cancel: sender,
                progress,
            },
        );
        drop(active);
        drop(starting);
        let this = self.clone();
        let id = task.task_id;
        let copy = task.clone();
        crate::runtime::spawn(async move {
            struct ActiveGuard {
                downloads: Arc<Downloads>,
                id: i64,
            }
            impl Drop for ActiveGuard {
                fn drop(&mut self) {
                    self.downloads
                        .active
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&self.id);
                    self.downloads.active_notify.notify_waiters();
                }
            }
            let _guard = ActiveGuard {
                downloads: this.clone(),
                id,
            };
            // 明确重试转移的临时图片须持有至任务实际结束；普通查看页保存不转移。
            let mut current = copy;
            let result = this
                .save(
                    &resources,
                    preview,
                    source,
                    grant,
                    &mut current,
                    &mut cancelled,
                )
                .await;
            let (complete, error) = match result {
                Ok(notice) => (true, notice),
                Err(error) => (false, Some(error.code.to_owned())),
            };
            // 落库失败仍保留transferring／核验标志，重启恢复不猜完成。
            let _ = this.storage.finish_download(current, complete, error).await;
            drop(saved_post);
        });
        Ok(task)
    }
    async fn save(
        &self,
        resources: &Resources,
        preview: Option<crate::resources::DownloadPreview>,
        source: SaveSource,
        grant: Option<Arc<DirectoryGrant>>,
        current: &mut DownloadTask,
        cancelled: &mut watch::Receiver<bool>,
    ) -> Result<Option<String>, AppError> {
        let SaveSource {
            image: sample,
            variant,
        } = source;
        let format = sample
            .as_ref()
            .map_or(FileFormat::Jpeg, |image| image.format);
        if current.format != format {
            return Err(AppError::cancelled());
        }
        let progress = self
            .active
            .lock()
            .expect("下载状态锁")
            .get(&current.task_id)
            .map(|task| task.progress.clone())
            .unwrap_or_else(|| Arc::new(Progress::new(sample.as_ref().map(|s| s.bytes))));
        let declared = if let Some(sample) = &sample {
            Some((Some(sample.width), Some(sample.height)))
        } else {
            preview.as_ref().and_then(|preview| preview.dimensions)
        };
        if *cancelled.borrow() {
            return Err(AppError::cancelled());
        }
        // 大于 4 MiB 的 HTTP 原图/大图直接流式写入 .part 并单遍计算 MD5+SHA-256，避免最高 100 MiB 整图驻留内存。
        const STREAM_TO_DISK_THRESHOLD: u64 = 4 * 1024 * 1024;
        if let Some(sample) = &sample
            && sample.bytes > STREAM_TO_DISK_THRESHOLD
            && !(sample.session_jpeg() && resources.has_jpeg_transport())
        {
            return self
                .save_streaming(
                    resources, sample, variant, format, grant, current, &progress, cancelled,
                )
                .await;
        }
        // 发起网络下载前先检查目录许可并确认目标同名文件尚不存在，避免白耗最高 20 MiB 流量或提前污染任务状态。
        let path = self.task_path(current)?;
        let directory = path.parent().ok_or_else(file_error)?.to_owned();
        let precheck_grant = grant.clone();
        let precheck_dir = directory.clone();
        let precheck_target = path.clone();
        crate::runtime::spawn_blocking(move || {
            if let Some(grant) = precheck_grant {
                grant.access()?;
            } else {
                fs::create_dir_all(&precheck_dir).map_err(super::file_io_error)?;
            }
            if fs::symlink_metadata(&precheck_dir)
                .map_err(super::file_io_error)?
                .file_type()
                .is_symlink()
            {
                return Err(file_error());
            }
            match fs::symlink_metadata(&precheck_target) {
                Ok(_) => Err(AppError::new("download_exists", "目标文件已存在，未覆盖")),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(super::file_io_error(error)),
            }
        })
        .await
        .map_err(|_| file_error())??;
        let (body, mime) = if let Some(sample) = &sample {
            let body = tokio::select! {_=cancelled.changed()=>return Err(AppError::cancelled()),result=resources.read_sample_with_progress(sample, |bytes| progress.reading(bytes))=>result?};
            (body, format.mime())
        } else {
            progress.reading(0);
            let preview = preview.ok_or_else(AppError::cancelled)?;
            tokio::select! {_=cancelled.changed()=>return Err(AppError::cancelled()),result=resources.read_download_preview(&preview)=>result?}
        };
        progress.body_received(body.len());
        let (max_bytes, max_dimension, max_pixels) = current.file_limits()?;
        if mime != format.mime() || body.is_empty() || body.len() as u64 > max_bytes {
            return Err(AppError::new(
                "download_integrity",
                "仅支持已验证且有界的JPEG或PNG图片",
            ));
        }
        let expected_md5 = sample.as_ref().and_then(|image| image.md5.clone());
        let expected_dimensions = match declared {
            Some((Some(w), Some(h))) => Some((w, h)),
            _ => None,
        };
        let spec = FileSpec {
            source_filename: Some(current.filename()?),
            site: current.site,
            post_id: current.post_id,
            variant,
            format,
            expected_bytes: body.len() as u64,
            expected_sha256: None,
            expected_dimensions,
            task_id: Some(current.task_id),
        };
        let mut file = if let Some(grant) = grant {
            FileTransaction::start_approved(grant, spec).await?
        } else {
            FileTransaction::start(directory, spec).await?
        };
        progress.writing(file.written_counter());
        for chunk in body.chunks(CHUNK_BYTES) {
            if *cancelled.borrow() {
                file.cancel().await?;
                return Err(AppError::cancelled());
            }
            let result = tokio::select! {_=cancelled.changed()=>Err(AppError::cancelled()),result=file.write(chunk)=>result};
            if let Err(error) = result {
                file.cancel().await?;
                return Err(error);
            }
        }
        // 全部字节写入临时文件后立即释放原始缓冲，避免与整图解码叠加峰值内存。
        drop(body);
        if *cancelled.borrow() {
            file.cancel().await?;
            return Err(AppError::cancelled());
        }
        let staged = file
            .finish_staging(
                matches!(variant, FileVariant::Original),
                expected_md5,
                max_dimension,
                max_pixels,
            )
            .await?;
        if let Some((expected_w, expected_h)) = declared
            && (expected_w.is_some_and(|w| w != staged.width)
                || expected_h.is_some_and(|h| h != staged.height))
        {
            file.cancel().await?;
            return Err(AppError::new(
                "download_integrity",
                "实际预览尺寸与源站声明不符",
            ));
        }
        if *cancelled.borrow() {
            file.cancel().await?;
            return Err(AppError::cancelled());
        }
        // 仅在 .part 完整校验落盘、紧邻原子发布前写入 needs_verification=1，杜绝前置失败污染任务记录。
        match self
            .storage
            .prepare_download(
                current.clone(),
                staged.bytes,
                staged.sha256,
                staged.width,
                staged.height,
            )
            .await
        {
            Ok(prepared) => *current = prepared,
            Err(error) => {
                file.cancel().await?;
                return Err(error);
            }
        }
        if *cancelled.borrow() {
            file.cancel().await?;
            return Err(AppError::cancelled());
        }
        // 提交开始后等真实回执；迟到取消不能把已保存文件误报为未提交。
        progress.committing();
        let receipt = file.commit().await?;
        Ok(receipt
            .temporary_cleanup_failed
            .then(|| "download_cleanup".into()))
    }
    #[allow(clippy::too_many_arguments)]
    async fn save_streaming(
        &self,
        resources: &Resources,
        sample: &crate::providers::sample::Sample,
        variant: FileVariant,
        format: FileFormat,
        grant: Option<Arc<DirectoryGrant>>,
        current: &mut DownloadTask,
        progress: &Arc<Progress>,
        cancelled: &mut watch::Receiver<bool>,
    ) -> Result<Option<String>, AppError> {
        let (max_bytes, max_dimension, max_pixels) = current.file_limits()?;
        if sample.bytes == 0 || sample.bytes > max_bytes {
            return Err(AppError::new(
                "download_integrity",
                "仅支持已验证且有界的JPEG或PNG图片",
            ));
        }
        let path = self.task_path(current)?;
        let directory = path.parent().ok_or_else(file_error)?.to_owned();
        let validation_grant = grant.clone();
        let dir_check = directory.clone();
        crate::runtime::spawn_blocking(move || {
            if let Some(grant) = validation_grant {
                grant.access()?;
            } else {
                fs::create_dir_all(&dir_check).map_err(super::file_io_error)?;
            }
            if fs::symlink_metadata(&dir_check)
                .map_err(super::file_io_error)?
                .file_type()
                .is_symlink()
            {
                return Err(file_error());
            }
            Ok::<_, AppError>(())
        })
        .await
        .map_err(|_| file_error())??;
        let spec = FileSpec {
            source_filename: Some(current.filename()?),
            site: current.site,
            post_id: current.post_id,
            variant,
            format,
            expected_bytes: sample.bytes,
            expected_sha256: None,
            expected_dimensions: Some((sample.width, sample.height)),
            task_id: Some(current.task_id),
        };
        let mut file = if let Some(grant) = grant {
            FileTransaction::start_approved(grant, spec).await?
        } else {
            FileTransaction::start(directory, spec).await?
        };
        progress.attach_written(file.written_counter());
        struct FileChunkSink<'a> {
            file: &'a mut FileTransaction,
            cancelled: watch::Receiver<bool>,
        }
        impl crate::providers::sample::ChunkSink for FileChunkSink<'_> {
            fn push<'a>(
                &'a mut self,
                chunk: &'a [u8],
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<(), AppError>> + Send + 'a>,
            > {
                Box::pin(async move {
                    for part in chunk.chunks(CHUNK_BYTES) {
                        if *self.cancelled.borrow() {
                            return Err(AppError::cancelled());
                        }
                        tokio::select! {
                            _ = self.cancelled.changed() => return Err(AppError::cancelled()),
                            result = self.file.write(part) => result?,
                        }
                    }
                    Ok(())
                })
            }
        }
        let mut outer_cancel = cancelled.clone();
        let mut sink = FileChunkSink {
            file: &mut file,
            cancelled: cancelled.clone(),
        };
        let streamed = tokio::select! {
            _ = outer_cancel.changed() => Err(AppError::cancelled()),
            result = resources.stream_sample(sample, |bytes| progress.reading(bytes), &mut sink) => result,
        };
        drop(sink);
        if let Err(error) = streamed {
            file.cancel().await?;
            return Err(error);
        }
        progress.body_received(sample.bytes as usize);
        let staged = file
            .finish_staging(
                matches!(variant, FileVariant::Original),
                sample.md5.clone(),
                max_dimension,
                max_pixels,
            )
            .await?;
        if *cancelled.borrow() {
            file.cancel().await?;
            return Err(AppError::cancelled());
        }
        match self
            .storage
            .prepare_download(
                current.clone(),
                staged.bytes,
                staged.sha256,
                staged.width,
                staged.height,
            )
            .await
        {
            Ok(prepared) => *current = prepared,
            Err(error) => {
                file.cancel().await?;
                return Err(error);
            }
        }
        if *cancelled.borrow() {
            file.cancel().await?;
            return Err(AppError::cancelled());
        }
        progress.committing();
        let receipt = file.commit().await?;
        Ok(receipt
            .temporary_cleanup_failed
            .then(|| "download_cleanup".into()))
    }
    pub async fn cancel(&self, id: i64) -> Result<(), AppError> {
        if id <= 0 {
            return Err(AppError::new("invalid_input", "下载任务标识无效"));
        }
        let active = {
            let running = self.active.lock().expect("下载状态锁");
            if let Some(sender) = running.get(&id) {
                sender.cancel.send_replace(true);
                true
            } else {
                false
            }
        };
        if !active {
            let task = self.storage.download_task(id).await?;
            if task.state == "transferring" {
                let starting = {
                    let active = self.active.lock().expect("下载状态锁");
                    let entry = active.get(&id).or_else(|| {
                        active.values().find(|entry| {
                            entry
                                .starting_scope
                                .as_ref()
                                .is_some_and(|scope| scope.matches(&task))
                        })
                    });
                    if let Some(entry) = entry {
                        entry.cancel.send_replace(true);
                        true
                    } else {
                        false
                    }
                };
                if starting {
                    return Ok(());
                }
                self.storage
                    .finish_download(task, false, Some("interrupted".into()))
                    .await?;
            }
        }
        Ok(())
    }
    pub async fn verify(&self, id: i64) -> Result<DownloadTask, AppError> {
        self.verify_with(id, verify_and_cleanup).await
    }
    async fn verify_with<F>(&self, id: i64, check: F) -> Result<DownloadTask, AppError>
    where
        F: FnOnce(PathBuf, DownloadTask, bool) -> Result<(bool, bool), AppError> + Send + 'static,
    {
        // 若仅是启动后台流式核验临时占用信号量，短暂等待让路，避免误伤用户的手动核验/打开操作；
        // 若是另一条手动核验在执行，仍立即返回 download_busy。
        let permit = match self.checks.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(_)
                if self
                    .recovery_holding_check
                    .load(std::sync::atomic::Ordering::Acquire) =>
            {
                tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    self.checks.clone().acquire_owned(),
                )
                .await
                .ok()
                .and_then(Result::ok)
                .ok_or_else(|| AppError::new("download_busy", "已有文件核验正在进行"))?
            }
            Err(_) => self
                .checks
                .clone()
                .try_acquire_owned()
                .map_err(|_| AppError::new("download_busy", "已有文件核验正在进行"))?,
        };
        self.verify_permit(id, check, permit).await
    }
    async fn verify_permit<F>(
        &self,
        id: i64,
        check: F,
        permit: tokio::sync::OwnedSemaphorePermit,
    ) -> Result<DownloadTask, AppError>
    where
        F: FnOnce(PathBuf, DownloadTask, bool) -> Result<(bool, bool), AppError> + Send + 'static,
    {
        let task = self.storage.download_task(id).await?;
        if self.task_is_active(&task) {
            return Err(AppError::new("download_busy", "请等待任务实际退出后核验"));
        }
        let expected = self.task_path(&task)?;
        let grant = self.directory_grant(expected.parent().ok_or_else(file_error)?)?;
        let copy = task.clone();
        let (exists, _check) = crate::runtime::spawn_blocking(move || {
            // 调用Future丢弃不终止blocking任务，许可必须跟随实际工作及最终落库。
            let checked = if let Some(grant) = &grant {
                grant
                    .access()
                    .and_then(|directory| check(directory.join(copy.filename()?), copy, true))
                    .and_then(|result| grant.access().map(|_| result))
            } else {
                check(expected, copy, false)
            };
            (checked, permit)
        })
        .await
        .map_err(|_| file_error())?;
        match exists {
            Ok((true, cleanup)) => {
                self.storage
                    .finish_download(task, true, cleanup.then(|| "download_cleanup".into()))
                    .await
            }
            Ok((false, false)) => self.storage.download_absent(task).await,
            Ok((false, true)) => {
                let error =
                    AppError::new("download_cleanup", "此任务临时文件清理失败，已有文件保留");
                self.storage
                    .finish_download(task, false, Some(error.code.into()))
                    .await?;
                Err(error)
            }
            Err(e) => {
                self.storage
                    .finish_download(task, false, Some(e.code.into()))
                    .await?;
                Err(e)
            }
        }
    }
}
fn verify_and_cleanup(
    expected: PathBuf,
    task: DownloadTask,
    pinned: bool,
) -> Result<(bool, bool), AppError> {
    let exists = verify_file(&expected, &task, pinned)?;
    let partial = expected
        .parent()
        .ok_or_else(file_error)?
        .join(format!(".download-task-{}.part", task.task_id));
    let cleanup = match fs::symlink_metadata(&partial) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Ok(metadata)
            if metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.len() <= task.expected_bytes =>
        {
            fs::remove_file(&partial).is_err()
        }
        _ => true,
    };
    Ok((exists, cleanup))
}
fn file_error() -> AppError {
    AppError::new("download_file", "保存目录或文件不可用，已有文件保留")
}
#[cfg(test)]
fn validate_body_digest(
    variant: FileVariant,
    expected: Option<&str>,
    body: &[u8],
) -> Result<(), AppError> {
    if matches!(variant, FileVariant::Original) && expected.is_none()
        || expected.is_some_and(|expected| format!("{:x}", md5::Md5::digest(body)) != expected)
    {
        return Err(AppError::new(
            "download_integrity",
            "原文件正文与源站摘要声明不符",
        ));
    }
    Ok(())
}
fn verify_file(
    path: &std::path::Path,
    task: &DownloadTask,
    pinned: bool,
) -> Result<bool, AppError> {
    let (max_bytes, max_dimension, max_pixels) = task.file_limits()?;
    if !pinned
        && let Some(parent) = path.parent()
        && fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink())
    {
        return Err(file_error());
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(file_error()),
    };
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() != task.expected_bytes
        || task.expected_bytes > max_bytes
    {
        return Err(AppError::new(
            "download_integrity",
            "文件类型或长度不符合任务记录，已有文件保留",
        ));
    }
    let dimensions = task
        .width
        .zip(task.height)
        .ok_or_else(|| AppError::new("download_legacy", "旧任务没有可信尺寸，未确认完成"))?;
    if dimensions.0 == 0
        || dimensions.1 == 0
        || dimensions.0 > max_dimension
        || dimensions.1 > max_dimension
        || u64::from(dimensions.0) * u64::from(dimensions.1) > max_pixels
    {
        return Err(AppError::new(
            "download_integrity",
            "图片尺寸超过限制，已有文件保留",
        ));
    }
    #[cfg(any(unix, windows))]
    let before_id = match crate::platform::files::path_identity(path) {
        Ok(id) => id,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(file_error()),
    };
    let file = match crate::platform::files::open_regular_readonly(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(file_error()),
    };
    let opened = file.metadata().map_err(|_| file_error())?;
    #[cfg(any(unix, windows))]
    {
        let open_id = crate::platform::files::file_identity(&file).map_err(|_| file_error())?;
        if !opened.is_file()
            || open_id.device != before_id.device
            || open_id.inode != before_id.inode
            || opened.len() != task.expected_bytes
        {
            return Err(AppError::new(
                "download_integrity",
                "文件类型或长度不符合任务记录，已有文件保留",
            ));
        }
    }
    #[cfg(not(any(unix, windows)))]
    if !opened.is_file() || opened.len() != task.expected_bytes {
        return Err(AppError::new(
            "download_integrity",
            "文件类型或长度不符合任务记录，已有文件保留",
        ));
    }
    let already_committed = task.state == "completed"
        && task.error_code.is_none()
        && task.expected_bytes > 0
        && task.committed_bytes == task.expected_bytes;
    if already_committed {
        // 已完成任务入库前已经通过完整像素解码与尺寸核验，重启复验采用 64 KiB 流式 SHA-256 + 魔数核对，
        // 避免数百 MiB 整图解码内存峰值与 I/O 风暴。
        let mut reader = file.take(task.expected_bytes + 1);
        let mut buffer = [0u8; 64 * 1024];
        let mut digest = Sha256::new();
        let mut total = 0u64;
        let mut header = [0u8; 8];
        let mut header_len = 0usize;
        loop {
            let count = reader.read(&mut buffer).map_err(|_| file_error())?;
            if count == 0 {
                break;
            }
            if header_len < header.len() {
                let take = (header.len() - header_len).min(count);
                header[header_len..header_len + take].copy_from_slice(&buffer[..take]);
                header_len += take;
            }
            total += count as u64;
            digest.update(&buffer[..count]);
        }
        let magic_ok = match task.format {
            FileFormat::Jpeg => header_len >= 2 && header[..2] == [0xff, 0xd8],
            FileFormat::Png => {
                header_len == 8 && header == [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
            }
        };
        if !magic_ok
            || total != task.expected_bytes
            || task.sha256.as_deref() != Some(format!("{:x}", digest.finalize()).as_str())
        {
            return Err(AppError::new(
                "download_integrity",
                "文件摘要不符，已有文件保留",
            ));
        }
        return Ok(true);
    }
    // 未完成/中断任务仍使用同一次有界快照完成摘要与完整像素解码，防止未验证正文冒充已完成。
    let mut bytes = Vec::with_capacity(task.expected_bytes as usize);
    file.take(task.expected_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| file_error())?;
    if bytes.len() as u64 != task.expected_bytes
        || task.sha256.as_deref() != Some(format!("{:x}", Sha256::digest(&bytes)).as_str())
    {
        return Err(AppError::new(
            "download_integrity",
            "文件摘要不符，已有文件保留",
        ));
    }
    validate_image_bytes(&bytes, task.format, dimensions)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_body_digest_rejects_missing_or_wrong_declaration_before_file_validation() {
        let body = b"hello world";
        validate_body_digest(
            FileVariant::Original,
            Some("5eb63bbbe01eeed093cb22bb8f5acdc3"),
            body,
        )
        .unwrap();
        for expected in [
            None,
            Some("00000000000000000000000000000000"),
            Some("invalid"),
        ] {
            assert_eq!(
                validate_body_digest(FileVariant::Original, expected, body)
                    .unwrap_err()
                    .code,
                "download_integrity"
            );
        }
        assert!(
            validate_body_digest(
                FileVariant::Original,
                Some("5eb63bbbe01eeed093cb22bb8f5acdc3"),
                b"hello worle"
            )
            .is_err()
        );
        validate_body_digest(FileVariant::Sample, None, body).unwrap();
        validate_body_digest(FileVariant::Jpeg, None, body).unwrap();
    }
    use crate::core::{Rating, SearchSpec, Site};
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-download-manager-{}-{}",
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
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
            .write_to(&mut cursor, image::ImageFormat::Jpeg)
            .unwrap();
        cursor.into_inner()
    }
    #[tokio::test]
    async fn recovered_download_integer_ids_verify_page_and_clear_without_removing_image() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Downloads::new(storage.clone(), directory.clone());
        let bytes = jpeg();
        let path = directory.join("yandere-42-preview.jpg");
        fs::write(&path, &bytes).unwrap();
        let old = storage
            .create_download(
                Site::Yandere,
                1,
                directory
                    .join("yandere-1-preview.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        storage
            .finish_download(old, false, Some("interrupted".into()))
            .await
            .unwrap();
        let offset = 9_007_199_254_741_000_i64;
        let db = rusqlite::Connection::open(dir.0.join("data/wallpaper.sqlite3")).unwrap();
        db.execute(
            "UPDATE sqlite_sequence SET seq=?1 WHERE name='downloads'",
            [offset],
        )
        .unwrap();
        let task = storage
            .create_download(Site::Yandere, 42, path.to_str().unwrap().into())
            .await
            .unwrap();
        assert_eq!(task.task_id, offset + 1);
        let task = storage
            .prepare_download(
                task,
                bytes.len() as u64,
                format!("{:x}", Sha256::digest(&bytes)),
                32,
                24,
            )
            .await
            .unwrap();
        let task = storage.finish_download(task, true, None).await.unwrap();
        db.execute(
            "UPDATE downloads SET revision=?1,task_id=?3 WHERE task_id=?2",
            rusqlite::params![offset, task.task_id, i64::MAX],
        )
        .unwrap();
        let task = storage.download_task(i64::MAX).await.unwrap();
        let verified = manager.verify(task.task_id).await.unwrap();
        assert_eq!(verified.state, "completed");
        let encoded = serde_json::to_value(&verified).unwrap();
        assert_eq!(encoded["taskId"], i64::MAX.to_string());
        assert!(encoded["revision"].is_string());
        let page = manager.page(None).await.unwrap();
        assert_eq!(page.items[0].task_id, task.task_id);
        let older = manager.page(Some(task.task_id)).await.unwrap();
        assert_eq!(older.items.len(), 1);
        assert_eq!(older.items[0].task_id, 1);
        let review = manager.review_history(None).await.unwrap();
        assert_eq!(review.items.len(), 1);
        assert_eq!(review.items[0].task_id, task.task_id);
        assert_eq!(
            manager
                .clear_history(&review.review_id.unwrap())
                .await
                .unwrap(),
            1
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(manager.page(None).await.unwrap().items[0].task_id, 1);
        let next = storage
            .create_download(
                Site::Yandere,
                43,
                directory
                    .join("yandere-43-preview.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        assert_eq!(next.task_id, offset + 2);
        crate::downloads::validate_ipc_task_id(i64::MAX).unwrap();
        let maximum = super::progress::Progress::new(Some(100)).snapshot(i64::MAX, false);
        assert_eq!(
            serde_json::to_value(maximum).unwrap()["taskId"],
            i64::MAX.to_string()
        );
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn unsupported_canonical_selection_keeps_current_and_persistent_directory() {
        use std::os::unix::{ffi::OsStringExt, fs::symlink};
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let manager = Downloads::new(storage.clone(), dir.0.join("saved-previews"));
        let original = dir.0.join("original");
        fs::create_dir(&original).unwrap();
        manager.select_directory(original).await.unwrap();
        manager.remember_directory(true).await.unwrap();
        let before = storage
            .download_directory_permission()
            .await
            .unwrap()
            .unwrap();

        let physical = dir
            .0
            .join(std::ffi::OsString::from_vec(b"parent-\xff".to_vec()));
        fs::create_dir(&physical).unwrap();
        fs::create_dir(physical.join("selected")).unwrap();
        symlink(&physical, dir.0.join("alias")).unwrap();
        let error = manager
            .select_directory(dir.0.join("alias/selected"))
            .await
            .unwrap_err();
        assert_eq!(
            storage.download_directory_permission().await.unwrap(),
            Some(before.clone())
        );
        assert_eq!(error.code, "download_directory_path");
        assert_eq!(manager.directory().unwrap(), before.path);
        assert_eq!(
            storage.download_directory_permission().await.unwrap(),
            Some(before)
        );
        let preferences = manager.directory_preferences().await.unwrap();
        assert!(
            preferences.external && preferences.remembered && preferences.restore_error.is_none()
        );
        assert!(manager.page(None).await.unwrap().items.is_empty());
        assert_eq!(fs::read_dir(physical.join("selected")).unwrap().count(), 0);
    }
    #[tokio::test]
    async fn png_task_verification_uses_recorded_format_and_keeps_wrong_codec_files() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Downloads::new(storage.clone(), directory.clone());
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(32, 24))
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        let bytes = cursor.into_inner();
        for (id, format) in [(1, FileFormat::Png), (2, FileFormat::Jpeg)] {
            let path = directory.join(format!("yandere-{id}-original.{}", format.extension()));
            let task = storage
                .create_original_download_format(
                    Site::Yandere,
                    id,
                    path.to_str().unwrap().into(),
                    format,
                )
                .await
                .unwrap();
            let task = storage
                .prepare_download(
                    task,
                    bytes.len() as u64,
                    format!("{:x}", Sha256::digest(&bytes)),
                    32,
                    24,
                )
                .await
                .unwrap();
            storage
                .finish_download(task.clone(), false, Some("interrupted".into()))
                .await
                .unwrap();
            fs::write(&path, &bytes).unwrap();
            if format == FileFormat::Png {
                let done = manager.verify(task.task_id).await.unwrap();
                assert_eq!(done.state, "completed");
                assert_eq!(done.format, FileFormat::Png);
                fs::remove_file(&path).unwrap();
                assert_eq!(
                    manager
                        .verify(task.task_id)
                        .await
                        .unwrap()
                        .error_code
                        .as_deref(),
                    Some("file_missing")
                );
            } else {
                assert_eq!(
                    manager.verify(task.task_id).await.unwrap_err().code,
                    "download_integrity"
                );
                assert_eq!(fs::read(&path).unwrap(), bytes);
            }
        }
    }
    #[tokio::test]
    async fn inactive_transferring_rows_pause_without_rewriting_a_committed_image() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Downloads::new(storage.clone(), directory.clone());
        let absent = storage
            .create_download(
                Site::Yandere,
                1,
                directory
                    .join("yandere-1-preview.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        let path = directory.join("yandere-2-jpeg.jpg");
        let bytes = jpeg();
        fs::write(&path, &bytes).unwrap();
        let committed = storage
            .create_jpeg_download(Site::Yandere, 2, path.to_str().unwrap().into())
            .await
            .unwrap();
        let committed = storage
            .prepare_download(
                committed,
                bytes.len() as u64,
                format!("{:x}", Sha256::digest(&bytes)),
                32,
                24,
            )
            .await
            .unwrap();
        // 模拟创建回执丢弃／文件提交后数据库收尾失败：没有活动future，但行仍transferring。
        let page = manager.page(None).await.unwrap();
        assert!(page.items.iter().all(
            |task| task.state == "paused" && task.error_code.as_deref() == Some("interrupted")
        ));
        let pending = storage.download_task(committed.task_id).await.unwrap();
        assert!(pending.needs_verification && pending.revision > committed.revision);
        assert!(
            !storage
                .download_task(absent.task_id)
                .await
                .unwrap()
                .needs_verification
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            manager.verify(committed.task_id).await.unwrap().state,
            "completed"
        );
        let before = storage
            .download_task(committed.task_id)
            .await
            .unwrap()
            .revision;
        manager.page(None).await.unwrap();
        manager.page(None).await.unwrap();
        assert_eq!(
            storage
                .download_task(committed.task_id)
                .await
                .unwrap()
                .revision,
            before
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(manager.page(None).await.unwrap().items.len(), 2);
    }
    #[tokio::test]
    async fn page_recovery_waits_for_creation_placeholders_and_cancelled_but_live_workers() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        let manager = Downloads::new(storage.clone(), directory.clone());
        let starting = storage
            .create_download(
                Site::Yandere,
                1,
                directory
                    .join("yandere-1-preview.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        let running = storage
            .create_download(
                Site::Yandere,
                2,
                directory
                    .join("yandere-2-preview.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        let (sender, _receiver) = watch::channel(false);
        let (other, _other_receiver) = watch::channel(false);
        manager.active.lock().unwrap().insert(
            -1,
            ActiveDownload {
                starting_scope: Some(StartingScope {
                    site: starting.site,
                    post_id: starting.post_id,
                    variant: starting.variant.clone(),
                    destination: starting.destination.clone(),
                }),
                cancel: sender,
                progress: Arc::new(Progress::new(None)),
            },
        );
        manager.active.lock().unwrap().insert(
            running.task_id,
            ActiveDownload {
                starting_scope: None,
                cancel: other,
                progress: Arc::new(Progress::new(None)),
            },
        );
        assert_eq!(
            manager.verify(starting.task_id).await.unwrap_err().code,
            "download_busy"
        );
        manager.cancel(starting.task_id).await.unwrap();
        manager.cancel(running.task_id).await.unwrap();
        assert!(
            manager
                .page(None)
                .await
                .unwrap()
                .items
                .iter()
                .all(|task| task.state == "transferring")
        );
        assert_eq!(
            storage
                .download_task(starting.task_id)
                .await
                .unwrap()
                .revision,
            starting.revision
        );
        manager.active.lock().unwrap().clear();
        assert!(
            manager
                .page(None)
                .await
                .unwrap()
                .items
                .iter()
                .all(|task| task.state == "paused")
        );
        assert!(!directory.exists());
    }
    #[tokio::test]
    async fn old_task_cancellation_cannot_cancel_another_variant_being_created_for_same_post() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        let manager = Downloads::new(storage.clone(), directory.clone());
        let old = storage
            .create_download(
                Site::Yandere,
                1,
                directory
                    .join("yandere-1-preview.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        let new = storage
            .create_jpeg_download(
                Site::Yandere,
                1,
                directory
                    .join("yandere-1-jpeg.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        let (sender, _receiver) = watch::channel(false);
        manager.active.lock().unwrap().insert(
            -1,
            ActiveDownload {
                cancel: sender,
                progress: Arc::new(Progress::new(None)),
                starting_scope: Some(StartingScope {
                    site: new.site,
                    post_id: new.post_id,
                    variant: new.variant.clone(),
                    destination: new.destination.clone(),
                }),
            },
        );
        manager.cancel(old.task_id).await.unwrap();
        assert!(
            !*manager
                .active
                .lock()
                .unwrap()
                .get(&-1)
                .unwrap()
                .cancel
                .borrow()
        );
        assert_eq!(
            storage.download_task(old.task_id).await.unwrap().state,
            "paused"
        );
        assert_eq!(
            storage.download_task(new.task_id).await.unwrap().state,
            "transferring"
        );
        assert_eq!(
            manager.verify(new.task_id).await.unwrap_err().code,
            "download_busy"
        );
        manager.cancel(new.task_id).await.unwrap();
        assert!(
            *manager
                .active
                .lock()
                .unwrap()
                .get(&-1)
                .unwrap()
                .cancel
                .borrow()
        );
        assert!(!directory.exists());
    }
    #[tokio::test]
    async fn activity_is_bounded_sorted_and_cancellation_stays_visible_until_actual_exit() {
        let dir = Directory::new();
        let manager = Downloads::new(
            Storage::start(dir.0.join("data")).unwrap(),
            dir.0.join("default"),
        );
        let (sender, _receiver) = watch::channel(false);
        let (second, _second_receiver) = watch::channel(false);
        let progress = Arc::new(Progress::new(Some(100)));
        {
            let mut active = manager.active.lock().unwrap();
            active.insert(
                -2,
                ActiveDownload {
                    starting_scope: None,
                    cancel: second.clone(),
                    progress: progress.clone(),
                },
            );
            active.insert(
                9,
                ActiveDownload {
                    starting_scope: None,
                    cancel: sender.clone(),
                    progress: progress.clone(),
                },
            );
        }
        assert_eq!(manager.activity().len(), 1);
        assert_eq!(manager.activity()[0].task_id, 9);
        {
            let mut active = manager.active.lock().unwrap();
            active.remove(&-2);
            active.insert(
                4,
                ActiveDownload {
                    starting_scope: None,
                    cancel: second,
                    progress: progress.clone(),
                },
            );
        }
        progress.reading(50);
        let before = manager.activity();
        assert_eq!(
            before.iter().map(|x| x.task_id).collect::<Vec<_>>(),
            vec![4, 9]
        );
        manager.cancel(9).await.unwrap();
        assert!(!manager.activity()[0].cancel_requested);
        assert!(manager.activity()[1].cancel_requested);
        assert!(!before[1].cancel_requested);
        assert_eq!(manager.active.lock().unwrap().len(), 2);
        manager.active.lock().unwrap().clear();
        assert!(manager.activity().is_empty());
        assert!(
            manager
                .storage
                .download_page(None, 24)
                .await
                .unwrap()
                .items
                .is_empty()
        );
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn external_directory_is_session_scoped_and_old_tasks_require_reselection_after_restart()
    {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let default = dir.0.join("saved-previews");
        let external = dir.0.join("自选 directory $(literal)");
        fs::create_dir(&external).unwrap();
        let manager = Downloads::new(storage.clone(), default.clone());
        let bytes = jpeg();
        let path = external.join("yandere-19-preview.jpg");
        fs::write(&path, &bytes).unwrap();
        let task = storage
            .create_download(Site::Yandere, 19, path.to_str().unwrap().into())
            .await
            .unwrap();
        let task = storage
            .prepare_download(
                task,
                bytes.len() as u64,
                format!("{:x}", Sha256::digest(&bytes)),
                32,
                24,
            )
            .await
            .unwrap();
        storage
            .finish_download(task.clone(), true, None)
            .await
            .unwrap();
        assert_eq!(
            manager.verify(task.task_id).await.unwrap_err().code,
            "download_directory_denied"
        );
        assert_eq!(
            manager.select_directory(external.clone()).await.unwrap(),
            external.to_str().unwrap()
        );
        assert_eq!(
            manager.verify(task.task_id).await.unwrap().state,
            "completed"
        );
        assert!(manager.directory_confirmed());
        manager.use_default_directory().await.unwrap();
        assert!(manager.directory_confirmed());
        assert_eq!(manager.directory().unwrap(), default.to_str().unwrap());
        assert_eq!(
            manager.verify(task.task_id).await.unwrap().state,
            "completed"
        );
        drop(manager);
        // 进程内许可不存进设置或数据库；重建管理器后不会自动访问外部目录。
        let manager = Downloads::new(storage.clone(), default.clone());
        assert!(!manager.directory_confirmed());
        assert_eq!(manager.selected_directory(), default);
        assert_eq!(
            manager.verify(task.task_id).await.unwrap_err().code,
            "download_directory_denied"
        );
        assert_eq!(
            manager.open_file(task.task_id).await.unwrap_err().code,
            "download_directory_denied"
        );
        manager.select_directory(external.clone()).await.unwrap();
        assert_eq!(
            manager.verify(task.task_id).await.unwrap().state,
            "completed"
        );
        assert_eq!(
            storage
                .download_task(task.task_id)
                .await
                .unwrap()
                .destination,
            path.to_str().unwrap()
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert!(!default.exists());
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn failed_directory_selection_keeps_current_directory_and_grants_are_bounded() {
        let dir = Directory::new();
        let manager = Downloads::new(
            Storage::start(dir.0.join("data")).unwrap(),
            dir.0.join("default"),
        );
        for i in 0..16 {
            let path = dir.0.join(format!("directory-{i}"));
            fs::create_dir(&path).unwrap();
            manager.select_directory(path).await.unwrap();
        }
        let previous = manager.directory().unwrap();
        let extra = dir.0.join("extra");
        fs::create_dir(&extra).unwrap();
        assert_eq!(
            manager.select_directory(extra).await.unwrap_err().code,
            "download_directory_capacity"
        );
        let linked = dir.0.join("linked");
        std::os::unix::fs::symlink(dir.0.join("directory-0"), &linked).unwrap();
        for path in [linked, dir.0.join("absent"), PathBuf::from("relative")] {
            assert_eq!(
                manager.select_directory(path).await.unwrap_err().code,
                "download_directory_denied"
            );
            assert_eq!(manager.directory().unwrap(), previous);
        }
        manager
            .select_directory(dir.0.join("directory-0"))
            .await
            .unwrap();
        assert_eq!(manager.directories.lock().unwrap().grants.len(), 16);
        assert!(!dir.0.join("absent").exists());
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn late_native_selection_cannot_override_a_newer_explicit_default_choice() {
        let dir = Directory::new();
        let default = dir.0.join("default");
        let manager = Downloads::new(Storage::start(dir.0.join("data")).unwrap(), default.clone());
        let revision = manager.begin_directory_selection();
        manager.use_default_directory().await.unwrap();
        assert_eq!(
            manager
                .complete_directory_selection(dir.0.clone(), revision)
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(manager.directory().unwrap(), default.to_str().unwrap());
        assert!(manager.directories.lock().unwrap().grants.is_empty());
    }
    #[tokio::test]
    async fn preview_sample_and_jpeg_for_same_image_keep_distinct_files_and_recovery() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Arc::new(Downloads::new(storage.clone(), directory.clone()));
        let bytes = jpeg();
        let preview_path = directory.join("yandere-8-preview.jpg");
        let sample_path = directory.join("yandere-8-sample.jpg");
        let jpeg_path = directory.join("yandere-8-jpeg.jpg");
        fs::write(&preview_path, &bytes).unwrap();
        fs::write(&sample_path, &bytes).unwrap();
        fs::write(&jpeg_path, &bytes).unwrap();
        let preview = storage
            .create_download(Site::Yandere, 8, preview_path.to_str().unwrap().into())
            .await
            .unwrap();
        let sample = storage
            .create_sample_download(Site::Yandere, 8, sample_path.to_str().unwrap().into())
            .await
            .unwrap();
        let jpeg = storage
            .create_jpeg_download(Site::Yandere, 8, jpeg_path.to_str().unwrap().into())
            .await
            .unwrap();
        for task in [preview, sample, jpeg] {
            let prepared = storage
                .prepare_download(
                    task,
                    bytes.len() as u64,
                    format!("{:x}", Sha256::digest(&bytes)),
                    32,
                    24,
                )
                .await
                .unwrap();
            storage.finish_download(prepared, true, None).await.unwrap();
        }
        let tasks = storage.download_page(None, 24).await.unwrap();
        assert_eq!(tasks.items.len(), 3);
        for task in tasks.items {
            assert_eq!(
                manager.verify(task.task_id).await.unwrap().state,
                "completed"
            );
        }
        assert_eq!(fs::read(preview_path).unwrap(), bytes);
        assert_eq!(fs::read(sample_path).unwrap(), bytes);
        assert_eq!(fs::read(jpeg_path).unwrap(), bytes);
    }
    #[tokio::test]
    async fn sample_restart_verification_uses_its_own_filename_and_dimensions_not_preview_limits() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Arc::new(Downloads::new(storage.clone(), directory.clone()));
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(5000, 10))
            .write_to(&mut cursor, image::ImageFormat::Jpeg)
            .unwrap();
        let bytes = cursor.into_inner();
        let path = directory.join("yandere-7-sample.jpg");
        fs::write(&path, &bytes).unwrap();
        let task = storage
            .create_sample_download(Site::Yandere, 7, path.to_str().unwrap().into())
            .await
            .unwrap();
        let task = storage
            .prepare_download(
                task,
                bytes.len() as u64,
                format!("{:x}", Sha256::digest(&bytes)),
                5000,
                10,
            )
            .await
            .unwrap();
        storage.finish_download(task, true, None).await.unwrap();
        let verified = manager.verify(1).await.unwrap();
        assert_eq!(verified.variant, "sample");
        assert_eq!(verified.state, "completed");
        assert!(!verified.needs_verification);
        let wrong = storage
            .create_download(Site::Yandere, 7, path.to_str().unwrap().into())
            .await
            .unwrap();
        assert_eq!(
            manager.verify(wrong.task_id).await.unwrap_err().code,
            "download_legacy"
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    #[tokio::test]
    async fn larger_original_jpeg_survives_actor_restart_and_keeps_sample_budget() {
        let dir = Directory::new();
        let data = dir.0.join("data");
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let (bytes, (width, height)) = crate::downloads::large_jpeg_fixture();
        let path = directory.join("yandere-7-original.jpg");
        fs::write(&path, bytes).unwrap();
        let storage = Storage::start(data.clone()).unwrap();
        let task = storage
            .create_original_download_format(
                Site::Yandere,
                7,
                path.to_str().unwrap().into(),
                FileFormat::Jpeg,
            )
            .await
            .unwrap();
        let task = storage
            .prepare_download(
                task,
                bytes.len() as u64,
                format!("{:x}", Sha256::digest(bytes)),
                width,
                height,
            )
            .await
            .unwrap();
        storage.finish_download(task, true, None).await.unwrap();
        drop(storage);
        let reopened = Storage::start(data).unwrap();
        let old = reopened.download_task(1).await.unwrap();
        assert!(old.needs_verification);
        let manager = Downloads::new(reopened.clone(), directory.clone());
        let verified = manager.verify(1).await.unwrap();
        assert_eq!(verified.state, "completed");
        assert!(!verified.needs_verification);
        let wrong = reopened
            .create_sample_download(
                Site::Yandere,
                8,
                directory
                    .join("yandere-8-sample.jpg")
                    .to_str()
                    .unwrap()
                    .into(),
            )
            .await
            .unwrap();
        assert!(
            reopened
                .prepare_download(
                    wrong,
                    bytes.len() as u64,
                    format!("{:x}", Sha256::digest(bytes)),
                    width,
                    height
                )
                .await
                .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    #[tokio::test]
    async fn open_file_rejects_missing_foreign_and_corrupt_files_before_external_launch() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Downloads::new(storage.clone(), directory.clone());
        let missing = directory.join("yandere-1-preview.jpg");
        let task = storage
            .create_download(
                crate::core::Site::Yandere,
                1,
                missing.to_str().unwrap().into(),
            )
            .await
            .unwrap();
        assert_eq!(
            manager.open_file(task.task_id).await.unwrap_err().code,
            "download_open_denied"
        );
        assert_eq!(
            storage
                .download_task(task.task_id)
                .await
                .unwrap()
                .error_code
                .as_deref(),
            Some("file_missing")
        );
        let foreign = storage
            .create_download(
                crate::core::Site::Yandere,
                2,
                dir.0.join("outside.jpg").to_str().unwrap().into(),
            )
            .await
            .unwrap();
        assert_eq!(
            manager.open_file(foreign.task_id).await.unwrap_err().code,
            "download_legacy"
        );
        let path = directory.join("yandere-3-preview.jpg");
        let body = jpeg();
        fs::write(&path, vec![0; body.len()]).unwrap();
        let task = storage
            .create_download(crate::core::Site::Yandere, 3, path.to_str().unwrap().into())
            .await
            .unwrap();
        let task = storage
            .prepare_download(
                task,
                body.len() as u64,
                format!("{:x}", Sha256::digest(&body)),
                32,
                24,
            )
            .await
            .unwrap();
        assert_eq!(
            manager.open_file(task.task_id).await.unwrap_err().code,
            "download_integrity"
        );
        assert_eq!(fs::read(path).unwrap(), vec![0; body.len()]);
        assert_eq!(manager.openers.available_permits(), 1);
    }
    #[tokio::test]
    async fn dropped_verification_keeps_actual_worker_permit_and_allows_later_recovery() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Arc::new(Downloads::new(storage.clone(), directory.clone()));
        let path = directory.join("yandere-1-preview.jpg");
        let body = jpeg();
        fs::write(&path, &body).unwrap();
        let task = storage
            .create_download(crate::core::Site::Yandere, 1, path.to_str().unwrap().into())
            .await
            .unwrap();
        let task = storage
            .prepare_download(
                task,
                body.len() as u64,
                format!("{:x}", Sha256::digest(&body)),
                32,
                24,
            )
            .await
            .unwrap();
        let (started, signal) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let id = task.task_id;
        let copy = manager.clone();
        let future = tokio::spawn(async move {
            copy.verify_with(id, move |path, task, pinned| {
                started.send(()).unwrap();
                wait.recv().unwrap();
                verify_and_cleanup(path, task, pinned)
            })
            .await
        });
        signal.await.unwrap();
        future.abort();
        assert!(future.await.unwrap_err().is_cancelled());
        let revision = storage.download_task(id).await.unwrap().revision;
        manager.page(None).await.unwrap();
        assert_eq!(storage.download_task(id).await.unwrap().revision, revision);
        assert_eq!(manager.verify(id).await.unwrap_err().code, "download_busy");
        assert_eq!(
            storage.download_task(id).await.unwrap().revision,
            task.revision
        );
        release.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while manager.checks.available_permits() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        // 丢失收尾不猜完成；下一次明确核验可从真实文件恢复。
        assert!(storage.download_task(id).await.unwrap().needs_verification);
        let recovered = manager.verify(id).await.unwrap();
        assert_eq!(recovered.state, "completed");
        assert!(!recovered.needs_verification);
    }
    #[tokio::test]
    async fn preview_verification_rejects_oversized_or_wrong_dimensions_without_removing_file() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Downloads::new(storage.clone(), directory.clone());
        for (id, body, dimensions) in [
            (
                1,
                vec![0; crate::providers::MAX_PREVIEW_BYTES + 1],
                (32, 24),
            ),
            (2, jpeg(), (5000, 24)),
            (3, jpeg(), (31, 24)),
        ] {
            let path = directory.join(format!("yandere-{id}-preview.jpg"));
            fs::write(&path, &body).unwrap();
            let task = storage
                .create_download(
                    crate::core::Site::Yandere,
                    id,
                    path.to_str().unwrap().into(),
                )
                .await
                .unwrap();
            // 模拟旧库／外部改写的坏记录；生产准备入口现在已拒绝越界尺寸／正文。
            let connection =
                rusqlite::Connection::open(dir.0.join("data/wallpaper.sqlite3")).unwrap();
            connection.execute("UPDATE downloads SET expected_bytes=?1,sha256=?2,width=?3,height=?4,needs_verification=1,revision=revision+1 WHERE task_id=?5",
                rusqlite::params![body.len() as i64,format!("{:x}",Sha256::digest(&body)),dimensions.0,dimensions.1,task.task_id]).unwrap();
            drop(connection);
            assert_eq!(
                manager.verify(task.task_id).await.unwrap_err().code,
                "download_integrity"
            );
            assert_eq!(fs::read(path).unwrap(), body);
            assert!(
                storage
                    .download_task(task.task_id)
                    .await
                    .unwrap()
                    .needs_verification
            );
        }
    }
    #[tokio::test]
    async fn verification_recovers_committed_file_without_receipt_and_detects_missing_or_changed_file()
     {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        fs::create_dir(&directory).unwrap();
        let manager = Downloads::new(storage.clone(), directory.clone());
        let path = directory.join("yandere-1-preview.jpg");
        let task = storage
            .create_download(Site::Yandere, 1, path.to_str().unwrap().into())
            .await
            .unwrap();
        let body = jpeg();
        let prepared = storage
            .prepare_download(
                task,
                body.len() as u64,
                format!("{:x}", Sha256::digest(&body)),
                32,
                24,
            )
            .await
            .unwrap();
        fs::write(&path, &body).unwrap();
        let owned_partial = directory.join(format!(".download-task-{}.part", prepared.task_id));
        fs::write(&owned_partial, &body).unwrap();
        let other_partial = directory.join(".download-task-999.part");
        fs::write(&other_partial, b"other task").unwrap();
        let recovered = manager.verify(prepared.task_id).await.unwrap();
        assert_eq!(recovered.state, "completed");
        assert!(!recovered.needs_verification);
        assert!(!owned_partial.exists());
        assert!(other_partial.exists());
        fs::write(&path, vec![0u8; body.len()]).unwrap();
        assert_eq!(
            manager.verify(prepared.task_id).await.unwrap_err().code,
            "download_integrity"
        );
        assert_eq!(fs::read(&path).unwrap(), vec![0u8; body.len()]);
        assert!(
            storage
                .download_task(prepared.task_id)
                .await
                .unwrap()
                .needs_verification
        );
        fs::remove_file(&path).unwrap();
        fs::write(&owned_partial, &body[..100]).unwrap();
        let absent = manager.verify(prepared.task_id).await.unwrap();
        assert!(!owned_partial.exists());
        assert!(other_partial.exists());
        assert!(!absent.needs_verification);
        assert_eq!(absent.error_code.as_deref(), Some("file_missing"));
        let legacy = storage
            .create_download(Site::Yandere, 2, "/outside/legacy.jpg".into())
            .await
            .unwrap();
        assert_eq!(
            manager.verify(legacy.task_id).await.unwrap_err().code,
            "download_legacy"
        );
    }
    #[tokio::test]
    async fn save_rejects_offline_or_expired_tokens_without_creating_tasks() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let manager = Arc::new(Downloads::new(
            storage.clone(),
            dir.0.join("saved-previews"),
        ));
        let resources = Arc::new(Resources::new().unwrap());
        resources.begin(1).unwrap();
        let item = crate::providers::parse_list(
            include_bytes!("../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
        .remove(0);
        let post = resources.register_lookup(1, 0, item, true).unwrap();
        assert!(
            manager
                .start(resources.clone(), post.preview_token)
                .await
                .is_err()
        );
        assert!(manager.start(resources, "expired".into()).await.is_err());
        assert!(
            storage
                .download_page(None, 24)
                .await
                .unwrap()
                .items
                .is_empty()
        );
    }
    #[tokio::test]
    async fn failed_task_creation_releases_start_slots_and_idle_cancel_preserves_unknown() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        let manager = Arc::new(Downloads::new(storage.clone(), directory.clone()));
        let resources = Arc::new(Resources::new().unwrap());
        resources.begin(1).unwrap();
        let item = crate::providers::parse_list(
            include_bytes!("../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
        .remove(0);
        let post = resources.register_lookup(1, 0, item, false).unwrap();
        let path = directory.join(
            super::super::source_filename(
                resources
                    .download_preview(&post.preview_token)
                    .unwrap()
                    .source_url()
                    .unwrap(),
                FileFormat::Jpeg,
            )
            .unwrap(),
        );
        let task = storage
            .create_download(post.site, post.post_id, path.to_str().unwrap().into())
            .await
            .unwrap();
        let task = storage
            .prepare_download(task, 100, "a".repeat(64), 32, 24)
            .await
            .unwrap();
        for _ in 0..3 {
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(1),
                manager.start(resources.clone(), post.preview_token.clone()),
            )
            .await
            .unwrap();
            assert_eq!(result.unwrap_err().code, "download_unresolved");
            assert!(manager.active.lock().unwrap().is_empty());
        }
        manager.cancel(task.task_id).await.unwrap();
        let cancelled = storage.download_task(task.task_id).await.unwrap();
        assert_eq!(cancelled.state, "paused");
        assert!(cancelled.needs_verification);
        let (tx, mut rx) = watch::channel(false);
        tx.send_replace(true);
        let mut task = cancelled;
        assert_eq!(
            manager
                .save(
                    &resources,
                    None,
                    SaveSource::preview(),
                    None,
                    &mut task,
                    &mut rx
                )
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert!(!directory.exists());
    }
    #[tokio::test]
    #[ignore = "需真实匿名源站网络，只写测试专属临时目录"]
    async fn live_preview_save_uses_registered_resource_and_recovers_file() {
        let dir = Directory::new();
        let storage = Storage::start(dir.0.join("data")).unwrap();
        let directory = dir.0.join("saved-previews");
        let manager = Arc::new(Downloads::new(storage.clone(), directory));
        let resources = Arc::new(Resources::new().unwrap());
        resources.begin(1).unwrap();
        let spec = SearchSpec::new(Site::Yandere, Rating::Safe, 1, 1);
        let body = crate::providers::list_body(&resources.client, &spec)
            .await
            .unwrap();
        let item = crate::providers::parse_api_list(&body, &spec)
            .unwrap()
            .remove(0);
        let post = resources.register_lookup(1, 0, item, false).unwrap();
        let task = manager
            .start(resources.clone(), post.preview_token.clone())
            .await
            .unwrap();
        let until = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        let completed = loop {
            let found = storage.download_task(task.task_id).await.unwrap();
            if found.state != "transferring" {
                break found;
            }
            assert!(tokio::time::Instant::now() < until);
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        };
        assert_eq!(
            completed.state, "completed",
            "error code: {:?}",
            completed.error_code
        );
        let verified = manager.verify(task.task_id).await.unwrap();
        assert!(!verified.needs_verification);
        resources.clear_preview_cache().await.unwrap();
        assert!(std::path::Path::new(&verified.destination).exists());
        println!(
            "DOWNLOAD_LIVE {}",
            serde_json::json!({"postId":post.post_id,"state":verified.state,"bytes":verified.committed_bytes,"width":verified.width,"height":verified.height,"verified":true,"cacheClearPreservedFile":true})
        );
    }
}
