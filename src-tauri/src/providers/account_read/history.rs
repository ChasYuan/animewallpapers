//! 当前内存只读会话下的本地同步记录；不提供入队、重试或源站写入入口。
use super::{AccountReader, PAGE_LIMIT, current, supported};
use crate::{
    core::{AppError, Site},
    storage::sync_queue::{SyncHistoryReview, SyncPage},
};
use serde::{Deserialize, Serialize};
use tokio::time::{Duration, Instant};

const REVIEW_LIFETIME: Duration = Duration::from_secs(5 * 60);
const MAX_ID: u64 = 9_007_199_254_740_991;

pub(super) struct HistoryReview {
    id: u64,
    generation: u64,
    expires: Instant,
    review: SyncHistoryReview,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyncHistoryQuery {
    pub site: Site,
    pub session_generation: u64,
    pub after: Option<i64>,
    pub confirmed_only: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncHistoryPage {
    pub session_generation: u64,
    pub page: SyncPage,
    pub review_id: Option<u64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClearHistoryQuery {
    pub site: Site,
    pub session_generation: u64,
    pub review_id: u64,
}

impl AccountReader {
    pub async fn sync_history(&self, query: SyncHistoryQuery) -> Result<SyncHistoryPage, AppError> {
        supported(query.site)?;
        if query.after.is_some_and(|id| id <= 0 || id as u64 > MAX_ID) {
            return Err(AppError::new("invalid_input", "同步记录游标无效"));
        }
        let mut state = self.state.lock().await;
        self.recover_abandoned(&mut state).await?;
        current(&state, query.session_generation)?;
        // 每个读取器至多保留一批；新读取使旧审阅失效，失败也不沿用旧清理许可。
        state.sync_review = None;
        let (page, review_id) = if query.confirmed_only {
            let review = self
                .collections
                .review_sync_history(query.site, query.after, PAGE_LIMIT)
                .await?;
            let page = review.page().clone();
            if page.items.is_empty() {
                (page, None)
            } else {
                let id = state
                    .review_revision
                    .checked_add(1)
                    .filter(|id| *id <= MAX_ID)
                    .ok_or_else(AppError::cancelled)?;
                state.review_revision = id;
                state.sync_review = Some(HistoryReview {
                    id,
                    generation: query.session_generation,
                    expires: Instant::now() + REVIEW_LIFETIME,
                    review,
                });
                (page, Some(id))
            }
        } else {
            (
                self.collections
                    .sync_queue_page(query.site, query.after, PAGE_LIMIT)
                    .await?,
                None,
            )
        };
        Ok(SyncHistoryPage {
            session_generation: query.session_generation,
            page,
            review_id,
        })
    }

    pub async fn clear_sync_history(&self, query: ClearHistoryQuery) -> Result<u32, AppError> {
        supported(query.site)?;
        let mut state = self.state.lock().await;
        self.recover_abandoned(&mut state).await?;
        current(&state, query.session_generation)?;
        let review = state.sync_review.as_ref().ok_or_else(AppError::cancelled)?;
        if query.review_id != review.id
            || query.session_generation != review.generation
            || Instant::now() >= review.expires
        {
            return Err(AppError::cancelled());
        }
        // 单次消费；失败须重新审阅。存储层逐条再核对账号、状态、修订并整批回滚。
        let review = state.sync_review.take().ok_or_else(AppError::cancelled)?;
        self.collections.clear_sync_history(review.review).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Session, collection_check::ApiSession};
    use super::*;
    use crate::providers::identity::{CheckReport, IdentityChecks};
    use crate::storage::Storage;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        reader: AccountReader,
        path: PathBuf,
        checks: IdentityChecks,
    }
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-sync-history-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            Self {
                reader: AccountReader::new(Storage::start(path.clone()).unwrap()),
                path,
                checks: IdentityChecks::new().unwrap(),
            }
        }
        async fn login(&self, user: u64, generation: u64) {
            let identity = CheckReport {
                site: Site::Yandere,
                remote_user_id: user,
                username: "synthetic_user".into(),
                application_login: false,
            };
            let api = ApiSession::new(
                &identity,
                serde_json::from_value(serde_json::json!("a".repeat(40))).unwrap(),
            );
            self.reader
                .login_with(
                    &self.checks,
                    Site::Yandere,
                    generation,
                    std::future::ready(Ok(Session {
                        identity,
                        api,
                        anchor: 1000,
                        generation,
                    })),
                )
                .await
                .unwrap();
        }
        fn sql(&self, sql: &str) {
            rusqlite::Connection::open(self.path.join("wallpaper.sqlite3"))
                .unwrap()
                .execute_batch(sql)
                .unwrap();
        }
        fn seed(&self) {
            self.sql("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<26) INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) SELECT 'yandere',7,x,3,0,'confirmed' FROM n;
                INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',7,100,3,NULL,'unknown'),('yandere',7,101,3,0,'paused'),('yandere',7,102,3,0,'pending'),('yandere',7,103,3,0,'conflict'),('yandere',7,104,3,0,'failed'),('yandere',8,200,3,0,'confirmed'),('konachan',7,300,3,0,'confirmed');
                INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',7,1000,3,1);");
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
    fn query(generation: u64, confirmed_only: bool, after: Option<i64>) -> SyncHistoryQuery {
        SyncHistoryQuery {
            site: Site::Yandere,
            session_generation: generation,
            confirmed_only,
            after,
        }
    }
    fn clear(generation: u64, review_id: u64) -> ClearHistoryQuery {
        ClearHistoryQuery {
            site: Site::Yandere,
            session_generation: generation,
            review_id,
        }
    }

    #[tokio::test]
    async fn history_requires_current_account_and_valid_bounded_input() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture
                .reader
                .sync_history(query(1, false, None))
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
        fixture.login(7, 1).await;
        for after in [Some(0), Some(-1), Some(MAX_ID as i64 + 1)] {
            assert_eq!(
                fixture
                    .reader
                    .sync_history(query(1, false, after))
                    .await
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        assert_eq!(
            fixture
                .reader
                .sync_history(query(2, false, None))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let mut unsupported = query(1, false, None);
        unsupported.site = Site::Konachan;
        assert_eq!(
            fixture
                .reader
                .sync_history(unsupported)
                .await
                .unwrap_err()
                .code,
            "auth_unverified"
        );
        for extra in ["remoteUserId", "limit", "operations"] {
            let mut value = serde_json::json!({"site":"yandere","sessionGeneration":1,"after":null,"confirmedOnly":false});
            value[extra] = serde_json::json!(7);
            assert!(serde_json::from_value::<SyncHistoryQuery>(value).is_err());
        }
        assert!(serde_json::from_value::<ClearHistoryQuery>(serde_json::json!({"site":"yandere","sessionGeneration":1,"reviewId":1,"postId":100})).is_err());
    }

    #[tokio::test]
    async fn history_pages_only_current_account_without_credentials_or_implicit_cleanup() {
        let fixture = Fixture::new();
        fixture.login(7, 1).await;
        fixture.seed();
        let first = fixture
            .reader
            .sync_history(query(1, false, None))
            .await
            .unwrap();
        assert_eq!(first.page.items.len(), 24);
        assert_eq!(first.page.next_after, Some(24));
        assert_eq!(first.review_id, None);
        let tail = fixture
            .reader
            .sync_history(query(1, false, first.page.next_after))
            .await
            .unwrap();
        assert_eq!(tail.page.items.len(), 7);
        assert_eq!(tail.page.next_after, None);
        assert!(tail.page.items.iter().all(|item| item.post_id < 200));
        let serialized = serde_json::to_value(&tail).unwrap();
        assert_eq!(serialized.as_object().unwrap().len(), 3);
        for item in serialized["page"]["items"].as_array().unwrap() {
            assert_eq!(item.as_object().unwrap().len(), 6);
        }
        let bytes = serde_json::to_string(&tail).unwrap();
        for secret in [
            "synthetic_user",
            &"a".repeat(40),
            "remoteUserId",
            "password",
        ] {
            assert!(!bytes.contains(secret));
        }
        assert_eq!(
            fixture
                .reader
                .sync_history(query(1, false, None))
                .await
                .unwrap()
                .page
                .items
                .len(),
            24
        );
    }

    #[tokio::test]
    async fn explicit_cleanup_consumes_only_reviewed_confirmed_batch_and_preserves_mirror() {
        let fixture = Fixture::new();
        fixture.login(7, 1).await;
        fixture.seed();
        let review = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap();
        let id = review.review_id.unwrap();
        // 审阅后新确认的记录不能混入原批。
        fixture.sql("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',7,105,3,0,'confirmed');");
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, id))
                .await
                .unwrap(),
            24
        );
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, id))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let remainder = fixture
            .reader
            .sync_history(query(1, false, None))
            .await
            .unwrap();
        assert_eq!(remainder.page.items.len(), 8);
        assert_eq!(
            fixture
                .reader
                .page(super::super::ReadQuery {
                    site: Site::Yandere,
                    session_generation: 1,
                    rating: crate::core::Rating::All,
                    before: None
                })
                .await
                .unwrap()
                .page
                .items
                .len(),
            1
        );
        let db = rusqlite::Connection::open(fixture.path.join("wallpaper.sqlite3")).unwrap();
        let other: i64 = db
            .query_row(
                "SELECT count(*) FROM sync_operations WHERE remote_user_id=8 OR site='konachan'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(other, 2);
    }

    #[tokio::test]
    async fn replacement_expiry_and_plain_page_revoke_old_review() {
        let fixture = Fixture::new();
        fixture.login(7, 1).await;
        fixture.seed();
        let first = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap();
        let second = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap();
        assert_ne!(first.review_id, second.review_id);
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, first.review_id.unwrap()))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        fixture
            .reader
            .state
            .lock()
            .await
            .sync_review
            .as_mut()
            .unwrap()
            .expires = Instant::now() - Duration::from_secs(1);
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, second.review_id.unwrap()))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let fresh = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap();
        fixture
            .reader
            .sync_history(query(1, false, None))
            .await
            .unwrap();
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, fresh.review_id.unwrap()))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let empty = fixture
            .reader
            .sync_history(query(1, true, Some(999)))
            .await
            .unwrap();
        assert!(empty.page.items.is_empty() && empty.review_id.is_none());
    }

    #[tokio::test]
    async fn switching_logout_and_reader_restart_never_reuse_clear_permission() {
        let fixture = Fixture::new();
        fixture.login(7, 1).await;
        fixture.seed();
        let old = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap()
            .review_id
            .unwrap();
        fixture.login(8, 2).await;
        assert_eq!(
            fixture
                .reader
                .sync_history(query(2, false, None))
                .await
                .unwrap()
                .page
                .items
                .len(),
            1
        );
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, old))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(2, old))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        fixture
            .reader
            .logout(&fixture.checks, Site::Yandere, 3)
            .await
            .unwrap();
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(2, old))
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
        fixture.login(7, 4).await;
        let fresh = fixture
            .reader
            .sync_history(query(4, true, None))
            .await
            .unwrap();
        assert!(fresh.review_id.unwrap() > old);
        let restarted = AccountReader::new(Storage::start(fixture.path.clone()).unwrap());
        assert_eq!(
            restarted
                .clear_sync_history(clear(4, fresh.review_id.unwrap()))
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
    }

    #[tokio::test]
    async fn changed_revision_or_delete_failure_preserves_whole_batch_and_requires_new_review() {
        for failure in [false, true] {
            let fixture = Fixture::new();
            fixture.login(7, 1).await;
            fixture.seed();
            let review = fixture
                .reader
                .sync_history(query(1, true, None))
                .await
                .unwrap()
                .review_id
                .unwrap();
            if failure {
                fixture.sql("CREATE TRIGGER fail_history BEFORE DELETE ON sync_operations WHEN OLD.operation_id=2 BEGIN SELECT RAISE(ABORT,'synthetic private failure'); END;");
            } else {
                fixture.sql("UPDATE sync_operations SET revision=revision+1 WHERE operation_id=2;");
            }
            let error = fixture
                .reader
                .clear_sync_history(clear(1, review))
                .await
                .unwrap_err();
            assert_eq!(error.code, if failure { "storage" } else { "cancelled" });
            assert!(!error.message.contains("synthetic"));
            assert_eq!(
                fixture
                    .reader
                    .clear_sync_history(clear(1, review))
                    .await
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            assert_eq!(
                fixture
                    .reader
                    .sync_history(query(1, true, None))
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
