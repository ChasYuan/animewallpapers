//! 查看／保存预算的权威来源；请求能力不等于正文已通过校验。
use super::image::{FileFormat, ImageVariant, VariantKind};
use serde::Serialize;

pub const SAMPLE_BYTES: usize = 8 * 1024 * 1024;
pub const JPEG_BYTES: usize = 20 * 1024 * 1024;
pub const ORIGINAL_BYTES: usize = 100 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageBudget {
    pub bytes: usize,
    pub dimension: u32,
    pub pixels: u64,
}
impl ImageBudget {
    pub fn allows(&self, bytes: u64, width: u32, height: u32) -> bool {
        bytes > 0
            && bytes <= self.bytes as u64
            && width > 0
            && height > 0
            && width <= self.dimension
            && height <= self.dimension
            && u64::from(width) * u64::from(height) <= self.pixels
    }
}
pub fn viewer_budget(kind: VariantKind, _format: FileFormat) -> ImageBudget {
    if kind == VariantKind::Original {
        ImageBudget {
            bytes: ORIGINAL_BYTES,
            dimension: 16384,
            pixels: 32 * 1024 * 1024,
        }
    } else {
        ImageBudget {
            bytes: if kind == VariantKind::Jpeg {
                JPEG_BYTES
            } else {
                SAMPLE_BYTES
            },
            dimension: 4096,
            pixels: 16 * 1024 * 1024,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewIssue {
    Metadata,
    Format,
    Budget,
    Unavailable,
}
#[derive(Debug, Serialize)]
pub struct ViewCapability {
    pub available: bool,
    pub reason: Option<ViewIssue>,
}
pub fn view_capability(image: &ImageVariant) -> ViewCapability {
    let reason = (|| {
        if image.kind == VariantKind::Preview {
            return Some(ViewIssue::Unavailable);
        }
        let Some(format) = image.format.as_deref() else {
            return Some(ViewIssue::Metadata);
        };
        let format = match format {
            "jpg" | "jpeg" => FileFormat::Jpeg,
            "png" if image.kind == VariantKind::Original => FileFormat::Png,
            _ => return Some(ViewIssue::Format),
        };
        let (Some(bytes), Some(width), Some(height)) =
            (image.size_bytes, image.width, image.height)
        else {
            return Some(ViewIssue::Metadata);
        };
        if bytes == 0 || width == 0 || height == 0 {
            return Some(ViewIssue::Metadata);
        }
        if !viewer_budget(image.kind, format).allows(bytes, width, height) {
            return Some(ViewIssue::Budget);
        }
        if !image.download_available {
            return Some(ViewIssue::Unavailable);
        }
        None
    })();
    ViewCapability {
        available: reason.is_none(),
        reason,
    }
}
