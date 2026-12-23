//! 列表登记是资源层的单一入口；命令不维护资源内部表或锁顺序。
use super::*;
use crate::core::{Mode, Page, SearchSpec};
impl Resources {
    pub(crate) fn register_list(
        &self,
        spec: &SearchSpec,
        generation: u64,
        cancel_generation: u64,
        mode: Mode,
        result: providers::ProviderPage,
    ) -> Result<Page, AppError> {
        if result.posts.iter().any(|item| item.post.site != spec.site) {
            return Err(AppError::contract());
        }
        let mut entries = self.entries.lock().expect("资源表锁");
        if !self.current(generation) || self.list_request_cancelled(cancel_generation) {
            return Err(AppError::cancelled());
        }
        let mut posts = Vec::new();

        let indexed_posts = result.posts.into_iter().map(|item| (0, item));
        for (_index, mut item) in indexed_posts {
            let token = format!("{}-{}-{}", generation, spec.site.name(), item.post.post_id);
            // 动态排序可能跨页重复；沿用当前窗口的 Entry，不能替换仍在解码的租约身份。
            if entries.contains_key(&token) {
                item.post.preview_token = token;
                posts.push(item.post);
                continue;
            }
            let source = match mode {
                Mode::Live => Source::Remote(item.preview_url),
                Mode::Offline => Source::Offline(super::placeholder(item.post.post_id)),
            };

            if matches!(&source, Source::Remote(_)) {
                if let Some(image) = item.original.take() {
                    self.originals
                        .lock()
                        .expect("原文件元数据锁")
                        .insert(token.clone(), image);
                }
                if let Some(jpeg) = item.jpeg.take() {
                    self.jpegs
                        .lock()
                        .expect("JPEG元数据锁")
                        .insert(token.clone(), jpeg);
                }
                if let Some(sample) = item.sample.take() {
                    self.samples
                        .lock()
                        .expect("高清预览元数据锁")
                        .insert(token.clone(), sample);
                }
            } else {
                for variant in &mut item.post.image_variants {
                    variant.download_available = false;
                }
            }

            entries.insert(
                token.clone(),
                Arc::new(Entry {
                    generation,
                    source,
                    read_lock: AsyncMutex::new(()),
                }),
            );
            item.post.preview_token = token.clone();
            self.posts
                .lock()
                .expect("图片元数据锁")
                .insert(token, item.post.clone());
            posts.push(item.post);
        }
        Ok(Page {
            posts,
            page: spec.page,
            mode,
            connection: result.connection,
            fallback_reason: result.fallback_reason,
            has_next: result.has_next,
        })
    }
}

#[cfg(test)]
impl Resources {
    pub(crate) fn replace_image_for_test(
        &self,
        token: String,
        kind: ViewerVariant,
        image: providers::sample::Sample,
    ) {
        let images = match kind {
            ViewerVariant::Sample => &self.samples,
            ViewerVariant::Jpeg => &self.jpegs,
            ViewerVariant::Original => &self.originals,
        };
        images.lock().unwrap().insert(token, image);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page(spec: &SearchSpec) -> providers::ProviderPage {
        providers::ProviderPage {
            posts: providers::parse_api_list(
                include_bytes!("../../fixtures/yandere-api-v2.json"),
                spec,
            )
            .unwrap(),
            connection: crate::core::ConnectionPath::Api,
            fallback_reason: None,
            has_next: Some(false),
        }
    }
    fn register(
        resources: &Resources,
        spec: &SearchSpec,
        generation: u64,
    ) -> Result<Page, AppError> {
        resources.register_list(spec, generation, generation, Mode::Offline, page(spec))
    }
    #[tokio::test]
    async fn repeated_list_registration_keeps_active_lease_and_stale_generation_cannot_publish() {
        let resources = Resources::new().unwrap();
        let spec = SearchSpec::new(crate::core::Site::Yandere, crate::core::Rating::All, 1, 24);
        resources.begin(1).unwrap();
        let first = register(&resources, &spec, 1).unwrap();
        let lease = resources
            .acquire_preview(&first.posts[0].preview_token)
            .unwrap();
        let second = register(&resources, &spec, 1).unwrap();
        assert_eq!(first.posts[0].preview_token, second.posts[0].preview_token);
        assert!(resources.read(&lease).await.is_ok());
        resources.begin(2).unwrap();
        assert!(register(&resources, &spec, 1).is_err());
        assert!(resources.entries.lock().unwrap().is_empty());
        assert!(resources.read(&lease).await.is_err());
    }
}
