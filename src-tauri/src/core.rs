use serde::{Deserialize, Serialize};
pub mod image;
pub mod image_policy;
pub mod links;
pub mod query;
pub mod recovery;
pub use query::SearchSpec;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Yandere,
    Konachan,
}

impl Site {
    pub const ALL: [Self; 2] = [Self::Yandere, Self::Konachan];
    pub const fn index(self) -> usize {
        match self {
            Self::Yandere => 0,
            Self::Konachan => 1,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Yandere => "yandere",
            Self::Konachan => "konachan",
        }
    }
    pub fn origin(self) -> &'static str {
        match self {
            Self::Yandere => "https://yande.re",
            Self::Konachan => "https://konachan.com",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    All,
    Safe,
    Questionable,
    Explicit,
}

impl Rating {
    pub fn tag(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Safe => Some("rating:safe"),
            Self::Questionable => Some("rating:questionable"),
            Self::Explicit => Some("rating:explicit"),
        }
    }
    pub fn allows(self, content: ContentRating) -> bool {
        self == Self::All
            || matches!(
                (self, content),
                (Self::Safe, ContentRating::Safe)
                    | (Self::Questionable, ContentRating::Questionable)
                    | (Self::Explicit, ContentRating::Explicit)
            )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ContentRating {
    Safe,
    Questionable,
    Explicit,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Offline,
    Live,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionPreference {
    #[default]
    Auto,
    Api,
    Webpage,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionPath {
    Api,
    Webpage,
    Offline,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub site: Site,
    pub post_id: u64,
    pub width: u32,
    pub height: u32,
    pub uploader: String,
    pub content_rating: ContentRating,
    pub aggregate_score: i64,
    pub tags: Vec<String>,
    pub tag_types: std::collections::BTreeMap<String, String>,
    pub preview_token: String,
    pub source_url: Option<String>,
    pub image_variants: Vec<image::ImageVariant>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub posts: Vec<Post>,
    pub page: u32,
    pub mode: Mode,
    pub connection: ConnectionPath,
    pub fallback_reason: Option<&'static str>,
    pub has_next: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub code: &'static str,
    pub message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_error: Option<&'static str>,
}

impl AppError {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            api_error: None,
        }
    }
    pub fn with_api_error(mut self, error: &'static str) -> Self {
        self.api_error = Some(error);
        self
    }
    pub fn cancelled() -> Self {
        Self::new("cancelled", "请求已被新的查询替代")
    }
    pub fn network() -> Self {
        Self::new("network", "源站请求失败或超时，请检查网络后重试")
    }
    pub fn contract() -> Self {
        Self::new("contract", "源站响应结构不符合已验证契约")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_rating_is_not_safe() {
        assert!(!Rating::Safe.allows(ContentRating::Unknown));
        assert!(Rating::All.allows(ContentRating::Unknown));
        assert!(!Rating::Safe.allows(ContentRating::Explicit));
    }
    #[test]
    fn ipc_input_is_bounded() {
        let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
        assert!(spec.validate().is_ok());
        spec.limit = 49;
        assert!(spec.validate().is_err());
        assert!(
            serde_json::from_str::<SearchSpec>(
                r#"{"site":"yandere","rating":"all","page":1,"limit":24,"url":"https://localhost"}"#
            )
            .is_err()
        );
    }
}
