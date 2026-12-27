//! 临时重开图片按不透明token释放；旧持有者不能取消后续重开或主列表。
use super::Resources;
use crate::core::AppError;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct SavedRequests {
    latest: u64,
    cancelled: u64,
    current: Option<u64>,
    current_revision: Option<u64>,
}

fn validate_generation(generation: Option<u64>) -> Result<(), AppError> {
    if generation.is_some_and(|value| !(1..=9_007_199_254_740_991).contains(&value)) {
        return Err(AppError::new("invalid_input", "重开请求代次无效"));
    }
    Ok(())
}

pub(crate) struct SavedPostOwner {
    resources: Arc<Resources>,
    token: String,
}

impl Drop for SavedPostOwner {
    fn drop(&mut self) {
        let _ = self.resources.release_saved_post(&self.token);
    }
}

impl Resources {
    pub fn begin_saved_request(&self, generation: Option<u64>) -> Result<u64, AppError> {
        validate_generation(generation)?;
        let mut requests = self.saved_requests.lock().expect("重开请求锁");
        if let Some(generation) = generation {
            if generation <= requests.latest || generation <= requests.cancelled {
                return Err(AppError::cancelled());
            }
            requests.latest = generation;
        }
        requests.current = generation;
        // 仅中断上一条尚未完成的在途重开请求，保留先前已打开供详情回翻的 lookup-* 窗口资源。
        self.cancel_pending_lookup();
        // 按ID重开可先于主列表；只为尚未初始化的资源建立首个代次，不重置已有资源。
        let _entries = self.entries.lock().expect("资源表锁");
        self.generation.send_if_modified(|current| {
            if *current == 0 {
                *current = 1;
                true
            } else {
                false
            }
        });
        // 与归属检查在同一锁内读取；订阅前到达的取消也会改变这个修订。
        let revision = *self.lookup.borrow();
        requests.current_revision = Some(revision);
        Ok(revision)
    }

    pub fn cancel_saved_request(&self, generation: Option<u64>) -> Result<(), AppError> {
        validate_generation(generation)?;
        let mut requests = self.saved_requests.lock().expect("重开请求锁");
        if let Some(generation) = generation {
            requests.cancelled = requests.cancelled.max(generation);
            if requests.current != Some(generation) {
                return Ok(());
            }
            requests.current = None;
            let revision = requests.current_revision.take();
            self.cancel_pending_lookup();
            if let Some(revision) = revision {
                self.revoke_lookup_revision(revision);
            }
            return Ok(());
        }
        requests.current = None;
        requests.current_revision = None;
        self.cancel_lookup();
        Ok(())
    }

    pub(crate) fn own_saved_post(self: &Arc<Self>, token: &str) -> Option<SavedPostOwner> {
        (token.len() <= 128 && token.starts_with("lookup-")).then(|| SavedPostOwner {
            resources: self.clone(),
            token: token.into(),
        })
    }

    pub fn release_saved_post(&self, token: &str) -> Result<(), AppError> {
        if token.len() > 128
            || !token.starts_with("lookup-")
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(AppError::new("invalid_input", "临时图片标识无效"));
        }
        let mut entries = self.entries.lock().expect("资源表锁");
        entries.remove(token);
        self.samples.lock().expect("高清预览元数据锁").remove(token);
        self.jpegs.lock().expect("JPEG元数据锁").remove(token);
        self.originals.lock().expect("原文件元数据锁").remove(token);
        self.posts.lock().expect("图片元数据锁").remove(token);
        let prefix = format!("{token}~");
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .retain(|resource, lease| {
                if resource.starts_with(&prefix) {
                    lease.active.send_replace(false);
                    false
                } else {
                    true
                }
            });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{Rating, SearchSpec, Site},
        resources::{Entry, Source},
    };

    fn post() -> crate::providers::ParsedPost {
        crate::providers::parse_list(
            include_bytes!("../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
        .remove(0)
    }

    #[test]
    fn first_saved_request_can_initialize_without_a_list_but_never_resets_an_existing_epoch() {
        let resources = Resources::new().unwrap();
        assert_eq!(*resources.generation.borrow(), 0);
        resources.cancel_saved_request(Some(4)).unwrap();
        assert!(resources.begin_saved_request(Some(4)).is_err());
        assert_eq!(*resources.generation.borrow(), 0);
        let revision = resources.begin_saved_request(Some(5)).unwrap();
        assert_eq!(*resources.generation.borrow(), 1);
        let opened = resources
            .register_lookup(1, revision, post(), true)
            .unwrap();
        assert!(resources.trusted_post(&opened.preview_token).is_ok());
        resources.begin(100).unwrap();
        let newer = resources.begin_saved_request(Some(6)).unwrap();
        assert_eq!(*resources.generation.borrow(), 100);
        assert!(resources.register_lookup(1, newer, post(), true).is_err());
        assert!(resources.register_lookup(100, newer, post(), true).is_ok());
    }

    #[test]
    fn request_cancel_is_scoped_and_precancel_duplicate_or_invalid_begin_keeps_new_post() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let old = resources.begin_saved_request(Some(10)).unwrap();
        resources.register_lookup(1, old, post(), true).unwrap();
        let revision = resources.begin_saved_request(Some(20)).unwrap();
        let newer = resources
            .register_lookup(1, revision, post(), true)
            .unwrap();
        resources.cancel_saved_request(Some(10)).unwrap();
        assert_eq!(*resources.lookup.borrow(), revision);
        assert!(resources.trusted_post(&newer.preview_token).is_ok());
        resources.cancel_saved_request(Some(30)).unwrap();
        for generation in [20, 29, 30, 0, 9_007_199_254_740_992] {
            assert!(resources.begin_saved_request(Some(generation)).is_err());
            assert!(resources.trusted_post(&newer.preview_token).is_ok());
        }
        assert!(resources.cancel_saved_request(Some(0)).is_err());
        resources.cancel_saved_request(Some(20)).unwrap();
        assert!(resources.trusted_post(&newer.preview_token).is_err());
        assert!(resources.begin_saved_request(Some(31)).is_ok());
    }

    #[test]
    fn cancellation_between_begin_and_subscribe_cannot_register_a_late_post() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let revision = resources.begin_saved_request(Some(40)).unwrap();
        resources.cancel_saved_request(Some(40)).unwrap();
        let receiver = resources.lookup.subscribe();
        assert_ne!(*receiver.borrow(), revision);
        assert!(
            resources
                .register_lookup(1, revision, post(), true)
                .is_err()
        );
        assert!(resources.entries.lock().unwrap().is_empty());
    }

    #[test]
    fn existing_internal_unscoped_calls_remain_explicit_global_cancel_and_keep_watermark() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        resources.begin_saved_request(Some(10)).unwrap();
        let revision = resources.begin_saved_request(None).unwrap();
        let legacy = resources
            .register_lookup(1, revision, post(), true)
            .unwrap();
        resources.cancel_saved_request(None).unwrap();
        assert!(resources.trusted_post(&legacy.preview_token).is_err());
        assert!(resources.begin_saved_request(Some(10)).is_err());
        assert!(resources.begin_saved_request(Some(11)).is_ok());
    }

    #[test]
    fn release_is_scoped_idempotent_and_revokes_only_its_leases() {
        let resources = Arc::new(Resources::new().unwrap());
        resources.begin(1).unwrap();
        resources.entries.lock().unwrap().insert(
            "list".into(),
            Arc::new(Entry {
                generation: 1,
                source: Source::Offline(Vec::new()),
                read_lock: tokio::sync::Mutex::new(()),
            }),
        );
        let list = resources.acquire_preview("list").unwrap();
        let saved = resources.register_lookup(1, 0, post(), true).unwrap();
        let token = &saved.preview_token;
        let lease = resources.acquire_preview(token).unwrap();
        let active = resources.leases.lock().unwrap().entries[&lease]
            .active
            .subscribe();
        resources.release_saved_post(token).unwrap();
        resources.release_saved_post(token).unwrap();
        assert!(resources.trusted_post(token).is_err());
        assert!(!*active.borrow());
        assert!(
            !resources
                .leases
                .lock()
                .unwrap()
                .entries
                .contains_key(&lease)
        );
        assert!(resources.leases.lock().unwrap().entries.contains_key(&list));
        assert!(resources.release_saved_post("list").is_err());
        assert!(
            resources
                .release_saved_post(&format!("lookup-{}", "a".repeat(129)))
                .is_err()
        );
        assert!(resources.release_saved_post("lookup-../outside").is_err());
        assert!(resources.entries.lock().unwrap().contains_key("list"));
    }

    #[test]
    fn late_owner_drop_does_not_cancel_a_new_lookup_or_advance_its_revision() {
        let resources = Arc::new(Resources::new().unwrap());
        resources.begin(1).unwrap();
        let old = resources.register_lookup(1, 0, post(), true).unwrap();
        let owner = resources.own_saved_post(&old.preview_token).unwrap();
        resources.cancel_lookup();
        let revision = *resources.lookup.borrow();
        let next = resources
            .register_lookup(1, revision, post(), true)
            .unwrap();
        let lease = resources.acquire_preview(&next.preview_token).unwrap();
        drop(owner);
        assert_eq!(*resources.lookup.borrow(), revision);
        assert!(resources.trusted_post(&next.preview_token).is_ok());
        assert!(
            resources
                .leases
                .lock()
                .unwrap()
                .entries
                .contains_key(&lease)
        );
        assert!(resources.own_saved_post("list").is_none());
    }
}
