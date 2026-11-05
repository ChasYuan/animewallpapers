//! Konachan匿名预览的有界JPEG校验，复用现有Rust资源链路。
use crate::{core::AppError, providers};
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Observation {
    body_bytes: usize,
    width: u32,
    height: u32,
    jpeg_decoded: bool,
}
pub(crate) fn validate(body: &[u8]) -> Result<Observation, AppError> {
    let invalid = || AppError::new("preview_integrity", "预览未通过有界JPEG校验");
    if body.len() > providers::MAX_PREVIEW_BYTES
        || !body.starts_with(&[0xff, 0xd8, 0xff])
        || !body.ends_with(&[0xff, 0xd9])
    {
        return Err(invalid());
    }
    // 在完整解码之前读取尺寸；只接受512×512以内预览。
    let (width, height) =
        image::ImageReader::with_format(std::io::Cursor::new(body), image::ImageFormat::Jpeg)
            .into_dimensions()
            .map_err(|_| invalid())?;
    let budget = crate::core::image_policy::ImageBudget {
        bytes: providers::MAX_PREVIEW_BYTES,
        dimension: 512,
        pixels: 512 * 512,
    };
    if !budget.allows(body.len() as u64, width, height) {
        return Err(invalid());
    }
    crate::downloads::validate_image_bytes(
        body,
        crate::downloads::FileFormat::Jpeg,
        (width, height),
    )?;
    Ok(Observation {
        body_bytes: body.len(),
        width,
        height,
        jpeg_decoded: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&image::RgbImage::new(width, height))
            .unwrap();
        bytes
    }
    #[test]
    fn preflight_and_decode_reject_oversize_broken_and_non_jpeg() {
        assert!(validate(&jpeg(300, 169)).is_ok());
        assert!(validate(&jpeg(513, 1)).is_err());
        assert!(validate(&vec![0; providers::MAX_PREVIEW_BYTES + 1]).is_err());
        assert!(validate(b"<html>challenge</html>").is_err());
        let mut body = jpeg(300, 169);
        body.truncate(16);
        body.extend_from_slice(&[0xff, 0xd9]);
        assert!(validate(&body).is_err());
    }
    #[test]
    fn only_observed_source_preview_shape_can_become_a_candidate() {
        let good = "https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg";
        assert!(super::super::validate_preview(good).is_ok());
        for bad in [
            good.replace("https:", "http:"),
            good.replace(".com/", ".net/"),
            format!("{good}?token=synthetic"),
            format!("{good}#x"),
            good.replace(".com/", ".com:444/"),
            good.replace("https://", "https://user:secret@"),
            good.replace("01/23/", ""),
        ] {
            assert!(super::super::validate_preview(&bad).is_err());
        }
    }
}
