//! 仅测量构建：匿名API分页样本在同一个现有网格展示，不改变生产分页契约。
use crate::{
    core::{AppError, ConnectionPath, ConnectionPreference, ContentRating, Post, SearchSpec, Site},
    providers,
    resources::{Entry, Resources, Source},
};
use std::{collections::HashSet, future::Future, sync::Arc};
use tokio::sync::Mutex;

pub const TARGET: usize = 300;
const MAX_PAGES: u32 = 20;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedGrid {
    pub posts: Vec<Post>,
    pub pages_read: u32,
    pub connection: ConnectionPath,
}

async fn collect<F, Fut>(mut fetch: F) -> Result<(Vec<providers::ParsedPost>, u32), AppError>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = Result<providers::ProviderPage, AppError>>,
{
    let mut posts = Vec::with_capacity(TARGET);
    let mut seen = HashSet::with_capacity(TARGET);
    for page in 1..=MAX_PAGES {
        let result = fetch(page).await?;
        if result.connection != ConnectionPath::Api
            || result.fallback_reason.is_some()
            || result.posts.len() > 24
            || result.posts.iter().any(|item| {
                item.post.site != Site::Yandere
                    || item.post.post_id == 0
                    || item.post.post_id > 9_007_199_254_740_991
                    || item.post.content_rating != ContentRating::Safe
            })
        {
            return Err(AppError::contract());
        }
        let ended = result.posts.is_empty() || result.has_next == Some(false);
        for item in result.posts {
            if seen.insert(item.post.post_id) {
                posts.push(item);
            }
            if posts.len() == TARGET {
                return Ok((posts, page));
            }
        }
        if ended {
            break;
        }
    }
    Err(AppError::new(
        "fixture_unavailable",
        "匿名分页未取得300个不同Safe条目，测量准备未完成",
    ))
}

pub async fn prepare(state: &Resources, generation: u64) -> Result<PreparedGrid, AppError> {
    state.begin(generation)?;
    let mut changed = state.generation.subscribe();
    if !state.current(generation) {
        return Err(AppError::cancelled());
    }
    let _permit = state
        .lists
        .try_acquire()
        .map_err(|_| AppError::new("busy", "列表请求正在退出"))?;
    let (items, pages_read) = tokio::select! {
        _ = changed.changed() => return Err(AppError::cancelled()),
        result = tokio::time::timeout(std::time::Duration::from_secs(120), collect(|page| {
            let spec = serde_json::from_value::<SearchSpec>(serde_json::json!({
                "site":"yandere","rating":"safe","page":page,"limit":24
            }));
            async move {
                let spec=spec.map_err(|_| AppError::contract())?.normalized()?;
                providers::fetch_list(&state.client,&spec,ConnectionPreference::Api,state.parsers.clone()).await
            }
        })) => result.map_err(|_| AppError::new("network", "真实网格准备超过120秒"))??,
    };
    let mut entries = state.entries.lock().expect("资源表锁");
    if !state.current(generation) {
        return Err(AppError::cancelled());
    }
    let mut metadata = state.posts.lock().expect("图片元数据锁");
    let mut posts = Vec::with_capacity(TARGET);
    for mut item in items {
        let token = format!("{generation}-yandere-{}", item.post.post_id);
        entries.insert(
            token.clone(),
            Arc::new(Entry {
                authority: None,
                generation,
                source: Source::Remote(item.preview_url),
                read_lock: Mutex::new(()),
            }),
        );
        item.post.preview_token = token.clone();
        metadata.insert(token, item.post.clone());
        posts.push(item.post);
    }
    Ok(PreparedGrid {
        posts,
        pages_read,
        connection: ConnectionPath::Api,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(start: u64) -> providers::ProviderPage {
        providers::ProviderPage {
            posts: (start..start + 24)
                .map(|id| providers::ParsedPost {
                    post: Post {
                        site: Site::Yandere,
                        post_id: id,
                        width: 320,
                        height: 180,
                        uploader: String::new(),
                        content_rating: ContentRating::Safe,
                        aggregate_score: 0,
                        tags: vec![],
                        tag_types: Default::default(),
                        preview_token: String::new(),
                        source_url: None,
                        image_variants: vec![],
                    },
                    preview_url: reqwest::Url::parse("https://files.yande.re/test.jpg").unwrap(),
                    sample: None,
                    jpeg: None,
                    original: None,
                })
                .collect(),
            connection: ConnectionPath::Api,
            fallback_reason: None,
            has_next: None,
        }
    }

    #[tokio::test]
    async fn distinct_sample_is_bounded_and_duplicate_pages_do_not_fill_target() {
        let (posts, pages) =
            collect(|number| async move { Ok(page(u64::from(number - 1) * 24 + 1)) })
                .await
                .unwrap();
        assert_eq!((posts.len(), pages), (300, 13));
        assert_eq!(
            posts
                .iter()
                .map(|p| p.post.post_id)
                .collect::<HashSet<_>>()
                .len(),
            300
        );
        let mut calls = 0;
        assert!(
            collect(|_| {
                calls += 1;
                std::future::ready(Ok(page(1)))
            })
            .await
            .is_err()
        );
        assert_eq!(calls, MAX_PAGES);
    }

    #[tokio::test]
    async fn partial_error_empty_or_wrong_scope_never_becomes_prepared_grid() {
        assert!(
            collect(|number| async move {
                if number == 2 {
                    Err(AppError::network())
                } else {
                    Ok(page(1))
                }
            })
            .await
            .is_err()
        );
        for invalid in 0..6 {
            assert!(
                collect(|_| async move {
                    let mut result = page(1);
                    match invalid {
                        0 => result.posts.clear(),
                        1 => result.posts[0].post.content_rating = ContentRating::Unknown,
                        2 => result.posts[0].post.site = Site::Konachan,
                        3 => result.connection = ConnectionPath::Webpage,
                        4 => result.posts.push(page(50).posts.remove(0)),
                        _ => result.posts[0].post.post_id = 9_007_199_254_740_992,
                    }
                    Ok(result)
                })
                .await
                .is_err()
            );
        }
    }
}
