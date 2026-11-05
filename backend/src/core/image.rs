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
#[derive(Clone, Debug)]
pub struct ImageVariant {
    pub kind: VariantKind,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<u64>,
    pub format: Option<String>,
    pub download_available: bool,
}

impl Serialize for ImageVariant {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Dto<'a> {
            kind: VariantKind,
            width: Option<u32>,
            height: Option<u32>,
            size_bytes: Option<u64>,
            format: &'a Option<String>,
            download_available: bool,
            view: super::image_policy::ViewCapability,
        }
        Dto {
            kind: self.kind,
            width: self.width,
            height: self.height,
            size_bytes: self.size_bytes,
            format: &self.format,
            download_available: self.download_available,
            view: super::image_policy::view_capability(self),
        }
        .serialize(serializer)
    }
}
