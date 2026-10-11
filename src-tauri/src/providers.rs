pub mod webpage;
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

pub fn list_url(spec: &SearchSpec) -> Result<Url, AppError> {
    spec.validate_list_capability()?;
    let mut url = Url::parse(&format!("{}/post.json", spec.site.origin())).expect("固定源站 URL");
    url.query_pairs_mut()
        .append_pair("page", &spec.page.to_string())
        .append_pair("limit", &spec.limit.to_string());
    let spec = spec.normalized()?;
    let mut tags = spec.tags;
    tags.extend(spec.excluded_tags.iter().map(|tag| format!("-{tag}")));
    if let Some(tag) = spec.rating.tag() {
        tags.push(tag.to_owned());
    }
    if !tags.is_empty() {
        url.query_pairs_mut().append_pair("tags", &tags.join(" "));
    }
    Ok(url)
}

pub fn validate_preview(site: Site, raw: &str) -> Result<Url, AppError> {
    let url = Url::parse(raw).map_err(|_| AppError::contract())?;
    let host_ok = match site {
        Site::Yandere => url.host_str() == Some("assets.yande.re"),
        // Konachan CDN 契约尚未通过，不开放未经验证的图片域名。
        Site::Konachan => false,
    };
    if !host_ok
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::new(
            "resource_denied",
            "预览地址不在已验证的资源范围内",
        ));
    }
    let path = url.path();
    if !path.starts_with("/data/preview/")
        || !path.ends_with(".jpg")
        || path.contains('%')
        || path.contains("..")
    {
        return Err(AppError::new(
            "resource_denied",
            "预览路径不在已验证的资源范围内",
        ));
    }
    Ok(url)
}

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
    spec.validate_list_capability()?;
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
        if connection == ConnectionPath::Webpage {
            let result = webpage::parse_list_html(&body, &spec)?;
            Ok(ProviderPage {
                posts: result.posts,
                connection,
                fallback_reason: None,
                has_next: result.has_next,
            })
        } else {
            let mut posts = parse_list(&body, &spec)?;
            if connection == ConnectionPath::Offline {
                // 离线只匹配夹具里的字面标签，不模拟源站别名／隐含关系。
                posts.retain(|item| {
                    spec.tags.iter().all(|tag| item.post.tags.contains(tag))
                        && spec
                            .excluded_tags
                            .iter()
                            .all(|tag| !item.post.tags.contains(tag))
                });
            }
            Ok(ProviderPage {
                posts,
                connection,
                fallback_reason: None,
                has_next: None,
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

pub async fn bounded_body(
    mut response: reqwest::Response,
    max: usize,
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
    }
    Ok(body)
}

pub async fn list_body(client: &Client, spec: &SearchSpec) -> Result<Vec<u8>, AppError> {
    let response = client
        .get(list_url(spec)?)
        .send()
        .await
        .map_err(|_| AppError::network())?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    check_status(response.status(), content_type)?;
    bounded_body(response, MAX_METADATA_BYTES).await
}

#[derive(Deserialize)]
struct RawPost {
    id: u64,
    width: u32,
    height: u32,
    author: String,
    score: i64,
    rating: String,
    tags: String,
    preview_url: String,
}

pub struct ParsedPost {
    pub post: Post,
    pub preview_url: Url,
}

pub fn parse_list(body: &[u8], spec: &SearchSpec) -> Result<Vec<ParsedPost>, AppError> {
    spec.validate_list_capability()?;
    if body.len() > MAX_METADATA_BYTES {
        return Err(AppError::contract());
    }
    let raw: Vec<RawPost> = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    if raw.len() > spec.limit as usize {
        return Err(AppError::contract());
    }
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for p in raw {
        if p.id == 0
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
                preview_token: String::new(),
            },
            preview_url,
        });
    }
    Ok(result)
}

pub async fn preview(client: &Client, url: Url) -> Result<Vec<u8>, AppError> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| AppError::network())?;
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
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Rating;
    fn spec() -> SearchSpec {
        SearchSpec::new(Site::Yandere, Rating::All, 1, 24)
    }
    #[test]
    fn real_sanitized_fixture_parses() {
        let posts = parse_list(include_bytes!("../fixtures/yandere-safe.json"), &spec()).unwrap();
        assert_eq!(posts.len(), 3);
        assert_eq!(posts[0].post.post_id, 1270237);
        assert_eq!(posts[0].post.content_rating, ContentRating::Safe);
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
        let error = route_list(
            &blocked,
            ConnectionPreference::Auto,
            || async { Err(AppError::new("access_restricted", "API 受限")) },
            || async {
                calls.set(calls.get() + 1);
                Ok(empty_page(ConnectionPath::Webpage))
            },
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.code, "access_restricted");
        assert_eq!(calls.get(), 0);
    }
}
