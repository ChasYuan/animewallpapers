use crate::core::AppError;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};
use tokio::sync::oneshot;

const NETWORK_LIMIT: usize = 4;
const PREFETCH_LIMIT: usize = 1;
const QUEUE_LIMIT: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewPriority {
    #[default]
    Visible,
    Prefetch,
}

struct Waiter {
    id: u64,
    resource: String,
    priority: PreviewPriority,
    ready: oneshot::Sender<()>,
}

struct State {
    next: u64,
    waiting: VecDeque<Waiter>,
    active: HashMap<u64, (String, PreviewPriority)>,
}

impl State {
    fn dispatch(&mut self) {
        self.waiting.retain(|waiter| !waiter.ready.is_closed());
        while self.active.len() < NETWORK_LIMIT {
            let visible = self
                .waiting
                .iter()
                .position(|waiter| waiter.priority == PreviewPriority::Visible);
            let prefetching = self
                .active
                .values()
                .filter(|(_, priority)| *priority == PreviewPriority::Prefetch)
                .count();
            let next = visible.or_else(|| {
                if prefetching < PREFETCH_LIMIT {
                    (!self.waiting.is_empty()).then_some(0)
                } else {
                    None
                }
            });
            let Some(index) = next else {
                break;
            };
            let waiter = self.waiting.remove(index).expect("调度索引");
            if waiter.ready.send(()).is_ok() {
                self.active
                    .insert(waiter.id, (waiter.resource, waiter.priority));
            }
        }
    }
}

pub struct PreviewScheduler {
    state: Mutex<State>,
}

// 等待和活动阶段共用 guard，丢弃 future 或正常退出都会归还额度。
pub struct NetworkPermit<'a> {
    scheduler: &'a PreviewScheduler,
    id: u64,
}

impl Drop for NetworkPermit<'_> {
    fn drop(&mut self) {
        let mut state = self.scheduler.state.lock().expect("预览调度锁");
        state.waiting.retain(|waiter| waiter.id != self.id);
        state.active.remove(&self.id);
        state.dispatch();
    }
}

impl PreviewScheduler {
    #[cfg(any(test, feature = "smoke-test"))]
    pub fn usage(&self) -> (usize, usize) {
        let state = self.state.lock().expect("预览调度锁");
        (state.waiting.len(), state.active.len())
    }

    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                next: 1,
                waiting: VecDeque::new(),
                active: HashMap::new(),
            }),
        }
    }

    pub async fn acquire(
        &self,
        resource: &str,
        priority: Arc<Mutex<PreviewPriority>>,
    ) -> Result<NetworkPermit<'_>, AppError> {
        let (ready, receiver) = oneshot::channel();
        let id = {
            let mut state = self.state.lock().expect("预览调度锁");
            state.dispatch();
            if state.waiting.len() >= QUEUE_LIMIT {
                return Err(AppError::new("busy", "预览调度队列已满"));
            }
            let id = state.next;
            state.next = id
                .checked_add(1)
                .ok_or_else(|| AppError::new("busy", "预览调度序列已耗尽"))?;
            // 在调度锁内读取当前优先级，避免更新发生在排队前而被旧快照覆盖。
            let priority = *priority.lock().expect("预览优先级锁");
            state.waiting.push_back(Waiter {
                id,
                resource: resource.into(),
                priority,
                ready,
            });
            state.dispatch();
            id
        };
        let permit = NetworkPermit {
            scheduler: self,
            id,
        };
        receiver.await.map_err(|_| AppError::cancelled())?;
        Ok(permit)
    }

    pub fn set_priority(&self, resource: &str, priority: PreviewPriority) {
        let mut state = self.state.lock().expect("预览调度锁");
        for waiter in &mut state.waiting {
            if waiter.resource == resource {
                waiter.priority = priority;
            }
        }
        for (active_resource, active_priority) in state.active.values_mut() {
            if active_resource == resource {
                *active_priority = priority;
            }
        }
        state.dispatch();
    }

    #[cfg(test)]
    pub fn available_permits(&self) -> usize {
        NETWORK_LIMIT - self.state.lock().unwrap().active.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        pin::Pin,
        task::{Context, Poll, Waker},
    };

    fn priority(value: PreviewPriority) -> Arc<Mutex<PreviewPriority>> {
        Arc::new(Mutex::new(value))
    }

    fn poll<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
        future.poll(&mut Context::from_waker(Waker::noop()))
    }

    fn ready<F: Future>(future: Pin<&mut F>) -> F::Output {
        match poll(future) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("请求仍在排队"),
        }
    }

    fn reserve(scheduler: &PreviewScheduler) -> Vec<NetworkPermit<'_>> {
        (0..NETWORK_LIMIT)
            .map(|i| {
                let resource = format!("held-{i}");
                let mut request =
                    Box::pin(scheduler.acquire(&resource, priority(PreviewPriority::Visible)));
                ready(request.as_mut()).unwrap()
            })
            .collect()
    }

    #[test]
    fn queued_visible_request_precedes_older_prefetch() {
        let s = PreviewScheduler::new();
        let mut held = reserve(&s);
        let mut background = Box::pin(s.acquire("background", priority(PreviewPriority::Prefetch)));
        let mut visible = Box::pin(s.acquire("visible", priority(PreviewPriority::Visible)));
        assert!(poll(background.as_mut()).is_pending());
        assert!(poll(visible.as_mut()).is_pending());
        assert_eq!(s.usage(), (2, 4));
        drop(held.pop());
        let permit = ready(visible.as_mut()).unwrap();
        assert!(poll(background.as_mut()).is_pending());
        drop(permit);
        drop(ready(background.as_mut()).unwrap());
        assert_eq!(s.usage(), (0, 3));
        drop(held);
        assert_eq!(s.usage(), (0, 0));
    }

    #[test]
    fn prefetch_uses_one_slot_and_leaves_three_for_visible_requests() {
        let s = PreviewScheduler::new();
        let mut first = Box::pin(s.acquire("prefetch-1", priority(PreviewPriority::Prefetch)));
        let first = ready(first.as_mut()).unwrap();
        let mut second = Box::pin(s.acquire("prefetch-2", priority(PreviewPriority::Prefetch)));
        assert!(poll(second.as_mut()).is_pending());
        let mut held = Vec::new();
        for _ in 0..3 {
            let mut request = Box::pin(s.acquire("visible", priority(PreviewPriority::Visible)));
            held.push(ready(request.as_mut()).unwrap());
        }
        assert_eq!(s.available_permits(), 0);
        drop(first);
        drop(ready(second.as_mut()).unwrap());
    }

    #[test]
    fn pending_priority_changes_use_latest_value_and_keep_fifo_within_priority() {
        let s = PreviewScheduler::new();
        let mut held = reserve(&s);
        let mut first = Box::pin(s.acquire("first", priority(PreviewPriority::Prefetch)));
        let mut second = Box::pin(s.acquire("second", priority(PreviewPriority::Visible)));
        assert!(poll(first.as_mut()).is_pending());
        assert!(poll(second.as_mut()).is_pending());
        s.set_priority("first", PreviewPriority::Visible);
        drop(held.pop());
        let permit = ready(first.as_mut()).unwrap();
        assert!(poll(second.as_mut()).is_pending());
        s.set_priority("second", PreviewPriority::Prefetch);
        drop(permit);
        drop(ready(second.as_mut()).unwrap());
    }

    #[test]
    fn promoting_active_prefetch_allows_another_without_interrupting_it() {
        let s = PreviewScheduler::new();
        let mut first = Box::pin(s.acquire("first", priority(PreviewPriority::Prefetch)));
        let first = ready(first.as_mut()).unwrap();
        let mut second = Box::pin(s.acquire("second", priority(PreviewPriority::Prefetch)));
        assert!(poll(second.as_mut()).is_pending());
        s.set_priority("first", PreviewPriority::Visible);
        let second = ready(second.as_mut()).unwrap();
        assert_eq!(s.available_permits(), 2);
        // 已开始的传输降级时不强制重启，但阻止新预取继续进入。
        s.set_priority("first", PreviewPriority::Prefetch);
        let mut third = Box::pin(s.acquire("third", priority(PreviewPriority::Prefetch)));
        assert!(poll(third.as_mut()).is_pending());
        drop(first);
        assert!(poll(third.as_mut()).is_pending());
        drop(second);
        drop(ready(third.as_mut()).unwrap());
    }

    #[test]
    fn cancelled_pending_requests_leave_no_queue_entries_or_permit_leaks() {
        let s = PreviewScheduler::new();
        let held = reserve(&s);
        let mut cancelled = Box::pin(s.acquire("cancelled", priority(PreviewPriority::Visible)));
        assert!(poll(cancelled.as_mut()).is_pending());
        drop(cancelled);
        assert!(s.state.lock().unwrap().waiting.is_empty());
        drop(held);
        assert_eq!(s.available_permits(), NETWORK_LIMIT);
    }

    #[test]
    fn bounded_queue_rejects_overflow_then_recovers() {
        let s = PreviewScheduler::new();
        let held = reserve(&s);
        let mut waiting = Vec::new();
        for _ in 0..QUEUE_LIMIT {
            let mut request = Box::pin(s.acquire("waiting", priority(PreviewPriority::Visible)));
            assert!(poll(request.as_mut()).is_pending());
            waiting.push(request);
        }
        let mut extra = Box::pin(s.acquire("extra", priority(PreviewPriority::Visible)));
        let Err(error) = ready(extra.as_mut()) else {
            panic!("满队列未拒绝请求")
        };
        assert_eq!(error.code, "busy");
        drop(waiting.pop());
        let mut recovered = Box::pin(s.acquire("recovered", priority(PreviewPriority::Visible)));
        assert!(poll(recovered.as_mut()).is_pending());
        drop(recovered);
        drop(waiting);
        drop(held);
        assert_eq!(s.available_permits(), NETWORK_LIMIT);
    }

    #[test]
    fn priority_changed_before_enqueue_uses_current_shared_value() {
        let s = PreviewScheduler::new();
        let current = priority(PreviewPriority::Prefetch);
        let mut request = Box::pin(s.acquire("preview", current.clone()));
        *current.lock().unwrap() = PreviewPriority::Visible;
        let permit = ready(request.as_mut()).unwrap();
        assert_eq!(
            s.state.lock().unwrap().active.get(&permit.id).unwrap().1,
            PreviewPriority::Visible
        );
    }
}
