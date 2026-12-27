//! 当前图片的写回能力只读取本地会话／站点边界，不生成审阅许可或发送请求。
use super::{AccountReader, VerifyQuery, current, supported};
use crate::core::AppError;
use serde::Serialize;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VoteWriteAvailability {
    ContractPending,
    Ready,
    ReadbackRequired,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteAvailability {
    pub session_generation: u64,
    pub post_id: u64,
    pub availability: VoteWriteAvailability,
}

impl VoteAvailability {
    pub(crate) fn for_session(query: &VerifyQuery) -> Result<Self, AppError> {
        supported(query.site)?;
        crate::sites::require_write(query.site)?;
        if !(1..=9_007_199_254_740_991).contains(&query.post_id)
            || !(1..=9_007_199_254_740_991).contains(&query.session_generation)
        {
            return Err(AppError::new("invalid_input", "账号会话或图片标识无效"));
        }
        Ok(Self {
            session_generation: query.session_generation,
            post_id: query.post_id,
            availability: VoteWriteAvailability::Ready,
        })
    }
}

impl AccountReader {
    pub async fn vote_availability(
        &self,
        query: VerifyQuery,
    ) -> Result<VoteAvailability, AppError> {
        self.vote_availability_with_session_votes(query, false)
            .await
    }
    pub(crate) async fn vote_availability_with_session_votes(
        &self,
        query: VerifyQuery,
        session_votes: bool,
    ) -> Result<VoteAvailability, AppError> {
        supported(query.site)?;
        let mut state = self.state[query.site.index()].lock().await;
        self.recover_abandoned(&mut state).await?;
        let session = current(&state, query.session_generation)?;
        if state.pending {
            return Err(AppError::new("busy", "账号操作仍在进行，请稍后重读"));
        }
        if (session.read_only_session
            && !(session_votes && query.site == crate::core::Site::Konachan))
            || !crate::sites::capabilities(query.site).account_write
        {
            return Ok(VoteAvailability {
                session_generation: query.session_generation,
                post_id: query.post_id,
                availability: VoteWriteAvailability::ContractPending,
            });
        }
        let mut found = VoteAvailability::for_session(&query)?;
        if found.availability == VoteWriteAvailability::Ready
            && self
                .collections
                .sync_readback_required(query.site, query.post_id)
                .await?
        {
            found.availability = VoteWriteAvailability::ReadbackRequired;
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Directory, login};
    use super::*;
    use crate::{core::Site, providers::identity::IdentityChecks};

    fn query(generation: u64, post: u64) -> VerifyQuery {
        VerifyQuery {
            site: Site::Yandere,
            session_generation: generation,
            post_id: post,
        }
    }

    #[test]
    fn ordinary_scope_allows_any_valid_post_without_granting_a_review_permit() {
        for id in [42, 1000, 9_007_199_254_740_991] {
            let result = VoteAvailability::for_session(&query(1, id)).unwrap();
            assert_eq!(result.availability, VoteWriteAvailability::Ready);
            let json = serde_json::to_value(result).unwrap();
            assert_eq!(json.as_object().unwrap().len(), 3);
            assert!(json.get("reviewId").is_none());
            assert!(json.get("targets").is_none());
        }
        for q in [query(0, 1000), query(1, 0), query(1, 9_007_199_254_740_992)] {
            assert!(VoteAvailability::for_session(&q).is_err());
        }
    }

    #[tokio::test]
    async fn availability_requires_the_current_idle_account_and_never_queues_a_write() {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        assert_eq!(
            reader
                .vote_availability(query(1, 1000))
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
        login(&reader, &checks, 7, 1).await;
        assert!(reader.vote_availability(query(1, 1000)).await.is_ok());
        assert_eq!(
            reader
                .vote_availability(query(2, 1000))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        login(&reader, &checks, 8, 2).await;
        assert_eq!(
            reader
                .vote_availability(query(1, 1000))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert!(reader.vote_availability(query(2, 1000)).await.is_ok());
        let lifetime = std::sync::Arc::new(());
        {
            let mut state = reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await;
            state.pending = true;
            state.operation_owner = std::sync::Arc::downgrade(&lifetime);
        }
        assert_eq!(
            reader
                .vote_availability(query(2, 1000))
                .await
                .unwrap_err()
                .code,
            "busy"
        );
        {
            let mut state = reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await;
            state.pending = false;
        }
        reader.logout(&checks, Site::Yandere, 3).await.unwrap();
        assert_eq!(
            reader
                .vote_availability(query(2, 1000))
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
        let db = rusqlite::Connection::open_with_flags(
            directory.0.join("wallpaper.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM sync_operations", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn availability_input_cannot_smuggle_a_vote_target_or_another_site() {
        assert!(
            serde_json::from_value::<VerifyQuery>(serde_json::json!({
                "site":"yandere", "sessionGeneration":1, "postId":42, "targetVote":3
            }))
            .is_err()
        );
        let mut q = query(1, 42);
        q.site = Site::Konachan;
        if cfg!(any(target_os = "linux", target_os = "windows")) {
            assert_eq!(
                VoteAvailability::for_session(&q).unwrap().availability,
                VoteWriteAvailability::Ready
            );
        } else {
            assert_eq!(
                VoteAvailability::for_session(&q).unwrap_err().code,
                "auth_unverified"
            );
        }
    }
}
