//! 共享有界只读校验；检查模式不创建登录或镜像，账号读取由account_read接入协调器。
use super::identity::{CheckReport, Secret};
use crate::core::{AppError, Rating, SearchSpec, Site};
use reqwest::{Client, Url};
use serde::{
    Deserialize, Serialize,
    de::{Error, MapAccess, Visitor},
};
use std::{collections::BTreeMap, fmt, future::Future};
use zeroize::Zeroizing;
pub(super) mod vote;
// 写入部署及授权尚未验收；候选适配器只参与离线契约／协调器测试。
#[cfg(test)]
mod vote_candidate;

const MAX_BODY: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Query {
    #[cfg(test)]
    Score(i32),
    Anchor {
        id: u64,
        score: i32,
    },
    Post {
        id: u64,
    },
    UnvotedPost {
        id: u64,
    },
}
impl Query {
    pub(super) fn tags(self, username: &str) -> Result<String, AppError> {
        match self {
            #[cfg(test)]
            Self::Score(score) if (1..=3).contains(&score) => {
                Ok(format!("vote:{score}:{username} order:id_desc"))
            }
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
        self.request_with_limit(client, identity, query, page, 3)
    }
    fn request_with_limit(
        &self,
        client: &Client,
        identity: &CheckReport,
        query: Query,
        page: u32,
        limit: u32,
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
            .get(list_url_with_limit(identity, query, page, limit)?)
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
    list_url_with_limit(identity, query, page, 3)
}
fn list_url_with_limit(
    identity: &CheckReport,
    query: Query,
    page: u32,
    limit: u32,
) -> Result<Url, AppError> {
    if identity.site != Site::Yandere || identity.remote_user_id == 0 || !(1..=2).contains(&page) {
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
    parse_page_with_limit(body, previous, query, 3)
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
        #[cfg(test)]
        Query::Score(score) => Some(score),
        Query::Anchor { score, .. } => Some(score),
        Query::Post { .. } | Query::UnvotedPost { .. } => None,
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

pub(super) async fn verify_post_read<F, R>(
    post_id: u64,
    fetch: &mut F,
) -> Result<PostObservation, AppError>
where
    F: FnMut(Query) -> R,
    R: Future<Output = Result<Page, AppError>>,
{
    if !(1..=9_007_199_254_740_991).contains(&post_id) {
        return Err(contract());
    }
    let page = fetch(Query::Post { id: post_id }).await?;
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
        assert!(list_url(&identity(), Query::Score(3), 3).is_err());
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
    fn score_and_anchor_queries_require_exact_vote_evidence() {
        for score in 1..=2 {
            assert!(response(&[42], &[Some(score)], Query::Score(score), None).is_ok());
            assert!(response(&[42], &[None], Query::Score(score), None).is_err());
            assert!(response(&[42], &[Some(3)], Query::Score(score), None).is_err());
        }
        for score in [-1, 0, 4] {
            assert!(response(&[42], &[Some(score)], Query::Post { id: 42 }, None).is_err());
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
    async fn single_post_observations_only_confirm_verified_scores() {
        for (ids, score, outcome) in [
            (vec![42], Some(3), PostOutcome::HighestScoreConfirmed),
            (vec![42], Some(2), PostOutcome::LowerScoreObserved),
            (vec![42], Some(1), PostOutcome::LowerScoreObserved),
            (vec![42], None, PostOutcome::NoVoteEvidence),
            (vec![], None, PostOutcome::PostUnavailable),
        ] {
            let mut calls = Vec::new();
            let found = verify_post_read(42, &mut |query| {
                calls.push(query);
                std::future::ready(match query {
                    Query::Post { .. } => response(&ids, &vec![score; ids.len()], query, None),
                    _ => panic!("单图核验不得扫描集合"),
                })
            })
            .await
            .unwrap();
            assert_eq!(calls, vec![Query::Post { id: 42 }]);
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
    async fn single_post_invalid_id_or_failure_never_reports_a_success() {
        for post_id in [0, u64::MAX] {
            assert!(
                verify_post_read(post_id, &mut |_| async {
                    panic!("无效ID不得请求源站")
                })
                .await
                .is_err()
            );
        }
        let mut calls = 0;
        let error = verify_post_read(42, &mut |_| {
            calls += 1;
            std::future::ready(Err(AppError::network()))
        })
        .await
        .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(error.code, "network");
    }
}
