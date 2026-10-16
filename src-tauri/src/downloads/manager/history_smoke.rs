//! 仅专属测试产物和项目内全新XDG目录：真实图片文件／合成记录，禁止触及日常库。
use super::*;
use crate::core::Site;
use serde_json::{Value, json};
use std::io::Write;

impl Downloads {
    pub async fn configure_history_smoke(&self, step: u8) -> Result<Value, AppError> {
        let mode = std::env::var("ANIMEWALLPAPER_SMOKE").unwrap_or_default();
        if !matches!(
            mode.as_str(),
            "download-history" | "download-history-restart"
        ) {
            return Err(AppError::cancelled());
        }
        let data =
            PathBuf::from(std::env::var_os("XDG_DATA_HOME").ok_or_else(AppError::cancelled)?)
                .canonicalize()
                .map_err(|_| AppError::cancelled())?;
        let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or_else(AppError::cancelled)?
            .join(".tools/runtime")
            .canonicalize()
            .map_err(|_| AppError::cancelled())?;
        if data.file_name().and_then(|value| value.to_str()) != Some("data") {
            return Err(AppError::cancelled());
        }
        let batch = data.parent().ok_or_else(AppError::cancelled)?;
        if batch.parent() != Some(runtime.as_path())
            || !batch
                .file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.starts_with("download-history-"))
            || !self.directory.starts_with(&data)
        {
            return Err(AppError::cancelled());
        }
        let items = self.storage.download_page(None, 24).await?.items;
        match (mode.as_str(), step) {
            ("download-history", 0) if items.is_empty() => {
                self.seed_history_smoke(1, false).await?;
                self.seed_history_smoke(2, false).await?;
                self.seed_history_smoke(3, true).await?;
            }
            ("download-history", 1) if items.len() == 3 => {
                self.seed_history_smoke(4, false).await?;
            }
            ("download-history", 2) => {
                let task = items
                    .into_iter()
                    .find(|task| task.post_id == 4 && task.state == "completed")
                    .ok_or_else(AppError::cancelled)?;
                self.storage.finish_download(task, true, None).await?;
            }
            ("download-history-restart", 3) if items.len() == 1 && items[0].post_id == 3 => {
                let task = self.seed_history_smoke(5, false).await?;
                if task.task_id <= 4 {
                    return Err(AppError::contract());
                }
            }
            _ => return Err(AppError::cancelled()),
        }
        Ok(json!({"protocol":"ANIMEWALLPAPER_DOWNLOAD_HISTORY_SMOKE_V1","step":step}))
    }

    async fn seed_history_smoke(
        &self,
        post_id: u64,
        unresolved: bool,
    ) -> Result<DownloadTask, AppError> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            32,
            24,
            image::Rgb([post_id as u8, 64, 128]),
        ))
        .write_to(&mut cursor, image::ImageFormat::Jpeg)
        .map_err(|_| file_error())?;
        let body = cursor.into_inner();
        fs::create_dir_all(&self.directory).map_err(|_| file_error())?;
        let path = self
            .directory
            .join(format!("yandere-{post_id}-preview.jpg"));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| file_error())?;
        file.write_all(if unresolved {
            b"preserve-unresolved-file"
        } else {
            &body
        })
        .map_err(|_| file_error())?;
        file.sync_all().map_err(|_| file_error())?;
        let proof = self
            .directory
            .parent()
            .ok_or_else(file_error)?
            .join("download-history-fixture.json");
        let mut hashes: std::collections::BTreeMap<String, String> = if proof.exists() {
            serde_json::from_slice(&fs::read(&proof).map_err(|_| file_error())?)
                .map_err(|_| file_error())?
        } else {
            std::collections::BTreeMap::new()
        };
        if hashes.len() >= 5 {
            return Err(AppError::cancelled());
        }
        let saved: &[u8] = if unresolved {
            b"preserve-unresolved-file"
        } else {
            &body
        };
        hashes.insert(
            path.file_name()
                .ok_or_else(file_error)?
                .to_str()
                .ok_or_else(file_error)?
                .into(),
            format!("{:x}", Sha256::digest(saved)),
        );
        fs::write(
            proof,
            serde_json::to_vec_pretty(&hashes).map_err(|_| file_error())?,
        )
        .map_err(|_| file_error())?;
        let task = self
            .storage
            .create_download(
                Site::Yandere,
                post_id,
                path.to_str().ok_or_else(file_error)?.into(),
            )
            .await?;
        let task = self
            .storage
            .prepare_download(
                task,
                body.len() as u64,
                format!("{:x}", Sha256::digest(&body)),
                32,
                24,
            )
            .await?;
        self.storage
            .finish_download(task, !unresolved, unresolved.then(|| "interrupted".into()))
            .await
    }
}
