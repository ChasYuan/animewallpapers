//! 同Session API账号传输，复用稳定身份、分页与个人评分核验。
use crate::{
    core::{AppError, Site},
    providers::{
        collection_check::{self, Page, Query},
        identity::CheckReport,
    },
};
use reqwest::Url;
use std::{future::Future, pin::Pin};
pub(crate) trait AccountWebpage: Sync {
    fn session_api(&self, _site: Site) -> bool {
        false
    }
    fn session_votes(&self, _site: Site) -> bool {
        false
    }
    fn submit_session_vote<'a>(
        &'a self,
        identity: &'a CheckReport,
        generation: u64,
        post_id: u64,
        base_vote: i32,
        target_vote: i32,
    ) -> Pin<Box<dyn Future<Output = Result<(), AppError>> + Send + 'a>> {
        let _ = (identity, generation, post_id, base_vote, target_vote);
        Box::pin(async { Err(AppError::new("vote_unverified", "会话API写回未开放")) })
    }
    fn reconfirm_session<'a>(
        &'a self,
        _identity: &'a CheckReport,
    ) -> Pin<Box<dyn Future<Output = Result<(), AppError>> + Send + 'a>> {
        Box::pin(async { Err(AppError::new("identity_unverified", "会话身份未核验")) })
    }
    fn read(
        &self,
        site: Site,
        target: Url,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, AppError>> + Send + '_>>;
}
fn contract() -> AppError {
    AppError::new("collection_contract", "账号API的个人评分或分页未通过校验")
}
pub(super) fn query_url(
    identity: &CheckReport,
    query: Query,
    page: u32,
    limit: u32,
) -> Result<Url, AppError> {
    if !(1..=9_007_199_254_740_991).contains(&identity.remote_user_id)
        || identity.username.is_empty()
        || identity.username.len() > 128
        || identity
            .username
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ":\"\\".contains(c))
        || !(1..=crate::storage::mirror::MAX_SCAN_PAGES).contains(&page)
        || !(1..=48).contains(&limit)
        || (matches!(
            query,
            Query::Post { .. } | Query::UnvotedPost { .. } | Query::Anchor { .. }
        ) && page != 1)
        || (matches!(query, Query::Post { .. } | Query::UnvotedPost { .. }) && limit != 1)
    {
        return Err(contract());
    }
    let mut url = Url::parse(&format!("{}/post.json", identity.site.origin())).expect("固定源站");
    url.query_pairs_mut()
        .append_pair("limit", &limit.to_string())
        .append_pair("page", &page.to_string())
        .append_pair("tags", &query.tags(&identity.username.to_lowercase())?);
    Ok(url)
}

pub(super) async fn reconfirm(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
) -> Result<(), AppError> {
    if !source.session_api(identity.site) {
        return Err(AppError::contract());
    }
    source.reconfirm_session(identity).await
}
pub(super) async fn read_page(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
    page: u32,
    previous: Option<u64>,
    limit: u32,
) -> Result<Page, AppError> {
    if !source.session_api(identity.site) {
        return Err(AppError::contract());
    }
    super::session_account::read_page(source, identity, page, previous, limit).await
}
pub(super) async fn read_post(
    source: &dyn AccountWebpage,
    identity: &CheckReport,
    post_id: u64,
) -> Result<collection_check::PostObservation, AppError> {
    if !source.session_api(identity.site) {
        return Err(AppError::contract());
    }
    super::session_account::read_post(source, identity, post_id).await
}
