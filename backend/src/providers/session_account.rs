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
    let Some(canonical_name) = raw.name.filter(|returned| {
        !returned.is_empty() && returned.len() <= 128 && returned.eq_ignore_ascii_case(name)
    }) else {
        return Err(AppError::new("identity_unverified", "未能确认稳定账号身份"));
    };
    if !raw.success
        || raw.response != "success"
        || raw.exists != Some(true)
        || !raw
            .id
            .is_some_and(|id| id > 0 && id <= 9_007_199_254_740_991)
    {
        return Err(AppError::new("identity_unverified", "未能确认稳定账号身份"));
    }
    Ok(CheckReport {
        site: Site::Konachan,
        remote_user_id: raw.id.ok_or_else(AppError::contract)?,
        username: canonical_name,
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
    collection_check::validate_page(
        Page {
            ids,
            votes: Default::default(),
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
pub(super) async fn read_post(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
    id: u64,
) -> Result<PostObservation, AppError> {
    source.verify_session_binding(identity)?;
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
    // 四个互斥分桶均未命中时，补查单图本身以区分删图／不可见与筛选失效。
    if matches.iter().all(|value| !*value) {
        let initial = page(source, identity, Query::Post { id }, 1, None, 1).await?;
        if initial.ids.is_empty() {
            source.verify_session_binding(identity)?;
            return Ok(PostObservation {
                outcome: PostOutcome::PostUnavailable,
                score: None,
            });
        }
    }
    let score = unique_score(matches)?;
    source.verify_session_binding(identity)?;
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
