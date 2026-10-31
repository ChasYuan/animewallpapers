//! 已实测的评分0／3单图传输，供当前图片的显式审阅与确认使用。
//! 回执不是权威个人状态，必须由同步协调器另行读回。
use super::{ApiSession, MAX_BODY};
use crate::{
    accounts::sync::SyncWriteRequest,
    core::{AppError, Site},
    providers::identity::CheckReport,
};
use reqwest::{Client, Request, StatusCode};
use serde::Deserialize;
use std::future::Future;

pub(super) fn request(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    write: &SyncWriteRequest,
) -> Result<Request, AppError> {
    if identity.site != Site::Yandere
        || write.account.site != identity.site
        || write.account.remote_user_id != identity.remote_user_id
        || !(1..=9_007_199_254_740_991).contains(&identity.remote_user_id)
        || session.account_id != identity.remote_user_id
        || session.login != identity.username
        || session.hash.0.len() != 40
        || !session.hash.0.bytes().all(|c| c.is_ascii_hexdigit())
        || !(1..=9_007_199_254_740_991).contains(&write.post_id)
        || !(0..=3).contains(&write.target_vote)
    {
        return Err(AppError::contract());
    }
    client
        .post("https://yande.re/post/vote.json")
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::CACHE_CONTROL, "no-store")
        .form(&[
            ("login", session.login.as_str()),
            ("password_hash", session.hash.0.as_str()),
            ("id", &write.post_id.to_string()),
            ("score", &write.target_vote.to_string()),
        ])
        .build()
        .map_err(|_| AppError::network())
}

async fn normalize_with<F, R>(
    found: super::PostObservation,
    unvoted: F,
) -> Result<crate::auth::VoteObservation, AppError>
where
    F: FnOnce() -> R,
    R: Future<Output = Result<super::UnvotedReport, AppError>>,
{
    use crate::auth::VoteObservation;
    if matches!(found.vote(), VoteObservation::Confirmed { .. }) {
        return Ok(found.vote());
    }
    if found.outcome != super::PostOutcome::NoVoteEvidence || found.score.is_some() {
        return Ok(VoteObservation::Unknown);
    }
    let proof = unvoted().await?;
    if proof.query_kind != "unvotedPost"
        || !proof.target_matched
        || !proof.scored_control_excluded
        || !proof.target_rechecked
        || !proof.session_reconfirmed
    {
        return Err(AppError::new(
            "vote_state_unknown",
            "未评分证据不完整，不能用于写入",
        ));
    }
    Ok(VoteObservation::Confirmed {
        score: 0,
        favorite: Some(false),
    })
}

pub(in crate::providers) async fn read_state(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    anchor: u64,
    post_id: u64,
) -> Result<crate::auth::VoteObservation, AppError> {
    Ok(read_observation(client, identity, session, anchor, post_id)
        .await?
        .vote())
}

pub(in crate::providers) async fn read_observation(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    anchor: u64,
    post_id: u64,
) -> Result<super::PostObservation, AppError> {
    let found = super::verify_post(client, identity, session, anchor, post_id).await?;
    let original = super::PostObservation {
        outcome: found.outcome,
        score: found.score,
    };
    let normalized = normalize_with(found, || {
        super::probe_unvoted(client, identity, session, anchor, post_id)
    })
    .await?;
    if matches!(
        normalized,
        crate::auth::VoteObservation::Confirmed { score: 0, .. }
    ) {
        Ok(super::PostObservation {
            outcome: super::PostOutcome::UnvotedConfirmed,
            score: Some(0),
        })
    } else {
        Ok(original)
    }
}

pub(super) fn acknowledge(
    status: StatusCode,
    content_type: &str,
    body: &[u8],
) -> Result<(), AppError> {
    super::check_account_status(status, content_type)?;
    if status != StatusCode::OK || body.len() > MAX_BODY {
        return Err(AppError::contract());
    }
    #[derive(Deserialize)]
    struct Acknowledgement {
        success: bool,
    }
    let response: Acknowledgement =
        serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    if !response.success {
        return Err(AppError::new(
            "vote_not_acknowledged",
            "源站未确认本次评分提交，请先核验结果",
        ));
    }
    Ok(())
}

pub(super) async fn submit_with<F, R>(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    write: SyncWriteRequest,
    transport: F,
) -> Result<(), AppError>
where
    F: FnOnce(Request) -> R,
    R: Future<Output = Result<(StatusCode, String, Vec<u8>), AppError>>,
{
    let request = request(client, identity, session, &write)?;
    let (status, mime, body) = transport(request).await?;
    let body = zeroize::Zeroizing::new(body);
    acknowledge(status, &mime, &body)
}

pub(in crate::providers) async fn submit(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    write: SyncWriteRequest,
) -> Result<(), AppError> {
    #[cfg(feature = "account-write")]
    let destination = (write.post_id, write.target_vote);
    submit_with(client, identity, session, write, |request| async {
        let mut response = client
            .execute(request)
            .await
            .map_err(|_| AppError::network())?;
        let status = response.status();
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        super::check_account_status(status, &mime)?;
        if status != StatusCode::OK
            || response
                .content_length()
                .is_some_and(|size| size > MAX_BODY as u64)
        {
            return Err(AppError::contract());
        }
        let mut body = zeroize::Zeroizing::new(Vec::with_capacity(MAX_BODY));
        while let Some(chunk) = response.chunk().await.map_err(|_| AppError::network())? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(AppError::contract());
            }
            body.extend_from_slice(&chunk);
        }
        // 只交给私有解析器；原始回执不进入DTO、存储或日志。
        Ok((status, mime, std::mem::take(&mut *body)))
    })
    .await?;
    #[cfg(feature = "account-write")]
    {
        use std::sync::atomic::AtomicBool;
        static LOST_REPLY_USED: AtomicBool = AtomicBool::new(false);
        let armed =
            std::env::var("ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1").as_deref() == Ok("1");
        let scope = crate::providers::account_read::controlled_vote_scope()
            .ok()
            .map(|scope| scope.post_id);
        if lose_successful_reply(armed, scope, destination, &LOST_REPLY_USED) {
            return Err(AppError::new(
                "vote_reply_unavailable",
                "受控验证未向协调器交付本次成功回执；请先只读核验，不要重复提交",
            ));
        }
    }
    Ok(())
}

// 仅受控非日常构建可用：成功POST后制造一次丢回执；恢复到0不受影响。
#[cfg(feature = "account-write")]
fn lose_successful_reply(
    armed: bool,
    scope: Option<u64>,
    destination: (u64, i32),
    used: &std::sync::atomic::AtomicBool,
) -> bool {
    armed
        && scope == Some(destination.0)
        && destination.1 == 3
        && used
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_ok()
}

#[cfg(test)]
mod state_tests {
    use super::*;
    use crate::auth::VoteObservation;
    use std::future::ready;
    #[cfg(feature = "account-write")]
    #[test]
    fn lost_reply_is_once_only_scoped_and_never_applies_to_restoration() {
        use std::sync::{Arc, atomic::AtomicBool};
        let used = Arc::new(AtomicBool::new(false));
        for (armed, scope, destination) in [
            (false, Some(42), (42, 3)),
            (true, None, (42, 3)),
            (true, Some(41), (42, 3)),
            (true, Some(42), (42, 0)),
            (true, Some(42), (42, 2)),
        ] {
            assert!(!lose_successful_reply(armed, scope, destination, &used));
        }
        let attempts: Vec<_> = (0..8)
            .map(|_| {
                let used = used.clone();
                std::thread::spawn(move || lose_successful_reply(true, Some(42), (42, 3), &used))
            })
            .collect();
        let lost = attempts
            .into_iter()
            .map(|task| usize::from(task.join().unwrap()))
            .sum::<usize>();
        assert_eq!(lost, 1);
        assert!(!lose_successful_reply(true, Some(42), (42, 0), &used));
        assert!(!lose_successful_reply(true, Some(42), (42, 3), &used));
    }
    fn proof() -> super::super::UnvotedReport {
        super::super::UnvotedReport {
            query_kind: "unvotedPost",
            target_matched: true,
            scored_control_excluded: true,
            target_rechecked: true,
            session_reconfirmed: true,
        }
    }
    #[tokio::test]
    async fn missing_mapping_needs_all_unvoted_controls_and_failures_never_become_zero() {
        for index in 0..6 {
            let mut p = proof();
            match index {
                0 => p.query_kind = "other",
                1 => p.target_matched = false,
                2 => p.scored_control_excluded = false,
                3 => p.target_rechecked = false,
                4 => p.session_reconfirmed = false,
                _ => {}
            }
            let result = normalize_with(
                super::super::PostObservation {
                    outcome: super::super::PostOutcome::NoVoteEvidence,
                    score: None,
                },
                || ready(Ok(p)),
            )
            .await;
            if index == 5 {
                assert!(matches!(
                    result.unwrap(),
                    VoteObservation::Confirmed {
                        score: 0,
                        favorite: Some(false)
                    }
                ));
            } else {
                assert!(result.is_err());
            }
        }
        assert!(
            normalize_with(
                super::super::PostObservation {
                    outcome: super::super::PostOutcome::NoVoteEvidence,
                    score: None
                },
                || ready(Err(AppError::network()))
            )
            .await
            .is_err()
        );
        for (outcome, score) in [
            (super::super::PostOutcome::PostUnavailable, None),
            (super::super::PostOutcome::LowerScoreObserved, Some(4)),
        ] {
            assert!(matches!(
                normalize_with(super::super::PostObservation { outcome, score }, || async {
                    panic!("隐藏或未验证评分不探测零分")
                })
                .await
                .unwrap(),
                VoteObservation::Unknown
            ));
        }
        assert!(matches!(
            normalize_with(
                super::super::PostObservation {
                    outcome: super::super::PostOutcome::HighestScoreConfirmed,
                    score: Some(3)
                },
                || async { panic!("明确评分不追加请求") }
            )
            .await
            .unwrap(),
            VoteObservation::Confirmed { score: 3, .. }
        ));
    }
}
