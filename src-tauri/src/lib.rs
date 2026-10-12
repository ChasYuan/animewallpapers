pub mod auth;
pub mod core;
pub mod downloads;
pub mod platform;
pub mod providers;
pub mod resources;
pub mod storage;

use core::{AppError, ConnectionPath, ConnectionPreference, Mode, Page, Rating, SearchSpec, Site};
use resources::{Entry, PreviewPriority, Resources, Source};
use std::sync::Arc;
use tauri::{Manager, State};
use tokio::sync::Mutex;

static LINK_OPEN_SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[tauri::command]
async fn open_post_link(
    token: String,
    target: platform::LinkTarget,
    resources: State<'_, Arc<Resources>>,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    let permit = LINK_OPEN_SLOT
        .try_acquire()
        .map_err(|_| AppError::new("browser_busy", "正在交给系统浏览器，请稍后重试"))?;
    let rating = state.settings().await?.rating;
    let post = resources.trusted_live_post(&token)?;
    if !rating.allows(post.content_rating) {
        return Err(AppError::new("rating_hidden", "此图片不在当前分级范围内"));
    }
    let url = platform::post_link(&post, target)?;
    let result = tauri::async_runtime::spawn_blocking(move || platform::open_browser(&url))
        .await
        .map_err(|_| AppError::new("browser_open_failed", "系统浏览器任务未完成"))?;
    drop(permit);
    result
}

#[tauri::command]
async fn suggest_tags(
    query: providers::tags::Request,
    state: State<'_, Arc<Resources>>,
) -> Result<providers::tags::SuggestionPage, AppError> {
    state
        .suggestions
        .read(query, state.client.clone(), state.parsers.clone())
        .await
}
#[tauri::command]
fn cancel_tag_suggestions(
    generation: u64,
    state: State<'_, Arc<Resources>>,
) -> Result<(), AppError> {
    state.suggestions.cancel(generation)
}

#[tauri::command]
async fn get_settings(state: State<'_, storage::Storage>) -> Result<storage::Settings, AppError> {
    state.settings().await
}

#[tauri::command]
async fn save_rating(
    rating: Rating,
    state: State<'_, storage::Storage>,
) -> Result<storage::Settings, AppError> {
    state.save_rating(rating).await
}

#[tauri::command]
async fn save_display(
    display: storage::DisplayPreferences,
    state: State<'_, storage::Storage>,
) -> Result<storage::Settings, AppError> {
    state.save_display(display).await
}

#[tauri::command]
async fn save_search(spec: SearchSpec, state: State<'_, storage::Storage>) -> Result<(), AppError> {
    state.save_search(spec).await.map(|_| ())
}

#[tauri::command]
async fn get_saved_searches(
    state: State<'_, storage::Storage>,
) -> Result<Vec<storage::SavedSearch>, AppError> {
    state.saved_searches().await
}

#[tauri::command]
async fn change_saved_search(
    action: storage::SavedSearchAction,
    state: State<'_, storage::Storage>,
) -> Result<Vec<storage::SavedSearch>, AppError> {
    state.change_saved_search(action).await
}

#[tauri::command]
async fn is_local_favorite(
    key: storage::FavoriteKey,
    state: State<'_, storage::Storage>,
) -> Result<bool, AppError> {
    #[cfg(feature = "smoke-test")]
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("favorites-restore")
        && key.post_id == 1270235
    {
        // 测试专用乱序回执，模拟切图后旧状态迟到；生产构建不启用。
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    state.is_favorite(key).await
}
#[tauri::command]
async fn add_local_favorite(
    token: String,
    resources: State<'_, Arc<Resources>>,
    state: State<'_, storage::Storage>,
) -> Result<bool, AppError> {
    // IPC只接收当前受控标识，不能提交任意图片元数据、路径或URL。
    state.add_favorite(resources.trusted_post(&token)?).await
}
#[tauri::command]
async fn record_view(
    token: String,
    resources: State<'_, Arc<Resources>>,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    delay_reconciliation_write().await;
    state.record_view(resources.trusted_post(&token)?).await
}
#[tauri::command]
async fn get_view_history(
    query: storage::ViewQuery,
    state: State<'_, storage::Storage>,
) -> Result<storage::ViewPage, AppError> {
    state.view_history(query).await
}
#[tauri::command]
async fn clear_view_history(state: State<'_, storage::Storage>) -> Result<(), AppError> {
    state.clear_view_history().await
}
#[tauri::command]
async fn remove_local_favorite(
    key: storage::FavoriteKey,
    state: State<'_, storage::Storage>,
) -> Result<bool, AppError> {
    #[cfg(feature = "smoke-test")]
    {
        delay_reconciliation_write().await;
        static FAIL_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if matches!(
            std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
            Ok("saved-reconcile" | "saved-tag-search")
        ) && FAIL_ONCE.swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(AppError::new("storage", "测试专用本地写入失败"));
        }
    }
    state.remove_favorite(key).await
}

#[cfg(feature = "smoke-test")]
async fn delay_reconciliation_write() {
    if matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("saved-reconcile" | "saved-tag-search")
    ) {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
}
#[tauri::command]
async fn get_local_favorites(
    query: storage::FavoriteQuery,
    state: State<'_, storage::Storage>,
) -> Result<storage::FavoritePage, AppError> {
    state.local_favorites(query).await
}
#[tauri::command]
async fn export_local_favorites(
    app: tauri::AppHandle,
    state: State<'_, storage::Storage>,
) -> Result<storage::ExportReceipt, AppError> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|_| AppError::new("export_file", "无法解析应用导出目录"))?
        .join("collection-exports");
    state.export_favorites(directory).await
}

#[tauri::command]
async fn preview_favorite_import(
    json: String,
    state: State<'_, storage::Storage>,
) -> Result<storage::ImportReview, AppError> {
    state.preview_import(json).await
}
#[tauri::command]
async fn import_local_favorites(
    json: String,
    expected: storage::ImportReview,
    state: State<'_, storage::Storage>,
) -> Result<storage::ImportReview, AppError> {
    state.import_favorites(json, expected).await
}

#[tauri::command]
async fn remove_local_favorites(
    batch: storage::FavoriteBatch,
    state: State<'_, storage::Storage>,
) -> Result<usize, AppError> {
    state.remove_favorites(batch).await
}

#[tauri::command]
async fn get_search_history(
    query: storage::HistoryQuery,
    state: State<'_, storage::Storage>,
) -> Result<storage::HistoryPage, AppError> {
    state.search_history(query).await
}
#[tauri::command]
async fn clear_search_history(state: State<'_, storage::Storage>) -> Result<(), AppError> {
    state.clear_search_history().await
}

#[tauri::command]
fn cancel_saved_post(state: State<'_, Arc<Resources>>) {
    state.cancel_lookup();
}

#[tauri::command]
async fn reopen_saved_post(
    key: storage::FavoriteKey,
    mode: Mode,
    connection: Option<ConnectionPreference>,
    state: State<'_, Arc<Resources>>,
    storage: State<'_, storage::Storage>,
) -> Result<ReopenedPost, AppError> {
    key.validate()?;
    let _permit = state
        .lookups
        .try_acquire()
        .map_err(|_| AppError::new("busy", "图片读取正在退出，请稍后重试"))?;
    state.cancel_lookup();
    let mut cancelled = state.lookup.subscribe();
    let revision = *cancelled.borrow();
    let mut changed = state.generation.subscribe();
    let generation = *changed.borrow();
    let rating = storage.settings().await?.rating;
    if generation == 0 || !state.current(generation) || *cancelled.borrow() != revision {
        return Err(AppError::cancelled());
    }
    let post = tokio::select! {
        _=cancelled.changed()=>return Err(AppError::cancelled()),
        _=changed.changed()=>return Err(AppError::cancelled()),
        result=async {
            #[cfg(feature="smoke-test")]
            if matches!(std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(), Ok("saved-reopen" | "saved-reopen-restore")) { tokio::time::sleep(std::time::Duration::from_millis(200)).await; }
            providers::lookup::read(&state.client,key,rating,mode==Mode::Offline,connection.unwrap_or_default(),state.parsers.clone()).await
        }=>result?,
    };
    if storage.settings().await?.rating != rating {
        return Err(AppError::cancelled());
    }
    Ok(ReopenedPost {
        post: state.register_lookup(generation, revision, post.post, mode == Mode::Offline)?,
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

#[tauri::command]
async fn list_posts(
    spec: SearchSpec,
    mode: Mode,
    generation: u64,
    connection: Option<ConnectionPreference>,
    state: State<'_, Arc<Resources>>,
) -> Result<Page, AppError> {
    let spec = spec.normalized()?;
    spec.validate_list_capability()?;
    state.begin(generation)?;
    let mut changed = state.generation.subscribe();
    if !state.current(generation) {
        return Err(AppError::cancelled());
    }
    let _permit = state
        .lists
        .try_acquire()
        .map_err(|_| AppError::new("busy", "列表请求正在退出，请稍后重试"))?;
    let result = match mode {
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
            .await?
        }
        Mode::Live => tokio::select! {
            _ = changed.changed() => return Err(AppError::cancelled()),
            result = async {
                #[cfg(feature = "smoke-test")]
                if pagination_smoke_enabled() {
                    return pagination_fixture(&spec, state.parsers.clone()).await;
                }
                providers::fetch_list(&state.client, &spec, connection.unwrap_or_default(), state.parsers.clone()).await
            } => result?,
        },
    };
    #[cfg(feature = "smoke-test")]
    let result = {
        let mut result = result;
        // 只在测试构建中提供千条元数据；正常命令仍受分页上限约束。
        if mode == Mode::Offline
            && matches!(
                std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
                Ok("grid" | "grid-keyboard" | "performance" | "display-save" | "display-restore")
            )
            && !result.posts.is_empty()
        {
            result.posts = (0..1000)
                .map(|i| {
                    let template = &result.posts[i % result.posts.len()];
                    let mut post = template.post.clone();
                    post.post_id = i as u64 + 1;
                    providers::ParsedPost {
                        post,
                        preview_url: template.preview_url.clone(),
                    }
                })
                .collect();
        }
        result
    };
    let mut entries = state.entries.lock().expect("资源表锁");
    if !state.current(generation) {
        return Err(AppError::cancelled());
    }
    let mut posts = Vec::new();
    for mut item in result.posts {
        let token = format!("{}-{}-{}", generation, spec.site.name(), item.post.post_id);
        let source = match mode {
            Mode::Live => Source::Remote(item.preview_url),
            Mode::Offline => Source::Offline(resources::placeholder(item.post.post_id)),
        };
        #[cfg(feature = "smoke-test")]
        let source = if pagination_smoke_enabled() {
            Source::Offline(resources::placeholder(item.post.post_id))
        } else {
            source
        };
        entries.insert(
            token.clone(),
            Arc::new(Entry {
                generation,
                source,
                read_lock: Mutex::new(()),
            }),
        );
        item.post.preview_token = token.clone();
        state
            .posts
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

#[cfg(feature = "smoke-test")]
fn pagination_smoke_enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("pagination")
}

#[cfg(feature = "smoke-test")]
async fn pagination_fixture(
    spec: &SearchSpec,
    parsers: Arc<tokio::sync::Semaphore>,
) -> Result<providers::ProviderPage, AppError> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SECOND_FAILED: AtomicBool = AtomicBool::new(false);
    if spec.page == 2 && !SECOND_FAILED.swap(true, Ordering::SeqCst) {
        return Err(AppError::new("network", "分页模拟网络失败"));
    }
    let mut fixture_spec = spec.clone();
    fixture_spec.page = 1;
    let mut result = providers::parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        fixture_spec,
        ConnectionPath::Offline,
        parsers,
    )
    .await?;
    if result.posts.len() != 3 {
        return Err(AppError::contract());
    }
    let indices: &[usize] = match spec.page {
        1 => &[0, 1, 0],
        2 => &[1, 0, 1],
        3 => &[2, 1],
        _ => return Err(AppError::contract()),
    };
    result.posts = indices
        .iter()
        .map(|&index| providers::ParsedPost {
            post: result.posts[index].post.clone(),
            preview_url: result.posts[index].preview_url.clone(),
        })
        .collect();
    result.connection = ConnectionPath::Api;
    result.has_next = (spec.page == 3).then_some(false);
    Ok(result)
}

#[tauri::command]
fn cancel_requests(state: State<'_, Arc<Resources>>) {
    state.cancel();
}

#[tauri::command]
async fn clear_preview_cache(state: State<'_, Arc<Resources>>) -> Result<(), AppError> {
    state.clear_preview_cache().await
}

#[tauri::command]
fn acquire_preview(
    token: String,
    priority: Option<PreviewPriority>,
    state: State<'_, Arc<Resources>>,
) -> Result<String, AppError> {
    if token.len() > 128 {
        return Err(AppError::new("invalid_input", "预览标识过长"));
    }
    state.acquire_preview_with_priority(&token, priority.unwrap_or_default())
}

#[tauri::command]
fn set_preview_priority(
    resource: String,
    priority: PreviewPriority,
    revision: u64,
    state: State<'_, Arc<Resources>>,
) -> Result<(), AppError> {
    if resource.len() > 160 {
        return Err(AppError::new("invalid_input", "预览租约标识过长"));
    }
    state.set_preview_priority(&resource, priority, revision)
}

#[tauri::command]
fn release_preview(resource: String, state: State<'_, Arc<Resources>>) -> Result<(), AppError> {
    if resource.len() > 160 {
        return Err(AppError::new("invalid_input", "预览租约标识过长"));
    }
    state.release_preview(&resource);
    Ok(())
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn seed_view_history(
    resources: State<'_, Arc<Resources>>,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("view-pages") {
        return Err(AppError::new(
            "fixture_unavailable",
            "夹具仅限专用历史分页场景",
        ));
    }
    for site in [Site::Yandere, Site::Konachan] {
        if !state
            .view_history(storage::ViewQuery {
                site,
                rating: Rating::All,
                before: None,
                limit: 1,
            })
            .await?
            .items
            .is_empty()
        {
            return Err(AppError::new(
                "fixture_unavailable",
                "夹具需要空的专用查看历史",
            ));
        }
    }
    let template = resources
        .posts
        .lock()
        .expect("图片元数据锁")
        .values()
        .find(|post| post.post_id == 1270237)
        .cloned()
        .ok_or_else(AppError::contract)?;
    for id in 1..=42 {
        let mut post = template.clone();
        post.post_id = id;
        post.content_rating = if id % 2 == 0 {
            core::ContentRating::Unknown
        } else {
            core::ContentRating::Safe
        };
        state.record_view(post).await?;
    }
    let mut other = template;
    other.site = Site::Konachan;
    other.post_id = 42;
    state.record_view(other).await
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SmokeReport {
    passed: bool,
    mode: Mode,
    posts: usize,
    decoded: usize,
    stage: String,
    alert: String,
    connection: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache: Option<PreviewCacheReport>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreviewCacheReport {
    samples: Vec<PreviewCacheSample>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreviewCacheSample {
    phase: String,
    decode_ms: f64,
    width: u32,
    height: u32,
    memory_hits: u64,
    disk_hits: u64,
    network_attempts: u64,
    network_bytes: u64,
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn preview_read_stats(state: State<'_, Arc<Resources>>) -> resources::PreviewReadStats {
    state.preview_read_stats()
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn preview_lease_active(resource: String, state: State<'_, Arc<Resources>>) -> bool {
    state.lease_active(&resource)
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn preview_lease_priority(
    resource: String,
    state: State<'_, Arc<Resources>>,
) -> Option<PreviewPriority> {
    state.lease_priority(&resource)
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn smoke_stage(stage: String) {
    if stage.len() <= 64
        && stage
            .bytes()
            .all(|value| value.is_ascii_lowercase() || value == b'-')
    {
        eprintln!("M0_SMOKE_STAGE {stage}");
    }
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn finish_smoke(app: tauri::AppHandle, report: SmokeReport) {
    if report.cache.as_ref().is_some_and(|cache| {
        cache.samples.len() > 8
            || cache.samples.iter().any(|sample| {
                !matches!(sample.phase.as_str(), "cold" | "memory" | "disk")
                    || !sample.decode_ms.is_finite()
                    || sample.decode_ms < 0.0
            })
    }) {
        app.exit(1);
        return;
    }
    println!(
        "M0_SMOKE {}",
        serde_json::to_string(&report).expect("测试报告")
    );
    app.exit(if report.passed { 0 } else { 1 });
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn seed_favorite_batch(
    resources: State<'_, Arc<Resources>>,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    if !matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("favorites-batch" | "favorites-export")
    ) {
        return Err(AppError::new(
            "fixture_unavailable",
            "批量收藏夹具仅用于对应测试场景",
        ));
    }
    for site in [Site::Yandere, Site::Konachan] {
        let existing = state
            .local_favorites(storage::FavoriteQuery {
                site,
                rating: Rating::All,
                tag: None,
                before: None,
                limit: 1,
            })
            .await?;
        if !existing.items.is_empty() {
            return Err(AppError::new(
                "fixture_unavailable",
                "夹具需要空的专用测试数据库",
            ));
        }
    }
    let template = resources
        .posts
        .lock()
        .expect("图片元数据锁")
        .values()
        .find(|post| post.post_id == 1270237)
        .cloned()
        .ok_or_else(AppError::contract)?;
    for id in 1..=30 {
        let mut post = template.clone();
        post.post_id = id;
        post.content_rating = if id % 2 == 0 {
            core::ContentRating::Unknown
        } else {
            core::ContentRating::Safe
        };
        post.tags = vec![if id <= 10 { "first" } else { "other" }.into()];
        state.add_favorite(post).await?;
    }
    let mut other = template;
    other.site = Site::Konachan;
    other.post_id = 30;
    state.add_favorite(other).await?;
    Ok(())
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PerformanceReport {
    passed: bool,
    stage: String,
    ready_ms: f64,
    phases: Vec<FramePhase>,
    max_mounted: usize,
    max_decoded: usize,
    viewport_width: u32,
    viewport_height: u32,
    device_pixel_ratio: f64,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FramePhase {
    name: String,
    timestamps_ms: Vec<f64>,
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn finish_performance(app: tauri::AppHandle, report: PerformanceReport) -> Result<(), AppError> {
    // 测量专用 IPC 也有界；生产构建不注册该命令。
    if report.stage.len() > 64
        || report.phases.len() > 4
        || !report.ready_ms.is_finite()
        || report.phases.iter().any(|phase| {
            phase.name.len() > 32
                || phase.timestamps_ms.len() > 10_000
                || phase.timestamps_ms.iter().any(|value| !value.is_finite())
        })
    {
        return Err(AppError::new("invalid_input", "测量报告超出范围"));
    }
    println!(
        "M1_PERFORMANCE {}",
        serde_json::to_string(&report).expect("测量报告")
    );
    app.exit(if report.passed { 0 } else { 1 });
    Ok(())
}

pub fn run() {
    #[cfg(feature = "smoke-test")]
    eprintln!("M0_SMOKE_START");
    let resources = Arc::new(Resources::new().expect("HTTP 客户端初始化失败"));
    let builder = tauri::Builder::default().manage(resources).setup(|app| {
        // 目录仅由 Tauri 解析，IPC 不接受数据库路径或任意 SQL。
        let directory = app.path().app_data_dir()?;
        let storage = storage::Storage::start(directory)
            .map_err(|_| std::io::Error::other("本地数据线程启动失败"))?;
        app.manage(storage);
        let cache_ready = app.path().app_cache_dir().is_ok_and(|directory| {
            app.state::<Arc<Resources>>()
                .enable_disk_cache(directory)
                .is_ok()
        });
        if !cache_ready {
            eprintln!("无法启动预览磁盘缓存线程；继续使用内存缓存");
        }
        Ok(())
    });
    #[cfg(feature = "smoke-test")]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            suggest_tags,
            cancel_tag_suggestions,
            list_posts,
            cancel_requests,
            clear_preview_cache,
            acquire_preview,
            release_preview,
            set_preview_priority,
            get_settings,
            save_rating,
            save_display,
            save_search,
            get_saved_searches,
            change_saved_search,
            is_local_favorite,
            add_local_favorite,
            remove_local_favorite,
            get_local_favorites,
            export_local_favorites,
            preview_favorite_import,
            import_local_favorites,
            remove_local_favorites,
            get_search_history,
            clear_search_history,
            record_view,
            open_post_link,
            get_view_history,
            reopen_saved_post,
            cancel_saved_post,
            clear_view_history,
            preview_lease_active,
            preview_lease_priority,
            preview_read_stats,
            smoke_stage,
            finish_smoke,
            seed_favorite_batch,
            seed_view_history,
            finish_performance
        ])
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                eprintln!("M0_SMOKE_PAGE_READY");
                let mode =
                    std::env::var("ANIMEWALLPAPER_SMOKE").unwrap_or_else(|_| "offline".into());
                // 真实渲染断言需要映射到桌面的窗口；不绕过页面可见性或动画帧。
                let window = webview.window();
                eprintln!(
                    "M0_SMOKE_WINDOW_BEFORE visible={:?} minimized={:?} focused={:?}",
                    window.is_visible(),
                    window.is_minimized(),
                    window.is_focused()
                );
                let shown = window.show();
                let restored = window.unminimize();
                let focused = window.set_focus();
                eprintln!(
                    "M0_SMOKE_WINDOW_SHOW show={shown:?} restore={restored:?} focus={focused:?}"
                );
                if matches!(mode.as_str(), "preview-cache-cold" | "preview-cache-warm") {
                    let script = include_str!("../../scripts/webview-cache-smoke.js")
                        .replace("__CACHE_MODE__", &mode);
                    webview.eval(script).expect("注入真实缓存验证");
                } else if mode == "metadata-live" {
                    webview
                        .eval(include_str!("../../scripts/webview-metadata-smoke.js"))
                        .expect("注入独立元数据验证");
                } else if mode == "performance" {
                    webview
                        .eval(include_str!("../../scripts/webview-performance.js"))
                        .expect("注入性能测量");
                } else if matches!(
                    mode.as_str(),
                    "offline"
                        | "ui"
                        | "live"
                        | "webpage"
                        | "grid"
                        | "grid-keyboard"
                        | "query"
                        | "cache-clear"
                        | "settings-save"
                        | "settings-restore"
                        | "display-save"
                        | "display-restore"
                        | "search-offline"
                        | "tag-completion"
                        | "tag-completion-api"
                        | "search-api"
                        | "search-webpage"
                        | "pagination"
                        | "query-save"
                        | "query-restore"
                        | "viewer"
                        | "saved-create"
                        | "saved-restore"
                        | "home-create"
                        | "home-restore"
                        | "home-fallback"
                        | "favorites-save"
                        | "favorites-restore"
                        | "favorites-batch"
                        | "favorites-batch-restore"
                        | "history-save"
                        | "history-restore"
                        | "view-save"
                        | "view-restore"
                        | "view-pages"
                        | "favorites-export"
                        | "favorites-export-restore"
                        | "favorites-import"
                        | "favorites-import-restore"
                        | "saved-reopen"
                        | "saved-reopen-restore"
                        | "saved-reopen-live"
                        | "saved-reopen-webpage"
                        | "variants"
                        | "variants-live"
                        | "saved-reconcile"
                        | "saved-tag-search"
                        | "order-save"
                        | "order-restore"
                        | "order-api"
                        | "order-webpage"
                        | "score-save"
                        | "score-restore"
                        | "score-api"
                        | "score-webpage"
                        | "area-save"
                        | "area-restore"
                        | "area-api"
                        | "area-webpage"
                        | "ratio-save"
                        | "ratio-restore"
                        | "ratio-api"
                        | "ratio-webpage"
                        | "score-range-save"
                        | "score-range-restore"
                        | "score-range-api"
                        | "score-range-webpage"
                        | "dimensions-save"
                        | "dimensions-restore"
                        | "dimensions-api"
                        | "dimensions-webpage"
                        | "aspect-range-save"
                        | "aspect-range-restore"
                        | "aspect-range-api"
                        | "aspect-range-webpage"
                ) {
                    let script = include_str!("../../scripts/webview-smoke.js")
                        .replace("__SMOKE_MODE__", &mode);
                    webview.eval(script).expect("注入原型冒烟测试");
                }
            }
        });
    #[cfg(not(feature = "smoke-test"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        suggest_tags,
        cancel_tag_suggestions,
        list_posts,
        cancel_requests,
        clear_preview_cache,
        acquire_preview,
        release_preview,
        set_preview_priority,
        get_settings,
        save_rating,
        save_display,
        save_search,
        get_saved_searches,
        change_saved_search,
        is_local_favorite,
        add_local_favorite,
        remove_local_favorite,
        get_local_favorites,
        export_local_favorites,
        preview_favorite_import,
        import_local_favorites,
        remove_local_favorites,
        get_search_history,
        clear_search_history,
        record_view,
        open_post_link,
        get_view_history,
        reopen_saved_post,
        cancel_saved_post,
        clear_view_history
    ]);
    builder
        .register_asynchronous_uri_scheme_protocol("preview", |context, request, responder| {
            let state = context
                .app_handle()
                .state::<Arc<Resources>>()
                .inner()
                .clone();
            let token = request.uri().path().trim_start_matches('/').to_owned();
            let allowed = context.webview_label() == "main"
                && request.method() == tauri::http::Method::GET
                && request.uri().query().is_none();
            tauri::async_runtime::spawn(async move {
                let result = if allowed {
                    state.read(&token).await
                } else {
                    Err(AppError::new("resource_denied", "资源请求被拒绝"))
                };
                let response = match result {
                    Ok((body, mime)) => tauri::http::Response::builder()
                        .header("Content-Type", mime)
                        .header("Cache-Control", "no-store")
                        .header("X-Content-Type-Options", "nosniff")
                        .body(body),
                    Err(_) => tauri::http::Response::builder()
                        .status(400)
                        .header("Content-Type", "text/plain")
                        .body(b"Preview unavailable".to_vec()),
                };
                responder.respond(response.expect("资源响应"));
            });
        })
        .run(tauri::generate_context!())
        .expect("应用启动失败");
}
