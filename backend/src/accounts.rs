//! 账号只读协调基础：复用AuthSessions，给扫描与存储提交施加相同会话边界。
//! 有界源站接入由providers/account_read提供；这里不处理凭据或源站写回。
mod preview;
pub mod sync;
use crate::auth::{
    AccountIdentity, AccountRead, AuthSessions, IdentityEvidence, LoginAttempt, VoteEvidence,
    VoteObservation, VoteRead, VoteSemantics,
};
use crate::core::{AppError, Site};
use crate::storage::{
    Storage, ViewedPost,
    mirror::{
        MirrorBatch, MirrorItem, MirrorPage, MirrorQuery, MirrorScan, MirrorSession,
        MirrorVerification, ScanCoverage, ScanProgress, ScanState,
    },
};
pub(crate) use preview::AccountPreviewScope;
use std::{future::Future, sync::Arc, time::Duration};
use tokio::sync::{Mutex, Semaphore, SemaphorePermit, watch};

const READ_TIMEOUT: Duration = Duration::from_secs(20);

fn index(site: Site) -> usize {
    match site {
        Site::Yandere => 0,
        Site::Konachan => 1,
    }
}

struct Sessions {
    auth: AuthSessions,
    mirrors: [Option<MirrorSession>; 2],
}

/// 非IPC数据；生产Provider只返回结构化业务证据，不返回原始响应／凭据。
pub struct CollectionPostEvidence {
    pub post: ViewedPost,
    pub vote: VoteObservation,
}
pub struct CollectionPageEvidence {
    pub account: AccountIdentity,
    pub page: u32,
    pub has_next: bool,
    pub items: Vec<CollectionPostEvidence>,
}
/// 调度器从已认证会话与持久游标生成；不是由UI声明账号或手拼分页。
pub struct CollectionPageRequest {
    pub account: AccountIdentity,
    pub page: u32,
    pub limit: u32,
}
#[derive(Clone)]
pub struct CollectionScan {
    owner: Arc<()>,
    read: AccountRead,
    scan: MirrorScan,
}
#[derive(Clone)]
pub struct CollectionVerification {
    owner: Arc<()>,
    read: AccountRead,
    vote: VoteRead,
    token: MirrorVerification,
}

pub struct AccountCollections {
    sync_active: Mutex<[Option<sync::ActiveSync>; 2]>,
    owner: Arc<()>,
    sessions: Mutex<Sessions>,
    storage: Storage,
    cancellations: [watch::Sender<()>; 2],
    read_slots: [Semaphore; 2],
}
impl AccountCollections {
    pub fn new(storage: Storage) -> Self {
        Self {
            sync_active: Mutex::new([None, None]),
            owner: Arc::new(()),
            sessions: Mutex::new(Sessions {
                auth: AuthSessions::default(),
                mirrors: [None, None],
            }),
            storage,
            cancellations: [watch::channel(()).0, watch::channel(()).0],
            read_slots: [Semaphore::new(1), Semaphore::new(1)],
        }
    }
    fn read_slot(&self, site: Site) -> Result<SemaphorePermit<'_>, AppError> {
        self.read_slots[index(site)]
            .try_acquire()
            .map_err(|_| AppError::new("collection_busy", "此站点上次账号读取尚未退出，请稍后重试"))
    }
    pub async fn begin_login(
        &self,
        site: Site,
        expected_user_id: Option<u64>,
    ) -> Result<LoginAttempt, AppError> {
        let mut sessions = self.sessions.lock().await;
        let attempt = sessions.auth.begin_login(site, expected_user_id)?;
        sessions.mirrors[index(site)] = None;
        self.cancellations[index(site)].send_replace(());
        self.storage.pause_mirror(site).await?;
        Ok(attempt)
    }
    pub async fn complete_login(
        &self,
        attempt: LoginAttempt,
        evidence: IdentityEvidence,
    ) -> Result<AccountIdentity, AppError> {
        let mut sessions = self.sessions.lock().await;
        let account = sessions.auth.complete_login(attempt, evidence)?;
        match self.storage.attach_mirror(account.clone()).await {
            Ok(session) => sessions.mirrors[index(account.site)] = Some(session),
            Err(error) => {
                sessions.auth.logout(account.site)?;
                self.cancellations[index(account.site)].send_replace(());
                return Err(error);
            }
        }
        Ok(account)
    }
    pub async fn logout(&self, site: Site) -> Result<(), AppError> {
        let mut sessions = self.sessions.lock().await;
        self.logout_session(&mut sessions, site).await
    }
    async fn logout_session(&self, sessions: &mut Sessions, site: Site) -> Result<(), AppError> {
        sessions.auth.logout(site)?;
        sessions.mirrors[index(site)] = None;
        self.cancellations[index(site)].send_replace(());
        self.storage.pause_mirror(site).await
    }
    async fn reject_scan_session(&self, scan: &CollectionScan) -> Result<(), AppError> {
        let mut sessions = self.sessions.lock().await;
        self.validate_scan(&sessions, scan)?;
        self.storage.check_mirror_scan(scan.scan.clone()).await?;
        self.logout_session(&mut sessions, scan.read.account().site)
            .await
    }
    async fn reject_verification_session(
        &self,
        check: &CollectionVerification,
    ) -> Result<(), AppError> {
        let mut sessions = self.sessions.lock().await;
        self.validate_verification(&sessions, check)?;
        self.storage
            .check_mirror_verification(check.token.clone())
            .await
            .map_err(|error| {
                // 新扫描占用集合时，此旧核验的拒绝收尾应作取消，不能退出该新扫描。
                if error.code == "collection_busy" {
                    AppError::cancelled()
                } else {
                    error
                }
            })?;
        self.logout_session(&mut sessions, check.read.account().site)
            .await
    }
    fn mirror_session(sessions: &Sessions, site: Site) -> Result<MirrorSession, AppError> {
        sessions.auth.account_read(site)?;
        sessions.mirrors[index(site)]
            .clone()
            .ok_or_else(|| AppError::new("login_required", "请先重新确认源站账号身份"))
    }
    pub async fn begin_scan(
        &self,
        site: Site,
        coverage: ScanCoverage,
    ) -> Result<CollectionScan, AppError> {
        let sessions = self.sessions.lock().await;
        let read = sessions.auth.account_read(site)?;
        let session = Self::mirror_session(&sessions, site)?;
        self.cancellations[index(site)].send_replace(());
        let scan = self.storage.begin_mirror_scan(session, coverage).await?;
        Ok(CollectionScan {
            owner: self.owner.clone(),
            read,
            scan,
        })
    }
    /// 恢复同一会话的窗口上限，不恢复失败／取消或进程重启前的扫描。
    pub async fn resume_scan(&self, scan: &CollectionScan) -> Result<ScanProgress, AppError> {
        let _permit = self.read_slot(scan.read.account().site)?;
        let sessions = self.sessions.lock().await;
        self.validate_scan(&sessions, scan)?;
        self.storage.resume_mirror_scan(scan.scan.clone()).await
    }
    pub async fn mirror_page(
        &self,
        site: Site,
        query: MirrorQuery,
    ) -> Result<MirrorPage, AppError> {
        let sessions = self.sessions.lock().await;
        self.storage
            .read_mirror(Self::mirror_session(&sessions, site)?, query)
            .await
    }
    pub async fn progress(&self, site: Site) -> Result<Option<ScanProgress>, AppError> {
        let sessions = self.sessions.lock().await;
        self.storage
            .mirror_progress(Self::mirror_session(&sessions, site)?)
            .await
    }
    pub async fn pause_scan(&self, scan: &CollectionScan) -> Result<(), AppError> {
        let sessions = self.sessions.lock().await;
        self.validate_scan(&sessions, scan)?;
        self.storage.pause_mirror_scan(scan.scan.clone()).await?;
        self.cancellations[index(scan.read.account().site)].send_replace(());
        Ok(())
    }
    fn validate_scan(&self, sessions: &Sessions, scan: &CollectionScan) -> Result<(), AppError> {
        if !Arc::ptr_eq(&self.owner, &scan.owner) {
            return Err(AppError::cancelled());
        }
        sessions.auth.validate_account_read(&scan.read)
    }
    pub async fn begin_verification(
        &self,
        site: Site,
        post_id: u64,
    ) -> Result<CollectionVerification, AppError> {
        let sessions = self.sessions.lock().await;
        let read = sessions.auth.account_read(site)?;
        let vote = sessions.auth.vote_read(site, post_id)?;
        let token = self
            .storage
            .begin_mirror_verification(Self::mirror_session(&sessions, site)?, post_id)
            .await?;
        Ok(CollectionVerification {
            owner: self.owner.clone(),
            read,
            vote,
            token,
        })
    }
    fn validate_verification(
        &self,
        sessions: &Sessions,
        check: &CollectionVerification,
    ) -> Result<(), AppError> {
        if !Arc::ptr_eq(&self.owner, &check.owner) {
            return Err(AppError::cancelled());
        }
        sessions.auth.validate_account_read(&check.read)
    }
    pub async fn apply_verification(
        &self,
        check: &CollectionVerification,
        evidence: VoteEvidence,
        semantics: &VoteSemantics,
    ) -> Result<(), AppError> {
        let sessions = self.sessions.lock().await;
        self.validate_verification(&sessions, check)?;
        let state = sessions
            .auth
            .complete_vote_read(check.vote.clone(), evidence, semantics)?;
        self.storage.verify_mirror(check.token.clone(), state).await
    }
    /// 仅核验已有镜像；集合扫描与单图核验互斥，每站最多一个有界网络任务。
    pub async fn read_verification<F>(
        &self,
        check: &CollectionVerification,
        semantics: &VoteSemantics,
        response: F,
    ) -> Result<(), AppError>
    where
        F: Future<Output = Result<VoteEvidence, AppError>>,
    {
        self.read_verification_with_timeout(check, semantics, READ_TIMEOUT, response)
            .await
    }
    pub(crate) async fn read_verification_with_timeout<F>(
        &self,
        check: &CollectionVerification,
        semantics: &VoteSemantics,
        timeout: Duration,
        response: F,
    ) -> Result<(), AppError>
    where
        F: Future<Output = Result<VoteEvidence, AppError>>,
    {
        if timeout.is_zero() || timeout > Duration::from_secs(300) {
            return Err(AppError::new("invalid_input", "账号核验预算无效"));
        }
        let mut changes = {
            let sessions = self.sessions.lock().await;
            self.validate_verification(&sessions, check)?;
            self.storage
                .check_mirror_verification(check.token.clone())
                .await?;
            self.cancellations[index(check.read.account().site)].subscribe()
        };
        let _permit = self.read_slot(check.read.account().site)?;
        let response = tokio::select! {
            biased;
            _=changes.changed()=>return Err(AppError::cancelled()),
            result=tokio::time::timeout(timeout, response)=>result.unwrap_or_else(|_|Err(AppError::network())),
        };
        let evidence = match response {
            Ok(evidence) => evidence,
            Err(error) => {
                // 此码只来自可信Provider的明确认证拒绝，挑战页／临时网络错误不能映射为拒绝。
                if error.code == "credentials_rejected" {
                    self.reject_verification_session(check).await?;
                }
                return Err(error);
            }
        };
        self.apply_verification(check, evidence, semantics).await
    }
    pub async fn apply_page(
        &self,
        scan: &CollectionScan,
        page: CollectionPageEvidence,
        semantics: &VoteSemantics,
    ) -> Result<ScanProgress, AppError> {
        // 这个锁只包住规范化证据与单页有界提交，不包住HTTP；切账号的线性边界与DB提交一致。
        let sessions = self.sessions.lock().await;
        self.validate_scan(&sessions, scan)?;
        let account = scan.read.account();
        if page.account != *account || semantics.site() != account.site || page.items.len() > 48 {
            return Err(AppError::new(
                "identity_mismatch",
                "集合响应的账号／站点或范围与本次读取不符",
            ));
        }
        let mut items = Vec::with_capacity(page.items.len());
        for item in page.items {
            let state = sessions.auth.complete_vote_read(
                sessions.auth.vote_read(account.site, item.post.post_id)?,
                VoteEvidence {
                    account: page.account.clone(),
                    post_id: item.post.post_id,
                    observation: item.vote,
                },
                semantics,
            )?;
            items.push(MirrorItem {
                post: item.post,
                state,
            });
        }
        self.storage
            .apply_mirror_batch(MirrorBatch {
                scan: scan.scan.clone(),
                page: page.page,
                has_next: page.has_next,
                items,
            })
            .await
    }
    /// 网络Future在换账号／退出／换扫描时丢弃；迟到回执仍须通过会话及持久扫描ID双重校验。
    /// 分页与单图核验共用每站一个额度、20秒网络预算；超限不启动网络，也不暂停已有扫描。
    pub async fn read_page<F>(
        &self,
        scan: &CollectionScan,
        semantics: &VoteSemantics,
        response: F,
    ) -> Result<ScanProgress, AppError>
    where
        F: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        let (changes, _) = self.prepare_page(scan).await?;
        // 保持额度直到提交／暂停收尾完成；取消信号不等于旧Future已经退出。
        let _permit = self.read_slot(scan.read.account().site)?;
        self.read_page_response(scan, semantics, changes, READ_TIMEOUT, response)
            .await
    }
    async fn prepare_page(
        &self,
        scan: &CollectionScan,
    ) -> Result<(watch::Receiver<()>, ScanProgress), AppError> {
        let sessions = self.sessions.lock().await;
        self.validate_scan(&sessions, scan)?;
        let progress = self.storage.check_mirror_scan(scan.scan.clone()).await?;
        Ok((
            self.cancellations[index(scan.read.account().site)].subscribe(),
            progress,
        ))
    }
    /// 整次扫描共用站点额度，逐页提交后才创建下一请求；不自动重试或重放动态页。
    /// 调用方提供的读取函数只在额度、会话和扫描许可有效时执行。
    pub async fn read_scan<F, R>(
        &self,
        scan: &CollectionScan,
        semantics: &VoteSemantics,
        read: F,
    ) -> Result<ScanProgress, AppError>
    where
        F: FnMut(CollectionPageRequest) -> R,
        R: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        self.read_scan_bounded(
            scan,
            semantics,
            crate::storage::mirror::MAX_SCAN_PAGES,
            48,
            read,
        )
        .await
    }
    /// 应用可选择更小窗口；触及窗口时记录Limited，不能伪造源站末页或完整集合。
    pub async fn read_scan_bounded<F, R>(
        &self,
        scan: &CollectionScan,
        semantics: &VoteSemantics,
        max_pages: u32,
        limit: u32,
        read: F,
    ) -> Result<ScanProgress, AppError>
    where
        F: FnMut(CollectionPageRequest) -> R,
        R: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        self.read_scan_bounded_with_timeout(scan, semantics, max_pages, limit, READ_TIMEOUT, read)
            .await
    }
    pub(crate) async fn read_scan_bounded_with_timeout<F, R>(
        &self,
        scan: &CollectionScan,
        semantics: &VoteSemantics,
        max_pages: u32,
        limit: u32,
        timeout: Duration,
        mut read: F,
    ) -> Result<ScanProgress, AppError>
    where
        F: FnMut(CollectionPageRequest) -> R,
        R: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        if !(1..=crate::storage::mirror::MAX_SCAN_PAGES).contains(&max_pages)
            || !(1..=48).contains(&limit)
            || timeout.is_zero()
            || timeout > Duration::from_secs(300)
        {
            return Err(AppError::contract());
        }
        let (mut changes, mut progress) = self.prepare_page(scan).await?;
        if semantics.site() != scan.read.account().site {
            return Err(AppError::contract());
        }
        // 整次刷新独占，防止两个循环交错推进同一扫描游标、失败收尾误暂停另一个循环。
        let _permit = self.read_slot(scan.read.account().site)?;
        for _ in 0..max_pages {
            let request = CollectionPageRequest {
                account: scan.read.account().clone(),
                page: progress.next_page,
                limit,
            };
            progress = self
                .read_page_response(scan, semantics, changes, timeout, async {
                    let page = read(request).await?;
                    if page.items.len() > limit as usize {
                        return Err(AppError::new(
                            "identity_mismatch",
                            "集合响应超过本次分页范围",
                        ));
                    }
                    Ok(page)
                })
                .await?;
            if progress.state != ScanState::Scanning {
                return Ok(progress);
            }
            (changes, progress) = self.prepare_page(scan).await?;
        }
        let sessions = self.sessions.lock().await;
        self.validate_scan(&sessions, scan)?;
        self.storage.limit_mirror_scan(scan.scan.clone()).await
    }
    async fn read_page_response<F>(
        &self,
        scan: &CollectionScan,
        semantics: &VoteSemantics,
        mut changes: watch::Receiver<()>,
        timeout: Duration,
        response: F,
    ) -> Result<ScanProgress, AppError>
    where
        F: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        let result = tokio::select! {
            biased;
            _=changes.changed()=>Err(AppError::cancelled()),
            result=tokio::time::timeout(timeout, response)=>result.unwrap_or_else(|_|Err(AppError::network())),
        };
        let result = match result {
            Ok(page) => self.apply_page(scan, page, semantics).await,
            Err(error) => {
                if error.code == "credentials_rejected" {
                    // 持锁复核会话和扫描，防止迟到拒绝退出新账号或同账号的新刷新。
                    self.reject_scan_session(scan).await?;
                    return Err(error);
                }
                Err(error)
            }
        };
        if result.is_err() {
            // 中断／失败保留已提交页，不把旧扫描的收尾作用到新扫描或新账号。
            let _ = self.pause_scan(scan).await;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{ContentRating, Rating};
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Directory(PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    async fn login(manager: &AccountCollections, id: u64) {
        let attempt = manager.begin_login(Site::Yandere, Some(id)).await.unwrap();
        manager
            .complete_login(
                attempt,
                IdentityEvidence::Authenticated(AccountIdentity {
                    site: Site::Yandere,
                    remote_user_id: id,
                }),
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn verification_budget_failure_preserves_mirror_and_allows_explicit_retry() {
        let directory = Directory(std::env::temp_dir().join(format!(
            "animewallpaper-verify-budget-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        let manager = AccountCollections::new(Storage::start(directory.0.clone()).unwrap());
        login(&manager, 101).await;
        let owner = AccountIdentity {
            site: Site::Yandere,
            remote_user_id: 101,
        };
        let rules = VoteSemantics::new(Site::Yandere, vec![1, 2, 3], Some(3)).unwrap();
        let scan = manager
            .begin_scan(Site::Yandere, ScanCoverage::Filtered)
            .await
            .unwrap();
        manager
            .apply_page(
                &scan,
                CollectionPageEvidence {
                    account: owner.clone(),
                    page: 1,
                    has_next: false,
                    items: vec![CollectionPostEvidence {
                        post: ViewedPost {
                            site: Site::Yandere,
                            post_id: 42,
                            width: 800,
                            height: 600,
                            uploader: "合成".into(),
                            content_rating: ContentRating::Safe,
                            aggregate_score: 1,
                            tags: vec![],
                        },
                        vote: VoteObservation::Confirmed {
                            score: 3,
                            favorite: Some(true),
                        },
                    }],
                },
                &rules,
            )
            .await
            .unwrap();
        let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
        for budget in [Duration::ZERO, Duration::from_secs(301)] {
            assert_eq!(
                manager
                    .read_verification_with_timeout(&check, &rules, budget, async {
                        panic!("非法预算不能启动网络读取");
                    })
                    .await
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        assert_eq!(
            manager
                .read_verification_with_timeout(
                    &check,
                    &rules,
                    Duration::from_millis(1),
                    std::future::pending()
                )
                .await
                .unwrap_err()
                .code,
            "network"
        );
        let query = || MirrorQuery {
            rating: Rating::All,
            favorites_only: false,
            before: None,
            limit: 24,
        };
        assert_eq!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap()
                .items[0]
                .my_vote,
            Some(3)
        );
        let retry = manager.begin_verification(Site::Yandere, 42).await.unwrap();
        manager
            .read_verification_with_timeout(&retry, &rules, Duration::from_secs(300), async {
                Ok(VoteEvidence {
                    account: owner,
                    post_id: 42,
                    observation: VoteObservation::Confirmed {
                        score: 2,
                        favorite: Some(false),
                    },
                })
            })
            .await
            .unwrap();
        assert_eq!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap()
                .items[0]
                .my_vote,
            Some(2)
        );
    }

    #[tokio::test]
    async fn scan_timeout_budget_rejects_invalid_values_without_polling_or_advancing() {
        let directory = Directory(std::env::temp_dir().join(format!(
            "animewallpaper-budget-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        let manager = AccountCollections::new(Storage::start(directory.0.clone()).unwrap());
        login(&manager, 101).await;
        let scan = manager
            .begin_scan(Site::Yandere, ScanCoverage::Filtered)
            .await
            .unwrap();
        let rules = VoteSemantics::new(Site::Yandere, vec![3], Some(3)).unwrap();
        for budget in [Duration::ZERO, Duration::from_secs(301)] {
            let result = manager
                .read_scan_bounded_with_timeout(&scan, &rules, 2, 24, budget, |_| async {
                    panic!("无效预算不能启动读取");
                })
                .await;
            assert_eq!(result.unwrap_err().code, "contract");
        }
        let result = manager
            .read_scan_bounded_with_timeout(&scan, &rules, 2, 24, Duration::from_millis(1), |_| {
                std::future::pending()
            })
            .await;
        assert_eq!(result.unwrap_err().code, "network");
        let progress = manager.progress(Site::Yandere).await.unwrap().unwrap();
        assert_eq!(progress.next_page, 1);
        assert_eq!(progress.seen, 0);
        assert_eq!(progress.state, ScanState::Paused);
    }

    #[tokio::test]
    async fn rejection_cleanup_rechecks_permission_after_response_and_before_logout() {
        // 直接在响应后的收尾边界替换许可，确定性覆盖取得sessions锁前发生的变化。
        for verification in [false, true] {
            for replacement in 0..if verification { 4 } else { 3 } {
                let directory = Directory(std::env::temp_dir().join(format!(
                    "animewallpaper-rejection-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                )));
                let manager = AccountCollections::new(Storage::start(directory.0.clone()).unwrap());
                login(&manager, 101).await;
                let rules = VoteSemantics::new(Site::Yandere, vec![0, 1, 2, 3], Some(3)).unwrap();
                let old_scan = manager
                    .begin_scan(Site::Yandere, ScanCoverage::Unfiltered)
                    .await
                    .unwrap();
                manager
                    .apply_page(
                        &old_scan,
                        CollectionPageEvidence {
                            account: AccountIdentity {
                                site: Site::Yandere,
                                remote_user_id: 101,
                            },
                            page: 1,
                            has_next: !verification,
                            items: vec![CollectionPostEvidence {
                                post: ViewedPost {
                                    site: Site::Yandere,
                                    post_id: 42,
                                    width: 800,
                                    height: 600,
                                    uploader: "模拟投稿者".into(),
                                    content_rating: ContentRating::Safe,
                                    aggregate_score: 12,
                                    tags: vec![],
                                },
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
                let old_check = if verification {
                    Some(manager.begin_verification(Site::Yandere, 42).await.unwrap())
                } else {
                    None
                };
                match replacement {
                    0 => login(&manager, 202).await,
                    1 => login(&manager, 101).await,
                    2 => {
                        manager
                            .begin_scan(Site::Yandere, ScanCoverage::Unfiltered)
                            .await
                            .unwrap();
                    }
                    _ => {
                        let newer = manager.begin_verification(Site::Yandere, 42).await.unwrap();
                        manager
                            .apply_verification(
                                &newer,
                                VoteEvidence {
                                    account: AccountIdentity {
                                        site: Site::Yandere,
                                        remote_user_id: 101,
                                    },
                                    post_id: 42,
                                    observation: VoteObservation::Confirmed {
                                        score: 0,
                                        favorite: None,
                                    },
                                },
                                &rules,
                            )
                            .await
                            .unwrap();
                    }
                }
                let error = if let Some(check) = old_check {
                    manager
                        .reject_verification_session(&check)
                        .await
                        .unwrap_err()
                } else {
                    manager.reject_scan_session(&old_scan).await.unwrap_err()
                };
                assert_eq!(error.code, "cancelled");
                let mirror = manager
                    .mirror_page(
                        Site::Yandere,
                        MirrorQuery {
                            rating: Rating::All,
                            favorites_only: false,
                            before: None,
                            limit: 48,
                        },
                    )
                    .await
                    .unwrap();
                if replacement == 0 {
                    assert!(mirror.items.is_empty());
                } else {
                    assert_eq!(mirror.items[0].post_id, 42);
                    assert_eq!(
                        mirror.items[0].my_vote,
                        Some(if replacement == 3 { 0 } else { 3 })
                    );
                }
                if replacement == 2 {
                    assert_eq!(
                        manager
                            .progress(Site::Yandere)
                            .await
                            .unwrap()
                            .unwrap()
                            .state,
                        ScanState::Scanning
                    );
                }
            }
        }
    }
}
