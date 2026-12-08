pub mod account_read;
pub mod collection_check;
pub mod identity;
pub(crate) mod image_metadata;
pub mod konachan;
pub mod lookup;
#[cfg(test)]
mod period_ranking_tests;
pub mod popular;
pub mod sample;
pub(crate) mod session_account;
pub mod site;
mod tag_types;
pub mod tags;

pub mod uploader;

pub(crate) mod webpage_account;

mod yandere;
use crate::core::{
    AppError, ConnectionPath, ConnectionPreference, ContentRating, Post, SearchSpec, Site,
};
use reqwest::{Client, Url};
use serde::Deserialize;
use std::{collections::HashSet, future::Future, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub const MAX_METADATA_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PREVIEW_BYTES: usize = 512 * 1024;

pub fn client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .user_agent(concat!("AnimeWallpaper/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .tcp_keepalive(Duration::from_secs(30))
        .pool_idle_timeout(Duration::from_secs(45))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()
}

/// 大图查看与下载专用客户端：使用分块空闲读超时替代 20s 整请求硬截止，防止 20–100 MiB 原图中途截断。
pub fn media_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .user_agent(concat!("AnimeWallpaper/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .tcp_keepalive(Duration::from_secs(30))
        .pool_idle_timeout(Duration::from_secs(45))
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(25))
        .build()
}

// 账号HTTP仍由同一reqwest客户端执行；测试替换只存在于本任务的异步作用域，
// 普通构建没有地址覆盖、环境变量或IPC入口，也不改变固定源站／重定向策略。
pub(super) async fn execute_account_request(
    client: &Client,
    request: reqwest::Request,
) -> Result<reqwest::Response, reqwest::Error> {
    #[cfg(test)]
    let request = account_api_test_endpoint::reroute(request);
    client.execute(request).await
}

#[cfg(test)]
pub(crate) mod account_api_test_endpoint {
    tokio::task_local! { static ENDPOINT: reqwest::Url; }

    pub(crate) async fn scope<F: std::future::Future>(
        endpoint: reqwest::Url,
        work: F,
    ) -> F::Output {
        assert_eq!(endpoint.scheme(), "http");
        assert_eq!(endpoint.host_str(), Some("127.0.0.1"));
        ENDPOINT.scope(endpoint, work).await
    }

    pub(super) fn reroute(mut request: reqwest::Request) -> reqwest::Request {
        let _ = ENDPOINT.try_with(|endpoint| {
            assert_eq!(
                request.url().origin().ascii_serialization(),
                "https://yande.re"
            );
            assert!(matches!(
                request.url().path(),
                "/user/check.json" | "/post.json" | "/post/vote.json"
            ));
            let mut target = endpoint.clone();
            target.set_path(request.url().path());
            target.set_query(request.url().query());
            *request.url_mut() = target;
        });
        request
    }
}

pub use site::{list_url, validate_preview};

pub fn check_http_status(status: reqwest::StatusCode) -> Result<(), AppError> {
    if status.as_u16() == 403 {
        return Err(AppError::new(
            "access_restricted",
            "源站拒绝访问，可能存在访问挑战；此结果不是空列表",
        ));
    }
    if status.as_u16() == 429 {
        return Err(AppError::new(
            "rate_limited",
            "源站请求频率受限，请稍后重试",
        ));
    }
    if status.as_u16() == 401 {
        return Err(AppError::new(
            "login_required",
            "源站要求登录，请确认账号状态",
        ));
    }
    if matches!(status.as_u16(), 404 | 405 | 501) {
        return Err(AppError::new(
            "endpoint_unavailable",
            "源站不支持当前读取接口",
        ));
    }
    if !status.is_success() {
        return Err(AppError::new(
            "http_error",
            "源站返回非成功状态，不会自动跟随重定向",
        ));
    }
    Ok(())
}

// 挑战可能返回200；先读官方响应头，不能仅凭403或HTML推断。
pub fn check_challenge(headers: &reqwest::header::HeaderMap) -> Result<(), AppError> {
    if headers
        .get("cf-mitigated")
        .is_some_and(|value| value == "challenge")
    {
        return Err(AppError::new(
            "challenge",
            "源站需要人工访问验证；此结果不是空列表或账号失效",
        ));
    }
    Ok(())
}

pub fn check_status(status: reqwest::StatusCode, content_type: &str) -> Result<(), AppError> {
    check_http_status(status)?;
    if !content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("application/json")
    {
        return Err(AppError::new(
            "unexpected_response",
            "源站返回非 JSON 内容，可能是登录页或挑战页",
        ));
    }
    Ok(())
}

pub struct ProviderPage {
    pub posts: Vec<ParsedPost>,
    pub connection: ConnectionPath,
    pub fallback_reason: Option<&'static str>,
    pub has_next: Option<bool>,
}

// 旧保存偏好仍可读；Y统一API，K在API契约未满足前保留显式网页兼容。
pub async fn route_list<A, H, AF, HF>(
    spec: &SearchSpec,
    preference: ConnectionPreference,
    api: A,
    html: H,
) -> Result<ProviderPage, AppError>
where
    A: FnOnce() -> AF,
    H: FnOnce() -> HF,
    AF: Future<Output = Result<ProviderPage, AppError>>,
    HF: Future<Output = Result<ProviderPage, AppError>>,
{
    crate::sites::validate_query(spec)?;
    let _ = (preference, html);
    if spec.site == Site::Konachan {
        return Err(AppError::new(
            "api_unavailable",
            "Konachan仅使用同Session API",
        ));
    }
    api().await
}

pub async fn parse_body(
    body: Vec<u8>,
    spec: SearchSpec,
    connection: ConnectionPath,
    parsers: Arc<Semaphore>,
) -> Result<ProviderPage, AppError> {
    parse_body_with_session(body, spec, connection, parsers, false).await
}

// 统一Electron会话路径开放经校验的媒体声明；旧HTTP网页兼容入口在替代验收前保持原边界。

pub(crate) async fn parse_session_api_body(
    body: Vec<u8>,
    spec: SearchSpec,
    parsers: Arc<Semaphore>,
) -> Result<ProviderPage, AppError> {
    if spec.site != Site::Konachan {
        return Err(AppError::contract());
    }
    parse_body_with_session(body, spec, ConnectionPath::Api, parsers, true).await
}

async fn parse_body_with_session(
    body: Vec<u8>,
    spec: SearchSpec,
    connection: ConnectionPath,
    parsers: Arc<Semaphore>,
    session_api: bool,
) -> Result<ProviderPage, AppError> {
    let permit = parsers
        .try_acquire_owned()
        .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
    // 把额度移入阻塞任务，调用方取消后也保持限额，直到解析确实完成。
    crate::runtime::spawn_blocking(move || {
        let _permit = permit;
        if (crate::sites::api_only(&spec) && connection != ConnectionPath::Api)
            || (spec.site == Site::Konachan
                && (spec.uploader.is_some()
                    || spec.date_range.is_some()
                    || spec.sort == crate::core::query::Sort::Random
                    || spec.is_period_ranking())
                && connection != ConnectionPath::Webpage
                && !session_api)
        {
            return Err(AppError::new(
                "discovery_unavailable",
                "当前查询需要对应源站的实时读取",
            ));
        }
        if spec.is_popular() {
            if connection != ConnectionPath::Api {
                return Err(AppError::new(
                    "discovery_unavailable",
                    "热门仅开放源站 API 实时读取，离线样本不模拟热门",
                ));
            }
            return popular::parse(&body, &spec);
        }
        if connection == ConnectionPath::Webpage {
            return Err(AppError::new("webpage_retired", "业务网页解析已退出"));
        }
        {
            let mut posts = if session_api {
                parse_session_typed_metadata(&body, &spec)?
            } else if connection == ConnectionPath::Api {
                parse_api_list(&body, &spec)?
            } else {
                parse_list(&body, &spec)?
            };
            if connection == ConnectionPath::Offline {
                // 离线只匹配夹具里的字面标签，不模拟源站别名／隐含关系。
                posts.retain(|item| {
                    spec.tags.iter().all(|tag| item.post.tags.contains(tag))
                        && matches_aspect(item, &spec)
                        && spec.width.as_ref().is_none_or(|range| {
                            range.min.is_none_or(|min| item.post.width >= min)
                                && range.max.is_none_or(|max| item.post.width <= max)
                        })
                        && spec.height.as_ref().is_none_or(|range| {
                            range.min.is_none_or(|min| item.post.height >= min)
                                && range.max.is_none_or(|max| item.post.height <= max)
                        })
                        && spec.aggregate_score.as_ref().is_none_or(|range| {
                            range.min.is_none_or(|min| item.post.aggregate_score >= min)
                                && range.max.is_none_or(|max| item.post.aggregate_score <= max)
                        })
                        && (!(matches!(
                            spec.sort,
                            crate::core::query::Sort::Area | crate::core::query::Sort::Ratio
                        ) || spec.width.is_some()
                            || spec.height.is_some()
                            || spec.aspect_ratio.is_some())
                            || !item.post.tags.iter().any(|tag| tag == "flash"))
                        && spec
                            .excluded_tags
                            .iter()
                            .all(|tag| !item.post.tags.contains(tag))
                });
                if spec.sort == crate::core::query::Sort::Score {
                    if spec.direction == crate::core::query::Direction::Asc {
                        posts.sort_by_key(|item| item.post.aggregate_score);
                    } else {
                        posts.sort_by_key(|item| std::cmp::Reverse(item.post.aggregate_score));
                    }
                } else if spec.sort == crate::core::query::Sort::Area {
                    if spec.direction == crate::core::query::Direction::Asc {
                        posts.sort_by_key(pixel_area);
                    } else {
                        posts.sort_by_key(|item| std::cmp::Reverse(pixel_area(item)));
                    }
                } else if spec.sort == crate::core::query::Sort::Ratio {
                    posts.sort_by(|left, right| {
                        let order = compare_ratio(left, right);
                        if spec.direction == crate::core::query::Direction::Asc {
                            order
                        } else {
                            order.reverse()
                        }
                    });
                } else if spec.direction == crate::core::query::Direction::Asc {
                    posts.sort_by_key(|item| item.post.post_id);
                }
            } else {
                validate_order(&posts, &spec)?;
            }
            Ok(ProviderPage {
                posts,
                connection,
                fallback_reason: None,
                has_next: if spec.sort == crate::core::query::Sort::Random
                    || spec.discovery == (crate::core::query::Discovery::Random {})
                {
                    Some(false)
                } else {
                    None
                },
            })
        }
    })
    .await
    .map_err(|_| AppError::contract())?
}

pub(crate) fn live_spec(spec: &SearchSpec) -> Result<SearchSpec, AppError> {
    use crate::core::query::{Discovery, Sort};
    let mut spec = spec.normalized()?;
    // 旧保存查询的随机发现入口与当前随机排序共用同一查询语义。
    if spec.discovery == (Discovery::Random {}) {
        spec.discovery = Discovery::Latest {};
        spec.sort = Sort::Random;
    }
    if !(spec.discovery == (Discovery::Latest {}) || spec.is_period_ranking() || spec.is_popular())
    {
        return Err(AppError::new("migration_pending", "此发现查询仍在迁移"));
    }
    if spec.sort == Sort::Random && spec.page != 1 {
        return Err(AppError::new(
            "invalid_input",
            "随机搜索仅返回一批，请使用换一批",
        ));
    }
    Ok(spec)
}

pub async fn fetch_list(
    client: &Client,
    spec: &SearchSpec,
    preference: ConnectionPreference,
    parsers: Arc<Semaphore>,
) -> Result<ProviderPage, AppError> {
    if spec.is_popular() {
        crate::sites::validate_query(spec)?;
        let response = client
            .get(popular::url(spec)?)
            .send()
            .await
            .map_err(|_| AppError::network())?;
        check_challenge(response.headers())?;
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        check_status(response.status(), mime)?;
        return parse_body(
            bounded_body(response, MAX_METADATA_BYTES).await?,
            spec.clone(),
            ConnectionPath::Api,
            parsers,
        )
        .await;
    }
    let _ = preference;
    if spec.site == Site::Konachan {
        return Err(AppError::new(
            "api_unavailable",
            "Konachan仅使用同Session API",
        ));
    }
    parse_body(
        list_body(client, spec).await?,
        spec.clone(),
        ConnectionPath::Api,
        parsers,
    )
    .await
}

pub async fn bounded_body(response: reqwest::Response, max: usize) -> Result<Vec<u8>, AppError> {
    bounded_body_with_progress(response, max, |_| {}).await
}
pub(crate) async fn bounded_body_with_progress(
    mut response: reqwest::Response,
    max: usize,
    mut progress: impl FnMut(usize),
) -> Result<Vec<u8>, AppError> {
    if response
        .content_length()
        .is_some_and(|size| size > max as u64)
    {
        return Err(AppError::new("response_too_large", "响应超过原型资源上限"));
    }
    let initial = response
        .content_length()
        .map_or(0, |size| (size as usize).min(max).min(4 * 1024 * 1024));
    let mut body = Vec::with_capacity(initial);
    while let Some(chunk) = response.chunk().await.map_err(|_| AppError::network())? {
        if body.len() + chunk.len() > max {
            return Err(AppError::new("response_too_large", "响应超过原型资源上限"));
        }
        body.extend_from_slice(&chunk);
        progress(body.len());
    }
    Ok(body)
}

pub fn typed_api_url(mut endpoint: Url) -> Url {
    if matches!(endpoint.host_str(), Some("yande.re" | "konachan.com"))
        && endpoint.path() == "/post.json"
    {
        endpoint
            .query_pairs_mut()
            .append_pair("api_version", "2")
            .append_pair("include_tags", "1");
    }
    endpoint
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApiPage {
    posts: Vec<RawPost>,
    tags: tag_types::TagTypes,
}

pub fn parse_api_list(body: &[u8], spec: &SearchSpec) -> Result<Vec<ParsedPost>, AppError> {
    parse_typed_metadata(body, spec, false)
}
pub(crate) fn parse_session_typed_metadata(
    body: &[u8],
    spec: &SearchSpec,
) -> Result<Vec<ParsedPost>, AppError> {
    if spec.site != Site::Konachan {
        return Err(AppError::contract());
    }
    parse_typed_metadata(body, spec, true)
}
fn parse_typed_metadata(
    body: &[u8],
    spec: &SearchSpec,
    session_media: bool,
) -> Result<Vec<ParsedPost>, AppError> {
    crate::sites::validate_query(spec)?;
    if !session_media && !crate::sites::capabilities(spec.site).api {
        return Err(AppError::new("api_unavailable", "此站使用网页读取"));
    }
    if spec.is_popular() {
        return Err(AppError::new("query_unverified", "热门使用独立响应契约"));
    }
    if body.len() > MAX_METADATA_BYTES {
        return Err(AppError::contract());
    }
    let page: RawApiPage = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    validate_raw_dates(&page.posts, spec)?;
    let mut posts = if session_media {
        parse_raw_metadata(page.posts, spec, true)?
    } else {
        parse_posts(page.posts, spec)?
    };
    if let Some(name) = &spec.uploader
        && posts.iter().any(|item| item.post.uploader != *name)
    {
        return Err(AppError::contract());
    }
    for item in &mut posts {
        item.post.tag_types = item
            .post
            .tags
            .iter()
            .filter_map(|tag| page.tags.0.get(tag).map(|kind| (tag.clone(), kind.clone())))
            .collect();
    }
    Ok(posts)
}

pub async fn list_body(client: &Client, spec: &SearchSpec) -> Result<Vec<u8>, AppError> {
    if spec.site == crate::core::Site::Konachan {
        return Err(AppError::new(
            "api_unavailable",
            "Konachan使用网页读取，请选择自动或网页连接",
        ));
    }
    let response = client
        .get(typed_api_url(list_url(spec)?))
        .send()
        .await
        .map_err(|_| AppError::network())?;
    check_challenge(response.headers())?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    check_status(response.status(), content_type)?;
    bounded_body(response, MAX_METADATA_BYTES).await
}

fn validate_raw_dates(raw: &[RawPost], spec: &SearchSpec) -> Result<(), AppError> {
    if let crate::core::query::Discovery::RankedPeriod { period, date } = spec.discovery {
        let (start, end) = crate::core::query::ranking_bounds(period, date);
        if raw.iter().any(|post| {
            post.created_at
                .is_none_or(|value| value < start || value >= end)
        }) || raw.windows(2).any(|pair| pair[0].score < pair[1].score)
        {
            return Err(AppError::new(
                "ranking_contract",
                "时段评分排行的上传日期或分数顺序不符合预期",
            ));
        }
    }
    if let Some(range) = &spec.date_range {
        use crate::core::query::epoch_day;
        if raw.iter().any(|post| {
            post.created_at.is_none_or(|time| {
                range.min.is_some_and(|date| time < epoch_day(date) * 86400)
                    || range
                        .max
                        .is_some_and(|date| time >= (epoch_day(date) + 1) * 86400)
            })
        }) {
            return Err(AppError::new("date_contract", "源站返回的日期超出所选范围"));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct RawPost {
    id: u64,
    #[serde(default)]
    created_at: Option<i64>,
    width: u32,
    height: u32,
    author: String,
    score: i64,
    rating: String,
    tags: String,
    preview_url: String,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    sample_url: Option<String>,
    #[serde(default)]
    jpeg_url: Option<String>,
    #[serde(default)]
    file_url: Option<String>,
    #[serde(default)]
    md5: Option<String>,
    #[serde(flatten)]
    image: crate::providers::image_metadata::RawImageMetadata,
}

pub struct ParsedPost {
    pub post: Post,
    pub preview_url: Url,
    pub sample: Option<sample::Sample>,
    pub jpeg: Option<sample::Sample>,
    pub original: Option<sample::Sample>,
}

fn pixel_area(item: &ParsedPost) -> u64 {
    u64::from(item.post.width) * u64::from(item.post.height)
}

fn compare_ratio(left: &ParsedPost, right: &ParsedPost) -> std::cmp::Ordering {
    // u32尺寸交叉乘积在u64内精确比较，避免浮点舍入与除法。
    (u64::from(left.post.width) * u64::from(right.post.height))
        .cmp(&(u64::from(right.post.width) * u64::from(left.post.height)))
}

fn matches_aspect(item: &ParsedPost, spec: &SearchSpec) -> bool {
    spec.aspect_ratio.as_ref().is_none_or(|range| {
        if item.post.width == 0 || item.post.height == 0 {
            return false;
        }
        // 正u32尺寸的整数四舍五入，乘积在u64内；这只用于站点比例筛选。
        let height = u64::from(item.post.height);
        let units = (u64::from(item.post.width) * 2000 + height) / (height * 2);
        range
            .min
            .is_none_or(|min| crate::core::query::aspect_units(min).is_some_and(|min| units >= min))
            && range.max.is_none_or(|max| {
                crate::core::query::aspect_units(max).is_some_and(|max| units <= max)
            })
    })
}

pub fn validate_order(posts: &[ParsedPost], spec: &SearchSpec) -> Result<(), AppError> {
    if posts.iter().any(|item| !matches_aspect(item, spec)) {
        return Err(AppError::new(
            "aspect_contract",
            "源站返回的三位小数比例不在所选范围内，不能作为筛选结果",
        ));
    }
    if posts.iter().any(|item| {
        spec.width.as_ref().is_some_and(|range| {
            range.min.is_some_and(|min| item.post.width < min)
                || range.max.is_some_and(|max| item.post.width > max)
        }) || spec.height.as_ref().is_some_and(|range| {
            range.min.is_some_and(|min| item.post.height < min)
                || range.max.is_some_and(|max| item.post.height > max)
        })
    }) {
        return Err(AppError::new(
            "dimensions_contract",
            "源站返回的宽高不在所选范围内，不能作为筛选结果",
        ));
    }
    if (spec.width.is_some() || spec.height.is_some() || spec.aspect_ratio.is_some())
        && posts
            .iter()
            .any(|item| item.post.tags.iter().any(|tag| tag == "flash"))
    {
        return Err(AppError::new(
            "dimensions_contract",
            "尺寸筛选返回了已排除的Flash标签记录",
        ));
    }
    if spec.aggregate_score.as_ref().is_some_and(|range| {
        posts.iter().any(|item| {
            range.min.is_some_and(|min| item.post.aggregate_score < min)
                || range.max.is_some_and(|max| item.post.aggregate_score > max)
        })
    }) {
        return Err(AppError::new(
            "score_contract",
            "源站返回的总分不在所选范围内，不能作为筛选结果",
        ));
    }
    if matches!(
        spec.sort,
        crate::core::query::Sort::Area | crate::core::query::Sort::Ratio
    ) {
        if posts
            .iter()
            .any(|item| item.post.tags.iter().any(|tag| tag == "flash"))
        {
            return Err(AppError::new(
                "order_contract",
                "源站几何排序返回了已排除的Flash标签记录",
            ));
        }
        if posts.windows(2).any(|pair| {
            if spec.sort == crate::core::query::Sort::Ratio {
                let order = compare_ratio(&pair[0], &pair[1]);
                return if spec.direction == crate::core::query::Direction::Asc {
                    order.is_gt()
                } else {
                    order.is_lt()
                };
            }
            if spec.direction == crate::core::query::Direction::Asc {
                pixel_area(&pair[0]) > pixel_area(&pair[1])
            } else {
                pixel_area(&pair[0]) < pixel_area(&pair[1])
            }
        }) {
            return Err(AppError::new(
                "order_contract",
                "源站未按所选面积／宽高比方向返回，不能作为排序结果",
            ));
        }
        return Ok(());
    }
    if spec.sort == crate::core::query::Sort::Score {
        if posts.windows(2).any(|pair| {
            if spec.direction == crate::core::query::Direction::Asc {
                pair[0].post.aggregate_score > pair[1].post.aggregate_score
            } else {
                pair[0].post.aggregate_score < pair[1].post.aggregate_score
            }
        }) {
            return Err(AppError::new(
                "order_contract",
                "源站未按总分排序返回，不能作为总分排序结果",
            ));
        }
        return Ok(());
    }
    if spec.direction == crate::core::query::Direction::Asc
        && posts
            .windows(2)
            .any(|pair| pair[0].post.post_id >= pair[1].post.post_id)
    {
        return Err(AppError::new(
            "order_contract",
            "源站未按图片ID升序返回，不能作为旧到新结果",
        ));
    }
    Ok(())
}

pub fn parse_list(body: &[u8], spec: &SearchSpec) -> Result<Vec<ParsedPost>, AppError> {
    parse_metadata_list(body, spec, false)
}

fn parse_metadata_list(
    body: &[u8],
    spec: &SearchSpec,
    media: bool,
) -> Result<Vec<ParsedPost>, AppError> {
    crate::sites::validate_query(spec)?;
    if spec.is_popular() {
        return Err(AppError::new("query_unverified", "普通列表不模拟热门"));
    }
    if body.len() > MAX_METADATA_BYTES {
        return Err(AppError::contract());
    }
    let raw: Vec<RawPost> = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    parse_raw_metadata(raw, spec, media)
}

fn parse_raw_metadata(
    raw: Vec<RawPost>,
    spec: &SearchSpec,
    media: bool,
) -> Result<Vec<ParsedPost>, AppError> {
    if spec.site == Site::Konachan || media {
        validate_raw_dates(&raw, spec)?;
    }
    if (spec.site == Site::Konachan || media)
        && spec
            .uploader
            .as_ref()
            .is_some_and(|name| raw.iter().any(|item| item.author != *name))
    {
        return Err(AppError::contract());
    }
    // 只有调用方已开放的实时网页／会话声明可签发媒体许可，离线保留原边界。
    if media {
        // 先核验完整源站结果，再按用户分级隐藏；隐藏项不能掩盖筛选越界或错序。
        let mut all_ratings = spec.clone();
        all_ratings.rating = crate::core::Rating::All;
        let mut posts = parse_posts(raw, &all_ratings)?;
        validate_order(&posts, spec)?;
        posts.retain(|item| spec.rating.allows(item.post.content_rating));
        return Ok(posts);
    }
    let mut posts = parse_posts(raw, spec)?;
    for item in &mut posts {
        item.sample = None;
        item.jpeg = None;
        item.original = None;
        for variant in &mut item.post.image_variants {
            variant.download_available = false;
        }
    }
    Ok(posts)
}

fn parse_posts(raw: Vec<RawPost>, spec: &SearchSpec) -> Result<Vec<ParsedPost>, AppError> {
    // Core Post数值直接经过JS；本地i64档案使用独立无损IPC，不在此截断或转换。
    const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
    if raw.len() > spec.limit as usize {
        return Err(AppError::contract());
    }
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for p in raw {
        if p.id == 0
            || p.id > MAX_SAFE_INTEGER
            || p.score.unsigned_abs() > MAX_SAFE_INTEGER
            || p.width == 0
            || p.height == 0
            || p.author.len() > 512
            || p.tags.len() > 32768
        {
            return Err(AppError::contract());
        }
        let rating = match p.rating.as_str() {
            "s" => ContentRating::Safe,
            "q" => ContentRating::Questionable,
            "e" => ContentRating::Explicit,
            _ => ContentRating::Unknown,
        };
        let preview_url = validate_preview(spec.site, &p.preview_url)?;
        if !spec.rating.allows(rating) || !seen.insert(p.id) {
            continue;
        }
        let mut image_variants = p.image.variants(p.width, p.height)?;
        let sample = image_variants
            .iter_mut()
            .find(|variant| variant.kind == crate::core::image::VariantKind::Sample)
            .and_then(|variant| {
                let sample = sample::Sample::from_metadata(
                    spec.site,
                    p.id,
                    p.sample_url.as_deref(),
                    variant,
                );
                variant.download_available = sample.is_some();
                if sample.is_some() {
                    variant.format = Some("jpeg".into());
                }
                sample
            });
        let jpeg = image_variants
            .iter_mut()
            .find(|variant| variant.kind == crate::core::image::VariantKind::Jpeg)
            .and_then(|variant| {
                let image = sample::Sample::jpeg_from_metadata(
                    spec.site,
                    p.id,
                    p.jpeg_url.as_deref(),
                    variant,
                );
                variant.download_available = image.is_some();
                image
            });
        let original = image_variants
            .iter_mut()
            .find(|variant| variant.kind == crate::core::image::VariantKind::Original)
            .and_then(|variant| {
                let image = sample::Sample::original_from_metadata(
                    spec.site,
                    p.id,
                    p.file_url.as_deref(),
                    p.md5.as_deref(),
                    variant,
                );
                variant.download_available = image.is_some();
                image
            });
        result.push(ParsedPost {
            post: Post {
                site: spec.site,
                post_id: p.id,
                width: p.width,
                height: p.height,
                uploader: p.author,
                content_rating: rating,
                aggregate_score: p.score,
                tags: p.tags.split_whitespace().map(str::to_owned).collect(),
                tag_types: Default::default(),
                preview_token: String::new(),
                source_url: p
                    .source
                    .as_deref()
                    .and_then(crate::core::links::external_url),
                image_variants,
            },
            preview_url,
            sample,
            jpeg,
            original,
        });
    }
    Ok(result)
}

pub async fn preview(client: &Client, url: Url) -> Result<Vec<u8>, AppError> {
    let konachan = url.host_str() == Some("konachan.com");
    if konachan {
        self::konachan::validate_preview(url.as_str())?;
    }
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| AppError::network())?;
    check_challenge(response.headers())?;
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    if !response.status().is_success() || !mime.eq_ignore_ascii_case("image/jpeg") {
        return Err(AppError::new(
            "preview_failed",
            "CDN 未返回可用的 JPEG 预览",
        ));
    }
    let body = bounded_body(response, MAX_PREVIEW_BYTES).await?;
    if !body.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err(AppError::new("preview_failed", "预览格式与内容不一致"));
    }
    if konachan {
        crate::runtime::spawn_blocking(move || {
            self::konachan::preview::validate(&body)?;
            Ok(body)
        })
        .await
        .map_err(|_| AppError::contract())?
    } else {
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Rating;
    fn spec() -> SearchSpec {
        SearchSpec::new(Site::Yandere, Rating::All, 1, 24)
    }
    fn numeric_contract_body(field: &str, value: serde_json::Value, api: bool) -> Vec<u8> {
        let mut posts: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-safe.json")).unwrap();
        posts.as_array_mut().unwrap().truncate(1);
        posts[0][field] = value;
        serde_json::to_vec(&if api {
            serde_json::json!({"posts":posts,"tags":{}})
        } else {
            posts
        })
        .unwrap()
    }
    #[test]
    fn source_ids_must_be_safe_numeric_ipc_in_api_and_html_parsing() {
        for api in [false, true] {
            for id in [9_007_199_254_740_992_u64, u64::MAX] {
                let body = numeric_contract_body("id", serde_json::json!(id), api);
                let result = if api {
                    parse_api_list(&body, &spec())
                } else {
                    parse_list(&body, &spec())
                };
                assert!(result.is_err(), "accepted unsafe source id {id}");
            }
        }
    }
    #[test]
    fn source_scores_must_be_safe_numeric_ipc_in_api_and_html_parsing() {
        for api in [false, true] {
            for score in [
                9_007_199_254_740_992_i64,
                -9_007_199_254_740_992,
                i64::MIN,
                i64::MAX,
            ] {
                let body = numeric_contract_body("score", serde_json::json!(score), api);
                let result = if api {
                    parse_api_list(&body, &spec())
                } else {
                    parse_list(&body, &spec())
                };
                assert!(result.is_err(), "accepted unsafe source score {score}");
            }
        }
    }
    #[test]
    fn safe_source_integer_edges_are_preserved_without_changing_local_i64_contract() {
        for api in [false, true] {
            for score in [-9_007_199_254_740_991_i64, 9_007_199_254_740_991] {
                let body = numeric_contract_body("score", serde_json::json!(score), api);
                let result = if api {
                    parse_api_list(&body, &spec())
                } else {
                    parse_list(&body, &spec())
                }
                .unwrap();
                assert_eq!(result[0].post.aggregate_score, score);
            }
            let body =
                numeric_contract_body("id", serde_json::json!(9_007_199_254_740_991_u64), api);
            let result = if api {
                parse_api_list(&body, &spec())
            } else {
                parse_list(&body, &spec())
            }
            .unwrap();
            assert_eq!(result[0].post.post_id, 9_007_199_254_740_991);
        }
    }
    #[test]
    fn typed_api_preserves_queries_without_adding_account_fields_to_webpage() {
        let base = list_url(&spec()).unwrap();
        let api = typed_api_url(base.clone());
        assert_eq!(api.path(), "/post.json");
        for (name, value) in base.query_pairs() {
            assert!(
                api.query_pairs()
                    .any(|pair| pair == (name.clone(), value.clone()))
            );
        }
        let pairs: Vec<_> = api.query_pairs().collect();
        assert!(pairs.iter().any(|(k, v)| k == "api_version" && v == "2"));
        assert!(pairs.iter().any(|(k, v)| k == "include_tags" && v == "1"));
        assert!(
            !pairs
                .iter()
                .any(|(k, _)| k == "include_votes" || k == "include_pools")
        );
    }
    #[test]
    fn session_typed_metadata_keeps_types_separate_from_uploader_and_rejects_old_shape() {
        let spec = SearchSpec::new(Site::Konachan, Rating::Safe, 1, 1);
        let post = serde_json::json!({"id":7,"tags":"landscape artist_name group_name","author":"uploader_name",
            "width":1920,"height":1080,"rating":"s","score":10,
            "preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"});
        let body = serde_json::json!({"posts":[post],"tags":{"landscape":"general","artist_name":"artist","group_name":"circle","other":"character"}});
        let parsed =
            parse_session_typed_metadata(&serde_json::to_vec(&body).unwrap(), &spec).unwrap();
        assert_eq!(parsed[0].post.tag_types.len(), 3);
        assert_eq!(parsed[0].post.tag_types["artist_name"], "artist");
        assert_eq!(parsed[0].post.tag_types["group_name"], "circle");
        assert!(!parsed[0].post.tag_types.contains_key("uploader_name"));
        assert!(
            parse_session_typed_metadata(&serde_json::to_vec(&body["posts"]).unwrap(), &spec)
                .is_err()
        );
        assert!(parse_session_typed_metadata(br#"{"posts":[]}"#, &spec).is_err());
        assert!(
            parse_session_typed_metadata(
                br#"{"posts":[],"tags":{"x":"artist","x":"general"}}"#,
                &spec
            )
            .is_err()
        );
        assert!(
            parse_session_typed_metadata(br#"{"posts":[],"tags":{},"votes":{}}"#, &spec).is_err()
        );
        assert!(
            parse_session_typed_metadata(br#"{"posts":[],"tags":{}}"#, &spec)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn sample_capability_is_api_only_identity_bound_and_absent_for_untrusted_urls() {
        let mut value: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-api-v2.json")).unwrap();
        let id = value["posts"][0]["id"].as_u64().unwrap();
        let post = &mut value["posts"][0];
        post["sample_url"] = serde_json::json!(format!(
            "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%20{id}%20sample%20tag.jpg"
        ));
        post["sample_width"] = serde_json::json!(1500);
        post["sample_height"] = serde_json::json!(844);
        post["sample_file_size"] = serde_json::json!(366779);
        let api = parse_api_list(&serde_json::to_vec(&value).unwrap(), &spec()).unwrap();
        assert!(api[0].sample.is_some());
        assert!(
            api[0]
                .post
                .image_variants
                .iter()
                .any(|variant| variant.download_available)
        );
        let plain = parse_list(&serde_json::to_vec(&value["posts"]).unwrap(), &spec()).unwrap();
        assert!(plain[0].sample.is_none());
        assert!(
            !plain[0]
                .post
                .image_variants
                .iter()
                .any(|variant| variant.download_available)
        );
        value["posts"][0]["sample_url"] = serde_json::json!("https://other.invalid/private.jpg");
        let denied = parse_api_list(&serde_json::to_vec(&value).unwrap(), &spec()).unwrap();
        assert!(denied[0].sample.is_none());
        assert!(
            !denied[0]
                .post
                .image_variants
                .iter()
                .any(|variant| variant.download_available)
        );
    }
    #[test]
    fn original_jpeg_capability_requires_current_api_route_digest_and_supported_format() {
        let mut value: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-api-v2.json")).unwrap();
        let id = value["posts"][0]["id"].as_u64().unwrap();
        let md5 = "0123456789abcdef0123456789abcdef";
        value["posts"][0]["md5"] = serde_json::json!(md5);
        value["posts"][0]["file_url"] = serde_json::json!(format!(
            "https://files.yande.re/image/{md5}/yande.re%20{id}%20tag.jpg"
        ));
        value["posts"][0]["file_ext"] = serde_json::json!("jpg");
        value["posts"][0]["file_size"] = serde_json::json!(100);
        let parsed = parse_api_list(&serde_json::to_vec(&value).unwrap(), &spec()).unwrap();
        assert_eq!(parsed[0].original.as_ref().unwrap().post_id, id);
        assert!(parsed[0].post.image_variants.iter().any(|image| image.kind
            == crate::core::image::VariantKind::Original
            && image.download_available));
        let plain = parse_list(&serde_json::to_vec(&value["posts"]).unwrap(), &spec()).unwrap();
        assert!(plain[0].original.is_none());
        assert!(
            plain[0]
                .post
                .image_variants
                .iter()
                .all(|image| !image.download_available)
        );
        for (field, invalid) in [
            ("md5", serde_json::json!("f".repeat(32))),
            ("file_ext", serde_json::json!("png")),
            (
                "file_size",
                serde_json::json!(sample::MAX_ORIGINAL_BYTES + 1),
            ),
            (
                "file_url",
                serde_json::json!("https://other.invalid/private.jpg"),
            ),
        ] {
            let mut rejected = value.clone();
            rejected["posts"][0][field] = invalid;
            assert!(
                parse_api_list(&serde_json::to_vec(&rejected).unwrap(), &spec()).unwrap()[0]
                    .original
                    .is_none()
            );
        }
    }
    #[test]
    fn jpeg_capability_requires_api_complete_metadata_and_dedicated_identity_path() {
        let mut value: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-api-v2.json")).unwrap();
        let id = value["posts"][0]["id"].as_u64().unwrap();
        let url = format!(
            "https://files.yande.re/jpeg/0123456789abcdef0123456789abcdef/yande.re%20{id}%20tag.jpg"
        );
        let p = &mut value["posts"][0];
        p["jpeg_url"] = serde_json::json!(url);
        p["jpeg_width"] = serde_json::json!(4000);
        p["jpeg_height"] = serde_json::json!(2250);
        p["jpeg_file_size"] = serde_json::json!(2128553);
        let api = parse_api_list(&serde_json::to_vec(&value).unwrap(), &spec()).unwrap();
        assert!(api[0].jpeg.is_some());
        assert!(
            api[0]
                .post
                .image_variants
                .iter()
                .any(|v| v.kind == crate::core::image::VariantKind::Jpeg && v.download_available)
        );
        let web = parse_list(&serde_json::to_vec(&value["posts"]).unwrap(), &spec()).unwrap();
        assert!(web[0].jpeg.is_none());
        assert!(
            web[0]
                .post
                .image_variants
                .iter()
                .all(|v| !v.download_available)
        );
        for invalid in [
            url.replace("/jpeg/", "/image/"),
            url.replace("files.yande.re", "other.invalid"),
            url.replace(&format!("%20{id}%20"), "%200%20"),
        ] {
            value["posts"][0]["jpeg_url"] = serde_json::json!(invalid);
            assert!(
                parse_api_list(&serde_json::to_vec(&value).unwrap(), &spec()).unwrap()[0]
                    .jpeg
                    .is_none()
            );
        }
        value["posts"][0]["jpeg_url"] = serde_json::json!(url);
        value["posts"][0]["jpeg_file_size"] = serde_json::json!(20 * 1024 * 1024 + 1);
        assert!(
            parse_api_list(&serde_json::to_vec(&value).unwrap(), &spec()).unwrap()[0]
                .jpeg
                .is_none()
        );
    }
    #[test]
    fn real_api_v2_matches_webpage_types_and_keeps_pagination_bounded() {
        let api =
            parse_api_list(include_bytes!("../fixtures/yandere-api-v2.json"), &spec()).unwrap();
        assert_eq!(api[0].post.uploader, "moonian");
        assert_eq!(
            api[0]
                .post
                .tag_types
                .get("tatekawa_mako")
                .map(String::as_str),
            Some("artist")
        );
        for body in [
            include_bytes!("../fixtures/yandere-api-v2-page1.json").as_slice(),
            include_bytes!("../fixtures/yandere-api-v2-page2.json").as_slice(),
        ] {
            let posts = parse_api_list(body, &spec()).unwrap();
            assert_eq!(posts.len(), 24);
            assert!(
                posts
                    .windows(2)
                    .all(|pair| pair[0].post.post_id > pair[1].post.post_id)
            );
            assert!(posts.iter().all(|p| {
                p.post
                    .tags
                    .iter()
                    .all(|tag| p.post.tag_types.contains_key(tag))
            }));
        }
    }
    #[test]
    fn api_v2_rejects_wrong_envelopes_and_preserves_valid_empty_and_partial_types() {
        for body in [
            b"[]".as_slice(),
            br#"{"posts":[]}"#,
            br#"{"posts":[],"tags":null}"#,
            br#"{"posts":[],"tags":{"a":"general","a":"artist"}}"#,
            br#"{"posts":[],"tags":{},"votes":{}}"#,
        ] {
            assert!(parse_api_list(body, &spec()).is_err());
        }
        assert!(
            parse_api_list(br#"{"posts":[],"tags":{}}"#, &spec())
                .unwrap()
                .is_empty()
        );
        let mut raw: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-api-v2.json")).unwrap();
        raw["tags"] = serde_json::json!({"tatekawa_mako":"artist","moonian":"artist"});
        let posts = parse_api_list(&serde_json::to_vec(&raw).unwrap(), &spec()).unwrap();
        assert_eq!(posts[0].post.tag_types.len(), 1);
        assert!(!posts[0].post.tag_types.contains_key("moonian"));
        let mut limited = spec();
        limited.limit = 1;
        assert!(
            parse_api_list(
                include_bytes!("../fixtures/yandere-api-v2-page1.json"),
                &limited
            )
            .is_err()
        );
    }
    #[test]
    fn source_links_share_api_and_webpage_validation_without_image_fetch() {
        let source = "https://www.youtube.com/post/Ugkx5XwAb_ZU5pMKtEGX_oocplGJavoPb5hk";
        let mut raw: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-variants.json")).unwrap();
        let mut request = spec();
        request.limit = 1;
        for value in [
            Some(source),
            None,
            Some(""),
            Some("file:///tmp/a"),
            Some("https://127.0.0.1/a"),
            Some("https://name:secret@artist.net/a"),
        ] {
            raw[0]["source"] = value
                .map(serde_json::Value::from)
                .unwrap_or(serde_json::Value::Null);
            let api = parse_list(&serde_json::to_vec(&raw).unwrap(), &request).unwrap();
            let expected = value.and_then(crate::core::links::external_url);
            assert_eq!(api[0].post.source_url, expected);

            assert_eq!(api[0].post.post_id, 1270237);
        }
        raw[0].as_object_mut().unwrap().remove("source");
        assert!(
            parse_list(&serde_json::to_vec(&raw).unwrap(), &request).unwrap()[0]
                .post
                .source_url
                .is_none()
        );
        raw[0]["source"] = serde_json::json!({"url": source});
        assert!(parse_list(&serde_json::to_vec(&raw).unwrap(), &request).is_err());
    }
    #[test]
    fn real_sanitized_fixture_parses() {
        let posts = parse_list(include_bytes!("../fixtures/yandere-safe.json"), &spec()).unwrap();
        assert_eq!(posts.len(), 3);
        assert_eq!(posts[0].post.post_id, 1270237);
        assert_eq!(posts[0].post.content_rating, ContentRating::Safe);
        assert!(posts[0].post.tag_types.is_empty());
    }
    #[test]
    fn html_and_wrong_shape_are_errors_not_empty_results() {
        assert!(parse_list(b"<html>Just a moment...</html>", &spec()).is_err());
        assert!(parse_list(br#"{"posts":[]}"#, &spec()).is_err());
        assert!(check_status(reqwest::StatusCode::FORBIDDEN, "text/html").is_err());
        assert!(check_status(reqwest::StatusCode::OK, "text/html").is_err());
        assert!(parse_list(b"[]", &spec()).unwrap().is_empty());
    }
    #[test]
    fn preview_scope_rejects_credentials_redirect_targets_and_other_variants() {
        for url in [
            "https://assets.yande.re.evil.test/data/preview/a.jpg",
            "http://assets.yande.re/data/preview/a.jpg",
            "https://user:secret@assets.yande.re/data/preview/a.jpg",
            "https://assets.yande.re/data/image/a.jpg",
            "https://assets.yande.re/data/preview/a.jpg?token=x",
            "https://127.0.0.1/data/preview/a.jpg",
        ] {
            assert!(validate_preview(Site::Yandere, url).is_err());
        }
    }
    #[test]
    fn unknown_rating_filtered_and_duplicate_ids_deduplicated() {
        let mut raw: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/yandere-safe.json")).unwrap();
        raw[0]["rating"] = "new".into();
        raw[2] = raw[1].clone();
        let mut s = spec();
        s.rating = Rating::Safe;
        let result = parse_list(&serde_json::to_vec(&raw).unwrap(), &s).unwrap();
        assert_eq!(result.len(), 1);
    }
    fn empty_page(connection: ConnectionPath) -> ProviderPage {
        ProviderPage {
            posts: Vec::new(),
            connection,
            fallback_reason: None,
            has_next: None,
        }
    }
    #[tokio::test]
    async fn successful_empty_api_does_not_call_webpage() {
        let calls = std::cell::Cell::new(0);
        let page = route_list(
            &spec(),
            ConnectionPreference::Auto,
            || async { Ok(empty_page(ConnectionPath::Api)) },
            || async {
                calls.set(calls.get() + 1);
                Ok(empty_page(ConnectionPath::Webpage))
            },
        )
        .await
        .unwrap();
        assert_eq!(page.connection, ConnectionPath::Api);
        assert_eq!(calls.get(), 0);
    }
    #[tokio::test]
    async fn all_yandere_preferences_keep_api_errors_without_html_fallback() {
        for preference in [
            ConnectionPreference::Auto,
            ConnectionPreference::Api,
            ConnectionPreference::Webpage,
        ] {
            for code in [
                "access_restricted",
                "endpoint_unavailable",
                "unexpected_response",
                "contract",
                "challenge",
            ] {
                let error = route_list(
                    &spec(),
                    preference,
                    || async { Err(AppError::new(code, "API错误")) },
                    || async { panic!("Y不得请求业务HTML") },
                )
                .await
                .err()
                .unwrap();
                assert_eq!(error.code, code);
                assert_eq!(error.api_error, None);
            }
        }
    }
    #[tokio::test]
    async fn network_rate_limit_identity_and_explicit_api_never_fallback() {
        for (code, preference) in [
            ("network", ConnectionPreference::Auto),
            ("rate_limited", ConnectionPreference::Auto),
            ("login_required", ConnectionPreference::Auto),
            ("access_restricted", ConnectionPreference::Api),
        ] {
            let calls = std::cell::Cell::new(0);
            let error = route_list(
                &spec(),
                preference,
                || async { Err(AppError::new(code, "读取失败")) },
                || async {
                    calls.set(calls.get() + 1);
                    Ok(empty_page(ConnectionPath::Webpage))
                },
            )
            .await
            .err()
            .unwrap();
            assert_eq!(error.code, code);
            assert_eq!(calls.get(), 0);
        }
    }
    #[tokio::test]
    async fn later_yandere_pages_never_switch_path_or_request_a_restart() {
        let mut later = spec();
        later.page = 2;
        let error = route_list(
            &later,
            ConnectionPreference::Auto,
            || async { Err(AppError::contract()) },
            || async { panic!("后页不能切回HTML") },
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.code, "contract");
        assert_eq!(error.api_error, None);
    }
    #[tokio::test]
    async fn legacy_yandere_preference_uses_api_and_konachan_stays_explicit() {
        let calls = std::cell::Cell::new(0);
        let page = route_list(
            &spec(),
            ConnectionPreference::Webpage,
            || async {
                calls.set(calls.get() + 1);
                Ok(empty_page(ConnectionPath::Api))
            },
            || async { Ok(empty_page(ConnectionPath::Webpage)) },
        )
        .await
        .unwrap();
        assert_eq!(page.connection, ConnectionPath::Api);
        assert_eq!(calls.get(), 1);
        let mut blocked = spec();
        blocked.site = Site::Konachan;
        if cfg!(target_os = "linux") {
            let error = route_list(
                &blocked,
                ConnectionPreference::Auto,
                || async { panic!("K不得使用Rust HTTP") },
                || async { panic!("不得恢复HTML") },
            )
            .await
            .err()
            .unwrap();
            assert_eq!(error.code, "api_unavailable");
            let error = route_list(
                &blocked,
                ConnectionPreference::Api,
                || async { panic!("不能请求API") },
                || async { panic!("显式API错误不应静默切换") },
            )
            .await
            .err()
            .unwrap();
            assert_eq!(error.code, "api_unavailable");
        }
    }
}
