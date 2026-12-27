use crate::{core::AppError, providers};
use reqwest::{Client, Url};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::{Mutex as AsyncMutex, Semaphore, watch};
mod cache;

mod disk;
mod download_preview;
mod favorites;
mod list_requests;
mod navigation;

mod reads;
mod registration;
mod saved;
mod scheduler;
pub(crate) mod viewer;

use cache::{PREVIEW_CACHE_BYTES, PREVIEW_CACHE_ENTRIES, PreviewCache};
pub(crate) use download_preview::DownloadPreview;
pub(crate) use saved::SavedPostOwner;
pub use scheduler::PreviewPriority;
use scheduler::PreviewScheduler;
pub use viewer::ViewerVariant;
static LINK_OPEN_SLOT: Semaphore = Semaphore::const_new(1);

pub enum Source {
    Remote(Url),
    ViewerImage {
        image: providers::sample::Sample,
        kind: ViewerVariant,
    },
    Offline(Vec<u8>),
}
pub struct Entry {
    pub generation: u64,
    pub source: Source,
    // 同一标识的请求串行检查共享缓存，不在每个条目永久保留正文。
    pub read_lock: AsyncMutex<()>,
}
struct Lease {
    entry: Arc<Entry>,
    // 高清使用独立读取条目，续页仍按签发它的原图片条目保留租约。
    parent_entry: Option<Arc<Entry>>,
    active: watch::Sender<bool>,
    priority: Arc<Mutex<PreviewPriority>>,
    priority_revision: Mutex<u64>,
    failure: Mutex<Option<PreviewFailure>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewFailure {
    Network,
    Response,
    Busy,
    ResourceDenied,
    Unknown,
}
impl PreviewFailure {
    fn from_error(error: &AppError) -> Self {
        match error.code {
            "network" => Self::Network,
            "preview_failed" | "contract" | "response_too_large" | "download_integrity" => {
                Self::Response
            }
            "busy" => Self::Busy,
            "resource_denied" | "cancelled" => Self::ResourceDenied,
            _ => Self::Unknown,
        }
    }
}
struct LeaseRegistry {
    entries: HashMap<String, Arc<Lease>>,
    next: u64,
}
const MAX_PREVIEW_LEASES: usize = 512;
const MAX_LOOKUP_ENTRIES: usize = 24;
// 只供离线测试和 smoke 构建采样，不记录 URL、图片标识或正文。
#[cfg(test)]
#[derive(Default, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewReadStats {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer_sample_leases: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer_validation_active: Option<u64>,
    pub memory_hits: u64,
    pub disk_hits: u64,
    pub network_attempts: u64,
    pub network_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_leases: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_resources: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_cache_entries: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_cache_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_slots_in_use: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_read_registrations: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_reads_active: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_read_members: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_waiting: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_active: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipc_acquire_requests: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipc_release_requests: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipc_priority_requests: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline_svg_reads: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline_jpeg_reads: Option<u64>,
}

pub(crate) trait JpegTransport: Send + Sync {
    fn read<'a>(
        &'a self,
        image: &'a providers::sample::Sample,
        progress: Box<dyn FnMut(usize) + Send + 'a>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>, AppError>> + Send + 'a>>;
}
pub struct Resources {
    jpeg_transport: Mutex<Option<Arc<dyn JpegTransport>>>,
    navigation: Mutex<navigation::History>,
    entries: Mutex<HashMap<String, Arc<Entry>>>,
    posts: Mutex<HashMap<String, crate::core::Post>>,
    pub client: Client,
    media_client: Client,
    pub generation: watch::Sender<u64>,
    pub lists: Semaphore,
    list_requests: list_requests::ListRequests,
    pub lookup: watch::Sender<u64>,
    saved_requests: Mutex<saved::SavedRequests>,
    pub lookups: Semaphore,
    pub suggestions: providers::tags::Suggestions,
    pub parsers: Arc<Semaphore>,
    samples: Mutex<HashMap<String, providers::sample::Sample>>,
    jpegs: Mutex<HashMap<String, providers::sample::Sample>>,
    originals: Mutex<HashMap<String, providers::sample::Sample>>,
    slots: Semaphore,
    network: PreviewScheduler,
    reads: reads::SharedReads,
    cache: Mutex<PreviewCache>,
    viewer_cache: Mutex<PreviewCache>,
    disk: Mutex<Option<Arc<disk::DiskCache>>>,
    pub(crate) cache_configuration: AsyncMutex<()>,
    leases: Mutex<LeaseRegistry>,
    viewer_validation: Arc<Semaphore>,
    favorite_previews: favorites::FavoritePreviews,
    #[cfg(test)]
    read_stats: Mutex<PreviewReadStats>,
}

impl Resources {
    pub fn new() -> Result<Self, reqwest::Error> {
        let (generation, _) = watch::channel(0);
        let (lookup, _) = watch::channel(0);
        let client = providers::client()?;
        let media_client = providers::media_client()?;

        Ok(Self {
            jpeg_transport: Mutex::new(None),
            navigation: Mutex::new(navigation::History::default()),
            entries: Mutex::new(HashMap::new()),
            posts: Mutex::new(HashMap::new()),
            client,
            media_client,
            generation,
            lists: Semaphore::new(2),
            list_requests: list_requests::ListRequests::default(),
            lookup,
            saved_requests: Mutex::new(saved::SavedRequests::default()),
            lookups: Semaphore::new(1),
            suggestions: providers::tags::Suggestions::default(),
            parsers: Arc::new(Semaphore::new(4)),
            samples: Mutex::new(HashMap::new()),
            jpegs: Mutex::new(HashMap::new()),
            originals: Mutex::new(HashMap::new()),
            slots: Semaphore::new(32),
            network: PreviewScheduler::new(),
            reads: reads::SharedReads::default(),
            cache: Mutex::new(PreviewCache::new(
                PREVIEW_CACHE_BYTES,
                PREVIEW_CACHE_ENTRIES,
            )),
            viewer_cache: Mutex::new(PreviewCache::new(64 * 1024 * 1024, 8)),
            disk: Mutex::new(None),
            cache_configuration: AsyncMutex::new(()),
            leases: Mutex::new(LeaseRegistry {
                entries: HashMap::new(),
                next: 1,
            }),
            viewer_validation: Arc::new(Semaphore::new(1)),
            favorite_previews: favorites::FavoritePreviews::default(),
            #[cfg(test)]
            read_stats: Mutex::new(PreviewReadStats {
                ipc_acquire_requests: Some(0),
                ipc_release_requests: Some(0),
                ipc_priority_requests: Some(0),
                offline_svg_reads: Some(0),
                offline_jpeg_reads: Some(0),
                ..Default::default()
            }),
        })
    }
    pub fn enable_disk_cache(
        &self,
        directory: std::path::PathBuf,
        limit_gib: u32,
    ) -> Result<(), AppError> {
        let mut cache = self.disk.lock().expect("磁盘缓存状态锁");
        if cache.is_none() {
            *cache = Some(Arc::new(disk::DiskCache::start(
                directory.join("previews-v1"),
                limit_gib,
            )?));
        }
        Ok(())
    }

    pub async fn set_cache_limit_gib(&self, limit: u32) -> Result<(), AppError> {
        if let Some(cache) = self.disk_cache() {
            cache.set_limit_gib(limit).await?;
        }
        Ok(())
    }
    pub async fn disk_cache_ready(&self) -> Result<bool, AppError> {
        match self.disk_cache() {
            Some(cache) => cache.check().await.map(|()| true),
            None => Ok(false),
        }
    }

    fn disk_cache(&self) -> Option<Arc<disk::DiskCache>> {
        self.disk.lock().expect("磁盘缓存状态锁").clone()
    }
    pub(crate) fn take_disk_cache_handle(&self) -> Option<std::thread::JoinHandle<()>> {
        self.disk_cache()
            .and_then(|cache| cache.take_worker_handle())
    }
    pub(crate) fn shutdown_disk_cache(&self) {
        if let Some(cache) = self.disk_cache() {
            cache.shutdown();
        }
    }

    #[cfg(test)]
    pub fn preview_read_stats(&self) -> PreviewReadStats {
        let mut stats = self.read_stats.lock().expect("预览采样锁").clone();
        stats.viewer_sample_leases = Some(
            self.leases
                .lock()
                .expect("预览租约锁")
                .entries
                .values()
                .filter(|lease| matches!(lease.entry.source, Source::ViewerImage { .. }))
                .count() as u64,
        );
        stats.viewer_validation_active =
            Some((1 - self.viewer_validation.available_permits()) as u64);
        stats.active_leases = Some(self.leases.lock().expect("预览租约锁").entries.len() as u64);
        stats.registered_resources = Some(self.entries.lock().expect("资源表锁").len() as u64);
        let (entries, bytes) = self.cache.lock().expect("预览缓存锁").usage();
        stats.memory_cache_entries = Some(entries as u64);
        stats.memory_cache_bytes = Some(bytes as u64);
        stats.read_slots_in_use = Some((32 - self.slots.available_permits()) as u64);
        let (registered, active, members) = self.reads.usage();
        stats.shared_read_registrations = Some(registered as u64);
        stats.shared_reads_active = Some(active as u64);
        stats.shared_read_members = Some(members as u64);
        let (waiting, active) = self.network.usage();
        stats.network_waiting = Some(waiting as u64);
        stats.network_active = Some(active as u64);
        stats
    }

    pub async fn clear_preview_cache(&self) -> Result<(), AppError> {
        // 先撤销旧租约，已排队的写入随之失效；只清预览，不访问业务数据库。
        self.cancel();
        self.cache.lock().expect("预览缓存锁").clear();
        self.viewer_cache.lock().expect("高清缓存锁").clear();
        if let Some(cache) = self.disk_cache() {
            cache.clear().await?;
        }
        Ok(())
    }
    pub fn begin(&self, value: u64) -> Result<(), AppError> {
        let mut entries = self.entries.lock().expect("资源表锁");
        if value == 0 {
            return Err(AppError::cancelled());
        }
        let mut accepted = false;
        self.generation.send_if_modified(|current| {
            if value > *current {
                *current = value;
                accepted = true;
                true
            } else {
                false
            }
        });
        if !accepted {
            return Err(AppError::cancelled());
        }
        entries.clear();
        self.samples.lock().expect("高清预览元数据锁").clear();
        self.jpegs.lock().expect("JPEG元数据锁").clear();
        self.originals.lock().expect("原文件元数据锁").clear();
        self.posts.lock().expect("图片元数据锁").clear();
        self.leases.lock().expect("预览租约锁").entries.clear();
        Ok(())
    }
    pub fn current(&self, generation: u64) -> bool {
        *self.generation.borrow() == generation
    }
    /// 滚动续页只保留当前有界窗口的公开列表资源，保持在屏租约有效。
    pub fn continue_list(&self, generation: u64, tokens: &[String]) -> Result<(), AppError> {
        let mut entries = self.entries.lock().expect("资源表锁");
        if generation == 0 || !self.current(generation) || tokens.len() > 240 {
            return Err(AppError::cancelled());
        }
        let prefix = format!("{generation}-");
        if tokens.iter().any(|token| {
            !token.starts_with(&prefix)
                || !entries
                    .get(token)
                    .is_some_and(|entry| entry.generation == generation)
        }) {
            return Err(AppError::cancelled());
        }
        let keep: std::collections::HashSet<_> = tokens.iter().collect();
        entries.retain(|token, _| keep.contains(token));
        self.samples
            .lock()
            .expect("高清预览元数据锁")
            .retain(|token, _| keep.contains(token));
        self.jpegs
            .lock()
            .expect("JPEG元数据锁")
            .retain(|token, _| keep.contains(token));
        self.originals
            .lock()
            .expect("原文件元数据锁")
            .retain(|token, _| keep.contains(token));
        self.posts
            .lock()
            .expect("图片元数据锁")
            .retain(|token, _| keep.contains(token));
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .retain(|_, lease| {
                let registered_entry = lease.parent_entry.as_ref().unwrap_or(&lease.entry);
                let retained = entries
                    .values()
                    .any(|entry| Arc::ptr_eq(entry, registered_entry));
                if !retained {
                    lease.active.send_replace(false);
                }
                retained
            });
        Ok(())
    }
    pub fn cancel_list_request(&self, generation: u64) -> Result<(), AppError> {
        self.list_requests.cancel(generation)
    }
    pub fn list_request_cancelled(&self, generation: u64) -> bool {
        self.list_requests.is_cancelled(generation)
    }
    pub async fn wait_for_list_cancellation(&self, generation: u64) {
        self.list_requests.cancelled(generation).await;
    }
    pub(super) fn cancel_pending_lookup(&self) {
        self.lookup
            .send_modify(|value| *value = value.wrapping_add(1));
    }
    pub(super) fn revoke_lookup_revision(&self, revision: u64) {
        let prefix = format!("lookup-{revision}-");
        let mut entries = self.entries.lock().expect("资源表锁");
        entries.retain(|token, _| !token.starts_with(&prefix));
        self.samples
            .lock()
            .expect("高清预览元数据锁")
            .retain(|token, _| !token.starts_with(&prefix));
        self.jpegs
            .lock()
            .expect("JPEG元数据锁")
            .retain(|token, _| !token.starts_with(&prefix));
        self.originals
            .lock()
            .expect("原文件元数据锁")
            .retain(|token, _| !token.starts_with(&prefix));
        self.posts
            .lock()
            .expect("图片元数据锁")
            .retain(|token, _| !token.starts_with(&prefix));
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .retain(|token, lease| {
                if token.starts_with(&prefix) {
                    lease.active.send_replace(false);
                    false
                } else {
                    true
                }
            });
    }
    pub fn cancel_lookup(&self) {
        self.cancel_pending_lookup();
        let mut entries = self.entries.lock().expect("资源表锁");
        entries.retain(|token, _| !token.starts_with("lookup-"));
        self.samples
            .lock()
            .expect("高清预览元数据锁")
            .retain(|token, _| !token.starts_with("lookup-"));
        self.jpegs
            .lock()
            .expect("JPEG元数据锁")
            .retain(|token, _| !token.starts_with("lookup-"));
        self.originals
            .lock()
            .expect("原文件元数据锁")
            .retain(|token, _| !token.starts_with("lookup-"));
        self.posts
            .lock()
            .expect("图片元数据锁")
            .retain(|token, _| !token.starts_with("lookup-"));
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .retain(|token, lease| {
                if token.starts_with("lookup-") {
                    lease.active.send_replace(false);
                    false
                } else {
                    true
                }
            });
    }
    pub fn register_lookup(
        &self,
        generation: u64,
        revision: u64,
        mut item: providers::ParsedPost,
        offline: bool,
    ) -> Result<crate::core::Post, AppError> {
        let mut entries = self.entries.lock().expect("资源表锁");
        if generation == 0 || !self.current(generation) || *self.lookup.borrow() != revision {
            return Err(AppError::cancelled());
        }
        // 有界额外图片窗口（最多保留 24 张）：支持收藏/历史详情页内回翻，超限时按 revision 淘汰最旧条目，不替换主列表。
        let token = format!(
            "lookup-{revision}-{generation}-{}-{}",
            item.post.site.name(),
            item.post.post_id
        );
        let mut evicted: Vec<String> = Vec::new();
        if !entries.contains_key(&token) {
            let mut existing_lookups: Vec<(u64, String)> = entries
                .keys()
                .filter(|key| key.starts_with("lookup-"))
                .map(|key| {
                    let rev = key
                        .strip_prefix("lookup-")
                        .and_then(|rest| rest.split('-').next())
                        .and_then(|raw| raw.parse::<u64>().ok())
                        .unwrap_or(0);
                    (rev, key.clone())
                })
                .collect();
            if existing_lookups.len() >= MAX_LOOKUP_ENTRIES {
                existing_lookups.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                let excess = existing_lookups.len() + 1 - MAX_LOOKUP_ENTRIES;
                evicted.extend(existing_lookups.into_iter().take(excess).map(|(_, k)| k));
            }
        }
        if !evicted.is_empty() {
            let evicted_set: std::collections::HashSet<&str> =
                evicted.iter().map(String::as_str).collect();
            entries.retain(|k, _| !evicted_set.contains(k.as_str()));
            self.samples
                .lock()
                .expect("高清预览元数据锁")
                .retain(|k, _| !evicted_set.contains(k.as_str()));
            self.jpegs
                .lock()
                .expect("JPEG元数据锁")
                .retain(|k, _| !evicted_set.contains(k.as_str()));
            self.originals
                .lock()
                .expect("原文件元数据锁")
                .retain(|k, _| !evicted_set.contains(k.as_str()));
            self.posts
                .lock()
                .expect("图片元数据锁")
                .retain(|k, _| !evicted_set.contains(k.as_str()));
            self.leases
                .lock()
                .expect("预览租约锁")
                .entries
                .retain(|resource, lease| {
                    let base = resource.split('~').next().unwrap_or(resource);
                    if evicted_set.contains(base) {
                        lease.active.send_replace(false);
                        false
                    } else {
                        true
                    }
                });
        }
        if !offline {
            if let Some(image) = item.original.take() {
                self.originals
                    .lock()
                    .expect("原文件元数据锁")
                    .insert(token.clone(), image);
            }
            if let Some(jpeg) = item.jpeg.take() {
                self.jpegs
                    .lock()
                    .expect("JPEG元数据锁")
                    .insert(token.clone(), jpeg);
            }
            if let Some(sample) = item.sample.take() {
                self.samples
                    .lock()
                    .expect("高清预览元数据锁")
                    .insert(token.clone(), sample);
            }
        } else {
            self.originals
                .lock()
                .expect("原文件元数据锁")
                .remove(&token);
            self.jpegs.lock().expect("JPEG元数据锁").remove(&token);
            self.samples
                .lock()
                .expect("高清预览元数据锁")
                .remove(&token);
            for variant in &mut item.post.image_variants {
                variant.download_available = false;
            }
        }
        let source = if offline {
            Source::Offline(placeholder(item.post.post_id))
        } else {
            Source::Remote(item.preview_url)
        };
        entries.insert(
            token.clone(),
            Arc::new(Entry {
                generation,
                source,
                read_lock: AsyncMutex::new(()),
            }),
        );
        item.post.preview_token = token.clone();
        self.posts
            .lock()
            .expect("图片元数据锁")
            .insert(token, item.post.clone());
        Ok(item.post)
    }
    pub fn cancel(&self) {
        let mut entries = self.entries.lock().expect("资源表锁");
        self.generation
            .send_modify(|current| *current = current.saturating_add(1));
        entries.clear();
        self.samples.lock().expect("高清预览元数据锁").clear();
        self.jpegs.lock().expect("JPEG元数据锁").clear();
        self.originals.lock().expect("原文件元数据锁").clear();
        self.posts.lock().expect("图片元数据锁").clear();
        self.leases.lock().expect("预览租约锁").entries.clear();
    }
    pub fn acquire_preview(&self, token: &str) -> Result<String, AppError> {
        self.acquire_preview_with_priority(token, PreviewPriority::Visible)
    }
    pub async fn open_post_link(
        &self,
        token: &str,
        target: crate::platform::LinkTarget,
        rating: crate::core::Rating,
    ) -> Result<(), AppError> {
        let permit = LINK_OPEN_SLOT
            .try_acquire()
            .map_err(|_| AppError::new("browser_busy", "正在交给系统浏览器，请稍后重试"))?;
        let post = self.trusted_live_post(token)?;
        if !rating.allows(post.content_rating) {
            return Err(AppError::new("rating_hidden", "此图片不在当前分级范围内"));
        }
        let url = crate::platform::post_link(&post, target)?;
        crate::runtime::spawn_blocking(move || {
            // 即使调用方超时，系统启动器结束前也不能释放并发额度。
            let _permit = permit;
            crate::platform::open_browser(&url)
        })
        .await
        .map_err(|_| AppError::new("browser_open_failed", "系统浏览器任务未完成"))?
    }
    pub fn trusted_live_post(&self, token: &str) -> Result<crate::core::Post, AppError> {
        let post = self.trusted_post(token)?;
        let entries = self.entries.lock().expect("资源表锁");
        if !entries.get(token).is_some_and(|entry| {
            self.current(entry.generation) && matches!(entry.source, Source::Remote(_))
        }) {
            return Err(AppError::new(
                "link_unavailable",
                "离线样本不提供真实网页链接",
            ));
        }
        Ok(post)
    }
    pub fn trusted_sample(&self, token: &str) -> Result<providers::sample::Sample, AppError> {
        self.trusted_download_image(token, crate::core::image::VariantKind::Sample)
    }
    pub fn trusted_jpeg(&self, token: &str) -> Result<providers::sample::Sample, AppError> {
        self.trusted_download_image(token, crate::core::image::VariantKind::Jpeg)
    }
    pub fn trusted_original(&self, token: &str) -> Result<providers::sample::Sample, AppError> {
        self.trusted_download_image(token, crate::core::image::VariantKind::Original)
    }
    fn trusted_download_image(
        &self,
        token: &str,
        kind: crate::core::image::VariantKind,
    ) -> Result<providers::sample::Sample, AppError> {
        let post = self.trusted_live_post(token)?;
        (match kind {
            crate::core::image::VariantKind::Sample => &self.samples,
            crate::core::image::VariantKind::Jpeg => &self.jpegs,
            crate::core::image::VariantKind::Original => &self.originals,
            crate::core::image::VariantKind::Preview => return Err(AppError::cancelled()),
        })
        .lock()
        .expect("高清预览元数据锁")
        .get(token)
        .filter(|sample| post.site == sample.site && sample.post_id == post.post_id)
        .cloned()
        .ok_or_else(|| {
            AppError::new(
                match kind {
                    crate::core::image::VariantKind::Original => "original_unavailable",
                    crate::core::image::VariantKind::Jpeg => "jpeg_unavailable",
                    _ => "sample_unavailable",
                },
                "当前图片没有已验证的对应JPEG下载入口",
            )
        })
    }

    pub async fn read_sample(
        &self,
        sample: &providers::sample::Sample,
    ) -> Result<Vec<u8>, AppError> {
        self.read_sample_with_progress(sample, |_| {}).await
    }
    pub async fn read_sample_with_progress(
        &self,
        sample: &providers::sample::Sample,
        progress: impl FnMut(usize) + Send,
    ) -> Result<Vec<u8>, AppError> {
        // 与预览共用四个网络槽及后台优先级，不把大图正文放进预览缓存。
        let priority = Arc::new(Mutex::new(PreviewPriority::Prefetch));
        let _permit = self.network.acquire(sample.request_key(), priority).await?;
        self.read_image_body(sample, progress).await
    }
    pub(crate) fn has_jpeg_transport(&self) -> bool {
        self.jpeg_transport.lock().expect("JPEG传输锁").is_some()
    }
    pub async fn stream_sample(
        &self,
        sample: &providers::sample::Sample,
        progress: impl FnMut(usize) + Send,
        sink: &mut dyn providers::sample::ChunkSink,
    ) -> Result<(), AppError> {
        let priority = Arc::new(Mutex::new(PreviewPriority::Prefetch));
        let _permit = self.network.acquire(sample.request_key(), priority).await?;
        sample
            .stream_with_progress(&self.media_client, progress, sink)
            .await
    }
    pub(crate) fn set_jpeg_transport(&self, transport: Arc<dyn JpegTransport>) {
        *self.jpeg_transport.lock().expect("JPEG传输锁") = Some(transport);
    }
    async fn read_image_body(
        &self,
        image: &providers::sample::Sample,
        progress: impl FnMut(usize) + Send,
    ) -> Result<Vec<u8>, AppError> {
        let transport = self.jpeg_transport.lock().expect("JPEG传输锁").clone();
        if image.session_jpeg()
            && let Some(transport) = transport
        {
            return transport.read(image, Box::new(progress)).await;
        }
        image.read_with_progress(&self.media_client, progress).await
    }
    pub fn trusted_post(&self, token: &str) -> Result<crate::core::Post, AppError> {
        let entries = self.entries.lock().expect("资源表锁");
        let denied = || AppError::new("resource_denied", "图片标识已失效，请刷新列表后重试");
        if token.len() > 128
            || !entries
                .get(token)
                .is_some_and(|entry| self.current(entry.generation))
        {
            return Err(denied());
        }
        self.posts
            .lock()
            .expect("图片元数据锁")
            .get(token)
            .cloned()
            .ok_or_else(denied)
    }

    pub fn acquire_preview_with_priority(
        &self,
        token: &str,
        priority: PreviewPriority,
    ) -> Result<String, AppError> {
        let entries = self.entries.lock().expect("资源表锁");
        let entry = entries
            .get(token)
            .filter(|entry| self.current(entry.generation))
            .cloned()
            .ok_or_else(|| AppError::new("resource_denied", "资源标识无效或已过期"))?;
        let mut leases = self.leases.lock().expect("预览租约锁");
        if leases.entries.len() >= MAX_PREVIEW_LEASES {
            return Err(AppError::new("busy", "预览挂载数量已达上限"));
        }
        let sequence = leases.next;
        leases.next = sequence
            .checked_add(1)
            .ok_or_else(|| AppError::new("busy", "预览租约序列已耗尽"))?;
        let resource = format!("{token}~{sequence}");
        let (active, _) = watch::channel(true);
        leases.entries.insert(
            resource.clone(),
            Arc::new(Lease {
                entry,
                parent_entry: None,
                active,
                priority: Arc::new(Mutex::new(priority)),
                priority_revision: Mutex::new(0),
                failure: Mutex::new(None),
            }),
        );
        Ok(resource)
    }

    pub fn set_preview_priority(
        &self,
        resource: &str,
        priority: PreviewPriority,
        revision: u64,
    ) -> Result<(), AppError> {
        let _entries = self.entries.lock().expect("资源表锁");
        let leases = self.leases.lock().expect("预览租约锁");
        let lease = leases
            .entries
            .get(resource)
            .filter(|lease| self.current(lease.entry.generation))
            .ok_or_else(AppError::cancelled)?;
        let mut current_revision = lease.priority_revision.lock().expect("预览优先级版本锁");
        if revision <= *current_revision {
            return Ok(());
        }
        // 高清租约的前后台槽位在签发时确定，不能通过优先级更新改变。
        if matches!(lease.entry.source, Source::ViewerImage { .. }) {
            return Ok(());
        }
        *current_revision = revision;
        *lease.priority.lock().expect("预览优先级锁") = priority;
        if let Source::Remote(url) = &lease.entry.source {
            self.reads.refresh(url.as_str(), &self.network);
        }
        Ok(())
    }

    pub fn preview_failure(&self, resource: &str) -> Result<Option<PreviewFailure>, AppError> {
        let _entries = self.entries.lock().expect("资源表锁");
        let leases = self.leases.lock().expect("预览租约锁");
        let lease = leases
            .entries
            .get(resource)
            .filter(|lease| self.current(lease.entry.generation) && *lease.active.borrow())
            .ok_or_else(AppError::cancelled)?;
        let failure = *lease.failure.lock().expect("预览失败状态锁");
        Ok(failure)
    }

    pub fn release_preview(&self, resource: &str) {
        // 每次挂载拥有独立标识，迟到的卸载只能取消自己的租约。
        if let Some(lease) = self
            .leases
            .lock()
            .expect("预览租约锁")
            .entries
            .remove(resource)
        {
            lease.active.send_replace(false);
        }
    }

    pub fn lease_active(&self, resource: &str) -> bool {
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .contains_key(resource)
    }

    pub async fn read(&self, token: &str) -> Result<(Vec<u8>, &'static str), AppError> {
        self.read_shared(token)
            .await
            .map(|(body, mime)| (body.to_vec(), mime))
    }

    pub(crate) async fn read_shared(
        &self,
        token: &str,
    ) -> Result<(Arc<[u8]>, &'static str), AppError> {
        self.read_with_fetch_shared(
            token,
            |url| providers::preview(&self.client, url),
            |sample| async move { self.read_image_body(&sample, |_| {}).await },
        )
        .await
    }

    #[cfg(test)]
    pub(crate) async fn prime_viewer_fixture(
        &self,
        resource: &str,
        body: Vec<u8>,
    ) -> Result<(), AppError> {
        self.read_with_fetch(
            resource,
            |_| async { Err(AppError::contract()) },
            |_| async move { Ok(body) },
        )
        .await
        .map(|_| ())
    }

    #[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
    pub(crate) async fn prime_preview_fixture(
        &self,
        token: &str,
        body: Vec<u8>,
    ) -> Result<(), AppError> {
        let resource = self.acquire_preview(token)?;
        let result = self.read_with(&resource, |_| async move { Ok(body) }).await;
        if let Some(cache) = self.disk_cache() {
            // 夹具可用于模拟重启后的磁盘命中，释放前等待写队列完成。
            let _ = cache.check().await;
        }
        self.release_preview(&resource);
        result.map(|_| ())
    }

    #[cfg(test)]
    pub(crate) fn stop_disk_cache_fixture(&self) {
        let cache = self.disk.lock().unwrap().take().unwrap();
        Arc::try_unwrap(cache).ok().unwrap().stop();
    }

    // 测量专用：稳定URI仍须有同一代次、同一离线正文的活动租约，不允许远端资源。
    #[cfg(test)]
    pub async fn read_stable_offline_preview(
        &self,
        token: &str,
    ) -> Result<(Vec<u8>, &'static str), AppError> {
        let resource = {
            let entries = self.entries.lock().expect("资源表锁");
            let entry = entries
                .get(token)
                .filter(|entry| self.current(entry.generation))
                .ok_or_else(|| AppError::new("resource_denied", "离线测量资源不可用"))?;
            let offline = matches!(&entry.source, Source::Offline(_));
            if !offline {
                return Err(AppError::new("resource_denied", "仅供离线测量资源"));
            }
            self.leases
                .lock()
                .expect("预览租约锁")
                .entries
                .iter()
                .find(|(_, lease)| Arc::ptr_eq(entry, &lease.entry) && *lease.active.borrow())
                .map(|(resource, _)| resource.clone())
                .ok_or_else(|| AppError::new("resource_denied", "离线测量资源没有活动租约"))?
        };
        self.read(&resource).await
    }

    #[cfg(test)]
    async fn read_with<F, Fut>(
        &self,
        token: &str,
        fetch: F,
    ) -> Result<(Vec<u8>, &'static str), AppError>
    where
        F: FnOnce(Url) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, AppError>>,
    {
        self.read_with_fetch(token, fetch, |sample| async move {
            self.read_image_body(&sample, |_| {}).await
        })
        .await
    }

    #[cfg(test)]
    async fn read_with_fetch<F, Fut, G, GFuture>(
        &self,
        token: &str,
        fetch: F,
        fetch_sample: G,
    ) -> Result<(Vec<u8>, &'static str), AppError>
    where
        F: FnOnce(Url) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, AppError>>,
        G: FnOnce(providers::sample::Sample) -> GFuture,
        GFuture: std::future::Future<Output = Result<Vec<u8>, AppError>>,
    {
        self.read_with_fetch_shared(token, fetch, fetch_sample)
            .await
            .map(|(body, mime)| (body.to_vec(), mime))
    }

    async fn read_with_fetch_shared<F, Fut, G, GFuture>(
        &self,
        token: &str,
        fetch: F,
        fetch_sample: G,
    ) -> Result<(Arc<[u8]>, &'static str), AppError>
    where
        F: FnOnce(Url) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, AppError>>,
        G: FnOnce(providers::sample::Sample) -> GFuture,
        GFuture: std::future::Future<Output = Result<Vec<u8>, AppError>>,
    {
        let lease = self
            .leases
            .lock()
            .expect("资源表锁")
            .entries
            .get(token)
            .cloned()
            .ok_or_else(|| AppError::new("resource_denied", "资源标识无效或已过期"))?;
        let entry = &lease.entry;
        let mut changed = self.generation.subscribe();
        let mut released = lease.active.subscribe();
        if !self.current(entry.generation) || !*released.borrow() {
            return Err(AppError::cancelled());
        }
        let _slot = self.slots.try_acquire().map_err(|_| {
            *lease.failure.lock().expect("预览失败状态锁") = Some(PreviewFailure::Busy);
            AppError::new("busy", "预览队列已满")
        })?;
        let result = tokio::select! {
            _ = changed.changed() => Err(AppError::cancelled()),
            _ = released.changed() => Err(AppError::cancelled()),
            result = async {
                // 先登记需求，再等待原标识的锁；同标识的可见挂载也能提升共享传输。
                let shared = match &entry.source {
                    Source::Remote(url) => Some(self.reads.join(url.as_str(), lease.priority.clone(), &self.network)?),
                    Source::ViewerImage { .. } => None,
                    Source::Offline(_) => None,
                };
                let _guard = entry.read_lock.lock().await;
                let mime = match &entry.source {
                    Source::Remote(_) => "image/jpeg", Source::ViewerImage { image, .. } => image.format.mime(), Source::Offline(_) => "image/svg+xml",
                };
                let body: Arc<[u8]> = match &entry.source {
                    Source::ViewerImage { image: sample, kind } => {
                        // 只在当前有效许可内复用已校验正文；不复活旧租约。
                        let key = viewer::cache_key(sample, *kind);
                        let shared = self.reads.join(&key, lease.priority.clone(), &self.network)?;
                        let _read = shared.shared.lock.lock().await;
                        let cached = self.viewer_cache.lock().expect("高清缓存锁").get_shared(&key);
                        if let Some(body) = cached {
                            return Ok((body, mime));
                        }
                        // 磁盘命中仍完整校验声明、摘要和解码，随后回填有界内存。
                        let disk = self.disk_cache();
                        let disk_key = disk::viewer_key(&key, sample.format);
                        if let Some(disk) = &disk && let Ok(Some(body)) = disk.get(disk_key.clone()).await {
                            let validation = self.viewer_validation_permit(&lease).await?;
                            match viewer::validate_loaded(body, sample.clone(), *kind, validation).await {
                                Ok(body) => {
                                    let body: Arc<[u8]> = Arc::from(body);
                                    self.cache_viewer_shared(&lease, key, Arc::clone(&body))?;
                                    #[cfg(test)]
                                    { self.read_stats.lock().expect("预览采样锁").disk_hits += 1; }
                                    return Ok((body, mime));
                                }
                                Err(_) => { let _ = disk.remove(disk_key.clone()).await; }
                            }
                        }
                        let priority = *lease.priority.lock().expect("预览优先级锁");
                        if priority != PreviewPriority::Visible
                            && self.viewer_validation.available_permits() == 0
                        {
                            return Err(AppError::new("busy", "高清图片仍在处理，请稍后再试"));
                        }
                        let body = {
                            let _network = self.network.acquire(&key, shared.shared.priority.clone()).await?;
                            #[cfg(test)]
                            { self.read_stats.lock().expect("预览采样锁").network_attempts += 1; }
                            fetch_sample(sample.clone()).await?
                        };
                        #[cfg(test)]
                        { self.read_stats.lock().expect("预览采样锁").network_bytes += body.len() as u64; }
                        let validation = self.viewer_validation_permit(&lease).await?;
                        let body = viewer::validate_loaded(body, sample.clone(), *kind, validation).await?;
                        let body: Arc<[u8]> = Arc::from(body);
                        self.cache_viewer_shared(&lease, key, Arc::clone(&body))?;
                        if let Some(disk) = disk {
                            let validity = disk::WriteValidity {
                                generation: self.generation.subscribe(), expected: entry.generation,
                                active: lease.active.subscribe(),
                            };
                            disk.enqueue_write(disk_key, &body, validity);
                        }
                        body
                    },
                    Source::Offline(body) => {
                        #[cfg(test)]
                        { let mut stats = self.read_stats.lock().expect("预览采样锁");
                          if let Some(count) = &mut stats.offline_svg_reads { *count = count.saturating_add(1); } }
                        Arc::from(body.as_slice())
                    },
                    Source::Remote(url) => {
                        let shared = shared.as_ref().expect("远端共享读取");
                        let _read = shared.shared.lock.lock().await;
                        let cached = self.cache.lock().expect("预览缓存锁").get_shared(url.as_str());
                        if let Some(body) = cached {
                            #[cfg(test)]
                            { self.read_stats.lock().expect("预览采样锁").memory_hits += 1; }
                            return Ok((body, mime));
                        }
                        let disk = self.disk_cache();
                        if let Some(disk) = &disk && let Ok(Some(body)) = disk.get(url.to_string()).await {
                            let body: Arc<[u8]> = Arc::from(body);
                            self.cache_preview_shared(&lease, url, Arc::clone(&body))?;
                            #[cfg(test)]
                            { self.read_stats.lock().expect("预览采样锁").disk_hits += 1; }
                            return Ok((body, mime));
                        }
                        let body = {
                            let _permit = self.network.acquire(url.as_str(), shared.shared.priority.clone()).await?;
                            #[cfg(test)]
                            { self.read_stats.lock().expect("预览采样锁").network_attempts += 1; }
                            fetch(url.clone()).await?
                        };
                        #[cfg(test)]
                        { self.read_stats.lock().expect("预览采样锁").network_bytes += body.len() as u64; }
                        let body: Arc<[u8]> = Arc::from(body);
                        self.cache_preview_shared(&lease, url, Arc::clone(&body))?;
                        if let Some(disk) = disk {
                            let validity = disk::WriteValidity {
                                generation: self.generation.subscribe(), expected: entry.generation,
                                active: lease.active.subscribe(),
                            };
                            // 缓存失败不把已验证预览变成加载错误，阻塞工作仍由单线程限额。
                            disk.enqueue_write(url.to_string(), &body, validity);
                        }
                        body
                    }
                };
                Ok((body, mime))
            } => result
        };
        if !self.current(entry.generation) || !*lease.active.borrow() {
            return Err(AppError::cancelled());
        }
        // 只保留当前租约的固定分类，不存正文、URL、账号或任意错误信息。
        *lease.failure.lock().expect("预览失败状态锁") =
            result.as_ref().err().map(PreviewFailure::from_error);
        result
    }

    #[cfg(test)]
    fn cache_preview(&self, lease: &Lease, url: &Url, body: &[u8]) -> Result<(), AppError> {
        self.cache_preview_shared(lease, url, Arc::from(body))
    }

    fn cache_preview_shared(
        &self,
        lease: &Lease,
        url: &Url,
        shared: Arc<[u8]>,
    ) -> Result<(), AppError> {
        // 与 begin/cancel 共用锁，确保旧查询不会在换代后回填缓存。
        let _entries = self.entries.lock().expect("资源表锁");
        let _leases = self.leases.lock().expect("预览租约锁");
        if !self.current(lease.entry.generation) || !*lease.active.borrow() {
            return Err(AppError::cancelled());
        }
        self.cache
            .lock()
            .expect("预览缓存锁")
            .insert_shared(url.to_string(), shared);
        Ok(())
    }
}

pub fn placeholder(id: u64) -> Vec<u8> {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><rect width="320" height="180" fill="#d4e8f6"/><circle cx="240" cy="50" r="22" fill="#9cc7e7"/><path d="M0 180L100 65L180 145L235 105L320 180" fill="#7ba9c8"/><text x="14" y="26" font-family="sans-serif" font-size="14" fill="#32546b">OFFLINE · #{id}</text></svg>"##).into_bytes()
}

// 仅测量构建的自生成光栅对照；不读取本机图片或源站正文。
#[cfg(test)]
pub fn raster_placeholder(id: u64) -> Result<Vec<u8>, AppError> {
    let pixels = image::RgbImage::from_fn(320, 180, |x, y| {
        let seed = id % 127;
        image::Rgb([
            120 + ((u64::from(x) + seed) % 100) as u8,
            140 + ((u64::from(y) + seed) % 90) as u8,
            210,
        ])
    });
    let mut body = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut body, 80)
        .encode_image(&pixels)
        .map_err(|_| AppError::new("fixture_unavailable", "测量光栅生成失败"))?;
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_tokens_are_revoked_on_lookup_cancel_generation_and_application_cancel() {
        let mut body: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-api-v2.json")).unwrap();
        let id = body["posts"][0]["id"].as_u64().unwrap();
        let md5 = "0123456789abcdef0123456789abcdef";
        body["posts"][0]["md5"] = serde_json::json!(md5);
        body["posts"][0]["file_url"] = serde_json::json!(format!(
            "https://files.yande.re/image/{md5}/yande.re%20{id}%20tag.jpg"
        ));
        body["posts"][0]["file_ext"] = serde_json::json!("jpg");
        body["posts"][0]["file_size"] = serde_json::json!(100);
        let parsed = || {
            providers::parse_api_list(
                &serde_json::to_vec(&body).unwrap(),
                &crate::core::SearchSpec::new(
                    crate::core::Site::Yandere,
                    crate::core::Rating::Safe,
                    1,
                    3,
                ),
            )
            .unwrap()
            .remove(0)
        };
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let post = resources.register_lookup(1, 0, parsed(), false).unwrap();
        let image = resources.trusted_original(&post.preview_token).unwrap();
        assert_eq!(image.post_id, id);
        resources.cancel_lookup();
        assert!(resources.trusted_original(&post.preview_token).is_err());
        assert!(resources.originals.lock().unwrap().is_empty());
        let revision = *resources.lookup.borrow();
        let offline = resources
            .register_lookup(1, revision, parsed(), true)
            .unwrap();
        assert!(resources.trusted_original(&offline.preview_token).is_err());
        assert!(
            offline
                .image_variants
                .iter()
                .all(|image| !image.download_available)
        );
        resources
            .register_lookup(1, revision, parsed(), false)
            .unwrap();
        resources.begin(2).unwrap();
        assert!(resources.originals.lock().unwrap().is_empty());
        resources
            .register_lookup(2, revision, parsed(), false)
            .unwrap();
        resources
            .jpegs
            .lock()
            .unwrap()
            .insert("synthetic-jpeg".into(), image);
        resources.cancel();
        assert!(resources.originals.lock().unwrap().is_empty());
        assert!(resources.jpegs.lock().unwrap().is_empty());
    }
    #[test]
    fn jpeg_tokens_require_live_registration_and_lookup_cleanup_revokes_metadata() {
        let mut body: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-api-v2.json")).unwrap();
        let id = body["posts"][0]["id"].as_u64().unwrap();
        let p = &mut body["posts"][0];
        p["jpeg_url"] = serde_json::json!(format!(
            "https://files.yande.re/jpeg/0123456789abcdef0123456789abcdef/yande.re%20{id}%20tag.jpg"
        ));
        p["jpeg_width"] = serde_json::json!(4000);
        p["jpeg_height"] = serde_json::json!(2250);
        p["jpeg_file_size"] = serde_json::json!(2128553);
        let spec = crate::core::SearchSpec::new(
            crate::core::Site::Yandere,
            crate::core::Rating::Safe,
            1,
            3,
        );
        let parsed = || {
            providers::parse_api_list(&serde_json::to_vec(&body).unwrap(), &spec)
                .unwrap()
                .remove(0)
        };
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        let post = r.register_lookup(1, 0, parsed(), false).unwrap();
        assert_eq!(r.trusted_jpeg(&post.preview_token).unwrap().post_id, id);
        r.cancel_lookup();
        assert!(r.trusted_jpeg(&post.preview_token).is_err());
        assert!(r.jpegs.lock().unwrap().is_empty());
        let revision = *r.lookup.borrow();
        let offline = r.register_lookup(1, revision, parsed(), true).unwrap();
        assert!(offline.image_variants.iter().all(|v| !v.download_available));
        assert!(r.trusted_jpeg(&offline.preview_token).is_err());
        r.begin(2).unwrap();
        assert!(r.jpegs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn stable_offline_alias_requires_active_current_lease_and_never_reads_remote() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        r.entries.lock().unwrap().insert(
            "offline".into(),
            Arc::new(Entry {
                generation: 1,
                source: Source::Offline(placeholder(1)),
                read_lock: AsyncMutex::new(()),
            }),
        );
        assert!(r.read_stable_offline_preview("offline").await.is_err());
        let first = r.acquire_preview("offline").unwrap();
        let second = r.acquire_preview("offline").unwrap();
        assert_eq!(
            r.read_stable_offline_preview("offline").await.unwrap().0,
            placeholder(1)
        );
        r.release_preview(&first);
        assert!(r.read(&first).await.is_err()); // 原独立租约仍已失效。
        assert!(r.read_stable_offline_preview("offline").await.is_ok());
        r.release_preview(&second);
        assert!(r.read_stable_offline_preview("offline").await.is_err());
        let third = r.acquire_preview("offline").unwrap();
        r.begin(2).unwrap();
        assert!(r.read(&third).await.is_err());
        assert!(r.read_stable_offline_preview("offline").await.is_err());
        register_remote(&r, 2, "remote", preview_url());
        r.acquire_preview("remote").unwrap();
        assert!(r.read_stable_offline_preview("remote").await.is_err());
        assert_eq!(r.preview_read_stats().network_attempts, 0);
    }

    #[test]
    fn raster_fixture_is_bounded_decodable_jpeg_with_distinct_pixels() {
        let first = raster_placeholder(1).unwrap();
        let second = raster_placeholder(2).unwrap();
        assert!(first.len() < 32 * 1024);
        assert_ne!(first, second);
        assert_eq!(
            image::guess_format(&first).unwrap(),
            image::ImageFormat::Jpeg
        );
        let decoded = image::load_from_memory(&first).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (320, 180));
    }
    #[tokio::test]
    async fn preview_usage_counts_release_and_clear_without_reporting_old_unknown_as_zero() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let resource = r.acquire_preview("preview").unwrap();
        r.read_with(&resource, |_| async { Ok(vec![1, 2, 3]) })
            .await
            .unwrap();
        let stats = r.preview_read_stats();
        assert_eq!(stats.active_leases, Some(1));
        assert_eq!(stats.registered_resources, Some(1));
        assert_eq!(stats.memory_cache_entries, Some(1));
        assert_eq!(stats.memory_cache_bytes, Some(3));
        assert_eq!(stats.read_slots_in_use, Some(0));
        assert_eq!(stats.shared_read_registrations, Some(1));
        assert_eq!(stats.shared_reads_active, Some(0));
        assert_eq!(stats.shared_read_members, Some(0));
        assert_eq!(stats.network_waiting, Some(0));
        assert_eq!(stats.network_active, Some(0));
        r.release_preview(&resource);
        assert_eq!(r.preview_read_stats().active_leases, Some(0));
        r.clear_preview_cache().await.unwrap();
        let stats = r.preview_read_stats();
        assert_eq!(stats.registered_resources, Some(0));
        assert_eq!(stats.memory_cache_bytes, Some(0));
        let old: PreviewReadStats = serde_json::from_str(
            r#"{"memoryHits":0,"diskHits":0,"networkAttempts":0,"networkBytes":0}"#,
        )
        .unwrap();
        assert!(old.active_leases.is_none());
        assert!(old.memory_cache_bytes.is_none());
        assert!(old.read_slots_in_use.is_none());
        assert!(old.shared_reads_active.is_none());
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn konachan_preview_reuses_resource_leases_memory_and_reopened_disk_cache() {
        use crate::core::{Rating, SearchSpec, Site};
        let directory = disk::TestDirectory::new();
        let spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 1);
        let metadata=serde_json::to_vec(&serde_json::json!([{"id":42,"width":1920,"height":1080,"author":"synthetic","score":8,"rating":"q","tags":"landscape","preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"}])).unwrap();
        let parsed = || providers::parse_list(&metadata, &spec).unwrap().remove(0);
        let mut body = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut body)
            .encode_image(&image::RgbImage::new(300, 210))
            .unwrap();
        providers::konachan::preview::validate(&body).unwrap();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone(), 5).unwrap();
        r.begin(1).unwrap();
        let post = r.register_lookup(1, 0, parsed(), false).unwrap();
        assert_eq!(post.site, Site::Konachan);
        assert!(!post.preview_token.is_empty());
        assert!(r.trusted_jpeg(&post.preview_token).is_err());
        let lease = r.acquire_preview(&post.preview_token).unwrap();
        let fresh = body.clone();
        assert_eq!(
            r.read_with(&lease, move |_| async move { Ok(fresh) })
                .await
                .unwrap()
                .0,
            body
        );
        assert_eq!(
            r.read_with(&lease, |_| async {
                panic!("内存命中不能重复传输")
            })
            .await
            .unwrap()
            .0,
            body
        );
        // 确认排队的写入已处理，再撤销许可并重开缓存。
        r.disk_cache().unwrap().check().await.unwrap();
        r.release_preview(&lease);
        r.begin(2).unwrap();
        assert!(
            r.read_with(&lease, |_| async { panic!("旧许可不能发起请求") })
                .await
                .is_err()
        );
        r.stop_disk_cache_fixture();
        drop(r);
        let reopened = Resources::new().unwrap();
        reopened.enable_disk_cache(directory.0.clone(), 5).unwrap();
        reopened.begin(1).unwrap();
        let post = reopened.register_lookup(1, 0, parsed(), false).unwrap();
        let lease = reopened.acquire_preview(&post.preview_token).unwrap();
        assert_eq!(
            reopened
                .read_with(&lease, |_| async {
                    panic!("重建后的磁盘命中不能请求网络")
                })
                .await
                .unwrap()
                .0,
            body
        );
        assert_eq!(reopened.preview_read_stats().disk_hits, 1);
    }

    #[tokio::test]
    async fn preview_failure_is_per_lease_cleared_by_success_and_revoked_on_release() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let first = r.acquire_preview("preview").unwrap();
        let second = r.acquire_preview("preview").unwrap();
        assert!(r.preview_failure(&first).unwrap().is_none());
        assert!(
            r.read_with(&first, |_| async { Err(AppError::network()) })
                .await
                .is_err()
        );
        assert_eq!(
            r.preview_failure(&first).unwrap(),
            Some(PreviewFailure::Network)
        );
        assert!(r.preview_failure(&second).unwrap().is_none());
        r.read_with(&first, |_| async { Ok(vec![1, 2, 3]) })
            .await
            .unwrap();
        assert!(r.preview_failure(&first).unwrap().is_none());
        r.release_preview(&first);
        assert!(r.preview_failure(&first).is_err());
        assert!(r.preview_failure(&second).unwrap().is_none());
        r.begin(2).unwrap();
        assert!(r.preview_failure(&second).is_err());
        assert!(r.preview_failure("https://example.com/secret").is_err());
    }

    #[test]
    fn preview_failures_only_serialize_fixed_categories() {
        for (code, expected) in [
            ("network", "network"),
            ("preview_failed", "response"),
            ("contract", "response"),
            ("response_too_large", "response"),
            ("busy", "busy"),
            ("cancelled", "resource_denied"),
            ("resource_denied", "resource_denied"),
            ("unrecognized", "unknown"),
        ] {
            let error = AppError::new(code, "sensitive-response-body")
                .with_api_error("sensitive-api-detail");
            let value = serde_json::to_string(&PreviewFailure::from_error(&error)).unwrap();
            assert_eq!(value, format!("\"{expected}\""));
            assert!(!value.contains("sensitive"));
        }
    }

    fn lookup_post() -> providers::ParsedPost {
        providers::lookup::parse(
            include_bytes!("../fixtures/yandere-by-id.json"),
            crate::storage::FavoriteKey {
                site: crate::core::Site::Yandere,
                post_id: 1270237,
            },
            crate::core::Rating::All,
            false,
        )
        .unwrap()
    }
    #[tokio::test]
    async fn list_cancellation_preserves_lookup_preview_and_resource_generation() {
        let r = Resources::new().unwrap();
        r.begin(7).unwrap();
        let revision = *r.lookup.borrow();
        let post = r.register_lookup(7, revision, lookup_post(), true).unwrap();
        let resource = r.acquire_preview(&post.preview_token).unwrap();
        r.cancel_list_request(7).unwrap();
        assert!(r.list_request_cancelled(7));
        assert!(r.current(7));
        assert_eq!(*r.lookup.borrow(), revision);
        assert!(r.trusted_post(&post.preview_token).is_ok());
        assert!(r.read(&resource).await.is_ok());
        r.begin(8).unwrap();
        r.cancel_list_request(7).unwrap();
        assert!(r.current(8));
        assert!(!r.list_request_cancelled(8));
    }
    #[test]
    fn external_links_require_current_remote_metadata() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        let revision = *r.lookup.borrow();
        let offline = r.register_lookup(1, revision, lookup_post(), true).unwrap();
        assert!(r.trusted_live_post(&offline.preview_token).is_err());
        let remote = r
            .register_lookup(1, revision, lookup_post(), false)
            .unwrap();
        assert_eq!(
            r.trusted_live_post(&remote.preview_token).unwrap().post_id,
            1270237
        );
        assert!(
            r.trusted_live_post("https://yande.re/post/show/1270237")
                .is_err()
        );
        r.begin(2).unwrap();
        assert!(r.trusted_live_post(&remote.preview_token).is_err());
    }
    #[test]
    fn saved_lookup_has_one_slot_and_cancellation_preserves_list_resources() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "list", preview_url());
        let list = r.acquire_preview("list").unwrap();
        r.cancel_lookup();
        let revision = *r.lookup.borrow();
        let post = r.register_lookup(1, revision, lookup_post(), true).unwrap();
        let saved_lease = r.acquire_preview(&post.preview_token).unwrap();
        assert_eq!(r.entries.lock().unwrap().len(), 2);
        assert_eq!(
            r.trusted_post(&post.preview_token).unwrap().post_id,
            1270237
        );
        let old = lease(&r, &saved_lease);
        r.cancel_lookup();
        assert!(!*old.active.borrow());
        assert!(!r.leases.lock().unwrap().entries.contains_key(&saved_lease));
        assert!(r.leases.lock().unwrap().entries.contains_key(&list));
        assert!(r.trusted_post(&post.preview_token).is_err());
        assert!(r.register_lookup(1, revision, lookup_post(), true).is_err());
        let revision = *r.lookup.borrow();
        r.register_lookup(1, revision, lookup_post(), true).unwrap();
        r.register_lookup(1, revision, lookup_post(), true).unwrap();
        assert_eq!(r.entries.lock().unwrap().len(), 2);
        assert_eq!(r.posts.lock().unwrap().len(), 1);
        r.begin(2).unwrap();
        assert!(r.register_lookup(1, revision, lookup_post(), true).is_err());
    }
    #[tokio::test]
    async fn lookup_cancel_wakes_request_and_single_permit_recovers() {
        let r = Resources::new().unwrap();
        let permit = r.lookups.try_acquire().unwrap();
        assert!(r.lookups.try_acquire().is_err());
        let mut changed = r.lookup.subscribe();
        r.cancel_lookup();
        tokio::time::timeout(std::time::Duration::from_secs(1), changed.changed())
            .await
            .unwrap()
            .unwrap();
        drop(permit);
        assert!(r.lookups.try_acquire().is_ok());
    }
    async fn reserve_network(r: &Resources) -> Vec<scheduler::NetworkPermit<'_>> {
        let mut permits = Vec::new();
        for i in 0..4 {
            permits.push(
                r.network
                    .acquire(
                        &format!("reserved-{i}"),
                        Arc::new(Mutex::new(PreviewPriority::Visible)),
                    )
                    .await
                    .unwrap(),
            );
        }
        permits
    }
    #[tokio::test]
    async fn expired_or_forged_tokens_cannot_read_resources() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        r.entries.lock().unwrap().insert(
            "1/yandere/1".into(),
            Arc::new(Entry {
                generation: 1,
                source: Source::Offline(placeholder(1)),
                read_lock: AsyncMutex::new(()),
            }),
        );
        let resource = r.acquire_preview("1/yandere/1").unwrap();
        assert!(r.read("../../etc/passwd").await.is_err());
        assert!(r.read(&resource).await.is_ok());
        r.begin(2).unwrap();
        assert!(r.read(&resource).await.is_err());
        assert!(r.begin(1).is_err());
    }
    #[tokio::test]
    async fn scrolling_retains_visible_leases_and_revokes_evicted_resources() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        for id in 1..=3 {
            r.entries.lock().unwrap().insert(
                format!("1-yandere-{id}"),
                Arc::new(Entry {
                    generation: 1,
                    source: Source::Offline(placeholder(id)),
                    read_lock: AsyncMutex::new(()),
                }),
            );
        }
        let retained = r.acquire_preview("1-yandere-2").unwrap();
        let evicted = r.acquire_preview("1-yandere-1").unwrap();
        r.continue_list(1, &["1-yandere-2".into(), "1-yandere-3".into()])
            .unwrap();
        assert!(r.read(&retained).await.is_ok());
        assert!(r.read(&evicted).await.is_err());
        assert!(r.acquire_preview("1-yandere-1").is_err());
        assert_eq!(r.entries.lock().unwrap().len(), 2);
        r.begin(2).unwrap();
        assert!(r.read(&retained).await.is_err());
        assert!(r.continue_list(1, &[]).is_err());
    }
    #[test]
    fn scrolling_rejects_forged_and_oversized_windows_without_mutation() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        assert!(r.continue_list(1, &["1-yandere-999".into()]).is_err());
        assert!(r.continue_list(1, &vec![String::new(); 241]).is_err());
        assert!(r.current(1));
    }
    #[tokio::test]
    async fn changing_query_cancels_waiting_read_and_releases_slot() {
        let r = Arc::new(Resources::new().unwrap());
        r.begin(1).unwrap();
        let entry = Arc::new(Entry {
            generation: 1,
            source: Source::Offline(placeholder(1)),
            read_lock: AsyncMutex::new(()),
        });
        let cache_guard = entry.read_lock.lock().await;
        r.entries
            .lock()
            .unwrap()
            .insert("1/yandere/1".into(), entry.clone());
        let reader = r.clone();
        let resource = r.acquire_preview("1/yandere/1").unwrap();
        let task = tokio::spawn(async move { reader.read(&resource).await });
        tokio::task::yield_now().await;
        assert_eq!(r.preview_read_stats().read_slots_in_use, Some(1));
        r.begin(2).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert_eq!(r.slots.available_permits(), 32);
        assert_eq!(r.preview_read_stats().read_slots_in_use, Some(0));
        drop(cache_guard);
    }
    fn preview_url() -> Url {
        providers::validate_preview(
            crate::core::Site::Yandere,
            "https://assets.yande.re/data/preview/test.jpg",
        )
        .unwrap()
    }

    fn register_remote(r: &Resources, generation: u64, token: &str, url: Url) {
        r.entries.lock().unwrap().insert(
            token.into(),
            Arc::new(Entry {
                generation,
                source: Source::Remote(url),
                read_lock: AsyncMutex::new(()),
            }),
        );
    }

    fn lease(r: &Resources, resource: &str) -> Arc<Lease> {
        r.leases
            .lock()
            .unwrap()
            .entries
            .get(resource)
            .unwrap()
            .clone()
    }

    #[tokio::test]
    async fn cached_preview_survives_query_change_without_network_or_old_token_access() {
        let r = Resources::new().unwrap();
        let url = preview_url();
        let body = vec![0xff, 0xd8, 0xff, 1];
        r.begin(1).unwrap();
        register_remote(&r, 1, "old", url.clone());
        let old = r.acquire_preview("old").unwrap();
        r.cache_preview(&lease(&r, &old), &url, &body).unwrap();
        r.begin(2).unwrap();
        register_remote(&r, 2, "new", url.clone());
        let new = r.acquire_preview("new").unwrap();
        // 占满网络额度，证明命中无需排队或联网。
        let _network = reserve_network(&r).await;
        let (result, mime) = tokio::time::timeout(std::time::Duration::from_secs(1), r.read(&new))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, body);
        assert_eq!(mime, "image/jpeg");
        assert_eq!(r.read(&old).await.unwrap_err().code, "resource_denied");
        // 缓存 URL 不是可以直接使用的受控资源标识。
        assert_eq!(
            r.read(url.as_str()).await.unwrap_err().code,
            "resource_denied"
        );
        r.cancel();
        assert_eq!(r.read(&new).await.unwrap_err().code, "resource_denied");
    }

    #[test]
    fn cancelled_query_cannot_publish_or_replace_cached_preview() {
        let r = Resources::new().unwrap();
        let url = preview_url();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", url.clone());
        let old = lease(&r, &r.acquire_preview("preview").unwrap());
        r.cache_preview(&old, &url, &[1]).unwrap();
        r.begin(2).unwrap();
        assert_eq!(
            r.cache_preview(&old, &url, &[2]).unwrap_err().code,
            "cancelled"
        );
        assert_eq!(r.cache.lock().unwrap().get(url.as_str()), Some(vec![1]));
        register_remote(&r, 2, "preview", url.clone());
        let new = lease(&r, &r.acquire_preview("preview").unwrap());
        r.cancel();
        assert_eq!(
            r.cache_preview(&new, &url, &[3]).unwrap_err().code,
            "cancelled"
        );
    }

    #[test]
    fn trusted_metadata_requires_current_registered_resource_and_is_cleared() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        register_remote(&resources, 1, "trusted", preview_url());
        let post = crate::core::Post {
            site: crate::core::Site::Yandere,
            post_id: 42,
            width: 1920,
            height: 1080,
            uploader: "作者".into(),
            content_rating: crate::core::ContentRating::Safe,
            aggregate_score: 1,
            tags: vec!["tattoo".into()],
            preview_token: "trusted".into(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: Vec::new(),
        };
        resources
            .posts
            .lock()
            .unwrap()
            .insert("trusted".into(), post);
        assert_eq!(resources.trusted_post("trusted").unwrap().post_id, 42);
        assert!(resources.trusted_post("https://other").is_err());
        assert!(resources.trusted_post(&"x".repeat(129)).is_err());
        resources.begin(2).unwrap();
        assert!(resources.trusted_post("trusted").is_err());
        assert!(resources.posts.lock().unwrap().is_empty());
        register_remote(&resources, 2, "empty", preview_url());
        assert!(resources.trusted_post("empty").is_err());
        resources.cancel();
        assert!(resources.posts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn concurrent_cached_reads_return_independent_response_bodies() {
        let r = Resources::new().unwrap();
        let url = preview_url();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", url.clone());
        let resource = r.acquire_preview("preview").unwrap();
        r.cache_preview(&lease(&r, &resource), &url, &[1, 2, 3])
            .unwrap();
        let (a, b) = tokio::join!(r.read(&resource), r.read(&resource));
        let mut a = a.unwrap().0;
        a[0] = 9;
        assert_eq!(b.unwrap().0, vec![1, 2, 3]);
        assert_eq!(
            r.cache.lock().unwrap().get(url.as_str()),
            Some(vec![1, 2, 3])
        );
        assert_eq!(r.slots.available_permits(), 32);
    }
    #[tokio::test]
    async fn preview_backpressure_rejects_unbounded_queue() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let resource = r.acquire_preview("preview").unwrap();
        let permits = r.slots.acquire_many(32).await.unwrap();
        assert_eq!(r.read(&resource).await.unwrap_err().code, "busy");
        assert_eq!(
            r.preview_failure(&resource).unwrap(),
            Some(PreviewFailure::Busy)
        );
        drop(permits);
        assert_eq!(r.slots.available_permits(), 32);
    }

    #[tokio::test]
    async fn late_release_cannot_cancel_another_mount_and_released_lease_cannot_cache() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        let url = preview_url();
        register_remote(&r, 1, "preview", url.clone());
        let first = r.acquire_preview("preview").unwrap();
        let first_lease = lease(&r, &first);
        let second = r.acquire_preview("preview").unwrap();
        r.release_preview(&first);
        r.release_preview(&first);
        assert_eq!(
            r.cache_preview(&first_lease, &url, &[1]).unwrap_err().code,
            "cancelled"
        );
        r.cache_preview(&lease(&r, &second), &url, &[2]).unwrap();
        assert_eq!(r.read(&first).await.unwrap_err().code, "resource_denied");
        assert_eq!(r.read(&second).await.unwrap().0, vec![2]);
        r.release_preview(&second);
        assert!(r.leases.lock().unwrap().entries.is_empty());
    }

    #[test]
    fn lease_registry_is_bounded_and_query_change_clears_it() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        assert_eq!(
            r.acquire_preview("forged").unwrap_err().code,
            "resource_denied"
        );
        let mut resources = Vec::new();
        for _ in 0..MAX_PREVIEW_LEASES {
            resources.push(r.acquire_preview("preview").unwrap());
        }
        assert_eq!(r.acquire_preview("preview").unwrap_err().code, "busy");
        r.release_preview(&resources[0]);
        assert!(r.acquire_preview("preview").is_ok());
        r.begin(2).unwrap();
        assert!(r.leases.lock().unwrap().entries.is_empty());
        assert_eq!(
            r.acquire_preview("preview").unwrap_err().code,
            "resource_denied"
        );
    }

    async fn wait_for_slots(r: &Resources, expected: usize) {
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while r.slots.available_permits() != expected {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn release_cancels_read_lock_wait_without_affecting_another_lease() {
        let r = Arc::new(Resources::new().unwrap());
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let first = r.acquire_preview("preview").unwrap();
        let second = r.acquire_preview("preview").unwrap();
        let entry = lease(&r, &first).entry.clone();
        let guard = entry.read_lock.lock().await;
        let reader = r.clone();
        let resource = first.clone();
        let task = tokio::spawn(async move { reader.read(&resource).await });
        wait_for_slots(&r, 31).await;
        r.release_preview(&first);
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(*lease(&r, &second).active.borrow());
        assert_eq!(r.slots.available_permits(), 32);
        drop(guard);
    }

    #[tokio::test]
    async fn release_cancels_network_slot_wait() {
        let r = Arc::new(Resources::new().unwrap());
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let resource = r.acquire_preview("preview").unwrap();
        let held = reserve_network(&r).await;
        let reader = r.clone();
        let token = resource.clone();
        let task = tokio::spawn(async move {
            reader
                .read_with(&token, |_| async { panic!("取消前不应发起传输") })
                .await
        });
        wait_for_slots(&r, 31).await;
        r.release_preview(&resource);
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert_eq!(r.slots.available_permits(), 32);
        drop(held);
        assert_eq!(r.network.available_permits(), 4);
    }

    #[tokio::test]
    async fn release_drops_active_transfer_and_leaves_cache_empty() {
        let r = Arc::new(Resources::new().unwrap());
        r.begin(1).unwrap();
        let url = preview_url();
        register_remote(&r, 1, "preview", url.clone());
        let resource = r.acquire_preview("preview").unwrap();
        let (started, ready) = tokio::sync::oneshot::channel();
        let (dropped, was_dropped) = tokio::sync::oneshot::channel::<()>();
        let reader = r.clone();
        let token = resource.clone();
        let task = tokio::spawn(async move {
            reader
                .read_with(&token, |_| async move {
                    let _until_cancel = dropped;
                    started.send(()).unwrap();
                    std::future::pending::<Result<Vec<u8>, AppError>>().await
                })
                .await
        });
        ready.await.unwrap();
        assert_eq!(r.network.available_permits(), 3);
        r.release_preview(&resource);
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(was_dropped.await.is_err());
        assert_eq!(r.slots.available_permits(), 32);
        assert_eq!(r.network.available_permits(), 4);
        assert_eq!(r.cache.lock().unwrap().get(url.as_str()), None);
    }

    #[tokio::test]
    async fn separate_leases_share_one_successful_transfer() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let first = r.acquire_preview("preview").unwrap();
        let second = r.acquire_preview("preview").unwrap();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fetch = |_| async {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            tokio::task::yield_now().await;
            Ok(vec![1, 2, 3])
        };
        let (a, b) = tokio::join!(r.read_with(&first, fetch), r.read_with(&second, fetch));
        assert_eq!(a.unwrap().0, vec![1, 2, 3]);
        assert_eq!(b.unwrap().0, vec![1, 2, 3]);
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    fn poll_read<F: std::future::Future>(
        future: std::pin::Pin<&mut F>,
    ) -> std::task::Poll<F::Output> {
        future.poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    }

    #[tokio::test]
    async fn distinct_tokens_for_same_url_share_transfer_and_independent_bodies() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        register_remote(&r, 1, "second", preview_url());
        let first = r.acquire_preview("first").unwrap();
        let second = r.acquire_preview("second").unwrap();
        let (finish, wait) = tokio::sync::oneshot::channel();
        let mut leader = Box::pin(r.read_with(&first, |_| async {
            wait.await.unwrap();
            Ok(vec![1, 2, 3])
        }));
        let mut follower = Box::pin(r.read_with(&second, |_| async {
            panic!("相同 URL 不应重复传输")
        }));
        assert!(poll_read(leader.as_mut()).is_pending());
        assert!(poll_read(follower.as_mut()).is_pending());
        assert_eq!(r.network.available_permits(), 3);
        finish.send(()).unwrap();
        let mut a = leader.await.unwrap().0;
        let b = follower.await.unwrap().0;
        a[0] = 9;
        assert_eq!(b, vec![1, 2, 3]);
        assert_eq!(r.network.available_permits(), 4);
        assert_eq!(r.slots.available_permits(), 32);
    }

    #[tokio::test]
    async fn cancelling_shared_transfer_owner_allows_surviving_token_to_retry() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        register_remote(&r, 1, "second", preview_url());
        let first = r.acquire_preview("first").unwrap();
        let second = r.acquire_preview("second").unwrap();
        let mut leader = Box::pin(r.read_with(&first, |_| std::future::pending()));
        let mut follower = Box::pin(r.read_with(&second, |_| async { Ok(vec![4]) }));
        assert!(poll_read(leader.as_mut()).is_pending());
        assert!(poll_read(follower.as_mut()).is_pending());
        r.release_preview(&first);
        assert_eq!(leader.await.unwrap_err().code, "cancelled");
        assert_eq!(follower.await.unwrap().0, vec![4]);
        assert_eq!(r.network.available_permits(), 4);
        assert_eq!(r.slots.available_permits(), 32);
    }

    #[tokio::test]
    async fn cancelling_shared_waiter_preserves_owner_and_failed_owner_does_not_cache() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        register_remote(&r, 1, "second", preview_url());
        let first = r.acquire_preview("first").unwrap();
        let second = r.acquire_preview("second").unwrap();
        let (finish, wait) = tokio::sync::oneshot::channel();
        let mut leader = Box::pin(r.read_with(&first, |_| async {
            wait.await.unwrap();
            Err(AppError::network())
        }));
        let mut follower = Box::pin(r.read_with(&second, |_| async {
            panic!("取消的等待者不应传输")
        }));
        assert!(poll_read(leader.as_mut()).is_pending());
        assert!(poll_read(follower.as_mut()).is_pending());
        r.release_preview(&second);
        assert_eq!(follower.await.unwrap_err().code, "cancelled");
        assert_eq!(r.network.available_permits(), 3);
        finish.send(()).unwrap();
        assert_eq!(leader.await.unwrap_err().code, "network");
        assert_eq!(r.cache.lock().unwrap().get(preview_url().as_str()), None);
        assert_eq!(
            r.read_with(&first, |_| async { Ok(vec![7]) })
                .await
                .unwrap()
                .0,
            vec![7]
        );
        assert_eq!(r.network.available_permits(), 4);
    }

    #[tokio::test]
    async fn shared_visible_waiter_promotes_queued_prefetch_without_second_transfer() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        register_remote(&r, 1, "second", preview_url());
        let first = r
            .acquire_preview_with_priority("first", PreviewPriority::Prefetch)
            .unwrap();
        let second = r
            .acquire_preview_with_priority("second", PreviewPriority::Prefetch)
            .unwrap();
        // 一个预取占用后，另一预取须排队；可见等待者应提升同 URL 的原请求。
        let held = r
            .network
            .acquire("other", Arc::new(Mutex::new(PreviewPriority::Prefetch)))
            .await
            .unwrap();
        let mut leader = Box::pin(r.read_with(&first, |_| async { Ok(vec![8]) }));
        let mut follower = Box::pin(r.read_with(&second, |_| async {
            panic!("共享请求不应重复下载")
        }));
        assert!(poll_read(leader.as_mut()).is_pending());
        assert!(poll_read(follower.as_mut()).is_pending());
        r.set_preview_priority(&second, PreviewPriority::Visible, 1)
            .unwrap();
        assert_eq!(leader.await.unwrap().0, vec![8]);
        assert_eq!(follower.await.unwrap().0, vec![8]);
        drop(held);
        assert_eq!(r.network.available_permits(), 4);
    }

    #[tokio::test]
    async fn different_urls_can_transfer_concurrently_and_query_change_cancels_both() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        let other = providers::validate_preview(
            crate::core::Site::Yandere,
            "https://assets.yande.re/data/preview/other.jpg",
        )
        .unwrap();
        register_remote(&r, 1, "second", other);
        let first = r.acquire_preview("first").unwrap();
        let second = r.acquire_preview("second").unwrap();
        let mut a = Box::pin(r.read_with(&first, |_| std::future::pending()));
        let mut b = Box::pin(r.read_with(&second, |_| std::future::pending()));
        assert!(poll_read(a.as_mut()).is_pending());
        assert!(poll_read(b.as_mut()).is_pending());
        assert_eq!(r.network.available_permits(), 2);
        r.begin(2).unwrap();
        assert_eq!(a.await.unwrap_err().code, "cancelled");
        assert_eq!(b.await.unwrap_err().code, "cancelled");
        assert_eq!(r.network.available_permits(), 4);
        assert_eq!(r.slots.available_permits(), 32);
    }

    #[tokio::test]
    async fn cancelling_only_visible_waiter_demotes_pending_shared_request() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        // 两个挂载也覆盖同标识等待锁时的需求聚合。
        let first = r
            .acquire_preview_with_priority("preview", PreviewPriority::Prefetch)
            .unwrap();
        let second = r.acquire_preview("preview").unwrap();
        let held_prefetch = r
            .network
            .acquire(
                "held-prefetch",
                Arc::new(Mutex::new(PreviewPriority::Prefetch)),
            )
            .await
            .unwrap();
        let mut held_visible = Vec::new();
        for i in 0..3 {
            held_visible.push(
                r.network
                    .acquire(
                        &format!("held-visible-{i}"),
                        Arc::new(Mutex::new(PreviewPriority::Visible)),
                    )
                    .await
                    .unwrap(),
            );
        }
        let mut leader = Box::pin(r.read_with(&first, |_| async { Ok(vec![1]) }));
        let mut follower = Box::pin(r.read_with(&second, |_| async {
            panic!("取消的等待者不应传输")
        }));
        assert!(poll_read(leader.as_mut()).is_pending());
        assert!(poll_read(follower.as_mut()).is_pending());
        r.release_preview(&second);
        assert_eq!(follower.await.unwrap_err().code, "cancelled");
        drop(held_visible.pop());
        assert!(poll_read(leader.as_mut()).is_pending());
        assert_eq!(r.network.available_permits(), 1);
        r.set_preview_priority(&first, PreviewPriority::Visible, 1)
            .unwrap();
        assert_eq!(leader.await.unwrap().0, vec![1]);
        drop(held_visible);
        drop(held_prefetch);
        assert_eq!(r.network.available_permits(), 4);
    }

    #[tokio::test]
    async fn shared_failure_allows_waiting_token_to_fetch_without_caching_error() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        register_remote(&r, 1, "second", preview_url());
        let first = r.acquire_preview("first").unwrap();
        let second = r.acquire_preview("second").unwrap();
        let (finish, wait) = tokio::sync::oneshot::channel();
        let mut leader = Box::pin(r.read_with(&first, |_| async {
            wait.await.unwrap();
            Err(AppError::network())
        }));
        let mut follower = Box::pin(r.read_with(&second, |_| async { Ok(vec![9]) }));
        assert!(poll_read(leader.as_mut()).is_pending());
        assert!(poll_read(follower.as_mut()).is_pending());
        finish.send(()).unwrap();
        assert_eq!(leader.await.unwrap_err().code, "network");
        assert_eq!(r.cache.lock().unwrap().get(preview_url().as_str()), None);
        assert_eq!(follower.await.unwrap().0, vec![9]);
        assert_eq!(
            r.cache.lock().unwrap().get(preview_url().as_str()),
            Some(vec![9])
        );
        assert_eq!(r.slots.available_permits(), 32);
        assert_eq!(r.network.available_permits(), 4);
    }

    #[tokio::test]
    async fn failed_transfer_is_not_cached_and_next_mount_can_retry() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        let url = preview_url();
        register_remote(&r, 1, "preview", url.clone());
        let first = r.acquire_preview("preview").unwrap();
        assert_eq!(
            r.read_with(&first, |_| async { Err(AppError::network()) })
                .await
                .unwrap_err()
                .code,
            "network"
        );
        assert_eq!(r.cache.lock().unwrap().get(url.as_str()), None);
        r.release_preview(&first);
        let second = r.acquire_preview("preview").unwrap();
        assert_eq!(
            r.read_with(&second, |_| async { Ok(vec![1]) })
                .await
                .unwrap()
                .0,
            vec![1]
        );
    }

    #[test]
    fn stale_priority_updates_do_not_override_current_window_or_revive_released_leases() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let resource = r
            .acquire_preview_with_priority("preview", PreviewPriority::Prefetch)
            .unwrap();
        r.set_preview_priority(&resource, PreviewPriority::Visible, 2)
            .unwrap();
        r.set_preview_priority(&resource, PreviewPriority::Prefetch, 1)
            .unwrap();
        assert_eq!(
            *lease(&r, &resource).priority.lock().unwrap(),
            PreviewPriority::Visible
        );
        r.release_preview(&resource);
        assert_eq!(
            r.set_preview_priority(&resource, PreviewPriority::Prefetch, 3)
                .unwrap_err()
                .code,
            "cancelled"
        );
    }

    #[tokio::test]
    async fn disk_body_is_reused_after_resource_restart_without_network_access() {
        let directory = disk::TestDirectory::new();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone(), 5).unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "first", preview_url());
        let resource = r.acquire_preview("first").unwrap();
        let body = vec![0xff, 0xd8, 0xff, 1];
        assert_eq!(
            r.read_with(&resource, |_| async { Ok(body.clone()) })
                .await
                .unwrap()
                .0,
            body
        );
        assert_eq!(r.preview_read_stats().network_attempts, 1);
        assert_eq!(r.preview_read_stats().network_bytes, body.len() as u64);
        let memory = r.acquire_preview("first").unwrap();
        r.read_with(&memory, |_| async { panic!("内存命中不应联网") })
            .await
            .unwrap();
        let stats = r.preview_read_stats();
        assert_eq!(
            (stats.memory_hits, stats.disk_hits, stats.network_attempts),
            (1, 0, 1)
        );
        r.stop_disk_cache_fixture();
        let fresh = Resources::new().unwrap();
        fresh.enable_disk_cache(directory.0.clone(), 5).unwrap();
        fresh.begin(1).unwrap();
        register_remote(&fresh, 1, "second", preview_url());
        let resource = fresh.acquire_preview("second").unwrap();
        let held = reserve_network(&fresh).await;
        assert_eq!(
            fresh
                .read_with(&resource, |_| async {
                    panic!("重启后磁盘命中不应联网")
                })
                .await
                .unwrap()
                .0,
            body
        );
        let stats = fresh.preview_read_stats();
        assert_eq!(
            (
                stats.memory_hits,
                stats.disk_hits,
                stats.network_attempts,
                stats.network_bytes
            ),
            (0, 1, 0, 0)
        );
        drop(held);
        fresh.stop_disk_cache_fixture();
    }

    #[tokio::test]
    async fn failed_fetch_counts_attempt_but_not_bytes_or_cache_hit() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "failed", preview_url());
        let resource = r.acquire_preview("failed").unwrap();
        assert!(
            r.read_with(&resource, |_| async {
                Err(AppError::new("network", "测试失败"))
            })
            .await
            .is_err()
        );
        let stats = r.preview_read_stats();
        assert_eq!(
            (
                stats.memory_hits,
                stats.disk_hits,
                stats.network_attempts,
                stats.network_bytes
            ),
            (0, 0, 1, 0)
        );
    }

    #[tokio::test]
    async fn unavailable_disk_preserves_existing_files_and_falls_back_to_verified_fetch() {
        let directory = disk::TestDirectory::new();
        std::fs::write(directory.0.join("previews-v1"), b"keep").unwrap();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone(), 5).unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let resource = r.acquire_preview("preview").unwrap();
        assert_eq!(
            r.read_with(&resource, |_| async { Ok(vec![0xff, 0xd8, 0xff, 9]) })
                .await
                .unwrap()
                .0,
            vec![0xff, 0xd8, 0xff, 9]
        );
        assert!(r.clear_preview_cache().await.is_err());
        assert_eq!(
            std::fs::read(directory.0.join("previews-v1")).unwrap(),
            b"keep"
        );
        r.stop_disk_cache_fixture();
    }

    #[tokio::test]
    async fn clearing_preview_cache_revokes_old_reads_and_requires_new_fetch() {
        let directory = disk::TestDirectory::new();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone(), 5).unwrap();
        r.begin(1).unwrap();
        register_remote(&r, 1, "preview", preview_url());
        let resource = r.acquire_preview("preview").unwrap();
        r.read_with(&resource, |_| async { Ok(vec![0xff, 0xd8, 0xff, 1]) })
            .await
            .unwrap();
        let mut changed = preview_url();
        changed.set_path("/data/preview/other.jpg");
        register_remote(&r, 1, "pending", changed);
        let pending = r.acquire_preview("pending").unwrap();
        let (started, ready) = tokio::sync::oneshot::channel();
        let clearing = async {
            ready.await.unwrap();
            r.clear_preview_cache().await.unwrap();
        };
        let reading = r.read_with(&pending, |_| async {
            started.send(()).unwrap();
            std::future::pending().await
        });
        let (result, _) = tokio::join!(reading, clearing);
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert_eq!(r.read(&resource).await.unwrap_err().code, "resource_denied");
        assert_eq!(r.cache.lock().unwrap().get(preview_url().as_str()), None);
        assert_eq!(
            r.disk_cache()
                .unwrap()
                .get(preview_url().to_string())
                .await
                .unwrap(),
            None
        );
        r.begin(3).unwrap();
        register_remote(&r, 3, "new", preview_url());
        let resource = r.acquire_preview("new").unwrap();
        assert_eq!(
            r.read_with(&resource, |_| async { Ok(vec![0xff, 0xd8, 0xff, 2]) })
                .await
                .unwrap()
                .0,
            vec![0xff, 0xd8, 0xff, 2]
        );
        assert_eq!(r.slots.available_permits(), 32);
        assert_eq!(r.network.available_permits(), 4);
        r.stop_disk_cache_fixture();
    }
}
