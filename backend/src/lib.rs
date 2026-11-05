pub mod accounts;
pub mod auth;

mod build_identity;
pub mod capabilities;

pub mod core;
pub mod desktop;

pub mod downloads;
mod favorite_export;

mod instance;

mod login_persistence;

pub mod runtime;
pub mod sites;

pub mod platform;

pub mod providers;

pub mod resources;

pub mod storage;

async fn read_favorite_previews(
    query: storage::FavoriteQuery,
    resources: &Arc<Resources>,
    storage: &storage::Storage,
) -> Result<String, AppError> {
    query.validate()?;
    if query.limit > 24 {
        return Err(AppError::new("invalid_input", "缩略图每页最多24条"));
    }
    let generation = *resources.generation.borrow();
    // 在首个await前预留顺序，旧页的慢快照不能覆盖已开始的新页。
    let id = resources.reserve_favorite_previews(generation)?;
    let result = async {
        let rating = storage.settings().await?.rating;
        if query.rating != rating {
            return Err(AppError::cancelled());
        }
        let page = storage.local_favorites(query).await?;
        if storage.settings().await?.rating != rating {
            return Err(AppError::cancelled());
        }
        resources.finish_favorite_previews(&id, generation, rating, &page)
    }
    .await;
    if result.is_err() {
        resources.cancel_favorite_previews(&id);
    }
    result
}

async fn read_account_previews(
    query: providers::account_read::ReadQuery,
    reader: &providers::account_read::AccountReader,
    resources: &Arc<Resources>,
    storage: &storage::Storage,
) -> Result<String, AppError> {
    let generation = *resources.generation.borrow();
    let id = resources.reserve_favorite_previews(generation)?;
    let result = async {
        let rating = storage.settings().await?.rating;
        if query.rating != rating {
            return Err(AppError::cancelled());
        }
        let (page, scope) = reader.preview_page(query).await?;
        if storage.settings().await?.rating != rating {
            return Err(AppError::cancelled());
        }
        resources.finish_account_previews(&id, generation, rating, &page, scope)
    }
    .await;
    if result.is_err() {
        resources.cancel_favorite_previews(&id);
    }
    result
}

async fn read_saved_post(
    key: storage::FavoriteKey,
    mode: Mode,
    connection: Option<ConnectionPreference>,
    generation: Option<u64>,
    state: &Arc<Resources>,
    storage: &storage::Storage,
) -> Result<ReopenedPost, AppError> {
    read_saved_post_using(
        key,
        mode,
        generation,
        state,
        storage,
        |key, rating, offline| async move {
            providers::lookup::read(
                &state.client,
                key,
                rating,
                offline,
                connection.unwrap_or_default(),
                state.parsers.clone(),
            )
            .await
        },
    )
    .await
}

async fn read_saved_post_using<F, Fut>(
    key: storage::FavoriteKey,
    mode: Mode,
    generation: Option<u64>,
    state: &Arc<Resources>,
    storage: &storage::Storage,
    fetch: F,
) -> Result<ReopenedPost, AppError>
where
    F: FnOnce(storage::FavoriteKey, core::Rating, bool) -> Fut,
    Fut: std::future::Future<Output = Result<providers::lookup::LookupPost, AppError>>,
{
    key.validate()?;
    let offline = mode == Mode::Offline;

    let _permit = state
        .lookups
        .try_acquire()
        .map_err(|_| AppError::new("busy", "图片读取正在退出，请稍后重试"))?;
    let revision = state.begin_saved_request(generation)?;
    let mut cancelled = state.lookup.subscribe();
    let mut changed = state.generation.subscribe();
    let resource_generation = *changed.borrow();
    let rating = storage.settings().await?.rating;
    if resource_generation == 0
        || !state.current(resource_generation)
        || *cancelled.borrow() != revision
    {
        return Err(AppError::cancelled());
    }
    let post = tokio::select! {
        _=cancelled.changed()=>return Err(AppError::cancelled()),
        _=changed.changed()=>return Err(AppError::cancelled()),
        result=async {
            fetch(key, rating, offline).await
        }=>result?,
    };
    if storage.settings().await?.rating != rating {
        return Err(AppError::cancelled());
    }
    Ok(ReopenedPost {
        post: state.register_lookup(resource_generation, revision, post.post, offline)?,
        connection: post.connection,
        fallback_reason: post.fallback_reason,
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReopenedPost {
    post: core::Post,
    connection: ConnectionPath,
    fallback_reason: Option<&'static str>,
}

async fn read_list_posts_using<F, Fut>(
    spec: SearchSpec,
    mode: Mode,
    generation: u64,
    retain_tokens: Option<Vec<String>>,
    state: &Arc<Resources>,
    fetch: F,
) -> Result<Page, AppError>
where
    F: FnOnce(SearchSpec) -> Fut,
    Fut: std::future::Future<Output = Result<providers::ProviderPage, AppError>>,
{
    let spec = spec.normalized()?;
    crate::sites::validate_query(&spec)?;
    if state.list_request_cancelled(generation) {
        return Err(AppError::cancelled());
    }
    if let Some(tokens) = &retain_tokens {
        state.continue_list(generation, tokens)?;
    } else {
        state.begin(generation)?;
    }
    let mut changed = state.generation.subscribe();
    if !state.current(generation) {
        return Err(AppError::cancelled());
    }
    let _permit = state
        .lists
        .try_acquire()
        .map_err(|_| AppError::new("busy", "列表请求正在退出，请稍后重试"))?;
    let reading = async {
        match mode {
            Mode::Offline => {
                if spec.site != Site::Yandere {
                    return Err(AppError::new(
                        "fixture_unavailable",
                        "Konachan 尚无验证过的离线列表样本",
                    ));
                }
                if spec.page != 1 {
                    return Err(AppError::new("fixture_unavailable", "离线契约样本只有一页"));
                }

                providers::parse_body(
                    include_bytes!("../fixtures/yandere-safe.json").to_vec(),
                    spec.clone(),
                    ConnectionPath::Offline,
                    state.parsers.clone(),
                )
                .await
            }
            Mode::Live => fetch(spec.clone()).await,
        }
    };
    let result = tokio::select! {
        biased;
        _ = state.wait_for_list_cancellation(generation) => return Err(AppError::cancelled()),
        _ = changed.changed() => return Err(AppError::cancelled()),
        result = reading => result?,
    };

    state.register_list(&spec, generation, mode, result)
}

pub fn running_build_info() -> Result<String, AppError> {
    build_identity::build_info_json()
}

use core::{AppError, ConnectionPath, ConnectionPreference, Mode, Page, SearchSpec, Site};
use resources::Resources;
use std::sync::Arc;
