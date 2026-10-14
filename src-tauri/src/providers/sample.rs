//! 仅已核验的yande.re API Sample与专用JPEG；地址留在Rust，正文不经过IPC。
use crate::core::{AppError, Site, image::ImageVariant};
use reqwest::{Client, Url};

pub const MAX_SAMPLE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_SAMPLE_DIMENSION: u32 = 16384;
pub const MAX_SAMPLE_PIXELS: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Sample {
    url: Url,
    pub(crate) post_id: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bytes: u64,
}

pub fn validate_url(raw: &str, post_id: u64) -> Result<Url, AppError> {
    validate_variant_url(raw, post_id, false)
}
pub fn validate_jpeg_url(raw: &str, post_id: u64) -> Result<Url, AppError> {
    validate_variant_url(raw, post_id, true)
}
fn validate_variant_url(raw: &str, post_id: u64, jpeg: bool) -> Result<Url, AppError> {
    let denied = || {
        AppError::new(
            if jpeg {
                "jpeg_unavailable"
            } else {
                "sample_unavailable"
            },
            "JPEG地址尚未验证或不受支持",
        )
    };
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
        || path[1] != if jpeg { "jpeg" } else { "sample" }
        || path[2].len() != 32
        || !path[2].bytes().all(|byte| byte.is_ascii_hexdigit())
        || !path[3].starts_with(&if jpeg {
            format!("yande.re%20{post_id}%20")
        } else {
            format!("yande.re%20{post_id}%20sample%20")
        })
        || !path[3].ends_with(".jpg")
        || ["%2f", "%5c", "%00", "%0d", "%0a"]
            .iter()
            .any(|part| path[3].to_ascii_lowercase().contains(part))
    {
        return Err(denied());
    }
    Ok(url)
}

impl Sample {
    pub fn from_metadata(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        metadata: &ImageVariant,
    ) -> Option<Self> {
        Self::from_variant(site, post_id, raw, metadata, false)
    }
    pub fn jpeg_from_metadata(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        metadata: &ImageVariant,
    ) -> Option<Self> {
        Self::from_variant(site, post_id, raw, metadata, true)
    }
    fn from_variant(
        site: Site,
        post_id: u64,
        raw: Option<&str>,
        metadata: &ImageVariant,
        jpeg: bool,
    ) -> Option<Self> {
        if site != Site::Yandere
            || metadata.kind
                != if jpeg {
                    crate::core::image::VariantKind::Jpeg
                } else {
                    crate::core::image::VariantKind::Sample
                }
        {
            return None;
        }
        let (width, height, bytes) = (metadata.width?, metadata.height?, metadata.size_bytes?);
        if width == 0
            || height == 0
            || width > MAX_SAMPLE_DIMENSION
            || height > MAX_SAMPLE_DIMENSION
            || u64::from(width) * u64::from(height) > MAX_SAMPLE_PIXELS
            || bytes == 0
            || bytes > MAX_SAMPLE_BYTES as u64
        {
            return None;
        }
        Some(Self {
            url: validate_variant_url(raw?, post_id, jpeg).ok()?,
            post_id,
            width,
            height,
            bytes,
        })
    }
    pub fn request_key(&self) -> &str {
        self.url.as_str()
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
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if response.status() != reqwest::StatusCode::OK || !mime.eq_ignore_ascii_case("image/jpeg")
        {
            return Err(AppError::new(
                "download_integrity",
                "图片未返回完整JPEG正文",
            ));
        }
        let body =
            super::bounded_body_with_progress(response, self.bytes as usize, progress).await?;
        if body.len() as u64 != self.bytes || !body.starts_with(&[0xff, 0xd8, 0xff]) {
            return Err(AppError::new(
                "download_integrity",
                "JPEG长度或格式与源站声明不符",
            ));
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            url: Url::parse(&format!("http://{address}/sample")).unwrap(),
            post_id: 1,
            width: 1,
            height: 1,
            bytes: 6,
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
                url: Url::parse(&format!("http://{address}/sample")).unwrap(),
                post_id: 1,
                width: 1,
                height: 1,
                bytes: 4,
            };
            let result = sample.read(&client).await;
            assert_eq!(result.is_ok(), valid, "HTTP {status}, {mime}");
            server.join().unwrap();
        }
    }
    #[test]
    fn sample_is_only_complete_bounded_yandere_jpeg_metadata() {
        let mut metadata = crate::core::image::RawImageMetadata::default()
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
