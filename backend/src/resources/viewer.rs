//! 高清正文使用有界内存及共享配额的磁盘缓存，不以 IPC 传正文。
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewerVariant {
    Sample,
    Jpeg,
    Original,
}

pub(crate) fn budget(
    kind: ViewerVariant,
    format: crate::core::image::FileFormat,
) -> crate::core::image_policy::ImageBudget {
    crate::core::image_policy::viewer_budget(
        match kind {
            ViewerVariant::Sample => crate::core::image::VariantKind::Sample,
            ViewerVariant::Jpeg => crate::core::image::VariantKind::Jpeg,
            ViewerVariant::Original => crate::core::image::VariantKind::Original,
        },
        format,
    )
}
pub(crate) fn validate_body(
    body: &[u8],
    format: crate::core::image::FileFormat,
    expected: (u32, u32),
    kind: ViewerVariant,
) -> Result<(), AppError> {
    let invalid = || AppError::new("download_integrity", "高清正文尺寸或格式与声明不符");
    if !budget(kind, format).allows(body.len() as u64, expected.0, expected.1) {
        return Err(invalid());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(expected.0);
    limits.max_image_height = Some(expected.1);
    // 允许预算内16位RGBA PNG；该限制不是整个WebView进程的硬内存配额。
    limits.max_alloc = Some(
        if kind == ViewerVariant::Original {
            256
        } else {
            128
        } * 1024
            * 1024,
    );
    let framed = match format {
        crate::core::image::FileFormat::Jpeg => {
            body.starts_with(format.magic()) && body.ends_with(&[0xff, 0xd9])
        }
        crate::core::image::FileFormat::Png => {
            body.starts_with(format.magic())
                && body.ends_with(b"\x00\x00\x00\x00IEND\xae\x42\x60\x82")
        }
    };
    if !framed {
        return Err(invalid());
    }
    // 在整图像素分配前读取文件头；PNG构造时也使用同一维度／分配限制。
    let mut header =
        image::ImageReader::with_format(std::io::Cursor::new(body), format.decoder_format());
    header.limits(limits.clone());
    let actual = if format == crate::core::image::FileFormat::Png {
        use image::ImageDecoder;
        let png =
            image::codecs::png::PngDecoder::with_limits(std::io::Cursor::new(body), limits.clone())
                .map_err(|_| invalid())?;
        if png.is_apng().map_err(|_| invalid())? {
            return Err(AppError::new(
                "download_integrity",
                "当前高清查看只支持静态PNG",
            ));
        }
        png.dimensions()
    } else {
        header.into_dimensions().map_err(|_| invalid())?
    };
    if actual != expected {
        return Err(invalid());
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(body), format.decoder_format());
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|_| AppError::new("download_integrity", "高清正文无法完整解码"))?;
    if (decoded.width(), decoded.height()) != expected {
        return Err(invalid());
    }
    Ok(())
}
pub(super) fn cache_key(image: &providers::sample::Sample, kind: ViewerVariant) -> String {
    format!(
        "{}|{:?}|{:?}|{}|{}|{}|{}|{:?}|{}",
        image.site.name(),
        kind,
        image.format,
        image.post_id,
        image.width,
        image.height,
        image.bytes,
        image.md5,
        image.request_key()
    )
}
pub(super) async fn validate_loaded(
    body: Vec<u8>,
    sample: providers::sample::Sample,
    kind: ViewerVariant,
    validation: tokio::sync::OwnedSemaphorePermit,
) -> Result<Vec<u8>, AppError> {
    crate::runtime::spawn_blocking(move || {
        let _validation = validation;
        if body.len() as u64 != sample.bytes || body.len() > budget(kind, sample.format).bytes {
            return Err(AppError::new("contract", "高清正文与大小声明不符"));
        }
        if sample.md5.as_deref().is_some_and(|expected| {
            use md5::Digest;
            format!("{:x}", md5::Md5::digest(&body)) != expected
        }) {
            return Err(AppError::new(
                "download_integrity",
                "高清原文件摘要与声明不符",
            ));
        }
        validate_body(&body, sample.format, (sample.width, sample.height), kind)?;
        Ok(body)
    })
    .await
    .map_err(|_| AppError::contract())?
}
impl Resources {
    pub(super) async fn viewer_validation_permit(
        &self,
        lease: &Lease,
    ) -> Result<tokio::sync::OwnedSemaphorePermit, AppError> {
        let priority = *lease.priority.lock().expect("预览优先级锁");
        let validation = self.viewer_validation.clone();
        if priority == PreviewPriority::Prefetch {
            validation
                .try_acquire_owned()
                .map_err(|_| AppError::new("busy", "高清图片仍在处理，请稍后再试"))
        } else {
            validation
                .acquire_owned()
                .await
                .map_err(|_| AppError::cancelled())
        }
    }

    pub(super) fn cache_viewer(
        &self,
        lease: &Lease,
        key: String,
        body: &[u8],
    ) -> Result<(), AppError> {
        // 高清图可达数十 MiB，在锁外转换为共享切片，避免持全局资源表锁拷贝。
        let shared: std::sync::Arc<[u8]> = std::sync::Arc::from(body);
        let _entries = self.entries.lock().expect("资源表锁");
        if !(self.current(lease.entry.generation) && lease.entry.authorized())
            || !*lease.active.borrow()
        {
            return Err(AppError::cancelled());
        }
        self.viewer_cache
            .lock()
            .expect("高清缓存锁")
            .insert_shared(key, shared);
        Ok(())
    }

    pub fn acquire_viewer_sample(&self, token: &str) -> Result<String, AppError> {
        self.acquire_viewer_image(token, ViewerVariant::Sample)
    }
    pub fn acquire_viewer_image(
        &self,
        token: &str,
        kind: ViewerVariant,
    ) -> Result<String, AppError> {
        self.acquire_viewer_with_priority(token, kind, PreviewPriority::Visible)
    }

    pub fn acquire_viewer_with_priority(
        &self,
        token: &str,
        kind: ViewerVariant,
        priority: PreviewPriority,
    ) -> Result<String, AppError> {
        if token.len() > 128 {
            return Err(AppError::contract());
        }
        let entries = self.entries.lock().expect("资源表锁");
        let parent = entries
            .get(token)
            .filter(|entry| {
                self.current(entry.generation) && matches!(entry.source, Source::Remote(_))
            })
            .ok_or_else(|| AppError::new("resource_denied", "图片标识已失效"))?;
        let images = match kind {
            ViewerVariant::Sample => &self.samples,
            ViewerVariant::Jpeg => &self.jpegs,
            ViewerVariant::Original => &self.originals,
        };
        let sample = images
            .lock()
            .expect("高清预览元数据锁")
            .get(token)
            .cloned()
            .ok_or_else(|| AppError::new("sample_unavailable", "此图片没有已验证的所选高清变体"))?;
        let valid_post = self
            .posts
            .lock()
            .expect("图片元数据锁")
            .get(token)
            .is_some_and(|post| post.site == sample.site && post.post_id == sample.post_id);
        if !valid_post
            || !budget(kind, sample.format).allows(sample.bytes, sample.width, sample.height)
            || (kind != ViewerVariant::Original
                && sample.format != crate::core::image::FileFormat::Jpeg)
            || (kind == ViewerVariant::Original && sample.md5.is_none())
        {
            return Err(AppError::new(
                "sample_unavailable",
                "高清图片超过当前显示预算或声明不完整",
            ));
        }
        // 后台只预取有限的 JPEG 正文，原图继续由用户按需打开。
        if priority == PreviewPriority::Prefetch
            && (kind == ViewerVariant::Original
                || sample.bytes > 8 * 1024 * 1024
                || u64::from(sample.width) * u64::from(sample.height) > 8 * 1024 * 1024)
        {
            return Err(AppError::new(
                "sample_unavailable",
                "此高清图片超出预取预算",
            ));
        }
        let mut leases = self.leases.lock().expect("预览租约锁");
        if leases.entries.len() >= MAX_PREVIEW_LEASES
            || leases.entries.values().any(|lease| {
                matches!(lease.entry.source, Source::ViewerImage { .. })
                    && *lease.priority.lock().expect("预览优先级锁") == priority
            })
        {
            return Err(AppError::new("busy", "一次只能加载一张高清图片"));
        }
        let sequence = leases.next;
        leases.next = sequence
            .checked_add(1)
            .ok_or_else(|| AppError::new("busy", "资源序列已耗尽"))?;
        let resource = format!("{token}~{sequence}");
        let (active, _) = watch::channel(true);
        leases.entries.insert(
            resource.clone(),
            Arc::new(Lease {
                entry: Arc::new(Entry {
                    authority: None,
                    generation: parent.generation,
                    source: Source::ViewerImage {
                        image: sample,
                        kind,
                    },
                    read_lock: AsyncMutex::new(()),
                }),
                parent_entry: Some(Arc::clone(parent)),
                active,
                priority: Arc::new(Mutex::new(priority)),
                priority_revision: Mutex::new(0),
                failure: Mutex::new(None),
            }),
        );
        Ok(resource)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn viewer_metadata_cannot_cross_sites_even_with_the_same_post_id() {
        let (r, token, _) = fixture();
        r.samples.lock().unwrap().get_mut(&token).unwrap().site = crate::core::Site::Konachan;
        assert_eq!(
            r.acquire_viewer_sample(&token).unwrap_err().code,
            "sample_unavailable"
        );
        assert_eq!(r.preview_read_stats().viewer_sample_leases, Some(0));
    }
    #[test]
    fn original_jpeg_and_png_share_bounded_expanded_budget() {
        use crate::core::image::FileFormat;
        for kind in [
            ViewerVariant::Sample,
            ViewerVariant::Jpeg,
            ViewerVariant::Original,
        ] {
            for format in [FileFormat::Jpeg, FileFormat::Png] {
                let limits = budget(kind, format);
                let large = kind == ViewerVariant::Original;
                assert_eq!(limits.allows(9_343_190, 4962, 3508), large);
                assert_eq!(limits.allows(16 * 1024 * 1024, 6144, 4096), large);
                for (bytes, width, height) in [
                    (100 * 1024 * 1024 + 1, 32, 24),
                    (1, 16385, 1),
                    (1, 8192, 4097),
                    (0, 32, 24),
                    (1, 0, 24),
                ] {
                    assert!(!limits.allows(bytes, width, height));
                }
            }
        }
    }
    #[test]
    fn larger_jpeg_actual_header_and_complete_decode_use_variant_budget() {
        use crate::core::image::FileFormat;
        let image = image::RgbImage::from_pixel(4962, 3508, image::Rgb([72, 114, 159]));
        let mut body = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut body, 80)
            .encode_image(&image)
            .unwrap();
        assert!(
            validate_body(
                &body,
                FileFormat::Jpeg,
                (4962, 3508),
                ViewerVariant::Original
            )
            .is_ok()
        );
        for kind in [ViewerVariant::Sample, ViewerVariant::Jpeg] {
            assert!(validate_body(&body, FileFormat::Jpeg, (4962, 3508), kind).is_err());
        }
        assert!(
            validate_body(
                &body,
                FileFormat::Jpeg,
                (4961, 3508),
                ViewerVariant::Original
            )
            .is_err()
        );
        body.truncate(body.len() / 2);
        assert!(
            validate_body(
                &body,
                FileFormat::Jpeg,
                (4962, 3508),
                ViewerVariant::Original
            )
            .is_err()
        );
    }
    #[test]
    fn actual_png_header_is_checked_before_full_decode_and_never_expands_display_budget() {
        use crate::core::image::FileFormat;
        let (_, _, png) = with_variant(ViewerVariant::Original, FileFormat::Png);
        assert!(validate_body(&png, FileFormat::Png, (32, 24), ViewerVariant::Original).is_ok());
        let mut broken = png.clone();
        let idat = broken
            .windows(4)
            .position(|bytes| bytes == b"IDAT")
            .unwrap();
        broken[idat + 6] ^= 0xff;
        assert_eq!(
            image::ImageReader::with_format(std::io::Cursor::new(&broken), image::ImageFormat::Png)
                .into_dimensions()
                .unwrap(),
            (32, 24)
        );
        assert!(
            validate_body(&broken, FileFormat::Png, (16, 16), ViewerVariant::Original)
                .unwrap_err()
                .message
                .contains("尺寸")
        );
        assert!(
            validate_body(&broken, FileFormat::Png, (32, 24), ViewerVariant::Original)
                .unwrap_err()
                .message
                .contains("完整解码")
        );
        assert!(
            validate_body(
                &png[..33],
                FileFormat::Png,
                (32, 24),
                ViewerVariant::Original
            )
            .is_err()
        );
        for expected in [(4097, 1), (1, 4097), (0, 24), (32, 0)] {
            assert!(
                validate_body(&png, FileFormat::Png, expected, ViewerVariant::Original).is_err()
            );
        }
        assert!(validate_body(&png, FileFormat::Jpeg, (32, 24), ViewerVariant::Original).is_err());
    }
    #[test]
    fn static_alpha_and_sixteen_bit_png_are_bounded_and_animated_png_is_not_opened() {
        use crate::core::image::FileFormat;
        for image in [
            image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
                2,
                2,
                image::Rgba([255, 0, 0, 128]),
            )),
            image::DynamicImage::ImageRgba16(image::ImageBuffer::from_pixel(
                2,
                2,
                image::Rgba([65535u16, 0, 0, 32768]),
            )),
        ] {
            let mut cursor = std::io::Cursor::new(Vec::new());
            image
                .write_to(&mut cursor, image::ImageFormat::Png)
                .unwrap();
            assert!(
                validate_body(
                    &cursor.into_inner(),
                    FileFormat::Png,
                    (2, 2),
                    ViewerVariant::Original
                )
                .is_ok()
            );
        }
        let animated = include_bytes!("../../fixtures/viewer-animation.png");
        assert!(
            image::codecs::png::PngDecoder::new(std::io::Cursor::new(animated))
                .unwrap()
                .is_apng()
                .unwrap()
        );
        assert!(
            validate_body(animated, FileFormat::Png, (2, 2), ViewerVariant::Original)
                .unwrap_err()
                .message
                .contains("静态PNG")
        );
    }

    fn sample_fixture() -> (providers::ParsedPost, Vec<u8>) {
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
            .write_to(&mut cursor, image::ImageFormat::Jpeg)
            .unwrap();
        let body = cursor.into_inner();
        let mut raw: serde_json::Value =
            serde_json::from_slice(include_bytes!("../../fixtures/yandere-api-v2.json")).unwrap();
        let mut post = raw["posts"][0].clone();
        let id = post["id"].as_u64().unwrap();
        post["sample_url"] = serde_json::json!(format!(
            "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%20{id}%20sample%20fixture.jpg"
        ));
        post["sample_width"] = serde_json::json!(32);
        post["sample_height"] = serde_json::json!(24);
        post["sample_file_size"] = serde_json::json!(body.len());
        raw["posts"] = serde_json::json!([post]);
        let parsed = providers::lookup::parse_api(
            &serde_json::to_vec(&raw).unwrap(),
            crate::storage::FavoriteKey {
                site: crate::core::Site::Yandere,
                post_id: id as i64,
            },
            crate::core::Rating::All,
        )
        .unwrap();
        (parsed, body)
    }

    fn fixture() -> (Resources, String, Vec<u8>) {
        let (parsed, body) = sample_fixture();
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        let post = r
            .register_lookup(1, *r.lookup.borrow(), parsed, false)
            .unwrap();
        (r, post.preview_token, body)
    }

    #[tokio::test]
    async fn list_continuation_preserves_viewer_read_until_its_post_is_evicted() {
        use crate::core::{ConnectionPath, Mode, Rating, SearchSpec, Site};

        let (parsed, body) = sample_fixture();
        let r = Resources::new().unwrap();
        r.begin(1).unwrap();
        let spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
        let page = r
            .register_list(
                &spec,
                1,
                Mode::Live,
                providers::ProviderPage {
                    posts: vec![parsed],
                    connection: ConnectionPath::Api,
                    fallback_reason: None,
                    has_next: Some(true),
                },
            )
            .unwrap();
        let token = &page.posts[0].preview_token;
        let resource = r.acquire_viewer_sample(token).unwrap();

        // 页尾预取在详情高清读取期间续用同一列表代次。
        let expected = body.clone();
        let retained = std::slice::from_ref(token);
        let (actual, _) = r
            .read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async {
                    r.continue_list(1, retained).unwrap();
                    Ok(body)
                },
            )
            .await
            .unwrap();
        assert_eq!(actual, expected);
        assert!(r.lease_active(&resource));
        assert_eq!(r.acquire_viewer_sample(token).unwrap_err().code, "busy");

        r.continue_list(1, &[]).unwrap();
        assert!(!r.lease_active(&resource));
        assert!(r.read(&resource).await.is_err());
        assert!(r.acquire_viewer_sample(token).is_err());
    }
    fn with_variant(
        kind: ViewerVariant,
        format: crate::core::image::FileFormat,
    ) -> (Resources, String, Vec<u8>) {
        use crate::core::image::{ImageVariant, VariantKind};
        let (r, token, jpeg) = fixture();
        let body = if format == crate::core::image::FileFormat::Png {
            let mut cursor = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
                .write_to(&mut cursor, image::ImageFormat::Png)
                .unwrap();
            cursor.into_inner()
        } else {
            jpeg
        };
        let post_id = r.trusted_live_post(&token).unwrap().post_id;
        let metadata = ImageVariant {
            kind: if kind == ViewerVariant::Jpeg {
                VariantKind::Jpeg
            } else {
                VariantKind::Original
            },
            width: Some(32),
            height: Some(24),
            size_bytes: Some(body.len() as u64),
            format: Some(format.extension().into()),
            download_available: true,
        };
        let image = if kind == ViewerVariant::Jpeg {
            let url = format!(
                "https://files.yande.re/jpeg/0123456789abcdef0123456789abcdef/yande.re%20{post_id}%20fixture.jpg"
            );
            providers::sample::Sample::jpeg_from_metadata(
                crate::core::Site::Yandere,
                post_id,
                Some(&url),
                &metadata,
            )
            .unwrap()
        } else {
            use md5::Digest;
            let hash = format!("{:x}", md5::Md5::digest(&body));
            let url = format!(
                "https://files.yande.re/image/{hash}/yande.re%20{post_id}%20fixture.{}",
                format.extension()
            );
            providers::sample::Sample::original_from_metadata(
                crate::core::Site::Yandere,
                post_id,
                Some(&url),
                Some(&hash),
                &metadata,
            )
            .unwrap()
        };
        if kind == ViewerVariant::Jpeg {
            r.jpegs.lock().unwrap().insert(token.clone(), image);
        } else {
            r.originals.lock().unwrap().insert(token.clone(), image);
        }
        (r, token, body)
    }

    #[tokio::test]
    async fn revisiting_validated_viewer_avoids_network_but_not_permission_checks() {
        let (r, token, body) = fixture();
        let first = r.acquire_viewer_sample(&token).unwrap();
        r.read_with_fetch(
            &first,
            |_| async { Err(AppError::contract()) },
            |_| async { Ok(body.clone()) },
        )
        .await
        .unwrap();
        r.release_preview(&first);
        let second = r.acquire_viewer_sample(&token).unwrap();
        let (cached, _) = r
            .read_with_fetch(
                &second,
                |_| async { Err(AppError::contract()) },
                |_| async { panic!("缓存命中不应联网") },
            )
            .await
            .unwrap();
        assert_eq!(cached, body);
        assert_eq!(r.preview_read_stats().network_attempts, 1);
        r.release_preview(&second);
        assert_eq!(r.read(&second).await.unwrap_err().code, "resource_denied");
        // 声明变化不能命中原有校验结果。
        r.samples.lock().unwrap().get_mut(&token).unwrap().bytes += 1;
        let changed = r.acquire_viewer_sample(&token).unwrap();
        assert!(
            r.read_with_fetch(
                &changed,
                |_| async { Err(AppError::contract()) },
                |_| async { Ok(body.clone()) }
            )
            .await
            .is_err()
        );
        r.release_preview(&changed);
        r.clear_preview_cache().await.unwrap();
        assert_eq!(r.viewer_cache.lock().unwrap().usage(), (0, 0));
        assert!(r.acquire_viewer_sample(&token).is_err());
    }

    #[tokio::test]
    async fn viewer_disk_cache_survives_restart_for_each_display_variant_without_reviving_leases() {
        use crate::core::image::FileFormat;
        for (kind, format) in [
            (ViewerVariant::Sample, FileFormat::Jpeg),
            (ViewerVariant::Jpeg, FileFormat::Jpeg),
            (ViewerVariant::Original, FileFormat::Jpeg),
            (ViewerVariant::Original, FileFormat::Png),
        ] {
            let directory = disk::TestDirectory::new();
            let (r, token, body) = with_variant(kind, format);
            r.enable_disk_cache(directory.0.clone(), 5).unwrap();
            let first = r.acquire_viewer_image(&token, kind).unwrap();
            r.read_with_fetch(
                &first,
                |_| async { Err(AppError::contract()) },
                |_| async { Ok(body.clone()) },
            )
            .await
            .unwrap();
            r.disk_cache().unwrap().check().await.unwrap();
            r.release_preview(&first);
            r.stop_disk_cache_fixture();
            let (fresh, token, expected) = with_variant(kind, format);
            fresh.enable_disk_cache(directory.0.clone(), 5).unwrap();
            let resource = fresh.acquire_viewer_image(&token, kind).unwrap();
            let result = fresh
                .read_with_fetch(
                    &resource,
                    |_| async { panic!("高清磁盘命中不能读取缩略图") },
                    |_| async { panic!("高清磁盘命中不能联网") },
                )
                .await
                .unwrap();
            assert_eq!(result.0, expected);
            assert_eq!(fresh.preview_read_stats().disk_hits, 1);
            assert_eq!(fresh.preview_read_stats().network_attempts, 0);
            fresh.release_preview(&resource);
            assert!(fresh.read(&resource).await.is_err());
            fresh.clear_preview_cache().await.unwrap();
            fresh.stop_disk_cache_fixture();
        }
    }

    #[tokio::test]
    async fn invalid_cached_viewer_is_revalidated_evicted_and_replaced_once() {
        let directory = disk::TestDirectory::new();
        let (r, token, body) = fixture();
        r.enable_disk_cache(directory.0.clone(), 5).unwrap();
        let resource = r.acquire_viewer_sample(&token).unwrap();
        let sample = r.samples.lock().unwrap().get(&token).unwrap().clone();
        let key = disk::viewer_key(&cache_key(&sample, ViewerVariant::Sample), sample.format);
        let lease = r
            .leases
            .lock()
            .unwrap()
            .entries
            .get(&resource)
            .unwrap()
            .clone();
        let validity = disk::WriteValidity {
            authority: None,
            generation: r.generation.subscribe(),
            expected: 1,
            active: lease.active.subscribe(),
        };
        r.disk_cache()
            .unwrap()
            .put(key, vec![0xff, 0xd8, 0xff, 0], validity)
            .await
            .unwrap();
        let loaded = r
            .read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async { Ok(body.clone()) },
            )
            .await
            .unwrap();
        assert_eq!(loaded.0, body);
        assert_eq!(r.preview_read_stats().network_attempts, 1);
        r.viewer_cache.lock().unwrap().clear();
        r.read_with_fetch(
            &resource,
            |_| async { panic!("不读缩略图") },
            |_| async { panic!("已修复的磁盘缓存不能再次联网") },
        )
        .await
        .unwrap();
        assert_eq!(r.preview_read_stats().disk_hits, 1);
        r.release_preview(&resource);
        let cache = r.disk.lock().unwrap().take().unwrap();
        Arc::try_unwrap(cache).ok().unwrap().stop();
    }

    #[tokio::test]
    async fn jpeg_and_original_png_use_actual_mime_complete_decode_and_original_digest() {
        use crate::core::image::FileFormat;
        for (kind, format) in [
            (ViewerVariant::Jpeg, FileFormat::Jpeg),
            (ViewerVariant::Original, FileFormat::Jpeg),
            (ViewerVariant::Original, FileFormat::Png),
        ] {
            let (r, token, body) = with_variant(kind, format);
            let resource = r.acquire_viewer_image(&token, kind).unwrap();
            assert_eq!(r.acquire_viewer_sample(&token).unwrap_err().code, "busy");
            let (actual, mime) = r
                .read_with_fetch(
                    &resource,
                    |_| async { Err(AppError::contract()) },
                    |_| async { Ok(body.clone()) },
                )
                .await
                .unwrap();
            assert_eq!(actual, body);
            assert_eq!(mime, format.mime());
            assert_eq!(r.preview_read_stats().memory_cache_bytes, Some(0));
            r.release_preview(&resource);
            if kind == ViewerVariant::Original {
                r.originals.lock().unwrap().get_mut(&token).unwrap().md5 = Some("0".repeat(32));
                let resource = r.acquire_viewer_image(&token, kind).unwrap();
                assert_eq!(
                    r.read_with_fetch(
                        &resource,
                        |_| async { Err(AppError::contract()) },
                        |_| async { Ok(body.clone()) }
                    )
                    .await
                    .unwrap_err()
                    .code,
                    "download_integrity"
                );
                r.release_preview(&resource);
            }
        }
    }

    #[test]
    fn variants_use_scoped_display_budgets_and_reject_untrusted_or_missing_identity() {
        use crate::core::image::FileFormat;
        for kind in [ViewerVariant::Jpeg, ViewerVariant::Original] {
            let (r, token, _) = with_variant(kind, FileFormat::Jpeg);
            let images = if kind == ViewerVariant::Jpeg {
                &r.jpegs
            } else {
                &r.originals
            };
            images.lock().unwrap().get_mut(&token).unwrap().width =
                budget(kind, FileFormat::Jpeg).dimension + 1;
            assert!(r.acquire_viewer_image(&token, kind).is_err());
            images.lock().unwrap().get_mut(&token).unwrap().width = 32;
            images.lock().unwrap().get_mut(&token).unwrap().post_id += 1;
            assert!(r.acquire_viewer_image(&token, kind).is_err());
            images.lock().unwrap().get_mut(&token).unwrap().post_id -= 1;
            let lease = r.acquire_viewer_image(&token, kind).unwrap();
            assert!(r.acquire_viewer_image(&token, kind).is_err());
            r.release_preview(&lease);
            if kind == ViewerVariant::Original {
                let bytes = images.lock().unwrap().get(&token).unwrap().bytes;
                images.lock().unwrap().get_mut(&token).unwrap().bytes = 100 * 1024 * 1024 + 1;
                assert!(r.acquire_viewer_image(&token, kind).is_err());
                images.lock().unwrap().get_mut(&token).unwrap().bytes = bytes;
                images.lock().unwrap().get_mut(&token).unwrap().md5 = None;
                assert!(r.acquire_viewer_image(&token, kind).is_err());
            }
            r.begin(2).unwrap();
            assert!(r.acquire_viewer_image(&token, kind).is_err());
        }
        assert!(serde_json::from_str::<ViewerVariant>("\"preview\"").is_err());
        assert!(serde_json::from_str::<ViewerVariant>("\"arbitrary-url\"").is_err());
    }
    #[tokio::test]
    async fn viewer_sample_is_explicit_single_leased_bounded_and_revoked_with_lookup() {
        let (r, token, _) = fixture();
        let resource = r.acquire_viewer_sample(&token).unwrap();
        assert_eq!(r.acquire_viewer_sample(&token).unwrap_err().code, "busy");
        let preview = r.acquire_preview(&token).unwrap();
        assert_eq!(r.preview_read_stats().viewer_sample_leases, Some(1));
        r.release_preview(&resource);
        r.release_preview(&preview);
        r.samples.lock().unwrap().get_mut(&token).unwrap().width = 4097;
        assert_eq!(
            r.acquire_viewer_sample(&token).unwrap_err().code,
            "sample_unavailable"
        );
        r.samples.lock().unwrap().get_mut(&token).unwrap().width = 32;
        r.samples.lock().unwrap().get_mut(&token).unwrap().bytes =
            providers::sample::MAX_SAMPLE_BYTES as u64 + 1;
        assert_eq!(
            r.acquire_viewer_sample(&token).unwrap_err().code,
            "sample_unavailable"
        );
        r.samples.lock().unwrap().get_mut(&token).unwrap().bytes = 1;
        let resource = r.acquire_viewer_sample(&token).unwrap();
        r.cancel_lookup();
        assert!(r.read(&resource).await.is_err());
        assert!(r.acquire_viewer_sample(&token).is_err());
        assert_eq!(r.preview_read_stats().viewer_sample_leases, Some(0));
    }
    #[tokio::test]
    async fn background_viewer_is_bounded_and_warms_the_foreground_cache() {
        let (r, token, body) = fixture();
        let background = r
            .acquire_viewer_with_priority(&token, ViewerVariant::Sample, PreviewPriority::Prefetch)
            .unwrap();
        let foreground = r.acquire_viewer_sample(&token).unwrap();
        assert_eq!(
            r.acquire_viewer_with_priority(
                &token,
                ViewerVariant::Sample,
                PreviewPriority::Prefetch
            )
            .unwrap_err()
            .code,
            "busy"
        );
        r.set_preview_priority(&background, PreviewPriority::Visible, 1)
            .unwrap();
        let (started, waiting) = tokio::sync::oneshot::channel();
        let (resume, held) = tokio::sync::oneshot::channel();
        let prefetch = r.read_with_fetch(
            &background,
            |_| async { panic!("不读缩略图") },
            |_| async {
                started.send(()).unwrap();
                held.await.unwrap();
                Ok(body.clone())
            },
        );
        let visible = async {
            waiting.await.unwrap();
            resume.send(()).unwrap();
            r.read_with_fetch(
                &foreground,
                |_| async { panic!("不读缩略图") },
                |_| async { panic!("当前图应复用同一高清读取") },
            )
            .await
        };
        let (prefetched, visible) = tokio::join!(prefetch, visible);
        assert_eq!(prefetched.unwrap().0, body);
        assert_eq!(visible.unwrap().0, body);
        assert_eq!(r.preview_read_stats().network_attempts, 1);
        r.release_preview(&background);
        r.cancel_lookup();
        assert!(r.read(&foreground).await.is_err());
    }

    #[tokio::test]
    async fn viewer_body_requires_full_decode_and_exact_declaration_without_thumbnail_cache() {
        let (r, token, body) = fixture();
        let resource = r.acquire_viewer_sample(&token).unwrap();
        let expected = body.clone();
        let (actual, mime) = r
            .read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async move { Ok(body) },
            )
            .await
            .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(mime, "image/jpeg");
        assert_eq!(r.preview_read_stats().memory_cache_bytes, Some(0));
        assert_eq!(r.preview_read_stats().viewer_validation_active, Some(0));
        r.viewer_cache.lock().unwrap().clear();
        let broken = vec![0; expected.len()];
        assert_eq!(
            r.read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async move { Ok(broken) }
            )
            .await
            .unwrap_err()
            .code,
            "download_integrity"
        );
        assert_eq!(
            r.preview_failure(&resource).unwrap(),
            Some(PreviewFailure::Response)
        );
        assert_eq!(
            r.read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async { Ok(vec![0]) }
            )
            .await
            .unwrap_err()
            .code,
            "contract"
        );
        r.release_preview(&resource);
    }
    #[tokio::test]
    async fn release_lookup_cancel_and_query_change_drop_inflight_sample_fetch_and_its_permit() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Dropped(Arc<AtomicBool>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        for (kind, action) in [
            ViewerVariant::Sample,
            ViewerVariant::Jpeg,
            ViewerVariant::Original,
        ]
        .into_iter()
        .flat_map(|kind| (0..3).map(move |action| (kind, action)))
        {
            // 专用JPEG仅允许JPEG，原文件用PNG覆盖不同解码格式的取消。
            let (r, token, _) = match kind {
                ViewerVariant::Sample => fixture(),
                ViewerVariant::Jpeg => with_variant(kind, crate::core::image::FileFormat::Jpeg),
                ViewerVariant::Original => with_variant(kind, crate::core::image::FileFormat::Png),
            };
            let resource = r.acquire_viewer_image(&token, kind).unwrap();
            let (started, ready) = tokio::sync::oneshot::channel();
            let dropped = Arc::new(AtomicBool::new(false));
            let marker = dropped.clone();
            let reading = r.read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async move {
                    let _dropped = Dropped(marker);
                    let _ = started.send(());
                    std::future::pending::<Result<Vec<u8>, AppError>>().await
                },
            );
            let cancel = async {
                ready.await.unwrap();
                match action {
                    0 => r.release_preview(&resource),
                    1 => r.cancel_lookup(),
                    _ => {
                        r.begin(2).unwrap();
                    }
                }
            };
            let (result, _) = tokio::join!(reading, cancel);
            assert_eq!(result.unwrap_err().code, "cancelled");
            assert!(dropped.load(Ordering::SeqCst));
            assert_eq!(r.viewer_validation.available_permits(), 1);
            assert_eq!(r.preview_read_stats().viewer_sample_leases, Some(0));
        }
    }
    #[tokio::test]
    async fn occupied_actual_validation_permit_pauses_prefetch_before_network() {
        let (r, token, body) = fixture();
        let resource = r
            .acquire_viewer_with_priority(&token, ViewerVariant::Sample, PreviewPriority::Prefetch)
            .unwrap();
        let permit = r.viewer_validation.clone().try_acquire_owned().unwrap();
        let calls = std::sync::atomic::AtomicU32::new(0);
        let result = r
            .read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async {
                    calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Ok(body.clone())
                },
            )
            .await;
        assert_eq!(result.unwrap_err().code, "busy");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(permit);
        assert!(
            r.read_with_fetch(
                &resource,
                |_| async { Err(AppError::contract()) },
                |_| async { Ok(body) }
            )
            .await
            .is_ok()
        );
    }
}
