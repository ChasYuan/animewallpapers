//! 明确输入ID的只读观测；不签发镜像核验许可，不提交评分／收藏状态。
use super::{
    AccountReader, Operation, ReadVerification, VerifyQuery, collection_check, current, supported,
    validate_revision,
};
use crate::{core::AppError, providers::identity::IdentityChecks};
use std::{
    future::Future,
    sync::{Arc, Weak},
};

impl AccountReader {
    pub(crate) async fn probe_webpage(
        &self,
        checks: &IdentityChecks,
        query: VerifyQuery,
        generation: u64,
        source: &dyn crate::providers::webpage_account::AccountWebpage,
    ) -> Result<ReadVerification, AppError> {
        let session = {
            supported(query.site)?;
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let post_id = query.post_id;
        self.probe_with(checks, query, generation, async {
            crate::providers::webpage_account::read_post(source, &session.identity, post_id).await
        })
        .await
    }

    pub async fn probe(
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
        let response = collection_check::vote::read_observation(
            &checks.client,
            &session.identity,
            session.legacy_transport()?,
            query.post_id,
        );
        self.probe_with(checks, query, generation, response).await
    }

    pub(super) async fn probe_with<F>(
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
        if !(1..=9_007_199_254_740_991).contains(&query.post_id) {
            return Err(AppError::new("invalid_input", "请输入有效图片ID"));
        }
        // 先校验当前会话代次、递增修订与空闲态，防止迟到或忙态请求越权清空既有有效观测缓存。
        {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            state.observed_vote = None;
        }
        let observation = self
            .read_only_with(
                checks,
                query.site,
                query.session_generation,
                generation,
                response,
            )
            .await?;
        let mut state = self.state[query.site.index()].lock().await;
        current(&state, query.session_generation)?;
        if state.revision != generation || state.pending {
            return Err(AppError::cancelled());
        }
        let score = match observation.vote() {
            crate::auth::VoteObservation::Confirmed { score, .. } => Some(score),
            _ => None,
        };
        state.observed_vote = score.map(|score| super::vote::ObservedVote {
            session_generation: query.session_generation,
            post_id: query.post_id,
            score,
            issued: tokio::time::Instant::now(),
        });
        Ok(ReadVerification {
            session_generation: query.session_generation,
            post_id: query.post_id,
            observation,
        })
    }

    pub(super) async fn read_only_with<T, F>(
        &self,
        checks: &IdentityChecks,
        site: crate::core::Site,
        session_generation: u64,
        generation: u64,
        response: F,
    ) -> Result<T, AppError>
    where
        F: Future<Output = Result<T, AppError>>,
    {
        supported(site)?;
        let operation_owner = Arc::new(());
        let seconds = {
            let mut state = self.state[site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let session = current(&state, session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            // 仍须持有协调器当前账号许可；这里只读进度，不创建镜像核验或写入令牌。
            self.collections.progress(site).await?;
            state.revision = generation;
            state.pending = true;
            state.operation = Some(Operation::Probe);
            state.operation_owner = Arc::downgrade(&operation_owner);
            if session.api.is_none() {
                305
            } else if site == crate::core::Site::Konachan {
                300
            } else {
                20
            }
        };
        let result = checks
            .run_bounded(site, generation, response, seconds)
            .await;
        let mut state = self.state[site.index()].lock().await;
        if state.revision != generation || !state.pending {
            return Err(AppError::cancelled());
        }
        state.pending = false;
        state.operation = None;
        state.operation_owner = Weak::new();
        if result
            .as_ref()
            .is_err_and(|error| error.code == "credentials_rejected")
        {
            state.active = None;
            self.collections.logout(site).await?;
        }
        result
    }
}
