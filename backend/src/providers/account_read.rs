//! yande.re有界只读接入：认证材料只在内存，镜像许可由既有账号协调器管理。
mod continuation;
mod history;
mod inspection;
#[cfg(test)]
mod sample_tests;
mod samples;
mod vote;
mod write_availability;
use super::{
    collection_check::{self, ApiSession, Query},
    identity::{CheckInput, CheckReport, IdentityChecks},
};
use crate::{
    accounts::{
        AccountCollections, CollectionPageEvidence, CollectionPageRequest, CollectionPostEvidence,
        CollectionScan,
    },
    auth::{AccountIdentity, IdentityEvidence, VoteEvidence, VoteObservation, VoteSemantics},
    core::{AppError, Rating, Site},
    storage::{
        Storage,
        mirror::{MirrorPage, MirrorQuery, ScanCoverage, ScanProgress},
    },
};
pub use history::{ClearHistoryQuery, SyncHistoryPage, SyncHistoryQuery};
pub use inspection::{SyncInspection, SyncInspectionQuery};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    future::Future,
    sync::{Arc, Weak},
};
use tokio::sync::Mutex;
#[cfg(feature = "account-write")]
pub use vote::controlled_vote_scope;
#[cfg(all(feature = "account-write", not(test)))]
pub(crate) use vote::require_controlled_transition;
pub use vote::{
    VoteConfirmation, VoteReceipt, VoteReviewQuery, VoteReviewReport, VoteReviewScope,
    VoteWriteScope, vote_scope,
};
pub use write_availability::VoteAvailability;

const PAGE_LIMIT: u32 = 24;
const PAGE_COUNT: u32 = 2;

struct Session {
    read_only_session: bool,
    identity: CheckReport,
    // 原API认证许可由Electron与旧外壳共用；过渡网页身份不能换取此许可。
    api: Option<ApiSession>,
    anchor: u64,
    generation: u64,
}

impl Session {
    fn legacy_transport(&self) -> Result<&ApiSession, AppError> {
        self.api.as_ref().ok_or_else(|| {
            AppError::new(
                "migration_pending",
                "此网页账号的收藏与评分尚未迁入，不使用旧传输",
            )
        })
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadSession([redacted])")
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Login,
    Refresh,
    Verify,
    InspectSync,
    Probe,
    WriteVote,
}
struct ReaderState {
    site: Site,
    vote_review: Option<vote::Review>,
    observed_vote: Option<vote::ObservedVote>,
    continuation: Option<continuation::Continuation>,
    sync_review: Option<history::HistoryReview>,
    review_revision: u64,
    revision: u64,
    pending: bool,
    operation: Option<Operation>,
    active: Option<Arc<Session>>,
    scan: Option<CollectionScan>,
    // 强引用只由当前调用Future持有；丢弃调用后，下次入口可同步恢复持久状态。
    operation_owner: Weak<()>,
}
impl ReaderState {
    fn new(site: Site) -> Self {
        Self {
            site,
            vote_review: None,
            observed_vote: None,
            continuation: None,
            sync_review: None,
            review_revision: 0,
            revision: 0,
            pending: false,
            operation: None,
            active: None,
            scan: None,
            operation_owner: Weak::new(),
        }
    }
}
pub struct AccountReader {
    collections: AccountCollections,
    state: [Mutex<ReaderState>; 2],
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadLimits {
    pub mirror_items: usize,
    pub scan_pages: u32,
}
impl Default for ReadLimits {
    fn default() -> Self {
        Self {
            mirror_items: crate::storage::mirror::MAX_MIRROR_ITEMS,
            scan_pages: crate::storage::mirror::MAX_SCAN_PAGES,
        }
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadStatus {
    pub limits: ReadLimits,
    pub can_continue: bool,
    pub identity: Option<CheckReport>,
    pub session_generation: Option<u64>,
    pub pending: bool,
    pub progress: Option<ScanProgress>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadQuery {
    pub site: Site,
    pub session_generation: u64,
    pub rating: Rating,
    pub before: Option<u64>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadPage {
    pub session_generation: u64,
    pub page: MirrorPage,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VerifyQuery {
    pub site: Site,
    pub session_generation: u64,
    pub post_id: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadVerification {
    pub session_generation: u64,
    pub post_id: u64,
    pub observation: collection_check::PostObservation,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadPagination {
    pub session_generation: u64,
    pub report: collection_check::PaginationReport,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadUnvoted {
    pub session_generation: u64,
    pub post_id: u64,
    pub report: collection_check::UnvotedReport,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaginationQuery {
    pub site: Site,
    pub session_generation: u64,
}
fn supported(site: Site) -> Result<(), AppError> {
    crate::sites::require_account(site)
}

fn account(session: &Session) -> AccountIdentity {
    AccountIdentity {
        site: session.identity.site,
        remote_user_id: session.identity.remote_user_id,
    }
}
fn public_identity(session: &Session) -> CheckReport {
    CheckReport {
        site: session.identity.site,
        remote_user_id: session.identity.remote_user_id,
        username: session.identity.username.clone(),
        application_login: true,
    }
}
fn validate_revision(state: &ReaderState, generation: u64) -> Result<(), AppError> {
    if generation == 0 || generation > 9_007_199_254_740_991 || generation <= state.revision {
        return Err(AppError::cancelled());
    }
    Ok(())
}
fn current(state: &ReaderState, generation: u64) -> Result<Arc<Session>, AppError> {
    let session = state
        .active
        .as_ref()
        .ok_or_else(|| AppError::new("login_required", "请重新输入账号，镜像已保留"))?;
    if session.generation != generation {
        return Err(AppError::cancelled());
    }
    Ok(session.clone())
}

impl AccountReader {
    pub(crate) async fn login_session<F>(
        &self,
        checks: &IdentityChecks,
        generation: u64,
        response: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: Future<Output = Result<CheckReport, AppError>>,
    {
        self.login_session_expected(checks, generation, None, response)
            .await
    }
    pub(crate) async fn login_session_expected<F>(
        &self,
        checks: &IdentityChecks,
        generation: u64,
        expected_user_id: Option<u64>,
        response: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: Future<Output = Result<CheckReport, AppError>>,
    {
        self.login_with_timeout(checks, Site::Konachan, generation, 90, async {
            let identity = response.await?;
            if identity.site != Site::Konachan
                || expected_user_id.is_some_and(|id| id != identity.remote_user_id)
            {
                return Err(AppError::new(
                    "identity_mismatch",
                    "保存的账号身份已变化，请重新登录",
                ));
            }
            Ok(Session {
                identity,
                api: None,
                anchor: 0,
                generation,
                read_only_session: true,
            })
        })
        .await
    }

    pub fn new(storage: Storage) -> Self {
        Self {
            collections: AccountCollections::new(storage),
            state: Site::ALL.map(|site| Mutex::new(ReaderState::new(site))),
        }
    }

    async fn recover_abandoned(&self, state: &mut ReaderState) -> Result<(), AppError> {
        if !state.pending || state.operation_owner.upgrade().is_some() {
            return Ok(());
        }
        // 持有同一状态锁；恢复失败仍保留标记供下次重试，不后台竞争新会话。
        if state.operation == Some(Operation::Login) {
            self.collections.logout(state.site).await?;
            state.active = None;
            state.sync_review = None;
        } else {
            if let Some(scan) = &state.scan {
                match self.collections.pause_scan(scan).await {
                    Ok(()) => {}
                    // Future可能在已提交完成／暂停后、取得读取器锁前中断。
                    Err(error) if error.code == "cancelled" || error.code == "login_required" => {}
                    Err(error) => return Err(error),
                }
            }
            match self.collections.progress(state.site).await {
                Ok(_) => {}
                // 明确认证拒绝可能已在协调层撤销许可，读取器收尾却尚未执行。
                Err(error) if error.code == "login_required" => {
                    state.active = None;
                    state.sync_review = None;
                }
                Err(error) => return Err(error),
            }
        }
        state.pending = false;
        state.operation = None;
        state.scan = None;
        state.continuation = None;
        state.operation_owner = Weak::new();
        Ok(())
    }

    pub async fn login(
        &self,
        checks: &IdentityChecks,
        input: CheckInput,
        generation: u64,
    ) -> Result<ReadStatus, AppError> {
        self.login_expected(checks, input, generation, None).await
    }
    pub(crate) async fn login_expected(
        &self,
        checks: &IdentityChecks,
        input: CheckInput,
        generation: u64,
        expected_user_id: Option<u64>,
    ) -> Result<ReadStatus, AppError> {
        self.login_after_cleanup(checks, input, generation, expected_user_id, async {
            Ok(())
        })
        .await
    }
    // 新桌面先在同一可取消登录操作内撤销旧浏览器状态，再使用原API认证。
    pub(crate) async fn login_after_cleanup<F>(
        &self,
        checks: &IdentityChecks,
        mut input: CheckInput,
        generation: u64,
        expected_user_id: Option<u64>,
        cleanup: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: Future<Output = Result<(), AppError>>,
    {
        input.validate()?;
        self.login_with(checks, input.site, generation, async {
            cleanup.await?;
            let (identity, hash) = checks.authenticate(&mut input).await?;
            if expected_user_id.is_some_and(|id| id != identity.remote_user_id) {
                return Err(AppError::new(
                    "identity_mismatch",
                    "保存的账号身份与源站不符，请重新登录",
                ));
            }
            let api = ApiSession::new(&identity, hash);
            let page = collection_check::read_page_with_limit(
                &checks.client,
                &identity,
                &api,
                Query::Score(3),
                1,
                None,
                3,
            )
            .await?;
            let anchor = page.ids.first().copied().ok_or_else(|| {
                AppError::new(
                    "collection_session_unverified",
                    "没有可用于确认读取会话的既有评分3样本",
                )
            })?;
            collection_check::read_page_with_limit(
                &checks.client,
                &identity,
                &api,
                Query::Anchor {
                    id: anchor,
                    score: 3,
                },
                1,
                None,
                3,
            )
            .await?;
            Ok(Session {
                read_only_session: false,
                identity,
                api: Some(api),
                anchor,
                generation,
            })
        })
        .await
    }

    // 按已认证的会话许可选择适配器，不在API失败后切换传输。
    pub(crate) async fn uses_api_session(
        &self,
        site: Site,
        generation: u64,
    ) -> Result<bool, AppError> {
        if site != Site::Yandere {
            return Ok(false);
        }
        let state = self.state[site.index()].lock().await;
        Ok(current(&state, generation)?.api.is_some())
    }

    async fn login_with<F>(
        &self,
        checks: &IdentityChecks,
        site: Site,
        generation: u64,
        response: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: Future<Output = Result<Session, AppError>>,
    {
        self.login_with_timeout(
            checks,
            site,
            generation,
            if site == Site::Konachan { 300 } else { 20 },
            response,
        )
        .await
    }
    async fn login_with_timeout<F>(
        &self,
        checks: &IdentityChecks,
        site: Site,
        generation: u64,
        seconds: u64,
        response: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: Future<Output = Result<Session, AppError>>,
    {
        supported(site)?;
        let operation_owner = Arc::new(());
        let attempt = {
            let mut state = self.state[site.index()].lock().await;
            validate_revision(&state, generation)?;
            state.revision = generation;
            state.pending = false;
            state.operation = None;
            state.active = None;
            state.sync_review = None;
            state.scan = None;
            state.continuation = None;
            let attempt = self.collections.begin_login(site, None).await?;
            state.pending = true;
            state.operation = Some(Operation::Login);
            state.operation_owner = Arc::downgrade(&operation_owner);
            attempt
        };
        let result = checks
            .run_bounded(site, generation, response, seconds)
            .await;
        let mut state = self.state[site.index()].lock().await;
        if state.revision != generation || !state.pending {
            return Err(AppError::cancelled());
        }
        let result = match result {
            Ok(session) => {
                if session.generation != generation || session.identity.site != site {
                    self.collections
                        .logout(site)
                        .await
                        .and(Err(AppError::contract()))
                } else {
                    self.collections
                        .complete_login(attempt, IdentityEvidence::Authenticated(account(&session)))
                        .await
                        .map(|_| {
                            state.active = Some(Arc::new(session));
                        })
                }
            }
            Err(error) => self.collections.logout(site).await.and(Err(error)),
        };
        state.pending = false;
        state.operation_owner = Weak::new();
        result?;
        self.status_locked(&state).await
    }

    pub async fn status(&self, site: Site) -> Result<ReadStatus, AppError> {
        supported(site)?;
        let mut state = self.state[site.index()].lock().await;
        self.recover_abandoned(&mut state).await?;
        self.status_locked(&state).await
    }
    async fn status_locked(&self, state: &ReaderState) -> Result<ReadStatus, AppError> {
        Ok(ReadStatus {
            limits: ReadLimits::default(),
            can_continue: state.active.is_some() && !state.pending && state.continuation.is_some(),
            identity: state
                .active
                .as_ref()
                .map(|session| public_identity(session)),
            session_generation: state.active.as_ref().map(|session| session.generation),
            pending: state.pending,
            progress: if state.active.is_some() {
                self.collections.progress(state.site).await?
            } else {
                None
            },
        })
    }
    pub async fn page(&self, query: ReadQuery) -> Result<ReadPage, AppError> {
        supported(query.site)?;
        let mut state = self.state[query.site.index()].lock().await;
        self.recover_abandoned(&mut state).await?;
        current(&state, query.session_generation)?;
        let page = self
            .collections
            .mirror_page(
                query.site,
                MirrorQuery {
                    rating: query.rating,
                    favorites_only: true,
                    before: query.before,
                    limit: PAGE_LIMIT,
                },
            )
            .await?;
        Ok(ReadPage {
            session_generation: query.session_generation,
            page,
        })
    }

    pub(crate) async fn preview_page(
        &self,
        query: ReadQuery,
    ) -> Result<(MirrorPage, Arc<crate::accounts::AccountPreviewScope>), AppError> {
        supported(query.site)?;
        let mut state = self.state[query.site.index()].lock().await;
        self.recover_abandoned(&mut state).await?;
        current(&state, query.session_generation)?;
        if state.pending {
            return Err(AppError::new("busy", "账号操作尚未结束，请稍后读取缩略图"));
        }
        self.collections
            .preview_page(
                query.site,
                MirrorQuery {
                    rating: query.rating,
                    favorites_only: true,
                    before: query.before,
                    limit: PAGE_LIMIT,
                },
            )
            .await
    }

    pub async fn refresh(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
    ) -> Result<ReadStatus, AppError> {
        self.read_source_chunk(checks, site, session_generation, generation, false)
            .await
    }

    #[cfg(test)]
    async fn refresh_with<F, R>(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
        read: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: FnMut(CollectionPageRequest) -> R,
        R: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        self.read_chunk_with(
            checks,
            site,
            session_generation,
            generation,
            continuation::ChunkSource::default(),
            read,
        )
        .await
    }

    async fn read_chunk_with<F, R>(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
        source: continuation::ChunkSource,
        read: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: FnMut(CollectionPageRequest) -> R,
        R: Future<Output = Result<CollectionPageEvidence, AppError>>,
    {
        supported(site)?;
        let operation_owner = Arc::new(());
        let (scan, webpage) = {
            let mut state = self.state[site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let webpage = current(&state, session_generation)?.api.is_none();
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            state.continuation = None;
            let scan = if let Some(resume) = source.resume {
                // 续读令牌已知，先登记所有者，覆盖actor已提交恢复而Future尚未返回的中断点。
                state.revision = generation;
                state.pending = true;
                state.operation = Some(Operation::Refresh);
                state.operation_owner = Arc::downgrade(&operation_owner);
                state.scan = Some(resume.scan.clone());
                self.collections.resume_scan(&resume.scan).await?;
                resume.scan
            } else {
                self.collections
                    .begin_scan(site, ScanCoverage::Filtered)
                    .await?
            };
            state.revision = generation;
            state.pending = true;
            state.operation = Some(Operation::Refresh);
            state.operation_owner = Arc::downgrade(&operation_owner);
            state.scan = Some(scan.clone());
            (scan, webpage)
        };
        // 只接入已验证的评分3收藏子集，不声明评分1、2或0的写入语义。
        let rules = VoteSemantics::new(site, vec![3], Some(3))?;
        let result = checks
            .run_bounded(
                site,
                generation,
                self.collections.read_scan_bounded_with_timeout(
                    &scan,
                    &rules,
                    PAGE_COUNT,
                    PAGE_LIMIT,
                    std::time::Duration::from_secs(if webpage { 300 } else { 20 }),
                    read,
                ),
                if webpage {
                    305
                } else if site == Site::Konachan {
                    300
                } else {
                    20
                },
            )
            .await;
        let mut state = self.state[site.index()].lock().await;
        if state.revision != generation || !state.pending {
            return Err(AppError::cancelled());
        }
        if let Err(error) = &result {
            let _ = self.collections.pause_scan(&scan).await;
            if error.code == "credentials_rejected" {
                state.active = None;
                state.sync_review = None;
            }
        }
        state.pending = false;
        state.scan = None;
        state.operation_owner = Weak::new();
        let progress = result?;
        if progress.state == crate::storage::mirror::ScanState::Limited
            && progress.next_page <= crate::storage::mirror::MAX_SCAN_PAGES
            && progress.seen < crate::storage::mirror::MAX_MIRROR_ITEMS
            && let Some(boundary) = source.boundary
        {
            state.continuation = Some(continuation::Continuation { scan, boundary });
        }
        self.status_locked(&state).await
    }

    pub async fn verify(
        &self,
        checks: &IdentityChecks,
        query: VerifyQuery,
        generation: u64,
    ) -> Result<ReadVerification, AppError> {
        supported(query.site)?;
        let session = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let response = collection_check::verify_post(
            &checks.client,
            &session.identity,
            session.legacy_transport()?,
            session.anchor,
            query.post_id,
        );
        self.verify_with(checks, query, generation, response).await
    }

    pub(crate) async fn verify_webpage(
        &self,
        checks: &IdentityChecks,
        query: VerifyQuery,
        generation: u64,
        source: &dyn super::webpage_account::AccountWebpage,
    ) -> Result<ReadVerification, AppError> {
        let session = {
            supported(query.site)?;
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let post_id = query.post_id;
        self.verify_with(checks, query, generation, async {
            super::webpage_account::read_post(source, &session.identity, post_id).await
        })
        .await
    }

    async fn verify_with<F>(
        &self,
        checks: &IdentityChecks,
        query: VerifyQuery,
        generation: u64,
        response: F,
    ) -> Result<ReadVerification, AppError>
    where
        F: Future<Output = Result<collection_check::PostObservation, AppError>>,
    {
        supported(query.site)?;
        let operation_owner = Arc::new(());
        let (check, owner, seconds) = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let session = current(&state, query.session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            let check = self
                .collections
                .begin_verification(query.site, query.post_id)
                .await?;
            state.revision = generation;
            state.pending = true;
            state.operation = Some(Operation::Verify);
            state.operation_owner = Arc::downgrade(&operation_owner);
            (
                check,
                account(&session),
                if session.api.is_none() {
                    305
                } else if query.site == Site::Konachan {
                    300
                } else {
                    20
                },
            )
        };
        let rules = VoteSemantics::new(query.site, vec![1, 2, 3], Some(3))?;
        let mut observation = None;
        let result = checks
            .run_bounded(
                query.site,
                generation,
                self.collections.read_verification_with_timeout(
                    &check,
                    &rules,
                    std::time::Duration::from_secs(if seconds == 305 { 300 } else { 20 }),
                    async {
                        let found = response.await?;
                        let vote = found.vote();
                        observation = Some(found);
                        Ok(VoteEvidence {
                            account: owner,
                            post_id: query.post_id,
                            observation: vote,
                        })
                    },
                ),
                seconds,
            )
            .await;
        let mut state = self.state[query.site.index()].lock().await;
        if state.revision != generation || !state.pending {
            return Err(AppError::cancelled());
        }
        state.pending = false;
        state.operation_owner = Weak::new();
        if let Err(error) = result {
            if error.code == "credentials_rejected" {
                state.active = None;
                state.sync_review = None;
            }
            return Err(error);
        }
        Ok(ReadVerification {
            session_generation: query.session_generation,
            post_id: query.post_id,
            observation: observation.ok_or_else(AppError::contract)?,
        })
    }

    pub async fn cancel(
        &self,
        checks: &IdentityChecks,
        site: Site,
        generation: u64,
    ) -> Result<(), AppError> {
        supported(site)?;
        if generation == 0 || generation > 9_007_199_254_740_991 {
            return Err(AppError::cancelled());
        }
        let mut state = self.state[site.index()].lock().await;
        if generation < state.revision {
            return Ok(());
        }
        if state.operation == Some(Operation::Login)
            && (state.pending
                || state
                    .active
                    .as_ref()
                    .is_some_and(|session| session.generation == generation))
        {
            state.active = None;
            state.sync_review = None;
            self.collections.logout(site).await?;
        }
        if let Some(scan) = state.scan.take() {
            let _ = self.collections.pause_scan(&scan).await;
        }
        state.continuation = None;
        state.revision = generation;
        state.pending = false;
        checks.cancel(site, generation).await
    }
    pub async fn logout(
        &self,
        checks: &IdentityChecks,
        site: Site,
        generation: u64,
    ) -> Result<(), AppError> {
        supported(site)?;
        let mut state = self.state[site.index()].lock().await;
        validate_revision(&state, generation)?;
        state.revision = generation;
        state.pending = false;
        state.active = None;
        state.sync_review = None;
        state.scan = None;
        state.continuation = None;
        self.collections.logout(site).await?;
        checks.cancel(site, generation).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ContentRating;
    use crate::storage::ViewedPost;
    use std::{
        future::ready,
        path::PathBuf,
        sync::atomic::{AtomicBool, AtomicU64, Ordering},
    };
    use tokio::sync::oneshot;
    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn api_input() -> CheckInput {
        serde_json::from_value(serde_json::json!({
            "site":"yandere", "username":"synthetic", "password":"synthetic_not_a_secret"
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn api_login_revokes_old_permission_before_cleanup_and_cancel_never_authenticates() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        assert!(reader.uses_api_session(Site::Yandere, 1).await.unwrap());
        reader
            .login_session(&checks, 1, async {
                Ok(CheckReport {
                    site: Site::Konachan,
                    remote_user_id: 7,
                    username: "synthetic".into(),
                    application_login: true,
                })
            })
            .await
            .unwrap();
        let (started, entered) = oneshot::channel();
        let (finish, pending) = oneshot::channel::<()>();
        let owned = reader.clone();
        let c = checks.clone();
        let task = crate::runtime::spawn(async move {
            owned
                .login_after_cleanup(&c, api_input(), 3, None, async {
                    let _ = started.send(());
                    let _ = pending.await;
                    Err(AppError::new("fixture_cleanup", "测试清理未确认，不得认证"))
                })
                .await
        });
        entered.await.unwrap();
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(status.pending);
        assert!(status.identity.is_none());
        assert!(reader.uses_api_session(Site::Yandere, 1).await.is_err());
        reader.cancel(&checks, Site::Yandere, 3).await.unwrap();
        let _ = finish.send(());
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        assert!(
            reader
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .is_some()
        );
        assert!(!reader.uses_api_session(Site::Konachan, 1).await.unwrap());
    }

    #[tokio::test]
    async fn api_cleanup_failure_keeps_account_revoked_and_explicit_retry_can_login() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let error = reader
            .login_after_cleanup(&checks, api_input(), 3, None, async {
                Err(AppError::new("fixture_cleanup", "测试清理失败"))
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "fixture_cleanup");
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending);
        assert!(status.identity.is_none());
        login(&reader, &checks, 8, 4).await;
        assert!(reader.uses_api_session(Site::Yandere, 4).await.unwrap());
        assert_eq!(
            reader
                .uses_api_session(Site::Yandere, 1)
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
    }

    #[tokio::test]
    async fn site_state_locks_and_revisions_are_independent() {
        let directory = Directory::new();
        let reader = directory.reader();
        let mut first = reader.state[Site::Yandere.index()].lock().await;
        first.revision = 50;
        first.pending = true;
        // 持有A站锁期间，B站仍可独立推进；不需要开放B站网络。
        let mut second = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            reader.state[Site::Konachan.index()].lock(),
        )
        .await
        .unwrap();
        assert!(validate_revision(&second, 1).is_ok());
        second.revision = 1;
        second.pending = true;
        second.operation = Some(Operation::Login);
        reader.recover_abandoned(&mut second).await.unwrap();
        assert!(!second.pending);
        assert!(first.pending);
        assert_eq!(first.revision, 50);
        assert_eq!(second.site, Site::Konachan);
    }
    pub(super) struct Directory(pub(super) PathBuf);
    impl Directory {
        pub(super) fn new() -> Self {
            Self(std::env::temp_dir().join(format!(
                "animewallpaper-read-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )))
        }
        pub(super) fn reader(&self) -> Arc<AccountReader> {
            Arc::new(AccountReader::new(Storage::start(self.0.clone()).unwrap()))
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    pub(super) fn session(id: u64, generation: u64) -> Session {
        let identity = CheckReport {
            site: Site::Yandere,
            remote_user_id: id,
            username: "synthetic_user".into(),
            application_login: false,
        };
        let api = ApiSession::new(
            &identity,
            serde_json::from_value(serde_json::json!("a".repeat(40))).unwrap(),
        );
        Session {
            read_only_session: false,
            identity,
            api: Some(api),
            anchor: 900,
            generation,
        }
    }
    pub(super) async fn login(
        reader: &AccountReader,
        checks: &IdentityChecks,
        id: u64,
        generation: u64,
    ) -> ReadStatus {
        reader
            .login_with(
                checks,
                Site::Yandere,
                generation,
                std::future::ready(Ok(session(id, generation))),
            )
            .await
            .unwrap()
    }
    fn query(generation: u64, rating: Rating) -> ReadQuery {
        ReadQuery {
            site: Site::Yandere,
            session_generation: generation,
            rating,
            before: None,
        }
    }
    fn page(request: CollectionPageRequest, count: u32, has_next: bool) -> CollectionPageEvidence {
        let first = 1000 - (request.page - 1) * 24;
        CollectionPageEvidence {
            account: request.account,
            page: request.page,
            has_next,
            items: (0..count)
                .map(|offset| CollectionPostEvidence {
                    post: ViewedPost {
                        site: Site::Yandere,
                        post_id: (first - offset) as u64,
                        width: 800,
                        height: 600,
                        uploader: "synthetic_uploader".into(),
                        content_rating: if offset == 0 {
                            ContentRating::Unknown
                        } else {
                            ContentRating::Safe
                        },
                        aggregate_score: 21,
                        tags: vec!["synthetic_tag".into()],
                    },
                    vote: VoteObservation::Confirmed {
                        score: 3,
                        favorite: Some(true),
                    },
                })
                .collect(),
        }
    }

    #[tokio::test]
    async fn explicit_continuation_keeps_same_scan_and_advances_without_replaying_prior_pages() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        let boundary = Arc::new(Mutex::new(continuation::Boundary::default()));
        let start = reader
            .read_chunk_with(
                &checks,
                Site::Yandere,
                1,
                2,
                continuation::ChunkSource {
                    resume: None,
                    boundary: Some(boundary),
                },
                |request| std::future::ready(Ok(page(request, 24, true))),
            )
            .await
            .unwrap();
        assert!(start.can_continue);
        let scan_id = start.progress.unwrap().scan_id;
        let resume = reader.state[crate::core::Site::Yandere.index()]
            .lock()
            .await
            .continuation
            .take()
            .unwrap();
        let boundary = resume.boundary.clone();
        let mut pages = vec![];
        let next = reader
            .read_chunk_with(
                &checks,
                Site::Yandere,
                1,
                3,
                continuation::ChunkSource {
                    resume: Some(resume),
                    boundary: Some(boundary),
                },
                |request| {
                    pages.push(request.page);
                    let full = request.page == 3;
                    std::future::ready(Ok(page(request, if full { 24 } else { 2 }, full)))
                },
            )
            .await
            .unwrap();
        assert_eq!(pages, [3, 4]);
        assert!(!next.can_continue);
        let progress = next.progress.unwrap();
        assert_eq!(
            (progress.scan_id, progress.next_page, progress.seen),
            (scan_id, 5, 74)
        );
        assert_eq!(progress.coverage, ScanCoverage::Filtered);
        assert_eq!(progress.state, crate::storage::mirror::ScanState::Complete);
        assert_eq!(
            reader
                .continue_read(&checks, Site::Yandere, 1, 4)
                .await
                .unwrap_err()
                .code,
            "collection_restart_required"
        );
    }

    #[tokio::test]
    async fn abandoned_continuation_pauses_committed_cursor_without_resuming_network() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        login(&reader, &checks, 7, 1).await;
        reader
            .read_chunk_with(
                &checks,
                Site::Yandere,
                1,
                2,
                continuation::ChunkSource {
                    resume: None,
                    boundary: Some(Default::default()),
                },
                |request| std::future::ready(Ok(page(request, 24, true))),
            )
            .await
            .unwrap();
        let resume = reader.state[crate::core::Site::Yandere.index()]
            .lock()
            .await
            .continuation
            .take()
            .unwrap();
        let boundary = resume.boundary.clone();
        let (started, started_rx) = oneshot::channel();
        let task_reader = reader.clone();
        let task_checks = checks.clone();
        let task = tokio::spawn(async move {
            let mut started = Some(started);
            task_reader
                .read_chunk_with(
                    &task_checks,
                    Site::Yandere,
                    1,
                    3,
                    continuation::ChunkSource {
                        resume: Some(resume),
                        boundary: Some(boundary),
                    },
                    |_| {
                        started.take().unwrap().send(()).unwrap();
                        std::future::pending::<Result<CollectionPageEvidence, AppError>>()
                    },
                )
                .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), started_rx)
            .await
            .unwrap()
            .unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending && !status.can_continue);
        let progress = status.progress.unwrap();
        assert_eq!((progress.next_page, progress.seen), (3, 48));
        assert_eq!(progress.state, crate::storage::mirror::ScanState::Paused);
        assert_eq!(
            reader
                .continue_read(&checks, Site::Yandere, 1, 4)
                .await
                .unwrap_err()
                .code,
            "collection_restart_required"
        );
    }

    #[tokio::test]
    async fn continuation_failure_cancel_and_account_switch_revoke_only_resume_permission() {
        for kind in ["failure", "cancel", "switch"] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            login(&reader, &checks, 7, 1).await;
            reader
                .read_chunk_with(
                    &checks,
                    Site::Yandere,
                    1,
                    2,
                    continuation::ChunkSource {
                        resume: None,
                        boundary: Some(Default::default()),
                    },
                    |request| std::future::ready(Ok(page(request, 24, true))),
                )
                .await
                .unwrap();
            match kind {
                "failure" => {
                    let resume = reader.state[crate::core::Site::Yandere.index()]
                        .lock()
                        .await
                        .continuation
                        .take()
                        .unwrap();
                    let boundary = resume.boundary.clone();
                    assert!(
                        reader
                            .read_chunk_with(
                                &checks,
                                Site::Yandere,
                                1,
                                3,
                                continuation::ChunkSource {
                                    resume: Some(resume),
                                    boundary: Some(boundary)
                                },
                                |_| std::future::ready(Err(AppError::network()))
                            )
                            .await
                            .is_err()
                    );
                }
                "cancel" => {
                    reader.cancel(&checks, Site::Yandere, 3).await.unwrap();
                }
                "switch" => {
                    login(&reader, &checks, 8, 3).await;
                }
                _ => unreachable!(),
            }
            assert!(
                !reader.status(Site::Yandere).await.unwrap().can_continue,
                "{kind}"
            );
            assert!(
                reader
                    .continue_read(&checks, Site::Yandere, 1, 4)
                    .await
                    .is_err(),
                "{kind}"
            );
            if kind != "switch" {
                assert_eq!(
                    reader
                        .page(query(1, Rating::All))
                        .await
                        .unwrap()
                        .page
                        .items
                        .len(),
                    24
                );
            }
        }
    }

    #[tokio::test]
    async fn rejected_local_login_input_preserves_previous_authoritative_session() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        let input = serde_json::from_value(serde_json::json!({
            "site":"yandere", "username":" synthetic_user", "password":"synthetic_not_a_secret"
        }))
        .unwrap();
        assert_eq!(
            reader.login(&checks, input, 2).await.unwrap_err().code,
            "invalid_credentials_input"
        );
        let status = reader.status(Site::Yandere).await.unwrap();
        assert_eq!(status.identity.unwrap().remote_user_id, 7);
        assert_eq!(status.session_generation, Some(1));
        assert!(!status.pending);
        assert!(reader.page(query(1, Rating::All)).await.is_ok());
        // 本地拒绝没有消费读取器代次，也不撤销旧账号许可。
        let replacement = login(&reader, &checks, 8, 2).await;
        assert_eq!(replacement.identity.unwrap().remote_user_id, 8);
        assert_eq!(replacement.session_generation, Some(2));
    }

    #[tokio::test]
    async fn bounded_refresh_persists_only_the_bound_account_and_filters_unknown_rating() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        let status = login(&reader, &checks, 7, 1).await;
        assert!(status.identity.unwrap().application_login);
        let mut calls = 0;
        let status = reader
            .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                calls += 1;
                assert_eq!(request.limit, 24);
                assert_eq!(request.page, calls);
                std::future::ready(Ok(page(request, 24, true)))
            })
            .await
            .unwrap();
        assert_eq!(calls, 2);
        let progress = status.progress.unwrap();
        assert_eq!(progress.state, crate::storage::mirror::ScanState::Limited);
        assert_eq!(progress.coverage, ScanCoverage::Filtered);
        assert_eq!(progress.seen, 48);
        let all = reader.page(query(1, Rating::All)).await.unwrap();
        assert_eq!(all.page.items.len(), 24);
        assert!(all.page.next_before.is_some());
        assert_eq!(
            reader
                .page(query(1, Rating::Safe))
                .await
                .unwrap()
                .page
                .items[0]
                .post_id,
            999
        );
        assert_eq!(
            reader.page(query(2, Rating::All)).await.unwrap_err().code,
            "cancelled"
        );
        #[cfg(target_os = "linux")]
        assert!(
            reader
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        #[cfg(not(target_os = "linux"))]
        assert_eq!(
            reader.status(Site::Konachan).await.unwrap_err().code,
            "auth_unverified"
        );
    }

    #[tokio::test]
    async fn filtered_short_page_keeps_missing_records_and_never_claims_full_coverage() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        reader
            .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                std::future::ready(Ok(page(request, 2, false)))
            })
            .await
            .unwrap();
        let status = reader
            .refresh_with(&checks, Site::Yandere, 1, 3, |request| {
                std::future::ready(Ok(page(request, 0, false)))
            })
            .await
            .unwrap();
        assert_eq!(status.progress.unwrap().coverage, ScanCoverage::Filtered);
        let items = reader.page(query(1, Rating::All)).await.unwrap().page.items;
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .all(|item| !item.needs_verification && item.favorite == Some(true))
        );
    }

    #[tokio::test]
    async fn oversized_response_does_not_commit_and_invalid_window_never_polls_provider() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        let error = reader
            .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                std::future::ready(Ok(page(request, 25, true)))
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "identity_mismatch");
        assert!(
            reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .is_empty()
        );
        let scan = reader
            .collections
            .begin_scan(Site::Yandere, ScanCoverage::Filtered)
            .await
            .unwrap();
        let rules = VoteSemantics::new(Site::Yandere, vec![3], Some(3)).unwrap();
        for (pages, limit) in [(0, 24), (1001, 24), (2, 0), (2, 49)] {
            assert!(
                reader
                    .collections
                    .read_scan_bounded(&scan, &rules, pages, limit, |_| async {
                        panic!("无效窗口不能请求源站");
                    })
                    .await
                    .is_err()
            );
        }
    }

    #[tokio::test]
    async fn partial_failure_preserves_committed_page_and_retries_start_at_page_one() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        let error = reader
            .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                std::future::ready(if request.page == 1 {
                    Ok(page(request, 24, true))
                } else {
                    Err(AppError::network())
                })
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "network");
        assert_eq!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .progress
                .unwrap()
                .state,
            crate::storage::mirror::ScanState::Paused
        );
        assert_eq!(
            reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            24
        );
        reader
            .refresh_with(&checks, Site::Yandere, 1, 3, |request| {
                assert_eq!(request.page, 1);
                std::future::ready(Ok(page(request, 1, false)))
            })
            .await
            .unwrap();
        assert_eq!(
            reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            24
        );
    }

    #[tokio::test]
    async fn pre_cancel_for_each_site_never_polls_authentication() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        reader.cancel(&checks, Site::Yandere, 1).await.unwrap();
        #[cfg(target_os = "linux")]
        reader.cancel(&checks, Site::Konachan, 2).await.unwrap();
        let polled = AtomicBool::new(false);
        for (site, generation) in [(Site::Yandere, 1), (Site::Konachan, 2)] {
            assert!(
                reader
                    .login_with(&checks, site, generation, async {
                        polled.store(true, Ordering::SeqCst);
                        Ok(session(7, generation))
                    })
                    .await
                    .is_err()
            );
        }
        assert!(!polled.load(Ordering::SeqCst));
        assert!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .identity
                .is_none()
        );
    }

    #[tokio::test]
    async fn cancelling_pending_or_just_completed_login_revokes_credentials_but_old_cancel_does_not()
     {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<Session>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .login_with(&checks, Site::Yandere, 1, async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        start.await.unwrap();
        reader.cancel(&checks, Site::Yandere, 1).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(finish.is_closed());
        login(&reader, &checks, 7, 2).await;
        let weak = Arc::downgrade(
            reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .active
                .as_ref()
                .unwrap(),
        );
        reader.cancel(&checks, Site::Yandere, 2).await.unwrap();
        assert!(weak.upgrade().is_none());
        login(&reader, &checks, 9, 3).await;
        reader.cancel(&checks, Site::Yandere, 2).await.unwrap();
        assert_eq!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .identity
                .unwrap()
                .remote_user_id,
            9
        );
    }

    #[tokio::test]
    async fn cancel_refresh_keeps_memory_session_and_releases_pending_network_for_retry() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        login(&reader, &checks, 7, 1).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<CollectionPageEvidence>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                let mut started = Some(started);
                let mut response = Some(response);
                reader
                    .refresh_with(&checks, Site::Yandere, 1, 2, |_| {
                        let started = started.take().unwrap();
                        let response = response.take().unwrap();
                        async {
                            started.send(()).unwrap();
                            Ok(response.await.unwrap())
                        }
                    })
                    .await
            })
        };
        start.await.unwrap();
        reader.cancel(&checks, Site::Yandere, 2).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(finish.is_closed());
        assert_eq!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .session_generation,
            Some(1)
        );
        reader
            .refresh_with(&checks, Site::Yandere, 1, 3, |request| {
                std::future::ready(Ok(page(request, 1, false)))
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn account_switch_drops_old_refresh_and_never_serves_a_stale_account_page() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        login(&reader, &checks, 7, 1).await;
        reader
            .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                std::future::ready(Ok(page(request, 1, false)))
            })
            .await
            .unwrap();
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<CollectionPageEvidence>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                let mut started = Some(started);
                let mut response = Some(response);
                reader
                    .refresh_with(&checks, Site::Yandere, 1, 3, |_| {
                        let started = started.take().unwrap();
                        let response = response.take().unwrap();
                        async {
                            started.send(()).unwrap();
                            Ok(response.await.unwrap())
                        }
                    })
                    .await
            })
        };
        start.await.unwrap();
        // 新登录先使旧许可失效；额度尚未退出时可返回busy，随后明确重试。
        let _ = reader
            .login_with(
                &checks,
                Site::Yandere,
                4,
                std::future::ready(Ok(session(9, 4))),
            )
            .await;
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(finish.is_closed());
        login(&reader, &checks, 9, 5).await;
        assert!(
            reader
                .page(query(5, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .is_empty()
        );
        assert!(reader.page(query(1, Rating::All)).await.is_err());
        login(&reader, &checks, 7, 6).await;
        assert_eq!(
            reader
                .page(query(6, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn rejected_refresh_clears_memory_permission_and_transient_errors_keep_it() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        for (generation, code) in [
            (2, "network"),
            (3, "collection_session_unverified"),
            (4, "credentials_rejected"),
        ] {
            assert!(
                reader
                    .refresh_with(&checks, Site::Yandere, 1, generation, |_| {
                        std::future::ready(Err(AppError::new(code, "synthetic")))
                    })
                    .await
                    .is_err()
            );
            assert_eq!(
                reader
                    .status(Site::Yandere)
                    .await
                    .unwrap()
                    .identity
                    .is_some(),
                code != "credentials_rejected"
            );
        }
    }

    #[tokio::test]
    async fn login_storage_failure_finishes_pending_state_without_polling_credentials() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        login(&reader, &checks, 7, 1).await;
        let old = Arc::downgrade(
            reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .active
                .as_ref()
                .unwrap(),
        );
        // 只破坏专属临时库，复现登录准备阶段的持久许可写入失败。
        let database = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
        database
            .execute("DROP TABLE account_read_sessions", [])
            .unwrap();
        let polled = AtomicBool::new(false);
        let error = reader
            .login_with(&checks, Site::Yandere, 2, async {
                polled.store(true, Ordering::Relaxed);
                Ok(session(9, 2))
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "storage");
        assert!(!polled.load(Ordering::Relaxed));
        assert!(old.upgrade().is_none());
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending);
        assert!(status.identity.is_none());
        assert_eq!(
            reader.page(query(1, Rating::All)).await.unwrap_err().code,
            "login_required"
        );
    }

    #[tokio::test]
    async fn restart_requires_new_identity_and_credentials_are_absent_from_dto_and_database() {
        let directory = Directory::new();
        let checks = IdentityChecks::new().unwrap();
        {
            let reader = directory.reader();
            let status = login(&reader, &checks, 7, 1).await;
            assert!(
                !serde_json::to_string(&status)
                    .unwrap()
                    .contains(&"a".repeat(40))
            );
            assert_eq!(
                format!(
                    "{:?}",
                    reader.state[crate::core::Site::Yandere.index()]
                        .lock()
                        .await
                        .active
                        .as_ref()
                        .unwrap()
                ),
                "ReadSession([redacted])"
            );
            reader
                .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                    std::future::ready(Ok(page(request, 2, false)))
                })
                .await
                .unwrap();
            // 不先退出，覆盖应用结束时仍有已认证会话的恢复边界。
        }
        let reader = directory.reader();
        assert!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        assert_eq!(
            reader.page(query(1, Rating::All)).await.unwrap_err().code,
            "login_required"
        );
        login(&reader, &checks, 9, 4).await;
        assert!(
            reader
                .page(query(4, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .is_empty()
        );
        login(&reader, &checks, 7, 5).await;
        assert_eq!(
            reader
                .page(query(5, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            2
        );
        for entry in std::fs::read_dir(&directory.0).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let bytes = std::fs::read(path).unwrap();
                for secret in [
                    "a".repeat(40),
                    "password_hash".into(),
                    "synthetic_user".into(),
                ] {
                    assert!(
                        !bytes
                            .windows(secret.len())
                            .any(|part| part == secret.as_bytes())
                    );
                }
            }
        }
        let value = serde_json::json!({"site":"yandere","sessionGeneration":4,"rating":"all","before":null,"remoteUserId":7});
        assert!(serde_json::from_value::<ReadQuery>(value).is_err());
    }

    fn verify_query(generation: u64, post_id: u64) -> VerifyQuery {
        VerifyQuery {
            site: Site::Yandere,
            session_generation: generation,
            post_id,
        }
    }
    #[tokio::test]
    async fn dropped_reader_verification_recovers_pending_state_and_allows_retry() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<collection_check::PostObservation>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .verify_with(&checks, verify_query(1, 1000), 3, async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        start.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(finish.is_closed());
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending, "调用者中断后不能永久保留处理中状态");
        assert_eq!(status.session_generation, Some(1));
        reader
            .verify_with(
                &checks,
                verify_query(1, 1000),
                4,
                std::future::ready(Ok(observation(
                    collection_check::PostOutcome::HighestScoreConfirmed,
                    Some(3),
                ))),
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn dropped_reader_login_revokes_permission_and_keeps_old_mirror_for_reauthentication() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let old_session = Arc::downgrade(
            reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .active
                .as_ref()
                .unwrap(),
        );
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<Session>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .login_with(&checks, Site::Yandere, 3, async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        start.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(finish.is_closed());
        assert!(old_session.upgrade().is_none());
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending && status.identity.is_none());
        assert_eq!(
            reader.page(query(1, Rating::All)).await.unwrap_err().code,
            "login_required"
        );
        let database = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
        let id: Option<i64> = database
            .query_row(
                "SELECT remote_user_id FROM account_read_sessions WHERE site='yandere'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(id.is_none());
        login(&reader, &checks, 7, 4).await;
        assert_eq!(
            reader
                .page(query(4, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn dropped_reader_refresh_pauses_after_committed_page_and_direct_retry_starts_at_one() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        login(&reader, &checks, 7, 1).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<CollectionPageEvidence>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                let mut waiting = Some((started, response));
                reader
                    .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                        let wait = if request.page == 2 {
                            waiting.take()
                        } else {
                            None
                        };
                        async move {
                            if let Some((started, response)) = wait {
                                started.send(()).unwrap();
                                Ok(response.await.unwrap())
                            } else {
                                Ok(page(request, 24, true))
                            }
                        }
                    })
                    .await
            })
        };
        start.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(finish.is_closed());
        // 直接读取镜像触发恢复，不依赖先轮询状态或显式取消。
        let items = reader.page(query(1, Rating::All)).await.unwrap().page.items;
        assert_eq!(items.len(), 24);
        assert!(
            items
                .iter()
                .all(|item| item.favorite == Some(true) && !item.needs_verification)
        );
        let progress = reader
            .status(Site::Yandere)
            .await
            .unwrap()
            .progress
            .unwrap();
        assert_eq!(progress.state, crate::storage::mirror::ScanState::Paused);
        assert_eq!(progress.seen, 24);
        assert_eq!(progress.next_page, 2);
        reader
            .refresh_with(&checks, Site::Yandere, 1, 3, |request| {
                assert_eq!(request.page, 1);
                std::future::ready(Ok(page(request, 1, false)))
            })
            .await
            .unwrap();
        assert_eq!(
            reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            24
        );
    }

    #[tokio::test]
    async fn dropped_reader_after_completed_scan_keeps_committed_completion() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        login(&reader, &checks, 7, 1).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<CollectionPageEvidence>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                let mut waiting = Some((started, response));
                reader
                    .refresh_with(&checks, Site::Yandere, 1, 2, |request| {
                        let (started, response) = waiting.take().unwrap();
                        async move {
                            started
                                .send(request)
                                .unwrap_or_else(|_| panic!("测试请求接收者消失"));
                            Ok(response.await.unwrap())
                        }
                    })
                    .await
            })
        };
        let request = start.await.unwrap();
        // 锁定读取器收尾，允许协调层先完成提交，确定性复现已提交但调用未返回。
        let guard = reader.state[crate::core::Site::Yandere.index()]
            .lock()
            .await;
        finish
            .send(page(request, 1, false))
            .unwrap_or_else(|_| panic!("测试响应接收者消失"));
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if reader
                    .collections
                    .progress(Site::Yandere)
                    .await
                    .unwrap()
                    .unwrap()
                    .state
                    == crate::storage::mirror::ScanState::Complete
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        drop(guard);
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending);
        assert_eq!(
            status.progress.unwrap().state,
            crate::storage::mirror::ScanState::Complete
        );
        assert_eq!(
            reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn dropped_reader_after_rejection_clears_stale_identity_before_returning_status() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<()>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .verify_with(&checks, verify_query(1, 1000), 3, async {
                        started.send(()).unwrap();
                        response.await.unwrap();
                        Err(AppError::new("credentials_rejected", "synthetic"))
                    })
                    .await
            })
        };
        start.await.unwrap();
        let guard = reader.state[crate::core::Site::Yandere.index()]
            .lock()
            .await;
        finish.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                match reader.collections.progress(Site::Yandere).await {
                    Err(error) if error.code == "login_required" => break,
                    _ => tokio::task::yield_now().await,
                }
            }
        })
        .await
        .unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        drop(guard);
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending && status.identity.is_none());
        assert_eq!(
            reader.page(query(1, Rating::All)).await.unwrap_err().code,
            "login_required"
        );
        login(&reader, &checks, 7, 4).await;
        assert_eq!(
            reader
                .page(query(4, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn abandoned_recovery_storage_failure_blocks_network_and_can_retry_cleanup() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<collection_check::PostObservation>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .verify_with(&checks, verify_query(1, 1000), 3, async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        start.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(finish.is_closed());
        let database = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
        database
            .execute(
                "ALTER TABLE account_scans RENAME TO interrupted_account_scans",
                [],
            )
            .unwrap();
        assert_eq!(
            reader.status(Site::Yandere).await.unwrap_err().code,
            "storage"
        );
        assert!(
            reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .pending
        );
        let error = reader
            .verify_with(&checks, verify_query(1, 1000), 4, async {
                panic!("清理失败不得发起新网络")
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "storage");
        database
            .execute(
                "ALTER TABLE interrupted_account_scans RENAME TO account_scans",
                [],
            )
            .unwrap();
        reader
            .verify_with(
                &checks,
                verify_query(1, 1000),
                4,
                std::future::ready(Ok(observation(
                    collection_check::PostOutcome::HighestScoreConfirmed,
                    Some(3),
                ))),
            )
            .await
            .unwrap();
        assert!(!reader.status(Site::Yandere).await.unwrap().pending);
    }
    fn observation(
        outcome: collection_check::PostOutcome,
        score: Option<i32>,
    ) -> collection_check::PostObservation {
        collection_check::PostObservation { outcome, score }
    }
    pub(super) async fn seed(reader: &AccountReader, checks: &IdentityChecks) {
        login(reader, checks, 7, 1).await;
        reader
            .refresh_with(checks, Site::Yandere, 1, 2, |request| {
                std::future::ready(Ok(page(request, 1, false)))
            })
            .await
            .unwrap();
    }

    fn seed_sync(directory: &Directory, user: u64, state: &str, target: i32, base: i32) -> i64 {
        let database = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
        database.execute("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',?1,1000,?2,?3,?4)",rusqlite::params![user as i64,target,base,state]).unwrap();
        database.last_insert_rowid()
    }
    fn inspection_query(session_generation: u64, operation_id: i64) -> SyncInspectionQuery {
        SyncInspectionQuery {
            site: Site::Yandere,
            session_generation,
            operation_id,
        }
    }
    async fn queue_state(reader: &AccountReader) -> crate::storage::sync_queue::SyncState {
        reader
            .sync_history(SyncHistoryQuery {
                site: Site::Yandere,
                session_generation: 1,
                after: None,
                confirmed_only: false,
                unresolved_only: false,
                post_id: None,
            })
            .await
            .unwrap()
            .page
            .items[0]
            .state
    }
    #[tokio::test]
    async fn readonly_sync_inspection_keeps_lower_missing_and_hidden_unknown_and_only_confirms_highest()
     {
        use crate::{accounts::sync::SyncOutcome, storage::sync_queue::SyncState};
        use collection_check::PostOutcome::*;
        for (outcome, score) in [
            (HighestScoreConfirmed, Some(3)),
            (LowerScoreObserved, Some(4)),
            (NoVoteEvidence, None),
            (PostUnavailable, None),
        ] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            let id = seed_sync(&directory, 7, "unknown", 3, 0);
            let result = reader
                .inspect_sync_with(&checks, inspection_query(1, id), 3, |post| {
                    assert_eq!(post, 1000);
                    std::future::ready(Ok(observation(outcome, score)))
                })
                .await
                .unwrap();
            let confirmed = outcome == HighestScoreConfirmed;
            assert_eq!(
                result.outcome,
                if confirmed {
                    SyncOutcome::Confirmed
                } else {
                    SyncOutcome::Unknown
                }
            );
            assert_eq!(
                queue_state(&reader).await,
                if confirmed {
                    SyncState::Confirmed
                } else {
                    SyncState::Unknown
                }
            );
            let mirror = reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .remove(0);
            assert_eq!(mirror.my_vote, Some(3));
            assert_eq!(mirror.favorite, Some(true));
            assert_eq!(mirror.needs_verification, !confirmed);
            assert!(!reader.status(Site::Yandere).await.unwrap().pending);
            let bytes = serde_json::to_string(&result).unwrap();
            assert!(!bytes.contains("synthetic_user") && !bytes.contains(&"a".repeat(40)));
        }
    }
    #[tokio::test]
    async fn readonly_sync_inspection_can_pause_or_mark_conflict_but_never_create_submission() {
        use crate::{accounts::sync::SyncOutcome, storage::sync_queue::SyncState};
        for (target, base, expected, state) in [
            (2, 3, SyncOutcome::RetryRequired, SyncState::Paused),
            (2, 0, SyncOutcome::Conflict, SyncState::Conflict),
        ] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            let id = seed_sync(&directory, 7, "pending", target, base);
            let result = reader
                .inspect_sync_with(&checks, inspection_query(1, id), 3, |_| {
                    std::future::ready(Ok(observation(
                        collection_check::PostOutcome::HighestScoreConfirmed,
                        Some(3),
                    )))
                })
                .await
                .unwrap();
            assert_eq!(result.outcome, expected);
            assert_eq!(queue_state(&reader).await, state);
        }
    }
    #[tokio::test]
    async fn conflict_can_be_rechecked_readonly_until_remote_reaches_the_original_target() {
        use crate::{accounts::sync::SyncOutcome, storage::sync_queue::SyncState};
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let id = seed_sync(&directory, 7, "conflict", 3, 0);
        for (generation, outcome, score, expected) in [
            (
                3,
                collection_check::PostOutcome::LowerScoreObserved,
                2,
                SyncOutcome::Conflict,
            ),
            (
                4,
                collection_check::PostOutcome::HighestScoreConfirmed,
                3,
                SyncOutcome::Confirmed,
            ),
        ] {
            let result = reader
                .inspect_sync_with(&checks, inspection_query(1, id), generation, |_| {
                    std::future::ready(Ok(observation(outcome, Some(score))))
                })
                .await
                .unwrap();
            assert_eq!(result.outcome, expected);
            assert!(!reader.status(Site::Yandere).await.unwrap().pending);
        }
        assert_eq!(queue_state(&reader).await, SyncState::Confirmed);
        let db = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM sync_operations", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn sync_inspection_rejects_other_account_old_session_invalid_ids_and_final_states_before_read()
     {
        for (user, state, generation) in [
            (8, "unknown", 1),
            (7, "confirmed", 1),
            (7, "failed", 1),
            (7, "unknown", 2),
        ] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            let id = seed_sync(&directory, user, state, 3, 0);
            assert!(
                reader
                    .inspect_sync_with(&checks, inspection_query(generation, id), 3, |_| async {
                        panic!("无许可不读取")
                    })
                    .await
                    .is_err()
            );
            assert!(!reader.status(Site::Yandere).await.unwrap().pending);
        }
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        for id in [0, -1] {
            assert_eq!(
                reader
                    .inspect_sync_with(&checks, inspection_query(1, id), 3, |_| async {
                        panic!("非法ID不读取")
                    })
                    .await
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        assert!(serde_json::from_value::<SyncInspectionQuery>(serde_json::json!({"site":"yandere","sessionGeneration":1,"operationId":1,"targetVote":3})).is_err());
    }
    #[tokio::test]
    async fn rejected_sync_inspection_revokes_identity_but_transient_failure_preserves_session() {
        for rejected in [false, true] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            let id = seed_sync(&directory, 7, "unknown", 3, 0);
            let code = if rejected {
                "credentials_rejected"
            } else {
                "network"
            };
            let error = reader
                .inspect_sync_with(&checks, inspection_query(1, id), 3, |_| {
                    std::future::ready(Err(AppError::new(code, "synthetic private response")))
                })
                .await
                .unwrap_err();
            assert_eq!(error.code, code);
            let status = reader.status(Site::Yandere).await.unwrap();
            assert!(!status.pending);
            assert_eq!(status.identity.is_none(), rejected);
            if rejected {
                login(&reader, &checks, 7, 4).await;
            }
            let page = reader
                .page(query(if rejected { 4 } else { 1 }, Rating::All))
                .await
                .unwrap();
            assert_eq!(page.page.items[0].my_vote, Some(3));
        }
    }
    #[tokio::test]
    async fn dropped_sync_inspection_recovers_pending_and_never_replays_write() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let id = seed_sync(&directory, 7, "pending", 3, 0);
        let (started, signal) = oneshot::channel();
        let (finish, response) = oneshot::channel::<collection_check::PostObservation>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .inspect_sync_with(&checks, inspection_query(1, id), 3, |_| async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        signal.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(finish.is_closed());
        assert!(!reader.status(Site::Yandere).await.unwrap().pending);
        assert_eq!(
            queue_state(&reader).await,
            crate::storage::sync_queue::SyncState::Paused
        );
        let result = reader
            .inspect_sync_with(&checks, inspection_query(1, id), 4, |_| {
                std::future::ready(Ok(observation(
                    collection_check::PostOutcome::HighestScoreConfirmed,
                    Some(3),
                )))
            })
            .await
            .unwrap();
        assert_eq!(
            result.outcome,
            crate::accounts::sync::SyncOutcome::Confirmed
        );
    }
    #[tokio::test]
    async fn cancelled_or_switched_sync_inspection_drops_read_and_rejects_late_result() {
        for switched in [false, true] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = Arc::new(IdentityChecks::new().unwrap());
            seed(&reader, &checks).await;
            let id = seed_sync(&directory, 7, "unknown", 3, 0);
            let (started, signal) = oneshot::channel();
            let (finish, response) = oneshot::channel::<collection_check::PostObservation>();
            let task = {
                let reader = reader.clone();
                let checks = checks.clone();
                tokio::spawn(async move {
                    reader
                        .inspect_sync_with(&checks, inspection_query(1, id), 3, |_| async {
                            started.send(()).unwrap();
                            Ok(response.await.unwrap())
                        })
                        .await
                })
            };
            signal.await.unwrap();
            if switched {
                let switch = reader
                    .login_with(
                        &checks,
                        Site::Yandere,
                        4,
                        std::future::ready(Ok(session(8, 4))),
                    )
                    .await;
                if let Err(error) = switch {
                    assert_eq!(error.code, "busy", "旧读取实际退出前不提前归还站点额度");
                }
            } else {
                reader.cancel(&checks, Site::Yandere, 3).await.unwrap();
            }
            assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
            assert!(finish.is_closed());
            if switched {
                login(&reader, &checks, 8, 5).await;
                assert!(
                    reader
                        .sync_history(SyncHistoryQuery {
                            site: Site::Yandere,
                            session_generation: 5,
                            after: None,
                            confirmed_only: false,
                            unresolved_only: false,
                            post_id: None,
                        })
                        .await
                        .unwrap()
                        .page
                        .items
                        .is_empty()
                );
                login(&reader, &checks, 7, 6).await;
            }
            let mirror = reader
                .page(query(if switched { 6 } else { 1 }, Rating::All))
                .await
                .unwrap();
            assert_eq!(mirror.page.items[0].my_vote, Some(3));
        }
    }

    #[tokio::test]
    async fn single_verification_keeps_lower_missing_or_hidden_states_and_confirms_highest() {
        use collection_check::PostOutcome::*;
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        for (generation, outcome, score) in [
            (3, LowerScoreObserved, Some(4)),
            (4, NoVoteEvidence, None),
            (5, PostUnavailable, None),
            (6, HighestScoreConfirmed, Some(3)),
        ] {
            let result = reader
                .verify_with(
                    &checks,
                    verify_query(1, 1000),
                    generation,
                    std::future::ready(Ok(observation(outcome, score))),
                )
                .await
                .unwrap();
            assert_eq!(result.post_id, 1000);
            assert_eq!(result.session_generation, 1);
            assert_eq!(result.observation.score, score);
            let item = reader
                .page(query(1, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .remove(0);
            assert_eq!(item.my_vote, Some(3));
            assert_eq!(item.favorite, Some(true));
            assert_eq!(item.needs_verification, generation != 6);
            assert!(item.post.is_some());
            assert!(!reader.status(Site::Yandere).await.unwrap().pending);
        }
    }

    #[tokio::test]
    async fn score_two_verification_preserves_record_and_metadata_but_excludes_it_from_favorites() {
        use collection_check::PostOutcome::*;
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let original = reader
            .page(query(1, Rating::All))
            .await
            .unwrap()
            .page
            .items
            .remove(0)
            .post;
        for (generation, outcome, score, expected_vote, expected_favorite, needs_verification) in [
            (3, LowerScoreObserved, Some(2), 2, false, false),
            (4, LowerScoreObserved, Some(1), 1, false, false),
            (5, NoVoteEvidence, None, 1, false, true),
            (6, PostUnavailable, None, 1, false, true),
            (7, HighestScoreConfirmed, Some(3), 3, true, false),
        ] {
            reader
                .verify_with(
                    &checks,
                    verify_query(1, 1000),
                    generation,
                    ready(Ok(observation(outcome, score))),
                )
                .await
                .unwrap();
            let favorites = reader.page(query(1, Rating::All)).await.unwrap().page.items;
            assert_eq!(favorites.len(), usize::from(expected_favorite));
            let all = reader
                .collections
                .mirror_page(
                    Site::Yandere,
                    MirrorQuery {
                        rating: Rating::All,
                        favorites_only: false,
                        before: None,
                        limit: 24,
                    },
                )
                .await
                .unwrap();
            assert_eq!(all.items.len(), 1);
            let item = &all.items[0];
            assert_eq!(
                (item.my_vote, item.favorite, item.needs_verification),
                (
                    Some(expected_vote),
                    Some(expected_favorite),
                    needs_verification
                )
            );
            assert_eq!(
                serde_json::to_value(&item.post).unwrap(),
                serde_json::to_value(&original).unwrap()
            );
        }
    }

    #[tokio::test]
    async fn score_two_inspection_can_confirm_target_or_conflict_without_sending() {
        use crate::{accounts::sync::SyncOutcome, storage::sync_queue::SyncState};
        use collection_check::PostOutcome::LowerScoreObserved;
        for (target, base, expected, expected_state) in [
            (2, 3, SyncOutcome::Confirmed, SyncState::Confirmed),
            (3, 2, SyncOutcome::RetryRequired, SyncState::Paused),
            (3, 0, SyncOutcome::Conflict, SyncState::Conflict),
        ] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            let id = seed_sync(&directory, 7, "unknown", target, base);
            let result = reader
                .inspect_sync_with(&checks, inspection_query(1, id), 3, |_| {
                    ready(Ok(observation(LowerScoreObserved, Some(2))))
                })
                .await
                .unwrap();
            assert_eq!(result.outcome, expected);
            assert_eq!(queue_state(&reader).await, expected_state);
            assert!(
                reader
                    .page(query(1, Rating::All))
                    .await
                    .unwrap()
                    .page
                    .items
                    .is_empty()
            );
            let all = reader
                .collections
                .mirror_page(
                    Site::Yandere,
                    MirrorQuery {
                        rating: Rating::All,
                        favorites_only: false,
                        before: None,
                        limit: 24,
                    },
                )
                .await
                .unwrap();
            assert_eq!(
                (
                    all.items[0].my_vote,
                    all.items[0].favorite,
                    all.items[0].needs_verification
                ),
                (Some(2), Some(false), false)
            );
        }
    }

    #[tokio::test]
    async fn verification_invalid_scope_never_polls_network_or_leaves_pending_state() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        for query in [
            verify_query(9, 1000),
            verify_query(1, 0),
            verify_query(1, 999),
            VerifyQuery {
                site: Site::Konachan,
                session_generation: 1,
                post_id: 1000,
            },
        ] {
            assert!(
                reader
                    .verify_with(&checks, query, 3, async {
                        panic!("越界核验不得请求源站")
                    })
                    .await
                    .is_err()
            );
            assert!(!reader.status(Site::Yandere).await.unwrap().pending);
        }
        let value = serde_json::json!({"site":"yandere","sessionGeneration":1,"postId":1000,"remoteUserId":9});
        assert!(serde_json::from_value::<VerifyQuery>(value).is_err());
    }

    #[tokio::test]
    async fn cancelled_verification_drops_network_preserves_session_and_releases_budget() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<collection_check::PostObservation>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .verify_with(&checks, verify_query(1, 1000), 3, async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        start.await.unwrap();
        let error = reader
            .refresh_with(&checks, Site::Yandere, 1, 4, |_| async {
                panic!("核验中不启动扫描")
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "busy");
        reader.cancel(&checks, Site::Yandere, 3).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(finish.is_closed());
        assert_eq!(
            reader
                .status(Site::Yandere)
                .await
                .unwrap()
                .session_generation,
            Some(1)
        );
        assert!(
            !reader.page(query(1, Rating::All)).await.unwrap().page.items[0].needs_verification
        );
        reader
            .verify_with(
                &checks,
                verify_query(1, 1000),
                4,
                std::future::ready(Ok(observation(
                    collection_check::PostOutcome::HighestScoreConfirmed,
                    Some(3),
                ))),
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn failed_verification_preserves_mirror_and_only_explicit_rejection_revokes_session() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        for (generation, code) in [
            (3, "network"),
            (4, "collection_session_unverified"),
            (5, "credentials_rejected"),
        ] {
            let error = reader
                .verify_with(
                    &checks,
                    verify_query(1, 1000),
                    generation,
                    std::future::ready(Err(AppError::new(code, "synthetic"))),
                )
                .await
                .unwrap_err();
            assert_eq!(error.code, code);
            let status = reader.status(Site::Yandere).await.unwrap();
            assert!(!status.pending);
            assert_eq!(status.identity.is_some(), code != "credentials_rejected");
        }
        assert_eq!(
            reader.page(query(1, Rating::All)).await.unwrap_err().code,
            "login_required"
        );
        login(&reader, &checks, 7, 6).await;
        let item = reader
            .page(query(6, Rating::All))
            .await
            .unwrap()
            .page
            .items
            .remove(0);
        assert_eq!(item.my_vote, Some(3));
        assert_eq!(item.favorite, Some(true));
        assert!(!item.needs_verification);
    }

    #[tokio::test]
    async fn logout_during_verification_cancels_old_account_and_hides_private_page() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        let (started, start) = oneshot::channel();
        let (finish, response) = oneshot::channel::<collection_check::PostObservation>();
        let task = {
            let reader = reader.clone();
            let checks = checks.clone();
            tokio::spawn(async move {
                reader
                    .verify_with(&checks, verify_query(1, 1000), 3, async {
                        started.send(()).unwrap();
                        Ok(response.await.unwrap())
                    })
                    .await
            })
        };
        start.await.unwrap();
        reader.logout(&checks, Site::Yandere, 4).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert!(finish.is_closed());
        login(&reader, &checks, 9, 5).await;
        assert!(
            reader
                .page(query(5, Rating::All))
                .await
                .unwrap()
                .page
                .items
                .is_empty()
        );
        login(&reader, &checks, 7, 6).await;
        assert!(
            !reader.page(query(6, Rating::All)).await.unwrap().page.items[0].needs_verification
        );
    }
}
