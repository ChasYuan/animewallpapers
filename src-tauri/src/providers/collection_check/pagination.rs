//! 只读收藏分页契约检查。三页独立窗口不扩大生产镜像，不签发写入或镜像许可。
use super::{ApiSession, Page, PageWindow, Query, contract, read_response};
use crate::{core::AppError, providers::identity::CheckReport};
use reqwest::Client;
use serde::Serialize;
use std::{collections::BTreeSet, future::Future};

const PAGE_LIMIT: u32 = 24;
const PAGE_COUNT: u32 = 3;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationReport {
    pub query_kind: &'static str,
    pub page_sizes: Vec<usize>,
    pub sampled_posts: usize,
    pub scores_observed: Vec<i32>,
    pub unmapped_posts: usize,
    pub reached_short_page: bool,
    pub first_page_rechecked: bool,
}

pub(in crate::providers) async fn probe_favorite_pages(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    anchor: u64,
) -> Result<PaginationReport, AppError> {
    probe_with(anchor, |query, page, previous| async move {
        let limit = if query == Query::Score(3) {
            PAGE_LIMIT
        } else {
            3
        };
        let request = if query == Query::Score(3) {
            session.request_for_window(
                client,
                identity,
                query,
                page,
                limit,
                PageWindow::FavoriteProbe,
            )?
        } else {
            session.request_with_limit(client, identity, query, page, limit)?
        };
        read_response(client, request, previous, query, limit).await
    })
    .await
}

async fn probe_with<F, R>(anchor: u64, mut fetch: F) -> Result<PaginationReport, AppError>
where
    F: FnMut(Query, u32, Option<u64>) -> R,
    R: Future<Output = Result<Page, AppError>>,
{
    if !(1..=9_007_199_254_740_991).contains(&anchor) {
        return Err(contract());
    }
    let mut sizes = Vec::new();
    let mut previous = None;
    let mut first = None;
    let mut scores = BTreeSet::new();
    let mut unmapped = 0;
    let mut short = false;
    let anchor_query = Query::Anchor {
        id: anchor,
        score: 3,
    };
    for page in 1..=PAGE_COUNT {
        let found = fetch(Query::Score(3), page, previous).await?;
        if found.votes.len() != found.ids.len()
            || found.ids.iter().any(|id| found.votes.get(id) != Some(&3))
            || found.ids.len() > PAGE_LIMIT as usize
            || found.posts.len() != found.ids.len()
            || found.ids.windows(2).any(|pair| pair[0] <= pair[1])
            || previous.is_some_and(|last| found.ids.first().is_some_and(|id| *id >= last))
        {
            return Err(contract());
        }
        // 每页后确认原会话锚点；空收藏页也不能用公开响应代替认证。
        fetch(anchor_query, 1, None).await?;
        sizes.push(found.ids.len());
        unmapped += found
            .ids
            .iter()
            .filter(|id| !found.votes.contains_key(id))
            .count();
        scores.extend(found.votes.values().copied());
        previous = found.ids.last().copied();
        short = found.ids.len() < PAGE_LIMIT as usize;
        if first.is_none() {
            first = Some((found.ids, found.votes));
        }
        if short {
            break;
        }
    }
    // 动态页不能拼接成稳定快照。首批ID或评分变化时整次检查失败，不自动重试。
    let checked = fetch(Query::Score(3), 1, None).await?;
    if first != Some((checked.ids, checked.votes)) {
        return Err(AppError::new(
            "collection_changed",
            "读取期间收藏边界或评分发生变化，请明确重新检查",
        ));
    }
    fetch(anchor_query, 1, None).await?;
    Ok(PaginationReport {
        query_kind: "score3",
        sampled_posts: sizes.iter().sum(),
        page_sizes: sizes,
        scores_observed: scores.into_iter().collect(),
        unmapped_posts: unmapped,
        reached_short_page: short,
        first_page_rechecked: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{ContentRating, Site},
        storage::ViewedPost,
    };
    use std::{collections::BTreeMap, future::ready};

    #[test]
    fn third_page_permission_is_only_for_fixed_favorites_probe_not_mirror_or_arbitrary_queries() {
        let identity = CheckReport {
            site: Site::Yandere,
            remote_user_id: 7,
            username: "synthetic_user".into(),
            application_login: true,
        };
        let url = super::super::list_url_for_window(
            &identity,
            Query::Score(3),
            3,
            24,
            PageWindow::FavoriteProbe,
        )
        .unwrap();
        assert_eq!(url.host_str(), Some("yande.re"));
        assert_eq!(url.path(), "/post.json");
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "page" && value == "3")
        );
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "tags" && value == "vote:3:synthetic_user order:id_desc")
        );
        assert!(!url.as_str().contains("password"));
        for (query, number, limit, window) in [
            (Query::Score(3), 3, 24, PageWindow::Existing),
            (Query::Score(3), 4, 24, PageWindow::FavoriteProbe),
            (Query::Score(3), 3, 48, PageWindow::FavoriteProbe),
            (Query::Favorites, 3, 24, PageWindow::FavoriteProbe),
            (Query::Post { id: 42 }, 1, 24, PageWindow::FavoriteProbe),
            (Query::Favorites, 3, 24, PageWindow::MirrorContinuation),
            (Query::Score(2), 3, 24, PageWindow::MirrorContinuation),
            (Query::Score(3), 1001, 24, PageWindow::MirrorContinuation),
            (Query::Score(3), 3, 48, PageWindow::MirrorContinuation),
        ] {
            assert!(
                super::super::list_url_for_window(&identity, query, number, limit, window).is_err()
            );
        }
        for page in [3, 1000] {
            let url = super::super::list_url_for_window(
                &identity,
                Query::Score(3),
                page,
                24,
                PageWindow::MirrorContinuation,
            )
            .unwrap();
            assert!(url.query_pairs().any(
                |(key, value)| key == "tags" && value == "vote:3:synthetic_user order:id_desc"
            ));
        }
    }

    fn page(first: u64, count: usize, score: Option<i32>) -> Page {
        let ids: Vec<_> = (0..count).map(|index| first - index as u64).collect();
        Page {
            votes: ids
                .iter()
                .filter_map(|id| score.map(|score| (*id, score)))
                .collect(),
            posts: ids
                .iter()
                .map(|id| ViewedPost {
                    site: Site::Yandere,
                    post_id: *id,
                    width: 10,
                    height: 10,
                    uploader: "synthetic".into(),
                    content_rating: ContentRating::Safe,
                    aggregate_score: 0,
                    tags: vec![],
                })
                .collect(),
            ids,
        }
    }
    fn response(query: Query, number: u32) -> Page {
        match query {
            Query::Score(3) => page(1000 - (number as u64 - 1) * 24, 24, Some(3)),
            Query::Anchor { id, .. } => page(id, 1, Some(3)),
            _ => unreachable!(),
        }
    }

    #[tokio::test]
    async fn favorite_probe_is_three_pages_sequential_with_anchor_and_first_page_recheck() {
        let mut calls = Vec::new();
        let report = probe_with(9000, |query, number, previous| {
            calls.push((query, number, previous));
            ready(Ok(response(query, number)))
        })
        .await
        .unwrap();
        assert_eq!(report.page_sizes, [24, 24, 24]);
        assert_eq!(report.sampled_posts, 72);
        assert_eq!(report.scores_observed, [3]);
        assert_eq!(report.unmapped_posts, 0);
        assert!(report.first_page_rechecked && !report.reached_short_page);
        assert_eq!(calls.len(), 8);
        assert_eq!(calls[0], (Query::Score(3), 1, None));
        assert_eq!(calls[2], (Query::Score(3), 2, Some(977)));
        assert_eq!(calls[4], (Query::Score(3), 3, Some(953)));
        assert_eq!(calls[6], (Query::Score(3), 1, None));
        assert!(
            calls
                .iter()
                .enumerate()
                .filter(|(index, _)| index % 2 == 1)
                .all(|(_, (query, _, _))| *query == Query::Anchor { id: 9000, score: 3 })
        );
    }

    #[tokio::test]
    async fn short_or_empty_favorites_still_reconfirm_session_and_never_invent_zero_votes() {
        for count in [0, 2] {
            let mut calls = 0;
            let report = probe_with(9000, |query, number, _| {
                calls += 1;
                ready(Ok(if query == Query::Score(3) {
                    page(1000, count, Some(3))
                } else {
                    response(query, number)
                }))
            })
            .await
            .unwrap();
            assert_eq!(report.page_sizes, [count]);
            assert_eq!(report.sampled_posts, count);
            assert_eq!(report.unmapped_posts, 0);
            assert_eq!(
                report.scores_observed,
                if count == 0 { vec![] } else { vec![3] }
            );
            assert!(report.reached_short_page && report.first_page_rechecked);
            assert_eq!(calls, 4);
        }
    }

    #[tokio::test]
    async fn lower_or_absent_scores_cannot_confirm_score_three_query() {
        let error = probe_with(9000, |query, number, _| {
            let mut found = response(query, number);
            if query == Query::Score(3) && number == 2 {
                found.votes.insert(976, 2);
                found.votes.remove(&975);
            }
            ready(Ok(found))
        })
        .await
        .unwrap_err();
        assert_eq!(error.code, "collection_contract");
    }

    #[tokio::test]
    async fn changed_first_page_or_each_failed_step_is_not_a_partial_success() {
        let mut calls = 0;
        let error = probe_with(9000, |query, number, _| {
            calls += 1;
            let mut found = response(query, number);
            if calls == 7 {
                found.votes = BTreeMap::new();
            }
            ready(Ok(found))
        })
        .await
        .unwrap_err();
        assert_eq!(error.code, "collection_changed");
        assert_eq!(calls, 7);
        for failure in 1..=8 {
            let mut calls = 0;
            assert!(
                probe_with(9000, |query, number, _| {
                    calls += 1;
                    ready(if calls == failure {
                        Err(AppError::network())
                    } else {
                        Ok(response(query, number))
                    })
                })
                .await
                .is_err()
            );
            assert_eq!(calls, failure);
        }
    }

    #[tokio::test]
    async fn overlap_or_oversized_probe_page_is_rejected_without_next_read() {
        for oversized in [false, true] {
            let mut calls = 0;
            let error = probe_with(9000, |query, number, _| {
                calls += 1;
                ready(Ok(if query == Query::Score(3) && number == 2 {
                    page(
                        if oversized { 976 } else { 977 },
                        if oversized { 25 } else { 24 },
                        Some(3),
                    )
                } else {
                    response(query, number)
                }))
            })
            .await
            .unwrap_err();
            assert_eq!(error.code, "collection_contract");
            assert_eq!(calls, 3);
        }
    }
}
