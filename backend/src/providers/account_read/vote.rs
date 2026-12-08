//! 单图0至3评分：复用详情权威观测，以短时单次许可接既有持久同步协调器。
//! 普通版本绑定当前图片；account-write构建另外限定专用启动器范围。
use super::*;
use crate::accounts::sync::{SyncOutcome, SyncReadRequest, SyncWriteRequest};
use std::time::{Duration, SystemTime};
use tokio::time::Instant;

const REVIEW_LIFETIME: Duration = Duration::from_secs(5 * 60);

// 每站仅缓存当前详情的一次权威观测；账号代次变化后不可复用。
pub(super) struct ObservedVote {
    pub session_generation: u64,
    pub post_id: u64,
    pub score: i32,
    pub issued: Instant,
}

pub(crate) fn require_controlled_transition(base: i32, target: i32) -> Result<(), AppError> {
    require_transition(base, target, partial_score_trial())
}

fn partial_score_trial() -> bool {
    cfg!(feature = "account-write")
        && std::env::var("ANIMEWALLPAPER_K_API_VOTE_STEPS").as_deref() == Ok("1-2")
        && std::env::var("ANIMEWALLPAPER_K_API_WRITE_TRIAL").as_deref() == Ok("1")
}

fn require_transition(base: i32, target: i32, partial_scores: bool) -> Result<(), AppError> {
    if (0..=3).contains(&base)
        && (0..=3).contains(&target)
        && base != target
        && (!cfg!(feature = "account-write")
            || if partial_scores {
                matches!((base, target), (0, 1) | (1, 2) | (2, 0))
            } else {
                matches!((base, target), (0, 3) | (3, 0))
            })
    {
        Ok(())
    } else {
        Err(AppError::new(
            "vote_base_scope_denied",
            "评分必须为0至3且目标不同于当前评分",
        ))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteWriteScope {
    pub post_id: u64,
    pub targets: Vec<i32>,
}

#[cfg(any(test, feature = "account-write"))]
fn parse_scope(value: Option<&str>) -> Result<VoteWriteScope, AppError> {
    let post_id = value
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|id| (1..=9_007_199_254_740_991).contains(id))
        .ok_or_else(|| AppError::new("vote_scope_denied", "受控图片范围无效，未准备发送"))?;
    Ok(VoteWriteScope {
        post_id,
        targets: vec![0, 3],
    })
}

#[cfg(feature = "account-write")]
pub fn controlled_vote_scope() -> Result<VoteWriteScope, AppError> {
    let mut scope = parse_scope(
        std::env::var("ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID")
            .ok()
            .as_deref(),
    )?;
    if partial_score_trial() {
        scope.targets = vec![0, 1, 2];
    }
    Ok(scope)
}

/// 这里只返回图片范围，不产生账号审阅或发送许可。
pub fn vote_scope(post_id: Option<u64>) -> Result<VoteWriteScope, AppError> {
    #[cfg(feature = "account-write")]
    {
        let scope = controlled_vote_scope()?;
        if post_id.is_some_and(|id| id != scope.post_id) {
            return Err(AppError::new("vote_scope_denied", "图片不在受控范围内"));
        }
        Ok(scope)
    }
    #[cfg(not(feature = "account-write"))]
    {
        let post_id = post_id
            .filter(|id| (1..=9_007_199_254_740_991).contains(id))
            .ok_or_else(|| AppError::new("invalid_input", "请从当前图片打开评分操作"))?;
        Ok(VoteWriteScope {
            post_id,
            targets: vec![0, 1, 2, 3],
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VoteReviewQuery {
    pub site: Site,
    pub session_generation: u64,
    pub post_id: u64,
    pub target_vote: i32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VoteReviewScope {
    pub site: Site,
    pub session_generation: u64,
    pub review_id: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VoteConfirmation {
    pub site: Site,
    pub session_generation: u64,
    pub review_id: u64,
    pub confirmed_post_id: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteReviewReport {
    pub session_generation: u64,
    pub review_id: u64,
    pub post_id: u64,
    pub base_vote: i32,
    pub target_vote: i32,
    pub username: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteReceipt {
    pub session_generation: u64,
    #[serde(serialize_with = "crate::storage::ipc_integer::serialize")]
    pub operation_id: i64,
    pub post_id: u64,
    pub outcome: SyncOutcome,
}
pub(super) struct Review {
    observed_base: bool,
    account: AccountIdentity,
    session_generation: u64,
    revision: u64,
    post_id: u64,
    base_vote: i32,
    target_vote: i32,
    issued: SystemTime,
    expires: Instant,
}
impl Review {
    fn fresh(&self) -> bool {
        Instant::now() < self.expires
            && SystemTime::now()
                .duration_since(self.issued)
                .is_ok_and(|age| age < REVIEW_LIFETIME)
    }
}
fn expired() -> AppError {
    AppError::new(
        "vote_review_expired",
        "评分审阅已失效，请重新读取当前个人评分",
    )
}
fn validate_query(query: &VoteReviewQuery) -> Result<(), AppError> {
    supported(query.site)?;
    #[cfg(all(feature = "account-write", not(test)))]
    {
        let scope = controlled_vote_scope()?;
        if scope.post_id != query.post_id || !scope.targets.contains(&query.target_vote) {
            return Err(AppError::new(
                "vote_scope_denied",
                "当前受控验证只允许启动器指定图片的评分0／3，未准备发送",
            ));
        }
    }
    if !(1..=9_007_199_254_740_991).contains(&query.post_id)
        || !(0..=3).contains(&query.target_vote)
    {
        return Err(AppError::new("invalid_input", "仅支持有效图片ID及评分0至3"));
    }
    Ok(())
}

impl AccountReader {
    /// 同Session API复用单次许可和持久同步，写后仍读取权威评分。
    pub(crate) async fn confirm_webpage_vote(
        &self,
        checks: &IdentityChecks,
        query: VoteConfirmation,
        generation: u64,
        source: &dyn crate::providers::webpage_account::AccountWebpage,
    ) -> Result<VoteReceipt, AppError> {
        if source.session_api(query.site) && !source.session_votes(query.site) {
            return Err(AppError::new("vote_unverified", "K API评分写入尚未开放"));
        }
        let session = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let cached = self.state[query.site.index()]
            .lock()
            .await
            .vote_review
            .as_ref()
            .filter(|review| review.observed_base && review.revision == query.review_id)
            .map(|review| review.base_vote);
        let baseline = std::sync::Mutex::new(cached);
        self.confirm_vote_with(
            checks,
            query,
            generation,
            |request| {
                let session = &session;
                let baseline = &baseline;
                async move {
                    if request.account != account(session) {
                        return Err(AppError::contract());
                    }
                    let found = crate::providers::webpage_account::read_post(
                        source,
                        &session.identity,
                        request.post_id,
                    )
                    .await?;
                    *baseline.lock().map_err(|_| AppError::contract())? = found.score;
                    Ok(VoteEvidence {
                        account: request.account,
                        post_id: request.post_id,
                        observation: found.vote(),
                    })
                }
            },
            |request| {
                let session = &session;
                let baseline = &baseline;
                async move {
                    if request.account != account(session) {
                        return Err(AppError::contract());
                    }
                    let base = baseline
                        .lock()
                        .map_err(|_| AppError::contract())?
                        .ok_or_else(AppError::contract)?;
                    crate::providers::webpage_account::reconfirm(source, &session.identity).await?;
                    source
                        .submit_session_vote(
                            &session.identity,
                            session.generation,
                            request.post_id,
                            base,
                            request.target_vote,
                        )
                        .await?;
                    crate::providers::webpage_account::reconfirm(source, &session.identity).await
                }
            },
        )
        .await
    }
    /// 同Session API审阅复用当前详情观测；没有观测时才只读获取评分。
    pub(crate) async fn review_webpage_vote(
        &self,
        checks: &IdentityChecks,
        query: VoteReviewQuery,
        generation: u64,
        source: &dyn crate::providers::webpage_account::AccountWebpage,
    ) -> Result<VoteReviewReport, AppError> {
        if source.session_api(query.site) && !source.session_votes(query.site) {
            return Err(AppError::new("vote_unverified", "K API评分写入尚未开放"));
        }
        validate_query(&query)?;
        let session = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let post_id = query.post_id;
        self.review_vote_with(checks, query, generation, async {
            Ok(
                crate::providers::webpage_account::read_post(source, &session.identity, post_id)
                    .await?
                    .vote(),
            )
        })
        .await
    }

    pub async fn review_vote(
        &self,
        checks: &IdentityChecks,
        query: VoteReviewQuery,
        generation: u64,
    ) -> Result<VoteReviewReport, AppError> {
        validate_query(&query)?;
        let session = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let post_id = query.post_id;
        self.review_vote_with(
            checks,
            query,
            generation,
            collection_check::vote::read_state(
                &checks.client,
                &session.identity,
                session.legacy_transport()?,
                session.anchor,
                post_id,
            ),
        )
        .await
    }

    async fn review_vote_with<F>(
        &self,
        checks: &IdentityChecks,
        query: VoteReviewQuery,
        generation: u64,
        response: F,
    ) -> Result<VoteReviewReport, AppError>
    where
        F: Future<Output = Result<VoteObservation, AppError>>,
    {
        validate_query(&query)?;
        let observed = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let session = current(&state, query.session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            // 不能改变用来确认当前会话的既有评分3锚点。
            if session.anchor == query.post_id {
                return Err(AppError::new(
                    "vote_anchor_protected",
                    "此图片用于确认当前读取会话，请选择另一张图片",
                ));
            }
            state.vote_review = None;
            if self
                .collections
                .sync_readback_required(query.site, query.post_id)
                .await?
            {
                return Err(AppError::new(
                    "sync_unresolved",
                    "此图提交结果尚未核验，请先在同步记录只读核验",
                ));
            }
            state.observed_vote.take().filter(|value| {
                value.session_generation == query.session_generation
                    && value.post_id == query.post_id
                    && value.issued.elapsed() < REVIEW_LIFETIME
            })
        };
        let observed_base = observed.is_some();
        let observed_expires = observed
            .as_ref()
            .map(|value| value.issued + REVIEW_LIFETIME);
        let found = self
            .read_only_with(
                checks,
                query.site,
                query.session_generation,
                generation,
                async {
                    match observed {
                        Some(value) => Ok(VoteObservation::Confirmed {
                            score: value.score,
                            favorite: None,
                        }),
                        None => response.await,
                    }
                },
            )
            .await?;
        let base = match found {
            VoteObservation::Confirmed { score, .. } if (0..=3).contains(&score) => score,
            _ => {
                return Err(AppError::new(
                    "vote_state_unknown",
                    "尚无可用于写入的权威个人评分，未准备发送",
                ));
            }
        };
        if base == query.target_vote {
            return Err(AppError::new(
                "vote_target_unchanged",
                "当前个人评分已与目标一致，无需发送",
            ));
        }
        require_controlled_transition(base, query.target_vote)?;
        let mut state = self.state[query.site.index()].lock().await;
        let session = current(&state, query.session_generation)?;
        if state.revision != generation || state.pending {
            return Err(AppError::cancelled());
        }
        state.vote_review = Some(Review {
            observed_base,
            account: account(&session),
            session_generation: query.session_generation,
            revision: generation,
            post_id: query.post_id,
            base_vote: base,
            target_vote: query.target_vote,
            issued: SystemTime::now(),
            expires: observed_expires.unwrap_or_else(|| Instant::now() + REVIEW_LIFETIME),
        });
        Ok(VoteReviewReport {
            session_generation: query.session_generation,
            review_id: generation,
            post_id: query.post_id,
            base_vote: base,
            target_vote: query.target_vote,
            username: session.identity.username.clone(),
        })
    }

    pub async fn cancel_vote_review(&self, query: VoteReviewScope) -> Result<(), AppError> {
        self.cancel_vote_review_with(query).await
    }
    async fn cancel_vote_review_with(&self, query: VoteReviewScope) -> Result<(), AppError> {
        supported(query.site)?;
        let mut state = self.state[query.site.index()].lock().await;
        current(&state, query.session_generation)?;
        if state.vote_review.as_ref().is_some_and(|r| {
            r.revision == query.review_id && r.session_generation == query.session_generation
        }) {
            state.vote_review = None;
        }
        Ok(())
    }

    pub async fn confirm_vote(
        &self,
        checks: &IdentityChecks,
        query: VoteConfirmation,
        generation: u64,
    ) -> Result<VoteReceipt, AppError> {
        let session = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        self.confirm_vote_with(
            checks,
            query,
            generation,
            |request| {
                let session = &session;
                async move {
                    if request.account != account(session) {
                        return Err(AppError::contract());
                    }
                    let found = collection_check::vote::read_state(
                        &checks.client,
                        &session.identity,
                        session.legacy_transport()?,
                        session.anchor,
                        request.post_id,
                    )
                    .await?;
                    Ok(VoteEvidence {
                        account: request.account,
                        post_id: request.post_id,
                        observation: found,
                    })
                }
            },
            |request| async {
                collection_check::vote::submit(
                    &checks.client,
                    &session.identity,
                    session.legacy_transport()?,
                    request,
                )
                .await
            },
        )
        .await
    }

    async fn confirm_vote_with<F, R, W, S>(
        &self,
        checks: &IdentityChecks,
        query: VoteConfirmation,
        generation: u64,
        read: F,
        write: W,
    ) -> Result<VoteReceipt, AppError>
    where
        F: FnMut(SyncReadRequest) -> R,
        R: Future<Output = Result<VoteEvidence, AppError>>,
        W: FnOnce(SyncWriteRequest) -> S,
        S: Future<Output = Result<(), AppError>>,
    {
        supported(query.site)?;
        crate::sites::require_write(query.site)?;
        let lifetime = Arc::new(());
        // 普通版本支持0至3；受控构建仍单独核对启动器限定的评分路径。
        let rules = VoteSemantics::new(query.site, vec![0, 1, 2, 3], Some(3))?;
        let (intent, observed_base) = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let session = current(&state, query.session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            if !state
                .vote_review
                .as_ref()
                .is_some_and(|r| r.revision == query.review_id)
            {
                return Err(expired());
            }
            let review = state.vote_review.take().ok_or_else(expired)?;
            if review.revision != state.revision
                || !review.fresh()
                || review.account != account(&session)
                || review.session_generation != query.session_generation
                || review.post_id != query.confirmed_post_id
                || review.post_id == session.anchor
            {
                return Err(expired());
            }
            require_controlled_transition(review.base_vote, review.target_vote)?;
            state.revision = generation;
            state.pending = true;
            state.operation = Some(Operation::WriteVote);
            state.operation_owner = Arc::downgrade(&lifetime);
            state.sync_review = None;
            state.continuation = None;
            let queued = self
                .collections
                .queue_sync_vote(
                    query.site,
                    review.post_id,
                    review.target_vote,
                    review.base_vote,
                    &rules,
                )
                .await;
            match queued {
                Ok(intent) => (intent, review.observed_base.then_some(review.base_vote)),
                Err(error) => {
                    state.pending = false;
                    state.operation = None;
                    state.operation_owner = Weak::new();
                    return Err(error);
                }
            }
        };
        let operation_id = intent.operation().operation_id;
        let post_id = intent.operation().post_id;
        let target_vote = intent.operation().target_vote;
        let reuse_observation = observed_base.is_some();
        let mut observed_base = observed_base;
        let mut read = read;
        let phase_timeout = if query.site == Site::Konachan {
            Duration::from_secs(300)
        } else {
            Duration::from_secs(20)
        };
        let total_seconds = if query.site == Site::Konachan {
            305
        } else {
            65
        };
        let result = checks
            .run_bounded(
                query.site,
                generation,
                self.collections.run_sync_with_timeout(
                    intent,
                    &rules,
                    |request| {
                        let cached = observed_base.take();
                        // 复用详情观测作提交基准；写后仍用真实API权威回读。
                        let response = if cached.is_none() {
                            Some(read(request.clone()))
                        } else {
                            None
                        };
                        async move {
                            match cached {
                                Some(score) => Ok(VoteEvidence {
                                    account: request.account,
                                    post_id: request.post_id,
                                    observation: VoteObservation::Confirmed {
                                        score,
                                        favorite: None,
                                    },
                                }),
                                None => response.ok_or_else(AppError::contract)?.await,
                            }
                        }
                    },
                    write,
                    phase_timeout,
                ),
                total_seconds,
            )
            .await;
        let mut state = self.state[query.site.index()].lock().await;
        if state.revision != generation || !state.pending {
            return Err(AppError::cancelled());
        }
        state.pending = false;
        state.operation = None;
        state.operation_owner = Weak::new();
        state.observed_vote = if reuse_observation && matches!(&result, Ok(SyncOutcome::Confirmed))
        {
            Some(ObservedVote {
                session_generation: query.session_generation,
                post_id,
                score: target_vote,
                issued: Instant::now(),
            })
        } else {
            None
        };
        if result
            .as_ref()
            .is_err_and(|e| e.code == "credentials_rejected")
        {
            state.active = None;
            state.sync_review = None;
        }
        Ok(VoteReceipt {
            session_generation: query.session_generation,
            operation_id,
            post_id,
            outcome: result?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Directory, login, seed};
    use super::*;
    use std::{
        future::ready,
        sync::atomic::{AtomicI32, AtomicUsize, Ordering},
    };
    use tokio::sync::oneshot;

    #[test]
    fn controlled_scope_is_explicit_bounded_and_only_allows_zero_or_three() {
        for value in [
            None,
            Some(""),
            Some("0"),
            Some("-1"),
            Some("1e3"),
            Some(" 42"),
            Some("9007199254740992"),
        ] {
            assert_eq!(parse_scope(value).unwrap_err().code, "vote_scope_denied");
        }
        let scope = parse_scope(Some("1270384")).unwrap();
        assert_eq!(scope.post_id, 1_270_384);
        assert_eq!(scope.targets, [0, 3]);
    }
    #[cfg(not(feature = "account-write"))]
    #[test]
    fn ordinary_scope_requires_an_explicit_valid_current_post() {
        for id in [1, 1270384, 9_007_199_254_740_991] {
            let scope = vote_scope(Some(id)).unwrap();
            assert_eq!(scope.post_id, id);
            assert_eq!(scope.targets, [0, 1, 2, 3]);
        }
        for id in [None, Some(0), Some(9_007_199_254_740_992), Some(u64::MAX)] {
            assert!(vote_scope(id).is_err());
        }
    }

    #[test]
    fn controlled_transitions_can_restore_the_observed_baseline() {
        for base in [-1, 0, 1, 2, 3, 4] {
            for target in [0, 2, 3] {
                assert_eq!(
                    require_controlled_transition(base, target).is_ok(),
                    (0..=3).contains(&base)
                        && (0..=3).contains(&target)
                        && base != target
                        && (!cfg!(feature = "account-write")
                            || matches!((base, target), (0, 3) | (3, 0)))
                );
            }
        }
    }

    #[test]
    fn partial_score_trial_only_allows_planned_transitions() {
        for base in -1..=4 {
            for target in -1..=4 {
                assert_eq!(
                    require_transition(base, target, true).is_ok(),
                    (0..=3).contains(&base)
                        && (0..=3).contains(&target)
                        && base != target
                        && (!cfg!(feature = "account-write")
                            || matches!((base, target), (0, 1) | (1, 2) | (2, 0)))
                );
            }
        }
    }

    fn query() -> VoteReviewQuery {
        VoteReviewQuery {
            site: Site::Yandere,
            session_generation: 1,
            post_id: 1000,
            target_vote: 3,
        }
    }
    fn confirmation(id: u64) -> VoteConfirmation {
        VoteConfirmation {
            site: Site::Yandere,
            session_generation: 1,
            review_id: id,
            confirmed_post_id: 1000,
        }
    }
    fn found(score: Option<i32>) -> collection_check::PostObservation {
        collection_check::PostObservation {
            outcome: match score {
                Some(0) => collection_check::PostOutcome::UnvotedConfirmed,
                Some(3) => collection_check::PostOutcome::HighestScoreConfirmed,
                Some(_) => collection_check::PostOutcome::LowerScoreObserved,
                None => collection_check::PostOutcome::NoVoteEvidence,
            },
            score,
        }
    }
    fn evidence(request: SyncReadRequest, score: Option<i32>) -> VoteEvidence {
        VoteEvidence {
            account: request.account,
            post_id: request.post_id,
            observation: found(score).vote(),
        }
    }
    fn queue(directory: &Directory) -> Vec<(i64, String)> {
        let db = rusqlite::Connection::open_with_flags(
            directory.0.join("wallpaper.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        db.prepare("SELECT operation_id,state FROM sync_operations ORDER BY operation_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
    async fn review(
        reader: &AccountReader,
        checks: &IdentityChecks,
        generation: u64,
    ) -> VoteReviewReport {
        reader
            .review_vote_with(
                checks,
                query(),
                generation,
                ready(Ok(found(Some(0)).vote())),
            )
            .await
            .unwrap()
    }

    #[cfg(not(feature = "account-write"))]
    #[tokio::test]
    async fn all_star_transitions_are_persisted_and_read_back_before_confirmation() {
        for base in 0..=3 {
            for target in (0..=3).filter(|target| *target != base) {
                let directory = Directory::new();
                let reader = directory.reader();
                let checks = IdentityChecks::new().unwrap();
                seed(&reader, &checks).await;
                let mut input = query();
                input.target_vote = target;
                reader
                    .review_vote_with(&checks, input, 3, ready(Ok(found(Some(base)).vote())))
                    .await
                    .unwrap();
                assert!(queue(&directory).is_empty());
                let remote = AtomicI32::new(base);
                let sends = AtomicUsize::new(0);
                let result = reader
                    .confirm_vote_with(
                        &checks,
                        confirmation(3),
                        4,
                        |request| ready(Ok(evidence(request, Some(remote.load(Ordering::SeqCst))))),
                        |request| {
                            assert_eq!(request.target_vote, target);
                            assert_eq!(queue(&directory).len(), 1);
                            sends.fetch_add(1, Ordering::SeqCst);
                            remote.store(target, Ordering::SeqCst);
                            ready(Ok(()))
                        },
                    )
                    .await
                    .unwrap();
                assert_eq!(result.outcome, SyncOutcome::Confirmed);
                assert_eq!(sends.load(Ordering::SeqCst), 1);
                assert_eq!(queue(&directory)[0].1, "confirmed");
            }
        }
    }

    #[tokio::test]
    async fn expired_other_post_or_other_session_observation_never_replaces_remote_read() {
        for kind in 0..3 {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            reader.state[Site::Yandere.index()]
                .lock()
                .await
                .observed_vote = Some(ObservedVote {
                session_generation: if kind == 0 { 2 } else { 1 },
                post_id: if kind == 1 { 1001 } else { 1000 },
                score: 2,
                issued: if kind == 2 {
                    Instant::now() - REVIEW_LIFETIME
                } else {
                    Instant::now()
                },
            });
            let reads = AtomicUsize::new(0);
            let reviewed = reader
                .review_vote_with(&checks, query(), 3, async {
                    reads.fetch_add(1, Ordering::SeqCst);
                    Ok(found(Some(0)).vote())
                })
                .await
                .unwrap();
            assert_eq!(reads.load(Ordering::SeqCst), 1);
            assert_eq!(reviewed.base_vote, 0);
        }
    }

    #[tokio::test]
    async fn detail_observation_skips_review_and_preflight_reads_but_keeps_write_readback() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        reader
            .probe_with(
                &checks,
                VerifyQuery {
                    site: Site::Yandere,
                    session_generation: 1,
                    post_id: 1000,
                },
                3,
                ready(Ok(found(Some(0)))),
            )
            .await
            .unwrap();
        reader
            .review_vote_with(&checks, query(), 4, async {
                panic!("详情已读取，审阅不得再次访问源站")
            })
            .await
            .unwrap();
        let reads = AtomicUsize::new(0);
        let writes = AtomicUsize::new(0);
        let receipt = reader
            .confirm_vote_with(
                &checks,
                confirmation(4),
                5,
                |request| {
                    assert_eq!(writes.load(Ordering::SeqCst), 1);
                    reads.fetch_add(1, Ordering::SeqCst);
                    ready(Ok(evidence(request, Some(3))))
                },
                |_| {
                    writes.fetch_add(1, Ordering::SeqCst);
                    ready(Ok(()))
                },
            )
            .await
            .unwrap();
        assert_eq!(receipt.outcome, SyncOutcome::Confirmed);
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(writes.load(Ordering::SeqCst), 1);
        assert_eq!(queue(&directory)[0].1, "confirmed");
        assert_eq!(
            reader.state[Site::Yandere.index()]
                .lock()
                .await
                .observed_vote
                .as_ref()
                .unwrap()
                .score,
            3
        );
    }

    #[tokio::test]
    async fn explicit_review_then_confirmation_uses_authoritative_base_and_single_use_permission() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let review = review(&reader, &checks, 3).await;
        assert_eq!(
            (
                review.review_id,
                review.post_id,
                review.base_vote,
                review.target_vote
            ),
            (3, 1000, 0, 3)
        );
        assert!(queue(&directory).is_empty());
        let remote = AtomicI32::new(0);
        let sends = AtomicUsize::new(0);
        let reads = AtomicUsize::new(0);
        let result = reader
            .confirm_vote_with(
                &checks,
                confirmation(3),
                4,
                |request| {
                    reads.fetch_add(1, Ordering::SeqCst);
                    ready(Ok(evidence(request, Some(remote.load(Ordering::SeqCst)))))
                },
                |request| {
                    assert_eq!((request.post_id, request.target_vote), (1000, 3));
                    sends.fetch_add(1, Ordering::SeqCst);
                    remote.store(3, Ordering::SeqCst);
                    ready(Ok(()))
                },
            )
            .await
            .unwrap();
        assert_eq!(result.outcome, SyncOutcome::Confirmed);
        assert_eq!(
            (reads.load(Ordering::SeqCst), sends.load(Ordering::SeqCst)),
            (2, 1)
        );
        assert_eq!(
            queue(&directory),
            vec![(result.operation_id, "confirmed".into())]
        );
        assert_eq!(
            reader
                .confirm_vote_with(
                    &checks,
                    confirmation(3),
                    5,
                    |_| async { panic!("审阅不可重放") },
                    |_| async { panic!("不可重发") }
                )
                .await
                .unwrap_err()
                .code,
            "vote_review_expired"
        );
    }

    #[tokio::test]
    async fn invalid_scope_anchor_unknown_and_unchanged_never_prepare_a_write() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        for (index, change) in [0, 1, 2, 3, 4, 5].into_iter().enumerate() {
            let mut input = query();
            match change {
                0 => input.site = Site::Konachan,
                1 => input.post_id = 0,
                2 => input.target_vote = -1,
                3 => input.target_vote = 4,
                4 => input.target_vote = i32::MAX,
                _ => input.post_id = 900,
            }
            assert!(
                reader
                    .review_vote_with(&checks, input, 3 + index as u64, async {
                        panic!("无效输入不得读取")
                    })
                    .await
                    .is_err()
            );
        }
        for (generation, score) in [(9, None), (12, Some(3))] {
            assert!(
                reader
                    .review_vote_with(&checks, query(), generation, ready(Ok(found(score).vote())))
                    .await
                    .is_err()
            );
            assert!(
                reader.state[crate::core::Site::Yandere.index()]
                    .lock()
                    .await
                    .vote_review
                    .is_none()
            );
        }
        assert!(queue(&directory).is_empty());
    }

    #[tokio::test]
    async fn confirmation_rechecks_zero_three_policy_before_queue_or_transport() {
        for (base, target) in [(-1, 3), (3, 4), (4, 3), (0, 0)] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            review(&reader, &checks, 3).await;
            {
                let mut state = reader.state[crate::core::Site::Yandere.index()]
                    .lock()
                    .await;
                let review = state.vote_review.as_mut().unwrap();
                review.base_vote = base;
                review.target_vote = target;
            }
            assert_eq!(
                reader
                    .confirm_vote_with(
                        &checks,
                        confirmation(3),
                        4,
                        |_| async { panic!("不支持的转换不得读取") },
                        |_| async { panic!("不支持的转换不得发送") },
                    )
                    .await
                    .unwrap_err()
                    .code,
                "vote_base_scope_denied"
            );
            let state = reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await;
            assert!(state.vote_review.is_none());
            assert!(!state.pending);
            assert!(queue(&directory).is_empty());
        }
    }

    #[tokio::test]
    async fn expired_clock_wrong_confirmation_and_newer_read_consume_or_revoke_review_without_sending()
     {
        for mode in [
            "wall-expired",
            "wall-backwards",
            "monotonic",
            "wrong-post",
            "new-read",
            "cancel",
        ] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            review(&reader, &checks, 3).await;
            let mut input = confirmation(3);
            match mode {
                "wall-expired" => {
                    reader.state[crate::core::Site::Yandere.index()]
                        .lock()
                        .await
                        .vote_review
                        .as_mut()
                        .unwrap()
                        .issued = SystemTime::UNIX_EPOCH
                }
                "wall-backwards" => {
                    reader.state[crate::core::Site::Yandere.index()]
                        .lock()
                        .await
                        .vote_review
                        .as_mut()
                        .unwrap()
                        .issued = SystemTime::now() + Duration::from_secs(3600)
                }
                "monotonic" => {
                    reader.state[crate::core::Site::Yandere.index()]
                        .lock()
                        .await
                        .vote_review
                        .as_mut()
                        .unwrap()
                        .expires = Instant::now() - Duration::from_secs(1)
                }
                "wrong-post" => input.confirmed_post_id = 1001,
                "new-read" => {
                    reader
                        .probe_with(
                            &checks,
                            VerifyQuery {
                                site: Site::Yandere,
                                session_generation: 1,
                                post_id: 1000,
                            },
                            4,
                            ready(Ok(found(Some(2)))),
                        )
                        .await
                        .unwrap();
                }
                _ => reader
                    .cancel_vote_review_with(VoteReviewScope {
                        site: Site::Yandere,
                        session_generation: 1,
                        review_id: 3,
                    })
                    .await
                    .unwrap(),
            }
            assert_eq!(
                reader
                    .confirm_vote_with(
                        &checks,
                        input,
                        5,
                        |_| async { panic!("失效审阅不可核验发送") },
                        |_| async { panic!("失效审阅不可发送") }
                    )
                    .await
                    .unwrap_err()
                    .code,
                "vote_review_expired"
            );
            assert!(queue(&directory).is_empty());
            assert!(
                reader.state[crate::core::Site::Yandere.index()]
                    .lock()
                    .await
                    .vote_review
                    .is_none()
            );
        }
    }

    #[tokio::test]
    async fn old_cancel_or_wrong_review_id_does_not_revoke_current_review() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        review(&reader, &checks, 3).await;
        review(&reader, &checks, 4).await;
        reader
            .cancel_vote_review_with(VoteReviewScope {
                site: Site::Yandere,
                session_generation: 1,
                review_id: 3,
            })
            .await
            .unwrap();
        assert_eq!(
            reader
                .confirm_vote_with(
                    &checks,
                    confirmation(3),
                    5,
                    |_| async { panic!("旧审阅不可读取") },
                    |_| async { panic!("不可发送") }
                )
                .await
                .unwrap_err()
                .code,
            "vote_review_expired"
        );
        assert_eq!(
            reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .vote_review
                .as_ref()
                .unwrap()
                .revision,
            4
        );
        let result = reader
            .confirm_vote_with(
                &checks,
                confirmation(4),
                6,
                |request| ready(Ok(evidence(request, Some(3)))),
                |_| async { panic!("已是目标不发送") },
            )
            .await
            .unwrap();
        assert_eq!(result.outcome, SyncOutcome::Confirmed);
    }

    #[tokio::test]
    async fn account_replacement_rejects_old_review_before_read_or_queue() {
        for account_id in [7, 9] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            review(&reader, &checks, 3).await;
            login(&reader, &checks, account_id, 4).await;
            assert!(
                reader
                    .confirm_vote_with(
                        &checks,
                        confirmation(3),
                        5,
                        |_| async { panic!("旧账号不可读取") },
                        |_| async { panic!("旧账号不可发送") }
                    )
                    .await
                    .is_err()
            );
            assert!(queue(&directory).is_empty());
        }
    }

    #[tokio::test]
    async fn changed_or_unknown_preflight_cannot_send_and_lost_write_response_needs_read_only_inspection()
     {
        for score in [Some(3), Some(2), Some(1), None] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            seed(&reader, &checks).await;
            review(&reader, &checks, 3).await;
            let result = reader
                .confirm_vote_with(
                    &checks,
                    confirmation(3),
                    4,
                    |request| ready(Ok(evidence(request, score))),
                    |_| async { panic!("非原基准不发送") },
                )
                .await
                .unwrap();
            assert_eq!(
                result.outcome,
                if score == Some(3) {
                    SyncOutcome::Confirmed
                } else if matches!(score, Some(1 | 2)) {
                    SyncOutcome::Conflict
                } else {
                    SyncOutcome::Unknown
                }
            );
        }
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        review(&reader, &checks, 3).await;
        let error = reader
            .confirm_vote_with(
                &checks,
                confirmation(3),
                4,
                |request| ready(Ok(evidence(request, Some(0)))),
                |_| ready(Err(AppError::network())),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "network");
        let operations = queue(&directory);
        assert_eq!(operations.len(), 1);
        assert_eq!(operations[0].1, "unknown");
        let receipt = reader
            .inspect_sync_with(
                &checks,
                SyncInspectionQuery {
                    site: Site::Yandere,
                    session_generation: 1,
                    operation_id: operations[0].0,
                },
                5,
                |_| ready(Ok(found(Some(3)))),
            )
            .await
            .unwrap();
        assert_eq!(receipt.outcome, SyncOutcome::Confirmed);
    }

    #[tokio::test]
    async fn confirmed_unvoted_can_be_favorited_and_restored_without_changing_local_favorites() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let remote = AtomicI32::new(0);
        let sends = AtomicUsize::new(0);
        for (review_generation, target) in [(3, 3), (5, 0)] {
            let mut input = query();
            input.target_vote = target;
            let current = remote.load(Ordering::SeqCst);
            let normalized = if current == 0 {
                VoteObservation::Confirmed {
                    score: 0,
                    favorite: Some(false),
                }
            } else {
                found(Some(current)).vote()
            };
            let reviewed = reader
                .review_vote_with(&checks, input, review_generation, ready(Ok(normalized)))
                .await
                .unwrap();
            assert_eq!(
                (reviewed.base_vote, reviewed.target_vote),
                (current, target)
            );
            let result = reader
                .confirm_vote_with(
                    &checks,
                    confirmation(review_generation),
                    review_generation + 1,
                    |request| {
                        let score = remote.load(Ordering::SeqCst);
                        ready(Ok(VoteEvidence {
                            account: request.account,
                            post_id: request.post_id,
                            observation: if score == 0 {
                                VoteObservation::Confirmed {
                                    score: 0,
                                    favorite: Some(false),
                                }
                            } else {
                                found(Some(score)).vote()
                            },
                        }))
                    },
                    |request| {
                        remote.store(request.target_vote, Ordering::SeqCst);
                        sends.fetch_add(1, Ordering::SeqCst);
                        ready(Ok(()))
                    },
                )
                .await
                .unwrap();
            assert_eq!(result.outcome, SyncOutcome::Confirmed);
        }
        assert_eq!(
            (remote.load(Ordering::SeqCst), sends.load(Ordering::SeqCst)),
            (0, 2)
        );
        let db = rusqlite::Connection::open_with_flags(
            directory.0.join("wallpaper.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        assert_eq!(
            db.query_row(
                "SELECT my_vote,favorite FROM account_mirror WHERE post_id=1000",
                [],
                |r| Ok((r.get::<_, i32>(0)?, r.get::<_, bool>(1)?))
            )
            .unwrap(),
            (0, false)
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM local_favorites", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn unknown_cancellation_needs_enhanced_unvoted_evidence_to_confirm_restoration() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let mut input = query();
        input.target_vote = 0;
        reader
            .review_vote_with(&checks, input, 3, ready(Ok(found(Some(3)).vote())))
            .await
            .unwrap();
        assert!(
            reader
                .confirm_vote_with(
                    &checks,
                    confirmation(3),
                    4,
                    |request| ready(Ok(evidence(request, Some(3)))),
                    |_| ready(Err(AppError::network()))
                )
                .await
                .is_err()
        );
        let operation = queue(&directory)[0].0;
        for (generation, observation, expected) in [
            (5, found(None), SyncOutcome::Unknown),
            (
                6,
                collection_check::PostObservation {
                    outcome: collection_check::PostOutcome::UnvotedConfirmed,
                    score: Some(0),
                },
                SyncOutcome::Confirmed,
            ),
        ] {
            let receipt = reader
                .inspect_sync_with(
                    &checks,
                    SyncInspectionQuery {
                        site: Site::Yandere,
                        session_generation: 1,
                        operation_id: operation,
                    },
                    generation,
                    |_| ready(Ok(observation)),
                )
                .await
                .unwrap();
            assert_eq!(receipt.outcome, expected);
        }
        assert_eq!(queue(&directory)[0].1, "confirmed");
    }

    #[tokio::test]
    async fn cancelling_in_flight_submission_preserves_unknown_and_does_not_restore_review() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = Arc::new(IdentityChecks::new().unwrap());
        seed(&reader, &checks).await;
        review(&reader, &checks, 3).await;
        let (started, receiver) = oneshot::channel();
        let task_reader = reader.clone();
        let task_checks = checks.clone();
        let task = tokio::spawn(async move {
            task_reader
                .confirm_vote_with(
                    &task_checks,
                    confirmation(3),
                    4,
                    |request| ready(Ok(evidence(request, Some(0)))),
                    |_| async {
                        started.send(()).unwrap();
                        std::future::pending::<Result<(), AppError>>().await
                    },
                )
                .await
        });
        receiver.await.unwrap();
        reader.cancel(&checks, Site::Yandere, 4).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        reader
            .collections
            .sync_queue_page(Site::Yandere, None, 24)
            .await
            .unwrap();
        assert_eq!(queue(&directory)[0].1, "unknown");
        assert!(
            reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .vote_review
                .is_none()
        );
    }
}
