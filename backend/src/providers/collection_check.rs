//! 共享有界只读校验；检查模式不创建登录或镜像，账号读取由account_read接入协调器。
use super::identity::{CheckReport, Secret};
use crate::core::{AppError, Rating, SearchSpec, Site};
use reqwest::{Client, Url};
use serde::{
    Deserialize, Serialize,
    de::{Error, MapAccess, Visitor},
};
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
    future::Future,
};
use zeroize::Zeroizing;
mod pagination;
mod unvoted;
pub(super) mod vote;
// 写入部署及授权尚未验收；候选适配器只参与离线契约／协调器测试。
#[cfg(test)]
mod vote_candidate;
pub(crate) use pagination::PaginationReport;
pub(super) use pagination::probe_favorite_pages;
pub(crate) use unvoted::UnvotedReport;
pub(super) use unvoted::probe_unvoted;

#[derive(Clone, Copy)]
enum PageWindow {
    Existing,
    FavoriteProbe,
    MirrorContinuation,
}

const LIMIT: u32 = 3;
const MAX_BODY: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Query {
    Score(i32),
    Favorites,
    Anchor { id: u64, score: i32 },
    Post { id: u64 },
    UnvotedPost { id: u64 },
}
impl Query {
    pub(super) fn tags(self, username: &str) -> Result<String, AppError> {
        match self {
            Self::Score(score) if (1..=3).contains(&score) => {
                Ok(format!("vote:{score}:{username} order:id_desc"))
            }
            Self::Favorites => Ok(format!("fav:{username} order:id_desc")),
            Self::Post { id } if (1..=9_007_199_254_740_991).contains(&id) => {
                Ok(format!("id:{id} order:id_desc"))
            }
            Self::UnvotedPost { id } if (1..=9_007_199_254_740_991).contains(&id) => {
                Ok(format!("id:{id} -vote:{username} order:id_desc"))
            }
            Self::Anchor { id, score }
                if id > 0 && id <= 9_007_199_254_740_991 && (1..=3).contains(&score) =>
            {
                Ok(format!("id:{id} vote:{score}:{username} order:id_desc"))
            }
            _ => Err(contract()),
        }
    }
}

// 无Serialize／Clone，Debug脱敏；只由已确认身份响应构造，不接收IPC认证材料。
pub(super) struct ApiSession {
    account_id: u64,
    login: String,
    hash: Secret,
}
impl fmt::Debug for ApiSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ApiSession([redacted])")
    }
}
impl ApiSession {
    pub(super) fn new(identity: &CheckReport, hash: Secret) -> Self {
        Self {
            account_id: identity.remote_user_id,
            login: identity.username.clone(),
            hash,
        }
    }
    #[cfg(test)]
    fn request(
        &self,
        client: &Client,
        identity: &CheckReport,
        query: Query,
        page: u32,
    ) -> Result<reqwest::Request, AppError> {
        self.request_with_limit(client, identity, query, page, LIMIT)
    }
    fn request_with_limit(
        &self,
        client: &Client,
        identity: &CheckReport,
        query: Query,
        page: u32,
        limit: u32,
    ) -> Result<reqwest::Request, AppError> {
        self.request_for_window(client, identity, query, page, limit, PageWindow::Existing)
    }
    fn request_for_window(
        &self,
        client: &Client,
        identity: &CheckReport,
        query: Query,
        page: u32,
        limit: u32,
        window: PageWindow,
    ) -> Result<reqwest::Request, AppError> {
        if self.account_id != identity.remote_user_id
            || self.login != identity.username
            || self.hash.0.len() != 40
            || !self.hash.0.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(contract());
        }
        // 部署已匿名验证GET表单正文可解析。认证参数只在正文中，不进入URL或Cookie。
        client
            .get(list_url_for_window(identity, query, page, limit, window)?)
            .header(reqwest::header::ACCEPT, "application/json")
            .header(reqwest::header::CACHE_CONTROL, "no-store")
            .form(&[
                ("login", self.login.as_str()),
                ("password_hash", self.hash.0.as_str()),
            ])
            .build()
            .map_err(|_| AppError::network())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionReport {
    pub identity: CheckReport,
    pub page_sizes: Vec<usize>,
    pub sampled_posts: usize,
    pub sample_post_ids: Vec<u64>,
    pub session_votes_confirmed: bool,
    pub pagination_observed: bool,
    pub reached_short_page: bool,
    pub semantics: Option<SemanticsReport>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticsReport {
    pub favorite_page_sizes: Vec<usize>,
    pub favorite_sample_matches: Option<bool>,
    // 下标0为没有个人评分证据，1／2／3分别是实际读到的评分。
    pub favorite_score_counts: [usize; 4],
    pub lower_score_samples: [usize; 2],
    pub session_reconfirmed: bool,
}

pub(super) struct Votes(pub(super) BTreeMap<u64, i32>);
impl<'de> Deserialize<'de> for Votes {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct VotesVisitor;
        impl<'de> Visitor<'de> for VotesVisitor {
            type Value = Votes;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("无重复且有界的个人评分映射")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut votes = BTreeMap::new();
                while let Some((key, score)) = map.next_entry::<String, i32>()? {
                    let id: u64 = key.parse().map_err(|_| M::Error::custom("无效图片ID"))?;
                    if id == 0
                        || id.to_string() != key
                        || votes.len() >= 48
                        || votes.insert(id, score).is_some()
                    {
                        return Err(M::Error::custom("无效个人评分映射"));
                    }
                }
                Ok(Votes(votes))
            }
        }
        deserializer.deserialize_map(VotesVisitor)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPage {
    posts: Vec<super::RawPost>,
    tags: super::tag_types::TagTypes,
    votes: Votes,
}

fn contract() -> AppError {
    AppError::new(
        "collection_contract",
        "收藏响应的结构、个人评分或分页不符合只读检查契约",
    )
}

#[cfg(test)]
fn list_url(identity: &CheckReport, query: Query, page: u32) -> Result<Url, AppError> {
    list_url_with_limit(identity, query, page, LIMIT)
}
#[cfg(test)]
fn list_url_with_limit(
    identity: &CheckReport,
    query: Query,
    page: u32,
    limit: u32,
) -> Result<Url, AppError> {
    list_url_for_window(identity, query, page, limit, PageWindow::Existing)
}
fn list_url_for_window(
    identity: &CheckReport,
    query: Query,
    page: u32,
    limit: u32,
    window: PageWindow,
) -> Result<Url, AppError> {
    let max_page = match window {
        PageWindow::Existing => 2,
        PageWindow::FavoriteProbe if query == Query::Score(3) && limit == 24 => 3,
        PageWindow::FavoriteProbe => return Err(contract()),
        PageWindow::MirrorContinuation if query == Query::Score(3) && limit == 24 => {
            crate::storage::mirror::MAX_SCAN_PAGES
        }
        PageWindow::MirrorContinuation => return Err(contract()),
    };
    if identity.site != Site::Yandere
        || identity.remote_user_id == 0
        || !(1..=max_page).contains(&page)
    {
        return Err(contract());
    }
    if !(1..=48).contains(&limit) {
        return Err(contract());
    }
    if matches!(
        query,
        Query::Anchor { .. } | Query::Post { .. } | Query::UnvotedPost { .. }
    ) && page != 1
    {
        return Err(contract());
    }
    if matches!(query, Query::Post { .. } | Query::UnvotedPost { .. }) && limit != 1 {
        return Err(contract());
    }
    // 名称是已通过身份检查的规范化值；禁止可改变站点查询结构的字符。
    if identity.username.is_empty()
        || identity.username.len() > 128
        || identity
            .username
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ":\"\\".contains(c))
    {
        return Err(AppError::new(
            "collection_username_unverified",
            "此账号名称的收藏查询语义尚未验证",
        ));
    }
    let mut url = Url::parse("https://yande.re/post.json").expect("固定只读列表URL");
    url.query_pairs_mut()
        .append_pair("api_version", "2")
        .append_pair("include_tags", "1")
        .append_pair("include_votes", "1")
        .append_pair("limit", &limit.to_string())
        .append_pair("page", &page.to_string())
        .append_pair("tags", &query.tags(&identity.username)?);
    Ok(url)
}

#[derive(Debug)]
pub(super) struct Page {
    pub ids: Vec<u64>,
    pub votes: BTreeMap<u64, i32>,
    pub posts: Vec<crate::storage::ViewedPost>,
}

#[cfg(test)]
fn parse_page(body: &[u8], previous: Option<u64>, query: Query) -> Result<Page, AppError> {
    parse_page_with_limit(body, previous, query, LIMIT)
}
fn parse_page_with_limit(
    body: &[u8],
    previous: Option<u64>,
    query: Query,
    limit: u32,
) -> Result<Page, AppError> {
    parse_page_for_site(body, previous, query, limit, Site::Yandere)
}
pub(super) fn parse_page_for_site(
    body: &[u8],
    previous: Option<u64>,
    query: Query,
    limit: u32,
    site: Site,
) -> Result<Page, AppError> {
    if !(1..=48).contains(&limit) {
        return Err(contract());
    }
    if body.len() > MAX_BODY {
        return Err(contract());
    }
    let raw: RawPage = serde_json::from_slice(body).map_err(|_| contract())?;
    parse_raw_page(raw, previous, query, limit, site)
}
fn parse_raw_page(
    raw: RawPage,
    previous: Option<u64>,
    query: Query,
    limit: u32,
    site: Site,
) -> Result<Page, AppError> {
    let ids: Vec<_> = raw.posts.iter().map(|post| post.id).collect();
    if ids.len() > limit as usize
        || raw.votes.0.len() > limit as usize
        || ids.iter().any(|id| *id > 9_007_199_254_740_991)
        || ids.windows(2).any(|pair| pair[0] <= pair[1])
        || previous.is_some_and(|last| ids.first().is_some_and(|first| *first >= last))
    {
        return Err(contract());
    }
    // 复用公开元数据、尺寸／分级／URL校验，不把部分解析或重复图当成功。
    let parsed = super::parse_posts(raw.posts, &SearchSpec::new(site, Rating::All, 1, limit))?;
    drop(raw.tags);
    validate_page(
        Page {
            ids,
            votes: raw.votes.0,
            posts: parsed.into_iter().map(|p| p.post.into()).collect(),
        },
        previous,
        query,
        limit,
    )
}

pub(super) fn validate_page(
    found: Page,
    previous: Option<u64>,
    query: Query,
    limit: u32,
) -> Result<Page, AppError> {
    let Page { ids, votes, posts } = &found;
    if !(1..=48).contains(&limit)
        || ids.len() > limit as usize
        || votes.len() > limit as usize
        || ids.iter().any(|id| *id == 0 || *id > 9_007_199_254_740_991)
        || ids.windows(2).any(|pair| pair[0] <= pair[1])
        || previous.is_some_and(|last| ids.first().is_some_and(|first| *first >= last))
        || posts.len() != ids.len()
        || votes
            .iter()
            .any(|(id, score)| !ids.contains(id) || !(1..=3).contains(score))
    {
        return Err(contract());
    }
    let expected = match query {
        Query::Score(score) | Query::Anchor { score, .. } => Some(score),
        Query::Favorites | Query::Post { .. } | Query::UnvotedPost { .. } => None,
    };
    if expected.is_some_and(|score| {
        votes.len() != ids.len() || ids.iter().any(|id| votes.get(id) != Some(&score))
    }) {
        return Err(AppError::new(
            "collection_session_unverified",
            "未取得与收藏图片一致的当前账号个人评分，不能确认收藏会话",
        ));
    }
    // 空页不能复核会话；锚点消失也可能是评分／可见性变化，不能自动重试或视为已退出。
    if let Query::Anchor { id, .. } = query
        && ids.as_slice() != [id]
    {
        return Err(AppError::new(
            "collection_session_unverified",
            "结束时未能重新确认原样本的个人评分",
        ));
    }
    if let Query::Post { id } | Query::UnvotedPost { id } = query
        && (ids.len() > 1 || ids.first().is_some_and(|found| *found != id))
    {
        return Err(contract());
    }
    if matches!(query, Query::UnvotedPost { .. }) && !votes.is_empty() {
        return Err(contract());
    }
    Ok(found)
}

async fn read_page(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    query: Query,
    page: u32,
    previous: Option<u64>,
) -> Result<Page, AppError> {
    read_page_with_limit(client, identity, session, query, page, previous, LIMIT).await
}
pub(super) async fn read_page_with_limit(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    query: Query,
    page: u32,
    previous: Option<u64>,
    limit: u32,
) -> Result<Page, AppError> {
    if identity.site == Site::Konachan {
        return Err(AppError::new(
            "webpage_retired",
            "Konachan账号已迁移至统一Electron的同Session API入口",
        ));
    }
    let request = session.request_with_limit(client, identity, query, page, limit)?;
    read_response(client, request, previous, query, limit).await
}
pub(super) async fn read_mirror_page(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    page: u32,
    previous: Option<u64>,
) -> Result<Page, AppError> {
    let query = Query::Score(3);
    if identity.site == Site::Konachan {
        return Err(AppError::new(
            "webpage_retired",
            "Konachan账号已迁移至统一Electron的同Session API入口",
        ));
    }
    let request = session.request_for_window(
        client,
        identity,
        query,
        page,
        24,
        PageWindow::MirrorContinuation,
    )?;
    read_response(client, request, previous, query, 24).await
}
async fn read_response(
    client: &Client,
    request: reqwest::Request,
    previous: Option<u64>,
    query: Query,
    limit: u32,
) -> Result<Page, AppError> {
    let mut response = super::execute_account_request(client, request)
        .await
        .map_err(|_| AppError::network())?;
    super::check_challenge(response.headers())?;
    check_account_status(
        response.status(),
        response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or(""),
    )?;
    if response
        .content_length()
        .is_some_and(|size| size > MAX_BODY as u64)
    {
        return Err(contract());
    }
    let mut body = Zeroizing::new(Vec::with_capacity(MAX_BODY));
    while let Some(chunk) = response.chunk().await.map_err(|_| AppError::network())? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(contract());
        }
        body.extend_from_slice(&chunk);
    }
    parse_page_with_limit(&body, previous, query, limit)
}

pub(super) fn check_account_status(
    status: reqwest::StatusCode,
    content_type: &str,
) -> Result<(), AppError> {
    // 已携带当前账号认证材料的固定源站请求被明确拒绝时，撤销内存会话。
    // 403挑战／429限流／200非JSON均不能据此判断凭据失效。
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::new(
            "credentials_rejected",
            "源站不再接受当前账号认证，请重新连接；已有镜像保留",
        ));
    }
    super::check_status(status, content_type)
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PostOutcome {
    UnvotedConfirmed,
    HighestScoreConfirmed,
    LowerScoreObserved,
    NoVoteEvidence,
    PostUnavailable,
}
#[derive(Debug, Serialize)]
pub struct PostObservation {
    pub outcome: PostOutcome,
    pub score: Option<i32>,
}
impl PostObservation {
    pub(super) fn vote(&self) -> crate::auth::VoteObservation {
        // 个人评分1／2不属于评分3收藏；无映射／缺图仍保持未知。
        match (self.outcome, self.score) {
            (PostOutcome::UnvotedConfirmed, Some(0)) => crate::auth::VoteObservation::Confirmed {
                score: 0,
                favorite: Some(false),
            },
            (PostOutcome::HighestScoreConfirmed, Some(3)) => {
                crate::auth::VoteObservation::Confirmed {
                    score: 3,
                    favorite: Some(true),
                }
            }
            (PostOutcome::LowerScoreObserved, Some(score @ 1..=2)) => {
                crate::auth::VoteObservation::Confirmed {
                    score,
                    favorite: Some(false),
                }
            }
            _ => crate::auth::VoteObservation::Unknown,
        }
    }
}

pub(super) async fn verify_post(
    client: &Client,
    identity: &CheckReport,
    session: &ApiSession,
    anchor: u64,
    post_id: u64,
) -> Result<PostObservation, AppError> {
    #[cfg(target_os = "linux")]
    if identity.site == Site::Konachan {
        let found = read_page_with_limit(
            client,
            identity,
            session,
            Query::Post { id: post_id },
            1,
            None,
            1,
        )
        .await?;
        // 官网身份在详情读取前后均核验；详情显式votes映射缺项表示未评分。
        let score =
            (!found.ids.is_empty()).then(|| found.votes.get(&post_id).copied().unwrap_or(0));
        return Ok(PostObservation {
            outcome: if found.ids.is_empty() {
                PostOutcome::PostUnavailable
            } else {
                match score {
                    Some(0) => PostOutcome::UnvotedConfirmed,
                    Some(3) => PostOutcome::HighestScoreConfirmed,
                    Some(_) => PostOutcome::LowerScoreObserved,
                    None => PostOutcome::NoVoteEvidence,
                }
            },
            score,
        });
    }
    verify_post_with(anchor, post_id, |query| {
        read_page_with_limit(client, identity, session, query, 1, None, 1)
    })
    .await
}

async fn verify_post_with<F, R>(
    anchor: u64,
    post_id: u64,
    mut fetch: F,
) -> Result<PostObservation, AppError>
where
    F: FnMut(Query) -> R,
    R: Future<Output = Result<Page, AppError>>,
{
    verify_post_reads(anchor, post_id, &mut fetch, false).await
}

// 评分链路的两个只读请求属于同一次观测；并行核验，全部通过后才发布结果。
async fn verify_post_reads<F, R>(
    anchor: u64,
    post_id: u64,
    fetch: &mut F,
    parallel: bool,
) -> Result<PostObservation, AppError>
where
    F: FnMut(Query) -> R,
    R: Future<Output = Result<Page, AppError>>,
{
    if !(1..=9_007_199_254_740_991).contains(&anchor)
        || !(1..=9_007_199_254_740_991).contains(&post_id)
    {
        return Err(contract());
    }
    let target = fetch(Query::Post { id: post_id });
    let anchor_query = Query::Anchor {
        id: anchor,
        score: 3,
    };
    let page = if parallel {
        let (page, _) = tokio::try_join!(target, fetch(anchor_query))?;
        page
    } else {
        let page = target.await?;
        fetch(anchor_query).await?;
        page
    };
    let score = page.votes.get(&post_id).copied();
    Ok(PostObservation {
        outcome: if page.ids.is_empty() {
            PostOutcome::PostUnavailable
        } else {
            match score {
                Some(3) => PostOutcome::HighestScoreConfirmed,
                Some(_) => PostOutcome::LowerScoreObserved,
                None => PostOutcome::NoVoteEvidence,
            }
        },
        score,
    })
}

pub(super) async fn inspect(
    client: &Client,
    identity: &CheckReport,
    session: ApiSession,
    extended: bool,
) -> Result<CollectionReport, AppError> {
    inspect_with(identity, extended, |query, page, previous| {
        read_page(client, identity, &session, query, page, previous)
    })
    .await
}

async fn sample<F, Fut>(
    fetch: &mut F,
    query: Query,
) -> Result<(Vec<usize>, Vec<u64>, [usize; 4]), AppError>
where
    F: FnMut(Query, u32, Option<u64>) -> Fut,
    Fut: Future<Output = Result<Page, AppError>>,
{
    let mut sizes = Vec::with_capacity(2);
    let mut ids = Vec::with_capacity(6);
    let mut counts = [0; 4];
    let mut seen = HashSet::new();
    for page in 1..=2 {
        let result = fetch(query, page, ids.last().copied()).await?;
        for id in &result.ids {
            if !seen.insert(*id) {
                return Err(contract());
            }
            counts[result.votes.get(id).copied().unwrap_or(0) as usize] += 1;
        }
        let size = result.ids.len();
        sizes.push(size);
        ids.extend(result.ids);
        if size < LIMIT as usize {
            break;
        }
    }
    Ok((sizes, ids, counts))
}

async fn inspect_with<F, Fut>(
    identity: &CheckReport,
    extended: bool,
    mut fetch: F,
) -> Result<CollectionReport, AppError>
where
    F: FnMut(Query, u32, Option<u64>) -> Fut,
    Fut: Future<Output = Result<Page, AppError>>,
{
    let (sizes, ids, _) = sample(&mut fetch, Query::Score(3)).await?;
    let semantics = if extended {
        let (favorite_page_sizes, favorites, favorite_score_counts) =
            sample(&mut fetch, Query::Favorites).await?;
        let mut anchor = ids.first().map(|id| (*id, 3));
        let mut lower_score_samples = [0; 2];
        for score in 1..=2 {
            let page = fetch(Query::Score(score), 1, None).await?;
            lower_score_samples[(score - 1) as usize] = page.ids.len();
            if anchor.is_none() {
                anchor = page.ids.first().map(|id| (*id, score));
            }
        }
        let session_reconfirmed = if let Some((id, score)) = anchor {
            fetch(Query::Anchor { id, score }, 1, None).await?;
            true
        } else {
            false
        };
        Some(SemanticsReport {
            favorite_sample_matches: if ids.is_empty() && favorites.is_empty() {
                None
            } else {
                Some(ids == favorites && sizes == favorite_page_sizes)
            },
            favorite_page_sizes,
            favorite_score_counts,
            lower_score_samples,
            session_reconfirmed,
        })
    } else {
        None
    };
    Ok(CollectionReport {
        identity: CheckReport {
            site: identity.site,
            remote_user_id: identity.remote_user_id,
            username: identity.username.clone(),
            application_login: false,
        },
        sampled_posts: ids.len(),
        session_votes_confirmed: !ids.is_empty(),
        pagination_observed: sizes.len() == 2 && sizes[1] > 0,
        reached_short_page: sizes.last().is_some_and(|size| *size < LIMIT as usize),
        page_sizes: sizes,
        sample_post_ids: ids,
        semantics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn identity() -> CheckReport {
        CheckReport {
            site: Site::Yandere,
            remote_user_id: 7,
            username: "synthetic_user".into(),
            application_login: false,
        }
    }
    fn session() -> ApiSession {
        ApiSession::new(
            &identity(),
            serde_json::from_value(serde_json::Value::String("0".repeat(40))).unwrap(),
        )
    }
    fn page(ids: &[u64]) -> serde_json::Value {
        let post: serde_json::Value =
            serde_json::from_slice(include_bytes!("../../fixtures/yandere-safe.json")).unwrap();
        let posts: Vec<_> = ids
            .iter()
            .map(|id| {
                let mut p = post[0].clone();
                p["id"] = (*id).into();
                p
            })
            .collect();
        let votes: BTreeMap<_, _> = ids.iter().map(|id| (id.to_string(), 3)).collect();
        serde_json::json!({"posts":posts,"tags":{},"votes":votes})
    }
    #[test]
    fn api_session_is_redacted_and_only_sends_credentials_in_read_request_body() {
        let session = session();
        assert_eq!(format!("{session:?}"), "ApiSession([redacted])");
        let request = session
            .request(
                &super::super::client().unwrap(),
                &identity(),
                Query::Score(3),
                1,
            )
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::GET);
        assert!(request.headers().get(reqwest::header::COOKIE).is_none());
        assert!(
            request
                .headers()
                .get(reqwest::header::AUTHORIZATION)
                .is_none()
        );
        assert_eq!(
            request.headers()[reqwest::header::CACHE_CONTROL],
            "no-store"
        );
        assert!(!request.url().query().unwrap().contains("password"));
        let body = std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(
            body,
            format!("login=synthetic_user&password_hash={}", "0".repeat(40))
        );
    }
    #[test]
    fn api_session_rejects_wrong_identity_site_and_unvalidated_hash_before_network() {
        let session = session();
        let client = super::super::client().unwrap();
        let mut wrong = identity();
        wrong.remote_user_id = 8;
        assert!(
            session
                .request(&client, &wrong, Query::Score(3), 1)
                .is_err()
        );
        wrong = identity();
        wrong.username = "another_user".into();
        assert!(
            session
                .request(&client, &wrong, Query::Score(3), 1)
                .is_err()
        );
        wrong = identity();
        wrong.site = Site::Konachan;
        assert!(
            session
                .request(&client, &wrong, Query::Score(3), 1)
                .is_err()
        );
        let invalid = ApiSession::new(
            &identity(),
            serde_json::from_value(serde_json::json!("invalid")).unwrap(),
        );
        assert!(
            invalid
                .request(&client, &identity(), Query::Score(3), 1)
                .is_err()
        );
    }
    #[test]
    fn fixed_read_url_never_contains_credentials_and_query_injection_is_refused() {
        let mut identity = CheckReport {
            site: Site::Yandere,
            remote_user_id: 7,
            username: "synthetic_user".into(),
            application_login: false,
        };
        let url = list_url(&identity, Query::Score(3), 2).unwrap();
        assert_eq!(url.origin().ascii_serialization(), "https://yande.re");
        assert_eq!(url.path(), "/post.json");
        let pairs: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(pairs["tags"], "vote:3:synthetic_user order:id_desc");
        assert_eq!(pairs["page"], "2");
        assert!(!pairs.contains_key("score") && !pairs.contains_key("password_hash"));
        for name in ["a rating:safe", "a:b", "a\"b", "a\\b", ""] {
            identity.username = name.into();
            assert!(list_url(&identity, Query::Score(3), 1).is_err());
        }
        identity.username = "synthetic_user".into();
        identity.site = Site::Konachan;
        assert!(list_url(&identity, Query::Score(3), 1).is_err());
    }
    #[test]
    fn votes_and_pagination_must_be_complete_matching_and_strictly_descending() {
        assert_eq!(
            parse_page(
                &serde_json::to_vec(&page(&[42, 41, 40])).unwrap(),
                None,
                Query::Score(3)
            )
            .unwrap()
            .ids,
            vec![42, 41, 40]
        );
        assert_eq!(
            parse_page(
                &serde_json::to_vec(&page(&[])).unwrap(),
                None,
                Query::Score(3)
            )
            .unwrap()
            .ids,
            Vec::<u64>::new()
        );
        for ids in [vec![41, 42], vec![42, 42], vec![45, 44, 43, 42]] {
            assert!(
                parse_page(
                    &serde_json::to_vec(&page(&ids)).unwrap(),
                    None,
                    Query::Score(3)
                )
                .is_err()
            );
        }
        assert!(
            parse_page(
                &serde_json::to_vec(&page(&[40])).unwrap(),
                Some(40),
                Query::Score(3)
            )
            .is_err()
        );
        for votes in [
            serde_json::json!({}),
            serde_json::json!({"42":2}),
            serde_json::json!({"42":3,"43":3}),
            serde_json::json!({"042":3}),
        ] {
            let mut p = page(&[42]);
            p["votes"] = votes;
            assert!(parse_page(&serde_json::to_vec(&p).unwrap(), None, Query::Score(3)).is_err());
        }
    }
    #[test]
    fn partial_malformed_duplicate_maps_and_oversize_are_not_empty_collections() {
        for bytes in [
            b"<html>challenge</html>".as_slice(),
            b"[]",
            b"{}",
            b"{\"posts\":[],\"tags\":{},\"votes\":{\"42\":3,\"42\":3}}",
        ] {
            assert!(parse_page(bytes, None, Query::Score(3)).is_err());
        }
        let mut p = page(&[42]);
        p.as_object_mut().unwrap().remove("votes");
        assert!(parse_page(&serde_json::to_vec(&p).unwrap(), None, Query::Score(3)).is_err());
        p = page(&[42]);
        p["posts"][0]["preview_url"] = "https://konachan.com/private".into();
        assert!(parse_page(&serde_json::to_vec(&p).unwrap(), None, Query::Score(3)).is_err());
        assert!(parse_page(&vec![b' '; MAX_BODY + 1], None, Query::Score(3)).is_err());
    }

    fn response(
        ids: &[u64],
        scores: &[Option<i32>],
        query: Query,
        previous: Option<u64>,
    ) -> Result<Page, AppError> {
        let mut value = page(ids);
        value["votes"] = serde_json::to_value(
            ids.iter()
                .zip(scores)
                .filter_map(|(id, score)| score.map(|score| (id.to_string(), score)))
                .collect::<BTreeMap<_, _>>(),
        )
        .unwrap();
        parse_page(&serde_json::to_vec(&value).unwrap(), previous, query)
    }

    #[test]
    fn all_query_variants_are_bounded_and_only_use_the_fixed_read_endpoint() {
        for (query, tags) in [
            (Query::Score(1), "vote:1:synthetic_user order:id_desc"),
            (Query::Score(2), "vote:2:synthetic_user order:id_desc"),
            (Query::Favorites, "fav:synthetic_user order:id_desc"),
            (
                Query::Anchor { id: 42, score: 3 },
                "id:42 vote:3:synthetic_user order:id_desc",
            ),
        ] {
            let request = session()
                .request(&super::super::client().unwrap(), &identity(), query, 1)
                .unwrap();
            assert_eq!(request.method(), reqwest::Method::GET);
            assert_eq!(request.url().path(), "/post.json");
            let pairs: BTreeMap<_, _> = request.url().query_pairs().into_owned().collect();
            assert_eq!(pairs["tags"], tags);
            assert_eq!(pairs["limit"], "3");
            assert!(!pairs.contains_key("login") && !pairs.contains_key("password_hash"));
        }
        for query in [
            Query::Score(0),
            Query::Score(4),
            Query::Anchor { id: 0, score: 3 },
            Query::Anchor {
                id: u64::MAX,
                score: 3,
            },
        ] {
            assert!(list_url(&identity(), query, 1).is_err());
        }
        assert!(list_url(&identity(), Query::Anchor { id: 42, score: 3 }, 2).is_err());
        assert!(list_url(&identity(), Query::Favorites, 3).is_err());
    }

    #[test]
    fn mirror_window_limits_posts_votes_and_metadata_without_widening_the_old_experiment() {
        let ids: Vec<_> = (100..124).rev().collect();
        let body = serde_json::to_vec(&page(&ids)).unwrap();
        let parsed = parse_page_with_limit(&body, None, Query::Score(3), 24).unwrap();
        assert_eq!(parsed.posts.len(), 24);
        assert_eq!(parsed.posts[0].post_id, 123);
        assert!(parse_page(&body, None, Query::Score(3)).is_err());
        assert!(parse_page_with_limit(&body, Some(123), Query::Score(3), 24).is_err());
        for limit in [0, 23, 49] {
            assert!(parse_page_with_limit(&body, None, Query::Score(3), limit).is_err());
        }
        let mut raw = page(&ids);
        raw["votes"].as_object_mut().unwrap().remove("123");
        assert!(
            parse_page_with_limit(
                &serde_json::to_vec(&raw).unwrap(),
                None,
                Query::Score(3),
                24
            )
            .is_err()
        );
        let request = session()
            .request_with_limit(
                &super::super::client().unwrap(),
                &identity(),
                Query::Score(3),
                2,
                24,
            )
            .unwrap();
        assert_eq!(
            request
                .url()
                .query_pairs()
                .find(|(key, _)| key == "limit")
                .unwrap()
                .1,
            "24"
        );
        assert!(
            session()
                .request_with_limit(
                    &super::super::client().unwrap(),
                    &identity(),
                    Query::Score(3),
                    1,
                    49
                )
                .is_err()
        );
    }

    #[test]
    fn favorite_votes_can_differ_or_be_unknown_but_score_queries_require_exact_evidence() {
        let result = response(
            &[44, 43, 42],
            &[None, Some(1), Some(2)],
            Query::Favorites,
            None,
        )
        .unwrap();
        assert_eq!(result.votes, BTreeMap::from([(43, 1), (42, 2)]));
        for score in 1..=2 {
            assert!(response(&[42], &[Some(score)], Query::Score(score), None).is_ok());
            assert!(response(&[42], &[None], Query::Score(score), None).is_err());
            assert!(response(&[42], &[Some(3)], Query::Score(score), None).is_err());
        }
        for score in [-1, 0, 4] {
            assert!(response(&[42], &[Some(score)], Query::Favorites, None).is_err());
        }
        for ids in [vec![], vec![43]] {
            assert_eq!(
                response(
                    &ids,
                    &vec![Some(3); ids.len()],
                    Query::Anchor { id: 42, score: 3 },
                    None
                )
                .unwrap_err()
                .code,
                "collection_session_unverified"
            );
        }
        assert!(response(&[42], &[None], Query::Anchor { id: 42, score: 3 }, None).is_err());
    }

    fn complete_page(query: Query, page: u32, previous: Option<u64>) -> Result<Page, AppError> {
        let (ids, score) = match query {
            Query::Favorites | Query::Score(3) => (
                if page == 1 {
                    vec![42, 41, 40]
                } else {
                    vec![39, 38, 37]
                },
                3,
            ),
            Query::Score(score) => (vec![36, 35, 34], score),
            Query::Anchor { id, score } => (vec![id], score),
            Query::Post { id } => (vec![id], 3),
            Query::UnvotedPost { .. } => panic!("集合诊断不得隐式请求未评分查询"),
        };
        response(&ids, &vec![Some(score); ids.len()], query, previous)
    }

    #[tokio::test]
    async fn extended_check_is_sequential_bounded_and_reconfirms_the_original_sample() {
        let mut calls = Vec::new();
        let report = inspect_with(&identity(), true, |query, page, previous| {
            calls.push((query, page, previous));
            std::future::ready(complete_page(query, page, previous))
        })
        .await
        .unwrap();
        assert_eq!(
            calls,
            vec![
                (Query::Score(3), 1, None),
                (Query::Score(3), 2, Some(40)),
                (Query::Favorites, 1, None),
                (Query::Favorites, 2, Some(40)),
                (Query::Score(1), 1, None),
                (Query::Score(2), 1, None),
                (Query::Anchor { id: 42, score: 3 }, 1, None),
            ]
        );
        assert_eq!(report.sampled_posts, 6);
        assert_eq!(report.sample_post_ids, [42, 41, 40, 39, 38, 37]);
        assert!(!report.identity.application_login);
        let semantics = report.semantics.unwrap();
        assert_eq!(semantics.favorite_sample_matches, Some(true));
        assert_eq!(semantics.favorite_score_counts, [0, 0, 0, 6]);
        assert_eq!(semantics.lower_score_samples, [3, 3]);
        assert!(semantics.session_reconfirmed);
        let mut calls = 0;
        let report = inspect_with(&identity(), false, |query, page, previous| {
            calls += 1;
            assert_eq!(query, Query::Score(3));
            std::future::ready(complete_page(query, page, previous))
        })
        .await
        .unwrap();
        assert_eq!(calls, 2);
        assert!(report.semantics.is_none());
    }

    #[tokio::test]
    async fn different_samples_are_reported_without_inventing_favorite_score_coupling() {
        let report = inspect_with(&identity(), true, |query, _, previous| {
            std::future::ready(if query == Query::Favorites {
                response(&[45, 43, 41], &[None, Some(1), Some(2)], query, previous)
            } else {
                response(
                    &[42],
                    &[Some(match query {
                        Query::Score(score) | Query::Anchor { score, .. } => score,
                        _ => unreachable!(),
                    })],
                    query,
                    previous,
                )
            })
        })
        .await;
        // 第二页不重复旧页，否则必须拒绝动态分页错误。
        assert_eq!(report.unwrap_err().code, "collection_contract");
        let report = inspect_with(&identity(), true, |query, _, previous| {
            std::future::ready(if query == Query::Favorites {
                response(&[45, 43], &[None, Some(1)], query, previous)
            } else {
                response(
                    &[42],
                    &[Some(match query {
                        Query::Score(score) | Query::Anchor { score, .. } => score,
                        _ => unreachable!(),
                    })],
                    query,
                    previous,
                )
            })
        })
        .await
        .unwrap();
        let semantics = report.semantics.unwrap();
        assert_eq!(semantics.favorite_sample_matches, Some(false));
        assert_eq!(semantics.favorite_score_counts, [1, 1, 0, 0]);
        assert!(semantics.session_reconfirmed);
    }

    #[tokio::test]
    async fn empty_queries_do_not_prove_empty_favorites_or_a_valid_session() {
        let mut calls = 0;
        let report = inspect_with(&identity(), true, |query, _, previous| {
            calls += 1;
            std::future::ready(response(&[], &[], query, previous))
        })
        .await
        .unwrap();
        assert_eq!(calls, 4);
        assert!(!report.session_votes_confirmed);
        let semantics = report.semantics.unwrap();
        assert_eq!(semantics.favorite_sample_matches, None);
        assert!(!semantics.session_reconfirmed);
    }

    #[tokio::test]
    async fn any_page_or_final_recheck_failure_stops_without_a_partial_success() {
        for fail_at in 1..=7 {
            let mut calls = 0;
            let report = inspect_with(&identity(), true, |query, page, previous| {
                calls += 1;
                std::future::ready(if calls == fail_at {
                    Err(AppError::network())
                } else {
                    complete_page(query, page, previous)
                })
            })
            .await;
            assert_eq!(report.unwrap_err().code, "network");
            assert_eq!(calls, fail_at);
        }
        let mut calls = Vec::new();
        let report = inspect_with(&identity(), true, |query, _, previous| {
            calls.push(query);
            std::future::ready(match query {
                Query::Score(3) | Query::Favorites => response(&[], &[], query, previous),
                Query::Score(score) | Query::Anchor { score, .. } => {
                    response(&[42], &[Some(score)], query, previous)
                }
                Query::Post { .. } | Query::UnvotedPost { .. } => panic!("集合诊断不应请求单图"),
            })
        })
        .await
        .unwrap();
        assert_eq!(calls.last(), Some(&Query::Anchor { id: 42, score: 1 }));
        assert!(report.semantics.unwrap().session_reconfirmed);
    }

    #[test]
    fn single_post_request_is_exact_and_rejects_other_ids_or_unbounded_windows() {
        let client = super::super::client().unwrap();
        let request = session()
            .request_with_limit(&client, &identity(), Query::Post { id: 42 }, 1, 1)
            .unwrap();
        let pairs: BTreeMap<_, _> = request.url().query_pairs().into_owned().collect();
        assert_eq!(pairs["tags"], "id:42 order:id_desc");
        assert_eq!(pairs["limit"], "1");
        assert_eq!(request.method(), reqwest::Method::GET);
        assert!(!request.url().as_str().contains("password"));
        for (id, page, limit) in [(0, 1, 1), (u64::MAX, 1, 1), (42, 2, 1), (42, 1, 2)] {
            assert!(
                session()
                    .request_with_limit(&client, &identity(), Query::Post { id }, page, limit)
                    .is_err()
            );
        }
        for ids in [vec![41], vec![43, 42]] {
            assert!(
                parse_page_with_limit(
                    &serde_json::to_vec(&page(&ids)).unwrap(),
                    None,
                    Query::Post { id: 42 },
                    1
                )
                .is_err()
            );
        }
    }

    #[test]
    fn unvoted_query_is_exact_bounded_and_rejects_mapped_or_other_posts() {
        let client = super::super::client().unwrap();
        let request = session()
            .request_with_limit(&client, &identity(), Query::UnvotedPost { id: 42 }, 1, 1)
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::GET);
        assert!(request.url().query_pairs().any(
            |(key, value)| key == "tags" && value == "id:42 -vote:synthetic_user order:id_desc"
        ));
        assert!(!request.url().as_str().contains("password"));
        for (id, number, limit) in [(0, 1, 1), (u64::MAX, 1, 1), (42, 2, 1), (42, 1, 2)] {
            assert!(
                session()
                    .request_with_limit(
                        &client,
                        &identity(),
                        Query::UnvotedPost { id },
                        number,
                        limit
                    )
                    .is_err()
            );
        }
        for ids in [vec![], vec![42]] {
            let mut body = page(&ids);
            body["votes"] = serde_json::json!({});
            assert!(
                parse_page_with_limit(
                    &serde_json::to_vec(&body).unwrap(),
                    None,
                    Query::UnvotedPost { id: 42 },
                    1
                )
                .is_ok()
            );
        }
        for ids in [vec![41], vec![42], vec![43, 42]] {
            let mut body = page(&ids);
            if ids != [42] {
                body["votes"] = serde_json::json!({});
            }
            assert!(
                parse_page_with_limit(
                    &serde_json::to_vec(&body).unwrap(),
                    None,
                    Query::UnvotedPost { id: 42 },
                    1
                )
                .is_err()
            );
        }
    }

    #[tokio::test]
    async fn single_post_observations_reconfirm_session_and_only_verified_scores_confirm_mirror() {
        for (ids, score, outcome) in [
            (vec![42], Some(3), PostOutcome::HighestScoreConfirmed),
            (vec![42], Some(2), PostOutcome::LowerScoreObserved),
            (vec![42], Some(1), PostOutcome::LowerScoreObserved),
            (vec![42], None, PostOutcome::NoVoteEvidence),
            (vec![], None, PostOutcome::PostUnavailable),
        ] {
            let mut calls = Vec::new();
            let found = verify_post_with(99, 42, |query| {
                calls.push(query);
                std::future::ready(match query {
                    Query::Post { .. } => response(&ids, &vec![score; ids.len()], query, None),
                    Query::Anchor { .. } => response(&[99], &[Some(3)], query, None),
                    _ => panic!("单图核验不得扫描集合"),
                })
            })
            .await
            .unwrap();
            assert_eq!(
                calls,
                vec![Query::Post { id: 42 }, Query::Anchor { id: 99, score: 3 }]
            );
            assert_eq!(found.score, score);
            assert_eq!(found.outcome, outcome);
            assert_eq!(
                matches!(
                    found.vote(),
                    crate::auth::VoteObservation::Confirmed {
                        score: 3,
                        favorite: Some(true)
                    }
                ),
                score == Some(3)
            );
            assert_eq!(
                matches!(
                    found.vote(),
                    crate::auth::VoteObservation::Confirmed {
                        score: 2,
                        favorite: Some(false)
                    }
                ),
                score == Some(2)
            );
        }
    }

    #[tokio::test]
    async fn single_post_invalid_anchor_or_partial_failure_never_reports_a_success() {
        for (anchor, post_id) in [(0, 42), (99, 0), (u64::MAX, 42), (99, u64::MAX)] {
            assert!(
                verify_post_with(anchor, post_id, |_| async {
                    panic!("无效ID不得请求源站")
                })
                .await
                .is_err()
            );
        }
        for fail_first in [true, false] {
            let mut calls = 0;
            let error = verify_post_with(99, 42, |query| {
                calls += 1;
                std::future::ready(if fail_first {
                    Err(AppError::network())
                } else {
                    match query {
                        Query::Post { .. } => response(&[42], &[Some(3)], query, None),
                        Query::Anchor { .. } => response(&[], &[], query, None),
                        _ => unreachable!(),
                    }
                })
            })
            .await
            .unwrap_err();
            assert_eq!(calls, if fail_first { 1 } else { 2 });
            assert_eq!(
                error.code,
                if fail_first {
                    "network"
                } else {
                    "collection_session_unverified"
                }
            );
        }
    }
}
