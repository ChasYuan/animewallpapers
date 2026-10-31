//! 固定上游契约的离线写入候选。无真实传输、IPC或生产编译入口。
//! 路由／认证／回执仍须独立验证目标部署；success只准许协调器继续权威读回。
use super::{ApiSession, MAX_BODY};
use crate::{
    accounts::{
        AccountCollections,
        sync::{SyncOutcome, SyncReadRequest, SyncWriteRequest},
    },
    auth::{AccountIdentity, IdentityEvidence, VoteEvidence, VoteObservation, VoteSemantics},
    core::{AppError, Site},
    providers::identity::CheckReport,
    storage::{Storage, sync_queue::SyncState},
};
use reqwest::StatusCode;
use std::{
    future::ready,
    path::PathBuf,
    sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering},
};

use super::vote::{acknowledge, request, submit_with};

fn identity() -> CheckReport {
    CheckReport {
        site: Site::Yandere,
        remote_user_id: 7,
        username: "synthetic&login=name".into(),
        application_login: true,
    }
}
fn session(identity: &CheckReport) -> ApiSession {
    ApiSession::new(
        identity,
        serde_json::from_value(serde_json::json!("a".repeat(40))).unwrap(),
    )
}
fn write() -> SyncWriteRequest {
    SyncWriteRequest {
        account: AccountIdentity {
            site: Site::Yandere,
            remote_user_id: 7,
        },
        post_id: 900,
        target_vote: 3,
    }
}

#[test]
fn candidate_binds_account_and_exact_body_without_url_credentials_or_cookie() {
    let identity = identity();
    let session = session(&identity);
    let request = request(
        &crate::providers::client().unwrap(),
        &identity,
        &session,
        &write(),
    )
    .unwrap();
    assert_eq!(request.method(), reqwest::Method::POST);
    assert_eq!(request.url().as_str(), "https://yande.re/post/vote.json");
    assert!(!request.headers().contains_key(reqwest::header::COOKIE));
    assert!(
        !request
            .headers()
            .contains_key(reqwest::header::AUTHORIZATION)
    );
    let body = std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(
        body,
        format!(
            "login=synthetic%26login%3Dname&password_hash={}&id=900&score=3",
            "a".repeat(40)
        )
    );
}

#[tokio::test]
async fn invalid_scope_or_unverified_score_never_reaches_transport() {
    let client = crate::providers::client().unwrap();
    for case in 0..11 {
        let mut identity = identity();
        let mut session = session(&identity);
        let mut write = write();
        match case {
            0 => write.account.site = Site::Konachan,
            1 => write.account.remote_user_id = 8,
            2 => session.account_id = 8,
            3 => session.login = "other".into(),
            4 => session.hash.0.clear(),
            5 => write.post_id = 0,
            6 => write.post_id = 9_007_199_254_740_992,
            7 => write.target_vote = -1,
            8 => write.target_vote = 4,
            9 => write.target_vote = i32::MAX,
            _ => identity.site = Site::Konachan,
        }
        let error = submit_with(&client, &identity, &session, write, |_| async {
            panic!("无效范围不得交给传输")
        })
        .await
        .unwrap_err();
        assert_eq!(error.code, "contract");
    }
}

#[test]
fn ambiguous_replies_are_never_success_and_remote_reason_is_not_echoed() {
    for body in [
        b"{}".as_slice(),
        b"null",
        b"[]",
        b"{\"success\":\"true\"}",
        b"{\"success\":true,\"success\":false}",
        b"{\"success\":false,\"reason\":\"private material\"}",
        b"{\"success\":true} trailing",
        b"<html>challenge</html>",
    ] {
        let error = acknowledge(StatusCode::OK, "application/json", body).unwrap_err();
        assert!(!error.message.contains("private material"));
    }
    assert!(acknowledge(StatusCode::OK, "text/html", b"{\"success\":true}").is_err());
    for status in [
        StatusCode::FOUND,
        StatusCode::UNAUTHORIZED,
        StatusCode::FORBIDDEN,
        StatusCode::TOO_MANY_REQUESTS,
        StatusCode::NO_CONTENT,
        StatusCode::PARTIAL_CONTENT,
    ] {
        assert!(acknowledge(status, "application/json", b"{\"success\":true}").is_err());
    }
    let mut oversized = b"{\"success\":true}".to_vec();
    oversized.resize(MAX_BODY + 1, b' ');
    assert!(acknowledge(StatusCode::OK, "application/json", &oversized).is_err());
    assert!(
        acknowledge(
            StatusCode::OK,
            "application/json; charset=utf-8",
            b"{\"success\":true,\"posts\":[]}"
        )
        .is_ok()
    );
}

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "animewallpaper-vote-candidate-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn evidence(request: SyncReadRequest, score: i32) -> VoteEvidence {
    VoteEvidence {
        account: request.account,
        post_id: request.post_id,
        observation: VoteObservation::Confirmed {
            score,
            favorite: None,
        },
    }
}

#[tokio::test]
async fn coordinator_requires_authoritative_read_after_success_and_recovers_lost_ack_without_resend()
 {
    for mode in ["applied", "unchanged", "malformed", "lost"] {
        let directory = Directory::new();
        let manager = AccountCollections::new(Storage::start(directory.0.clone()).unwrap());
        let identity = identity();
        let session = session(&identity);
        let account = write().account;
        let attempt = manager.begin_login(Site::Yandere, Some(7)).await.unwrap();
        manager
            .complete_login(attempt, IdentityEvidence::Authenticated(account))
            .await
            .unwrap();
        let rules = VoteSemantics::new(Site::Yandere, vec![2, 3], Some(3)).unwrap();
        let intent = manager
            .queue_sync_vote(Site::Yandere, 900, 3, 2, &rules)
            .await
            .unwrap();
        let operation_id = intent.operation().operation_id;
        let remote = AtomicI32::new(2);
        let sends = AtomicUsize::new(0);
        let reads = AtomicUsize::new(0);
        let client = crate::providers::client().unwrap();
        let result = manager
            .run_sync(
                intent,
                &rules,
                |request| {
                    reads.fetch_add(1, Ordering::SeqCst);
                    ready(Ok(evidence(request, remote.load(Ordering::SeqCst))))
                },
                |write| {
                    submit_with(&client, &identity, &session, write, |_| {
                        sends.fetch_add(1, Ordering::SeqCst);
                        if mode != "unchanged" {
                            remote.store(3, Ordering::SeqCst);
                        }
                        ready(if mode == "lost" {
                            Err(AppError::network())
                        } else {
                            Ok((
                                StatusCode::OK,
                                "application/json".into(),
                                if mode == "malformed" {
                                    b"{".to_vec()
                                } else {
                                    b"{\"success\":true}".to_vec()
                                },
                            ))
                        })
                    })
                },
            )
            .await;
        let state = manager
            .sync_queue_page(Site::Yandere, None, 24)
            .await
            .unwrap()
            .items[0]
            .state;
        if mode == "applied" {
            assert_eq!(result.unwrap(), SyncOutcome::Confirmed);
            assert_eq!(state, SyncState::Confirmed);
            assert_eq!(reads.load(Ordering::SeqCst), 2);
        } else if mode == "unchanged" {
            assert_eq!(result.unwrap(), SyncOutcome::RetryRequired);
            assert_eq!(state, SyncState::Paused);
            assert_eq!(reads.load(Ordering::SeqCst), 2);
        } else {
            assert!(result.is_err());
            assert_eq!(state, SyncState::Unknown);
            assert_eq!(reads.load(Ordering::SeqCst), 1);
            let recovered = manager
                .inspect_sync(Site::Yandere, operation_id, &rules, |request| {
                    ready(Ok(evidence(request, remote.load(Ordering::SeqCst))))
                })
                .await
                .unwrap();
            assert_eq!(recovered, SyncOutcome::Confirmed);
        }
        assert_eq!(sends.load(Ordering::SeqCst), 1);
    }
}
