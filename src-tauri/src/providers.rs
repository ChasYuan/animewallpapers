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
pub mod site;
mod tag_types;
pub mod tags;
mod tags_webpage;
pub mod uploader;
pub mod webpage;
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
        .user_agent("AnimeWallpaper/0.1.0 (anonymous M0 prototype)")
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()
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

fn fallback_allowed(error: &AppError) -> bool {
    matches!(
        error.code,
        "access_restricted" | "endpoint_unavailable" | "unexpected_response" | "contract"
    )
}

// 回退仅面向匿名读取；空结果、断网、限流和身份错误都不自动切换路径。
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
    if spec.site == crate::core::Site::Konachan {
        if preference == ConnectionPreference::Api {
            return Err(AppError::new(
                "api_unavailable",
                "Konachan使用网页读取，请选择自动或网页连接",
            ));
        }
        return html().await;
    }
    if spec.is_popular() {
        return Err(AppError::new("query_unverified", "热门网页回退尚未验证"));
    }
    if crate::sites::api_only(spec) {
        if preference == ConnectionPreference::Webpage {
            return Err(AppError::new(
                "webpage_unverified",
                "时段评分排行请使用自动或API连接",
            ));
        }
        // 日期筛选仅核验API契约；错误不静默退回另一种查询。
        return api().await;
    }
    if preference == ConnectionPreference::Webpage {
        if !webpage::verified(spec.site) {
            return Err(AppError::new(
                "webpage_unverified",
                "该站网页读取契约尚未验证，暂不可启用",
            ));
        }
        return html().await;
    }
    match api().await {
        Ok(page) => Ok(page),
        Err(error)
            if preference == ConnectionPreference::Auto
                && webpage::verified(spec.site)
                && fallback_allowed(&error) =>
        {
            if spec.page > 1 {
                return Err(AppError::new(
                    "restart_query",
                    "连接路径变化，需要从第一页重新读取",
                ));
            }
            let mut page = html()
                .await
                .map_err(|html_error| html_error.with_api_error(error.code))?;
            page.fallback_reason = Some(error.code);
            Ok(page)
        }
        Err(error) => Err(error),
    }
}

pub async fn parse_body(
    body: Vec<u8>,
    spec: SearchSpec,
    connection: ConnectionPath,
    parsers: Arc<Semaphore>,
) -> Result<ProviderPage, AppError> {
    let permit = parsers
        .try_acquire_owned()
        .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
    // 把额度移入阻塞任务，调用方取消后也保持限额，直到解析确实完成。
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        if (crate::sites::api_only(&spec) && connection != ConnectionPath::Api)
            || (spec.site == Site::Konachan
                && (spec.uploader.is_some()
                    || spec.date_range.is_some()
                    || spec.is_period_ranking())
                && connection != ConnectionPath::Webpage)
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
            let result = webpage::parse_list_html(&body, &spec)?;
            Ok(ProviderPage {
                posts: result.posts,
                connection,
                fallback_reason: None,
                has_next: result.has_next,
            })
        } else {
            let mut posts = if connection == ConnectionPath::Api {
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

pub async fn fetch_list(
    client: &Client,
    spec: &SearchSpec,
    preference: ConnectionPreference,
    parsers: Arc<Semaphore>,
) -> Result<ProviderPage, AppError> {
    if spec.is_popular() {
        crate::sites::validate_query(spec)?;
        if preference == ConnectionPreference::Webpage {
            return Err(AppError::new(
                "webpage_unverified",
                "热门网页读取尚未验证，请选择自动或 API 连接",
            ));
        }
        let response = client
            .get(popular::url(spec)?)
            .send()
            .await
            .map_err(|_| AppError::network())?;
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
    route_list(
        spec,
        preference,
        || async {
            parse_body(
                list_body(client, spec).await?,
                spec.clone(),
                ConnectionPath::Api,
                parsers.clone(),
            )
            .await
        },
        || async {
            parse_body(
                webpage::list_body(client, spec).await?,
                spec.clone(),
                ConnectionPath::Webpage,
                parsers.clone(),
            )
            .await
        },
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
    let mut body = Vec::new();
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
    if endpoint.host_str() == Some("yande.re") && endpoint.path() == "/post.json" {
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
    crate::sites::validate_query(spec)?;
    if !crate::sites::capabilities(spec.site).api {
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
    let mut posts = parse_posts(page.posts, spec)?;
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
    crate::sites::validate_query(spec)?;
    if spec.is_popular() {
        return Err(AppError::new("query_unverified", "普通列表不模拟热门"));
    }
    if body.len() > MAX_METADATA_BYTES {
        return Err(AppError::contract());
    }
    let raw: Vec<RawPost> = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    if spec.site == Site::Konachan {
        validate_raw_dates(&raw, spec)?;
    }
    let mut posts = parse_posts(raw, spec)?;
    if spec.site == Site::Konachan
        && spec
            .uploader
            .as_ref()
            .is_some_and(|name| posts.iter().any(|item| item.post.uploader != *name))
    {
        return Err(AppError::contract());
    }
    // 网页／离线读取尚未独立核验Sample声明；只开放已验证API的候选。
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
    if !response.status().is_success()
        || response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            != Some("image/jpeg")
    {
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
        tauri::async_runtime::spawn_blocking(move || {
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
        assert_eq!(webpage::list_url(&spec()).unwrap().query(), base.query());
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
                serde_json::json!(sample::MAX_ORIGINAL_JPEG_BYTES + 1),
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
        value["posts"][0]["jpeg_file_size"] = serde_json::json!(8 * 1024 * 1024 + 1);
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
        let html = webpage::parse_list_html(
            include_bytes!("../fixtures/yandere-tag-types.html"),
            &spec(),
        )
        .unwrap();
        assert_eq!(api[0].post.tag_types, html.posts[0].post.tag_types);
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
            // 仅作为恶意／缺失字段测试构造；不是另一份真实网页抓取。
            let html = format!(
                "<html><body><div id=\"post-list\"><ul id=\"post-list-posts\"><li id=\"p1270237\"></li></ul></div><script>Post.register({});</script></body></html>",
                raw[0]
            );
            let page = webpage::parse_list_html(html.as_bytes(), &request).unwrap();
            let expected = value.and_then(crate::core::links::external_url);
            assert_eq!(api[0].post.source_url, expected);
            assert_eq!(page.posts[0].post.source_url, expected);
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
    async fn api_restriction_uses_verified_webpage_once_and_retains_reason() {
        let calls = std::cell::Cell::new(0);
        let page = route_list(
            &spec(),
            ConnectionPreference::Auto,
            || async { Err(AppError::new("access_restricted", "API 受限")) },
            || async {
                calls.set(calls.get() + 1);
                Ok(empty_page(ConnectionPath::Webpage))
            },
        )
        .await
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(page.connection, ConnectionPath::Webpage);
        assert_eq!(page.fallback_reason, Some("access_restricted"));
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
    async fn fallback_failure_preserves_both_errors_and_later_page_requires_restart() {
        let error = route_list(
            &spec(),
            ConnectionPreference::Auto,
            || async { Err(AppError::contract()) },
            || async { Err(AppError::new("challenge", "网页受限")) },
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.code, "challenge");
        assert_eq!(error.api_error, Some("contract"));
        let mut later = spec();
        later.page = 2;
        let calls = std::cell::Cell::new(0);
        let error = route_list(
            &later,
            ConnectionPreference::Auto,
            || async { Err(AppError::contract()) },
            || async {
                calls.set(calls.get() + 1);
                Ok(empty_page(ConnectionPath::Webpage))
            },
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.code, "restart_query");
        assert_eq!(calls.get(), 0);
    }
    #[tokio::test]
    async fn explicit_webpage_skips_api_and_unverified_site_is_not_enabled() {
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
        assert_eq!(page.connection, ConnectionPath::Webpage);
        assert_eq!(calls.get(), 0);
        let mut blocked = spec();
        blocked.site = Site::Konachan;
        if cfg!(target_os = "linux") {
            let page = route_list(
                &blocked,
                ConnectionPreference::Auto,
                || async { panic!("Konachan网页模式不能请求API") },
                || async { Ok(empty_page(ConnectionPath::Webpage)) },
            )
            .await
            .unwrap();
            assert_eq!(page.connection, ConnectionPath::Webpage);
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
