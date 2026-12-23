//! 只保存有界公开列表的元数据；回退重新签发资源，绝不复活旧租约或账号许可。
use super::*;
use crate::core::Post;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct History {
    next: u64,
    items: VecDeque<(u64, Vec<Item>)>,
}
#[derive(Clone)]
struct Item {
    post: Post,
    entry: Arc<Entry>,
    sample: Option<providers::sample::Sample>,
    jpeg: Option<providers::sample::Sample>,
    original: Option<providers::sample::Sample>,
}
impl Resources {
    pub fn checkpoint_navigation(
        &self,
        tokens: Vec<String>,
        keep: &[u64],
    ) -> Result<u64, AppError> {
        if tokens.is_empty() || tokens.len() > 240 || keep.len() > 20 {
            return Err(AppError::cancelled());
        }
        let entries = self.entries.lock().expect("资源表锁");
        let posts = self.posts.lock().expect("图片元数据锁");
        let samples = self.samples.lock().expect("高清预览元数据锁");
        let jpegs = self.jpegs.lock().expect("JPEG元数据锁");
        let originals = self.originals.lock().expect("原文件元数据锁");
        let mut items = Vec::with_capacity(tokens.len());
        for token in tokens {
            let entry = entries
                .get(&token)
                .filter(|e| self.current(e.generation))
                .ok_or_else(AppError::cancelled)?;
            // 账号图库及单图读取不纳入公开列表历史。
            if !token.starts_with(&format!("{}-", entry.generation)) {
                return Err(AppError::cancelled());
            }
            items.push(Item {
                post: posts.get(&token).cloned().ok_or_else(AppError::cancelled)?,
                entry: entry.clone(),
                sample: samples.get(&token).cloned(),
                jpeg: jpegs.get(&token).cloned(),
                original: originals.get(&token).cloned(),
            });
        }
        drop(originals);
        drop(jpegs);
        drop(samples);
        drop(posts);
        drop(entries);
        let mut history = self.navigation.lock().expect("浏览历史锁");
        history.items.retain(|(id, _)| keep.contains(id));
        history.next = history
            .next
            .checked_add(1)
            .ok_or_else(AppError::cancelled)?;
        let id = history.next;
        history.items.push_back((id, items));
        while history.items.len() > 24 {
            history.items.pop_front();
        }
        Ok(id)
    }
    pub fn restore_navigation(
        &self,
        id: u64,
        generation: u64,
        preserve: bool,
    ) -> Result<Vec<Post>, AppError> {
        let mut history = self.navigation.lock().expect("浏览历史锁");
        let position = history
            .items
            .iter()
            .position(|(key, _)| *key == id)
            .ok_or_else(|| AppError::new("navigation_expired", "浏览记录已释放，请重新打开查询"))?;
        // begin失败时保留历史；成功后原有租约全部撤销。
        self.begin(generation)?;
        let items = if preserve {
            history.items[position].1.clone()
        } else {
            history
                .items
                .remove(position)
                .ok_or_else(AppError::cancelled)?
                .1
        };
        let mut entries = self.entries.lock().expect("资源表锁");
        if !self.current(generation) {
            return Err(AppError::cancelled());
        }
        let mut posts = self.posts.lock().expect("图片元数据锁");
        let mut samples = self.samples.lock().expect("高清预览元数据锁");
        let mut jpegs = self.jpegs.lock().expect("JPEG元数据锁");
        let mut originals = self.originals.lock().expect("原文件元数据锁");
        let mut result = Vec::with_capacity(items.len());
        for item in items {
            let mut post = item.post;
            let token = format!("{generation}-{}-{}", post.site.name(), post.post_id);
            let source = match &item.entry.source {
                Source::Remote(url) => Source::Remote(url.clone()),
                Source::Offline(body) => Source::Offline(body.clone()),

                Source::ViewerImage { .. } => return Err(AppError::cancelled()),
            };
            entries.insert(
                token.clone(),
                Arc::new(Entry {
                    generation,
                    source,
                    read_lock: AsyncMutex::new(()),
                }),
            );
            if let Some(image) = item.sample {
                samples.insert(token.clone(), image);
            }
            if let Some(image) = item.jpeg {
                jpegs.insert(token.clone(), image);
            }
            if let Some(image) = item.original {
                originals.insert(token.clone(), image);
            }
            post.preview_token = token.clone();
            posts.insert(token, post.clone());
            result.push(post);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn register(resources: &Resources, generation: u64) -> Post {
        resources.begin(generation).unwrap();
        let spec = crate::core::SearchSpec::new(
            crate::core::Site::Yandere,
            crate::core::Rating::All,
            1,
            24,
        );
        let mut item =
            providers::parse_api_list(include_bytes!("../../fixtures/yandere-api-v2.json"), &spec)
                .unwrap()
                .remove(0);
        let token = format!("{generation}-yandere-{}", item.post.post_id);
        item.post.preview_token = token.clone();
        resources.entries.lock().unwrap().insert(
            token.clone(),
            Arc::new(Entry {
                generation,
                source: Source::Offline(super::super::placeholder(item.post.post_id)),
                read_lock: AsyncMutex::new(()),
            }),
        );
        resources
            .posts
            .lock()
            .unwrap()
            .insert(token, item.post.clone());
        item.post
    }
    #[tokio::test]
    async fn restores_exact_posts_with_new_leases_and_keeps_old_generation_revoked() {
        let resources = Resources::new().unwrap();
        let original = register(&resources, 1);
        let lease = resources.acquire_preview(&original.preview_token).unwrap();
        let id = resources
            .checkpoint_navigation(vec![original.preview_token.clone()], &[])
            .unwrap();
        resources.begin(2).unwrap();
        assert!(resources.read(&lease).await.is_err());
        assert!(resources.restore_navigation(id, 2, false).is_err());
        let restored = resources.restore_navigation(id, 3, false).unwrap();
        assert_eq!(restored[0].post_id, original.post_id);
        assert_eq!(restored[0].tag_types, original.tag_types);
        assert_ne!(restored[0].preview_token, original.preview_token);
        assert!(resources.acquire_preview(&original.preview_token).is_err());
        let new_lease = resources
            .acquire_preview(&restored[0].preview_token)
            .unwrap();
        assert!(resources.read(&new_lease).await.is_ok());
        assert!(resources.restore_navigation(id, 4, false).is_err());
    }
    #[test]
    fn history_is_bounded_and_rejects_unknown_tokens() {
        let resources = Resources::new().unwrap();
        let post = register(&resources, 1);
        assert!(
            resources
                .checkpoint_navigation(vec!["lookup-any".into()], &[])
                .is_err()
        );
        assert!(
            resources
                .checkpoint_navigation(vec![post.preview_token.clone(); 241], &[])
                .is_err()
        );
        let first = resources
            .checkpoint_navigation(vec![post.preview_token.clone()], &[])
            .unwrap();
        for _ in 0..48 {
            resources
                .checkpoint_navigation(vec![post.preview_token.clone()], &[first])
                .unwrap();
        }
        assert_eq!(resources.navigation.lock().unwrap().items.len(), 2);
        assert!(
            resources
                .checkpoint_navigation(vec![post.preview_token.clone()], &[first; 21])
                .is_err()
        );
        assert!(resources.restore_navigation(first, 2, false).is_ok());
        assert!(resources.current(2));
    }

    #[tokio::test]
    async fn preserved_public_snapshot_reissues_leases_without_growing_history() {
        let resources = Resources::new().unwrap();
        let original = register(&resources, 1);
        let id = resources
            .checkpoint_navigation(vec![original.preview_token.clone()], &[])
            .unwrap();
        let first = resources.restore_navigation(id, 2, true).unwrap();
        let lease = resources.acquire_preview(&first[0].preview_token).unwrap();
        let second = resources.restore_navigation(id, 3, true).unwrap();
        assert!(resources.read(&lease).await.is_err());
        assert_ne!(first[0].preview_token, second[0].preview_token);
        assert_eq!(resources.navigation.lock().unwrap().items.len(), 1);
        assert!(resources.restore_navigation(id, 4, false).is_ok());
        assert!(resources.restore_navigation(id, 5, true).is_err());
    }
}
