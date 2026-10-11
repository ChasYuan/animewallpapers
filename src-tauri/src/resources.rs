use crate::{core::AppError, providers};
use reqwest::{Client, Url};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::{Mutex as AsyncMutex, Semaphore, watch};
mod cache;
mod disk;
mod reads;
mod scheduler;
use cache::{PREVIEW_CACHE_BYTES, PREVIEW_CACHE_ENTRIES, PreviewCache};
pub use scheduler::PreviewPriority;
use scheduler::PreviewScheduler;

pub enum Source {
    Remote(Url),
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
    active: watch::Sender<bool>,
    priority: Arc<Mutex<PreviewPriority>>,
    priority_revision: Mutex<u64>,
}
struct LeaseRegistry {
    entries: HashMap<String, Arc<Lease>>,
    next: u64,
}
const MAX_PREVIEW_LEASES: usize = 256;
pub struct Resources {
    pub entries: Mutex<HashMap<String, Arc<Entry>>>,
    pub client: Client,
    pub generation: watch::Sender<u64>,
    pub lists: Semaphore,
    pub parsers: Arc<Semaphore>,
    slots: Semaphore,
    network: PreviewScheduler,
    reads: reads::SharedReads,
    cache: Mutex<PreviewCache>,
    disk: Mutex<Option<Arc<disk::DiskCache>>>,
    leases: Mutex<LeaseRegistry>,
}

impl Resources {
    pub fn new() -> Result<Self, reqwest::Error> {
        let (generation, _) = watch::channel(0);
        Ok(Self {
            entries: Mutex::new(HashMap::new()),
            client: providers::client()?,
            generation,
            lists: Semaphore::new(2),
            parsers: Arc::new(Semaphore::new(2)),
            slots: Semaphore::new(32),
            network: PreviewScheduler::new(),
            reads: reads::SharedReads::default(),
            cache: Mutex::new(PreviewCache::new(
                PREVIEW_CACHE_BYTES,
                PREVIEW_CACHE_ENTRIES,
            )),
            disk: Mutex::new(None),
            leases: Mutex::new(LeaseRegistry {
                entries: HashMap::new(),
                next: 1,
            }),
        })
    }
    pub fn enable_disk_cache(&self, directory: std::path::PathBuf) -> Result<(), AppError> {
        let mut cache = self.disk.lock().expect("磁盘缓存状态锁");
        if cache.is_none() {
            *cache = Some(Arc::new(disk::DiskCache::start(
                directory.join("previews-v1"),
            )?));
        }
        Ok(())
    }

    fn disk_cache(&self) -> Option<Arc<disk::DiskCache>> {
        self.disk.lock().expect("磁盘缓存状态锁").clone()
    }

    pub async fn clear_preview_cache(&self) -> Result<(), AppError> {
        // 先撤销旧租约，已排队的写入随之失效；只清预览，不访问业务数据库。
        self.cancel();
        self.cache.lock().expect("预览缓存锁").clear();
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
        self.leases.lock().expect("预览租约锁").entries.clear();
        Ok(())
    }
    pub fn current(&self, generation: u64) -> bool {
        *self.generation.borrow() == generation
    }
    pub fn cancel(&self) {
        let mut entries = self.entries.lock().expect("资源表锁");
        self.generation
            .send_modify(|current| *current = current.saturating_add(1));
        entries.clear();
        self.leases.lock().expect("预览租约锁").entries.clear();
    }
    pub fn acquire_preview(&self, token: &str) -> Result<String, AppError> {
        self.acquire_preview_with_priority(token, PreviewPriority::Visible)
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
                active,
                priority: Arc::new(Mutex::new(priority)),
                priority_revision: Mutex::new(0),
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
        *current_revision = revision;
        *lease.priority.lock().expect("预览优先级锁") = priority;
        if let Source::Remote(url) = &lease.entry.source {
            self.reads.refresh(url.as_str(), &self.network);
        }
        Ok(())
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

    #[cfg(feature = "smoke-test")]
    pub fn lease_active(&self, resource: &str) -> bool {
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .contains_key(resource)
    }

    #[cfg(feature = "smoke-test")]
    pub fn lease_priority(&self, resource: &str) -> Option<PreviewPriority> {
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .get(resource)
            .map(|lease| *lease.priority.lock().expect("预览优先级锁"))
    }

    pub async fn read(&self, token: &str) -> Result<(Vec<u8>, &'static str), AppError> {
        self.read_with(token, |url| providers::preview(&self.client, url))
            .await
    }

    async fn read_with<F, Fut>(
        &self,
        token: &str,
        fetch: F,
    ) -> Result<(Vec<u8>, &'static str), AppError>
    where
        F: FnOnce(Url) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, AppError>>,
    {
        let _slot = self
            .slots
            .try_acquire()
            .map_err(|_| AppError::new("busy", "预览队列已满"))?;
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
        let result = tokio::select! {
            _ = changed.changed() => Err(AppError::cancelled()),
            _ = released.changed() => Err(AppError::cancelled()),
            result = async {
                // 先登记需求，再等待原标识的锁；同标识的可见挂载也能提升共享传输。
                let shared = match &entry.source {
                    Source::Remote(url) => Some(self.reads.join(url.as_str(), lease.priority.clone(), &self.network)?),
                    Source::Offline(_) => None,
                };
                let _guard = entry.read_lock.lock().await;
                let mime = match &entry.source { Source::Remote(_) => "image/jpeg", Source::Offline(_) => "image/svg+xml" };
                let body = match &entry.source {
                    Source::Offline(body) => body.clone(),
                    Source::Remote(url) => {
                        let shared = shared.as_ref().expect("远端共享读取");
                        let _read = shared.shared.lock.lock().await;
                        let cached = self.cache.lock().expect("预览缓存锁").get(url.as_str());
                        if let Some(body) = cached { return Ok((body, mime)); }
                        let disk = self.disk_cache();
                        if let Some(disk) = &disk && let Ok(Some(body)) = disk.get(url.to_string()).await {
                            self.cache_preview(&lease, url, &body)?;
                            return Ok((body, mime));
                        }
                        let body = {
                            let _permit = self.network.acquire(url.as_str(), shared.shared.priority.clone()).await?;
                            fetch(url.clone()).await?
                        };
                        self.cache_preview(&lease, url, &body)?;
                        if let Some(disk) = disk {
                            let validity = disk::WriteValidity {
                                generation: self.generation.subscribe(), expected: entry.generation,
                                active: lease.active.subscribe(),
                            };
                            // 缓存失败不把已验证预览变成加载错误，阻塞工作仍由单线程限额。
                            let _ = disk.put(url.to_string(), body.clone(), validity).await;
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
        result
    }

    fn cache_preview(&self, lease: &Lease, url: &Url, body: &[u8]) -> Result<(), AppError> {
        // 与 begin/cancel 共用锁，确保旧查询不会在换代后回填缓存。
        let _entries = self.entries.lock().expect("资源表锁");
        let _leases = self.leases.lock().expect("预览租约锁");
        if !self.current(lease.entry.generation) || !*lease.active.borrow() {
            return Err(AppError::cancelled());
        }
        self.cache
            .lock()
            .expect("预览缓存锁")
            .insert(url.to_string(), body.to_vec());
        Ok(())
    }
}

pub fn placeholder(id: u64) -> Vec<u8> {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><rect width="320" height="180" fill="#d4e8f6"/><circle cx="240" cy="50" r="22" fill="#9cc7e7"/><path d="M0 180L100 65L180 145L235 105L320 180" fill="#7ba9c8"/><text x="14" y="26" font-family="sans-serif" font-size="14" fill="#32546b">OFFLINE · #{id}</text></svg>"##).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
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
        r.begin(2).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert_eq!(r.slots.available_permits(), 32);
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
        let permits = r.slots.acquire_many(32).await.unwrap();
        assert_eq!(r.read("anything").await.unwrap_err().code, "busy");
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

    fn stop_disk(r: &Resources) {
        let cache = r.disk.lock().unwrap().take().unwrap();
        Arc::try_unwrap(cache).ok().unwrap().stop();
    }

    #[tokio::test]
    async fn disk_body_is_reused_after_resource_restart_without_network_access() {
        let directory = disk::TestDirectory::new();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone()).unwrap();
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
        stop_disk(&r);
        let fresh = Resources::new().unwrap();
        fresh.enable_disk_cache(directory.0.clone()).unwrap();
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
        drop(held);
        stop_disk(&fresh);
    }

    #[tokio::test]
    async fn unavailable_disk_preserves_existing_files_and_falls_back_to_verified_fetch() {
        let directory = disk::TestDirectory::new();
        std::fs::write(directory.0.join("previews-v1"), b"keep").unwrap();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone()).unwrap();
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
        stop_disk(&r);
    }

    #[tokio::test]
    async fn clearing_preview_cache_revokes_old_reads_and_requires_new_fetch() {
        let directory = disk::TestDirectory::new();
        let r = Resources::new().unwrap();
        r.enable_disk_cache(directory.0.clone()).unwrap();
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
        stop_disk(&r);
    }
}
