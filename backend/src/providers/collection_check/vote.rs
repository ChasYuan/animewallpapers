//! 已实测的评分0至3单图传输，供当前图片的显式审阅与确认使用。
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

pub(in crate::providers) async fn read_state(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    post_id: u64,
) -> Result<crate::auth::VoteObservation, AppError> {
    Ok(read_observation(client, identity, session, post_id)
        .await?
        .vote())
}

pub(in crate::providers) async fn read_observation(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    post_id: u64,
) -> Result<super::PostObservation, AppError> {
    if identity.site == Site::Konachan {
        return Err(AppError::new(
            "webpage_retired",
            "Konachan账号已迁移至统一Electron的同Session API入口",
        ));
    }
    let mut fetch =
        |query| super::read_page_with_limit(client, identity, session, query, 1, None, 1);
    read_observation_with(post_id, &mut fetch).await
}

async fn read_observation_with<F, R>(
    post_id: u64,
    fetch: &mut F,
) -> Result<super::PostObservation, AppError>
where
    F: FnMut(super::Query) -> R,
    R: Future<Output = Result<super::Page, AppError>>,
{
    let found = super::verify_post_read(post_id, fetch).await?;
    if found.outcome != super::PostOutcome::NoVoteEvidence || found.score.is_some() {
        return Ok(found);
    }
    // 缺项不直接归零：补发单条 -vote:{username} 反查，确认目标确未评分且无矛盾投票映射。
    let unvoted = fetch(super::Query::UnvotedPost { id: post_id }).await?;
    if unvoted.ids != [post_id] || !unvoted.votes.is_empty() {
        return Err(AppError::new(
            "collection_unvoted_unverified",
            "未评分核验不一致，不能推断评分0；请重新读取",
        ));
    }
    Ok(super::PostObservation {
        outcome: super::PostOutcome::UnvotedConfirmed,
        score: Some(0),
    })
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
    if identity.site == Site::Konachan {
        return Err(AppError::new(
            "webpage_retired",
            "Konachan评分已迁移至统一Electron的同Session API入口",
        ));
    }
    submit_with(client, identity, session, write, |request| async {
        let mut response = crate::providers::execute_account_request(client, request)
            .await
            .map_err(|_| AppError::network())?;
        crate::providers::check_challenge(response.headers())?;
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
    .await
}

#[cfg(test)]
mod state_tests {
    use super::*;
    use std::future::ready;

    fn page(query: super::super::Query, score: Option<i32>) -> super::super::Page {
        use super::super::Query;
        use std::collections::BTreeMap;
        let (ids, votes) = match (query, score) {
            (Query::Post { id: 42 }, Some(0)) => (vec![42], BTreeMap::new()),
            (Query::Post { id: 42 }, Some(s)) => (vec![42], BTreeMap::from([(42, s)])),
            (Query::Post { id: 42 }, None) => (vec![], BTreeMap::new()),
            (Query::UnvotedPost { id: 42 }, Some(0)) => (vec![42], BTreeMap::new()),
            (Query::UnvotedPost { id: 42 }, _) => (vec![], BTreeMap::new()),
            _ => panic!("只允许当前图片单图及未评分查询"),
        };
        super::super::Page {
            ids,
            votes,
            posts: vec![],
        }
    }

    #[tokio::test]
    async fn scored_post_takes_one_request_and_unvoted_takes_two_requests() {
        for (score, expected_calls) in [
            (Some(3), 1),
            (Some(2), 1),
            (Some(1), 1),
            (Some(0), 2),
            (None, 1),
        ] {
            let mut calls = 0;
            let found = read_observation_with(42, &mut |query| {
                calls += 1;
                ready(Ok(page(query, score)))
            })
            .await
            .unwrap();
            assert_eq!(found.score, score);
            assert_eq!(calls, expected_calls);
        }
    }

    #[tokio::test]
    async fn missing_mapping_never_becomes_zero_when_unvoted_check_disagrees_or_fails() {
        for failure in ["empty", "mapped", "network", "credentials_rejected"] {
            let mut calls = 0;
            let error = read_observation_with(42, &mut |query| {
                calls += 1;
                ready(if calls == 1 {
                    Ok(page(query, Some(0)))
                } else {
                    match failure {
                        "empty" => Ok(page(query, Some(3))),
                        "mapped" => {
                            let mut p = page(query, Some(0));
                            p.votes.insert(42, 2);
                            Ok(p)
                        }
                        "network" => Err(AppError::network()),
                        _ => Err(AppError::new("credentials_rejected", "合成拒绝")),
                    }
                })
            })
            .await
            .unwrap_err();
            assert_eq!(calls, 2);
            assert_eq!(
                error.code,
                match failure {
                    "network" => "network",
                    "credentials_rejected" => "credentials_rejected",
                    _ => "collection_unvoted_unverified",
                }
            );
        }
    }
}
