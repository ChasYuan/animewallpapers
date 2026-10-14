use super::{PreviewPriority, scheduler::PreviewScheduler};
use crate::core::AppError;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};
use tokio::sync::Mutex as AsyncMutex;

const READ_LIMIT: usize = 32;

pub struct SharedRead {
    pub lock: AsyncMutex<()>,
    pub priority: Arc<Mutex<PreviewPriority>>,
    members: Mutex<HashMap<u64, Arc<Mutex<PreviewPriority>>>>,
}

impl SharedRead {
    fn refresh(&self, key: &str, scheduler: &PreviewScheduler) {
        // 持有成员锁直到调度更新结束，防止取消与提升的旧快照覆盖新状态。
        let members = self.members.lock().expect("共享预览成员锁");
        let priority = if members
            .values()
            .any(|value| *value.lock().expect("预览优先级锁") == PreviewPriority::Visible)
        {
            PreviewPriority::Visible
        } else {
            PreviewPriority::Prefetch
        };
        *self.priority.lock().expect("共享预览优先级锁") = priority;
        scheduler.set_priority(key, priority);
    }
}

#[derive(Default)]
pub struct SharedReads {
    state: Mutex<Registry>,
}

#[derive(Default)]
struct Registry {
    reads: HashMap<String, Weak<SharedRead>>,
    next: u64,
}

pub struct ReadGuard<'a> {
    pub shared: Arc<SharedRead>,
    key: String,
    id: u64,
    scheduler: &'a PreviewScheduler,
}

impl Drop for ReadGuard<'_> {
    fn drop(&mut self) {
        self.shared
            .members
            .lock()
            .expect("共享预览成员锁")
            .remove(&self.id);
        self.shared.refresh(&self.key, self.scheduler);
    }
}

impl SharedReads {
    #[cfg(any(test, feature = "smoke-test"))]
    pub fn usage(&self) -> (usize, usize, usize) {
        let state = self.state.lock().expect("共享预览注册锁");
        let mut active = 0;
        let mut members = 0;
        for read in state.reads.values().filter_map(Weak::upgrade) {
            active += 1;
            members += read.members.lock().expect("共享预览成员锁").len();
        }
        // 弱引用注册数与仍存活的读取分开，不为测量清理或延长其生命周期。
        (state.reads.len(), active, members)
    }

    pub fn join<'a>(
        &self,
        key: &str,
        priority: Arc<Mutex<PreviewPriority>>,
        scheduler: &'a PreviewScheduler,
    ) -> Result<ReadGuard<'a>, AppError> {
        let mut state = self.state.lock().expect("共享预览注册锁");
        // 只保留活动读取的弱引用，换查询／长期滚动不会积累 URL 或正文。
        state.reads.retain(|_, read| read.strong_count() > 0);
        let shared = match state.reads.get(key).and_then(Weak::upgrade) {
            Some(shared) => shared,
            None => {
                if state.reads.len() >= READ_LIMIT {
                    return Err(AppError::new("busy", "共享预览读取已满"));
                }
                let shared = Arc::new(SharedRead {
                    lock: AsyncMutex::new(()),
                    priority: Arc::new(Mutex::new(PreviewPriority::Prefetch)),
                    members: Mutex::new(HashMap::new()),
                });
                state.reads.insert(key.into(), Arc::downgrade(&shared));
                shared
            }
        };
        let id = state.next;
        state.next = id
            .checked_add(1)
            .ok_or_else(|| AppError::new("busy", "共享读取序列已耗尽"))?;
        shared
            .members
            .lock()
            .expect("共享预览成员锁")
            .insert(id, priority);
        shared.refresh(key, scheduler);
        Ok(ReadGuard {
            shared,
            key: key.into(),
            id,
            scheduler,
        })
    }

    pub fn refresh(&self, key: &str, scheduler: &PreviewScheduler) {
        if let Some(shared) = self
            .state
            .lock()
            .expect("共享预览注册锁")
            .reads
            .get(key)
            .and_then(Weak::upgrade)
        {
            shared.refresh(key, scheduler);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn priority(value: PreviewPriority) -> Arc<Mutex<PreviewPriority>> {
        Arc::new(Mutex::new(value))
    }

    #[test]
    fn same_url_shares_lock_and_visible_demand_survives_other_members() {
        let reads = SharedReads::default();
        let scheduler = PreviewScheduler::new();
        let first = reads
            .join("same", priority(PreviewPriority::Prefetch), &scheduler)
            .unwrap();
        let second = reads
            .join("same", priority(PreviewPriority::Visible), &scheduler)
            .unwrap();
        assert_eq!(reads.usage(), (1, 1, 2));
        assert!(Arc::ptr_eq(&first.shared, &second.shared));
        assert_eq!(
            *first.shared.priority.lock().unwrap(),
            PreviewPriority::Visible
        );
        drop(second);
        assert_eq!(reads.usage(), (1, 1, 1));
        assert_eq!(
            *first.shared.priority.lock().unwrap(),
            PreviewPriority::Prefetch
        );
        assert_eq!(first.shared.members.lock().unwrap().len(), 1);
    }

    #[test]
    fn member_changes_refresh_shared_priority_and_empty_reads_release_references() {
        let reads = SharedReads::default();
        let scheduler = PreviewScheduler::new();
        let value = priority(PreviewPriority::Prefetch);
        let member = reads.join("same", value.clone(), &scheduler).unwrap();
        *value.lock().unwrap() = PreviewPriority::Visible;
        reads.refresh("same", &scheduler);
        assert_eq!(
            *member.shared.priority.lock().unwrap(),
            PreviewPriority::Visible
        );
        *value.lock().unwrap() = PreviewPriority::Prefetch;
        reads.refresh("same", &scheduler);
        assert_eq!(
            *member.shared.priority.lock().unwrap(),
            PreviewPriority::Prefetch
        );
        let weak = Arc::downgrade(&member.shared);
        drop(member);
        assert!(weak.upgrade().is_none());
        assert_eq!(reads.usage(), (1, 0, 0));
        for i in 0..1000 {
            drop(
                reads
                    .join(
                        &i.to_string(),
                        priority(PreviewPriority::Visible),
                        &scheduler,
                    )
                    .unwrap(),
            );
            assert!(reads.state.lock().unwrap().reads.len() <= 1);
        }
    }

    #[test]
    fn distinct_url_registry_is_bounded_and_recovers_after_cancel() {
        let reads = SharedReads::default();
        let scheduler = PreviewScheduler::new();
        let mut held: Vec<_> = (0..READ_LIMIT)
            .map(|i| {
                reads
                    .join(
                        &i.to_string(),
                        priority(PreviewPriority::Visible),
                        &scheduler,
                    )
                    .unwrap()
            })
            .collect();
        assert!(
            matches!(reads.join("overflow", priority(PreviewPriority::Visible), &scheduler), Err(error) if error.code == "busy")
        );
        let duplicate = reads
            .join("0", priority(PreviewPriority::Visible), &scheduler)
            .unwrap();
        assert!(Arc::ptr_eq(&duplicate.shared, &held[0].shared));
        drop(held.pop());
        drop(
            reads
                .join("recovered", priority(PreviewPriority::Visible), &scheduler)
                .unwrap(),
        );
        assert_eq!(reads.state.lock().unwrap().reads.len(), READ_LIMIT);
    }
}
