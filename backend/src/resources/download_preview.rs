//! 保存预览在排队前捕获可信来源，之后由下载取消控制，不依赖查看／列表租约。
use super::{Entry, PreviewPriority, Resources, Source};
use crate::{core::AppError, providers};
use std::sync::{Arc, Mutex};

pub(crate) struct DownloadPreview {
    entry: Arc<Entry>,
    pub(crate) dimensions: Option<(Option<u32>, Option<u32>)>,
}
impl DownloadPreview {
    pub(crate) fn source_url(&self) -> Result<&str, AppError> {
        match &self.entry.source {
            Source::Remote(url) => Ok(url.as_str()),
            _ => Err(AppError::cancelled()),
        }
    }
}

impl Resources {
    pub(crate) fn download_preview(&self, token: &str) -> Result<DownloadPreview, AppError> {
        let entries = self.entries.lock().expect("资源表锁");
        let entry = entries
            .get(token)
            .filter(|entry| {
                token.len() <= 128
                    && self.current(entry.generation)
                    && matches!(entry.source, Source::Remote(_))
            })
            .cloned()
            .ok_or_else(|| AppError::new("resource_denied", "保存预览的图片标识已失效"))?;
        let posts = self.posts.lock().expect("图片元数据锁");
        let post = posts.get(token).ok_or_else(AppError::cancelled)?;
        Ok(DownloadPreview {
            entry,
            dimensions: post
                .image_variants
                .iter()
                .find(|variant| variant.kind == crate::core::image::VariantKind::Preview)
                .map(|variant| (variant.width, variant.height)),
        })
    }

    pub(crate) async fn read_download_preview(
        &self,
        preview: &DownloadPreview,
    ) -> Result<(Vec<u8>, &'static str), AppError> {
        let Source::Remote(url) = &preview.entry.source else {
            return Err(AppError::cancelled());
        };
        let _slot = self
            .slots
            .try_acquire()
            .map_err(|_| AppError::new("busy", "预览队列已满"))?;
        let priority = Arc::new(Mutex::new(PreviewPriority::Prefetch));
        let shared = self.reads.join(url.as_str(), priority, &self.network)?;
        let _entry = preview.entry.read_lock.lock().await;
        let _read = shared.shared.lock.lock().await;
        if let Some(body) = self.cache.lock().expect("预览缓存锁").get(url.as_str()) {
            #[cfg(test)]
            {
                self.read_stats.lock().expect("预览采样锁").memory_hits += 1;
            }
            return Ok((body, "image/jpeg"));
        }
        if let Some(disk) = self.disk_cache()
            && let Ok(Some(body)) = disk.get(url.to_string()).await
        {
            #[cfg(test)]
            {
                self.read_stats.lock().expect("预览采样锁").disk_hits += 1;
            }
            self.cache_download_preview(preview, url, &body);
            return Ok((body, "image/jpeg"));
        }
        let body = {
            let _network = self
                .network
                .acquire(url.as_str(), shared.shared.priority.clone())
                .await?;
            #[cfg(test)]
            {
                self.read_stats.lock().expect("预览采样锁").network_attempts += 1;
            }
            providers::preview(&self.client, url.clone()).await?
        };
        #[cfg(test)]
        {
            self.read_stats.lock().expect("预览采样锁").network_bytes += body.len() as u64;
        }
        self.cache_download_preview(preview, url, &body);
        Ok((body, "image/jpeg"))
    }

    fn cache_download_preview(&self, preview: &DownloadPreview, url: &reqwest::Url, body: &[u8]) {
        // 已提交保存可以完成；换查询或清缓存后不把旧来源写回缓存。
        let _entries = self.entries.lock().expect("资源表锁");
        if self.current(preview.entry.generation) {
            self.cache
                .lock()
                .expect("预览缓存锁")
                .insert(url.to_string(), body.to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Rating, SearchSpec, Site};

    #[tokio::test]
    async fn pinned_download_reads_existing_cache_after_viewer_and_list_release() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let parsed = providers::parse_list(
            include_bytes!("../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
        .remove(0);
        let url = parsed.preview_url.to_string();
        let post = resources.register_lookup(1, 0, parsed, false).unwrap();
        let preview = resources.download_preview(&post.preview_token).unwrap();
        let body = vec![0xff, 0xd8, 0xff, 0];
        resources.cache.lock().unwrap().insert(url, body.clone());
        resources.release_saved_post(&post.preview_token).unwrap();
        resources.begin(2).unwrap();
        assert_eq!(
            resources.read_download_preview(&preview).await.unwrap(),
            (body, "image/jpeg")
        );
        assert!(resources.download_preview(&post.preview_token).is_err());
        assert_eq!(resources.preview_read_stats().network_attempts, 0);
    }

    #[test]
    fn offline_or_unknown_tokens_cannot_be_promoted_to_download_sources() {
        let resources = Resources::new().unwrap();
        resources.begin(1).unwrap();
        let parsed = providers::parse_list(
            include_bytes!("../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
        .remove(0);
        let offline = resources.register_lookup(1, 0, parsed, true).unwrap();
        assert!(resources.download_preview(&offline.preview_token).is_err());
        assert!(resources.download_preview("unknown").is_err());
    }
}
