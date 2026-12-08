//! 按站点校验声明的图片版本；地址留在Rust，正文不经过IPC。
use crate::core::image::{FileFormat, VariantKind};
use crate::core::{AppError, Site, image::ImageVariant};
use reqwest::{Client, Url};

pub const MAX_SAMPLE_BYTES: usize = crate::core::image_policy::SAMPLE_BYTES;
pub const MAX_JPEG_BYTES: usize = crate::core::image_policy::JPEG_BYTES;
pub const MAX_ORIGINAL_BYTES: usize = crate::core::image_policy::ORIGINAL_BYTES;
pub const MAX_SAMPLE_DIMENSION: u32 = 16384;
pub const MAX_SAMPLE_PIXELS: u64 = 64 * 1024 * 1024;

pub fn download_byte_limit(kind: VariantKind, _format: FileFormat) -> usize {
    if kind == VariantKind::Original {
        MAX_ORIGINAL_BYTES
    } else if kind == VariantKind::Jpeg {
        MAX_JPEG_BYTES
    } else {
        MAX_SAMPLE_BYTES
    }
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub(crate) site: Site,
    url: Url,
    pub(crate) post_id: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bytes: u64,
    pub(crate) md5: Option<String>,
    pub(crate) format: FileFormat,
}

pub fn validate_url(raw: &str, post_id: u64) -> Result<Url, AppError> {
    validate_variant_url(raw, post_id, VariantKind::Sample, FileFormat::Jpeg)
}
pub fn validate_jpeg_url(raw: &str, post_id: u64) -> Result<Url, AppError> {
    validate_variant_url(raw, post_id, VariantKind::Jpeg, FileFormat::Jpeg)
}
pub fn validate_original_jpeg_url(raw: &str, post_id: u64, md5: &str) -> Result<Url, AppError> {
    validate_original_url(raw, post_id, md5, FileFormat::Jpeg)
}
pub fn validate_original_url(
    raw: &str,
    post_id: u64,
    md5: &str,
    format: FileFormat,
) -> Result<Url, AppError> {
    let url = validate_variant_url(raw, post_id, VariantKind::Original, format)?;
    if md5.len() != 32
        || !md5
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        || url.path().split('/').nth(2) != Some(md5)
    {
        return Err(AppError::new(
            "original_unavailable",
            "原文件地址与源站摘要声明不符",
        ));
    }
    Ok(url)
}
fn validate_variant_url(
    raw: &str,
    post_id: u64,
    kind: VariantKind,
    format: FileFormat,
) -> Result<Url, AppError> {
    let (route, code) = match kind {
        VariantKind::Sample => ("sample", "sample_unavailable"),
        VariantKind::Jpeg => ("jpeg", "jpeg_unavailable"),
        VariantKind::Original => ("image", "original_unavailable"),
        VariantKind::Preview => return Err(AppError::cancelled()),
    };
    let denied = || AppError::new(code, "JPEG地址尚未验证或不受支持");
    if raw.len() > 4096 || post_id == 0 || post_id > 9_007_199_254_740_991 {
        return Err(denied());
    }
    let url = Url::parse(raw).map_err(|_| denied())?;
    let path: Vec<_> = url.path().split('/').collect();
    if url.scheme() != "https"
        || url.host_str() != Some("files.yande.re")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || path.len() != 4
        || path[1] != route
        || path[2].len() != 32
        || !path[2].bytes().all(|byte| byte.is_ascii_hexdigit())
        || !path[3].starts_with(&if kind == VariantKind::Sample {
            format!("yande.re%20{post_id}%20sample%20")
        } else {
            format!("yande.re%20{post_id}%20")
        })
        || !path[3].ends_with(&format!(".{}", format.extension()))
        || kind != VariantKind::Original && format != FileFormat::Jpeg
        || ["%2f", "%5c", "%00", "%0d", "%0a"]
            .iter()
            .any(|part| path[3].to_ascii_lowercase().contains(part))
    {
        return Err(denied());
    }
    Ok(url)
}

pub trait ChunkSink: Send {
    fn push<'a>(
        &'a mut self,
        chunk: &'a [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), AppError>> + Send + 'a>>;
}

impl Sample {
    pub fn from_metadata(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        metadata: &ImageVariant,
    ) -> Option<Self> {
        Self::from_variant(
            site,
            post_id,
            raw,
            metadata,
            VariantKind::Sample,
            FileFormat::Jpeg,
        )
    }
    pub fn jpeg_from_metadata(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        metadata: &ImageVariant,
    ) -> Option<Self> {
        Self::from_variant(
            site,
            post_id,
            raw,
            metadata,
            VariantKind::Jpeg,
            FileFormat::Jpeg,
        )
    }
    pub fn original_jpeg_from_metadata(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        md5: Option<&str>,
        metadata: &ImageVariant,
    ) -> Option<Self> {
        if !matches!(metadata.format.as_deref(), Some("jpg" | "jpeg")) {
            return None;
        }
        Self::original_from_metadata(site, post_id, raw, md5, metadata)
    }
    pub fn original_from_metadata(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        md5: Option<&str>,
        metadata: &ImageVariant,
    ) -> Option<Self> {
        let format = match metadata.format.as_deref()? {
            "jpg" | "jpeg" => FileFormat::Jpeg,
            "png" => FileFormat::Png,
            _ => return None,
        };
        let mut image =
            Self::from_variant(site, post_id, raw, metadata, VariantKind::Original, format)?;
        if site == Site::Yandere {
            validate_original_url(raw?, post_id, md5?, format).ok()?;
        } else if md5?.len() != 32 || image.url.path().split('/').nth(2) != md5 {
            return None;
        }
        image.md5 = Some(md5?.to_owned());
        Some(image)
    }
    fn from_variant(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        metadata: &ImageVariant,
        kind: VariantKind,
        format: FileFormat,
    ) -> Option<Self> {
        if !crate::sites::capabilities(site).images || metadata.kind != kind {
            return None;
        }
        let (width, height, bytes) = (metadata.width?, metadata.height?, metadata.size_bytes?);
        if width == 0
            || height == 0
            || width > MAX_SAMPLE_DIMENSION
            || height > MAX_SAMPLE_DIMENSION
            || u64::from(width) * u64::from(height) > MAX_SAMPLE_PIXELS
            || bytes == 0
            || bytes > download_byte_limit(kind, format) as u64
        {
            return None;
        }
        Some(Self {
            site,
            url: match site {
                Site::Yandere => validate_variant_url(raw?, post_id, kind, format),
                Site::Konachan => super::konachan::validate_image(raw?, post_id, kind, format),
            }
            .ok()?,
            post_id,
            width,
            height,
            bytes,
            md5: None,
            format,
        })
    }
    pub fn request_key(&self) -> &str {
        self.url.as_str()
    }
    pub(crate) fn session_jpeg(&self) -> bool {
        self.site == Site::Konachan
            && self.format == FileFormat::Jpeg
            && self.bytes > 0
            && self.bytes <= MAX_JPEG_BYTES as u64
            && super::konachan::validate_image(
                self.request_key(),
                self.post_id,
                VariantKind::Jpeg,
                self.format,
            )
            .is_ok()
    }
    #[cfg(test)]
    pub(crate) fn loopback_for_transport_test(mut self, url: Url) -> Self {
        assert_eq!(url.scheme(), "http");
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert!(url.port().is_some_and(|port| port > 0));
        assert_eq!(url.path(), "/body");
        assert!(url.query().is_none() && url.fragment().is_none());
        assert!(url.username().is_empty() && url.password().is_none());
        self.url = url;
        self
    }
    pub async fn read(&self, client: &Client) -> Result<Vec<u8>, AppError> {
        self.read_with_progress(client, |_| {}).await
    }
    pub async fn read_with_progress(
        &self,
        client: &Client,
        mut progress: impl FnMut(usize),
    ) -> Result<Vec<u8>, AppError> {
        progress(0);
        let response = client
            .get(self.url.clone())
            .send()
            .await
            .map_err(|_| AppError::network())?;
        super::check_challenge(response.headers())?;
        if response.status().is_redirection() {
            return Err(AppError::new(
                "download_redirect",
                "源站图片地址发生重定向，尚未确认新地址；请重新读取图片信息后重试",
            ));
        }
        super::check_http_status(response.status())?;
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if response.status() != reqwest::StatusCode::OK
            || !mime.eq_ignore_ascii_case(self.format.mime())
        {
            return Err(AppError::new(
                "download_integrity",
                "图片未返回声明格式的完整正文",
            ));
        }
        let body =
            super::bounded_body_with_progress(response, self.bytes as usize, progress).await?;
        if body.len() as u64 != self.bytes || !body.starts_with(self.format.magic()) {
            return Err(AppError::new(
                "download_integrity",
                "图片长度或格式与源站声明不符",
            ));
        }
        Ok(body)
    }

    /// 按网络分块流式拉取正文并直接交给下游落盘，避免最高 100 MiB 原图在内存中整体缓冲。
    pub async fn stream_with_progress(
        &self,
        client: &Client,
        mut progress: impl FnMut(usize),
        sink: &mut dyn ChunkSink,
    ) -> Result<(), AppError> {
        progress(0);
        let mut response = client
            .get(self.url.clone())
            .send()
            .await
            .map_err(|_| AppError::network())?;
        super::check_challenge(response.headers())?;
        if response.status().is_redirection() {
            return Err(AppError::new(
                "download_redirect",
                "源站图片地址发生重定向，尚未确认新地址；请重新读取图片信息后重试",
            ));
        }
        super::check_http_status(response.status())?;
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if response.status() != reqwest::StatusCode::OK
            || !mime.eq_ignore_ascii_case(self.format.mime())
        {
            return Err(AppError::new(
                "download_integrity",
                "图片未返回声明格式的完整正文",
            ));
        }
        if response
            .content_length()
            .is_some_and(|size| size > self.bytes)
        {
            return Err(AppError::new("response_too_large", "响应超过原型资源上限"));
        }
        let magic = self.format.magic();
        let mut header = Vec::with_capacity(magic.len());
        let mut received = 0u64;
        while let Some(chunk) = response.chunk().await.map_err(|_| AppError::network())? {
            if chunk.is_empty() {
                continue;
            }
            if received.saturating_add(chunk.len() as u64) > self.bytes {
                return Err(AppError::new("response_too_large", "响应超过原型资源上限"));
            }
            if header.len() < magic.len() {
                let take = (magic.len() - header.len()).min(chunk.len());
                header.extend_from_slice(&chunk[..take]);
                if !magic.starts_with(&header) {
                    return Err(AppError::new(
                        "download_integrity",
                        "图片长度或格式与源站声明不符",
                    ));
                }
            }
            sink.push(&chunk).await?;
            received += chunk.len() as u64;
            progress(received as usize);
        }
        if received != self.bytes || header.as_slice() != magic {
            return Err(AppError::new(
                "download_integrity",
                "图片长度或格式与源站声明不符",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_jpeg_and_png_can_exceed_eight_mebibytes() {
        let md5 = "0123456789abcdef0123456789abcdef";
        let mut metadata = ImageVariant {
            kind: VariantKind::Original,
            width: Some(4962),
            height: Some(3508),
            size_bytes: Some(MAX_ORIGINAL_BYTES as u64),
            format: Some("jpg".into()),
            download_available: false,
        };
        let url = format!("https://files.yande.re/image/{md5}/yande.re%201%20tag.jpg");
        assert!(
            Sample::original_from_metadata(Site::Yandere, 1, Some(&url), Some(md5), &metadata)
                .is_some()
        );
        metadata.size_bytes = Some(MAX_ORIGINAL_BYTES as u64 + 1);
        assert!(
            Sample::original_from_metadata(Site::Yandere, 1, Some(&url), Some(md5), &metadata)
                .is_none()
        );
        metadata.size_bytes = Some(MAX_SAMPLE_BYTES as u64 + 1);
        metadata.format = Some("png".into());
        assert!(
            Sample::original_from_metadata(
                Site::Yandere,
                1,
                Some(&url.replace(".jpg", ".png")),
                Some(md5),
                &metadata
            )
            .is_some()
        );
        assert_eq!(
            download_byte_limit(VariantKind::Sample, FileFormat::Jpeg),
            MAX_SAMPLE_BYTES
        );
        assert_eq!(
            download_byte_limit(VariantKind::Jpeg, FileFormat::Jpeg),
            MAX_JPEG_BYTES
        );
    }
    #[test]
    fn reported_large_png_original_is_available_for_save_and_view() {
        let md5 = "cbdc3a589a7adfc8653127223609220b";
        let url = format!("https://files.yande.re/image/{md5}/yande.re%201259455%20tag.png");
        let mut metadata = ImageVariant {
            kind: VariantKind::Original,
            width: Some(5159),
            height: Some(2902),
            size_bytes: Some(14_996_758),
            format: Some("png".into()),
            download_available: false,
        };
        metadata.download_available = Sample::original_from_metadata(
            Site::Yandere,
            1259455,
            Some(&url),
            Some(md5),
            &metadata,
        )
        .is_some();
        assert!(metadata.download_available);
        assert!(crate::core::image_policy::view_capability(&metadata).available);
    }

    #[test]
    fn original_png_requires_matching_extension_and_cannot_enter_sample_or_jpeg_routes() {
        let md5 = "0123456789abcdef0123456789abcdef";
        let url = format!("https://files.yande.re/image/{md5}/yande.re%201%20tag.png");
        let metadata = ImageVariant {
            kind: VariantKind::Original,
            width: Some(32),
            height: Some(24),
            size_bytes: Some(100),
            format: Some("png".into()),
            download_available: false,
        };
        let png =
            Sample::original_from_metadata(Site::Yandere, 1, Some(&url), Some(md5), &metadata)
                .unwrap();
        assert_eq!(png.format, FileFormat::Png);
        assert_eq!(png.md5.as_deref(), Some(md5));
        assert!(
            Sample::original_jpeg_from_metadata(Site::Yandere, 1, Some(&url), Some(md5), &metadata)
                .is_none()
        );
        assert!(validate_url(&url, 1).is_err());
        assert!(validate_jpeg_url(&url, 1).is_err());
        assert!(
            validate_original_url(&url.replace(".png", ".jpg"), 1, md5, FileFormat::Png).is_err()
        );
    }
    #[test]
    fn original_jpeg_requires_image_route_identity_digest_and_complete_jpeg_metadata() {
        let md5 = "0123456789abcdef0123456789abcdef";
        let valid = format!("https://files.yande.re/image/{md5}/yande.re%201%20tag.jpg");
        assert!(validate_original_jpeg_url(&valid, 1, md5).is_ok());
        for invalid in [
            valid.replace("/image/", "/jpeg/"),
            valid.replace("tag.jpg", "tag.png"),
            valid.replace("files.yande.re", "other.invalid"),
            valid.replace("https:", "http:"),
            format!("{valid}?token=private"),
            format!("{valid}#fragment"),
            valid.replace("tag.jpg", "%2f.jpg"),
        ] {
            assert!(validate_original_jpeg_url(&invalid, 1, md5).is_err());
        }
        assert!(validate_original_jpeg_url(&valid, 2, md5).is_err());
        assert!(validate_original_jpeg_url(&valid, 1, &"f".repeat(32)).is_err());
        let mut metadata = ImageVariant {
            kind: VariantKind::Original,
            width: Some(32),
            height: Some(24),
            size_bytes: Some(100),
            format: Some("jpg".into()),
            download_available: false,
        };
        assert!(
            Sample::original_jpeg_from_metadata(
                Site::Yandere,
                1,
                Some(&valid),
                Some(md5),
                &metadata
            )
            .is_some()
        );
        assert!(
            Sample::original_jpeg_from_metadata(
                Site::Konachan,
                1,
                Some(&valid),
                Some(md5),
                &metadata
            )
            .is_none()
        );
        assert!(
            Sample::original_jpeg_from_metadata(Site::Yandere, 1, Some(&valid), None, &metadata)
                .is_none()
        );
        metadata.format = Some("png".into());
        assert!(
            Sample::original_jpeg_from_metadata(
                Site::Yandere,
                1,
                Some(&valid),
                Some(md5),
                &metadata
            )
            .is_none()
        );
        metadata.format = Some("jpeg".into());
        metadata.size_bytes = Some(MAX_ORIGINAL_BYTES as u64 + 1);
        assert!(
            Sample::original_jpeg_from_metadata(
                Site::Yandere,
                1,
                Some(&valid),
                Some(md5),
                &metadata
            )
            .is_none()
        );
        metadata.size_bytes = Some(100);
        metadata.width = Some(MAX_SAMPLE_DIMENSION + 1);
        assert!(
            Sample::original_jpeg_from_metadata(
                Site::Yandere,
                1,
                Some(&valid),
                Some(md5),
                &metadata
            )
            .is_none()
        );
    }
    #[tokio::test]
    #[ignore = "专项进度模拟需临时回环监听；普通离线组不申请监听权限"]
    async fn transport_reports_only_received_bounded_chunks_and_stops_after_declared_size() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (acknowledge, received) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap();
            let headers = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
            assert!(!headers.contains("authorization:") && !headers.contains("cookie:"));
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 6\r\nConnection: close\r\n\r\n").unwrap();
            stream.write_all(&[0xff, 0xd8, 0xff]).unwrap();
            stream.flush().unwrap();
            assert_eq!(
                received
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .unwrap(),
                3
            );
            stream.write_all(&[0, 0xff, 0xd9]).unwrap();
        });
        let client = Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap();
        let sample = Sample {
            site: Site::Yandere,
            url: Url::parse(&format!("http://{address}/sample")).unwrap(),
            post_id: 1,
            width: 1,
            height: 1,
            bytes: 6,
            md5: None,
            format: FileFormat::Jpeg,
        };
        let mut observations = Vec::new();
        let body = sample
            .read_with_progress(&client, |n| {
                observations.push(n);
                if n > 0 {
                    let _ = acknowledge.send(n);
                }
            })
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(observations, vec![0, 3, 6]);
        assert_eq!(body.len(), 6);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 7\r\nConnection: close\r\n\r\n1234567");
        });
        let sample = Sample {
            site: Site::Yandere,
            url: Url::parse(&format!("http://{address}/sample")).unwrap(),
            ..sample
        };
        let mut observations = Vec::new();
        assert_eq!(
            sample
                .read_with_progress(&client, |n| observations.push(n))
                .await
                .unwrap_err()
                .code,
            "response_too_large"
        );
        server.join().unwrap();
        assert_eq!(observations, vec![0]);
    }
    #[tokio::test]
    #[ignore = "专项模拟需监听临时回环端口；普通离线组不申请网络监听权限"]
    async fn transport_rejects_html_redirect_partial_and_wrong_bytes_without_credentials() {
        use std::io::{Read, Write};
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(2))
            .build()
            .unwrap();
        for (status, mime, body, valid) in [
            (200, "image/jpeg", vec![0xff, 0xd8, 0xff, 0], true),
            (200, "text/html", vec![0xff, 0xd8, 0xff, 0], false),
            (302, "image/jpeg", vec![0xff, 0xd8, 0xff, 0], false),
            (206, "image/jpeg", vec![0xff, 0xd8, 0xff, 0], false),
            (200, "image/jpeg", vec![0xff, 0xd8, 0xff, 0, 1], false),
            (200, "image/jpeg", b"html".to_vec(), false),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                let n = stream.read(&mut request).unwrap();
                let headers = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
                assert!(!headers.contains("authorization:") && !headers.contains("cookie:"));
                write!(stream,"HTTP/1.1 {status} Test\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nLocation: http://{address}/never-follow\r\nConnection: close\r\n\r\n",body.len()).unwrap();
                let _ = stream.write_all(&body);
            });
            // 测试模块可构造本地响应；应用只能经上面的固定HTTPS构造器取得Sample。
            let sample = Sample {
                site: Site::Yandere,
                url: Url::parse(&format!("http://{address}/sample")).unwrap(),
                post_id: 1,
                width: 1,
                height: 1,
                bytes: 4,
                md5: None,
                format: FileFormat::Jpeg,
            };
            let result = sample.read(&client).await;
            assert_eq!(result.is_ok(), valid, "HTTP {status}, {mime}");
            server.join().unwrap();
        }
    }
    #[test]
    fn sample_is_only_complete_bounded_yandere_jpeg_metadata() {
        let mut metadata = crate::providers::image_metadata::RawImageMetadata::default()
            .variants(1, 1)
            .unwrap()
            .remove(1);
        let url = "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%201%20sample%20tag.jpg";
        assert!(Sample::from_metadata(Site::Yandere, 1, Some(url), &metadata).is_none());
        metadata.width = Some(1500);
        metadata.height = Some(844);
        metadata.size_bytes = Some(366779);
        assert!(Sample::from_metadata(Site::Yandere, 1, Some(url), &metadata).is_some());
        assert!(Sample::from_metadata(Site::Konachan, 1, Some(url), &metadata).is_none());
        assert!(Sample::from_metadata(Site::Yandere, 2, Some(url), &metadata).is_none());
        metadata.size_bytes = Some(MAX_SAMPLE_BYTES as u64 + 1);
        assert!(Sample::from_metadata(Site::Yandere, 1, Some(url), &metadata).is_none());
    }
    #[test]
    fn unsafe_sample_urls_never_become_requests() {
        let valid = "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%201%20sample%20tag.jpg";
        for invalid in [
            valid.replace("https:", "http:"),
            valid.replace("files.yande.re", "other.invalid"),
            valid.replace("files.yande.re", "user:secret@files.yande.re"),
            format!("{valid}?token=x"),
            format!("{valid}#x"),
            valid.replace("tag.jpg", "%2Ffile.jpg"),
            valid.replace("tag.jpg", "tag.png"),
        ] {
            assert!(validate_url(&invalid, 1).is_err());
        }
    }
}
