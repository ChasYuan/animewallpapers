//! 规范化Future驱动的同步协调器；仅供模拟及后续Provider接入，无HTTP／IPC入口。
use super::{AccountCollections, READ_TIMEOUT, Sessions, index};
use crate::{
    auth::{
        AccountIdentity, AccountRead, RemoteVoteState, VoteEvidence, VoteObservation, VoteSemantics,
    },
    core::{AppError, Site},
    storage::{
        mirror::MirrorSession,
        sync_queue::{SyncDecision, SyncHistoryReview, SyncOperation, SyncPage, SyncProbe},
    },
};
use std::{
    future::Future,
    sync::{Arc, Weak},
    time::{Duration, SystemTime},
};
use tokio::{sync::watch, time::Instant};

const INTENT_LIFETIME: Duration = Duration::from_secs(5 * 60);

pub(super) struct ActiveSync {
    lifetime: Weak<()>,
    probe: SyncProbe,
}

impl AccountCollections {
    pub(crate) async fn sync_readback_required(
        &self,
        site: Site,
        post_id: u64,
    ) -> Result<bool, AppError> {
        let mut active = self.sync_active.lock().await;
        if active[index(site)]
            .as_ref()
            .is_some_and(|op| op.lifetime.upgrade().is_none())
        {
            self.recover_sync_locked(&mut active[index(site)]).await?;
        }
        let sessions = self.sessions.lock().await;
        self.storage
            .sync_readback_required(Self::mirror_session(&sessions, site)?, post_id)
            .await
    }
    async fn recover_sync_locked(&self, slot: &mut Option<ActiveSync>) -> Result<(), AppError> {
        if let Some(active) = slot {
            if active.lifetime.upgrade().is_some() {
                return Err(AppError::new("sync_busy", "此站上次同步操作尚未退出"));
            }
            match self.storage.abandon_sync_probe(active.probe.clone()).await {
                Ok(()) => {}
                Err(error) if error.code == "cancelled" => {}
                Err(error) => return Err(error),
            }
        }
        *slot = None;
        Ok(())
    }
    pub async fn queue_sync_vote(
        &self,
        site: Site,
        post_id: u64,
        target: i32,
        base: i32,
        rules: &VoteSemantics,
    ) -> Result<SyncIntent, AppError> {
        let expires = Instant::now() + INTENT_LIFETIME;
        let issued_wall = SystemTime::now();
        let mut active = self.sync_active.lock().await;
        self.recover_sync_locked(&mut active[index(site)]).await?;
        let sessions = self.sessions.lock().await;
        let read = sessions.auth.account_read(site)?;
        // 复用站点评分／收藏规范化，不为两站假定统一范围。
        for score in [target, base] {
            sessions.auth.complete_vote_read(
                sessions.auth.vote_read(site, post_id)?,
                VoteEvidence {
                    account: read.account().clone(),
                    post_id,
                    observation: VoteObservation::Confirmed {
                        score,
                        favorite: None,
                    },
                },
                rules,
            )?;
        }
        let session = Self::mirror_session(&sessions, site)?;
        let operation = self
            .storage
            .enqueue_sync_vote(session.clone(), post_id, target, base)
            .await?;
        Ok(SyncIntent {
            owner: self.owner.clone(),
            read,
            session,
            operation,
            expires,
            issued_wall,
        })
    }
    pub async fn sync_queue_page(
        &self,
        site: Site,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncPage, AppError> {
        self.sync_queue_page_with(site, after, limit, false, None)
            .await
    }
    pub async fn unresolved_sync_queue_page(
        &self,
        site: Site,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncPage, AppError> {
        self.sync_queue_page_with(site, after, limit, true, None)
            .await
    }
    pub async fn post_sync_queue_page(
        &self,
        site: Site,
        post_id: u64,
        after: Option<i64>,
        limit: u32,
        unresolved_only: bool,
    ) -> Result<SyncPage, AppError> {
        self.sync_queue_page_with(site, after, limit, unresolved_only, Some(post_id))
            .await
    }
    async fn sync_queue_page_with(
        &self,
        site: Site,
        after: Option<i64>,
        limit: u32,
        unresolved_only: bool,
        post_id: Option<u64>,
    ) -> Result<SyncPage, AppError> {
        let mut active = self.sync_active.lock().await;
        if active[index(site)]
            .as_ref()
            .is_some_and(|op| op.lifetime.upgrade().is_none())
        {
            self.recover_sync_locked(&mut active[index(site)]).await?;
        }
        let sessions = self.sessions.lock().await;
        let session = Self::mirror_session(&sessions, site)?;
        if let Some(post_id) = post_id {
            self.storage
                .post_sync_operations(session, post_id, after, limit, unresolved_only)
                .await
        } else if unresolved_only {
            self.storage
                .unresolved_sync_operations(session, after, limit)
                .await
        } else {
            self.storage.sync_operations(session, after, limit).await
        }
    }
    pub async fn review_sync_history(
        &self,
        site: Site,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncHistoryReview, AppError> {
        let mut active = self.sync_active.lock().await;
        self.recover_sync_locked(&mut active[index(site)]).await?;
        let sessions = self.sessions.lock().await;
        self.storage
            .review_confirmed_sync_history(Self::mirror_session(&sessions, site)?, after, limit)
            .await
    }
    /// 本地明确清理，无网络副作用；存活同步先退出，丢弃调用先恢复。
    pub async fn clear_sync_history(&self, review: SyncHistoryReview) -> Result<u32, AppError> {
        let site = review.site();
        let mut active = self.sync_active.lock().await;
        self.recover_sync_locked(&mut active[index(site)]).await?;
        let sessions = self.sessions.lock().await;
        // 存储令牌再检查会话代次；这里同时要求本协调器具有当前认证。
        Self::mirror_session(&sessions, site)?;
        self.storage.clear_confirmed_sync_history(review).await
    }
    pub async fn cancel_sync(&self, cancel: &SyncCancellation) -> Result<(), AppError> {
        if !Arc::ptr_eq(&self.owner, &cancel.owner) {
            return Err(AppError::cancelled());
        }
        let site = cancel.read.account().site;
        let mut active = self.sync_active.lock().await;
        if active[index(site)]
            .as_ref()
            .is_some_and(|op| op.lifetime.upgrade().is_none())
        {
            self.recover_sync_locked(&mut active[index(site)]).await?;
        }
        let sessions = self.sessions.lock().await;
        if sessions.auth.validate_account_read(&cancel.read).is_err() {
            return Ok(());
        }
        if let Some(op) = &active[index(site)] {
            if op.probe.operation().operation_id == cancel.operation_id
                && op.probe.operation().revision == cancel.revision
            {
                self.cancellations[index(site)].send_replace(());
            }
        } else {
            // 尚未启动的明确目标也可取消；旧取消不能暂停合并后的新目标。
            let probe = match self
                .storage
                .begin_sync_probe(cancel.session.clone(), cancel.operation_id)
                .await
            {
                Ok(probe) => probe,
                Err(error) if error.code == "cancelled" || error.code == "sync_unresolved" => {
                    return Ok(());
                }
                Err(error) => return Err(error),
            };
            if probe.operation().revision == cancel.revision {
                self.storage.abandon_sync_probe(probe).await?;
            }
        }
        Ok(())
    }
    async fn normalized_sync(
        &self,
        intent: &SyncIntent,
        evidence: VoteEvidence,
        rules: &VoteSemantics,
    ) -> Result<RemoteVoteState, AppError> {
        let sessions = self.sessions.lock().await;
        validate(self, &sessions, intent)?;
        sessions.auth.complete_vote_read(
            sessions
                .auth
                .vote_read(intent.read.account().site, intent.operation.post_id)?,
            evidence,
            rules,
        )
    }
    async fn finish_sync(
        &self,
        site: Site,
        lifetime: &Arc<()>,
        result: Result<SyncOutcome, AppError>,
        intent: &SyncIntent,
    ) -> Result<SyncOutcome, AppError> {
        let mut active = self.sync_active.lock().await;
        let slot = &mut active[index(site)];
        if let Some(op) = slot {
            if !op.lifetime.ptr_eq(&Arc::downgrade(lifetime)) {
                return Err(AppError::cancelled());
            }
            match self.storage.abandon_sync_probe(op.probe.clone()).await {
                Ok(()) => {}
                Err(error) if error.code == "cancelled" => {}
                Err(error) => return Err(error),
            }
            // 迟到的拒绝必须先复核原会话，不能退出后来认证的账号。
            if result
                .as_ref()
                .is_err_and(|error| error.code == "credentials_rejected")
            {
                let mut sessions = self.sessions.lock().await;
                validate(self, &sessions, intent)?;
                self.logout_session(&mut sessions, site).await?;
            }
        }
        *slot = None;
        result
    }
    /// 单次明确操作：前置核验→持久提交→发送→持久unknown→只读核验；无自动重试。
    pub async fn run_sync<F, R, W, S>(
        &self,
        intent: SyncIntent,
        rules: &VoteSemantics,
        read: F,
        write: W,
    ) -> Result<SyncOutcome, AppError>
    where
        F: FnMut(SyncReadRequest) -> R,
        R: Future<Output = Result<VoteEvidence, AppError>>,
        W: FnOnce(SyncWriteRequest) -> S,
        S: Future<Output = Result<(), AppError>>,
    {
        self.run_sync_with(intent, rules, read, write, READ_TIMEOUT)
            .await
    }
    pub async fn run_sync_with_timeout<F, R, W, S>(
        &self,
        intent: SyncIntent,
        rules: &VoteSemantics,
        read: F,
        write: W,
        timeout: Duration,
    ) -> Result<SyncOutcome, AppError>
    where
        F: FnMut(SyncReadRequest) -> R,
        R: Future<Output = Result<VoteEvidence, AppError>>,
        W: FnOnce(SyncWriteRequest) -> S,
        S: Future<Output = Result<(), AppError>>,
    {
        self.run_sync_with(intent, rules, read, write, timeout)
            .await
    }
    async fn run_sync_with<F, R, W, S>(
        &self,
        intent: SyncIntent,
        rules: &VoteSemantics,
        mut read: F,
        write: W,
        timeout: Duration,
    ) -> Result<SyncOutcome, AppError>
    where
        F: FnMut(SyncReadRequest) -> R,
        R: Future<Output = Result<VoteEvidence, AppError>>,
        W: FnOnce(SyncWriteRequest) -> S,
        S: Future<Output = Result<(), AppError>>,
    {
        let site = intent.read.account().site;
        let lifetime = Arc::new(());
        let _permit = self.read_slot(site)?;
        let (mut changes, probe) = {
            let mut active = self.sync_active.lock().await;
            self.recover_sync_locked(&mut active[index(site)]).await?;
            let sessions = self.sessions.lock().await;
            validate(self, &sessions, &intent)?;
            let probe = self
                .storage
                .begin_sync_probe(intent.session.clone(), intent.operation.operation_id)
                .await?;
            if probe.operation().revision != intent.operation.revision {
                return Err(AppError::cancelled());
            }
            active[index(site)] = Some(ActiveSync {
                lifetime: Arc::downgrade(&lifetime),
                probe: probe.clone(),
            });
            (self.cancellations[index(site)].subscribe(), probe)
        };
        let result = async {
            if rules.site() != site {
                return Err(AppError::contract());
            }
            {
                let sessions = self.sessions.lock().await;
                validate(self, &sessions, &intent)?;
                for score in [
                    Some(intent.operation.target_vote),
                    intent.operation.base_vote,
                ]
                .into_iter()
                .flatten()
                {
                    sessions.auth.complete_vote_read(
                        sessions.auth.vote_read(site, intent.operation.post_id)?,
                        VoteEvidence {
                            account: intent.read.account().clone(),
                            post_id: intent.operation.post_id,
                            observation: VoteObservation::Confirmed {
                                score,
                                favorite: None,
                            },
                        },
                        rules,
                    )?;
                }
            }
            if !intent.is_fresh() {
                return Err(expired());
            }
            let request = SyncReadRequest {
                account: intent.read.account().clone(),
                post_id: intent.operation.post_id,
            };
            let evidence = network(&mut changes, timeout, Some(intent.expires), async {
                read(request.clone()).await
            })
            .await?;
            let found = self.normalized_sync(&intent, evidence, rules).await?;
            let decision = {
                let sessions = self.sessions.lock().await;
                validate(self, &sessions, &intent)?;
                if !intent.is_fresh() {
                    return Err(expired());
                }
                self.storage.reconcile_sync_vote(probe, found).await?
            };
            let ticket = match decision {
                SyncDecision::Submit(ticket) => ticket,
                other => return outcome(other),
            };
            // 再次检查取消／期限，再poll写入Future；持久提交之后任何不确定退出均留unknown。
            let sent = network(&mut changes, timeout, Some(intent.expires), async {
                {
                    let sessions = self.sessions.lock().await;
                    validate(self, &sessions, &intent)?;
                }
                if !intent.is_fresh() {
                    return Err(expired());
                }
                write(SyncWriteRequest {
                    account: request.account.clone(),
                    post_id: request.post_id,
                    target_vote: ticket.operation().target_vote,
                })
                .await
            })
            .await;
            self.storage.sync_submission_finished(ticket).await?;
            sent?;
            let post_probe = self
                .storage
                .begin_sync_probe(intent.session.clone(), intent.operation.operation_id)
                .await?;
            let evidence =
                network(&mut changes, timeout, None, async { read(request).await }).await?;
            let found = self.normalized_sync(&intent, evidence, rules).await?;
            let sessions = self.sessions.lock().await;
            validate(self, &sessions, &intent)?;
            outcome(self.storage.inspect_sync_vote(post_probe, found).await?)
        }
        .await;
        self.finish_sync(site, &lifetime, result, &intent).await
    }
    /// 只读恢复入口；没有写闭包，也不能从pending核验生成提交许可。
    pub async fn inspect_sync<F, R>(
        &self,
        site: Site,
        id: i64,
        rules: &VoteSemantics,
        read: F,
    ) -> Result<SyncOutcome, AppError>
    where
        F: FnOnce(SyncReadRequest) -> R,
        R: Future<Output = Result<VoteEvidence, AppError>>,
    {
        self.inspect_sync_with_timeout(site, id, rules, READ_TIMEOUT, read)
            .await
    }
    pub(crate) async fn inspect_sync_with_timeout<F, R>(
        &self,
        site: Site,
        id: i64,
        rules: &VoteSemantics,
        timeout: Duration,
        read: F,
    ) -> Result<SyncOutcome, AppError>
    where
        F: FnOnce(SyncReadRequest) -> R,
        R: Future<Output = Result<VoteEvidence, AppError>>,
    {
        if timeout.is_zero() || timeout > INTENT_LIFETIME {
            return Err(AppError::new("invalid_input", "同步核验预算无效"));
        }
        let lifetime = Arc::new(());
        let _permit = self.read_slot(site)?;
        let (intent, probe, mut changes) = {
            let mut active = self.sync_active.lock().await;
            self.recover_sync_locked(&mut active[index(site)]).await?;
            let sessions = self.sessions.lock().await;
            let session = Self::mirror_session(&sessions, site)?;
            let probe = self.storage.begin_sync_probe(session.clone(), id).await?;
            let intent = SyncIntent {
                owner: self.owner.clone(),
                read: sessions.auth.account_read(site)?,
                session,
                operation: probe.operation().clone(),
                expires: Instant::now() + timeout,
                issued_wall: SystemTime::now(),
            };
            active[index(site)] = Some(ActiveSync {
                lifetime: Arc::downgrade(&lifetime),
                probe: probe.clone(),
            });
            (intent, probe, self.cancellations[index(site)].subscribe())
        };
        let result = async {
            if rules.site() != site {
                return Err(AppError::contract());
            }
            let evidence = network(&mut changes, timeout, None, async {
                read(SyncReadRequest {
                    account: intent.read.account().clone(),
                    post_id: intent.operation.post_id,
                })
                .await
            })
            .await?;
            let found = self.normalized_sync(&intent, evidence, rules).await?;
            let sessions = self.sessions.lock().await;
            validate(self, &sessions, &intent)?;
            outcome(self.storage.inspect_sync_vote(probe, found).await?)
        }
        .await;
        self.finish_sync(site, &lifetime, result, &intent).await
    }
}

/// 明确目标的短时许可；不可反序列化、不可复制，不从持久队列自动恢复。
pub struct SyncIntent {
    owner: Arc<()>,
    read: AccountRead,
    session: MirrorSession,
    operation: SyncOperation,
    expires: Instant,
    issued_wall: SystemTime,
}
impl SyncIntent {
    fn is_fresh(&self) -> bool {
        fresh_at(
            self.issued_wall,
            self.expires,
            Instant::now(),
            SystemTime::now(),
        )
    }
    pub fn operation(&self) -> &SyncOperation {
        &self.operation
    }
    pub fn cancellation(&self) -> SyncCancellation {
        SyncCancellation {
            owner: self.owner.clone(),
            read: self.read.clone(),
            session: self.session.clone(),
            operation_id: self.operation.operation_id,
            revision: self.operation.revision,
        }
    }
}
fn fresh_at(issued: SystemTime, expires: Instant, monotonic: Instant, wall: SystemTime) -> bool {
    // Instant的休眠语义因平台而异；墙钟超期或早于签发时保守要求重新确认。
    monotonic < expires
        && wall
            .duration_since(issued)
            .is_ok_and(|elapsed| elapsed < INTENT_LIFETIME)
}
#[derive(Clone)]
pub struct SyncCancellation {
    owner: Arc<()>,
    read: AccountRead,
    session: MirrorSession,
    operation_id: i64,
    revision: i64,
}
#[derive(Clone, Debug)]
pub struct SyncReadRequest {
    pub account: AccountIdentity,
    pub post_id: u64,
}
#[derive(Debug)]
pub struct SyncWriteRequest {
    pub account: AccountIdentity,
    pub post_id: u64,
    pub target_vote: i32,
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncOutcome {
    Confirmed,
    Conflict,
    Unknown,
    RetryRequired,
}
fn outcome(decision: SyncDecision) -> Result<SyncOutcome, AppError> {
    match decision {
        SyncDecision::Confirmed => Ok(SyncOutcome::Confirmed),
        SyncDecision::Conflict => Ok(SyncOutcome::Conflict),
        SyncDecision::Unknown => Ok(SyncOutcome::Unknown),
        SyncDecision::RetryRequired => Ok(SyncOutcome::RetryRequired),
        SyncDecision::Submit(_) => Err(AppError::contract()),
    }
}
fn expired() -> AppError {
    AppError::new("sync_expired", "操作确认已过期，请重新读取状态并明确目标")
}
fn validate(
    manager: &AccountCollections,
    sessions: &Sessions,
    intent: &SyncIntent,
) -> Result<(), AppError> {
    if !Arc::ptr_eq(&manager.owner, &intent.owner) {
        return Err(AppError::cancelled());
    }
    sessions.auth.validate_account_read(&intent.read)
}
async fn network<F, T>(
    changes: &mut watch::Receiver<()>,
    timeout: Duration,
    deadline: Option<Instant>,
    response: F,
) -> Result<T, AppError>
where
    F: Future<Output = Result<T, AppError>>,
{
    let has_intent_deadline = deadline.is_some();
    let deadline = deadline.unwrap_or_else(|| Instant::now() + timeout);
    tokio::select! {
        biased;
        _ = changes.changed() => Err(AppError::cancelled()),
        _ = tokio::time::sleep_until(deadline), if has_intent_deadline => Err(expired()),
        result = tokio::time::timeout(timeout, response) => result.unwrap_or_else(|_| Err(AppError::network())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::IdentityEvidence,
        storage::{Storage, sync_queue::SyncState},
    };
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering},
    };
    use tokio::sync::oneshot;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-sync-coordination-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn manager(&self) -> AccountCollections {
            AccountCollections::new(Storage::start(self.0.clone()).unwrap())
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    struct Dropped<'a>(&'a AtomicUsize);
    impl Drop for Dropped<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    fn rules(site: Site) -> VoteSemantics {
        VoteSemantics::new(site, vec![0, 1, 2, 3], Some(3)).unwrap()
    }
    async fn login(manager: &AccountCollections, site: Site, user: u64) {
        let attempt = manager.begin_login(site, Some(user)).await.unwrap();
        manager
            .complete_login(
                attempt,
                IdentityEvidence::Authenticated(AccountIdentity {
                    site,
                    remote_user_id: user,
                }),
            )
            .await
            .unwrap();
    }
    fn evidence(request: SyncReadRequest, score: Option<i32>) -> VoteEvidence {
        VoteEvidence {
            account: request.account,
            post_id: request.post_id,
            observation: match score {
                Some(score) => VoteObservation::Confirmed {
                    score,
                    favorite: None,
                },
                None => VoteObservation::Unknown,
            },
        }
    }
    async fn state(manager: &AccountCollections, site: Site) -> SyncState {
        manager.sync_queue_page(site, None, 48).await.unwrap().items[0].state
    }
    async fn started<F: Future>(future: std::pin::Pin<&mut F>, signal: oneshot::Receiver<()>) {
        tokio::select! { _=signal=>{}, _=future=>panic!("等待中的服务提前结束") }
    }

    #[test]
    fn wall_clock_expiry_or_preissue_time_rejects_intent() {
        let issued = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let start = Instant::now();
        let expires = start + INTENT_LIFETIME;
        assert!(fresh_at(issued, expires, start, issued));
        assert!(fresh_at(
            issued,
            expires,
            start,
            issued + INTENT_LIFETIME - Duration::from_nanos(1)
        ));
        assert!(!fresh_at(issued, expires, expires, issued));
        assert!(!fresh_at(issued, expires, start, issued + INTENT_LIFETIME));
        assert!(!fresh_at(
            issued,
            expires,
            start,
            issued + Duration::from_secs(3600)
        ));
        assert!(!fresh_at(
            issued,
            expires,
            start,
            issued - Duration::from_nanos(1)
        ));
    }

    #[tokio::test]
    async fn inspection_budget_rejects_invalid_values_and_timeout_allows_read_only_retry() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 1, &rules)
            .await
            .unwrap();
        let id = intent.operation().operation_id;
        for budget in [Duration::ZERO, Duration::from_secs(301)] {
            assert_eq!(
                manager
                    .inspect_sync_with_timeout(Site::Yandere, id, &rules, budget, |_| async {
                        panic!("非法预算不能执行读取");
                    })
                    .await
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Pending);
        assert_eq!(
            manager
                .inspect_sync_with_timeout(
                    Site::Yandere,
                    id,
                    &rules,
                    Duration::from_millis(1),
                    |_| std::future::pending()
                )
                .await
                .unwrap_err()
                .code,
            "network"
        );
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Paused);
        assert_eq!(
            manager
                .inspect_sync_with_timeout(
                    Site::Yandere,
                    id,
                    &rules,
                    Duration::from_secs(300),
                    |request| async { Ok(evidence(request, Some(3))) }
                )
                .await
                .unwrap(),
            SyncOutcome::Confirmed
        );
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Confirmed);
    }

    #[tokio::test]
    async fn wall_clock_expired_or_reversed_intent_pauses_without_polling_provider() {
        for reversed in [false, true] {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let rules = rules(Site::Yandere);
            let mut intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            intent.issued_wall = if reversed {
                SystemTime::now() + Duration::from_secs(3600)
            } else {
                SystemTime::now() - INTENT_LIFETIME - Duration::from_secs(1)
            };
            let reads = AtomicUsize::new(0);
            let writes = AtomicUsize::new(0);
            let remote = AtomicI32::new(0);
            let result = manager
                .run_sync(
                    intent,
                    &rules,
                    |request| {
                        reads.fetch_add(1, Ordering::SeqCst);
                        std::future::ready(Ok(evidence(
                            request,
                            Some(remote.load(Ordering::SeqCst)),
                        )))
                    },
                    |request| {
                        writes.fetch_add(1, Ordering::SeqCst);
                        remote.store(request.target_vote, Ordering::SeqCst);
                        std::future::ready(Ok(()))
                    },
                )
                .await;
            assert_eq!(result.unwrap_err().code, "sync_expired");
            assert_eq!(reads.load(Ordering::SeqCst), 0);
            assert_eq!(writes.load(Ordering::SeqCst), 0);
            assert_eq!(state(&manager, Site::Yandere).await, SyncState::Paused);
        }
    }

    #[tokio::test]
    async fn wall_clock_intent_lifetime_starts_before_queue_lock_wait() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let blocker = manager.sync_active.lock().await;
        let pending = manager.queue_sync_vote(Site::Yandere, 42, 3, 0, &rules);
        tokio::pin!(pending);
        tokio::select! {
            biased;
            _ = &mut pending => panic!("队列锁尚未释放"),
            _ = tokio::time::sleep(Duration::from_millis(5)) => {}
        }
        let released = Instant::now();
        let released_wall = SystemTime::now();
        drop(blocker);
        let intent = pending.await.unwrap();
        assert!(intent.expires < released + INTENT_LIFETIME);
        assert!(intent.issued_wall <= released_wall);
    }

    #[tokio::test]
    async fn history_cleanup_waits_for_sync_exit_recovers_abandonment_and_rejects_old_session() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let confirmed = manager
            .queue_sync_vote(Site::Yandere, 41, 3, 0, &rules)
            .await
            .unwrap();
        manager
            .run_sync(
                confirmed,
                &rules,
                |request| std::future::ready(Ok(evidence(request, Some(3)))),
                |_| async { panic!("已达目标不发送") },
            )
            .await
            .unwrap();
        let review = manager
            .review_sync_history(Site::Yandere, None, 48)
            .await
            .unwrap();
        assert_eq!(review.page().items.len(), 1);
        let pending = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let (tx, rx) = oneshot::channel();
        let tx = std::sync::Mutex::new(Some(tx));
        let mut run = Box::pin(manager.run_sync(
            pending,
            &rules,
            |_| async {
                tx.lock().unwrap().take().unwrap().send(()).unwrap();
                std::future::pending().await
            },
            |_| async { panic!("未决前置不发送") },
        ));
        started(run.as_mut(), rx).await;
        assert_eq!(
            manager.clear_sync_history(review).await.unwrap_err().code,
            "sync_busy"
        );
        assert_eq!(
            manager
                .review_sync_history(Site::Yandere, None, 48)
                .await
                .unwrap_err()
                .code,
            "sync_busy"
        );
        drop(run);
        let review = manager
            .review_sync_history(Site::Yandere, None, 48)
            .await
            .unwrap();
        assert_eq!(manager.clear_sync_history(review).await.unwrap(), 1);
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Paused);
        let confirmed = manager
            .queue_sync_vote(Site::Yandere, 43, 3, 0, &rules)
            .await
            .unwrap();
        manager
            .run_sync(
                confirmed,
                &rules,
                |request| std::future::ready(Ok(evidence(request, Some(3)))),
                |_| async { panic!("已达目标不发送") },
            )
            .await
            .unwrap();
        let old = manager
            .review_sync_history(Site::Yandere, None, 48)
            .await
            .unwrap();
        login(&manager, Site::Yandere, 202).await;
        assert_eq!(
            manager.clear_sync_history(old).await.unwrap_err().code,
            "cancelled"
        );
        login(&manager, Site::Yandere, 101).await;
        assert_eq!(
            manager
                .review_sync_history(Site::Yandere, None, 48)
                .await
                .unwrap()
                .page()
                .items
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn explicit_target_is_preflighted_submitted_once_and_only_readback_confirms() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let db = rusqlite::Connection::open(dir.0.join("wallpaper.sqlite3")).unwrap();
        db.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',101,42,0,0)").unwrap();
        let rules = rules(Site::Yandere);
        let remote = AtomicI32::new(0);
        let writes = AtomicUsize::new(0);
        let reads = AtomicUsize::new(0);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let result = manager
            .run_sync(
                intent,
                &rules,
                |request| {
                    reads.fetch_add(1, Ordering::SeqCst);
                    std::future::ready(Ok(evidence(request, Some(remote.load(Ordering::SeqCst)))))
                },
                |request| {
                    assert_eq!(request.account.remote_user_id, 101);
                    assert_eq!(request.post_id, 42);
                    writes.fetch_add(1, Ordering::SeqCst);
                    remote.store(request.target_vote, Ordering::SeqCst);
                    std::future::ready(Ok(()))
                },
            )
            .await
            .unwrap();
        assert_eq!(result, SyncOutcome::Confirmed);
        assert_eq!(writes.load(Ordering::SeqCst), 1);
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Confirmed);
        let mirrored: (i32, bool, bool, i64) = db.query_row(
            "SELECT my_vote,favorite,needs_verification,observation_revision FROM account_mirror WHERE site='yandere' AND remote_user_id=101 AND post_id=42",
            [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).unwrap();
        assert_eq!(mirrored, (3, true, false, 2));
    }

    #[tokio::test]
    async fn mirror_change_during_readback_rejects_stale_evidence_before_and_after_send() {
        for after_send in [false, true] {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let db = rusqlite::Connection::open(dir.0.join("wallpaper.sqlite3")).unwrap();
            db.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',101,42,0,0)").unwrap();
            let rules = rules(Site::Yandere);
            let intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            let reads = AtomicUsize::new(0);
            let writes = AtomicUsize::new(0);
            let error = manager.run_sync(intent, &rules, |request| {
            let index = reads.fetch_add(1, Ordering::SeqCst);
            if index == usize::from(after_send) {
                db.execute_batch("UPDATE account_mirror SET my_vote=2,observation_revision=observation_revision+1").unwrap();
            }
            std::future::ready(Ok(evidence(request, Some(if index == 0 { 0 } else { 3 }))))
        }, |_| {
            assert!(after_send, "迟到前置证据不得创建写入Future");
            writes.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Ok(()))
        }).await.unwrap_err();
            assert_eq!(error.code, "cancelled");
            assert_eq!(writes.load(Ordering::SeqCst), usize::from(after_send));
            assert_eq!(
                state(&manager, Site::Yandere).await,
                if after_send {
                    SyncState::Unknown
                } else {
                    SyncState::Paused
                }
            );
            let vote: i32 = db
                .query_row("SELECT my_vote FROM account_mirror", [], |row| row.get(0))
                .unwrap();
            assert_eq!(vote, 2);
        }
    }
    #[tokio::test]
    async fn known_target_conflict_or_missing_evidence_never_poll_write() {
        for (observed, expected) in [
            (Some(3), SyncOutcome::Confirmed),
            (Some(2), SyncOutcome::Conflict),
            (None, SyncOutcome::Unknown),
        ] {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let rules = rules(Site::Yandere);
            let intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            let result = manager
                .run_sync(
                    intent,
                    &rules,
                    |request| std::future::ready(Ok(evidence(request, observed))),
                    |_| async { panic!("不应创建写入Future") },
                )
                .await
                .unwrap();
            assert_eq!(result, expected);
        }
    }
    #[tokio::test]
    async fn expired_intent_and_expiration_during_preflight_pause_without_write() {
        for during_read in [false, true] {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let rules = rules(Site::Yandere);
            let mut intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            intent.expires = Instant::now()
                + if during_read {
                    Duration::from_millis(10)
                } else {
                    Duration::ZERO
                };
            let reads = AtomicUsize::new(0);
            let dropped = AtomicUsize::new(0);
            let error = manager
                .run_sync(
                    intent,
                    &rules,
                    |_| async {
                        reads.fetch_add(1, Ordering::SeqCst);
                        let _drop = Dropped(&dropped);
                        std::future::pending().await
                    },
                    |_| async { panic!("过期操作不能发送") },
                )
                .await
                .unwrap_err();
            assert_eq!(error.code, "sync_expired");
            assert_eq!(reads.load(Ordering::SeqCst), usize::from(during_read));
            assert_eq!(dropped.load(Ordering::SeqCst), usize::from(during_read));
            assert_eq!(state(&manager, Site::Yandere).await, SyncState::Paused);
        }
    }
    #[tokio::test]
    async fn send_timeout_after_server_commit_leaves_unknown_and_readback_never_resends() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let db = rusqlite::Connection::open(dir.0.join("wallpaper.sqlite3")).unwrap();
        db.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite,needs_verification) VALUES ('yandere',101,42,0,0,0)").unwrap();
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let id = intent.operation().operation_id;
        let remote = AtomicI32::new(0);
        let writes = AtomicUsize::new(0);
        let dropped = AtomicUsize::new(0);
        let error = manager
            .run_sync_with(
                intent,
                &rules,
                |request| {
                    std::future::ready(Ok(evidence(request, Some(remote.load(Ordering::SeqCst)))))
                },
                |request| {
                    let writes = &writes;
                    let remote = &remote;
                    let dropped = &dropped;
                    async move {
                        writes.fetch_add(1, Ordering::SeqCst);
                        remote.store(request.target_vote, Ordering::SeqCst);
                        let _drop = Dropped(dropped);
                        std::future::pending().await
                    }
                },
                Duration::from_millis(10),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "network");
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Unknown);
        assert_eq!(db.query_row("SELECT my_vote,favorite,needs_verification FROM account_mirror WHERE site='yandere' AND remote_user_id=101 AND post_id=42",[],|r|Ok((r.get::<_,i32>(0)?,r.get::<_,bool>(1)?,r.get::<_,bool>(2)?))).unwrap(),(0,false,true));
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        // 模拟旧程序曾漏标记；真正重开数据库后，新协调器只能只读核验旧未知记录。
        drop(manager);
        db.execute("UPDATE account_mirror SET needs_verification=0 WHERE site='yandere' AND remote_user_id=101 AND post_id=42",[]).unwrap();
        drop(crate::storage::Database::open(&dir.0.join("wallpaper.sqlite3")).unwrap());
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        assert!(db.query_row("SELECT needs_verification FROM account_mirror WHERE site='yandere' AND remote_user_id=101 AND post_id=42",[],|r|r.get::<_,bool>(0)).unwrap());
        assert_eq!(
            manager
                .inspect_sync(Site::Yandere, id, &rules, |request| std::future::ready(Ok(
                    evidence(request, Some(remote.load(Ordering::SeqCst)))
                )))
                .await
                .unwrap(),
            SyncOutcome::Confirmed
        );
        assert_eq!(db.query_row("SELECT my_vote,favorite,needs_verification FROM account_mirror WHERE site='yandere' AND remote_user_id=101 AND post_id=42",[],|r|Ok((r.get::<_,i32>(0)?,r.get::<_,bool>(1)?,r.get::<_,bool>(2)?))).unwrap(),(3,true,false));
        assert_eq!(writes.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn remote_zero_after_unknown_preserves_local_favorite_and_committed_image_across_restart()
    {
        use sha2::Digest;
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let path = dir.0.join("saved-local-image.jpg");
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut encoded, image::ImageFormat::Jpeg)
            .unwrap();
        let body = encoded.into_inner();
        std::fs::write(&path, &body).unwrap();
        let checksum = format!("{:x}", sha2::Sha256::digest(&body));
        let db = rusqlite::Connection::open(dir.0.join("wallpaper.sqlite3")).unwrap();
        db.execute_batch("INSERT INTO posts VALUES ('yandere',42,2,2,'模拟投稿者','safe',123); INSERT INTO local_favorites(site,post_id) VALUES ('yandere',42); INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite,needs_verification) VALUES ('yandere',101,42,3,1,0);").unwrap();
        db.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification) VALUES(1,'yandere',42,?1,'completed',?2,?2,?3,2,2,0)",rusqlite::params![path.to_str().unwrap(),body.len() as i64,checksum]).unwrap();
        let preserved = || {
            assert_eq!(std::fs::read(&path).unwrap(), body);
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM local_favorites WHERE site='yandere' AND post_id=42",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                1
            );
            let stored=db.query_row("SELECT destination,sha256,committed_bytes,state FROM downloads WHERE task_id=1",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?))).unwrap();
            assert_eq!(
                stored,
                (
                    path.to_string_lossy().into_owned(),
                    checksum.clone(),
                    body.len() as i64,
                    "completed".into()
                )
            );
            assert_eq!(
                db.query_row("SELECT count(*) FROM downloads", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                1
            );
        };
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 0, 3, &rules)
            .await
            .unwrap();
        let id = intent.operation().operation_id;
        let remote = AtomicI32::new(3);
        let writes = AtomicUsize::new(0);
        let error = manager
            .run_sync(
                intent,
                &rules,
                |request| {
                    std::future::ready(Ok(evidence(request, Some(remote.load(Ordering::SeqCst)))))
                },
                |request| {
                    writes.fetch_add(1, Ordering::SeqCst);
                    remote.store(request.target_vote, Ordering::SeqCst);
                    std::future::ready(Err(AppError::network()))
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "network");
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Unknown);
        preserved();
        drop(manager);
        drop(crate::storage::Database::open(&dir.0.join("wallpaper.sqlite3")).unwrap());
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        preserved();
        assert_eq!(writes.load(Ordering::SeqCst), 1);
        assert_eq!(
            manager
                .inspect_sync(Site::Yandere, id, &rules, |request| std::future::ready(Ok(
                    evidence(request, Some(remote.load(Ordering::SeqCst)))
                )))
                .await
                .unwrap(),
            SyncOutcome::Confirmed
        );
        assert_eq!(db.query_row("SELECT my_vote,favorite,needs_verification FROM account_mirror WHERE site='yandere' AND remote_user_id=101 AND post_id=42",[],|r|Ok((r.get::<_,i32>(0)?,r.get::<_,bool>(1)?,r.get::<_,bool>(2)?))).unwrap(),(0,false,false));
        preserved();
        assert_eq!(writes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn cancellation_drops_actual_write_and_requires_readback_before_new_explicit_retry() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let id = intent.operation().operation_id;
        let cancellation = intent.cancellation();
        let (tx, rx) = oneshot::channel();
        let dropped = AtomicUsize::new(0);
        let mut run = Box::pin(manager.run_sync(
            intent,
            &rules,
            |request| std::future::ready(Ok(evidence(request, Some(0)))),
            |_| async {
                let _drop = Dropped(&dropped);
                tx.send(()).unwrap();
                std::future::pending().await
            },
        ));
        started(run.as_mut(), rx).await;
        assert_eq!(
            manager
                .queue_sync_vote(Site::Yandere, 43, 3, 0, &rules)
                .await
                .err()
                .unwrap()
                .code,
            "sync_busy"
        );
        manager.cancel_sync(&cancellation).await.unwrap();
        assert_eq!(run.await.unwrap_err().code, "cancelled");
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Unknown);
        assert_eq!(
            manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .err()
                .unwrap()
                .code,
            "sync_unresolved"
        );
        assert_eq!(
            manager
                .inspect_sync(Site::Yandere, id, &rules, |request| std::future::ready(Ok(
                    evidence(request, Some(0))
                )))
                .await
                .unwrap(),
            SyncOutcome::RetryRequired
        );
        let retry = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        assert_eq!(
            manager
                .run_sync(
                    retry,
                    &rules,
                    |request| std::future::ready(Ok(evidence(request, Some(3)))),
                    |_| async { panic!("已达目标无需再发") }
                )
                .await
                .unwrap(),
            SyncOutcome::Confirmed
        );
    }
    #[tokio::test]
    async fn abandoned_preflight_send_and_postcheck_recover_on_next_entry_without_restart() {
        for phase in 0..3 {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let rules = rules(Site::Yandere);
            let intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            let id = intent.operation().operation_id;
            let (tx, rx) = oneshot::channel();
            let tx = std::sync::Mutex::new(Some(tx));
            let reads = AtomicUsize::new(0);
            let dropped = AtomicUsize::new(0);
            let mut run = Box::pin(manager.run_sync(
                intent,
                &rules,
                |request| async {
                    let call = reads.fetch_add(1, Ordering::SeqCst);
                    if phase == 0 || (phase == 2 && call == 1) {
                        let _drop = Dropped(&dropped);
                        tx.lock().unwrap().take().unwrap().send(()).unwrap();
                        std::future::pending().await
                    }
                    Ok(evidence(request, Some(0)))
                },
                |_| async {
                    if phase == 1 {
                        let _drop = Dropped(&dropped);
                        tx.lock().unwrap().take().unwrap().send(()).unwrap();
                        std::future::pending().await
                    }
                    Ok(())
                },
            ));
            started(run.as_mut(), rx).await;
            drop(run);
            assert_eq!(dropped.load(Ordering::SeqCst), 1);
            assert_eq!(
                state(&manager, Site::Yandere).await,
                if phase == 0 {
                    SyncState::Paused
                } else {
                    SyncState::Unknown
                }
            );
            assert_eq!(
                manager
                    .inspect_sync(Site::Yandere, id, &rules, |request| std::future::ready(Ok(
                        evidence(request, Some(0))
                    )))
                    .await
                    .unwrap(),
                SyncOutcome::RetryRequired
            );
        }
    }
    #[tokio::test]
    async fn lost_submission_token_reply_and_failed_cleanup_preserve_recoverable_marker() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let (tx, rx) = oneshot::channel();
        let tx = std::sync::Mutex::new(Some(tx));
        let mut run = Box::pin(manager.run_sync(
            intent,
            &rules,
            |_| async {
                tx.lock().unwrap().take().unwrap().send(()).unwrap();
                std::future::pending().await
            },
            |_| async { panic!("不发送") },
        ));
        started(run.as_mut(), rx).await;
        let probe = manager.sync_active.lock().await[0]
            .as_ref()
            .unwrap()
            .probe
            .clone();
        let sessions = manager.sessions.lock().await;
        let account = sessions
            .auth
            .account_read(Site::Yandere)
            .unwrap()
            .account()
            .clone();
        drop(sessions);
        assert!(matches!(
            manager
                .storage
                .reconcile_sync_vote(
                    probe,
                    RemoteVoteState {
                        account,
                        post_id: 42,
                        my_vote: Some(0),
                        favorite: Some(false)
                    }
                )
                .await
                .unwrap(),
            SyncDecision::Submit(_)
        ));
        drop(run);
        let connection = rusqlite::Connection::open(dir.0.join("wallpaper.sqlite3")).unwrap();
        connection.execute_batch("CREATE TRIGGER fail_sync_cleanup BEFORE UPDATE ON sync_operations BEGIN SELECT RAISE(ABORT,'private synthetic cleanup failure'); END;").unwrap();
        assert_eq!(
            manager
                .sync_queue_page(Site::Yandere, None, 48)
                .await
                .unwrap_err()
                .code,
            "storage"
        );
        assert_eq!(
            manager
                .queue_sync_vote(Site::Yandere, 43, 3, 0, &rules)
                .await
                .err()
                .unwrap()
                .code,
            "storage"
        );
        assert!(manager.sync_active.lock().await[0].is_some());
        connection
            .execute_batch("DROP TRIGGER fail_sync_cleanup")
            .unwrap();
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Unknown);
        assert!(manager.sync_active.lock().await[0].is_none());
    }
    #[tokio::test]
    async fn switching_account_cancels_old_write_and_other_site_can_still_complete() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        login(&manager, Site::Konachan, 303).await;
        let rules = rules(Site::Yandere);
        let other_rules = self::rules(Site::Konachan);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let (tx, rx) = oneshot::channel();
        let dropped = AtomicUsize::new(0);
        let mut run = Box::pin(manager.run_sync(
            intent,
            &rules,
            |request| std::future::ready(Ok(evidence(request, Some(0)))),
            |_| async {
                let _drop = Dropped(&dropped);
                tx.send(()).unwrap();
                std::future::pending().await
            },
        ));
        started(run.as_mut(), rx).await;
        let other = manager
            .queue_sync_vote(Site::Konachan, 42, 3, 0, &other_rules)
            .await
            .unwrap();
        assert_eq!(
            manager
                .run_sync(
                    other,
                    &other_rules,
                    |request| std::future::ready(Ok(evidence(request, Some(3)))),
                    |_| async { panic!("不必发送") }
                )
                .await
                .unwrap(),
            SyncOutcome::Confirmed
        );
        login(&manager, Site::Yandere, 202).await;
        assert_eq!(run.await.unwrap_err().code, "cancelled");
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        assert!(
            manager
                .sync_queue_page(Site::Yandere, None, 48)
                .await
                .unwrap()
                .items
                .is_empty()
        );
        login(&manager, Site::Yandere, 101).await;
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Unknown);
        assert_eq!(state(&manager, Site::Konachan).await, SyncState::Confirmed);
    }
    #[tokio::test]
    async fn readonly_inspection_of_pending_never_yields_submission_and_stales_old_intent() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let id = intent.operation().operation_id;
        assert_eq!(
            manager
                .inspect_sync(Site::Yandere, id, &rules, |request| std::future::ready(Ok(
                    evidence(request, Some(0))
                )))
                .await
                .unwrap(),
            SyncOutcome::RetryRequired
        );
        assert_eq!(
            manager
                .run_sync(
                    intent,
                    &rules,
                    |_| async { panic!("旧目标不读取") },
                    |_| async { panic!("旧目标不发送") }
                )
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Paused);
    }
    #[tokio::test]
    async fn wrong_identity_contract_and_coordinator_owner_fail_before_any_write() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        assert!(
            manager
                .queue_sync_vote(Site::Yandere, 42, 9, 0, &rules)
                .await
                .is_err()
        );
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let reduced = VoteSemantics::new(Site::Yandere, vec![0, 1], None).unwrap();
        assert!(
            manager
                .run_sync(
                    intent,
                    &reduced,
                    |_| async { panic!("语义不符不读取") },
                    |_| async { panic!("语义不符不发送") }
                )
                .await
                .is_err()
        );
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        assert_eq!(
            manager
                .run_sync(
                    intent,
                    &rules,
                    |request| {
                        let mut found = evidence(request, Some(0));
                        found.account.remote_user_id = 202;
                        std::future::ready(Ok(found))
                    },
                    |_| async { panic!("错账号不发送") }
                )
                .await
                .unwrap_err()
                .code,
            "identity_mismatch"
        );
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let stranger = AccountCollections::new(manager.storage.clone());
        assert_eq!(
            stranger
                .run_sync(
                    intent,
                    &rules,
                    |_| async { panic!("错实例不读取") },
                    |_| async { panic!("错实例不发送") }
                )
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
    }
    #[tokio::test]
    async fn rejection_revokes_current_session_but_network_failure_only_leaves_unknown() {
        for rejection in [false, true] {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let rules = rules(Site::Yandere);
            let intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            let error = manager
                .run_sync(
                    intent,
                    &rules,
                    |request| std::future::ready(Ok(evidence(request, Some(0)))),
                    |_| async {
                        Err(if rejection {
                            AppError::new("credentials_rejected", "模拟拒绝")
                        } else {
                            AppError::network()
                        })
                    },
                )
                .await
                .unwrap_err();
            assert_eq!(
                error.code,
                if rejection {
                    "credentials_rejected"
                } else {
                    "network"
                }
            );
            if rejection {
                assert_eq!(
                    manager
                        .sync_queue_page(Site::Yandere, None, 48)
                        .await
                        .unwrap_err()
                        .code,
                    "login_required"
                );
                login(&manager, Site::Yandere, 101).await;
            }
            assert_eq!(state(&manager, Site::Yandere).await, SyncState::Unknown);
        }
    }

    #[tokio::test]
    async fn preflight_and_postcheck_timeouts_release_futures_and_keep_distinct_states() {
        for postcheck in [false, true] {
            let dir = Directory::new();
            let manager = dir.manager();
            login(&manager, Site::Yandere, 101).await;
            let rules = rules(Site::Yandere);
            let intent = manager
                .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
                .await
                .unwrap();
            let reads = AtomicUsize::new(0);
            let writes = AtomicUsize::new(0);
            let dropped = AtomicUsize::new(0);
            let error = manager
                .run_sync_with(
                    intent,
                    &rules,
                    |request| async {
                        let call = reads.fetch_add(1, Ordering::SeqCst);
                        if !postcheck || call == 1 {
                            let _drop = Dropped(&dropped);
                            std::future::pending().await
                        }
                        Ok(evidence(request, Some(0)))
                    },
                    |_| async {
                        writes.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    },
                    Duration::from_millis(30),
                )
                .await
                .unwrap_err();
            assert_eq!(error.code, "network");
            assert_eq!(dropped.load(Ordering::SeqCst), 1);
            assert_eq!(writes.load(Ordering::SeqCst), usize::from(postcheck));
            assert_eq!(
                state(&manager, Site::Yandere).await,
                if postcheck {
                    SyncState::Unknown
                } else {
                    SyncState::Paused
                }
            );
        }
    }

    #[tokio::test]
    async fn account_read_budget_blocks_sync_before_any_network_and_releases_after_drop() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let intent = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let permit = manager.read_slot(Site::Yandere).unwrap();
        let error = manager
            .run_sync(
                intent,
                &rules,
                |_| async { panic!("没有额度不能读取") },
                |_| async { panic!("没有额度不能写入") },
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "collection_busy");
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Pending);
        drop(permit);
        let fresh = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        assert_eq!(
            manager
                .run_sync(
                    fresh,
                    &rules,
                    |request| std::future::ready(Ok(evidence(request, Some(3)))),
                    |_| async { panic!("已达目标不发送") }
                )
                .await
                .unwrap(),
            SyncOutcome::Confirmed
        );
    }

    #[tokio::test]
    async fn prestart_cancel_and_late_cancel_are_bound_to_exact_operation_revision() {
        let dir = Directory::new();
        let manager = dir.manager();
        login(&manager, Site::Yandere, 101).await;
        let rules = rules(Site::Yandere);
        let old = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        let stale_cancel = old.cancellation();
        let fresh = manager
            .queue_sync_vote(Site::Yandere, 42, 3, 0, &rules)
            .await
            .unwrap();
        manager.cancel_sync(&stale_cancel).await.unwrap();
        assert_eq!(state(&manager, Site::Yandere).await, SyncState::Pending);
        let (started_tx, started_rx) = oneshot::channel();
        let (response_tx, response_rx) = oneshot::channel();
        let started_tx = std::sync::Mutex::new(Some(started_tx));
        let response_rx = std::sync::Mutex::new(Some(response_rx));
        let mut run = Box::pin(manager.run_sync(
            fresh,
            &rules,
            |request| {
                let receiver = response_rx.lock().unwrap().take().unwrap();
                started_tx.lock().unwrap().take().unwrap().send(()).unwrap();
                async move {
                    receiver.await.unwrap();
                    Ok(evidence(request, Some(3)))
                }
            },
            |_| async { panic!("已达目标不发送") },
        ));
        started(run.as_mut(), started_rx).await;
        manager.cancel_sync(&stale_cancel).await.unwrap();
        response_tx.send(()).unwrap();
        assert_eq!(run.await.unwrap(), SyncOutcome::Confirmed);
        manager.cancel_sync(&stale_cancel).await.unwrap();
        let pending = manager
            .queue_sync_vote(Site::Yandere, 43, 3, 0, &rules)
            .await
            .unwrap();
        manager.cancel_sync(&pending.cancellation()).await.unwrap();
        assert_eq!(
            manager
                .run_sync(
                    pending,
                    &rules,
                    |_| async { panic!("预取消不读取") },
                    |_| async { panic!("预取消不发送") }
                )
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
    }
}
