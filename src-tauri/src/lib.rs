pub mod auth;
pub mod core;
pub mod providers;
pub mod resources;
pub mod storage;

use core::{AppError, ConnectionPath, ConnectionPreference, Mode, Page, Rating, SearchSpec, Site};
use resources::{Entry, Resources, Source};
use std::sync::Arc;
use tauri::{Manager, State};
use tokio::sync::Mutex;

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
            result = providers::fetch_list(&state.client, &spec, connection.unwrap_or_default(), state.parsers.clone()) => result?,
        },
    };
    #[cfg(feature = "smoke-test")]
    let result = {
        let mut result = result;
        // 只在测试构建中提供千条元数据；正常命令仍受分页上限约束。
        if mode == Mode::Offline
            && std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("grid")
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
        entries.insert(
            token.clone(),
            Arc::new(Entry {
                generation,
                source,
                bytes: Mutex::new(None),
            }),
        );
        item.post.preview_token = token;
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

#[tauri::command]
fn cancel_requests(state: State<'_, Arc<Resources>>) {
    state.cancel();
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
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn finish_smoke(app: tauri::AppHandle, report: SmokeReport) {
    println!(
        "M0_SMOKE {}",
        serde_json::to_string(&report).expect("测试报告")
    );
    app.exit(if report.passed { 0 } else { 1 });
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
        Ok(())
    });
    #[cfg(feature = "smoke-test")]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            list_posts,
            cancel_requests,
            get_settings,
            save_rating,
            finish_smoke
        ])
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                eprintln!("M0_SMOKE_PAGE_READY");
                let mode =
                    std::env::var("ANIMEWALLPAPER_SMOKE").unwrap_or_else(|_| "offline".into());
                if matches!(
                    mode.as_str(),
                    "offline"
                        | "live"
                        | "webpage"
                        | "grid"
                        | "query"
                        | "settings-save"
                        | "settings-restore"
                ) {
                    let script = include_str!("../../scripts/webview-smoke.js")
                        .replace("__SMOKE_MODE__", &mode);
                    webview.eval(script).expect("注入原型冒烟测试");
                }
            }
        });
    #[cfg(not(feature = "smoke-test"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        list_posts,
        cancel_requests,
        get_settings,
        save_rating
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
