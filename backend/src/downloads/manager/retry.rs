//! 明确重试只使用当前可信正文声明及原任务目录；提交未知先核验，不覆盖已有文件。
use super::{Downloads, SaveSource};
use crate::{
    core::AppError, downloads::FileVariant, resources::Resources,
    storage::download_tasks::DownloadTask,
};
use std::{path::PathBuf, sync::Arc};

impl Downloads {
    pub async fn retry(
        self: &Arc<Self>,
        resources: Arc<Resources>,
        id: i64,
        token: String,
    ) -> Result<DownloadTask, AppError> {
        let saved_post = resources.own_saved_post(&token);
        // 先接管临时资源；拒绝不安全标识时也由RAII精确释放，不遗留重开租约。
        crate::downloads::validate_ipc_task_id(id)?;
        let (source, path) = self.prepare_retry(&resources, id, &token).await?;
        // 新任务留存旧记录，仍受两任务槽、1000条记录与原子不覆盖提交约束。
        self.start_file_at(resources, token, source, Some(path), saved_post)
            .await
    }
    async fn prepare_retry(
        &self,
        resources: &Resources,
        id: i64,
        token: &str,
    ) -> Result<(SaveSource, PathBuf), AppError> {
        let old = self.storage.download_task(id).await?;
        let post = resources.trusted_live_post(token)?;
        if post.site != old.site || post.post_id != old.post_id {
            return Err(AppError::cancelled());
        }
        let path = self.task_path(&old)?;
        let source = match old.variant.as_str() {
            "preview" => SaveSource::preview(),
            "sample" => SaveSource {
                image: Some(resources.trusted_sample(token)?),
                variant: FileVariant::Sample,
            },
            "jpeg" => SaveSource {
                image: Some(resources.trusted_jpeg(token)?),
                variant: FileVariant::Jpeg,
            },
            "original" => SaveSource {
                image: Some(resources.trusted_original(token)?),
                variant: FileVariant::Original,
            },
            _ => return Err(AppError::new("download_legacy", "原下载变体尚未验证")),
        };
        if source
            .image
            .as_ref()
            .is_some_and(|image| image.format != old.format)
        {
            return Err(AppError::new(
                "download_format_changed",
                "当前原文件格式已变化，未重放原记录",
            ));
        }
        // 不沿用列表回执；在当前授权目录实际核验，损坏／清理失败或在途工作均阻断。
        let checked = self.verify(id).await?;
        if checked.state != "paused"
            || checked.needs_verification
            || checked.error_code.as_deref() != Some("file_missing")
        {
            return Err(AppError::new(
                "download_retry_unavailable",
                "文件已存在或结果未明确，未重新保存",
            ));
        }
        Ok((source, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{Rating, SearchSpec, Site},
        storage::Storage,
    };
    use sha2::{Digest, Sha256};
    use std::fs;

    struct Fixture {
        root: PathBuf,
        manager: Arc<Downloads>,
        resources: Arc<Resources>,
        token: String,
        id: u64,
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "animewallpaper-retry-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&root).unwrap();
            let root = crate::platform::files::canonical_path(&root).unwrap();
            let storage = Storage::start(root.join("data")).unwrap();
            let directory = root.join("saved-previews");
            fs::create_dir(&directory).unwrap();
            let resources = Arc::new(Resources::new().unwrap());
            resources.begin(1).unwrap();
            let item = crate::providers::parse_list(
                include_bytes!("../../../fixtures/yandere-safe.json"),
                &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
            )
            .unwrap()
            .remove(0);
            let post = resources.register_lookup(1, 0, item, false).unwrap();
            Self {
                root,
                manager: Arc::new(Downloads::new(storage, directory)),
                resources,
                token: post.preview_token,
                id: post.post_id,
            }
        }
        async fn paused(&self, directory: &std::path::Path) -> DownloadTask {
            let task = self
                .manager
                .storage
                .create_download(
                    Site::Yandere,
                    self.id,
                    directory
                        .join(format!("yandere-{}-preview.jpg", self.id))
                        .to_str()
                        .unwrap()
                        .into(),
                )
                .await
                .unwrap();
            self.manager
                .storage
                .finish_download(task, false, Some("interrupted".into()))
                .await
                .unwrap()
        }
    }
    #[tokio::test]
    async fn retry_failure_releases_its_temporary_saved_post_without_network() {
        for id in [999, 0, -1, 9_007_199_254_740_992, i64::MAX] {
            let fixture = Fixture::new();
            assert!(fixture.resources.trusted_post(&fixture.token).is_ok());
            let error = fixture
                .manager
                .retry(fixture.resources.clone(), id, fixture.token.clone())
                .await
                .unwrap_err();
            if id <= 0 {
                assert_eq!(error.code, "invalid_input");
            }
            assert!(fixture.resources.trusted_post(&fixture.token).is_err());
            assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
            assert!(
                fixture
                    .manager
                    .storage
                    .download_page(None, 24)
                    .await
                    .unwrap()
                    .items
                    .is_empty()
            );
        }
    }

    #[tokio::test]
    async fn retry_keeps_original_directory_and_old_record_after_explicit_missing_check() {
        let fixture = Fixture::new();
        let external = fixture.root.join("selected");
        fs::create_dir(&external).unwrap();
        fixture
            .manager
            .select_directory(external.clone())
            .await
            .unwrap();
        let task = fixture.paused(&external).await;
        fixture.manager.use_default_directory().await.unwrap();
        let (source, path) = fixture
            .manager
            .prepare_retry(&fixture.resources, task.task_id, &fixture.token)
            .await
            .unwrap();
        assert_eq!(path, PathBuf::from(&task.destination));
        assert!(matches!(source.variant, FileVariant::Preview));
        let found = fixture
            .manager
            .storage
            .download_task(task.task_id)
            .await
            .unwrap();
        assert_eq!(found.error_code.as_deref(), Some("file_missing"));
        assert!(!found.needs_verification);
        assert_eq!(
            fixture
                .manager
                .storage
                .download_page(None, 24)
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn retry_rejects_ungranted_directory_stale_or_other_image_tokens_before_mutating_record()
    {
        let fixture = Fixture::new();
        let external = fixture.root.join("ungranted");
        fs::create_dir(&external).unwrap();
        let task = fixture.paused(&external).await;
        assert_eq!(
            fixture
                .manager
                .prepare_retry(&fixture.resources, task.task_id, &fixture.token)
                .await
                .err()
                .unwrap()
                .code,
            "download_directory_denied"
        );
        assert_eq!(
            fixture
                .manager
                .prepare_retry(&fixture.resources, task.task_id, "expired")
                .await
                .err()
                .unwrap()
                .code,
            "resource_denied"
        );
        let item = crate::providers::parse_list(
            include_bytes!("../../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
        .remove(1);
        let other = fixture
            .resources
            .register_lookup(1, 0, item, false)
            .unwrap();
        assert_eq!(
            fixture
                .manager
                .prepare_retry(&fixture.resources, task.task_id, &other.preview_token)
                .await
                .err()
                .unwrap()
                .code,
            "cancelled"
        );
        assert_eq!(
            fixture
                .manager
                .storage
                .download_task(task.task_id)
                .await
                .unwrap()
                .revision,
            task.revision
        );
        assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn retry_preserves_each_supported_variant_and_requires_current_body_declaration() {
        let fixture = Fixture::new();
        for variant in ["sample", "jpeg"] {
            let path = fixture
                .manager
                .directory
                .join(format!("yandere-{}-{variant}.jpg", fixture.id));
            let task = if variant == "sample" {
                fixture
                    .manager
                    .storage
                    .create_sample_download(
                        Site::Yandere,
                        fixture.id,
                        path.to_str().unwrap().into(),
                    )
                    .await
                    .unwrap()
            } else {
                fixture
                    .manager
                    .storage
                    .create_jpeg_download(Site::Yandere, fixture.id, path.to_str().unwrap().into())
                    .await
                    .unwrap()
            };
            let task = fixture
                .manager
                .storage
                .finish_download(task, false, Some("interrupted".into()))
                .await
                .unwrap();
            assert!(
                fixture
                    .manager
                    .prepare_retry(&fixture.resources, task.task_id, &fixture.token)
                    .await
                    .is_err()
            );
            assert_eq!(
                fixture
                    .manager
                    .storage
                    .download_task(task.task_id)
                    .await
                    .unwrap()
                    .revision,
                task.revision
            );
            let kind = if variant == "sample" {
                crate::core::image::VariantKind::Sample
            } else {
                crate::core::image::VariantKind::Jpeg
            };
            let mut metadata = crate::providers::image_metadata::RawImageMetadata::default()
                .variants(32, 24)
                .unwrap()
                .into_iter()
                .find(|image| image.kind == kind)
                .unwrap();
            metadata.width = Some(32);
            metadata.height = Some(24);
            metadata.size_bytes = Some(100);
            let url = format!(
                "https://files.yande.re/{variant}/0123456789abcdef0123456789abcdef/yande.re%20{}%20{}tag.jpg",
                fixture.id,
                if variant == "sample" { "sample%20" } else { "" }
            );
            let declared = if variant == "sample" {
                crate::providers::sample::Sample::from_metadata(
                    Site::Yandere,
                    fixture.id,
                    Some(&url),
                    &metadata,
                )
                .unwrap()
            } else {
                crate::providers::sample::Sample::jpeg_from_metadata(
                    Site::Yandere,
                    fixture.id,
                    Some(&url),
                    &metadata,
                )
                .unwrap()
            };
            fixture.resources.replace_image_for_test(
                fixture.token.clone(),
                if variant == "sample" {
                    crate::resources::ViewerVariant::Sample
                } else {
                    crate::resources::ViewerVariant::Jpeg
                },
                declared,
            );
            let (source, found) = fixture
                .manager
                .prepare_retry(&fixture.resources, task.task_id, &fixture.token)
                .await
                .unwrap();
            assert_eq!(found, path);
            assert_eq!(source.image.unwrap().post_id, fixture.id);
            assert_eq!(
                matches!(source.variant, FileVariant::Sample),
                variant == "sample"
            );
        }
        assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn retry_rejects_changed_original_format_before_mutating_or_replaying_history() {
        let fixture = Fixture::new();
        let path = fixture
            .manager
            .directory
            .join(format!("yandere-{}-original.jpg", fixture.id));
        let task = fixture
            .manager
            .storage
            .create_original_download_format(
                Site::Yandere,
                fixture.id,
                path.to_str().unwrap().into(),
                crate::downloads::FileFormat::Jpeg,
            )
            .await
            .unwrap();
        let old = fixture
            .manager
            .storage
            .finish_download(task, false, Some("interrupted".into()))
            .await
            .unwrap();
        let md5 = "0123456789abcdef0123456789abcdef";
        let url = format!(
            "https://files.yande.re/image/{md5}/yande.re%20{}%20tag.png",
            fixture.id
        );
        let metadata = crate::core::image::ImageVariant {
            kind: crate::core::image::VariantKind::Original,
            width: Some(32),
            height: Some(24),
            size_bytes: Some(100),
            format: Some("png".into()),
            download_available: true,
        };
        let image = crate::providers::sample::Sample::original_from_metadata(
            Site::Yandere,
            fixture.id,
            Some(&url),
            Some(md5),
            &metadata,
        )
        .unwrap();
        fixture.resources.replace_image_for_test(
            fixture.token.clone(),
            crate::resources::ViewerVariant::Original,
            image,
        );
        assert_eq!(
            fixture
                .manager
                .retry(
                    fixture.resources.clone(),
                    old.task_id,
                    fixture.token.clone()
                )
                .await
                .unwrap_err()
                .code,
            "download_format_changed"
        );
        assert_eq!(
            fixture
                .manager
                .storage
                .download_task(old.task_id)
                .await
                .unwrap()
                .revision,
            old.revision
        );
        assert_eq!(
            fixture
                .manager
                .storage
                .download_page(None, 24)
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn retry_does_not_interrupt_active_work_or_create_tasks_after_generation_changes() {
        let fixture = Fixture::new();
        let task = fixture.paused(&fixture.manager.directory).await;
        let (sender, _) = tokio::sync::watch::channel(false);
        fixture.manager.active.lock().unwrap().insert(
            task.task_id,
            super::super::ActiveDownload {
                cancel: sender,
                progress: Arc::new(super::super::Progress::new(None)),
                starting_scope: None,
            },
        );
        assert_eq!(
            fixture
                .manager
                .retry(
                    fixture.resources.clone(),
                    task.task_id,
                    fixture.token.clone()
                )
                .await
                .unwrap_err()
                .code,
            "download_busy"
        );
        assert_eq!(
            fixture
                .manager
                .storage
                .download_task(task.task_id)
                .await
                .unwrap()
                .revision,
            task.revision
        );
        fixture.manager.active.lock().unwrap().clear();
        fixture.resources.begin(2).unwrap();
        assert_eq!(
            fixture
                .manager
                .retry(
                    fixture.resources.clone(),
                    task.task_id,
                    fixture.token.clone()
                )
                .await
                .unwrap_err()
                .code,
            "resource_denied"
        );
        assert_eq!(
            fixture
                .manager
                .storage
                .download_page(None, 24)
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
    }
    #[tokio::test]
    async fn retry_verifies_committed_result_and_preserves_corruption_without_network() {
        let fixture = Fixture::new();
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
            .write_to(&mut cursor, image::ImageFormat::Jpeg)
            .unwrap();
        let bytes = cursor.into_inner();
        let path = fixture
            .manager
            .directory
            .join(format!("yandere-{}-preview.jpg", fixture.id));
        let task = fixture
            .manager
            .storage
            .create_download(Site::Yandere, fixture.id, path.to_str().unwrap().into())
            .await
            .unwrap();
        let prepared = fixture
            .manager
            .storage
            .prepare_download(
                task,
                bytes.len() as u64,
                format!("{:x}", Sha256::digest(&bytes)),
                32,
                24,
            )
            .await
            .unwrap();
        let task = fixture
            .manager
            .storage
            .finish_download(prepared, false, Some("interrupted".into()))
            .await
            .unwrap();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(
            fixture
                .manager
                .prepare_retry(&fixture.resources, task.task_id, &fixture.token)
                .await
                .err()
                .unwrap()
                .code,
            "download_retry_unavailable"
        );
        assert_eq!(
            fixture
                .manager
                .storage
                .download_task(task.task_id)
                .await
                .unwrap()
                .state,
            "completed"
        );
        let damaged = vec![0; bytes.len()];
        fs::write(&path, &damaged).unwrap();
        assert_eq!(
            fixture
                .manager
                .prepare_retry(&fixture.resources, task.task_id, &fixture.token)
                .await
                .err()
                .unwrap()
                .code,
            "download_integrity"
        );
        assert_eq!(fs::read(path).unwrap(), damaged);
        assert!(
            fixture
                .manager
                .storage
                .download_task(task.task_id)
                .await
                .unwrap()
                .needs_verification
        );
        assert_eq!(fixture.resources.preview_read_stats().network_attempts, 0);
    }
}
