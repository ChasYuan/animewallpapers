use crate::{core::AppError, providers};
use reqwest::{Client, Url};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::{Mutex as AsyncMutex, Semaphore, watch};

pub enum Source {
    Remote(Url),
    Offline(Vec<u8>),
}
pub struct Entry {
    pub generation: u64,
    pub source: Source,
    pub bytes: AsyncMutex<Option<Vec<u8>>>,
}
pub struct Resources {
    pub entries: Mutex<HashMap<String, Arc<Entry>>>,
    pub client: Client,
    pub generation: watch::Sender<u64>,
    pub lists: Semaphore,
    pub parsers: Arc<Semaphore>,
    slots: Semaphore,
    network: Semaphore,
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
            network: Semaphore::new(4),
        })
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
    }
    pub async fn read(&self, token: &str) -> Result<(Vec<u8>, &'static str), AppError> {
        let _slot = self
            .slots
            .try_acquire()
            .map_err(|_| AppError::new("busy", "预览队列已满"))?;
        let entry = self
            .entries
            .lock()
            .expect("资源表锁")
            .get(token)
            .cloned()
            .ok_or_else(|| AppError::new("resource_denied", "资源标识无效或已过期"))?;
        let mut changed = self.generation.subscribe();
        if !self.current(entry.generation) {
            return Err(AppError::cancelled());
        }
        tokio::select! {
            _ = changed.changed() => Err(AppError::cancelled()),
            result = async {
                let mut cache = entry.bytes.lock().await;
                let mime = match &entry.source { Source::Remote(_) => "image/jpeg", Source::Offline(_) => "image/svg+xml" };
                if let Some(body) = cache.as_ref() { return Ok((body.clone(), mime)); }
                let body = match &entry.source {
                    Source::Offline(body) => body.clone(),
                    Source::Remote(url) => {
                        let _permit = self.network.acquire().await.map_err(|_| AppError::cancelled())?;
                        providers::preview(&self.client, url.clone()).await?
                    }
                };
                *cache = Some(body.clone());
                Ok((body, mime))
            } => result
        }
    }
}

pub fn placeholder(id: u64) -> Vec<u8> {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><rect width="320" height="180" fill="#d4e8f6"/><circle cx="240" cy="50" r="22" fill="#9cc7e7"/><path d="M0 180L100 65L180 145L235 105L320 180" fill="#7ba9c8"/><text x="14" y="26" font-family="sans-serif" font-size="14" fill="#32546b">OFFLINE · #{id}</text></svg>"##).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn expired_or_forged_tokens_cannot_read_resources() {
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        r.entries.lock().unwrap().insert(
            "1/yandere/1".into(),
            Arc::new(Entry {
                generation: 1,
                source: Source::Offline(placeholder(1)),
                bytes: AsyncMutex::new(None),
            }),
        );
        assert!(r.read("../../etc/passwd").await.is_err());
        assert!(r.read("1/yandere/1").await.is_ok());
        r.begin(2).unwrap();
        assert!(r.read("1/yandere/1").await.is_err());
        assert!(r.begin(1).is_err());
    }
    #[tokio::test]
    async fn changing_query_cancels_waiting_decode_and_releases_slot() {
        let r = Arc::new(Resources::new().unwrap());
        r.begin(1).unwrap();
        let entry = Arc::new(Entry {
            generation: 1,
            source: Source::Offline(placeholder(1)),
            bytes: AsyncMutex::new(None),
        });
        let cache_guard = entry.bytes.lock().await;
        r.entries
            .lock()
            .unwrap()
            .insert("1/yandere/1".into(), entry.clone());
        let reader = r.clone();
        let task = tokio::spawn(async move { reader.read("1/yandere/1").await });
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
    #[tokio::test]
    async fn preview_backpressure_rejects_unbounded_queue() {
        let r = Resources::new().unwrap();
        let permits = r.slots.acquire_many(32).await.unwrap();
        assert_eq!(r.read("anything").await.unwrap_err().code, "busy");
        drop(permits);
        assert_eq!(r.slots.available_permits(), 32);
    }
}
