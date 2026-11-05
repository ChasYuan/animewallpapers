use super::{MAX_METADATA_BYTES, ParsedPost, bounded_body, check_status, parse_list};
#[cfg(test)]
use crate::core::Site;
use crate::{
    core::{AppError, ConnectionPath, ConnectionPreference, Rating, SearchSpec},
    storage::FavoriteKey,
};
use reqwest::{Client, Url};
use std::sync::Arc;
use tokio::sync::Semaphore;

pub fn detail_url(key: FavoriteKey) -> Result<Url, AppError> {
    key.validate()?;
    Url::parse(&format!("{}/post/show/{}", key.site.origin(), key.post_id))
        .map_err(|_| AppError::contract())
}

fn validate(key: FavoriteKey) -> Result<(), AppError> {
    key.validate()?;
    if !crate::sites::capabilities(key.site).browsing {
        return Err(AppError::new(
            "lookup_unverified",
            "Konachan按图片ID读取尚未验证，原记录保留",
        ));
    }
    Ok(())
}
fn unavailable() -> AppError {
    AppError::new(
        "post_unavailable",
        "图片在当前分级下不可用、已删除或无权读取，原记录保留",
    )
}
pub fn url(key: FavoriteKey, rating: Rating) -> Result<Url, AppError> {
    validate(key)?;
    if !crate::sites::capabilities(key.site).api {
        return Err(AppError::new(
            "api_unavailable",
            "Konachan按ID读取使用网页会话",
        ));
    }
    let mut url = Url::parse("https://yande.re/post.json").expect("固定源站URL");
    let mut tags = format!("id:{}", key.post_id);
    if let Some(filter) = rating.tag() {
        tags.push(' ');
        tags.push_str(filter);
    }
    url.query_pairs_mut()
        .append_pair("limit", "1")
        .append_pair("tags", &tags);
    Ok(url)
}
pub fn parse(
    body: &[u8],
    key: FavoriteKey,
    rating: Rating,
    offline: bool,
) -> Result<ParsedPost, AppError> {
    parse_with_media(body, key, rating, offline, false)
}
pub(crate) fn parse_session_api(
    body: &[u8],
    key: FavoriteKey,
    rating: Rating,
) -> Result<ParsedPost, AppError> {
    parse_with_media(body, key, rating, false, true)
}
fn parse_with_media(
    body: &[u8],
    key: FavoriteKey,
    rating: Rating,
    offline: bool,
    media: bool,
) -> Result<ParsedPost, AppError> {
    validate(key)?;
    let spec = SearchSpec::new(key.site, Rating::All, 1, if offline { 48 } else { 1 });
    let mut posts = if media {
        super::parse_session_typed_metadata(body, &spec)?
    } else {
        parse_list(body, &spec)?
    };
    if !offline
        && posts
            .first()
            .is_some_and(|p| p.post.post_id != key.post_id as u64)
    {
        return Err(AppError::contract());
    }
    let index = posts
        .iter()
        .position(|p| p.post.post_id == key.post_id as u64)
        .ok_or_else(|| {
            if offline {
                AppError::new(
                    "fixture_unavailable",
                    "离线样本不含此图，原记录保留；可切换实时模式后重开",
                )
            } else {
                unavailable()
            }
        })?;
    let post = posts.swap_remove(index);
    if !rating.allows(post.post.content_rating) {
        return Err(unavailable());
    }
    Ok(post)
}

pub fn parse_api(body: &[u8], key: FavoriteKey, rating: Rating) -> Result<ParsedPost, AppError> {
    validate(key)?;
    let spec = SearchSpec::new(key.site, Rating::All, 1, 1);
    let mut posts = super::parse_api_list(body, &spec)?;
    let post = posts.pop().ok_or_else(unavailable)?;
    if post.post.post_id != key.post_id as u64 {
        return Err(AppError::contract());
    }
    if !rating.allows(post.post.content_rating) {
        return Err(unavailable());
    }
    Ok(post)
}

pub struct LookupPost {
    pub post: ParsedPost,
    pub connection: ConnectionPath,
    pub fallback_reason: Option<&'static str>,
}

pub async fn read(
    client: &Client,
    key: FavoriteKey,
    rating: Rating,
    offline: bool,
    _preference: ConnectionPreference,
    parsers: Arc<Semaphore>,
) -> Result<LookupPost, AppError> {
    validate(key)?;
    if key.site == crate::core::Site::Konachan {
        return Err(AppError::new(
            "webpage_retired",
            "Konachan按ID读取已迁移至统一Electron的同Session API入口",
        ));
    }
    if offline {
        return Ok(LookupPost {
            post: read_path(client, key, rating, ConnectionPath::Offline, parsers).await?,
            connection: ConnectionPath::Offline,
            fallback_reason: None,
        });
    }
    Ok(LookupPost {
        post: read_path(client, key, rating, ConnectionPath::Api, parsers).await?,
        connection: ConnectionPath::Api,
        fallback_reason: None,
    })
}

async fn read_path(
    client: &Client,
    key: FavoriteKey,
    rating: Rating,
    path: ConnectionPath,
    parsers: Arc<Semaphore>,
) -> Result<ParsedPost, AppError> {
    let offline = path == ConnectionPath::Offline;
    let body = if offline {
        include_bytes!("../../fixtures/yandere-safe.json").to_vec()
    } else {
        let response = client
            .get(super::typed_api_url(url(key, rating)?))
            .send()
            .await
            .map_err(|_| AppError::network())?;
        super::check_challenge(response.headers())?;
        let content = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        check_status(response.status(), content)?;
        bounded_body(response, MAX_METADATA_BYTES).await?
    };
    let permit = parsers
        .try_acquire_owned()
        .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
    crate::runtime::spawn_blocking(move || {
        let _permit = permit;
        parse_response(&body, key, rating, path)
    })
    .await
    .map_err(|_| AppError::contract())?
}

fn parse_response(
    body: &[u8],
    key: FavoriteKey,
    rating: Rating,
    path: ConnectionPath,
) -> Result<ParsedPost, AppError> {
    match path {
        ConnectionPath::Api => parse_api(body, key, rating),
        ConnectionPath::Webpage => Err(AppError::new("webpage_retired", "业务网页读取已退出")),
        ConnectionPath::Offline => parse(body, key, rating, true),
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn reopen_dispatches_api_html_and_offline_to_their_own_contracts() {
        let api = include_bytes!("../../fixtures/yandere-api-v2.json");
        let html = include_bytes!("../../fixtures/yandere-lookup.html");
        let offline = include_bytes!("../../fixtures/yandere-safe.json");
        assert_eq!(
            parse_response(api, key(1262252), Rating::Safe, ConnectionPath::Api)
                .unwrap()
                .post
                .post_id,
            1262252
        );
        assert_eq!(
            parse_response(offline, key(1270237), Rating::Safe, ConnectionPath::Offline)
                .unwrap()
                .post
                .post_id,
            1270237
        );
        assert!(parse_response(api, key(1262252), Rating::Safe, ConnectionPath::Webpage).is_err());
        assert!(parse_response(html, key(1270237), Rating::Safe, ConnectionPath::Api).is_err());
    }
    #[test]
    fn typed_lookup_retains_exact_identity_rating_and_missing_record_errors() {
        let body = include_bytes!("../../fixtures/yandere-api-v2.json");
        let post = parse_api(body, key(1262252), Rating::Safe).unwrap();
        assert_eq!(
            post.post.tag_types.get("tatekawa_mako").map(String::as_str),
            Some("artist")
        );
        assert_eq!(
            parse_api(body, key(1270237), Rating::All)
                .err()
                .unwrap()
                .code,
            "contract"
        );
        assert_eq!(
            parse_api(body, key(1262252), Rating::Explicit)
                .err()
                .unwrap()
                .code,
            "post_unavailable"
        );
        assert_eq!(
            parse_api(br#"{"posts":[],"tags":{}}"#, key(1262252), Rating::Safe)
                .err()
                .unwrap()
                .code,
            "post_unavailable"
        );
    }
    use super::*;
    fn key(id: i64) -> FavoriteKey {
        FavoriteKey {
            site: Site::Yandere,
            post_id: id,
        }
    }
    #[test]
    fn lookup_url_is_fixed_and_only_accepts_valid_supported_keys() {
        let value = url(key(1270237), Rating::Safe).unwrap();
        assert_eq!(value.origin().ascii_serialization(), "https://yande.re");
        assert_eq!(
            value.query_pairs().collect::<Vec<_>>(),
            vec![
                ("limit".into(), "1".into()),
                ("tags".into(), "id:1270237 rating:safe".into())
            ]
        );
        assert!(url(key(0), Rating::All).is_err());
        assert!(url(key(-1), Rating::All).is_err());
        let native = url(
            FavoriteKey {
                site: Site::Konachan,
                post_id: 1,
            },
            Rating::All,
        );
        if cfg!(target_os = "linux") {
            assert_eq!(native.unwrap_err().code, "api_unavailable");
        } else {
            assert_eq!(native.unwrap_err().code, "lookup_unverified");
        }
    }
    #[test]
    fn verified_id_response_is_exact_and_unavailable_is_not_a_deleted_marker() {
        let body = include_bytes!("../../fixtures/yandere-by-id.json");
        assert_eq!(
            parse(body, key(1270237), Rating::Safe, false)
                .unwrap()
                .post
                .post_id,
            1270237
        );
        assert_eq!(
            parse(body, key(1270235), Rating::All, false)
                .err()
                .unwrap()
                .code,
            "contract"
        );
        assert_eq!(
            parse(body, key(1270237), Rating::Explicit, false)
                .err()
                .unwrap()
                .code,
            "post_unavailable"
        );
        assert_eq!(
            parse(b"[]", key(1270237), Rating::All, false)
                .err()
                .unwrap()
                .code,
            "post_unavailable"
        );
        assert!(parse(b"<html>challenge</html>", key(1), Rating::All, false).is_err());
        let mut value: serde_json::Value = serde_json::from_slice(body).unwrap();
        value[0]["rating"] = serde_json::json!("?");
        let unknown = serde_json::to_vec(&value).unwrap();
        assert!(parse(&unknown, key(1270237), Rating::All, false).is_ok());
        assert!(parse(&unknown, key(1270237), Rating::Safe, false).is_err());
        value[0]["preview_url"] = serde_json::json!("https://evil.example/image.jpg");
        assert!(
            parse(
                &serde_json::to_vec(&value).unwrap(),
                key(1270237),
                Rating::All,
                false
            )
            .is_err()
        );
    }
    #[test]
    fn offline_reopen_only_uses_fixture_and_live_rejects_multiple_items() {
        let body = include_bytes!("../../fixtures/yandere-safe.json");
        assert!(parse(body, key(1270237), Rating::All, true).is_ok());
        assert!(parse(body, key(1), Rating::All, true).is_err());
        assert!(parse(body, key(1270237), Rating::All, false).is_err());
    }

    #[tokio::test]
    async fn offline_lookup_preserves_legacy_connection_preferences() {
        for preference in [
            ConnectionPreference::Auto,
            ConnectionPreference::Api,
            ConnectionPreference::Webpage,
        ] {
            let result = read(
                &super::super::client().unwrap(),
                key(1270237),
                Rating::Safe,
                true,
                preference,
                Arc::new(Semaphore::new(2)),
            )
            .await
            .unwrap();
            assert_eq!(result.connection, ConnectionPath::Offline);
            assert!(result.fallback_reason.is_none());
        }
    }
}
