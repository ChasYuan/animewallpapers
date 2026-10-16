use super::AppError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    #[default]
    Jpeg,
    Png,
}
impl FileFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }
    pub fn decoder_format(self) -> image::ImageFormat {
        match self {
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::Png => image::ImageFormat::Png,
        }
    }
    pub fn magic(self) -> &'static [u8] {
        match self {
            Self::Jpeg => &[0xff, 0xd8, 0xff],
            Self::Png => b"\x89PNG\r\n\x1a\n",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VariantKind {
    Preview,
    Sample,
    Jpeg,
    Original,
}

// 仅描述源站声明的文件信息，不包含可请求URL，也不代表正文已验证或已下载。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageVariant {
    pub kind: VariantKind,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<u64>,
    pub format: Option<String>,
    pub download_available: bool,
}

#[derive(Default, Deserialize)]
pub(crate) struct RawImageMetadata {
    actual_preview_width: Option<u32>,
    actual_preview_height: Option<u32>,
    sample_width: Option<u32>,
    sample_height: Option<u32>,
    sample_file_size: Option<u64>,
    jpeg_width: Option<u32>,
    jpeg_height: Option<u32>,
    jpeg_file_size: Option<u64>,
    file_size: Option<u64>,
    file_ext: Option<String>,
}

impl RawImageMetadata {
    pub fn variants(self, width: u32, height: u32) -> Result<Vec<ImageVariant>, AppError> {
        let positive = |value: Option<u32>| value.filter(|n| *n > 0);
        let bytes = |value: Option<u64>| -> Result<Option<u64>, AppError> {
            if value.is_some_and(|n| n > 9_007_199_254_740_991) {
                return Err(AppError::contract());
            }
            Ok(value.filter(|n| *n > 0))
        };
        let format = match self.file_ext.filter(|value| !value.is_empty()) {
            Some(value)
                if value.len() <= 16 && value.bytes().all(|c| c.is_ascii_alphanumeric()) =>
            {
                Some(value.to_ascii_lowercase())
            }
            Some(_) => return Err(AppError::contract()),
            None => None,
        };
        Ok(vec![
            ImageVariant {
                kind: VariantKind::Preview,
                width: positive(self.actual_preview_width),
                height: positive(self.actual_preview_height),
                size_bytes: None,
                format: Some("jpeg".into()),
                download_available: false,
            },
            ImageVariant {
                kind: VariantKind::Sample,
                width: positive(self.sample_width),
                height: positive(self.sample_height),
                size_bytes: bytes(self.sample_file_size)?,
                format: None,
                download_available: false,
            },
            ImageVariant {
                kind: VariantKind::Jpeg,
                width: positive(self.jpeg_width),
                height: positive(self.jpeg_height),
                size_bytes: bytes(self.jpeg_file_size)?,
                format: Some("jpeg".into()),
                download_available: false,
            },
            ImageVariant {
                kind: VariantKind::Original,
                width: Some(width),
                height: Some(height),
                size_bytes: bytes(self.file_size)?,
                format,
                download_available: false,
            },
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{Rating, SearchSpec, Site},
        providers,
    };
    #[test]
    fn real_api_and_webpage_metadata_agree_and_preview_uses_body_dimensions() {
        let spec = SearchSpec::new(Site::Yandere, Rating::Safe, 1, 1);
        let api = providers::parse_list(
            include_bytes!("../../fixtures/yandere-variants.json"),
            &spec,
        )
        .unwrap();
        let web = providers::webpage::parse_list_html(
            include_bytes!("../../fixtures/yandere-variants.html"),
            &spec,
        )
        .unwrap();
        let variants = &api[0].post.image_variants;
        assert_eq!(variants.len(), 4);
        assert_eq!(
            serde_json::to_value(variants).unwrap(),
            serde_json::to_value(&web.posts[0].post.image_variants).unwrap()
        );
        assert_eq!(
            (variants[0].width, variants[0].height),
            (Some(300), Some(169))
        );
        assert_eq!(
            (
                variants[1].width,
                variants[1].height,
                variants[1].size_bytes
            ),
            (Some(1500), Some(844), Some(366779))
        );
        assert_eq!(variants[1].format, None);
        assert_eq!(variants[2].size_bytes, Some(2128553));
        assert_eq!(variants[3].size_bytes, Some(9946406));
        assert_eq!(variants[3].format.as_deref(), Some("png"));
        // DTO里没有源站变体URL；这些元数据不能扩大受控预览资源范围。
        let serialized = serde_json::to_string(&api[0].post).unwrap();
        assert!(!serialized.contains("https://"));
        assert!(!serialized.contains("file_url"));
    }

    #[test]
    fn missing_null_zero_and_partial_dimensions_remain_unknown() {
        let metadata: RawImageMetadata = serde_json::from_str(r#"{"preview_width":150,"preview_height":84,"sample_width":1200,"sample_height":null,"sample_file_size":0,"file_size":null,"file_ext":""}"#).unwrap();
        let variants = metadata.variants(4000, 2250).unwrap();
        assert_eq!(variants[0].width, None);
        assert_eq!(variants[0].height, None);
        assert_eq!(variants[1].width, Some(1200));
        assert_eq!(variants[1].height, None);
        assert_eq!(variants[1].size_bytes, None);
        assert_eq!(variants[2].size_bytes, None);
        assert_eq!(
            (variants[3].width, variants[3].height),
            (Some(4000), Some(2250))
        );
        assert_eq!(variants[3].format, None);
        assert_eq!(variants[3].size_bytes, None);
    }

    #[test]
    fn metadata_bounds_reject_false_values_and_unknown_formats_are_preserved() {
        for input in [
            r#"{"file_size":-1}"#,
            r#"{"sample_width":4294967296}"#,
            r#"{"jpeg_file_size":"123"}"#,
        ] {
            assert!(serde_json::from_str::<RawImageMetadata>(input).is_err());
        }
        for input in [
            r#"{"file_size":9007199254740992}"#,
            r#"{"file_ext":"<img>"}"#,
            r#"{"file_ext":"extremelylongextension"}"#,
        ] {
            let metadata: RawImageMetadata = serde_json::from_str(input).unwrap();
            assert!(metadata.variants(4000, 2250).is_err());
        }
        let metadata: RawImageMetadata =
            serde_json::from_str(r#"{"file_ext":"AVIF","jpeg_file_size":9007199254740991}"#)
                .unwrap();
        let variants = metadata.variants(4000, 2250).unwrap();
        assert_eq!(variants[3].format.as_deref(), Some("avif"));
        assert_eq!(variants[2].size_bytes, Some(9007199254740991));
    }
}
