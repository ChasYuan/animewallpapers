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
    pub async fn probe_unvoted(
        &self,
        checks: &IdentityChecks,
        query: VerifyQuery,
        generation: u64,
    ) -> Result<super::ReadUnvoted, AppError> {
        supported(query.site)?;
        let session = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        let response = collection_check::probe_unvoted(
            &checks.client,
            &session.identity,
            &session.api,
            session.anchor,
            query.post_id,
        );
        self.probe_unvoted_with(checks, query, generation, response)
            .await
    }

    pub(super) async fn probe_unvoted_with<F>(
        &self,
        checks: &IdentityChecks,
        query: VerifyQuery,
        generation: u64,
        response: F,
    ) -> Result<super::ReadUnvoted, AppError>
    where
        F: Future<Output = Result<collection_check::UnvotedReport, AppError>>,
    {
        if !(1..=9_007_199_254_740_991).contains(&query.post_id) {
            return Err(AppError::new("invalid_input", "请输入有效图片ID"));
        }
        let report = self
            .read_only_with(
                checks,
                query.site,
                query.session_generation,
                generation,
                response,
            )
            .await?;
        Ok(super::ReadUnvoted {
            session_generation: query.session_generation,
            post_id: query.post_id,
            report,
        })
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
        let response = collection_check::verify_post(
            &checks.client,
            &session.identity,
            &session.api,
            session.anchor,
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
        let observation = self
            .read_only_with(
                checks,
                query.site,
                query.session_generation,
                generation,
                response,
            )
            .await?;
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
        {
            let mut state = self.state[site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            // 仍须持有协调器当前账号许可；这里只读进度，不创建镜像核验或写入令牌。
            self.collections.progress(site).await?;
            state.sync_review = None;
            state.revision = generation;
            state.pending = true;
            state.operation = Some(Operation::Probe);
            state.operation_owner = Arc::downgrade(&operation_owner);
        }
        let result = checks.run(site, generation, response).await;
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
            state.sync_review = None;
            self.collections.logout(site).await?;
        }
        result
    }

    pub async fn probe_pagination(
        &self,
        checks: &IdentityChecks,
        site: crate::core::Site,
        session_generation: u64,
        generation: u64,
    ) -> Result<super::ReadPagination, AppError> {
        supported(site)?;
        let session = {
            let mut state = self.state[site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, session_generation)?
        };
        let response = collection_check::probe_favorite_pages(
            &checks.client,
            &session.identity,
            &session.api,
            session.anchor,
        );
        let report = self
            .read_only_with(checks, site, session_generation, generation, response)
            .await?;
        Ok(super::ReadPagination {
            session_generation,
            report,
        })
    }
}
