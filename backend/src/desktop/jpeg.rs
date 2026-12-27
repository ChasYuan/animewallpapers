//! 受限JPEG反向二进制流：地址来自当前Rust许可，消息只携带64KiB以内二进制块。
use super::webpages::{Event, EventSink, Request};
use crate::{
    core::{AppError, Site},
    providers::sample::Sample,
};
use serde::Deserialize;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch};
pub(super) const CHUNK_BYTES: usize = 64 * 1024;
const CANCEL_CLEANUP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_EXPIRED_RIDS: usize = 16;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Chunk {
    pub rid: u64,
    pub site: Site,
    pub url: String,
    pub offset: usize,
    pub kind: String,
    pub done: bool,
    pub body_bytes: usize,
}
struct Pending {
    request: Request,
    expected: usize,
    received: usize,
    cancelled: bool,
    cancelled_at: Option<Instant>,
    body: Vec<u8>,
    progress: watch::Sender<usize>,
    sender: oneshot::Sender<Result<Vec<u8>, AppError>>,
    _total_permit: OwnedSemaphorePermit,
}
pub(super) struct Broker {
    next: Arc<AtomicU64>,
    events: EventSink,
    total_slots: Arc<Semaphore>,
    pending: Mutex<HashMap<u64, Pending>>,
    expired_rids: Mutex<VecDeque<u64>>,
}
impl crate::resources::JpegTransport for Broker {
    fn read<'a>(
        &'a self,
        image: &'a Sample,
        progress: Box<dyn FnMut(usize) + Send + 'a>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>, AppError>> + Send + 'a>>
    {
        Box::pin(self.read(image, progress))
    }
}
struct Reading<'a> {
    owner: &'a Broker,
    rid: u64,
}
impl Drop for Reading<'_> {
    fn drop(&mut self) {
        let mut pending = self.owner.pending.lock().expect("JPEG传输锁");
        if let Some(value) = pending.get_mut(&self.rid)
            && !value.cancelled
        {
            value.cancelled = true;
            value.cancelled_at = Some(Instant::now());
            value.body = Vec::new();
            let _ = self.owner.events.send_cancel(Event {
                login_body: None,
                name: "jpeg_cancel",
                request: value.request.clone(),
                jpeg_bytes: None,
            });
        }
    }
}
impl Broker {
    #[cfg(test)]
    pub fn new(next: Arc<AtomicU64>, events: impl Into<EventSink>) -> Self {
        Self::with_total_slots(next, events, Arc::new(Semaphore::new(4)))
    }
    pub fn with_total_slots(
        next: Arc<AtomicU64>,
        events: impl Into<EventSink>,
        total_slots: Arc<Semaphore>,
    ) -> Self {
        Self {
            next,
            events: events.into(),
            total_slots,
            pending: Mutex::new(HashMap::new()),
            expired_rids: Mutex::new(VecDeque::new()),
        }
    }
    fn reap_stale_cancelled(&self, pending: &mut HashMap<u64, Pending>) {
        let mut expired = Vec::new();
        pending.retain(|rid, value| {
            let stale = value
                .cancelled_at
                .is_some_and(|at| at.elapsed() >= CANCEL_CLEANUP_TIMEOUT);
            if stale {
                expired.push(*rid);
            }
            !stale
        });
        if !expired.is_empty()
            && let Ok(mut queue) = self.expired_rids.lock()
        {
            for rid in expired {
                if queue.len() >= MAX_EXPIRED_RIDS {
                    queue.pop_front();
                }
                queue.push_back(rid);
            }
        }
    }
    pub async fn read(
        &self,
        image: &Sample,
        mut progress: impl FnMut(usize),
    ) -> Result<Vec<u8>, AppError> {
        if !image.session_jpeg() {
            return Err(AppError::new(
                "jpeg_unavailable",
                "此媒体未获JPEG会话读取许可",
            ));
        }
        let rid = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let request = Request {
            rid,
            site: image.site,
            url: image.request_key().into(),
            generation: None,
            purpose: None,
            vote: None,
        };
        let (sender, receiver) = oneshot::channel();
        let (updates, mut changed) = watch::channel(0);
        {
            let mut pending = self.pending.lock().expect("JPEG传输锁");
            self.reap_stale_cancelled(&mut pending);
            if pending.len() >= 2 {
                return Err(AppError::new("busy", "JPEG传输仍在清理"));
            }
            let total_permit = self
                .total_slots
                .clone()
                .try_acquire_owned()
                .map_err(|_| AppError::new("busy", "JPEG传输繁忙，请稍后重试"))?;
            pending.insert(
                rid,
                Pending {
                    request: request.clone(),
                    expected: image.bytes as usize,
                    received: 0,
                    cancelled: false,
                    cancelled_at: None,
                    body: Vec::with_capacity(image.bytes as usize),
                    progress: updates,
                    sender,
                    _total_permit: total_permit,
                },
            );
        }
        let _reading = Reading { owner: self, rid };
        if self
            .events
            .send_event(
                Event {
                    login_body: None,
                    name: "jpeg_read",
                    request,
                    jpeg_bytes: Some(image.bytes),
                },
                "JPEG通信繁忙",
            )
            .is_err()
        {
            self.pending.lock().expect("JPEG传输锁").remove(&rid);
            return Err(AppError::new("busy", "JPEG通信繁忙"));
        }
        progress(0);
        let work = async {
            tokio::pin!(receiver);
            loop {
                tokio::select! {
                    result=&mut receiver=>return result.map_err(|_|AppError::cancelled())?,
                result=changed.changed()=>{if result.is_ok(){progress(*changed.borrow_and_update());}else{return receiver.await.map_err(|_|AppError::cancelled())?;}}
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(25), work)
            .await
            .unwrap_or_else(|_| Err(AppError::new("load_timeout", "JPEG传输超时，请显式恢复")))
    }
    pub fn resolve(&self, chunk: Chunk, body: Vec<u8>) -> Result<(), AppError> {
        if chunk.body_bytes > CHUNK_BYTES
            || body.len() != chunk.body_bytes
            || !chunk.done && (body.is_empty() || chunk.kind != "ready")
            || chunk.done && !body.is_empty()
        {
            return Err(AppError::contract());
        }
        let mut pending = self.pending.lock().expect("JPEG传输锁");
        let Some(value) = pending.get_mut(&chunk.rid) else {
            if let Ok(mut expired) = self.expired_rids.lock()
                && expired.contains(&chunk.rid)
            {
                if chunk.done {
                    expired.retain(|rid| *rid != chunk.rid);
                }
                return Ok(());
            }
            return Err(AppError::contract());
        };
        if value.request.site != chunk.site
            || value.request.url != chunk.url
            || value.received != chunk.offset
            || body.len() > value.expected - value.received
        {
            return Err(AppError::contract());
        }
        if !chunk.done {
            value.received += body.len();
            if !value.cancelled {
                value.body.extend_from_slice(&body);
                value.progress.send_replace(value.received);
            }
            return Ok(());
        }
        let result = match chunk.kind.as_str() {
            "ready" if value.received == value.expected => Ok(()),
            "challenge" => Err(AppError::new("challenge", "源站要求JPEG访问验证")),
            "restricted" => Err(AppError::new("access_restricted", "源站拒绝JPEG访问")),
            "rate_limited" => Err(AppError::new("rate_limited", "源站限制JPEG读取频率")),
            "cancelled" => Err(AppError::cancelled()),
            "timeout" => Err(AppError::new("load_timeout", "JPEG传输超时")),
            "network" => Err(AppError::network()),
            "login" => Err(AppError::new("login_required", "源站要求登录")),
            "busy" => Err(AppError::new("busy", "JPEG传输繁忙")),
            "limit" => Err(AppError::new(
                "response_too_large",
                "JPEG超过声明或传输上限",
            )),
            "protocol" | "contract" | "unexpected_response" | "redirect" | "http" | "ready" => {
                Err(AppError::contract())
            }
            _ => return Err(AppError::contract()),
        };
        let value = pending.remove(&chunk.rid).expect("JPEG请求仍存在");
        let result = if value.cancelled {
            Err(AppError::cancelled())
        } else {
            result.map(|_| value.body)
        };
        let _ = value.sender.send(result);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn image() -> Sample {
        let metadata = crate::core::image::ImageVariant {
            kind: crate::core::image::VariantKind::Jpeg,
            width: Some(8),
            height: Some(8),
            size_bytes: Some(3),
            format: Some("jpg".into()),
            download_available: false,
        };
        Sample::jpeg_from_metadata(Site::Konachan,7,Some("https://konachan.com/jpeg/0123456789abcdef0123456789abcdef/Konachan.com%20-%207%20fixture.jpg"),&metadata).unwrap()
    }
    async fn event(
        receiver: std::sync::mpsc::Receiver<Event>,
    ) -> (std::sync::mpsc::Receiver<Event>, Event) {
        crate::runtime::spawn_blocking(move || {
            let value = receiver
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            (receiver, value)
        })
        .await
        .unwrap()
    }
    fn chunk(request: &Request, offset: usize, length: usize, done: bool, kind: &str) -> Chunk {
        Chunk {
            rid: request.rid,
            site: request.site,
            url: request.url.clone(),
            offset,
            kind: kind.into(),
            done,
            body_bytes: length,
        }
    }
    #[tokio::test]
    async fn binary_chunks_bind_route_offset_and_declared_size_without_json_body() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        let broker = Arc::new(Broker::new(Arc::new(AtomicU64::new(0)), sender));
        let owned = broker.clone();
        let read = tokio::spawn(async move { owned.read(&image(), |_| {}).await });
        let (_receiver, request) = event(receiver).await;
        let mut wrong = chunk(&request.request, 0, 1, false, "ready");
        wrong.site = Site::Yandere;
        assert!(broker.resolve(wrong, vec![1]).is_err());
        assert!(
            broker
                .resolve(chunk(&request.request, 1, 1, false, "ready"), vec![1])
                .is_err()
        );
        assert!(
            broker
                .resolve(chunk(&request.request, 0, 4, false, "ready"), vec![1; 4])
                .is_err()
        );
        broker
            .resolve(chunk(&request.request, 0, 1, false, "ready"), vec![1])
            .unwrap();
        broker
            .resolve(chunk(&request.request, 1, 2, false, "ready"), vec![2, 3])
            .unwrap();
        broker
            .resolve(chunk(&request.request, 3, 0, true, "ready"), vec![])
            .unwrap();
        assert_eq!(read.await.unwrap().unwrap(), vec![1, 2, 3]);
        assert!(broker.pending.lock().unwrap().is_empty());
    }
    #[tokio::test]
    async fn cancellation_retains_cleanup_slot_and_discards_late_binary_until_ack() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        let broker = Arc::new(Broker::new(Arc::new(AtomicU64::new(0)), sender));
        let owned = broker.clone();
        let first = tokio::spawn(async move { owned.read(&image(), |_| {}).await });
        let (receiver, request) = event(receiver).await;
        let owned = broker.clone();
        let second = tokio::spawn(async move { owned.read(&image(), |_| {}).await });
        let (receiver, other) = event(receiver).await;
        first.abort();
        let _ = first.await;
        let (receiver, cancel) = event(receiver).await;
        assert_eq!(cancel.name, "jpeg_cancel");
        assert_eq!(
            broker.read(&image(), |_| {}).await.unwrap_err().code,
            "busy"
        );
        broker
            .resolve(chunk(&request.request, 0, 1, false, "ready"), vec![7])
            .unwrap();
        assert!(
            broker.pending.lock().unwrap()[&request.request.rid]
                .body
                .is_empty()
        );
        broker
            .resolve(chunk(&request.request, 1, 0, true, "cancelled"), vec![])
            .unwrap();
        second.abort();
        let _ = second.await;
        let (_receiver, _cancel) = event(receiver).await;
        broker
            .resolve(chunk(&other.request, 0, 0, true, "cancelled"), vec![])
            .unwrap();
        assert!(broker.pending.lock().unwrap().is_empty());
    }
    #[tokio::test]
    async fn incomplete_body_is_not_success_and_source_challenge_keeps_its_code() {
        for kind in ["ready", "challenge"] {
            let (sender, receiver) = std::sync::mpsc::sync_channel(8);
            let broker = Arc::new(Broker::new(Arc::new(AtomicU64::new(0)), sender));
            let owned = broker.clone();
            let read = tokio::spawn(async move { owned.read(&image(), |_| {}).await });
            let (_receiver, request) = event(receiver).await;
            broker
                .resolve(chunk(&request.request, 0, 0, true, kind), vec![])
                .unwrap();
            assert_eq!(
                read.await.unwrap().unwrap_err().code,
                if kind == "ready" {
                    "contract"
                } else {
                    "challenge"
                }
            );
        }
    }
}
