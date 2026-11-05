//! 带评分3正反对照的未评分查询观测；不将无映射归一为0，不创建镜像或写回许可。
use super::{ApiSession, Page, Query, contract, read_page_with_limit};
use crate::{core::AppError, providers::identity::CheckReport};
use reqwest::Client;
use serde::Serialize;
use std::future::Future;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnvotedReport {
    pub query_kind: &'static str,
    pub target_matched: bool,
    pub scored_control_excluded: bool,
    pub target_rechecked: bool,
    pub session_reconfirmed: bool,
}

pub(in crate::providers) async fn probe_unvoted(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    anchor: u64,
    post_id: u64,
) -> Result<UnvotedReport, AppError> {
    probe_with(anchor, post_id, |query| {
        read_page_with_limit(client, identity, session, query, 1, None, 1)
    })
    .await
}

async fn probe_with<F, R>(
    anchor: u64,
    post_id: u64,
    mut fetch: F,
) -> Result<UnvotedReport, AppError>
where
    F: FnMut(Query) -> R,
    R: Future<Output = Result<Page, AppError>>,
{
    probe_reads(anchor, post_id, &mut fetch, false).await
}

pub(super) async fn probe_reads<F, R>(
    anchor: u64,
    post_id: u64,
    fetch: &mut F,
    parallel: bool,
) -> Result<UnvotedReport, AppError>
where
    F: FnMut(Query) -> R,
    R: Future<Output = Result<Page, AppError>>,
{
    if !(1..=9_007_199_254_740_991).contains(&anchor)
        || !(1..=9_007_199_254_740_991).contains(&post_id)
    {
        return Err(contract());
    }
    if anchor == post_id {
        return Err(unverified());
    }
    // 两轮均复核目标的可见性／无映射、未评分查询、被排除的评分3对照及有效会话。
    // 任一步失败立即停止；全部通过也仅返回观测，不签发评分0或取消收藏权威。
    for _ in 0..2 {
        let target_query = Query::Post { id: post_id };
        let matched_query = Query::UnvotedPost { id: post_id };
        let excluded_query = Query::UnvotedPost { id: anchor };
        let anchor_query = Query::Anchor {
            id: anchor,
            score: 3,
        };
        let batch = if parallel {
            Some(tokio::try_join!(
                fetch(target_query),
                fetch(matched_query),
                fetch(excluded_query),
                fetch(anchor_query),
            )?)
        } else {
            None
        };
        let (target, matched, excluded, confirmed) = match batch {
            Some(pages) => pages,
            None => {
                // 诊断入口保留逐步停止的原行为。
                let target = fetch(target_query).await?;
                validate_target(&target, post_id)?;
                let matched = fetch(matched_query).await?;
                validate_target(&matched, post_id)?;
                let excluded = fetch(excluded_query).await?;
                if !excluded.ids.is_empty() || !excluded.votes.is_empty() {
                    return Err(unverified());
                }
                let confirmed = fetch(anchor_query).await?;
                (target, matched, excluded, confirmed)
            }
        };
        if target.ids != [post_id] || !target.votes.is_empty() {
            return Err(unverified());
        }
        if matched.ids != [post_id] || !matched.votes.is_empty() {
            return Err(unverified());
        }
        if !excluded.ids.is_empty() || !excluded.votes.is_empty() {
            return Err(unverified());
        }
        if confirmed.ids != [anchor]
            || confirmed.votes.len() != 1
            || confirmed.votes.get(&anchor) != Some(&3)
        {
            return Err(unverified());
        }
    }
    Ok(UnvotedReport {
        query_kind: "unvotedPost",
        target_matched: true,
        scored_control_excluded: true,
        target_rechecked: true,
        session_reconfirmed: true,
    })
}

fn validate_target(page: &Page, post_id: u64) -> Result<(), AppError> {
    if page.ids != [post_id] || !page.votes.is_empty() {
        return Err(unverified());
    }
    Ok(())
}

fn unverified() -> AppError {
    AppError::new(
        "collection_unvoted_unverified",
        "目标、未评分查询与评分3对照不一致，不能确认未评分语义；已有镜像保留",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, future::ready};

    fn response(query: Query) -> Page {
        let (ids, votes) = match query {
            Query::Post { id: 42 } | Query::UnvotedPost { id: 42 } => (vec![42], BTreeMap::new()),
            Query::UnvotedPost { id: 99 } => (vec![], BTreeMap::new()),
            Query::Anchor { id: 99, score: 3 } => (vec![99], BTreeMap::from([(99, 3)])),
            _ => panic!("只允许固定目标和原评分3对照"),
        };
        Page {
            ids,
            votes,
            posts: vec![],
        }
    }

    #[tokio::test]
    async fn unvoted_probe_has_two_exact_target_and_scored_control_rounds() {
        let mut calls = Vec::new();
        let report = probe_with(99, 42, |query| {
            calls.push(query);
            ready(Ok(response(query)))
        })
        .await
        .unwrap();
        assert_eq!(
            calls,
            [
                Query::Post { id: 42 },
                Query::UnvotedPost { id: 42 },
                Query::UnvotedPost { id: 99 },
                Query::Anchor { id: 99, score: 3 }
            ]
            .repeat(2)
        );
        assert_eq!(report.query_kind, "unvotedPost");
        assert!(
            report.target_matched
                && report.scored_control_excluded
                && report.target_rechecked
                && report.session_reconfirmed
        );
    }

    #[tokio::test]
    async fn each_failed_or_changed_read_stops_without_partial_success_or_automatic_retry() {
        for fail_at in 1..=8 {
            for failure in ["changed", "network", "credentials_rejected"] {
                let mut calls = 0;
                let error = probe_with(99, 42, |query| {
                    calls += 1;
                    let mut found = response(query);
                    ready(if calls != fail_at {
                        Ok(found)
                    } else {
                        match failure {
                            "changed" => {
                                if found.ids.is_empty() {
                                    found.ids.push(99)
                                } else {
                                    found.ids.clear()
                                }
                                Ok(found)
                            }
                            "network" => Err(AppError::network()),
                            _ => Err(AppError::new("credentials_rejected", "合成拒绝")),
                        }
                    })
                })
                .await
                .unwrap_err();
                assert_eq!(calls, fail_at);
                assert_eq!(
                    error.code,
                    if failure == "changed" {
                        "collection_unvoted_unverified"
                    } else {
                        failure
                    }
                );
            }
        }
    }

    #[tokio::test]
    async fn ignored_filter_mapped_target_or_invalid_anchor_cannot_prove_zero() {
        for fail_at in [1, 2, 4, 5, 6, 8] {
            let mut calls = 0;
            let error = probe_with(99, 42, |query| {
                calls += 1;
                let mut found = response(query);
                if calls == fail_at {
                    found.votes.insert(if calls % 4 == 0 { 99 } else { 42 }, 2);
                }
                ready(Ok(found))
            })
            .await
            .unwrap_err();
            assert_eq!(error.code, "collection_unvoted_unverified");
            assert_eq!(calls, fail_at);
        }
        for (anchor, target) in [(0, 42), (99, 0), (u64::MAX, 42), (99, u64::MAX), (99, 99)] {
            assert!(
                probe_with(anchor, target, |_| async {
                    panic!("无效目标不得请求源站")
                })
                .await
                .is_err()
            );
        }
    }
}
