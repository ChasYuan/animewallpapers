//! 未决记录的显式只读核验：复用0／3权威读取，未评分须通过强化核验。
use super::{
    AccountReader, Operation, account, collection_check, current, supported, validate_revision,
};
use crate::{
    accounts::sync::SyncOutcome,
    auth::{VoteEvidence, VoteSemantics},
    core::{AppError, Site},
    providers::identity::IdentityChecks,
};
use serde::{Deserialize, Serialize};
use std::{
    future::Future,
    sync::{Arc, Weak},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyncInspectionQuery {
    pub site: Site,
    pub session_generation: u64,
    #[serde(deserialize_with = "crate::storage::ipc_integer::deserialize")]
    pub operation_id: i64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncInspection {
    pub session_generation: u64,
    #[serde(serialize_with = "crate::storage::ipc_integer::serialize")]
    pub operation_id: i64,
    pub observation: collection_check::PostObservation,
    pub outcome: SyncOutcome,
}
impl AccountReader {
    pub(crate) async fn inspect_webpage_sync(
        &self,
        checks: &IdentityChecks,
        query: SyncInspectionQuery,
        generation: u64,
        source: &dyn crate::providers::webpage_account::AccountWebpage,
    ) -> Result<SyncInspection, AppError> {
        let session = {
            supported(query.site)?;
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        self.inspect_sync_with(checks, query, generation, |post_id| async move {
            crate::providers::webpage_account::read_post(source, &session.identity, post_id).await
        })
        .await
    }

    pub async fn inspect_sync(
        &self,
        checks: &IdentityChecks,
        query: SyncInspectionQuery,
        generation: u64,
    ) -> Result<SyncInspection, AppError> {
        let session = {
            supported(query.site)?;
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            current(&state, query.session_generation)?
        };
        self.inspect_sync_with(checks, query, generation, |post_id| async move {
            collection_check::vote::read_observation(
                &checks.client,
                &session.identity,
                session.legacy_transport()?,
                session.anchor,
                post_id,
            )
            .await
        })
        .await
    }
    pub(super) async fn inspect_sync_with<F, R>(
        &self,
        checks: &IdentityChecks,
        query: SyncInspectionQuery,
        generation: u64,
        read: F,
    ) -> Result<SyncInspection, AppError>
    where
        F: FnOnce(u64) -> R,
        R: Future<Output = Result<collection_check::PostObservation, AppError>>,
    {
        supported(query.site)?;
        if query.operation_id <= 0 {
            return Err(AppError::new("invalid_input", "同步记录标识无效"));
        }
        let lifetime = Arc::new(());
        let (owner, webpage) = {
            let mut state = self.state[query.site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let session = current(&state, query.session_generation)?;
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            state.sync_review = None;
            state.observed_vote = None;
            state.revision = generation;
            state.pending = true;
            state.operation = Some(Operation::InspectSync);
            state.operation_owner = Arc::downgrade(&lifetime);
            (account(&session), session.api.is_none())
        };
        let rules = VoteSemantics::new(query.site, vec![0, 1, 2, 3], Some(3))?;
        let mut observation = None;
        let observed = &mut observation;
        let result = checks
            .run_bounded(
                query.site,
                generation,
                self.collections.inspect_sync_with_timeout(
                    query.site,
                    query.operation_id,
                    &rules,
                    std::time::Duration::from_secs(if webpage { 300 } else { 20 }),
                    |request| async move {
                        if request.account != owner {
                            return Err(AppError::new("identity_mismatch", "同步记录账号不符"));
                        }
                        let found = read(request.post_id).await?;
                        let vote = found.vote();
                        *observed = Some(found);
                        Ok(VoteEvidence {
                            account: request.account,
                            post_id: request.post_id,
                            observation: vote,
                        })
                    },
                ),
                if webpage {
                    305
                } else if query.site == Site::Konachan {
                    300
                } else {
                    20
                },
            )
            .await;
        let mut state = self.state[query.site.index()].lock().await;
        if state.revision != generation || !state.pending {
            return Err(AppError::cancelled());
        }
        state.pending = false;
        state.operation_owner = Weak::new();
        if result
            .as_ref()
            .is_err_and(|error| error.code == "credentials_rejected")
        {
            state.active = None;
            state.sync_review = None;
        }
        let outcome = result?;
        Ok(SyncInspection {
            session_generation: query.session_generation,
            operation_id: query.operation_id,
            observation: observation.ok_or_else(AppError::contract)?,
            outcome,
        })
    }
}
