//! 同Session账号API适配；复用既有账号协调、分页及个人评分证据。
use super::{
    collection_check::{self, Page, PostObservation, PostOutcome, Query},
    identity::CheckReport,
    webpage_account::AccountWebpage,
};
use crate::core::{AppError, Site};
use serde::Deserialize;

pub(crate) fn identity(body: &[u8], name: &str) -> Result<CheckReport, AppError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Raw {
        success: bool,
        response: String,
        exists: Option<bool>,
        id: Option<u64>,
        name: Option<String>,
    }
    if body.len() > 16384 {
        return Err(AppError::contract());
    }
    let raw: Raw = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    if !raw.success && raw.response == "credentials_rejected" {
        return Err(AppError::new("credentials_rejected", "源站拒绝账号或密码"));
    }
    if !raw.success
        || raw.response != "success"
        || raw.exists != Some(true)
        || !raw
            .id
            .is_some_and(|id| id > 0 && id <= 9_007_199_254_740_991)
        || raw.name.as_deref() != Some(name)
    {
        return Err(AppError::new("identity_unverified", "未能确认稳定账号身份"));
    }
    Ok(CheckReport {
        site: Site::Konachan,
        remote_user_id: raw.id.ok_or_else(AppError::contract)?,
        username: name.into(),
        application_login: true,
    })
}
fn url(
    identity: &CheckReport,
    query: Query,
    page: u32,
    limit: u32,
) -> Result<reqwest::Url, AppError> {
    let mut target = super::webpage_account::query_url(identity, query, page, limit)?;
    target.set_path("/post.json");
    target
        .query_pairs_mut()
        .append_pair("api_version", "2")
        .append_pair("include_tags", "1");
    Ok(target)
}
// 来源账号固定为已验证身份；不请求或解释浏览器Cookie账号的votes映射。
fn parse_named(
    body: &[u8],
    page: u32,
    previous: Option<u64>,
    limit: u32,
    query: Query,
) -> Result<Page, AppError> {
    if body.len() > 256 * 1024 {
        return Err(AppError::contract());
    }
    let spec = crate::core::SearchSpec::new(Site::Konachan, crate::core::Rating::All, page, limit);
    let parsed = super::parse_session_typed_metadata(body, &spec)?;
    let ids = parsed
        .iter()
        .map(|post| post.post.post_id)
        .collect::<Vec<_>>();
    let votes = if let Query::Score(score) = query {
        ids.iter().map(|id| (*id, score)).collect()
    } else {
        Default::default()
    };
    collection_check::validate_page(
        Page {
            ids,
            votes,
            posts: parsed.into_iter().map(|post| post.post.into()).collect(),
        },
        previous,
        query,
        limit,
    )
}
async fn page(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
    query: Query,
    number: u32,
    previous: Option<u64>,
    limit: u32,
) -> Result<Page, AppError> {
    let body = source
        .read(identity.site, url(identity, query, number, limit)?)
        .await?;
    // 单图的评分过滤由四个互斥查询共同证明；解析先只检查精确ID和完整元数据。
    let parsed_query = match query {
        Query::Anchor { id, .. } | Query::UnvotedPost { id } => Query::Post { id },
        _ => query,
    };
    tokio::task::spawn_blocking(move || parse_named(&body, number, previous, limit, parsed_query))
        .await
        .map_err(|_| AppError::contract())?
}
fn unique_score(matches: [bool; 4]) -> Result<i32, AppError> {
    if matches.iter().filter(|value| **value).count() != 1 {
        return Err(AppError::new(
            "collection_session_unverified",
            "个人评分查询缺项或互相矛盾，不能推断未评分",
        ));
    }
    matches
        .iter()
        .position(|value| *value)
        .map(|score| score as i32)
        .ok_or_else(AppError::contract)
}
pub(super) async fn read_page(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
    number: u32,
    previous: Option<u64>,
    limit: u32,
) -> Result<Page, AppError> {
    source.reconfirm_session(identity).await?;
    // K官方cheatsheet将vote:3:username定义为该账号收藏；不套用另一站的Cookie评分映射。
    let found = page(source, identity, Query::Score(3), number, previous, limit).await?;
    source.reconfirm_session(identity).await?;
    Ok(found)
}
pub(super) async fn read_post(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
    id: u64,
) -> Result<PostObservation, AppError> {
    source.reconfirm_session(identity).await?;
    let initial = page(source, identity, Query::Post { id }, 1, None, 1).await?;
    if initial.ids.is_empty() {
        return Ok(PostObservation {
            outcome: PostOutcome::PostUnavailable,
            score: None,
        });
    }
    let mut matches = [false; 4];
    for (index, matched) in matches.iter_mut().enumerate() {
        let query = if index == 0 {
            Query::UnvotedPost { id }
        } else {
            Query::Anchor {
                id,
                score: index as i32,
            }
        };
        *matched = page(source, identity, query, 1, None, 1).await?.ids == [id];
    }
    let score = unique_score(matches)?;
    let query = if score == 0 {
        Query::UnvotedPost { id }
    } else {
        Query::Anchor { id, score }
    };
    if page(source, identity, query, 1, None, 1).await?.ids != [id] {
        return Err(AppError::new(
            "collection_changed",
            "个人评分在读取期间发生变化",
        ));
    }
    source.reconfirm_session(identity).await?;
    Ok(PostObservation {
        outcome: match score {
            0 => PostOutcome::UnvotedConfirmed,
            3 => PostOutcome::HighestScoreConfirmed,
            _ => PostOutcome::LowerScoreObserved,
        },
        score: Some(score),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_identity_requires_explicit_success_and_never_accepts_auth_material() {
        let good = serde_json::json!({"success":true,"response":"success","exists":true,"id":7,"name":"fixture"});
        let parse =
            |value: &serde_json::Value| identity(&serde_json::to_vec(value).unwrap(), "fixture");
        assert_eq!(parse(&good).unwrap().remote_user_id, 7);
        for (key, value) in [
            ("id", serde_json::json!(0)),
            ("name", serde_json::json!("other")),
            ("success", serde_json::json!(false)),
            ("pass_hash", serde_json::json!("synthetic")),
        ] {
            let mut changed = good.clone();
            changed[key] = value;
            assert!(parse(&changed).is_err());
        }
        assert_eq!(
            identity(
                br#"{"success":false,"response":"credentials_rejected"}"#,
                "fixture"
            )
            .unwrap_err()
            .code,
            "credentials_rejected"
        );
    }
    #[test]
    fn zero_requires_unique_inverse_query_and_absence_of_all_positive_scores() {
        for expected in 0..4 {
            let mut matches = [false; 4];
            matches[expected] = true;
            assert_eq!(unique_score(matches).unwrap(), expected as i32);
        }
        assert!(unique_score([false; 4]).is_err());
        assert!(unique_score([true, true, false, false]).is_err());
        assert!(unique_score([false, true, true, false]).is_err());
    }
}
