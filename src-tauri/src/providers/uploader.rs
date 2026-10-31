use crate::core::AppError;
use serde::{Deserialize, Serialize};
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with(['-', '~'])
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ":*~\"\\".contains(c))
}
#[derive(Deserialize, Serialize)]
pub struct Profile {
    pub id: u64,
    pub name: String,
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
        .filter(|p| p.name == name && p.id > 0 && p.id <= 9_007_199_254_740_991);
    let profile = exact
        .next()
        .ok_or_else(|| AppError::new("uploader_unavailable", "未找到投稿者的公开资料"))?;
    if exact.next().is_some() {
        return Err(AppError::contract());
    }
    Ok(profile)
}
pub async fn read(client: &reqwest::Client, name: &str) -> Result<Profile, AppError> {
    if !valid_name(name) {
        return Err(AppError::new("invalid_input", "投稿者名称无效"));
    }
    let mut url = reqwest::Url::parse("https://yande.re/user.json").expect("固定账号资料地址");
    url.query_pairs_mut()
        .append_pair("name", name)
        .append_pair("limit", "100");
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| AppError::network())?;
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
