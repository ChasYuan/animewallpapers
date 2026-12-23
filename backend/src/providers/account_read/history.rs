//! 当前内存只读会话下的本地同步记录；不提供入队、重试或源站写入入口。
use super::{AccountReader, PAGE_LIMIT, current, supported};
use crate::{
    core::{AppError, Site},
    storage::sync_queue::{SyncHistoryReview, SyncPage},
};
use serde::{Deserialize, Serialize};
use std::time::SystemTime;
use tokio::time::{Duration, Instant};

const REVIEW_LIFETIME: Duration = Duration::from_secs(5 * 60);
const MAX_ID: u64 = 9_007_199_254_740_991;

pub(super) struct HistoryReview {
    id: u64,
    generation: u64,
    expires: Instant,
    issued_wall: SystemTime,
    review: SyncHistoryReview,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyncHistoryQuery {
    pub site: Site,
    pub session_generation: u64,
    #[serde(
        default,
        deserialize_with = "crate::storage::ipc_integer::deserialize_option"
    )]
    pub after: Option<i64>,
    pub confirmed_only: bool,
    #[serde(default)]
    pub unresolved_only: bool,
    #[serde(default)]
    pub post_id: Option<u64>,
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
        if query.after.is_some_and(|id| id <= 0)
            || (query.confirmed_only && (query.unresolved_only || query.post_id.is_some()))
            || query.post_id.is_some_and(|id| !(1..=MAX_ID).contains(&id))
        {
            return Err(AppError::new("invalid_input", "同步记录筛选或游标无效"));
        }
        let mut state = self.state[query.site.index()].lock().await;
        self.recover_abandoned(&mut state).await?;
        current(&state, query.session_generation)?;
        // 每个读取器至多保留一批；新读取使旧审阅失效，失败也不沿用旧清理许可。
        state.sync_review = None;
        let (page, review_id) = if let Some(post_id) = query.post_id {
            (
                self.collections
                    .post_sync_queue_page(
                        query.site,
                        post_id,
                        query.after,
                        PAGE_LIMIT,
                        query.unresolved_only,
                    )
                    .await?,
                None,
            )
        } else if query.unresolved_only {
            (
                self.collections
                    .unresolved_sync_queue_page(query.site, query.after, PAGE_LIMIT)
                    .await?,
                None,
            )
        } else if query.confirmed_only {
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
                    issued_wall: SystemTime::now(),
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
        let mut state = self.state[query.site.index()].lock().await;
        self.recover_abandoned(&mut state).await?;
        current(&state, query.session_generation)?;
        let review = state.sync_review.as_ref().ok_or_else(AppError::cancelled)?;
        if query.review_id != review.id || query.session_generation != review.generation {
            return Err(AppError::cancelled());
        }
        // 单次消费；失败须重新审阅。存储层逐条再核对账号、状态、修订并整批回滚。
        let review = state.sync_review.take().ok_or_else(AppError::cancelled)?;
        if Instant::now() >= review.expires
            || !review
                .issued_wall
                .elapsed()
                .is_ok_and(|elapsed| elapsed < REVIEW_LIFETIME)
        {
            return Err(AppError::cancelled());
        }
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
                        read_only_session: false,
                        identity,
                        api: Some(api),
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
            unresolved_only: false,
            post_id: None,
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
    async fn post_history_filters_before_paging_and_never_grants_cleanup_or_crosses_accounts() {
        let fixture = Fixture::new();
        fixture.login(7, 1).await;
        fixture.seed();
        fixture.sql("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<100)
            INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state)
            SELECT 'yandere',7,CASE x%2 WHEN 0 THEN 5000 ELSE 5001 END,3,0,CASE x%4 WHEN 0 THEN 'confirmed' ELSE 'unknown' END FROM n;
            INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',8,5000,3,0,'unknown'),('konachan',7,5000,3,0,'unknown');");
        let review = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap()
            .review_id
            .unwrap();
        let mut scoped = query(1, false, None);
        scoped.post_id = Some(5000);
        let mut ids = Vec::new();
        for count in [24, 24, 2] {
            let page = fixture
                .reader
                .sync_history(SyncHistoryQuery { ..scoped })
                .await
                .unwrap();
            assert_eq!(page.page.items.len(), count);
            assert!(page.review_id.is_none());
            assert!(page.page.items.iter().all(|item| item.post_id == 5000));
            ids.extend(page.page.items.iter().map(|item| item.operation_id));
            scoped.after = page.page.next_after;
        }
        assert!(scoped.after.is_none());
        assert_eq!(ids.len(), 50);
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, review))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        scoped.unresolved_only = true;
        for count in [24, 1] {
            let page = fixture
                .reader
                .sync_history(SyncHistoryQuery { ..scoped })
                .await
                .unwrap();
            assert_eq!(page.page.items.len(), count);
            assert!(page.review_id.is_none());
            assert!(page.page.items.iter().all(|item| item.post_id == 5000
                && item.state == crate::storage::sync_queue::SyncState::Unknown));
            scoped.after = page.page.next_after;
        }
        for post in [0, MAX_ID + 1] {
            assert_eq!(
                fixture
                    .reader
                    .sync_history(SyncHistoryQuery {
                        post_id: Some(post),
                        ..query(1, false, None)
                    })
                    .await
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        assert_eq!(
            fixture
                .reader
                .sync_history(SyncHistoryQuery {
                    post_id: Some(5000),
                    ..query(1, true, None)
                })
                .await
                .unwrap_err()
                .code,
            "invalid_input"
        );
        fixture.login(8, 2).await;
        assert_eq!(
            fixture
                .reader
                .sync_history(SyncHistoryQuery { ..scoped })
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let other = fixture
            .reader
            .sync_history(SyncHistoryQuery {
                session_generation: 2,
                ..scoped
            })
            .await
            .unwrap();
        assert_eq!(other.page.items.len(), 1);
        assert_eq!(other.page.items[0].post_id, 5000);
        let db = rusqlite::Connection::open(fixture.path.join("wallpaper.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM sync_operations", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            135
        );
        assert_eq!(
            db.query_row(
                "SELECT SUM(revision) FROM sync_operations WHERE post_id>=5000",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn recovered_sync_integer_ids_page_inspect_and_clear_without_precision_loss() {
        use crate::providers::{
            account_read::inspection::SyncInspectionQuery,
            collection_check::{PostObservation, PostOutcome},
        };
        let fixture = Fixture::new();
        fixture.login(7, 1).await;
        fixture.seed();
        let offset = 9_007_199_254_741_000_i64;
        fixture.sql(&format!("UPDATE sync_operations SET operation_id=operation_id+{offset},revision={offset}; UPDATE sync_operations SET operation_id={} WHERE post_id=100 AND site='yandere' AND remote_user_id=7;", i64::MAX));
        let first = fixture
            .reader
            .sync_history(query(1, true, None))
            .await
            .unwrap();
        let encoded = serde_json::to_value(&first).unwrap();
        assert_eq!(
            encoded["page"]["items"][0]["operationId"],
            (offset + 1).to_string()
        );
        assert_eq!(encoded["page"]["items"][0]["revision"], offset.to_string());
        assert_eq!(encoded["page"]["nextAfter"], (offset + 24).to_string());
        let next: SyncHistoryQuery = serde_json::from_value(serde_json::json!({"site":"yandere","sessionGeneration":1,"confirmedOnly":true,"after":encoded["page"]["nextAfter"]})).unwrap();
        let second = fixture.reader.sync_history(next).await.unwrap();
        assert_eq!(
            second
                .page
                .items
                .iter()
                .map(|x| x.operation_id)
                .collect::<Vec<_>>(),
            vec![offset + 25, offset + 26]
        );
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, second.review_id.unwrap()))
                .await
                .unwrap(),
            2
        );
        let inspection: SyncInspectionQuery = serde_json::from_value(serde_json::json!({"site":"yandere","sessionGeneration":1,"operationId":i64::MAX.to_string()})).unwrap();
        let result = fixture
            .reader
            .inspect_sync_with(&fixture.checks, inspection, 2, |post| async move {
                assert_eq!(post, 100);
                Ok(PostObservation {
                    outcome: PostOutcome::HighestScoreConfirmed,
                    score: Some(3),
                })
            })
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&result).unwrap()["operationId"],
            i64::MAX.to_string()
        );
        let db = rusqlite::Connection::open(fixture.path.join("wallpaper.sqlite3")).unwrap();
        let row: (i64, String) = db
            .query_row(
                "SELECT revision,state FROM sync_operations WHERE operation_id=?1",
                [i64::MAX],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(row, (offset + 1, "confirmed".into()));
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM sync_operations WHERE remote_user_id=8 OR site='konachan'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            2
        );
        let receipt = crate::providers::account_read::vote::VoteReceipt {
            session_generation: 1,
            operation_id: i64::MAX,
            post_id: 100,
            outcome: crate::accounts::sync::SyncOutcome::Confirmed,
        };
        assert_eq!(
            serde_json::to_value(receipt).unwrap()["operationId"],
            i64::MAX.to_string()
        );
    }

    #[test]
    fn sync_integer_ipc_rejects_unsafe_json_numbers_and_noncanonical_ids() {
        use crate::providers::account_read::inspection::SyncInspectionQuery;
        for value in [
            serde_json::json!(9_007_199_254_740_992_i64),
            serde_json::json!(1.5),
            serde_json::json!("01"),
            serde_json::json!("9223372036854775808"),
        ] {
            assert!(serde_json::from_value::<SyncHistoryQuery>(serde_json::json!({"site":"yandere","sessionGeneration":1,"confirmedOnly":false,"after":value})).is_err());
            assert!(
                serde_json::from_value::<SyncInspectionQuery>(
                    serde_json::json!({"site":"yandere","sessionGeneration":1,"operationId":value})
                )
                .is_err()
            );
        }
    }

    #[tokio::test]
    async fn unresolved_history_is_account_scoped_readonly_and_revokes_cleanup_review() {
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
        let mut unresolved = query(1, false, None);
        unresolved.unresolved_only = true;
        let page = fixture.reader.sync_history(unresolved).await.unwrap();
        assert!(page.review_id.is_none());
        assert!(page.page.next_after.is_none());
        assert_eq!(
            page.page
                .items
                .iter()
                .map(|item| item.post_id)
                .collect::<Vec<_>>(),
            [100, 101, 102, 103]
        );
        assert_eq!(
            fixture
                .reader
                .clear_sync_history(clear(1, review))
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let mut conflicting = query(1, true, None);
        conflicting.unresolved_only = true;
        assert_eq!(
            fixture
                .reader
                .sync_history(conflicting)
                .await
                .unwrap_err()
                .code,
            "invalid_input"
        );
        fixture.login(8, 2).await;
        let mut other = query(2, false, None);
        other.unresolved_only = true;
        assert!(
            fixture
                .reader
                .sync_history(other)
                .await
                .unwrap()
                .page
                .items
                .is_empty()
        );
        let db = rusqlite::Connection::open(fixture.path.join("wallpaper.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM sync_operations", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            33
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM account_mirror", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let legacy: SyncHistoryQuery = serde_json::from_value(serde_json::json!({"site":"yandere","sessionGeneration":1,"after":null,"confirmedOnly":false})).unwrap();
        assert!(!legacy.unresolved_only);
    }

    #[tokio::test]
    async fn wall_clock_expired_or_preissue_review_preserves_records_and_requires_new_review() {
        for reversed in [false, true] {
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
            fixture.reader.state[crate::core::Site::Yandere.index()]
                .lock()
                .await
                .sync_review
                .as_mut()
                .unwrap()
                .issued_wall = if reversed {
                SystemTime::now() + Duration::from_secs(3600)
            } else {
                SystemTime::now() - REVIEW_LIFETIME - Duration::from_secs(1)
            };
            assert_eq!(
                fixture
                    .reader
                    .clear_sync_history(clear(1, review))
                    .await
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            assert!(
                fixture.reader.state[crate::core::Site::Yandere.index()]
                    .lock()
                    .await
                    .sync_review
                    .is_none()
            );
            let db = rusqlite::Connection::open(fixture.path.join("wallpaper.sqlite3")).unwrap();
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM sync_operations", [], |row| row
                    .get::<_, i64>(0))
                    .unwrap(),
                33
            );
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                    .unwrap(),
                1
            );
            assert_eq!(
                fixture
                    .reader
                    .clear_sync_history(clear(1, review))
                    .await
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            let fresh = fixture
                .reader
                .sync_history(query(1, true, None))
                .await
                .unwrap()
                .review_id
                .unwrap();
            assert_eq!(
                fixture
                    .reader
                    .clear_sync_history(clear(1, fresh))
                    .await
                    .unwrap(),
                24
            );
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM sync_operations", [], |row| row
                    .get::<_, i64>(0))
                    .unwrap(),
                9
            );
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
        for after in [Some(0), Some(-1)] {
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
            if cfg!(target_os = "linux") {
                "login_required"
            } else {
                "auth_unverified"
            }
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
                .collections
                .mirror_page(
                    Site::Yandere,
                    crate::storage::mirror::MirrorQuery {
                        rating: crate::core::Rating::All,
                        favorites_only: true,
                        before: None,
                        limit: super::PAGE_LIMIT,
                    },
                )
                .await
                .unwrap()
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
        fixture.reader.state[crate::core::Site::Yandere.index()]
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
