use crate::core::AppError;
pub use crate::core::query::valid_uploader as valid_name;
use serde::{Deserialize, Serialize};
#[derive(Debug, Deserialize, Serialize)]
pub struct Profile {
    pub id: u64,
    pub name: String,
}
/// 公开资料查询不代表当前会话身份；只生成固定本站的有界只读API。
pub(crate) fn api_url(site: crate::core::Site, name: &str) -> Result<reqwest::Url, AppError> {
    if !valid_name(name) {
        return Err(AppError::new("invalid_input", "投稿者名称无效"));
    }
    let mut url = reqwest::Url::parse(site.origin()).map_err(|_| AppError::contract())?;
    url.set_path("/user.json");
    url.query_pairs_mut()
        .append_pair("name", name)
        .append_pair("limit", "100");
    Ok(url)
}

pub fn parse(body: &[u8], name: &str) -> Result<Profile, AppError> {
    if !valid_name(name) || body.len() > 65536 {
        return Err(AppError::contract());
    }
    let profiles: Vec<Profile> = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    if profiles.len() > 100 {
        return Err(AppError::contract());
    }
    let mut exact = profiles
        .into_iter()
        .filter(|p| p.name.eq_ignore_ascii_case(name) && p.id > 0 && p.id <= 9_007_199_254_740_991);
    let profile = exact
        .next()
        .ok_or_else(|| AppError::new("uploader_unavailable", "未找到投稿者的公开资料"))?;
    if exact.next().is_some() {
        return Err(AppError::contract());
    }
    Ok(profile)
}
pub async fn read(
    client: &reqwest::Client,
    site: crate::core::Site,
    name: &str,
) -> Result<Profile, AppError> {
    crate::sites::require_browsing(site)?;
    // 投稿列表和公开账号资料是两项契约；Konachan网页查询不能调用yande.re资料API。
    if site != crate::core::Site::Yandere {
        return Err(AppError::new(
            "uploader_unavailable",
            "此站尚未开放投稿者公开资料读取",
        ));
    }
    if !valid_name(name) {
        return Err(AppError::new("invalid_input", "投稿者名称无效"));
    }
    let url = api_url(site, name)?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| AppError::network())?;
    super::check_challenge(response.headers())?;
    let content = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    super::check_status(response.status(), content)?;
    parse(&super::bounded_body(response, 65536).await?, name)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn konachan_query_permission_never_sends_public_profile_to_yandere() {
        let error = read(
            &reqwest::Client::new(),
            crate::core::Site::Konachan,
            "synthetic",
        )
        .await
        .err()
        .unwrap();
        assert_eq!(
            error.code,
            if cfg!(any(target_os = "linux", target_os = "windows")) {
                "uploader_unavailable"
            } else {
                "query_unverified"
            }
        );
    }
    #[test]
    fn public_api_is_site_pinned_and_bounded_without_authentication_parameters() {
        use crate::core::Site;
        for site in [Site::Yandere, Site::Konachan] {
            let url = api_url(site, "中文用户").unwrap();
            assert_eq!(url.origin().ascii_serialization(), site.origin());
            assert_eq!(url.path(), "/user.json");
            assert_eq!(
                url.query_pairs().collect::<Vec<_>>(),
                vec![
                    ("name".into(), "中文用户".into()),
                    ("limit".into(), "100".into())
                ]
            );
            assert!(api_url(site, "x rating:s").is_err());
        }
        for body in [
            r#"[{"id":0,"name":"someone"}]"#,
            r#"[{"id":9007199254740992,"name":"someone"}]"#,
            r#"[{"id":7,"name":"someone"},{"id":8,"name":"someone"}]"#,
            r#"{"id":7,"name":"someone"}"#,
            r#"[{"id":"7","name":"someone"}]"#,
        ] {
            assert!(parse(body.as_bytes(), "someone").is_err());
        }
        assert!(parse(&vec![b' '; 65537], "someone").is_err());
    }
    #[test]
    fn exact_public_identity_and_query_injection() {
        let body = br#"[{"id":3,"name":"someone2"},{"id":2,"name":"someone"}]"#;
        assert_eq!(parse(body, "someone").unwrap().id, 2);
        assert!(parse(body, "missing").is_err());
        for bad in ["", "a b", "a:rating:s", "-someone", "a*", "a\n"] {
            assert!(!valid_name(bad));
        }
        let mut spec = crate::core::SearchSpec::new(
            crate::core::Site::Yandere,
            crate::core::Rating::Safe,
            1,
            24,
        );
        spec.uploader = Some("someone".into());
        let url = super::super::list_url(&spec).unwrap();
        assert!(url.query_pairs().any(|(key, value)| key == "tags"
            && value.contains("user:someone")
            && value.contains("rating:s")));
    }
}
