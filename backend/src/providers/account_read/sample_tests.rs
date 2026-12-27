use super::{
    tests::{Directory, login, seed},
    *,
};
use crate::providers::collection_check::{PostObservation, PostOutcome};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::oneshot;

fn query(session_generation: u64, post_id: u64) -> VerifyQuery {
    VerifyQuery {
        site: Site::Yandere,
        session_generation,
        post_id,
    }
}
fn observed(score: Option<i32>, available: bool) -> PostObservation {
    PostObservation {
        outcome: if !available {
            PostOutcome::PostUnavailable
        } else {
            match score {
                Some(3) => PostOutcome::HighestScoreConfirmed,
                Some(_) => PostOutcome::LowerScoreObserved,
                None => PostOutcome::NoVoteEvidence,
            }
        },
        score,
    }
}
fn snapshot(directory: &Directory, tables: &[&str]) -> Vec<Vec<String>> {
    let db = rusqlite::Connection::open_with_flags(
        directory.0.join("wallpaper.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    tables
        .iter()
        .map(|table| {
            let mut statement = db
                .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
                .unwrap();
            let columns = statement.column_count();
            statement
                .query_map([], |row| {
                    Ok((0..columns)
                        .map(|index| format!("{:?}", row.get_ref(index).unwrap()))
                        .collect::<Vec<_>>()
                        .join("|"))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        })
        .collect()
}
const BUSINESS: &[&str] = &[
    "account_read_sessions",
    "account_mirror",
    "account_scans",
    "account_scan_seen",
    "sync_operations",
    "downloads",
    "local_favorites",
];

#[tokio::test]
async fn arbitrary_sample_observations_preserve_all_persistent_business_state() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = IdentityChecks::new().unwrap();
    seed(&reader, &checks).await;
    let before = snapshot(&directory, BUSINESS);
    for (index, (score, available)) in [
        (Some(3), true),
        (Some(2), true),
        (Some(1), true),
        (None, true),
        (None, false),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = observed(score, available);
        let outcome = expected.outcome;
        let result = reader
            .probe_with(&checks, query(1, 665115), index as u64 + 3, async {
                Ok(expected)
            })
            .await
            .unwrap();
        assert_eq!(result.post_id, 665115);
        assert_eq!(result.session_generation, 1);
        assert_eq!(result.observation.score, score);
        assert_eq!(result.observation.outcome, outcome);
        assert_eq!(snapshot(&directory, BUSINESS), before);
        assert!(!reader.status(Site::Yandere).await.unwrap().pending);
    }
}

#[tokio::test]
async fn invalid_ids_sessions_generations_and_sites_never_poll_the_read() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = IdentityChecks::new().unwrap();
    seed(&reader, &checks).await;
    let before = snapshot(&directory, BUSINESS);
    for (mut input, generation) in [
        (query(1, 0), 3),
        (query(1, 9_007_199_254_740_992), 3),
        (query(2, 42), 3),
        (query(1, 42), 0),
        (query(1, 42), 2),
        (query(1, 42), 9_007_199_254_740_992),
    ] {
        let called = AtomicBool::new(false);
        assert!(
            reader
                .probe_with(&checks, input, generation, async {
                    called.store(true, Ordering::SeqCst);
                    Ok(observed(Some(3), true))
                })
                .await
                .is_err()
        );
        assert!(!called.load(Ordering::SeqCst));
        input = query(1, 42);
        input.site = Site::Konachan;
        assert_eq!(
            reader
                .probe_with(&checks, input, 3, async {
                    panic!("未验证站点不得读样本")
                })
                .await
                .unwrap_err()
                .code,
            if cfg!(any(target_os = "linux", target_os = "windows")) {
                "login_required"
            } else {
                "auth_unverified"
            }
        );
    }
    assert_eq!(snapshot(&directory, BUSINESS), before);
}

#[tokio::test]
async fn sample_without_authenticated_memory_session_never_polls_network() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = IdentityChecks::new().unwrap();
    assert_eq!(
        reader
            .probe_with(&checks, query(1, 42), 1, async {
                panic!("无会话不得读源站")
            })
            .await
            .unwrap_err()
            .code,
        "login_required"
    );
}

#[tokio::test]
async fn non_authentication_failures_preserve_session_and_allow_retry() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = IdentityChecks::new().unwrap();
    seed(&reader, &checks).await;
    let before = snapshot(&directory, BUSINESS);
    for (index, code) in [
        "network",
        "collection_session_unverified",
        "collection_contract",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            reader
                .probe_with(&checks, query(1, 42), index as u64 + 3, async {
                    Err(AppError::new(code, "synthetic private response"))
                })
                .await
                .unwrap_err()
                .code,
            code
        );
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending);
        assert_eq!(status.session_generation, Some(1));
    }
    reader
        .probe_with(&checks, query(1, 42), 6, async { Ok(observed(None, true)) })
        .await
        .unwrap();
    assert_eq!(snapshot(&directory, BUSINESS), before);
}

#[tokio::test]
async fn explicit_authentication_rejection_revokes_session_but_preserves_mirror() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = IdentityChecks::new().unwrap();
    seed(&reader, &checks).await;
    let before = snapshot(&directory, &["account_mirror"]);
    assert_eq!(
        reader
            .probe_with(&checks, query(1, 42), 3, async {
                Err(AppError::new(
                    "credentials_rejected",
                    "private rejected body",
                ))
            })
            .await
            .unwrap_err()
            .code,
        "credentials_rejected"
    );
    let status = reader.status(Site::Yandere).await.unwrap();
    assert!(status.identity.is_none());
    assert!(!status.pending);
    assert_eq!(snapshot(&directory, &["account_mirror"]), before);
    assert_eq!(
        reader
            .probe_with(&checks, query(1, 42), 4, async {
                panic!("失效会话不得读取")
            })
            .await
            .unwrap_err()
            .code,
        "login_required"
    );
}

#[tokio::test]
async fn http_unauthorized_revokes_reader_and_credentials_but_preserves_mirror() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = IdentityChecks::new().unwrap();
    seed(&reader, &checks).await;
    let before = snapshot(&directory, &["account_mirror"]);
    let credentials = Arc::downgrade(
        reader.state[crate::core::Site::Yandere.index()]
            .lock()
            .await
            .active
            .as_ref()
            .unwrap(),
    );
    let rejected =
        collection_check::check_account_status(reqwest::StatusCode::UNAUTHORIZED, "text/html")
            .unwrap_err();
    reader
        .probe_with(&checks, query(1, 900), 3, async { Err(rejected) })
        .await
        .unwrap_err();
    let status = reader.status(Site::Yandere).await.unwrap();
    assert!(status.identity.is_none(), "401后不可继续声明账号有效");
    assert!(!status.pending && !status.can_continue);
    assert!(credentials.upgrade().is_none(), "内存凭据必须释放");
    assert_eq!(snapshot(&directory, &["account_mirror"]), before);
    login(&reader, &checks, 7, 4).await;
    assert_eq!(snapshot(&directory, &["account_mirror"]), before);
}

#[tokio::test]
async fn access_challenge_rate_limit_or_non_json_does_not_claim_authentication_expiry() {
    for (status, mime, code) in [
        (
            reqwest::StatusCode::FORBIDDEN,
            "text/html",
            "access_restricted",
        ),
        (
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            "application/json",
            "rate_limited",
        ),
        (reqwest::StatusCode::OK, "text/html", "unexpected_response"),
        (reqwest::StatusCode::FOUND, "text/html", "http_error"),
    ] {
        let directory = Directory::new();
        let reader = directory.reader();
        let checks = IdentityChecks::new().unwrap();
        seed(&reader, &checks).await;
        let before = snapshot(&directory, BUSINESS);
        let error = reader
            .probe_with(&checks, query(1, 900), 3, async {
                Err(collection_check::check_account_status(status, mime).unwrap_err())
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, code);
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(status.identity.is_some() && !status.pending);
        assert_eq!(snapshot(&directory, BUSINESS), before);
    }
}

#[tokio::test]
async fn cancelling_a_sample_drops_the_read_and_keeps_the_session() {
    let directory = Directory::new();
    let reader = directory.reader();
    let checks = Arc::new(IdentityChecks::new().unwrap());
    seed(&reader, &checks).await;
    let before = snapshot(&directory, BUSINESS);
    let (started, start) = oneshot::channel();
    let (finish, response) = oneshot::channel();
    let task = {
        let reader = reader.clone();
        let checks = checks.clone();
        tokio::spawn(async move {
            reader
                .probe_with(&checks, query(1, 665115), 3, async {
                    let _ = started.send(());
                    let _ = response.await;
                    Ok(observed(Some(2), true))
                })
                .await
        })
    };
    start.await.unwrap();
    reader.cancel(&checks, Site::Yandere, 3).await.unwrap();
    assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
    assert!(finish.send(()).is_err());
    assert_eq!(
        reader
            .status(Site::Yandere)
            .await
            .unwrap()
            .session_generation,
        Some(1)
    );
    reader
        .probe_with(&checks, query(1, 1270384), 4, async {
            Ok(observed(None, true))
        })
        .await
        .unwrap();
    assert_eq!(snapshot(&directory, BUSINESS), before);
}

#[tokio::test]
async fn dropped_probe_future_recovers_pending_state_without_revoking_identity() {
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
                .probe_with(&checks, query(1, 42), 3, async {
                    let _ = started.send(());
                    let _ = response.await;
                    Ok(observed(Some(3), true))
                })
                .await
        })
    };
    start.await.unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(finish.send(()).is_err());
    let status = reader.status(Site::Yandere).await.unwrap();
    assert!(!status.pending);
    assert_eq!(status.session_generation, Some(1));
    reader
        .probe_with(&checks, query(1, 42), 4, async {
            Ok(observed(Some(3), true))
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn logout_or_account_replacement_cancels_old_probe_and_cannot_revoke_new_account() {
    for replace in [false, true] {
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
                    .probe_with(&checks, query(1, 42), 3, async {
                        let _ = started.send(());
                        let _ = response.await;
                        Err(AppError::new("credentials_rejected", "old account"))
                    })
                    .await
            })
        };
        start.await.unwrap();
        let replacement = if replace {
            Some(
                reader
                    .login_with(&checks, Site::Yandere, 4, async {
                        Ok(super::tests::session(8, 4))
                    })
                    .await,
            )
        } else {
            reader.logout(&checks, Site::Yandere, 4).await.unwrap();
            None
        };
        let _ = finish.send(());
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        if let Some(Err(error)) = replacement {
            // 共享单槽仍在退出时允许明确busy；旧Future结束后可重新认证。
            assert_eq!(error.code, "busy");
            login(&reader, &checks, 8, 5).await;
        }
        let status = reader.status(Site::Yandere).await.unwrap();
        assert!(!status.pending);
        assert_eq!(
            status.identity.map(|identity| identity.remote_user_id),
            replace.then_some(8)
        );
    }
}

#[tokio::test]
async fn concurrent_probe_is_busy_without_stealing_the_inflight_generation() {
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
                .probe_with(&checks, query(1, 42), 3, async {
                    let _ = started.send(());
                    let _ = response.await;
                    Ok(observed(Some(3), true))
                })
                .await
        })
    };
    start.await.unwrap();
    assert_eq!(
        reader
            .probe_with(&checks, query(1, 43), 4, async {
                panic!("并行样本不应读取")
            })
            .await
            .unwrap_err()
            .code,
        "busy"
    );
    finish.send(()).unwrap();
    assert!(task.await.unwrap().is_ok());
    reader
        .probe_with(&checks, query(1, 43), 4, async { Ok(observed(None, true)) })
        .await
        .unwrap();
}
