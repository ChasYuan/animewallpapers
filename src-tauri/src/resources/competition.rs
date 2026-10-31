//! 仅smoke：两张生成JPEG经限速回环HTTP进入既有下载管理器，不开放任意测试URL。
use super::*;
use crate::core::{
    Site,
    image::{ImageVariant, VariantKind},
};

impl Resources {
    pub(crate) fn register_competition(
        &self,
        url: &Url,
        bytes: u64,
    ) -> Result<Vec<String>, AppError> {
        if !matches!(
            std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
            Ok("competition-local" | "window-close-active")
        ) {
            return Err(AppError::cancelled());
        }
        let mut entries = self.entries.lock().expect("资源表锁");
        let mut posts = self.posts.lock().expect("图片元数据锁");
        let template = posts
            .values()
            .next()
            .cloned()
            .ok_or_else(AppError::cancelled)?;
        let generation = *self.generation.borrow();
        if generation == 0 || entries.len() > 1000 {
            return Err(AppError::cancelled());
        }
        let mut tokens = Vec::new();
        for id in [8_000_001, 8_000_002] {
            let token = format!("competition-{generation}-{id}");
            let metadata = ImageVariant {
                kind: VariantKind::Sample,
                width: Some(512),
                height: Some(384),
                size_bytes: Some(bytes),
                format: Some("jpeg".into()),
                download_available: true,
            };
            let raw = format!(
                "https://files.yande.re/sample/{}/yande.re%20{id}%20sample%20fixture.jpg",
                "0".repeat(32)
            );
            let sample =
                providers::sample::Sample::from_metadata(Site::Yandere, id, Some(&raw), &metadata)
                    .ok_or_else(AppError::contract)?
                    .loopback_for_transport_test(url.clone());
            let mut post = template.clone();
            post.site = Site::Yandere;
            post.post_id = id;
            post.width = 512;
            post.height = 384;
            post.preview_token = token.clone();
            post.image_variants = vec![metadata];
            post.source_url = None;
            entries.insert(
                token.clone(),
                Arc::new(Entry {
                    authority: None,
                    generation,
                    source: Source::Remote(url.clone()),
                    read_lock: AsyncMutex::new(()),
                }),
            );
            posts.insert(token.clone(), post);
            self.samples
                .lock()
                .expect("高清预览元数据锁")
                .insert(token.clone(), sample);
            tokens.push(token);
        }
        Ok(tokens)
    }
}
