//! 本页收藏缩略图仅使用重新核验的源站预览，不从本地导入数据接受URL。
use super::{Entry, Resources, Source};
use crate::{
    core::{AppError, ConnectionPreference, Mode, Rating},
    providers,
    storage::{FavoriteKey, FavoritePage, Storage},
};
use std::sync::{Arc, Mutex};
use tokio::sync::{Semaphore, watch};

const PREFIX: &str = "favorite-preview-";
const PAGE_LIMIT: usize = 24;

pub(super) struct FavoritePreviews {
    registry: Mutex<Registry>,
    slots: Semaphore,
}

struct Registry {
    next: u64,
    pending: Option<String>,
    active: Option<Arc<Session>>,
}
struct Session {
    authority: Option<Arc<crate::accounts::AccountPreviewScope>>,
    id: String,
    generation: u64,
    rating: Rating,
    keys: Vec<FavoriteKey>,
    attempted: Mutex<Vec<FavoriteKey>>,
    active: watch::Sender<bool>,
}
impl Default for FavoritePreviews {
    fn default() -> Self {
        Self {
            registry: Mutex::new(Registry {
                next: 1,
                pending: None,
                active: None,
            }),
            slots: Semaphore::new(2),
        }
    }
}
fn same_key(a: FavoriteKey, b: FavoriteKey) -> bool {
    a.site == b.site && a.post_id == b.post_id
}

impl Resources {
    pub fn reserve_favorite_previews(&self, generation: u64) -> Result<String, AppError> {
        if generation == 0 {
            return Err(AppError::cancelled());
        }
        // 与普通资源一致：entries先于租约锁。旧取消只能撤销其原会话。
        let mut entries = self.entries.lock().expect("资源表锁");
        let mut registry = self
            .favorite_previews
            .registry
            .lock()
            .expect("收藏缩略图会话锁");
        if !self.current(generation) {
            return Err(AppError::cancelled());
        }
        let sequence = registry.next;
        registry.next = sequence
            .checked_add(1)
            .ok_or_else(|| AppError::new("busy", "缩略图会话序列已耗尽"))?;
        if let Some(old) = registry.active.take() {
            old.active.send_replace(false);
        }
        entries.retain(|token, _| !token.starts_with(PREFIX));
        self.remove_favorite_preview_leases();
        let id = sequence.to_string();
        registry.pending = Some(id.clone());
        Ok(id)
    }
    pub fn finish_favorite_previews(
        &self,
        id: &str,
        generation: u64,
        rating: Rating,
        page: &FavoritePage,
    ) -> Result<String, AppError> {
        self.finish_preview_keys(
            id,
            generation,
            rating,
            page.items
                .iter()
                .map(|item| FavoriteKey {
                    site: item.site,
                    post_id: item.post_id,
                })
                .collect(),
            None,
        )
    }
    pub(crate) fn finish_account_previews(
        &self,
        id: &str,
        generation: u64,
        rating: Rating,
        page: &crate::storage::mirror::MirrorPage,
        authority: Arc<crate::accounts::AccountPreviewScope>,
    ) -> Result<String, AppError> {
        if page.items.len() > PAGE_LIMIT {
            return Err(AppError::contract());
        }
        let keys = page
            .items
            .iter()
            .filter(|item| item.post.is_some())
            .map(|item| FavoriteKey {
                site: authority.site(),
                post_id: item.post_id as i64,
            })
            .collect();
        self.finish_preview_keys(id, generation, rating, keys, Some(authority))
    }
    fn finish_preview_keys(
        &self,
        id: &str,
        generation: u64,
        rating: Rating,
        keys: Vec<FavoriteKey>,
        authority: Option<Arc<crate::accounts::AccountPreviewScope>>,
    ) -> Result<String, AppError> {
        let _entries = self.entries.lock().expect("资源表锁");
        let mut registry = self
            .favorite_previews
            .registry
            .lock()
            .expect("收藏缩略图会话锁");
        if keys.len() > PAGE_LIMIT
            || authority.as_ref().is_some_and(|scope| !scope.is_current())
            || !self.current(generation)
            || registry.pending.as_deref() != Some(id)
        {
            return Err(AppError::cancelled());
        }
        registry.pending = None;
        let (active, _) = watch::channel(true);
        registry.active = Some(Arc::new(Session {
            authority,
            id: id.to_owned(),
            generation,
            rating,
            keys,
            attempted: Mutex::new(Vec::new()),
            active,
        }));
        Ok(id.to_owned())
    }
    #[cfg(test)]
    fn begin_favorite_previews(
        &self,
        generation: u64,
        rating: Rating,
        page: &FavoritePage,
    ) -> Result<String, AppError> {
        let id = self.reserve_favorite_previews(generation)?;
        self.finish_favorite_previews(&id, generation, rating, page)
    }
    fn remove_favorite_preview_leases(&self) {
        self.leases
            .lock()
            .expect("预览租约锁")
            .entries
            .retain(|token, lease| {
                if token.starts_with(PREFIX) {
                    lease.active.send_replace(false);
                    false
                } else {
                    true
                }
            });
    }
    pub fn cancel_favorite_previews(&self, session: &str) {
        let mut entries = self.entries.lock().expect("资源表锁");
        let mut registry = self
            .favorite_previews
            .registry
            .lock()
            .expect("收藏缩略图会话锁");
        if registry.pending.as_deref() == Some(session) {
            registry.pending = None;
        }
        if !registry
            .active
            .as_ref()
            .is_some_and(|active| active.id == session)
        {
            return;
        }
        if let Some(active) = registry.active.take() {
            active.active.send_replace(false);
        }
        entries.retain(|token, _| !token.starts_with(PREFIX));
        self.remove_favorite_preview_leases();
    }
    fn favorite_session(&self, id: &str, key: FavoriteKey) -> Result<Arc<Session>, AppError> {
        key.validate()?;
        if key.post_id > 9_007_199_254_740_991 {
            return Err(AppError::new(
                "lookup_unverified",
                "图片标识超出已验证的源站读取范围，原收藏保留",
            ));
        }
        let registry = self
            .favorite_previews
            .registry
            .lock()
            .expect("收藏缩略图会话锁");
        let session = registry
            .active
            .as_ref()
            .filter(|session| {
                session.id == id
                    && self.current(session.generation)
                    && *session.active.borrow()
                    && session
                        .authority
                        .as_ref()
                        .is_none_or(|scope| scope.is_current())
            })
            .ok_or_else(AppError::cancelled)?;
        if !session.keys.iter().any(|allowed| same_key(*allowed, key)) {
            return Err(AppError::new("resource_denied", "图片不属于当前收藏页"));
        }
        let mut attempted = session.attempted.lock().expect("收藏缩略图请求锁");
        if attempted.iter().any(|old| same_key(*old, key)) {
            return Err(AppError::new(
                "resource_denied",
                "本页缩略图已请求，请重新加载本页",
            ));
        }
        attempted.push(key);
        Ok(session.clone())
    }
    fn register_favorite_preview(
        &self,
        session: &Arc<Session>,
        key: FavoriteKey,
        item: providers::ParsedPost,
        offline: bool,
    ) -> Result<String, AppError> {
        #[cfg(feature = "smoke-test")]
        let offline =
            offline || std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("account-previews");
        if item.post.site != key.site
            || item.post.post_id != key.post_id as u64
            || !session.rating.allows(item.post.content_rating)
        {
            return Err(AppError::contract());
        }
        let mut entries = self.entries.lock().expect("资源表锁");
        let registry = self
            .favorite_previews
            .registry
            .lock()
            .expect("收藏缩略图会话锁");
        if !self.current(session.generation)
            || session
                .authority
                .as_ref()
                .is_some_and(|scope| !scope.is_current())
            || !registry
                .active
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, session))
            || !*session.active.borrow()
        {
            return Err(AppError::cancelled());
        }
        let token = format!("{PREFIX}{}-{}-{}", session.id, key.site.name(), key.post_id);
        entries.insert(
            token.clone(),
            Arc::new(Entry {
                authority: session.authority.clone(),
                generation: session.generation,
                source: if offline {
                    Source::Offline(super::placeholder(item.post.post_id))
                } else {
                    Source::Remote(item.preview_url)
                },
                read_lock: tokio::sync::Mutex::new(()),
            }),
        );
        Ok(token)
    }
    pub async fn load_favorite_preview(
        &self,
        id: &str,
        key: FavoriteKey,
        mode: Mode,
        preference: ConnectionPreference,
        storage: &Storage,
    ) -> Result<String, AppError> {
        self.load_favorite_preview_with(
            id,
            key,
            mode == Mode::Offline,
            storage,
            |rating| async move {
                #[cfg(feature = "smoke-test")]
                if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("account-previews") {
                    if key.post_id == 999 {
                        return Err(AppError::network());
                    }
                    if key.post_id == 998 {
                        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                    }
                    let mut item = providers::lookup::parse(
                        include_bytes!("../../fixtures/yandere-by-id.json"),
                        FavoriteKey {
                            site: crate::core::Site::Yandere,
                            post_id: 1270237,
                        },
                        rating,
                        false,
                    )?;
                    item.post.post_id = key.post_id as u64;
                    return Ok(item);
                }
                providers::lookup::read(
                    &self.client,
                    key,
                    rating,
                    mode == Mode::Offline,
                    preference,
                    self.parsers.clone(),
                )
                .await
                .map(|result| result.post)
            },
        )
        .await
    }
    async fn load_favorite_preview_with<F, Fut>(
        &self,
        id: &str,
        key: FavoriteKey,
        offline: bool,
        storage: &Storage,
        read: F,
    ) -> Result<String, AppError>
    where
        F: FnOnce(Rating) -> Fut,
        Fut: std::future::Future<Output = Result<providers::ParsedPost, AppError>>,
    {
        let _permit = self
            .favorite_previews
            .slots
            .try_acquire()
            .map_err(|_| AppError::new("busy", "收藏缩略图读取繁忙，请稍后重新加载"))?;
        let session = self.favorite_session(id, key)?;
        if offline && session.authority.is_some() {
            return Err(AppError::cancelled());
        }
        let mut cancelled = session.active.subscribe();
        let mut generation = self.generation.subscribe();
        if !*cancelled.borrow() || *generation.borrow() != session.generation {
            return Err(AppError::cancelled());
        }
        let item = tokio::select! {
            _ = cancelled.changed() => return Err(AppError::cancelled()),
            _ = generation.changed() => return Err(AppError::cancelled()),
            _ = async {if let Some(scope)=&session.authority{scope.cancelled().await;}else{std::future::pending::<()>().await;}} => return Err(AppError::cancelled()),
            result = async {
                self.check_preview_key(&session,storage,key).await?;
                let item = read(session.rating).await?;
                self.check_preview_key(&session,storage,key).await?;
                Ok(item)
            } => result?,
        };
        self.register_favorite_preview(&session, key, item, offline)
    }
    async fn check_preview_key(
        &self,
        session: &Session,
        storage: &Storage,
        key: FavoriteKey,
    ) -> Result<(), AppError> {
        if storage.settings().await?.rating != session.rating {
            return Err(AppError::cancelled());
        }
        if let Some(scope) = &session.authority {
            scope.check_key(storage, key, session.rating).await?;
        } else if !storage.is_favorite(key).await? {
            return Err(AppError::cancelled());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{ContentRating, Site},
        storage::LocalFavorite,
    };
    struct TestDirectory(std::path::PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-favorite-previews-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    fn key(id: i64) -> FavoriteKey {
        FavoriteKey {
            site: Site::Yandere,
            post_id: id,
        }
    }
    fn item() -> providers::ParsedPost {
        providers::lookup::parse(
            include_bytes!("../../fixtures/yandere-by-id.json"),
            key(1270237),
            Rating::All,
            false,
        )
        .unwrap()
    }
    fn page(ids: &[i64]) -> FavoritePage {
        FavoritePage {
            items: ids
                .iter()
                .map(|id| LocalFavorite {
                    favorite_id: *id,
                    site: Site::Yandere,
                    post_id: *id,
                    width: 4000,
                    height: 2250,
                    uploader: String::new(),
                    content_rating: ContentRating::Safe,
                    aggregate_score: 3,
                    tags: vec![],
                })
                .collect(),
            next_before: None,
        }
    }
    async fn account_fixture(storage: &Storage) -> crate::accounts::AccountCollections {
        use crate::{accounts::*, auth::*, storage::mirror::ScanCoverage};
        let manager = AccountCollections::new(storage.clone());
        let attempt = manager.begin_login(Site::Yandere, Some(101)).await.unwrap();
        let identity = AccountIdentity {
            site: Site::Yandere,
            remote_user_id: 101,
        };
        manager
            .complete_login(attempt, IdentityEvidence::Authenticated(identity.clone()))
            .await
            .unwrap();
        let scan = manager
            .begin_scan(Site::Yandere, ScanCoverage::Filtered)
            .await
            .unwrap();
        let rules = VoteSemantics::new(Site::Yandere, vec![2, 3], Some(3)).unwrap();
        manager
            .apply_page(
                &scan,
                CollectionPageEvidence {
                    account: identity,
                    page: 1,
                    has_next: false,
                    items: vec![CollectionPostEvidence {
                        post: item().post.into(),
                        vote: VoteObservation::Confirmed {
                            score: 3,
                            favorite: None,
                        },
                    }],
                },
                &rules,
            )
            .await
            .unwrap();
        manager
    }
    async fn account_page(
        manager: &crate::accounts::AccountCollections,
    ) -> (
        crate::storage::mirror::MirrorPage,
        Arc<crate::accounts::AccountPreviewScope>,
    ) {
        manager
            .preview_page(
                Site::Yandere,
                crate::storage::mirror::MirrorQuery {
                    rating: Rating::All,
                    favorites_only: true,
                    before: None,
                    limit: 24,
                },
            )
            .await
            .unwrap()
    }
    #[tokio::test]
    async fn account_membership_is_independent_and_logout_revokes_existing_lease() {
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        let manager = account_fixture(&storage).await;
        let (page, scope) = account_page(&manager).await;
        assert!(!storage.is_favorite(key(1270237)).await.unwrap());
        scope
            .check_key(&storage, key(1270237), Rating::All)
            .await
            .unwrap();
        assert!(
            scope
                .check_key(&storage, key(999), Rating::All)
                .await
                .is_err()
        );
        assert!(
            scope
                .check_key(
                    &storage,
                    FavoriteKey {
                        site: Site::Konachan,
                        post_id: 1270237
                    },
                    Rating::All
                )
                .await
                .is_err()
        );
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources.reserve_favorite_previews(1).unwrap();
        resources
            .finish_account_previews(&id, 1, Rating::All, &page, scope.clone())
            .unwrap();
        let token = resources
            .load_favorite_preview_with(&id, key(1270237), false, &storage, |_| async {
                Ok(item())
            })
            .await
            .unwrap();
        let lease = resources.acquire_preview(&token).unwrap();
        manager.logout(Site::Yandere).await.unwrap();
        assert!(!scope.is_current());
        assert!(resources.acquire_preview(&token).is_err());
        assert!(resources.read(&lease).await.is_err());
        assert!(
            resources
                .set_preview_priority(&lease, crate::resources::PreviewPriority::Visible, 1)
                .is_err()
        );
        assert!(resources.preview_failure(&lease).is_err());
        assert!(!storage.is_favorite(key(1270237)).await.unwrap());
        assert_eq!(resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn account_reconnect_drops_pending_anonymous_lookup_and_releases_slot() {
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        let manager = account_fixture(&storage).await;
        let (page, scope) = account_page(&manager).await;
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources.reserve_favorite_previews(1).unwrap();
        resources
            .finish_account_previews(&id, 1, Rating::All, &page, scope.clone())
            .unwrap();
        let (started, wait) = tokio::sync::oneshot::channel();
        let reading =
            resources.load_favorite_preview_with(&id, key(1270237), false, &storage, |_| async {
                started.send(()).unwrap();
                std::future::pending().await
            });
        let reconnect = async {
            wait.await.unwrap();
            manager.begin_login(Site::Yandere, Some(202)).await.unwrap();
        };
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(reading, reconnect)
        })
        .await
        .unwrap();
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert_eq!(resources.favorite_previews.slots.available_permits(), 2);
        assert!(!scope.is_current());
        assert!(resources.favorite_session(&id, key(1270237)).is_err());
        assert!(resources.entries.lock().unwrap().is_empty());
    }
    #[tokio::test]
    async fn account_favorite_removed_during_lookup_discards_late_result() {
        use crate::auth::{AccountIdentity, VoteEvidence, VoteObservation, VoteSemantics};
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        let manager = account_fixture(&storage).await;
        let (page, scope) = account_page(&manager).await;
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources.reserve_favorite_previews(1).unwrap();
        resources
            .finish_account_previews(&id, 1, Rating::All, &page, scope)
            .unwrap();
        let result = resources
            .load_favorite_preview_with(&id, key(1270237), false, &storage, |_| async {
                let check = manager
                    .begin_verification(Site::Yandere, 1270237)
                    .await
                    .unwrap();
                manager
                    .apply_verification(
                        &check,
                        VoteEvidence {
                            account: AccountIdentity {
                                site: Site::Yandere,
                                remote_user_id: 101,
                            },
                            post_id: 1270237,
                            observation: VoteObservation::Confirmed {
                                score: 2,
                                favorite: None,
                            },
                        },
                        &VoteSemantics::new(Site::Yandere, vec![2, 3], Some(3)).unwrap(),
                    )
                    .await
                    .unwrap();
                Ok(item())
            })
            .await;
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert!(resources.entries.lock().unwrap().is_empty());
        assert!(account_page(&manager).await.0.items.is_empty());
        assert!(!storage.is_favorite(key(1270237)).await.unwrap());
    }
    #[tokio::test]
    async fn account_logout_drops_inflight_image_body_and_shared_member() {
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        let manager = account_fixture(&storage).await;
        let (page, scope) = account_page(&manager).await;
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources.reserve_favorite_previews(1).unwrap();
        resources
            .finish_account_previews(&id, 1, Rating::All, &page, scope)
            .unwrap();
        let token = resources
            .load_favorite_preview_with(&id, key(1270237), false, &storage, |_| async {
                Ok(item())
            })
            .await
            .unwrap();
        let lease = resources.acquire_preview(&token).unwrap();
        let (started, wait) = tokio::sync::oneshot::channel();
        let reading = resources.read_with_fetch(
            &lease,
            |_| async {
                started.send(()).unwrap();
                std::future::pending().await
            },
            |_| async { panic!("缩略图不读原图") },
        );
        let logout = async {
            wait.await.unwrap();
            manager.logout(Site::Yandere).await.unwrap();
        };
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(reading, logout)
        })
        .await
        .unwrap();
        assert_eq!(result.unwrap_err().code, "cancelled");
        let stats = resources.preview_read_stats();
        // 注册表保留一个不拥有正文的弱引用，活动读取与成员必须为零。
        assert_eq!(stats.shared_read_registrations, Some(1));
        assert_eq!(stats.shared_reads_active, Some(0));
        assert_eq!(stats.shared_read_members, Some(0));
        assert_eq!(stats.memory_cache_entries, Some(0));
    }
    #[test]
    fn late_database_snapshot_cannot_replace_new_page_and_cancelled_reservation_cannot_finish() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let old = resources.reserve_favorite_previews(1).unwrap();
        let new = resources.reserve_favorite_previews(1).unwrap();
        resources
            .finish_favorite_previews(&new, 1, Rating::All, &page(&[1270237]))
            .unwrap();
        assert!(
            resources
                .finish_favorite_previews(&old, 1, Rating::All, &page(&[1]))
                .is_err()
        );
        resources.cancel_favorite_previews(&old);
        resources.favorite_session(&new, key(1270237)).unwrap();
        let pending = resources.reserve_favorite_previews(1).unwrap();
        resources.cancel_favorite_previews(&pending);
        assert!(
            resources
                .finish_favorite_previews(&pending, 1, Rating::All, &page(&[1]))
                .is_err()
        );
    }
    #[test]
    fn page_scope_rejects_unlisted_duplicates_big_ids_and_oversized_pages() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        assert!(
            resources
                .begin_favorite_previews(0, Rating::All, &page(&[]))
                .is_err()
        );
        assert!(
            resources
                .begin_favorite_previews(1, Rating::All, &page(&(1..=25).collect::<Vec<_>>()))
                .is_err()
        );
        let id = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237, i64::MAX]))
            .unwrap();
        assert!(resources.favorite_session(&id, key(4)).is_err());
        assert!(resources.favorite_session(&id, key(i64::MAX)).is_err());
        assert!(
            resources
                .favorite_session(
                    &id,
                    FavoriteKey {
                        site: Site::Konachan,
                        post_id: 1270237
                    }
                )
                .is_err()
        );
        resources.favorite_session(&id, key(1270237)).unwrap();
        assert!(resources.favorite_session(&id, key(1270237)).is_err());
    }
    #[tokio::test]
    async fn old_cancel_and_late_results_cannot_revoke_new_page_or_business_resources() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let lookup = resources
            .register_lookup(1, *resources.lookup.borrow(), item(), true)
            .unwrap();
        let id = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237]))
            .unwrap();
        let session = resources.favorite_session(&id, key(1270237)).unwrap();
        let token = resources
            .register_favorite_preview(&session, key(1270237), item(), true)
            .unwrap();
        let lease = resources.acquire_preview(&token).unwrap();
        assert!(!resources.read(&lease).await.unwrap().0.is_empty());
        assert!(resources.trusted_post(&token).is_err());
        let next = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237]))
            .unwrap();
        assert!(!*session.active.borrow());
        assert!(resources.read(&lease).await.is_err());
        assert!(resources.acquire_preview(&token).is_err());
        assert!(
            resources
                .register_favorite_preview(&session, key(1270237), item(), true)
                .is_err()
        );
        resources.cancel_favorite_previews(&id);
        let current = resources.favorite_session(&next, key(1270237)).unwrap();
        let current_token = resources
            .register_favorite_preview(&current, key(1270237), item(), true)
            .unwrap();
        assert!(resources.acquire_preview(&current_token).is_ok());
        assert!(resources.trusted_post(&lookup.preview_token).is_ok());
        resources.cancel_favorite_previews(&next);
        assert!(resources.acquire_preview(&current_token).is_err());
        assert!(resources.trusted_post(&lookup.preview_token).is_ok());
    }
    #[test]
    fn wrong_identity_rating_and_new_search_reject_registration() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources
            .begin_favorite_previews(1, Rating::Safe, &page(&[1270237]))
            .unwrap();
        let session = resources.favorite_session(&id, key(1270237)).unwrap();
        assert!(
            resources
                .register_favorite_preview(&session, key(1), item(), false)
                .is_err()
        );
        let mut wrong_rating = item();
        wrong_rating.post.content_rating = ContentRating::Unknown;
        assert!(
            resources
                .register_favorite_preview(&session, key(1270237), wrong_rating, false)
                .is_err()
        );
        resources.begin(2).unwrap();
        assert!(
            resources
                .register_favorite_preview(&session, key(1270237), item(), false)
                .is_err()
        );
        assert!(resources.favorite_session(&id, key(1270237)).is_err());
    }
    #[tokio::test]
    async fn offline_read_checks_membership_and_never_writes_metadata() {
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        storage.add_favorite(item().post).await.unwrap();
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237]))
            .unwrap();
        let token = resources
            .load_favorite_preview(
                &id,
                key(1270237),
                Mode::Offline,
                ConnectionPreference::Auto,
                &storage,
            )
            .await
            .unwrap();
        let lease = resources.acquire_preview(&token).unwrap();
        assert!(!resources.read(&lease).await.unwrap().0.is_empty());
        let id = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237]))
            .unwrap();
        storage.remove_favorite(key(1270237)).await.unwrap();
        assert!(
            resources
                .load_favorite_preview(
                    &id,
                    key(1270237),
                    Mode::Offline,
                    ConnectionPreference::Auto,
                    &storage
                )
                .await
                .is_err()
        );
        assert!(!storage.is_favorite(key(1270237)).await.unwrap());
        assert_eq!(resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn two_pending_requests_are_dropped_on_cancel_and_slots_recover() {
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        for id in 1..=3 {
            let mut post = item().post;
            post.post_id = id;
            storage.add_favorite(post).await.unwrap();
        }
        let resources = Arc::new(Resources::new().unwrap());
        resources.begin(1).unwrap();
        let session = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1, 2, 3]))
            .unwrap();
        let (started, mut received) = tokio::sync::mpsc::channel(2);
        let dropped = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        struct Dropped(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let mut tasks = Vec::new();
        for id in 1..=2 {
            let resources = resources.clone();
            let storage = storage.clone();
            let session = session.clone();
            let started = started.clone();
            let dropped = dropped.clone();
            tasks.push(tokio::spawn(async move {
                resources
                    .load_favorite_preview_with(&session, key(id), true, &storage, |_| async move {
                        let _guard = Dropped(dropped);
                        started.send(()).await.unwrap();
                        std::future::pending().await
                    })
                    .await
            }));
        }
        for _ in 0..2 {
            tokio::time::timeout(std::time::Duration::from_secs(5), received.recv())
                .await
                .unwrap()
                .unwrap();
        }
        let error = resources
            .load_favorite_preview_with(&session, key(3), true, &storage, |_| async {
                panic!("第三项不得启动读取")
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "busy");
        resources.cancel_favorite_previews(&session);
        for task in tasks {
            assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        }
        assert_eq!(dropped.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(resources.favorite_previews.slots.available_permits(), 2);
    }
    #[tokio::test]
    async fn membership_removed_or_rating_changed_during_read_discards_result() {
        let folder = TestDirectory::new();
        let storage = Storage::start(folder.0.clone()).unwrap();
        storage.add_favorite(item().post).await.unwrap();
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let id = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237]))
            .unwrap();
        let error = resources
            .load_favorite_preview_with(&id, key(1270237), true, &storage, |_| async {
                storage.remove_favorite(key(1270237)).await.unwrap();
                Ok(item())
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "cancelled");
        assert!(resources.entries.lock().unwrap().is_empty());
        storage.add_favorite(item().post).await.unwrap();
        let id = resources
            .begin_favorite_previews(1, Rating::All, &page(&[1270237]))
            .unwrap();
        let error = resources
            .load_favorite_preview_with(&id, key(1270237), true, &storage, |_| async {
                storage.save_rating(Rating::Safe).await.unwrap();
                Ok(item())
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "cancelled");
        assert!(resources.entries.lock().unwrap().is_empty());
        assert!(storage.is_favorite(key(1270237)).await.unwrap());
    }
}
