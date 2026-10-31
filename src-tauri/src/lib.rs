pub mod accounts;
pub mod auth;
#[cfg(feature = "smoke-test")]
mod backup_write_validation;
mod build_identity;
#[cfg(feature = "smoke-test")]
mod competition;
pub mod core;
#[cfg(feature = "smoke-test")]
mod directory_read_validation;
#[cfg(feature = "smoke-test")]
mod download_list_validation;
pub mod downloads;
mod favorite_export;
#[cfg(feature = "smoke-test")]
mod favorite_import_validation;
#[cfg(feature = "smoke-test")]
mod favorite_list_validation;
#[cfg(feature = "smoke-test")]
mod history_list_validation;
#[cfg(feature = "smoke-test")]
mod image_ready_diagnostics;
#[cfg(feature = "smoke-test")]
mod image_visibility;
#[cfg(feature = "smoke-test")]
mod input_validation;
mod instance;
#[cfg(feature = "smoke-test")]
mod list_validation;
mod login_persistence;
#[cfg(feature = "smoke-test")]
mod measurement_preflight;
#[cfg(feature = "smoke-test")]
mod native_frames;
#[cfg(feature = "smoke-test")]
mod performance_grid;
pub mod platform;
#[cfg(feature = "smoke-test")]
mod popular_validation;
pub mod providers;
#[cfg(feature = "smoke-test")]
mod query_save_validation;
#[cfg(feature = "smoke-test")]
mod recovery_scale_validation;
#[cfg(feature = "smoke-test")]
mod render_validation;
pub mod resources;
#[cfg(feature = "smoke-test")]
mod saved_drafts_validation;
#[cfg(feature = "smoke-test")]
mod security_validation;
#[cfg(feature = "smoke-test")]
mod smoke_account;
pub mod storage;
#[cfg(feature = "smoke-test")]
mod transport_probe;
#[cfg(feature = "smoke-test")]
mod viewer_preview_validation;
#[cfg(feature = "smoke-test")]
mod window_close_validation;

use core::{AppError, ConnectionPath, ConnectionPreference, Mode, Page, Rating, SearchSpec, Site};
use resources::{Entry, PreviewPriority, Resources, Source};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use storage::snapshots::profiles::selection::controller::Controller as RecoverySelection;
use tauri::{Manager, State};
use tokio::sync::Mutex;

static LINK_OPEN_SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static SNAPSHOT_OPEN_SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
fn business_root(app: &tauri::AppHandle) -> Result<std::path::PathBuf, AppError> {
    #[cfg(target_os = "linux")]
    if let Some(selection) = app.try_state::<Arc<RecoverySelection>>() {
        return selection
            .routes
            .as_ref()
            .map(|routes| routes.data.clone())
            .ok_or_else(|| {
                selection
                    .startup_error
                    .clone()
                    .unwrap_or_else(AppError::contract)
            });
    }
    app.path()
        .app_data_dir()
        .map_err(|_| AppError::new("snapshot_file", "无法定位数据库快照目录"))
}
fn snapshot_root(app: &tauri::AppHandle) -> Result<std::path::PathBuf, AppError> {
    #[cfg(target_os = "linux")]
    if let Some(selection) = app.try_state::<Arc<RecoverySelection>>()
        && selection.routes.is_none()
    {
        return Ok(selection.bootstrap().join("database-snapshots"));
    }
    business_root(app).map(|path| path.join("database-snapshots"))
}
fn recovery_root(app: &tauri::AppHandle) -> Result<std::path::PathBuf, AppError> {
    #[cfg(target_os = "linux")]
    if let Some(selection) = app.try_state::<Arc<RecoverySelection>>() {
        return Ok(selection.bootstrap().join("recovery-profiles"));
    }
    app.path()
        .app_data_dir()
        .map(|path| path.join("recovery-profiles"))
        .map_err(|_| AppError::new("recovery_profile_file", "无法定位恢复副本目录"))
}
#[cfg(target_os = "linux")]
async fn selection_work<T: Send + 'static>(
    app: tauri::AppHandle,
    work: impl FnOnce(&RecoverySelection) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let permit = SLOTS
        .try_acquire()
        .map_err(|_| AppError::new("recovery_selection_busy", "恢复选择仍在核验，请稍后再试"))?;
    let selection = app
        .try_state::<Arc<RecoverySelection>>()
        .ok_or_else(AppError::contract)?
        .inner()
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        work(&selection)
    })
    .await
    .map_err(|_| AppError::contract())?
}
#[tauri::command]
async fn get_recovery_selection(
    app: tauri::AppHandle,
) -> Result<core::recovery::SelectionStatus, AppError> {
    #[cfg(target_os = "linux")]
    {
        #[cfg(feature = "smoke-test")]
        if SELECTION_READBACK_FAILURE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::contract());
        }
        selection_work(app, RecoverySelection::status).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Ok(core::recovery::SelectionStatus {
            supported: false,
            current_profile_id: None,
            next_profile_id: None,
            next_known: true,
            blocked: false,
            pending: false,
            selection_error: None,
        })
    }
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn fail_selection_read_smoke() -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("selection-read-states") {
        return Err(AppError::new("invalid_input", "仅供恢复状态读取测试"));
    }
    #[cfg(target_os = "linux")]
    SELECTION_READBACK_FAILURE.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}
#[cfg(all(target_os = "linux", feature = "smoke-test"))]
static SELECTION_READBACK_FAILURE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[tauri::command]
async fn review_recovery_selection(
    app: tauri::AppHandle,
    profile_id: Option<String>,
    discard_pending: bool,
) -> Result<core::recovery::SelectionReview, AppError> {
    #[cfg(target_os = "linux")]
    {
        selection_work(app, move |selection| {
            selection.prepare(profile_id.as_deref(), discard_pending)
        })
        .await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, profile_id, discard_pending);
        Err(AppError::new(
            "recovery_profile_platform",
            "当前平台尚不支持下次启动选择",
        ))
    }
}
#[tauri::command]
async fn confirm_recovery_selection(app: tauri::AppHandle, token: String) -> Result<(), AppError> {
    #[cfg(target_os = "linux")]
    {
        selection_work(app, move |selection| selection.confirm(&token)).await?;
        #[cfg(feature = "smoke-test")]
        {
            static LOST_ONCE: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(true);
            let mode = std::env::var("ANIMEWALLPAPER_SMOKE").unwrap_or_default();
            if matches!(
                mode.as_str(),
                "recovery-selection-lost-receipt"
                    | "recovery-selection-lost-readback"
                    | "recovery-selection-saved-readback"
            ) && LOST_ONCE.swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                SELECTION_READBACK_FAILURE.store(
                    mode != "recovery-selection-lost-receipt",
                    std::sync::atomic::Ordering::SeqCst,
                );
                if mode != "recovery-selection-saved-readback" {
                    return Err(AppError::contract());
                }
            }
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, token);
        Err(AppError::contract())
    }
}
#[tauri::command]
async fn cancel_recovery_selection(app: tauri::AppHandle, token: String) -> Result<(), AppError> {
    #[cfg(target_os = "linux")]
    {
        selection_work(app, move |selection| selection.cancel(&token)).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, token);
        Err(AppError::contract())
    }
}
#[tauri::command]
async fn get_recovery_profiles(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
) -> Result<storage::snapshots::profiles::Profiles, AppError> {
    #[cfg(feature = "smoke-test")]
    backup_write_validation::before_read(true)?;
    storage
        .recovery_profiles(recovery_root(&app)?, app.config().identifier.clone(), None)
        .await
}
#[tauri::command]
async fn create_recovery_profile(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::profiles::Profile, AppError> {
    #[cfg(feature = "smoke-test")]
    backup_write_validation::before_create(true);
    let profile = storage
        .create_recovery_profile(
            snapshot_root(&app)?,
            recovery_root(&app)?,
            expected,
            app.config().identifier.clone(),
        )
        .await?;
    #[cfg(feature = "smoke-test")]
    backup_write_validation::after_create(true)?;
    Ok(profile)
}
#[tauri::command]
async fn create_database_recovery_profile(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::profiles::Profile, AppError> {
    #[cfg(feature = "smoke-test")]
    backup_write_validation::before_create(true);
    let profile = storage
        .create_database_recovery_profile(
            snapshot_root(&app)?,
            recovery_root(&app)?,
            expected,
            app.config().identifier.clone(),
        )
        .await?;
    #[cfg(feature = "smoke-test")]
    backup_write_validation::after_create(true)?;
    Ok(profile)
}
#[tauri::command]
async fn verify_recovery_profile(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::profiles::Manifest,
) -> Result<storage::snapshots::profiles::Profile, AppError> {
    storage
        .verify_recovery_profile(
            recovery_root(&app)?,
            expected,
            app.config().identifier.clone(),
        )
        .await
}
#[tauri::command]
async fn launch_recovery_profile(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::profiles::Manifest,
) -> Result<(), AppError> {
    let executable = std::env::current_exe()
        .map_err(|_| AppError::new("recovery_profile_launch", "无法定位当前应用"))?;
    storage
        .launch_recovery_profile(
            recovery_root(&app)?,
            expected,
            app.config().identifier.clone(),
            executable,
        )
        .await
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
fn recovery_profile_child_status(
    app: tauri::AppHandle,
    id: String,
    relaunch: bool,
) -> Result<bool, AppError> {
    storage::snapshots::profiles::child_status(
        &recovery_root(&app)?,
        &id,
        &app.config().identifier,
        relaunch,
    )
}
#[tauri::command]
async fn create_database_snapshot(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
) -> Result<storage::snapshots::SnapshotReceipt, AppError> {
    #[cfg(feature = "smoke-test")]
    backup_write_validation::before_create(false);
    let receipt = storage.create_snapshot(snapshot_root(&app)?).await?;
    #[cfg(feature = "smoke-test")]
    backup_write_validation::after_create(false)?;
    Ok(receipt)
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
fn backup_write_smoke_control(
    control: Option<backup_write_validation::Control>,
) -> Result<backup_write_validation::Stats, AppError> {
    backup_write_validation::control(control)
}
#[tauri::command]
async fn get_database_snapshots(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
) -> Result<storage::snapshots::SnapshotList, AppError> {
    #[cfg(feature = "smoke-test")]
    backup_write_validation::before_read(false)?;
    storage.snapshots(snapshot_root(&app)?).await
}
#[tauri::command]
async fn verify_database_snapshot(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::SnapshotReceipt, AppError> {
    storage
        .verify_snapshot(snapshot_root(&app)?, expected)
        .await
}
#[tauri::command]
async fn rehearse_database_snapshot(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::SnapshotRehearsal, AppError> {
    storage
        .rehearse_snapshot(snapshot_root(&app)?, expected)
        .await
}
#[tauri::command]
async fn create_snapshot_preview_backup(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::files::PreviewBackup, AppError> {
    storage
        .preview_backup_authorized(
            snapshot_root(&app)?,
            expected,
            downloads.backup_directories(),
        )
        .await
}
#[tauri::command]
async fn verify_snapshot_preview_backup(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::files::PreviewBackup, AppError> {
    storage
        .preview_backup(snapshot_root(&app)?, expected, None)
        .await
}
#[tauri::command]
async fn rehearse_snapshot_preview_backup(
    app: tauri::AppHandle,
    storage: State<'_, storage::Storage>,
    expected: storage::snapshots::SnapshotManifest,
) -> Result<storage::snapshots::files::PreviewRestore, AppError> {
    storage
        .rehearse_preview_backup(snapshot_root(&app)?, expected)
        .await
}
#[tauri::command]
async fn open_database_snapshot_directory(app: tauri::AppHandle) -> Result<(), AppError> {
    let permit = SNAPSHOT_OPEN_SLOT
        .try_acquire()
        .map_err(|_| AppError::new("snapshot_busy", "已有目录打开操作尚未结束"))?;
    let root = snapshot_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        platform::open_local(&root, platform::LocalTarget::Directory)
    })
    .await
    .map_err(|_| AppError::new("snapshot_file", "快照目录未打开"))?
}

// 首次下载必须明确选择目录；取消时不创建下载任务。
async fn confirm_download_directory(
    window: tauri::WebviewWindow,
    downloads: &downloads::manager::Downloads,
) -> Result<(), AppError> {
    if downloads.directory_confirmed() {
        return Ok(());
    }
    let revision = downloads.begin_directory_selection();
    let path = platform::choose_download_directory(window)
        .await?
        .ok_or_else(|| {
            AppError::new("download_directory_cancelled", "已取消目录选择，未开始下载")
        })?;
    downloads
        .complete_directory_selection(path, revision)
        .await?;
    Ok(())
}
#[tauri::command]
async fn save_post_preview(
    token: String,
    window: tauri::WebviewWindow,
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadTask, AppError> {
    #[cfg(feature = "smoke-test")]
    if let Some(result) = downloads
        .submission_smoke(resources.inner(), &token, "preview")
        .await
    {
        return result;
    }
    #[cfg(feature = "smoke-test")]
    if let Some(error) = preference_smoke_route("preview") {
        return Err(error);
    }
    confirm_download_directory(window, downloads.inner()).await?;
    downloads.start(resources.inner().clone(), token).await
}
#[tauri::command]
async fn save_post_sample(
    token: String,
    window: tauri::WebviewWindow,
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadTask, AppError> {
    #[cfg(feature = "smoke-test")]
    if let Some(result) = downloads
        .submission_smoke(resources.inner(), &token, "sample")
        .await
    {
        return result;
    }
    #[cfg(feature = "smoke-test")]
    if let Some(error) = preference_smoke_route("sample") {
        return Err(error);
    }
    confirm_download_directory(window, downloads.inner()).await?;
    downloads
        .start_sample(resources.inner().clone(), token)
        .await
}
#[tauri::command]
async fn save_post_original(
    token: String,
    window: tauri::WebviewWindow,
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadTask, AppError> {
    #[cfg(feature = "smoke-test")]
    if let Some(result) = downloads
        .submission_smoke(resources.inner(), &token, "original")
        .await
    {
        return result;
    }
    #[cfg(feature = "smoke-test")]
    if let Some(error) = preference_smoke_route("original") {
        return Err(error);
    }
    confirm_download_directory(window, downloads.inner()).await?;
    downloads
        .start_original(resources.inner().clone(), token)
        .await
}
#[tauri::command]
async fn retry_download(
    task_id: storage::ipc_integer::Integer,
    token: String,
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadTask, AppError> {
    downloads
        .retry(resources.inner().clone(), task_id.0, token)
        .await
}
#[tauri::command]
async fn get_download_preference(
    state: State<'_, storage::Storage>,
) -> Result<storage::DownloadPreference, AppError> {
    #[cfg(feature = "smoke-test")]
    downloads::manager::submission_smoke::before_preference_read().await?;
    state.download_preference().await
}
#[tauri::command]
async fn save_download_preference(
    variant: storage::DownloadPreference,
    state: State<'_, storage::Storage>,
) -> Result<storage::DownloadPreference, AppError> {
    state.save_download_preference(variant).await
}
#[tauri::command]
async fn get_download_tasks(
    before: Option<storage::ipc_integer::Integer>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadPage, AppError> {
    let before = before.map(|id| id.0);
    if let Some(id) = before {
        downloads::validate_ipc_task_id(id)?;
    }
    #[cfg(feature = "smoke-test")]
    history_list_validation::before_read().await?;
    #[cfg(feature = "smoke-test")]
    if let Some(page) = download_list_validation::page(before).await? {
        return Ok(page);
    }
    downloads.page(before).await
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn download_list_smoke_control(
    control: download_list_validation::Control,
) -> Result<download_list_validation::ReadStats, AppError> {
    download_list_validation::control(control)
}
#[tauri::command]
async fn review_download_history(
    before: Option<storage::ipc_integer::Integer>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<downloads::manager::DownloadHistoryPage, AppError> {
    let before = before.map(|id| id.0);
    if let Some(id) = before {
        downloads::validate_ipc_task_id(id)?;
    }
    downloads.review_history(before).await
}
#[tauri::command]
async fn clear_download_history(
    review_id: String,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<u32, AppError> {
    #[cfg(feature = "smoke-test")]
    history_list_validation::before_clear()?;
    let count = downloads.clear_history(&review_id).await?;
    #[cfg(feature = "smoke-test")]
    history_list_validation::after_clear()?;
    Ok(count)
}
#[tauri::command]
fn cancel_download_history_review(
    review_id: String,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<(), AppError> {
    downloads.cancel_history_review(&review_id)
}
#[tauri::command]
async fn save_post_jpeg(
    token: String,
    window: tauri::WebviewWindow,
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadTask, AppError> {
    #[cfg(feature = "smoke-test")]
    if let Some(result) = downloads
        .submission_smoke(resources.inner(), &token, "jpeg")
        .await
    {
        return result;
    }
    #[cfg(feature = "smoke-test")]
    if let Some(error) = preference_smoke_route("jpeg") {
        return Err(error);
    }
    confirm_download_directory(window, downloads.inner()).await?;
    downloads.start_jpeg(resources.inner().clone(), token).await
}
#[tauri::command]
fn get_download_recovery(
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> downloads::manager::RecoveryStatus {
    downloads.recovery_status()
}
#[tauri::command]
fn get_download_activity(
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Vec<downloads::manager::DownloadActivity> {
    downloads.activity()
}
#[tauri::command]
async fn cancel_download(
    task_id: storage::ipc_integer::Integer,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<(), AppError> {
    let task_id = task_id.0;
    downloads::validate_ipc_task_id(task_id)?;
    downloads.cancel(task_id).await
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn configure_download_progress_smoke(
    step: u8,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<(), AppError> {
    downloads.configure_progress_smoke(step).await
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn configure_download_history_smoke(
    step: u8,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<serde_json::Value, AppError> {
    downloads.configure_history_smoke(step).await
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn start_download_burst_smoke(
    post_ids: Vec<u64>,
    variant: String,
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<Vec<i64>, AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("performance-live")
        || !valid_measurement_download_variant(&variant)
        || !downloads.page(None).await?.items.is_empty()
    {
        return Err(AppError::cancelled());
    }
    let tokens = resources.smoke_download_tokens(&post_ids)?;
    let variant = variant.as_str();
    let downloads = downloads.inner();
    let resources = resources.inner();
    let start = |token: String| async move {
        if variant == "original" {
            downloads.start_original(resources.clone(), token).await
        } else if variant == "jpeg" {
            downloads.start_jpeg(resources.clone(), token).await
        } else if variant == "sample" {
            downloads.start_sample(resources.clone(), token).await
        } else {
            downloads.start(resources.clone(), token).await
        }
    };
    let (first, second) = tokio::try_join!(start(tokens[0].clone()), start(tokens[1].clone()))?;
    Ok(vec![first.task_id, second.task_id])
}
#[tauri::command]
async fn verify_download(
    task_id: storage::ipc_integer::Integer,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<storage::download_tasks::DownloadTask, AppError> {
    let task_id = task_id.0;
    downloads::validate_ipc_task_id(task_id)?;
    downloads.verify(task_id).await
}
#[tauri::command]
fn get_download_directory(
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<String, AppError> {
    downloads.directory()
}
#[tauri::command]
async fn choose_download_directory(
    window: tauri::WebviewWindow,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<Option<String>, AppError> {
    let revision = downloads.begin_directory_selection();
    let Some(path) = platform::choose_download_directory(window).await? else {
        return Ok(None);
    };
    downloads
        .complete_directory_selection(path, revision)
        .await
        .map(Some)
}
#[tauri::command]
async fn use_default_download_directory(
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<String, AppError> {
    downloads.use_default_directory().await
}
#[tauri::command]
async fn get_download_directory_preferences(
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<downloads::manager::DirectoryPreferences, AppError> {
    let result = downloads.directory_preferences().await;
    #[cfg(feature = "smoke-test")]
    directory_read_validation::after_read().await?;
    result
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn directory_read_smoke_control(
    control: directory_read_validation::Control,
    app: tauri::AppHandle,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<directory_read_validation::Status, AppError> {
    if !directory_read_validation::enabled() {
        return Err(AppError::contract());
    }
    if matches!(control, directory_read_validation::Control::Seed) {
        let path = business_root(&app)?.join("directory-read-fixture");
        let directory = path.clone();
        tauri::async_runtime::spawn_blocking(move || std::fs::create_dir_all(directory))
            .await
            .map_err(|_| AppError::contract())?
            .map_err(|_| AppError::contract())?;
        let revision = downloads.begin_directory_selection();
        downloads
            .complete_directory_selection(path, revision)
            .await?;
        downloads.remember_directory(true).await?;
    }
    directory_read_validation::control(control)
}
#[tauri::command]
async fn remember_download_directory(
    remember: bool,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<downloads::manager::DirectoryPreferences, AppError> {
    let result = downloads.remember_directory(remember).await;
    #[cfg(feature = "smoke-test")]
    directory_read_validation::after_write()?;
    result
}
#[tauri::command]
async fn open_download_file(
    task_id: storage::ipc_integer::Integer,
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<(), AppError> {
    let task_id = task_id.0;
    downloads::validate_ipc_task_id(task_id)?;
    downloads.open_file(task_id).await
}
#[tauri::command]
async fn open_download_directory(
    downloads: State<'_, Arc<downloads::manager::Downloads>>,
) -> Result<(), AppError> {
    downloads.open_directory().await
}

#[tauri::command]
async fn check_account_identity(
    input: providers::identity::CheckInput,
    generation: u64,
    state: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::identity::CheckReport, AppError> {
    state.check(input, generation).await
}

#[tauri::command]
async fn check_account_collection(
    input: providers::identity::CheckInput,
    generation: u64,
    state: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::collection_check::CollectionReport, AppError> {
    state.check_collection(input, generation, false).await
}

#[tauri::command]
async fn check_account_collection_semantics(
    input: providers::identity::CheckInput,
    generation: u64,
    state: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::collection_check::CollectionReport, AppError> {
    state.check_collection(input, generation, true).await
}

#[tauri::command]
async fn cancel_account_identity(
    site: Site,
    generation: u64,
    state: State<'_, providers::identity::IdentityChecks>,
) -> Result<(), AppError> {
    state.cancel(site, generation).await
}

#[tauri::command]
async fn connect_account_read(
    input: providers::identity::CheckInput,
    generation: u64,
    remember: Option<bool>,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
    persistence: State<'_, login_persistence::LoginPersistence>,
) -> Result<providers::account_read::ReadStatus, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::take_login() {
        return smoke_account::status(Site::Yandere);
    }
    persistence
        .connect(
            &reader,
            &checks,
            input,
            generation,
            remember.unwrap_or(false),
        )
        .await
}
#[tauri::command]
async fn get_account_read_status(
    site: Site,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
    persistence: State<'_, login_persistence::LoginPersistence>,
) -> Result<providers::account_read::ReadStatus, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        smoke_account::before_status().await;
        return smoke_account::status(site);
    }
    if site == Site::Yandere {
        persistence.restore(&reader, &checks).await;
    }
    reader.status(site).await
}
#[tauri::command]
async fn get_login_persistence_notice(
    persistence: State<'_, login_persistence::LoginPersistence>,
) -> Result<String, AppError> {
    Ok(persistence.notice().await)
}
#[tauri::command]
fn checkpoint_navigation(
    tokens: Vec<String>,
    keep: Vec<u64>,
    state: State<'_, Arc<Resources>>,
) -> Result<u64, AppError> {
    state.checkpoint_navigation(tokens, &keep)
}
#[tauri::command]
fn restore_navigation(
    id: u64,
    generation: u64,
    state: State<'_, Arc<Resources>>,
) -> Result<Vec<core::Post>, AppError> {
    state.restore_navigation(id, generation)
}
#[tauri::command]
async fn get_account_vote_availability(
    query: providers::account_read::VerifyQuery,
    reader: State<'_, providers::account_read::AccountReader>,
) -> Result<providers::account_read::VoteAvailability, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::vote_availability(query).await;
    }
    reader.vote_availability(query).await
}
#[tauri::command]
fn get_account_vote_scope(
    post_id: Option<u64>,
) -> Result<providers::account_read::VoteWriteScope, AppError> {
    #[cfg(all(feature = "account-write", feature = "smoke-test"))]
    if smoke_account::enabled() {
        return smoke_account::vote::scope();
    }
    providers::account_read::vote_scope(post_id)
}
#[tauri::command]
async fn review_account_vote(
    query: providers::account_read::VoteReviewQuery,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::VoteReviewReport, AppError> {
    #[cfg(all(feature = "account-write", feature = "smoke-test"))]
    if smoke_account::enabled() {
        return smoke_account::vote::review(query, generation).await;
    }
    reader.review_vote(&checks, query, generation).await
}
#[tauri::command]
async fn confirm_account_vote(
    query: providers::account_read::VoteConfirmation,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::VoteReceipt, AppError> {
    #[cfg(all(feature = "account-write", feature = "smoke-test"))]
    if smoke_account::enabled() {
        return smoke_account::vote::confirm(query).await;
    }
    reader.confirm_vote(&checks, query, generation).await
}
#[tauri::command]
async fn cancel_account_vote_review(
    query: providers::account_read::VoteReviewScope,
    reader: State<'_, providers::account_read::AccountReader>,
) -> Result<(), AppError> {
    #[cfg(all(feature = "account-write", feature = "smoke-test"))]
    if smoke_account::enabled() {
        return smoke_account::vote::discard(query);
    }
    reader.cancel_vote_review(query).await
}
#[cfg(all(feature = "account-write", feature = "smoke-test"))]
#[tauri::command]
fn configure_account_vote_smoke(
    control: smoke_account::vote::Control,
) -> Result<smoke_account::vote::Stats, AppError> {
    smoke_account::vote::configure(control)
}
#[tauri::command]
async fn get_account_mirror(
    query: providers::account_read::ReadQuery,
    reader: State<'_, providers::account_read::AccountReader>,
) -> Result<providers::account_read::ReadPage, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        smoke_account::before_page().await?;
        return smoke_account::page(query);
    }
    reader.page(query).await
}
#[tauri::command]
async fn refresh_account_mirror(
    site: Site,
    session_generation: u64,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::ReadStatus, AppError> {
    #[cfg(feature = "smoke-test")]
    if let Some(status) = smoke_account::continuation::restart_if_active(site, session_generation)?
    {
        return Ok(status);
    }
    #[cfg(feature = "smoke-test")]
    if site == Site::Yandere && smoke_account::take_refresh() {
        return smoke_account::status(site);
    }
    reader
        .refresh(&checks, site, session_generation, generation)
        .await
}
#[tauri::command]
async fn continue_account_mirror(
    site: Site,
    session_generation: u64,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::ReadStatus, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::continuation::run(site, session_generation).await;
    }
    reader
        .continue_read(&checks, site, session_generation, generation)
        .await
}
#[tauri::command]
async fn get_account_sync_history(
    query: providers::account_read::SyncHistoryQuery,
    reader: State<'_, providers::account_read::AccountReader>,
) -> Result<providers::account_read::SyncHistoryPage, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::sync_history(query).await;
    }
    reader.sync_history(query).await
}
#[tauri::command]
async fn clear_account_sync_history(
    query: providers::account_read::ClearHistoryQuery,
    reader: State<'_, providers::account_read::AccountReader>,
) -> Result<u32, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::clear_sync_history(query);
    }
    reader.clear_sync_history(query).await
}
#[tauri::command]
async fn inspect_account_sync(
    query: providers::account_read::SyncInspectionQuery,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::SyncInspection, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::inspect_sync(query).await;
    }
    reader.inspect_sync(&checks, query, generation).await
}
#[tauri::command]
async fn probe_account_pagination(
    query: providers::account_read::PaginationQuery,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::ReadPagination, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::probe_pagination(query).await;
    }
    reader
        .probe_pagination(&checks, query.site, query.session_generation, generation)
        .await
}
#[tauri::command]
async fn probe_account_post(
    query: providers::account_read::VerifyQuery,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::ReadVerification, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::probe(query).await;
    }
    reader.probe(&checks, query, generation).await
}
#[tauri::command]
async fn probe_account_unvoted(
    query: providers::account_read::VerifyQuery,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::ReadUnvoted, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::unvoted::probe(query).await;
    }
    reader.probe_unvoted(&checks, query, generation).await
}
#[tauri::command]
async fn verify_account_mirror(
    query: providers::account_read::VerifyQuery,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
) -> Result<providers::account_read::ReadVerification, AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::verify(query).await;
    }
    reader.verify(&checks, query, generation).await
}
#[tauri::command]
async fn cancel_account_read(
    site: Site,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
    persistence: State<'_, login_persistence::LoginPersistence>,
) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::cancel();
    }
    persistence.cancel(&reader, &checks, site, generation).await
}
#[tauri::command]
async fn disconnect_account_read(
    site: Site,
    generation: u64,
    reader: State<'_, providers::account_read::AccountReader>,
    checks: State<'_, providers::identity::IdentityChecks>,
    persistence: State<'_, login_persistence::LoginPersistence>,
) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    if smoke_account::enabled() {
        return smoke_account::logout();
    }
    persistence
        .disconnect(&reader, &checks, site, generation)
        .await
}

#[tauri::command]
async fn get_uploader_profile(
    name: String,
    state: State<'_, Arc<Resources>>,
) -> Result<providers::uploader::Profile, AppError> {
    #[cfg(feature = "smoke-test")]
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("navigation-history")
        && providers::uploader::valid_name(&name)
    {
        return Ok(providers::uploader::Profile { id: 123, name });
    }
    providers::uploader::read(&state.client, &name).await
}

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
    #[cfg(feature = "smoke-test")]
    {
        input_validation::suggestion();
        if let Some(result) = input_validation::expanded_candidates(&query) {
            return Ok(result);
        }
    }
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
    #[cfg(feature = "smoke-test")]
    input_validation::cancel();
    state.suggestions.cancel(generation)
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn input_smoke_state(expanded: Option<bool>) -> Result<input_validation::Stats, AppError> {
    input_validation::stats(expanded)
}

#[tauri::command]
async fn get_settings(state: State<'_, storage::Storage>) -> Result<storage::Settings, AppError> {
    #[cfg(feature = "smoke-test")]
    security_validation::settings_entered();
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
async fn save_search(
    spec: SearchSpec,
    generation: u64,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    query_save_validation::before_save().await?;
    let result = state.save_search_versioned(spec, generation).await;
    #[cfg(feature = "smoke-test")]
    query_save_validation::completed();
    result.map(|_| ())
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn query_save_smoke_state(release: bool) -> Result<query_save_validation::Stats, AppError> {
    query_save_validation::stats(release)
}

#[tauri::command]
async fn get_saved_searches(
    state: State<'_, storage::Storage>,
) -> Result<Vec<storage::SavedSearch>, AppError> {
    #[cfg(feature = "smoke-test")]
    saved_drafts_validation::before_read().await?;
    state.saved_searches().await
}

#[tauri::command]
async fn change_saved_search(
    action: storage::SavedSearchAction,
    state: State<'_, storage::Storage>,
) -> Result<Vec<storage::SavedSearch>, AppError> {
    #[cfg(feature = "smoke-test")]
    saved_drafts_validation::before_mutation()?;
    let result = state.change_saved_search(action).await?;
    #[cfg(feature = "smoke-test")]
    saved_drafts_validation::after_mutation()?;
    Ok(result)
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn saved_drafts_smoke_state(
    control: Option<saved_drafts_validation::Control>,
) -> Result<saved_drafts_validation::Stats, AppError> {
    saved_drafts_validation::stats(control)
}

#[tauri::command]
async fn is_local_favorite(
    key: storage::FavoriteKey,
    state: State<'_, storage::Storage>,
) -> Result<bool, AppError> {
    #[cfg(feature = "smoke-test")]
    if favorite_list_validation::viewer_enabled() {
        favorite_list_validation::before_read().await?;
    }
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
    #[cfg(feature = "smoke-test")]
    {
        let mode = std::env::var("ANIMEWALLPAPER_SMOKE");
        if matches!(
            mode.as_deref(),
            Ok("viewer-navigation-write-success" | "viewer-navigation-write-failure")
        ) {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            static FAIL_ONCE: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(true);
            if mode.as_deref() == Ok("viewer-navigation-write-failure")
                && FAIL_ONCE.swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return Err(AppError::new("storage", "测试专用收藏写入失败"));
            }
        }
    }
    let value = state.add_favorite(resources.trusted_post(&token)?).await?;
    #[cfg(feature = "smoke-test")]
    favorite_list_validation::after_write()?;
    Ok(value)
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
    #[cfg(feature = "smoke-test")]
    history_list_validation::before_read().await?;
    state.view_history(query).await
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn history_list_smoke_control(
    control: history_list_validation::Control,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    history_list_validation::control(control, &state).await
}
#[tauri::command]
async fn clear_view_history(state: State<'_, storage::Storage>) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    history_list_validation::before_clear()?;
    state.clear_view_history().await?;
    #[cfg(feature = "smoke-test")]
    history_list_validation::after_clear()?;
    Ok(())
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
    let value = state.remove_favorite(key).await?;
    #[cfg(feature = "smoke-test")]
    favorite_list_validation::after_write()?;
    Ok(value)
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
    #[cfg(feature = "smoke-test")]
    favorite_list_validation::before_read().await?;
    let page = state.local_favorites(query).await?;
    #[cfg(feature = "smoke-test")]
    let page = favorite_list_validation::after_read(page);
    Ok(page)
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
fn favorite_list_smoke_control(
    control: Option<favorite_list_validation::Control>,
) -> Result<u64, AppError> {
    favorite_list_validation::control(control)
}
#[tauri::command]
async fn begin_favorite_previews(
    query: storage::FavoriteQuery,
    resources: State<'_, Arc<Resources>>,
    storage: State<'_, storage::Storage>,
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
#[tauri::command]
async fn begin_account_previews(
    query: providers::account_read::ReadQuery,
    reader: State<'_, providers::account_read::AccountReader>,
    resources: State<'_, Arc<Resources>>,
    storage: State<'_, storage::Storage>,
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
#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn seed_account_preview_smoke(
    reader: State<'_, providers::account_read::AccountReader>,
) -> Result<(), AppError> {
    reader.seed_preview_smoke().await
}
#[tauri::command]
async fn load_favorite_preview(
    session: String,
    key: storage::FavoriteKey,
    mode: Mode,
    connection: ConnectionPreference,
    resources: State<'_, Arc<Resources>>,
    storage: State<'_, storage::Storage>,
) -> Result<String, AppError> {
    resources
        .load_favorite_preview(&session, key, mode, connection, &storage)
        .await
}
#[tauri::command]
fn cancel_favorite_previews(session: String, resources: State<'_, Arc<Resources>>) {
    resources.cancel_favorite_previews(&session);
}
#[tauri::command]
async fn export_local_favorites(
    app: tauri::AppHandle,
    state: State<'_, storage::Storage>,
    destination: State<'_, favorite_export::FavoriteExportDirectory>,
) -> Result<storage::ExportReceipt, AppError> {
    let directory = business_root(&app)?.join("collection-exports");
    let result = match destination.grant() {
        Some(grant) => state.export_favorites_approved(grant).await,
        None => state.export_favorites(directory).await,
    };
    #[cfg(feature = "smoke-test")]
    if result.is_ok() {
        favorite_export::validation::after_export()?;
    }
    result
}
#[tauri::command]
async fn get_favorite_export_directory(
    app: tauri::AppHandle,
    destination: State<'_, favorite_export::FavoriteExportDirectory>,
) -> Result<favorite_export::Preferences, AppError> {
    let result = destination.preferences(&business_root(&app)?.join("collection-exports"));
    #[cfg(feature = "smoke-test")]
    favorite_export::validation::after_read().await?;
    result
}
#[tauri::command]
fn use_default_favorite_export_directory(
    app: tauri::AppHandle,
    destination: State<'_, favorite_export::FavoriteExportDirectory>,
) -> Result<favorite_export::Preferences, AppError> {
    destination.reset()?;
    #[cfg(feature = "smoke-test")]
    favorite_export::validation::after_write()?;
    destination.preferences(&business_root(&app)?.join("collection-exports"))
}
#[tauri::command]
async fn choose_favorite_export_directory(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    destination: State<'_, favorite_export::FavoriteExportDirectory>,
) -> Result<favorite_export::Preferences, AppError> {
    let _permit = destination
        .choosers
        .clone()
        .try_acquire_owned()
        .map_err(|_| AppError::new("export_busy", "已有目录选择尚未结束"))?;
    let revision = destination.begin()?;
    let path = platform::choose_local_directory(window, platform::DirectoryPurpose::FavoriteExport)
        .await?;
    let grant = if let Some(path) = path {
        Some(
            tokio::task::spawn_blocking(move || downloads::directory::DirectoryGrant::open(&path))
                .await
                .map_err(|_| {
                    AppError::new("export_directory_changed", "导出目录未确认，请重新选择")
                })?
                .map_err(|cause| {
                    if cause.code == "download_directory_path" {
                        cause
                    } else {
                        AppError::new("export_directory_changed", "导出目录不可用，请重新选择")
                    }
                })?,
        )
    } else {
        None
    };
    destination.finish(revision, grant)?;
    #[cfg(feature = "smoke-test")]
    favorite_export::validation::after_write()?;
    destination.preferences(&business_root(&app)?.join("collection-exports"))
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn export_directory_smoke_control(
    control: favorite_export::validation::Control,
    app: tauri::AppHandle,
    destination: State<'_, favorite_export::FavoriteExportDirectory>,
) -> Result<favorite_export::validation::Status, AppError> {
    if !favorite_export::validation::enabled() {
        return Err(AppError::contract());
    }
    if matches!(control, favorite_export::validation::Control::Seed) {
        let directory = business_root(&app)?.join("export-directory-fixture");
        let grant = tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&directory).map_err(|_| AppError::contract())?;
            downloads::directory::DirectoryGrant::open(&directory)
        })
        .await
        .map_err(|_| AppError::contract())??;
        let revision = destination.begin()?;
        destination.finish(revision, Some(grant))?;
    }
    favorite_export::validation::control(control)
}

#[tauri::command]
async fn preview_favorite_import(
    json: String,
    state: State<'_, storage::Storage>,
) -> Result<storage::ImportReview, AppError> {
    let result = state.preview_import(json).await;
    #[cfg(feature = "smoke-test")]
    favorite_import_validation::after_preview().await?;
    result
}
#[tauri::command]
async fn import_local_favorites(
    json: String,
    expected: storage::ImportReview,
    state: State<'_, storage::Storage>,
) -> Result<storage::ImportReview, AppError> {
    #[cfg(feature = "smoke-test")]
    favorite_import_validation::before_commit();
    let result = state.import_favorites(json, expected).await;
    #[cfg(feature = "smoke-test")]
    if result.is_ok() {
        favorite_import_validation::after_commit()?;
    }
    result
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn import_smoke_control(
    control: favorite_import_validation::Control,
) -> Result<favorite_import_validation::Status, AppError> {
    favorite_import_validation::control(control)
}

#[tauri::command]
async fn remove_local_favorites(
    batch: storage::FavoriteBatch,
    state: State<'_, storage::Storage>,
) -> Result<usize, AppError> {
    let result = state.remove_favorites(batch).await;
    #[cfg(feature = "smoke-test")]
    if result.is_ok() {
        favorite_list_validation::after_write()?;
    }
    #[cfg(feature = "smoke-test")]
    let result = result.map(favorite_list_validation::batch_count);
    result
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn favorite_mutation_smoke_stats() -> Result<u64, AppError> {
    favorite_list_validation::writes()
}

#[tauri::command]
async fn get_search_history(
    query: storage::HistoryQuery,
    state: State<'_, storage::Storage>,
) -> Result<storage::HistoryPage, AppError> {
    #[cfg(feature = "smoke-test")]
    history_list_validation::before_read().await?;
    state.search_history(query).await
}
#[tauri::command]
async fn clear_search_history(state: State<'_, storage::Storage>) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    history_list_validation::before_clear()?;
    state.clear_search_history().await?;
    #[cfg(feature = "smoke-test")]
    history_list_validation::after_clear()?;
    Ok(())
}

#[tauri::command]
fn cancel_saved_post(
    generation: Option<u64>,
    state: State<'_, Arc<Resources>>,
) -> Result<(), AppError> {
    state.cancel_saved_request(generation)
}
#[cfg(feature = "smoke-test")]
#[tauri::command]
fn saved_request_smoke_current(state: State<'_, Arc<Resources>>) -> Result<Option<u64>, AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("saved-post-release") {
        return Err(AppError::new("invalid_input", "仅供重开请求归属测试"));
    }
    Ok(state.current_saved_request())
}
#[tauri::command]
fn release_saved_post(token: String, state: State<'_, Arc<Resources>>) -> Result<(), AppError> {
    state.release_saved_post(&token)
}

#[tauri::command]
async fn reopen_saved_post(
    key: storage::FavoriteKey,
    mode: Mode,
    connection: Option<ConnectionPreference>,
    generation: Option<u64>,
    state: State<'_, Arc<Resources>>,
    storage: State<'_, storage::Storage>,
) -> Result<ReopenedPost, AppError> {
    key.validate()?;
    let offline = mode == Mode::Offline;
    #[cfg(feature = "smoke-test")]
    let offline = offline || smoke_account::viewer_enabled();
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
            #[cfg(feature="smoke-test")]
            if generation.is_some() && std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("saved-post-release") { tokio::time::sleep(std::time::Duration::from_millis(200)).await; }
            #[cfg(feature="smoke-test")]
            if smoke_account::viewer_enabled() {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                if smoke_account::viewer_failure() {
                    return Err(AppError::new("network", "测试专用图片读取失败"));
                }
            }
            #[cfg(feature="smoke-test")]
            if matches!(std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(), Ok("saved-reopen" | "saved-reopen-restore")) { tokio::time::sleep(std::time::Duration::from_millis(200)).await; }
            providers::lookup::read(&state.client,key,rating,offline,connection.unwrap_or_default(),state.parsers.clone()).await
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

#[tauri::command]
async fn list_posts(
    spec: SearchSpec,
    mode: Mode,
    generation: u64,
    connection: Option<ConnectionPreference>,
    retain_tokens: Option<Vec<String>>,
    state: State<'_, Arc<Resources>>,
) -> Result<Page, AppError> {
    #[cfg(feature = "smoke-test")]
    input_validation::list();
    #[cfg(feature = "smoke-test")]
    list_validation::started(generation);
    let result = read_list_posts(spec, mode, generation, connection, retain_tokens, state).await;
    #[cfg(feature = "smoke-test")]
    list_validation::completed(
        result.is_ok(),
        result
            .as_ref()
            .is_err_and(|error| error.code == "cancelled"),
    )
    .await;
    result
}

async fn read_list_posts(
    spec: SearchSpec,
    mode: Mode,
    generation: u64,
    connection: Option<ConnectionPreference>,
    retain_tokens: Option<Vec<String>>,
    state: State<'_, Arc<Resources>>,
) -> Result<Page, AppError> {
    let spec = spec.normalized()?;
    spec.validate_list_capability()?;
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
                #[cfg(feature = "smoke-test")]
                if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("search-actions")
                    && spec.tags == ["slow_cancel"]
                {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                }
                providers::parse_body(
                    include_bytes!("../fixtures/yandere-safe.json").to_vec(),
                    spec.clone(),
                    ConnectionPath::Offline,
                    state.parsers.clone(),
                )
                .await
            }
            Mode::Live => {
                #[cfg(feature = "smoke-test")]
                if preference_smoke_enabled() {
                    let mut fixture_spec = spec.clone();
                    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("navigation-history")
                    {
                        fixture_spec.uploader = None;
                    }
                    let mut page = providers::parse_body(
                        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
                        fixture_spec,
                        ConnectionPath::Offline,
                        state.parsers.clone(),
                    )
                    .await?;
                    page.connection = ConnectionPath::Api;
                    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("navigation-history")
                    {
                        for item in &mut page.posts {
                            if let Some(name) = &spec.uploader {
                                item.post.uploader = name.clone();
                            }
                            for tag in &item.post.tags {
                                item.post.tag_types.insert(
                                    tag.clone(),
                                    match tag.as_str() {
                                        "jingran" | "kimishima_ao" | "wanatsu_15" => "artist",
                                        "wuthering_waves" | "genshin_impact" => "copyright",
                                        _ => "general",
                                    }
                                    .into(),
                                );
                            }
                        }
                    }
                    return Ok(page);
                }
                #[cfg(feature = "smoke-test")]
                if pagination_smoke_enabled() {
                    return pagination_fixture(&spec, state.parsers.clone()).await;
                }
                providers::fetch_list(
                    &state.client,
                    &spec,
                    connection.unwrap_or_default(),
                    state.parsers.clone(),
                )
                .await
            }
        }
    };
    let result = tokio::select! {
        _ = state.wait_for_list_cancellation(generation) => return Err(AppError::cancelled()),
        _ = changed.changed() => return Err(AppError::cancelled()),
        result = reading => result?,
    };
    #[cfg(feature = "smoke-test")]
    let result = {
        let mut result = result;
        // 只在测试构建中提供千条元数据；正常命令仍受分页上限约束。
        if mode == Mode::Offline
            && matches!(
                std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
                Ok("grid"
                    | "grid-keyboard"
                    | "performance"
                    | "competition-local"
                    | "performance-stability"
                    | "display-save"
                    | "display-restore")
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
                        sample: None,
                        jpeg: None,
                        original: None,
                    }
                })
                .collect();
        }
        result
    };
    #[cfg(feature = "smoke-test")]
    let mut raster_bodies = if mode == Mode::Offline
        && std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("performance-stability")
        && std::env::var("ANIMEWALLPAPER_OFFLINE_PREVIEW_FORMAT").as_deref() == Ok("jpeg")
    {
        let ids: Vec<_> = result.posts.iter().map(|item| item.post.post_id).collect();
        if ids.len() > 1000 {
            return Err(AppError::contract());
        }
        tokio::task::spawn_blocking(move || {
            ids.into_iter()
                .map(|id| resources::raster_placeholder(id).map(|body| (id, body)))
                .collect::<Result<std::collections::HashMap<_, _>, _>>()
        })
        .await
        .map_err(|_| AppError::contract())??
    } else {
        std::collections::HashMap::new()
    };
    let mut entries = state.entries.lock().expect("资源表锁");
    if !state.current(generation) || state.list_request_cancelled(generation) {
        return Err(AppError::cancelled());
    }
    let mut posts = Vec::new();
    #[cfg(feature = "smoke-test")]
    let indexed_posts = result.posts.into_iter().enumerate();
    #[cfg(not(feature = "smoke-test"))]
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
            Mode::Offline => Source::Offline(resources::placeholder(item.post.post_id)),
        };
        #[cfg(feature = "smoke-test")]
        let source = match raster_bodies.remove(&item.post.post_id) {
            Some(body) => Source::OfflineJpeg(body),
            None => source,
        };
        #[cfg(feature = "smoke-test")]
        let source = if pagination_smoke_enabled() || preference_smoke_enabled() {
            Source::Offline(resources::placeholder(item.post.post_id))
        } else {
            source
        };
        #[cfg(feature = "smoke-test")]
        let source = if mode == Mode::Offline
            && std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("preview-errors")
        {
            match _index {
                0 => Source::Failure(AppError::network()),
                1 => Source::Failure(AppError::new("preview_failed", "模拟预览响应失败")),
                _ => Source::Offline(b"invalid-svg".to_vec()),
            }
        } else {
            source
        };
        if matches!(&source, Source::Remote(_)) {
            if let Some(image) = item.original.take() {
                state
                    .originals
                    .lock()
                    .expect("原文件元数据锁")
                    .insert(token.clone(), image);
            }
            if let Some(jpeg) = item.jpeg.take() {
                state
                    .jpegs
                    .lock()
                    .expect("JPEG元数据锁")
                    .insert(token.clone(), jpeg);
            }
            if let Some(sample) = item.sample.take() {
                state
                    .samples
                    .lock()
                    .expect("高清预览元数据锁")
                    .insert(token.clone(), sample);
            }
        } else {
            for variant in &mut item.post.image_variants {
                variant.download_available = false;
            }
        }
        #[cfg(feature = "smoke-test")]
        if preference_smoke_enabled() && mode == Mode::Live {
            for variant in &mut item.post.image_variants {
                variant.download_available = variant.kind != core::image::VariantKind::Original;
            }
        }
        entries.insert(
            token.clone(),
            Arc::new(Entry {
                authority: None,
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
fn preference_smoke_enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("navigation-history"
            | "download-preference"
            | "download-preference-restart"
            | "download-submission"
            | "image-tag-search")
    )
}
#[cfg(feature = "smoke-test")]
fn preference_smoke_route(variant: &str) -> Option<AppError> {
    if !matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("download-preference" | "download-preference-restart")
    ) {
        return None;
    }
    let message = match variant {
        "preview" => "SMOKE_DOWNLOAD_ROUTE_preview",
        "sample" => "SMOKE_DOWNLOAD_ROUTE_sample",
        "jpeg" => "SMOKE_DOWNLOAD_ROUTE_jpeg",
        _ => "SMOKE_DOWNLOAD_ROUTE_original",
    };
    eprintln!("{message}");
    Some(AppError::new("smoke_download_route", message))
}
#[cfg(feature = "smoke-test")]
fn pagination_smoke_enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("pagination" | "numbered-pages")
    )
}

#[cfg(feature = "smoke-test")]
async fn pagination_fixture(
    spec: &SearchSpec,
    parsers: Arc<tokio::sync::Semaphore>,
) -> Result<providers::ProviderPage, AppError> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SECOND_FAILED: AtomicBool = AtomicBool::new(false);
    let numbered = std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("numbered-pages");
    if !numbered && spec.page == 2 && !SECOND_FAILED.swap(true, Ordering::SeqCst) {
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
    if numbered {
        if spec.page > 12 {
            result.posts.clear();
            result.connection = ConnectionPath::Api;
            result.has_next = Some(false);
            return Ok(result);
        }
        result.posts = (0..24)
            .map(|i| {
                let mut post = result.posts[i % 3].post.clone();
                post.post_id = 100_000 - u64::from(spec.page) * 100 - i as u64;
                providers::ParsedPost {
                    post,
                    preview_url: result.posts[i % 3].preview_url.clone(),
                    sample: None,
                    jpeg: None,
                    original: None,
                }
            })
            .collect();
        result.connection = ConnectionPath::Api;
        result.has_next = Some(spec.page < 12);
        return Ok(result);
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
            sample: None,
            jpeg: None,
            original: None,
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
async fn get_running_build() -> Result<build_identity::RunningBuild, AppError> {
    build_identity::running_build().await
}

pub fn running_build_info() -> Result<String, AppError> {
    build_identity::build_info_json()
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn running_build_smoke_ready() -> Result<bool, AppError> {
    build_identity::replacement_ready()
}

#[tauri::command]
async fn cancel_list_request(
    generation: u64,
    state: State<'_, Arc<Resources>>,
) -> Result<(), AppError> {
    #[cfg(feature = "smoke-test")]
    list_validation::before_cancel().await?;
    state.cancel_list_request(generation)
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn list_smoke_state(
    control: Option<list_validation::Control>,
) -> Result<list_validation::Stats, AppError> {
    list_validation::stats(control)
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
    #[cfg(feature = "smoke-test")]
    state.record_preview_command(resources::PreviewCommand::Acquire);
    state.acquire_preview_with_priority(&token, priority.unwrap_or_default())
}
#[tauri::command]
fn acquire_viewer_sample(
    token: String,
    state: State<'_, Arc<Resources>>,
) -> Result<String, AppError> {
    state.acquire_viewer_sample(&token)
}
#[tauri::command]
fn acquire_viewer_image(
    token: String,
    variant: resources::ViewerVariant,
    state: State<'_, Arc<Resources>>,
) -> Result<String, AppError> {
    state.acquire_viewer_image(&token, variant)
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
    #[cfg(feature = "smoke-test")]
    state.record_preview_command(resources::PreviewCommand::Priority);
    state.set_preview_priority(&resource, priority, revision)
}

#[tauri::command]
fn get_preview_failure(
    resource: String,
    state: State<'_, Arc<Resources>>,
) -> Result<Option<resources::PreviewFailure>, AppError> {
    if resource.len() > 160 {
        return Err(AppError::new("invalid_input", "预览租约标识过长"));
    }
    state.preview_failure(&resource)
}

#[tauri::command]
fn release_preview(resource: String, state: State<'_, Arc<Resources>>) -> Result<(), AppError> {
    if resource.len() > 160 {
        return Err(AppError::new("invalid_input", "预览租约标识过长"));
    }
    #[cfg(feature = "smoke-test")]
    state.record_preview_command(resources::PreviewCommand::Release);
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
    preview_failures: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache: Option<PreviewCacheReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout: Option<Vec<LayoutSample>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    list_requests: Option<list_validation::Stats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshots: Option<SnapshotMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    popular_cases: Option<Vec<popular_validation::Case>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recovery_scale: Option<recovery_scale_validation::Metrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account_preview: Option<AccountPreviewMetrics>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AccountPreviewMetrics {
    network_attempts: u64,
    network_bytes: u64,
    width: u32,
    height: u32,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SnapshotMetrics {
    frames_ms: Vec<f64>,
    operations: Vec<SnapshotOperation>,
    width: u32,
    height: u32,
    dpr: f64,
}
#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SnapshotOperation {
    name: String,
    started_ms: f64,
    finished_ms: f64,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LayoutSample {
    width: u32,
    height: u32,
    dpr: f64,
    density: String,
    theme: String,
    grid_height: u32,
    controls: usize,
    grid_visible: bool,
    header_inside: bool,
    horizontal_overflow: bool,
    mounted: usize,
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn resize_layout_smoke(
    window: tauri::WebviewWindow,
    width: u32,
    height: u32,
) -> Result<(), AppError> {
    let mode = std::env::var("ANIMEWALLPAPER_SMOKE");
    let stability = matches!(
        mode.as_deref(),
        Ok("performance-stability"
            | "performance-stability-live"
            | "performance-stability-live-grid")
    );
    let valid = if stability {
        (400..=2400).contains(&width) && (400..=1600).contains(&height)
    } else {
        (matches!(
            mode.as_deref(),
            Ok("layout"
                | "navigation-history"
                | "numbered-pages"
                | "grid-viewer-return"
                | "image-tag-search"
                | "viewer-preview-retry"
                | "running-build"
                | "saved-search-drafts"
                | "favorite-list-states"
                | "history-list-states"
                | "download-list-states"
                | "search-actions"
                | "account-samples"
                | "account-viewer-selection"
                | "account-previews"
                | "download-history"
                | "download-history-restart"
                | "backup-write-states"
                | "popular-matrix"
                | "favorite-thumbnails"
                | "import-readback"
                | "favorite-thumbnails-restore")
        ) || mode
            .as_deref()
            .is_ok_and(|mode| mode.starts_with("recovery-selection-")))
            && (400..=1600).contains(&width)
            && (400..=1000).contains(&height)
    };
    if !valid {
        return Err(AppError::new("invalid_input", "仅供布局测试"));
    }
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|_| AppError::new("smoke_window", "无法调整测试窗口"))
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
    if report
        .list_requests
        .as_ref()
        .is_some_and(|stats| !stats.valid())
    {
        app.exit(1);
        return;
    }
    if report
        .recovery_scale
        .as_ref()
        .is_some_and(|metrics| !metrics.valid(report.passed))
        || (std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("download-recovery-scale")
            && report.recovery_scale.is_none())
    {
        app.exit(1);
        return;
    }
    if let Some(cases) = &report.popular_cases
        && cases.len() <= 16
        && cases
            .iter()
            .all(|case| case.period.len() <= 8 && case.rating.len() <= 12)
    {
        eprintln!(
            "POPULAR_MATRIX_OBSERVED {}",
            serde_json::to_string(cases).expect("有界热门观察")
        );
    }
    if report
        .popular_cases
        .as_ref()
        .is_some_and(|cases| !popular_validation::valid(cases, report.passed))
        || (report.passed
            && std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("popular-matrix")
            && report.popular_cases.is_none())
    {
        eprintln!("POPULAR_MATRIX_REJECTED");
        app.exit(1);
        return;
    }
    if report.preview_failures.as_ref().is_some_and(|values| {
        values.len() > 3
            || values
                .iter()
                .any(|value| !matches!(value.as_str(), "network" | "response" | "display"))
    }) {
        app.exit(1);
        return;
    }
    if report.snapshots.as_ref().is_some_and(|metrics| {
        metrics.frames_ms.len() > 8192
            || metrics
                .frames_ms
                .iter()
                .any(|value| !value.is_finite() || *value < 0.0)
            || metrics.frames_ms.windows(2).any(|pair| pair[1] <= pair[0])
            || metrics.operations.len() > 16
            || metrics.operations.iter().any(|operation| {
                !matches!(
                    operation.name.as_str(),
                    "backup"
                        | "restore"
                        | "verify-database"
                        | "verify-backup"
                        | "rehearse-database"
                        | "sample-view"
                ) || !operation.started_ms.is_finite()
                    || !operation.finished_ms.is_finite()
                    || operation.started_ms < 0.0
                    || operation.finished_ms < operation.started_ms
                    || operation.finished_ms - operation.started_ms > 60000.0
            })
            || !metrics.dpr.is_finite()
            || !(0.5..=4.0).contains(&metrics.dpr)
            || !(400..=4000).contains(&metrics.width)
            || !(400..=4000).contains(&metrics.height)
    }) {
        app.exit(1);
        return;
    }
    if report.layout.as_ref().is_some_and(|samples| {
        samples.len() > 24
            || samples.iter().any(|sample| {
                sample.width > 4096
                    || sample.height > 2160
                    || !sample.dpr.is_finite()
                    || !(0.5..=4.0).contains(&sample.dpr)
                    || !matches!(sample.density.as_str(), "compact" | "standard" | "spacious")
                    || !matches!(sample.theme.as_str(), "system" | "light" | "dark")
            })
    }) {
        app.exit(1);
        return;
    }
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
fn snapshot_fixture_count() -> Result<u32, AppError> {
    let count = std::env::var("ANIMEWALLPAPER_SMOKE_PREVIEW_COUNT")
        .unwrap_or_else(|_| "1".into())
        .parse::<u32>()
        .map_err(|_| AppError::contract())?;
    if !(1..=256).contains(&count) {
        return Err(AppError::contract());
    }
    Ok(count)
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn seed_favorite_batch(
    app: tauri::AppHandle,
    resources: State<'_, Arc<Resources>>,
    state: State<'_, storage::Storage>,
) -> Result<(), AppError> {
    if !matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("favorites-batch"
            | "favorites-export"
            | "favorites-export-directory-save"
            | "snapshots-create")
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
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("snapshots-create") {
        let directory = app
            .path()
            .app_data_dir()
            .map_err(|_| AppError::contract())?
            .join("saved-previews");
        std::fs::create_dir_all(&directory).map_err(|_| AppError::contract())?;
        let bytes = if let Ok(path) = std::env::var("ANIMEWALLPAPER_SMOKE_PREVIEW") {
            use std::io::Read;
            let path = std::path::Path::new(&path);
            if !std::fs::symlink_metadata(path).is_ok_and(|metadata| {
                metadata.file_type().is_file()
                    && metadata.len() <= providers::MAX_PREVIEW_BYTES as u64
            }) {
                return Err(AppError::contract());
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|_| AppError::contract())?
                .take(providers::MAX_PREVIEW_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| AppError::contract())?;
            if bytes.len() > providers::MAX_PREVIEW_BYTES {
                return Err(AppError::contract());
            }
            bytes
        } else {
            let mut image = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
                .write_to(&mut image, image::ImageFormat::Jpeg)
                .map_err(|_| AppError::contract())?;
            image.into_inner()
        };
        let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| AppError::contract())?
            .into_dimensions()
            .map_err(|_| AppError::contract())?;
        if width > 4096 || height > 4096 {
            return Err(AppError::contract());
        }
        downloads::validate_image_bytes(&bytes, downloads::FileFormat::Jpeg, (width, height))?;
        for offset in 0..snapshot_fixture_count()? {
            let post_id = 999999 - u64::from(offset);
            let path = directory.join(format!("yandere-{post_id}-preview.jpg"));
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .and_then(|mut file| std::io::Write::write_all(&mut file, &bytes))
                .map_err(|_| AppError::contract())?;
            let task = state
                .create_download(
                    Site::Yandere,
                    post_id,
                    path.to_str().ok_or_else(AppError::contract)?.into(),
                )
                .await?;
            use sha2::Digest;
            let task = state
                .prepare_download(
                    task,
                    bytes.len() as u64,
                    format!("{:x}", sha2::Sha256::digest(&bytes)),
                    width,
                    height,
                )
                .await?;
            state.finish_download(task, true, None).await?;
        }
        state
            .create_download(
                Site::Yandere,
                999000,
                directory
                    .join("yandere-999000-preview.jpg")
                    .to_str()
                    .ok_or_else(AppError::contract)?
                    .into(),
            )
            .await?;
    }
    Ok(())
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PerformanceCacheModel {
    requested: String,
    actual: String,
}

#[cfg(feature = "smoke-test")]
fn allowed_performance_cache_model(value: &str) -> bool {
    matches!(value, "default" | "document-browser" | "document-viewer")
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn prepare_performance_live_grid(
    window: tauri::WebviewWindow,
    generation: u64,
    state: State<'_, Arc<Resources>>,
) -> Result<performance_grid::PreparedGrid, AppError> {
    if window.label() != "main"
        || std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("performance-stability-live-grid")
    {
        return Err(AppError::new("invalid_input", "仅供本进程真实长网格测量"));
    }
    performance_grid::prepare(&state, generation).await
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn configure_performance_cache(
    window: tauri::WebviewWindow,
    requested: String,
) -> Result<PerformanceCacheModel, AppError> {
    if window.label() != "main"
        || !allowed_performance_cache_model(&requested)
        || !matches!(
            std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
            Ok("performance-stability"
                | "performance-stability-live"
                | "performance-stability-live-grid")
        )
    {
        return Err(AppError::new("invalid_input", "仅供本进程稳定性缓存对照"));
    }
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{WebContextExt, WebViewExt};
        let (sender, receiver) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |native| {
                let result = native
                    .inner()
                    .context()
                    .ok_or_else(|| AppError::new("unsupported", "无法读取WebView上下文"))
                    .and_then(|context| {
                        // default只读；其他模型只改变本测试进程专属上下文。
                        match requested.as_str() {
                            "document-browser" => {
                                context.set_cache_model(webkit2gtk::CacheModel::DocumentBrowser)
                            }
                            "document-viewer" => {
                                context.set_cache_model(webkit2gtk::CacheModel::DocumentViewer)
                            }
                            _ => {}
                        }
                        let actual = match context.cache_model() {
                            webkit2gtk::CacheModel::WebBrowser => "web-browser",
                            webkit2gtk::CacheModel::DocumentBrowser => "document-browser",
                            webkit2gtk::CacheModel::DocumentViewer => "document-viewer",
                            _ => return Err(AppError::new("unsupported", "缓存模型不可识别")),
                        };
                        Ok(PerformanceCacheModel {
                            requested,
                            actual: actual.to_owned(),
                        })
                    });
                let _ = sender.send(result);
            })
            .map_err(|_| AppError::new("unsupported", "无法访问本进程WebView"))?;
        receiver
            .await
            .map_err(|_| AppError::new("cancelled", "缓存对照配置已取消"))?
    }
    #[cfg(not(target_os = "linux"))]
    Err(AppError::new("unsupported", "缓存对照只支持Linux测试构建"))
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PerformanceReport {
    passed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    image_visibility: Option<image_visibility::Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transport_probe: Option<transport_probe::Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    local_competition: Option<competition::Report>,
    stage: String,
    ready_ms: f64,
    phases: Vec<FramePhase>,
    max_mounted: usize,
    max_decoded: usize,
    viewport_width: u32,
    viewport_height: u32,
    device_pixel_ratio: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time_origin_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    interactions: Option<Vec<PerformanceInteraction>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instrumentation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resource_uri_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    image_ready: Option<image_ready_diagnostics::Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stable_uri_images_verified: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview_disabled_baseline: Option<resources::PreviewReadStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dom_cohort: Option<DetachedGridSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    image_cohort: Option<DetachedGridSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    native_frames: Option<native_frames::NativeFrameSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    native_frame_trace: Option<native_frames::NativeFrameTrace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    web_cache_probe: Option<WebCacheProbe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    queue_samples: Option<Vec<PreviewQueueSample>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    long_tasks: Option<LongTaskStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resource_stats: Option<resources::PreviewReadStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    coverage: Option<PreviewCoverage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache_model: Option<PerformanceCacheModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live: Option<LivePerformance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live_grid: Option<LiveGridObservation>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LiveGridObservation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decode_observation: Option<String>,
    posts: usize,
    pages_read: u32,
    connection: String,
    preparation_ms: f64,
    post_ids: Vec<u64>,
    decoded_post_ids: Vec<u64>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DetachedGridSnapshot {
    supported: bool,
    observed: usize,
    alive: Option<usize>,
    connected: Option<usize>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WebCacheProbe {
    call_accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clear_completion_confirmed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clear_method: Option<String>,
    #[serde(default)]
    idle_control: bool,
    call_started_ms: f64,
    call_returned_ms: f64,
    observation_ended_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dom_cohort_after: Option<DetachedGridSnapshot>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WebCacheClearReceipt {
    clear_completion_confirmed: bool,
    clear_method: &'static str,
}

#[cfg(feature = "smoke-test")]
fn valid_cache_completion(value: &WebCacheProbe) -> bool {
    match (
        value.clear_completion_confirmed,
        value.clear_method.as_deref(),
    ) {
        (None, None) => true, // 旧批次只有调用回执，完成状态仍未知。
        (Some(false), None) => value.idle_control,
        (Some(true), Some("website-data-manager-memory-disk")) => !value.idle_control,
        _ => false,
    }
}

#[cfg(all(feature = "smoke-test", target_os = "linux"))]
struct CacheClearCancellation(webkit2gtk::gio::Cancellable);

#[cfg(all(feature = "smoke-test", target_os = "linux"))]
impl Drop for CacheClearCancellation {
    fn drop(&mut self) {
        use webkit2gtk::gio::prelude::CancellableExt;
        self.0.cancel();
    }
}

#[cfg(feature = "smoke-test")]
fn valid_detached_grid(value: &DetachedGridSnapshot) -> bool {
    if value.supported {
        value.observed <= 256
            && value.alive.is_some_and(|alive| alive <= value.observed)
            && value
                .connected
                .is_some_and(|connected| value.alive.is_some_and(|alive| connected <= alive))
    } else {
        value.observed == 0 && value.alive.is_none() && value.connected.is_none()
    }
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
async fn clear_measurement_web_cache(
    window: tauri::WebviewWindow,
) -> Result<WebCacheClearReceipt, AppError> {
    if window.label() != "main"
        || std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("performance-stability")
        || std::env::var("ANIMEWALLPAPER_STABILITY_WEB_CACHE_PROBE").as_deref() != Ok("1")
    {
        return Err(AppError::new("invalid_input", "仅供本进程离线原生缓存诊断"));
    }
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::gio::prelude::CancellableExt;
        use webkit2gtk::{
            WebContextExt, WebViewExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
        };
        let cancellable = webkit2gtk::gio::Cancellable::new();
        let _cancellation = CacheClearCancellation(cancellable.clone());
        let native_cancellable = cancellable.clone();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |native| {
                if native_cancellable.is_cancelled() {
                    let _ = sender.send(Err(AppError::new("cancelled", "缓存诊断已取消")));
                    return;
                }
                let manager = native
                    .inner()
                    .context()
                    .and_then(|context| context.website_data_manager());
                let Some(manager) = manager else {
                    let _ = sender.send(Err(AppError::new(
                        "unsupported",
                        "无法访问本进程缓存上下文",
                    )));
                    return;
                };
                // 只清本测试上下文的内存／磁盘缓存，不删除Cookie、存储或业务数据。
                manager.clear(
                    WebsiteDataTypes::MEMORY_CACHE | WebsiteDataTypes::DISK_CACHE,
                    webkit2gtk::glib::TimeSpan::from_microseconds(0),
                    Some(&native_cancellable),
                    move |result| {
                        let result = result
                            .map(|()| WebCacheClearReceipt {
                                clear_completion_confirmed: true,
                                clear_method: "website-data-manager-memory-disk",
                            })
                            .map_err(|_| AppError::new("cache_clear_failed", "原生缓存清除未完成"));
                        let _ = sender.send(result);
                    },
                );
            })
            .map_err(|_| AppError::new("unsupported", "无法访问本进程WebView"))?;
        match tokio::time::timeout(std::time::Duration::from_secs(15), receiver).await {
            Ok(result) => result.map_err(|_| AppError::new("cancelled", "缓存诊断已取消"))?,
            Err(_) => {
                cancellable.cancel();
                Err(AppError::new("timeout", "原生缓存清除超时，未确认完成"))
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    Err(AppError::new(
        "unsupported",
        "原生缓存诊断仅支持Linux测试构建",
    ))
}

#[cfg(feature = "smoke-test")]
fn valid_live_grid(value: &LiveGridObservation, complete: bool) -> bool {
    if value.post_ids.len() != performance_grid::TARGET
        || value.decoded_post_ids.len() > performance_grid::TARGET
    {
        return false;
    }
    let ids: std::collections::HashSet<_> = value.post_ids.iter().copied().collect();
    let decoded: std::collections::HashSet<_> = value.decoded_post_ids.iter().copied().collect();
    value.posts == performance_grid::TARGET
        && value
            .decode_observation
            .as_deref()
            .is_none_or(|method| method == "decode-ready-and-dom")
        && (!complete || value.decode_observation.as_deref() == Some("decode-ready-and-dom"))
        && (13..=20).contains(&value.pages_read)
        && value.connection == "api"
        && value.preparation_ms.is_finite()
        && (0.0..=130_000.0).contains(&value.preparation_ms)
        && value.post_ids.len() == performance_grid::TARGET
        && ids.len() == performance_grid::TARGET
        && ids
            .iter()
            .all(|id| (1..=9_007_199_254_740_991).contains(id))
        && value.decoded_post_ids.len() <= performance_grid::TARGET
        && decoded.len() == value.decoded_post_ids.len()
        && decoded.is_subset(&ids)
        && (!complete || decoded.len() == performance_grid::TARGET)
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LivePerformance {
    first_decoded_ms: f64,
    total: usize,
    downloads_completed: usize,
    cache_samples: Vec<resources::PreviewReadStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    download_probe: Option<DownloadProbe>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DownloadProbe {
    variant: String,
    post_ids: Vec<u64>,
    grid_post_ids: Vec<u64>,
    accepted_tasks: usize,
    completed_tasks: usize,
    samples: Vec<DownloadProbeSample>,
}
#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DownloadProbeSample {
    elapsed_ms: f64,
    active_tasks: usize,
    reading_tasks: usize,
    writing_tasks: usize,
    committing_tasks: usize,
    received_bytes: u64,
    written_bytes: u64,
}
#[cfg(feature = "smoke-test")]
fn valid_download_probe(probe: &DownloadProbe) -> bool {
    valid_measurement_download_variant(&probe.variant)
        && probe.accepted_tasks <= 2
        && probe.completed_tasks <= probe.accepted_tasks
        && probe.post_ids.len() <= 2
        && (probe.accepted_tasks == 0 || probe.post_ids.len() == 2)
        && (probe.completed_tasks < 2 || probe.samples.len() >= 2)
        && (probe.post_ids.len() < 2 || probe.post_ids[0] != probe.post_ids[1])
        && probe
            .post_ids
            .iter()
            .all(|id| (1..=9_007_199_254_740_991).contains(id))
        && probe.grid_post_ids.len() <= 100
        && probe
            .grid_post_ids
            .iter()
            .all(|id| (1..=9_007_199_254_740_991).contains(id))
        && probe
            .grid_post_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == probe.grid_post_ids.len()
        && probe
            .post_ids
            .iter()
            .all(|id| probe.grid_post_ids.contains(id))
        && (probe.completed_tasks < 2
            || probe
                .samples
                .last()
                .is_some_and(|sample| sample.active_tasks == 0))
        && probe.samples.len() <= 512
        && !probe
            .samples
            .windows(2)
            .any(|w| w[0].elapsed_ms >= w[1].elapsed_ms)
        && probe.samples.iter().all(|sample| {
            sample.elapsed_ms.is_finite()
                && (0.0..=90000.0).contains(&sample.elapsed_ms)
                && sample.active_tasks <= 2
                && [
                    sample.reading_tasks,
                    sample.writing_tasks,
                    sample.committing_tasks,
                ]
                .iter()
                .all(|n| *n <= sample.active_tasks)
                && sample.reading_tasks + sample.writing_tasks + sample.committing_tasks
                    <= sample.active_tasks
                && sample.received_bytes
                    <= if probe.variant == "original" {
                        32 * 1024 * 1024
                    } else {
                        16 * 1024 * 1024
                    }
                && sample.written_bytes <= sample.received_bytes
        })
}
#[cfg(feature = "smoke-test")]
fn valid_measurement_download_variant(value: &str) -> bool {
    matches!(value, "preview" | "sample" | "jpeg" | "original")
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PerformanceInteraction {
    name: String,
    started_ms: f64,
    finished_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timestamps_ms: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completed: Option<bool>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreviewQueueSample {
    point: String,
    timestamp_ms: f64,
    tasks: usize,
    waiting: usize,
    running: usize,
    ready: usize,
    cancelled_running: usize,
    frame_scheduled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ipc_callbacks: Option<usize>,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreviewCoverage {
    goal: u32,
    decoded_posts: u32,
    page_changes: u32,
}

#[cfg(feature = "smoke-test")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LongTaskStats {
    supported: bool,
    count: Option<u32>,
    max_duration_ms: Option<f64>,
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
    validate_performance_report(&report)?;
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("competition-local")
        && report.passed
        && report.local_competition.as_ref().is_none_or(|value| {
            value.control != competition::control()
                || !competition::valid(value)
                || !competition::get_local_competition().is_ok_and(|server| server == value.server)
        })
    {
        return Err(AppError::contract());
    }
    println!(
        "M1_PERFORMANCE {}",
        serde_json::to_string(&report).expect("测量报告")
    );
    app.exit(if report.passed { 0 } else { 1 });
    Ok(())
}

#[cfg(feature = "smoke-test")]
fn validate_performance_report(report: &PerformanceReport) -> Result<(), AppError> {
    if report.image_visibility.as_ref().is_some_and(|value| {
        !image_visibility::valid(value)
            || report.preview_mode.as_deref() != Some("normal")
            || report.resource_uri_mode.as_deref() != Some("unique")
            || report.transport_probe.is_some()
            || report.image_ready.is_some()
            || report.live.is_some()
            || report.live_grid.is_some()
            || report.coverage.is_some()
            || report.interactions.is_some()
            || report.web_cache_probe.is_some()
    }) {
        return Err(AppError::contract());
    }
    if report
        .transport_probe
        .as_ref()
        .is_some_and(|value| !transport_probe::valid(value))
        || (transport_probe::enabled() && report.passed && report.transport_probe.is_none())
    {
        return Err(AppError::contract());
    }
    let invalid_usage = |stats: &resources::PreviewReadStats| {
        stats.active_leases.is_some_and(|value| value > 256)
            || stats.registered_resources.is_some_and(|value| value > 1001)
            || stats.memory_cache_entries.is_some_and(|value| value > 128)
            || stats
                .memory_cache_bytes
                .is_some_and(|value| value > 16 * 1024 * 1024)
            || stats.read_slots_in_use.is_some_and(|value| value > 32)
            || stats
                .shared_read_registrations
                .is_some_and(|value| value > 32)
            || stats.shared_reads_active.is_some_and(|value| value > 32)
            || stats.shared_read_members.is_some_and(|value| value > 32)
            || stats.network_waiting.is_some_and(|value| value > 32)
            || stats.network_active.is_some_and(|value| value > 4)
    };
    // 测量专用 IPC 也有界；生产构建不注册该命令。
    if report.image_ready.as_ref().is_some_and(|value| {
        !value.valid(report.passed)
            || report.preview_mode.as_deref() != Some("normal")
            || report.resource_uri_mode.as_deref() != Some("unique")
            || report.live.is_some()
            || report.live_grid.is_some()
            || report.coverage.is_some()
            || report.web_cache_probe.is_some()
            || report.interactions.is_some()
    }) || report.stage.len() > 64
        || report.phases.len() > 4
        || !report.ready_ms.is_finite()
        || report.ready_ms < 0.0
        || !report.device_pixel_ratio.is_finite()
        || !(0.0..=8.0).contains(&report.device_pixel_ratio)
        || report.device_pixel_ratio == 0.0
        || report.max_mounted > 1000
        || report.max_decoded > report.max_mounted
        || report
            .native_frames
            .as_ref()
            .is_some_and(|value| !native_frames::valid_snapshot(value))
        || report.native_frame_trace.as_ref().is_some_and(|value| {
            !native_frames::valid_trace(value) || (report.passed && value.truncated)
        })
        || report
            .dom_cohort
            .as_ref()
            .is_some_and(|value| !valid_detached_grid(value))
        || report.image_cohort.as_ref().is_some_and(|value| {
            !valid_detached_grid(value)
                || report
                    .dom_cohort
                    .as_ref()
                    .is_none_or(|cards| cards.supported != value.supported)
        })
        || report.web_cache_probe.as_ref().is_some_and(|value| {
            value.call_accepted == value.idle_control
                || !valid_cache_completion(value)
                || !value.call_started_ms.is_finite()
                || value.call_started_ms < 0.0
                || !value.call_returned_ms.is_finite()
                || value.call_returned_ms < value.call_started_ms
                || !value.observation_ended_ms.is_finite()
                || !(59000.0..=65000.0)
                    .contains(&(value.observation_ended_ms - value.call_returned_ms))
                || value
                    .dom_cohort_after
                    .as_ref()
                    .is_some_and(|value| !valid_detached_grid(value))
        })
        || report
            .preview_mode
            .as_deref()
            .is_some_and(|mode| !matches!(mode, "normal" | "placeholder" | "lease-only"))
        || match (
            report.resource_uri_mode.as_deref(),
            report.stable_uri_images_verified,
        ) {
            (None, None) | (Some("unique"), Some(false)) => false,
            (Some("stable-offline"), Some(verified)) => {
                (!verified && report.passed)
                    || report.preview_mode.as_deref() != Some("normal")
                    || report.live.is_some()
                    || report.live_grid.is_some()
                    || report.coverage.is_some()
                    || report.web_cache_probe.is_some()
                    || report.interactions.is_some()
            }
            _ => true,
        }
        || report
            .preview_disabled_baseline
            .as_ref()
            .is_some_and(|stats| {
                invalid_usage(stats)
                    || !matches!(
                        report.preview_mode.as_deref(),
                        Some("placeholder" | "lease-only")
                    )
            })
        || (matches!(
            report.preview_mode.as_deref(),
            Some("placeholder" | "lease-only")
        ) && (report.max_decoded != 0
            || report.live.is_some()
            || report.live_grid.is_some()
            || report.coverage.is_some()
            || report
                .interactions
                .as_ref()
                .is_some_and(|value| !value.is_empty())
            || (report.passed && report.preview_disabled_baseline.is_none())))
        || report.live_grid.as_ref().is_some_and(|value| {
            !valid_live_grid(value, report.passed && report.stage == "complete")
        })
        || report.viewport_width > 2400
        || report.viewport_height > 1600
        || report
            .time_origin_ms
            .is_some_and(|value| !value.is_finite() || value <= 0.0)
        || report
            .instrumentation
            .as_ref()
            .is_some_and(|value| !matches!(value.as_str(), "full" | "light"))
        || report.queue_samples.as_ref().is_some_and(|samples| {
            samples.len() > 64
                || samples.iter().any(|sample| {
                    !matches!(
                        sample.point.as_str(),
                        "scroll" | "action-before" | "action-after" | "settled"
                    ) || !sample.timestamp_ms.is_finite()
                        || sample.timestamp_ms < 0.0
                        || sample.tasks > 256
                        || sample.waiting > 256
                        || sample.ready > 256
                        || sample.running > 4
                        || sample.cancelled_running > sample.running
                        || sample.tasks != sample.waiting + sample.running + sample.ready
                        || (sample.frame_scheduled && sample.ready == 0)
                        || sample.ipc_callbacks.is_some_and(|value| value > 65536)
                })
                || samples
                    .windows(2)
                    .any(|pair| pair[1].timestamp_ms < pair[0].timestamp_ms)
                || (report.passed
                    && report.stage == "checkpoint"
                    && samples.last().is_none_or(|last| {
                        last.point != "settled" || last.tasks != 0 || last.frame_scheduled
                    }))
        })
        || report.interactions.as_ref().is_some_and(|items| {
            items.len() > 6
                || items.iter().any(|item| {
                    !matches!(
                        item.name.as_str(),
                        "viewer-open"
                            | "favorite-add"
                            | "favorite-remove"
                            | "viewer-close"
                            | "query-refresh"
                            | "page-next"
                    ) || !item.started_ms.is_finite()
                        || !item.finished_ms.is_finite()
                        || item.started_ms < 0.0
                        || item.finished_ms < item.started_ms
                        || item.finished_ms - item.started_ms > 25000.0
                        || match (&item.timestamps_ms, item.visible, item.completed) {
                            (None, None, None) => false, // 旧报告保持未测，不能补零。
                            (Some(frames), Some(visible), Some(completed)) => {
                                frames.len() > 5000
                                    || frames.iter().any(|value| {
                                        !value.is_finite()
                                            || *value < item.started_ms
                                            || *value > item.finished_ms
                                    })
                                    || frames.windows(2).any(|pair| pair[1] <= pair[0])
                                    || (report.passed && (!visible || !completed))
                            }
                            _ => true,
                        }
                })
        })
        || report.long_tasks.as_ref().is_some_and(|value| {
            if value.supported {
                value.count.is_none_or(|count| count > 1_000_000)
                    || value.max_duration_ms.is_none_or(|duration| {
                        !duration.is_finite() || !(0.0..=180000.0).contains(&duration)
                    })
            } else {
                value.count.is_some() || value.max_duration_ms.is_some()
            }
        })
        || report.live.as_ref().is_some_and(|live| {
            !live.first_decoded_ms.is_finite()
                || live.first_decoded_ms < 0.0
                || live.total > if report.live_grid.is_some() { 300 } else { 100 }
                || live.downloads_completed > 2
                || live.cache_samples.len() > 5
                || live.cache_samples.iter().any(invalid_usage)
                || live.download_probe.as_ref().is_some_and(|probe| {
                    !valid_download_probe(probe)
                        || probe.completed_tasks != live.downloads_completed
                })
        })
        || report.resource_stats.as_ref().is_some_and(invalid_usage)
        || report.coverage.as_ref().is_some_and(|value| {
            !matches!(value.goal, 48 | 300)
                || value.decoded_posts > 2000
                || value.page_changes > 60
                || report.live.is_none()
                || (report.passed
                    && report.stage == "complete"
                    && (value.decoded_posts < value.goal
                        || value.page_changes < value.goal.div_ceil(24) - 1))
        })
        || report.cache_model.as_ref().is_some_and(|value| {
            !allowed_performance_cache_model(&value.requested)
                || !matches!(
                    value.actual.as_str(),
                    "web-browser" | "document-browser" | "document-viewer"
                )
                || (value.requested != "default" && value.requested != value.actual)
        })
        || report.phases.iter().any(|phase| {
            phase.name.len() > 32
                || phase.timestamps_ms.len() > 10_000
                || phase
                    .timestamps_ms
                    .iter()
                    .any(|value| !value.is_finite() || *value < 0.0)
                || phase
                    .timestamps_ms
                    .windows(2)
                    .any(|pair| pair[1] <= pair[0])
        })
    {
        return Err(AppError::new("invalid_input", "测量报告超出范围"));
    }
    Ok(())
}

#[cfg(feature = "smoke-test")]
#[tauri::command]
fn checkpoint_performance(index: u32, report: PerformanceReport) -> Result<(), AppError> {
    if !matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("performance-stability"
            | "performance-stability-live"
            | "performance-stability-live-grid")
    ) || !(1..=60).contains(&index)
        || report.phases.len() != 1
    {
        return Err(AppError::new("invalid_input", "仅供有界稳定性测量"));
    }
    validate_performance_report(&report)?;
    println!(
        "M1_STABILITY {}",
        serde_json::json!({"index":index,"report":report})
    );
    Ok(())
}

#[cfg(all(test, feature = "smoke-test"))]
mod performance_report_tests {
    use super::*;

    #[test]
    fn image_visibility_report_rejects_other_modes_and_interventions() {
        let mut value = report();
        value.image_visibility = Some(
            serde_json::from_value(serde_json::json!({
                "protocol":"ANIMEWALLPAPER_IMAGE_VISIBILITY_V1", "mode":"hidden",
                "checks":2, "images":48, "mismatches":0
            }))
            .unwrap(),
        );
        assert!(validate_performance_report(&value).is_err());
        value.preview_mode = Some("normal".into());
        value.resource_uri_mode = Some("unique".into());
        value.stable_uri_images_verified = Some(false);
        assert!(validate_performance_report(&value).is_ok());
        value.resource_uri_mode = Some("stable-offline".into());
        assert!(validate_performance_report(&value).is_err());
        value.resource_uri_mode = Some("unique".into());
        value.interactions = Some(vec![]);
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    fn download_probe_rejects_fake_counts_bytes_identity_and_invalid_observation_clocks() {
        assert!(valid_measurement_download_variant("jpeg"));
        assert!(valid_measurement_download_variant("original"));
        assert!(!valid_measurement_download_variant("png"));
        let make = || DownloadProbe {
            variant: "sample".into(),
            post_ids: vec![1, 2],
            grid_post_ids: vec![1, 2],
            accepted_tasks: 2,
            completed_tasks: 2,
            samples: vec![
                DownloadProbeSample {
                    elapsed_ms: 0.0,
                    active_tasks: 0,
                    reading_tasks: 0,
                    writing_tasks: 0,
                    committing_tasks: 0,
                    received_bytes: 0,
                    written_bytes: 0,
                },
                DownloadProbeSample {
                    elapsed_ms: 100.0,
                    active_tasks: 2,
                    reading_tasks: 2,
                    writing_tasks: 0,
                    committing_tasks: 0,
                    received_bytes: 10,
                    written_bytes: 0,
                },
                DownloadProbeSample {
                    elapsed_ms: 200.0,
                    active_tasks: 0,
                    reading_tasks: 0,
                    writing_tasks: 0,
                    committing_tasks: 0,
                    received_bytes: 0,
                    written_bytes: 0,
                },
            ],
        };
        assert!(valid_download_probe(&make()));
        let mut larger = make();
        larger.variant = "original".into();
        larger.samples[1].received_bytes = 17 * 1024 * 1024;
        assert!(valid_download_probe(&larger));
        larger.variant = "sample".into();
        assert!(!valid_download_probe(&larger));
        larger.variant = "original".into();
        larger.samples[1].received_bytes = 32 * 1024 * 1024 + 1;
        assert!(!valid_download_probe(&larger));
        let mut p = make();
        p.samples[1].reading_tasks = usize::MAX;
        assert!(!valid_download_probe(&p));
        let mut p = make();
        p.samples[1].written_bytes = 11;
        assert!(!valid_download_probe(&p));
        let mut p = make();
        p.samples[1].elapsed_ms = f64::NAN;
        assert!(!valid_download_probe(&p));
        let mut p = make();
        p.samples[1].elapsed_ms = 0.0;
        assert!(!valid_download_probe(&p));
        let mut p = make();
        p.post_ids = vec![1, 1];
        assert!(!valid_download_probe(&p));
        let mut p = make();
        p.post_ids.clear();
        assert!(!valid_download_probe(&p));
        let mut p = make();
        p.accepted_tasks = 1;
        assert!(!valid_download_probe(&p));
    }

    fn report() -> PerformanceReport {
        PerformanceReport {
            passed: true,
            image_visibility: None,
            transport_probe: None,
            local_competition: None,
            stage: "checkpoint".into(),
            ready_ms: 100.0,
            phases: vec![FramePhase {
                name: "segment-1".into(),
                timestamps_ms: vec![100.0, 116.0, 30100.0],
            }],
            max_mounted: 20,
            max_decoded: 16,
            viewport_width: 1000,
            viewport_height: 400,
            device_pixel_ratio: 1.5,
            time_origin_ms: None,
            interactions: None,
            instrumentation: None,
            preview_mode: None,
            resource_uri_mode: None,
            image_ready: None,
            stable_uri_images_verified: None,
            preview_disabled_baseline: None,
            dom_cohort: None,
            image_cohort: None,
            native_frames: None,
            native_frame_trace: None,
            web_cache_probe: None,
            queue_samples: None,
            long_tasks: None,
            resource_stats: None,
            coverage: None,
            cache_model: None,
            live: None,
            live_grid: None,
        }
    }

    #[test]
    fn disabled_preview_receipt_roundtrips_and_rejects_image_or_live_scope() {
        let mut value = report();
        value.preview_mode = Some("placeholder".into());
        value.max_decoded = 0;
        value.preview_disabled_baseline = Some(resources::PreviewReadStats::default());
        validate_performance_report(&value).unwrap();
        let json = serde_json::to_value(&value).unwrap();
        assert_eq!(json["previewMode"], "placeholder");
        assert!(json.get("previewDisabledBaseline").is_some());
        let restored: PerformanceReport = serde_json::from_value(json).unwrap();
        validate_performance_report(&restored).unwrap();
        value.max_decoded = 1;
        assert!(validate_performance_report(&value).is_err());
        value.max_decoded = 0;
        value.preview_disabled_baseline = None;
        assert!(validate_performance_report(&value).is_err());
        value.preview_mode = Some("normal".into());
        value.preview_disabled_baseline = Some(resources::PreviewReadStats::default());
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    fn detached_dom_cohort_is_bounded_and_unsupported_counts_stay_unknown() {
        let mut value = report();
        value.dom_cohort = Some(DetachedGridSnapshot {
            supported: true,
            observed: 256,
            alive: Some(128),
            connected: Some(0),
        });
        validate_performance_report(&value).unwrap();
        value.dom_cohort.as_mut().unwrap().connected = Some(129);
        assert!(validate_performance_report(&value).is_err());
        value.dom_cohort = Some(DetachedGridSnapshot {
            supported: false,
            observed: 0,
            alive: None,
            connected: None,
        });
        validate_performance_report(&value).unwrap();
        value.dom_cohort.as_mut().unwrap().alive = Some(0);
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    fn image_cohort_cannot_substitute_parent_or_exceed_independent_bounds() {
        let mut value = report();
        value.image_cohort = Some(DetachedGridSnapshot {
            supported: true,
            observed: 256,
            alive: Some(200),
            connected: Some(0),
        });
        assert!(validate_performance_report(&value).is_err());
        value.dom_cohort = Some(DetachedGridSnapshot {
            supported: true,
            observed: 256,
            alive: Some(0),
            connected: Some(0),
        });
        validate_performance_report(&value).unwrap();
        value.image_cohort.as_mut().unwrap().observed = 257;
        assert!(validate_performance_report(&value).is_err());
        value.image_cohort.as_mut().unwrap().observed = 256;
        value.image_cohort.as_mut().unwrap().connected = Some(201);
        assert!(validate_performance_report(&value).is_err());
        value.image_cohort = Some(DetachedGridSnapshot {
            supported: false,
            observed: 0,
            alive: None,
            connected: None,
        });
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    fn web_cache_probe_is_only_an_accepted_call_with_a_bounded_observation() {
        let mut value = report();
        value.web_cache_probe = Some(WebCacheProbe {
            call_accepted: true,
            clear_completion_confirmed: None,
            clear_method: None,
            idle_control: false,
            call_started_ms: 40000.0,
            call_returned_ms: 40001.0,
            observation_ended_ms: 100001.0,
            dom_cohort_after: None,
        });
        validate_performance_report(&value).unwrap();
        value.web_cache_probe.as_mut().unwrap().idle_control = true;
        assert!(validate_performance_report(&value).is_err());
        value.web_cache_probe.as_mut().unwrap().call_accepted = false;
        validate_performance_report(&value).unwrap();
        value.web_cache_probe.as_mut().unwrap().observation_ended_ms = 40002.0;
        assert!(validate_performance_report(&value).is_err());
        value.web_cache_probe.as_mut().unwrap().observation_ended_ms = 100001.0;
        value.web_cache_probe.as_mut().unwrap().call_returned_ms = f64::NAN;
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn abandoned_cache_clear_cancels_native_operation() {
        use webkit2gtk::gio::prelude::CancellableExt;
        let token = webkit2gtk::gio::Cancellable::new();
        let guard = CacheClearCancellation(token.clone());
        assert!(!token.is_cancelled());
        drop(guard);
        assert!(token.is_cancelled());
    }

    #[test]
    fn web_cache_completion_requires_matching_method_and_actual_intervention() {
        let mut value = report();
        value.web_cache_probe = Some(WebCacheProbe {
            call_accepted: true,
            clear_completion_confirmed: Some(true),
            clear_method: Some("website-data-manager-memory-disk".into()),
            idle_control: false,
            call_started_ms: 40000.0,
            call_returned_ms: 40001.0,
            observation_ended_ms: 100001.0,
            dom_cohort_after: None,
        });
        validate_performance_report(&value).unwrap();
        value.web_cache_probe.as_mut().unwrap().clear_method = None;
        assert!(validate_performance_report(&value).is_err());
        value
            .web_cache_probe
            .as_mut()
            .unwrap()
            .clear_completion_confirmed = Some(false);
        assert!(validate_performance_report(&value).is_err());
        value.web_cache_probe.as_mut().unwrap().idle_control = true;
        value.web_cache_probe.as_mut().unwrap().call_accepted = false;
        validate_performance_report(&value).unwrap();
        value
            .web_cache_probe
            .as_mut()
            .unwrap()
            .clear_completion_confirmed = Some(true);
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    fn truncated_native_frame_trace_cannot_be_reported_as_passed() {
        let mut value = report();
        value.native_frame_trace = Some(native_frames::NativeFrameTrace {
            start_counter: 1,
            end_counter: 1,
            truncated: false,
            frames: vec![native_frames::NativeFrame {
                counter: 1,
                complete: true,
                frame_time_us: 100,
                presentation_time_us: Some(120),
                refresh_interval_us: Some(16_666),
            }],
        });
        validate_performance_report(&value).unwrap();
        value.native_frame_trace.as_mut().unwrap().truncated = true;
        assert!(validate_performance_report(&value).is_err());
        value.passed = false;
        validate_performance_report(&value).unwrap();
    }

    #[test]
    fn live_grid_identity_requires_distinct_prepared_subset_and_complete_decoding() {
        let mut grid = LiveGridObservation {
            decode_observation: Some("decode-ready-and-dom".into()),
            posts: 300,
            pages_read: 13,
            connection: "api".into(),
            preparation_ms: 1000.0,
            post_ids: (1..=300).collect(),
            decoded_post_ids: vec![1, 2],
        };
        assert!(valid_live_grid(&grid, false));
        assert!(!valid_live_grid(&grid, true));
        grid.decoded_post_ids = grid.post_ids.clone();
        assert!(valid_live_grid(&grid, true));
        grid.decoded_post_ids[0] = 301;
        assert!(!valid_live_grid(&grid, false));
        grid.decoded_post_ids = grid.post_ids.clone();
        grid.post_ids[0] = 2;
        assert!(!valid_live_grid(&grid, false));
        grid.post_ids = (1..=300).collect();
        grid.preparation_ms = f64::NAN;
        assert!(!valid_live_grid(&grid, false));
        grid.preparation_ms = 1000.0;
        grid.pages_read = 12;
        assert!(!valid_live_grid(&grid, false));
    }

    #[test]
    fn queue_snapshots_validate_partition_and_require_idle_checkpoint_end() {
        let mut value = report();
        let settled = serde_json::json!({
            "point":"settled", "timestampMs":30100.0, "tasks":0,"waiting":0,
            "running":0,"ready":0,"cancelledRunning":0,"frameScheduled":false
        });
        value.queue_samples = Some(vec![serde_json::from_value(settled.clone()).unwrap()]);
        value.instrumentation = Some("light".into());
        assert!(validate_performance_report(&value).is_ok());
        for (key, field) in [
            ("tasks", serde_json::json!(257)),
            ("running", serde_json::json!(5)),
            ("cancelledRunning", serde_json::json!(1)),
            ("frameScheduled", serde_json::json!(true)),
            ("timestampMs", serde_json::json!(-1)),
            ("point", serde_json::json!("scroll")),
            ("ipcCallbacks", serde_json::json!(65537)),
        ] {
            let mut invalid = settled.clone();
            invalid[key] = field;
            value.queue_samples = Some(vec![serde_json::from_value(invalid).unwrap()]);
            assert!(validate_performance_report(&value).is_err());
        }
        value.queue_samples = Some(vec![]);
        assert!(validate_performance_report(&value).is_err());
        value.queue_samples = None; // 旧轨迹未知，不能作为新测量模式回执。
        value.instrumentation = Some("unknown".into());
        assert!(validate_performance_report(&value).is_err());
    }

    #[test]
    fn action_frames_are_bounded_ordered_and_cannot_claim_hidden_or_incomplete_success() {
        let mut value = report();
        value.interactions = Some(vec![PerformanceInteraction {
            name: "viewer-open".into(),
            started_ms: 30100.0,
            finished_ms: 30200.0,
            timestamps_ms: Some(vec![30116.0, 30132.0]),
            visible: Some(true),
            completed: Some(true),
        }]);
        assert!(validate_performance_report(&value).is_ok());
        for frames in [
            vec![], // 短动作可能没有回调；不能凭此补零帧间隔。
            vec![30116.0],
        ] {
            value.interactions.as_mut().unwrap()[0].timestamps_ms = Some(frames);
            assert!(validate_performance_report(&value).is_ok());
        }
        for frames in [
            vec![30099.0],
            vec![30201.0],
            vec![30116.0, f64::NAN],
            vec![30132.0, 30116.0],
            vec![30116.0, 30116.0],
            vec![30116.0; 5001],
        ] {
            value.interactions.as_mut().unwrap()[0].timestamps_ms = Some(frames);
            assert!(validate_performance_report(&value).is_err());
        }
        value.interactions.as_mut().unwrap()[0].timestamps_ms = Some(vec![]);
        value.interactions.as_mut().unwrap()[0].visible = Some(false);
        assert!(validate_performance_report(&value).is_err());
        value.passed = false; // 保留失败时的观测，不能成为成功验收。
        assert!(validate_performance_report(&value).is_ok());
        value.interactions.as_mut().unwrap()[0].completed = None;
        assert!(validate_performance_report(&value).is_err());
        value.interactions.as_mut().unwrap()[0].visible = None;
        value.interactions.as_mut().unwrap()[0].timestamps_ms = None;
        assert!(validate_performance_report(&value).is_ok());
    }

    #[test]
    fn invalid_clocks_or_nonincreasing_frames_cannot_be_reported() {
        assert!(validate_performance_report(&report()).is_ok());
        for timestamps in [
            vec![0.0, 0.0],
            vec![16.0, 0.0],
            vec![-1.0, 16.0],
            vec![0.0, f64::NAN],
        ] {
            let mut value = report();
            value.phases[0].timestamps_ms = timestamps;
            assert!(validate_performance_report(&value).is_err());
        }
        for time in [-1.0, f64::INFINITY, f64::NAN] {
            let mut value = report();
            value.ready_ms = time;
            assert!(validate_performance_report(&value).is_err());
        }
    }

    #[test]
    fn preview_coverage_cannot_complete_without_live_data_and_minimum_pages() {
        let mut value = report();
        value.coverage = Some(PreviewCoverage {
            goal: 300,
            decoded_posts: 300,
            page_changes: 12,
        });
        assert!(validate_performance_report(&value).is_err());
        value.live = Some(LivePerformance {
            first_decoded_ms: 1.0,
            total: 24,
            downloads_completed: 0,
            cache_samples: vec![],
            download_probe: None,
        });
        value.stage = "complete".into();
        assert!(validate_performance_report(&value).is_ok());
        for coverage in [
            PreviewCoverage {
                goal: 300,
                decoded_posts: 299,
                page_changes: 12,
            },
            PreviewCoverage {
                goal: 300,
                decoded_posts: 300,
                page_changes: 11,
            },
            PreviewCoverage {
                goal: 48,
                decoded_posts: 2001,
                page_changes: 1,
            },
            PreviewCoverage {
                goal: 48,
                decoded_posts: 48,
                page_changes: 61,
            },
            PreviewCoverage {
                goal: 1,
                decoded_posts: 48,
                page_changes: 1,
            },
        ] {
            value.coverage = Some(coverage);
            assert!(validate_performance_report(&value).is_err());
        }
    }

    #[test]
    fn cache_model_receipt_requires_allowed_and_matching_native_values() {
        let mut value = report();
        value.cache_model = Some(PerformanceCacheModel {
            requested: "default".into(),
            actual: "web-browser".into(),
        });
        assert!(validate_performance_report(&value).is_ok());
        for (requested, actual) in [
            ("document-browser", "web-browser"),
            ("document-viewer", "document-browser"),
            ("unknown", "web-browser"),
            ("default", "unknown"),
        ] {
            value.cache_model = Some(PerformanceCacheModel {
                requested: requested.into(),
                actual: actual.into(),
            });
            assert!(validate_performance_report(&value).is_err());
        }
    }

    #[test]
    fn oversized_or_inconsistent_instrumentation_is_rejected() {
        let mut value = report();
        value.max_decoded = value.max_mounted + 1;
        assert!(validate_performance_report(&value).is_err());
        let mut value = report();
        value.phases[0].timestamps_ms = (0..10001).map(f64::from).collect();
        assert!(validate_performance_report(&value).is_err());
        for ratio in [0.0, -1.0, 8.1, f64::NAN] {
            let mut value = report();
            value.device_pixel_ratio = ratio;
            assert!(validate_performance_report(&value).is_err());
        }
        for stats in [
            resources::PreviewReadStats {
                active_leases: Some(257),
                ..Default::default()
            },
            resources::PreviewReadStats {
                registered_resources: Some(1002),
                ..Default::default()
            },
            resources::PreviewReadStats {
                memory_cache_entries: Some(129),
                ..Default::default()
            },
            resources::PreviewReadStats {
                memory_cache_bytes: Some(16 * 1024 * 1024 + 1),
                ..Default::default()
            },
        ] {
            let mut value = report();
            value.resource_stats = Some(stats.clone());
            assert!(validate_performance_report(&value).is_err());
            value.resource_stats = None;
            value.live = Some(LivePerformance {
                first_decoded_ms: 1.0,
                total: 24,
                downloads_completed: 0,
                cache_samples: vec![stats],
                download_probe: None,
            });
            assert!(validate_performance_report(&value).is_err());
        }
    }

    #[test]
    fn unavailable_long_task_observation_cannot_be_reported_as_zero() {
        let mut value = report();
        value.long_tasks = Some(LongTaskStats {
            supported: false,
            count: None,
            max_duration_ms: None,
        });
        assert!(validate_performance_report(&value).is_ok());
        value.long_tasks.as_mut().unwrap().count = Some(0);
        assert!(validate_performance_report(&value).is_err());
        value.long_tasks = Some(LongTaskStats {
            supported: true,
            count: Some(1),
            max_duration_ms: Some(f64::NAN),
        });
        assert!(validate_performance_report(&value).is_err());
    }
}

pub fn run() -> tauri::Result<()> {
    let context = tauri::generate_context!();
    #[cfg(feature = "smoke-test")]
    let mut context = context;
    #[cfg(feature = "smoke-test")]
    if transport_probe::enabled() {
        use tauri::utils::config::Csp;
        if let Some(Csp::Policy(policy)) = &mut context.config_mut().app.security.csp {
            assert!(policy.contains("img-src 'self' preview:"));
            *policy = policy.replace(
                "img-src 'self' preview:",
                "img-src 'self' http://127.0.0.1:* preview:",
            );
        } else {
            panic!("图片传输诊断要求明确的测试CSP");
        }
    }
    #[cfg(feature = "smoke-test")]
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new(measurement_preflight::ARGUMENT))
    {
        println!("{}", measurement_preflight::report(&context));
        return Ok(());
    }
    #[cfg(feature = "smoke-test")]
    eprintln!("M0_SMOKE_START");
    let resources = Arc::new(Resources::new().expect("HTTP 客户端初始化失败"));
    let builder = tauri::Builder::default()
        .manage(favorite_export::FavoriteExportDirectory::default())
        .manage(providers::identity::IdentityChecks::new().expect("身份检查客户端初始化失败"))
        .manage(resources)
        .setup(|app| {
            // 保持屏幕比例，以约一半屏幕面积打开；逻辑尺寸适配高 DPI。
            if let Some(window) = app.get_webview_window("main") {
                // 显式引用原始PNG，避免代码生成阶段的旧图标缓存继续进入标题栏。
                let icon = image::load_from_memory_with_format(
                    include_bytes!("../icons/128x128.png"),
                    image::ImageFormat::Png,
                )?
                .into_rgba8();
                let (width, height) = icon.dimensions();
                window.set_icon(tauri::image::Image::new_owned(
                    icon.into_raw(),
                    width,
                    height,
                ))?;
                if let Ok(Some(monitor)) = window.primary_monitor() {
                    let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
                    let factor = std::f64::consts::FRAC_1_SQRT_2;
                    window.set_size(tauri::LogicalSize::new(
                        (size.width * factor).max(400.0),
                        (size.height * factor).max(400.0),
                    ))?;
                    window.center()?;
                }
            }
            // 目录仅由Tauri解析；选择失效时保留引导锁，不打开原库或目标库。
            let directory = app.path().app_data_dir()?;
            let system_cache = app.path().app_cache_dir().ok();
            #[cfg(target_os = "linux")]
            let (directory, startup_error) = {
                let cache = system_cache
                    .clone()
                    .unwrap_or_else(|| directory.join("preview-cache-unavailable"));
                match RecoverySelection::start(&directory, &app.config().identifier, cache) {
                    Ok(selection) => {
                        let data = selection
                            .routes
                            .as_ref()
                            .map(|routes| routes.data.clone())
                            .unwrap_or_else(|| selection.bootstrap().to_path_buf());
                        let error = selection.startup_error.clone();
                        app.manage(Arc::new(selection));
                        (data, error)
                    }
                    Err(error) => {
                        eprintln!("应用启动失败：{}", error.message);
                        app.handle().exit(1);
                        return Ok(());
                    }
                }
            };
            #[cfg(not(target_os = "linux"))]
            let startup_error: Option<AppError> = {
                match instance::InstanceGuard::acquire(&directory) {
                    Ok(guard) => {
                        app.manage(guard);
                        None
                    }
                    Err(error) => {
                        // Ready中的setup返回Err会panic；预期拒绝须正常退出。
                        eprintln!("应用启动失败：{error}");
                        app.handle().exit(1);
                        return Ok(());
                    }
                }
            };
            let storage = match startup_error {
                Some(error) => storage::Storage::start_unavailable(error),
                None => storage::Storage::start(directory.clone()),
            }
            .map_err(|_| std::io::Error::other("本地数据线程启动失败"))?;
            app.manage(providers::account_read::AccountReader::new(storage.clone()));
            app.manage(login_persistence::LoginPersistence::new(directory.clone()));
            let downloads = Arc::new(downloads::manager::Downloads::new(
                storage.clone(),
                directory.join("saved-previews"),
            ));
            // 本地设置不可读时只开放快照恢复，不启动目录许可恢复或下载核验。
            if tauri::async_runtime::block_on(storage.settings()).is_ok() {
                tauri::async_runtime::block_on(downloads.restore_directory());
                downloads.start_recovery();
            }
            app.manage(downloads);
            app.manage(storage);
            #[cfg(feature = "smoke-test")]
            app.manage(Arc::new(native_frames::NativeTraceState::default()));
            let cache_directory = system_cache;
            #[cfg(target_os = "linux")]
            let cache_directory = app
                .state::<Arc<RecoverySelection>>()
                .routes
                .as_ref()
                .and_then(|routes| {
                    if routes.data == app.state::<Arc<RecoverySelection>>().bootstrap()
                        && cache_directory.is_none()
                    {
                        None
                    } else {
                        Some(routes.cache.clone())
                    }
                });
            let cache_ready = cache_directory.is_some_and(|directory| {
                app.state::<Arc<Resources>>()
                    .enable_disk_cache(directory)
                    .is_ok()
            });
            if !cache_ready {
                eprintln!("无法启动预览磁盘缓存线程；继续使用内存缓存");
            }
            app.get_webview_window("main")
                .ok_or_else(|| std::io::Error::other("缺少主窗口"))?
                .show()?;
            Ok(())
        });
    #[cfg(feature = "smoke-test")]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            backup_write_smoke_control,
            get_recovery_selection,
            review_recovery_selection,
            confirm_recovery_selection,
            cancel_recovery_selection,
            save_post_preview,
            save_post_sample,
            save_post_jpeg,
            save_post_original,
            get_download_preference,
            save_download_preference,
            retry_download,
            create_database_snapshot,
            get_database_snapshots,
            get_recovery_profiles,
            create_recovery_profile,
            create_database_recovery_profile,
            verify_recovery_profile,
            launch_recovery_profile,
            recovery_profile_child_status,
            verify_database_snapshot,
            rehearse_database_snapshot,
            create_snapshot_preview_backup,
            verify_snapshot_preview_backup,
            rehearse_snapshot_preview_backup,
            open_database_snapshot_directory,
            get_download_tasks,
            review_download_history,
            clear_download_history,
            cancel_download_history_review,
            get_download_recovery,
            get_download_activity,
            cancel_download,
            verify_download,
            get_download_directory,
            get_download_directory_preferences,
            remember_download_directory,
            choose_download_directory,
            use_default_download_directory,
            open_download_file,
            open_download_directory,
            check_account_identity,
            check_account_collection,
            check_account_collection_semantics,
            connect_account_read,
            get_login_persistence_notice,
            checkpoint_navigation,
            restore_navigation,
            get_uploader_profile,
            get_account_read_status,
            get_account_mirror,
            get_account_sync_history,
            clear_account_sync_history,
            inspect_account_sync,
            refresh_account_mirror,
            continue_account_mirror,
            verify_account_mirror,
            probe_account_post,
            probe_account_unvoted,
            get_account_vote_availability,
            probe_account_pagination,
            #[cfg(all(feature = "account-write", feature = "smoke-test"))]
            configure_account_vote_smoke,
            get_account_vote_scope,
            review_account_vote,
            confirm_account_vote,
            cancel_account_vote_review,
            cancel_account_read,
            disconnect_account_read,
            cancel_account_identity,
            suggest_tags,
            cancel_tag_suggestions,
            list_posts,
            cancel_requests,
            get_running_build,
            cancel_list_request,
            clear_preview_cache,
            acquire_preview,
            acquire_viewer_sample,
            acquire_viewer_image,
            release_preview,
            set_preview_priority,
            get_preview_failure,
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
            begin_favorite_previews,
            begin_account_previews,
            load_favorite_preview,
            cancel_favorite_previews,
            export_local_favorites,
            get_favorite_export_directory,
            choose_favorite_export_directory,
            use_default_favorite_export_directory,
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
            release_saved_post,
            clear_view_history,
            preview_lease_active,
            preview_lease_priority,
            preview_read_stats,
            list_smoke_state,
            running_build_smoke_ready,
            saved_drafts_smoke_state,
            favorite_list_smoke_control,
            favorite_mutation_smoke_stats,
            history_list_smoke_control,
            fail_selection_read_smoke,
            directory_read_smoke_control,
            export_directory_smoke_control,
            import_smoke_control,
            input_smoke_state,
            query_save_smoke_state,
            saved_request_smoke_current,
            download_list_smoke_control,
            configure_download_progress_smoke,
            configure_download_history_smoke,
            start_download_burst_smoke,
            competition::start_local_competition,
            competition::get_local_competition,
            transport_probe::get_transport_probe,
            configure_performance_cache,
            native_frames::read_native_frame_history,
            native_frames::measurement_native_frame_trace,
            render_validation::capture_render_validation,
            render_validation::save_render_reference,
            clear_measurement_web_cache,
            prepare_performance_live_grid,
            smoke_stage,
            finish_smoke,
            resize_layout_smoke,
            seed_favorite_batch,
            seed_account_preview_smoke,
            seed_view_history,
            finish_performance,
            checkpoint_performance,
            smoke_account::configure_verification_smoke,
            smoke_account::pagination::configure_pagination_smoke,
            smoke_account::unvoted::configure_unvoted_smoke,
            smoke_account::continuation::configure_continuation_smoke,
            smoke_account::configure_sync_history_smoke,
            smoke_account::configure_sync_rejection_smoke,
            smoke_account::configure_account_transition_smoke,
            security_validation::remote_ipc_probe_state,
            security_validation::start_remote_ipc_probe,
            security_validation::close_remote_ipc_probe,
            viewer_preview_validation::configure_viewer_preview_smoke,
            downloads::manager::submission_smoke::configure_download_submission_smoke,
            window_close_validation::request_native_window_close
        ])
        .on_window_event(|window, event| window_close_validation::requested(window.label(), event))
        .register_uri_scheme_protocol("security-control", |context, request| {
            security_validation::local_page(context.webview_label(), &request)
        })
        .on_page_load(|webview, payload| {
            let guarded = webview
                .app_handle()
                .try_state::<instance::InstanceGuard>()
                .is_some();
            #[cfg(target_os = "linux")]
            let guarded = guarded
                || webview
                    .app_handle()
                    .try_state::<Arc<RecoverySelection>>()
                    .is_some();
            if !guarded {
                return;
            }
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                eprintln!("M0_SMOKE_PAGE_READY");
                let mode =
                    std::env::var("ANIMEWALLPAPER_SMOKE").unwrap_or_else(|_| "offline".into());
                if matches!(
                    mode.as_str(),
                    "window-close-active" | "window-close-recover"
                ) {
                    let script = include_str!("../../scripts/webview-window-close.js").replace(
                        "__WINDOW_CLOSE_MODE__",
                        &serde_json::to_string(&mode).expect("固定关闭场景"),
                    );
                    let _ = webview.eval(&script);
                    return;
                }
                if mode == "security-boundary" {
                    if webview.label() == "main" {
                        let _ = webview
                            .eval(include_str!("../../scripts/webview-security-boundary.js"));
                    }
                    return;
                }
                if mode.starts_with("recovery-selection-") {
                    eprintln!("ANIMEWALLPAPER_RECOVERY_SELECTION_SMOKE_V4");
                    let script = include_str!("../../scripts/webview-recovery-selection-smoke.js")
                        .replace(
                            "__SELECTION_MODE__",
                            &serde_json::to_string(&mode).expect("测试模式"),
                        );
                    let _ = webview.eval(&script);
                    return;
                }
                // 真实渲染断言需要映射到桌面的窗口；不绕过页面可见性或动画帧。
                let window = webview.window();
                if mode == "composition-popup" {
                    let _ = window.set_size(tauri::LogicalSize::new(400, 400));
                }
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
                if matches!(
                    mode.as_str(),
                    "download-open-system-png" | "download-open-system-jpeg"
                ) {
                    let script = include_str!("../../scripts/webview-download-open-smoke.js")
                        .replace(
                            "__OPEN_FORMAT__",
                            if mode.ends_with("-png") {
                                "png"
                            } else {
                                "jpeg"
                            },
                        );
                    webview.eval(script).expect("注入默认图片应用交接验证");
                } else if matches!(
                    mode.as_str(),
                    "download-process-partial"
                        | "download-process-partial-reopen"
                        | "download-process-committed"
                        | "download-process-committed-reopen"
                        | "download-process-published"
                        | "download-process-published-reopen"
                ) {
                    let script = include_str!("../../scripts/webview-download-process-smoke.js")
                        .replace("__PROCESS_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入进程退出后的下载恢复验证");
                } else if matches!(
                    mode.as_str(),
                    "startup-recovery-database"
                        | "startup-recovery-database-reopen"
                        | "startup-recovery-database-corrupt-backup"
                        | "recovery-database-opened"
                ) {
                    let script = include_str!("../../scripts/webview-database-recovery-smoke.js")
                        .replace("__DATABASE_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入仅数据库恢复验证");
                } else if matches!(
                    mode.as_str(),
                    "startup-recovery-corrupt"
                        | "startup-recovery-truncated"
                        | "startup-recovery-btree"
                        | "startup-recovery-wal-future"
                        | "startup-wal-valid"
                        | "startup-journal-valid"
                        | "startup-recovery-journal-settings"
                        | "startup-recovery-journal-external"
                        | "startup-plain-valid"
                        | "startup-recovery-plain-settings"
                        | "startup-recovery-plain-btree"
                        | "startup-recovery-future"
                        | "startup-recovery-empty"
                        | "startup-recovery-readonly"
                ) {
                    let script = include_str!("../../scripts/webview-startup-recovery-smoke.js")
                        .replace("__STARTUP_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入坏库启动恢复验证");
                } else if matches!(
                    mode.as_str(),
                    "preview-cache-cold" | "preview-cache-warm" | "preview-cache-fallback"
                ) {
                    let script = include_str!("../../scripts/webview-cache-smoke.js")
                        .replace("__CACHE_MODE__", &mode);
                    webview.eval(script).expect("注入真实缓存验证");
                } else if matches!(
                    mode.as_str(),
                    "recovery-profile-live"
                        | "recovery-profile-downloads-create"
                        | "recovery-profile-downloads-restore"
                        | "recovery-profile-downloads-launch"
                        | "recovery-profile-downloads-relaunch"
                        | "recovery-profile-downloads-opened"
                        | "recovery-profile-restore"
                        | "recovery-profile-launch"
                        | "recovery-profile-relaunch"
                        | "recovery-profile-opened"
                ) {
                    let script = include_str!("../../scripts/webview-recovery-profile-smoke.js")
                        .replace("__PROFILE_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入持久恢复副本验证");
                } else if matches!(mode.as_str(), "viewer-render" | "viewer-render-live") {
                    let script = include_str!("../../scripts/webview-render-validation.js")
                        .replace(
                            "__LIVE_RENDER__",
                            if mode == "viewer-render-live" {
                                "true"
                            } else {
                                "false"
                            },
                        );
                    webview.eval(script).expect("注入离线正文合成验证");
                } else if mode == "viewer-sample-live" {
                    webview
                        .eval(include_str!("../../scripts/webview-viewer-sample-smoke.js"))
                        .expect("注入高清Sample查看验证");
                } else if matches!(
                    mode.as_str(),
                    "snapshots-external-create"
                        | "snapshots-external-restore"
                        | "snapshots-external-denied"
                ) {
                    let script = include_str!("../../scripts/webview-external-backup-smoke.js")
                        .replace("__BACKUP_MODE__", &mode);
                    webview.eval(script).expect("注入外部目录图片备份验证");
                } else if matches!(
                    mode.as_str(),
                    "downloads-permission-fail"
                        | "downloads-permission-restore"
                        | "downloads-permission-revoke"
                ) {
                    let script =
                        include_str!("../../scripts/webview-download-permissions-smoke.js")
                            .replace("__DOWNLOAD_MODE__", &mode);
                    webview.eval(script).expect("注入隔离目录权限验证");
                } else if matches!(
                    mode.as_str(),
                    "downloads-live"
                        | "downloads-directory-save"
                        | "downloads-directory-restore"
                        | "downloads-directory-cancel"
                        | "downloads-directory-remember-cancel"
                        | "downloads-directory-remember-save"
                        | "downloads-directory-remember-restore"
                        | "downloads-directory-remember-forget"
                        | "downloads-directory-remember-revoked"
                        | "downloads-jpeg-live"
                        | "downloads-original-live"
                        | "downloads-original-restore"
                        | "downloads-original-damaged"
                        | "downloads-original-missing"
                        | "downloads-original-retry"
                        | "downloads-original-retry-restore"
                        | "downloads-original-png-live"
                        | "downloads-original-png-restore"
                        | "downloads-original-png-damaged"
                        | "downloads-original-png-missing"
                        | "downloads-original-png-retry"
                        | "downloads-original-png-retry-restore"
                        | "downloads-jpeg-restore"
                        | "downloads-jpeg-damaged"
                        | "downloads-jpeg-missing"
                        | "downloads-jpeg-retry"
                        | "downloads-jpeg-retry-restore"
                        | "downloads-sample-live"
                        | "downloads-sample-restore"
                        | "downloads-sample-damaged"
                        | "downloads-sample-missing"
                        | "downloads-sample-retry"
                        | "downloads-sample-retry-restore"
                        | "downloads-restore"
                        | "downloads-damaged"
                        | "downloads-missing"
                        | "downloads-retry"
                        | "downloads-retry-restore"
                ) {
                    let script = include_str!("../../scripts/webview-downloads-smoke.js")
                        .replace("__DOWNLOAD_MODE__", &mode)
                        .replace(
                            "__DOWNLOAD_DETAIL_SAVE__",
                            if std::env::var("ANIMEWALLPAPER_SMOKE_DOWNLOAD_DETAIL_SAVE").as_deref()
                                == Ok("1")
                            {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__DOWNLOAD_POST_ID__",
                            &std::env::var("ANIMEWALLPAPER_SMOKE_DOWNLOAD_POST_ID")
                                .ok()
                                .and_then(|value| value.parse::<u64>().ok())
                                .filter(|id| *id > 0 && *id <= 9_007_199_254_740_991)
                                .unwrap_or(0)
                                .to_string(),
                        );
                    webview.eval(script).expect("注入预览保存验证");
                } else if mode == "competition-local" {
                    eprintln!("ANIMEWALLPAPER_LOCAL_COMPETITION_V1");
                    webview
                        .eval(
                            include_str!("../../scripts/webview-competition-local.js").replace(
                                "__COMPETITION_CONTROL__",
                                if competition::control() {
                                    "true"
                                } else {
                                    "false"
                                },
                            ),
                        )
                        .expect("注入持续回环下载竞争方法");
                } else if mode == "download-recovery-scale"
                    || mode == "download-recovery-scale-init"
                {
                    eprintln!("ANIMEWALLPAPER_DOWNLOAD_RECOVERY_SCALE_V1");
                    let count = std::env::var("ANIMEWALLPAPER_SMOKE_RECOVERY_COUNT")
                        .ok()
                        .and_then(|value| value.parse::<u32>().ok())
                        .filter(|count| matches!(count, 100 | 1000))
                        .unwrap_or(0);
                    let script = include_str!("../../scripts/webview-download-recovery-scale.js")
                        .replace("__RECOVERY_COUNT__", &count.to_string())
                        .replace(
                            "__RECOVERY_INIT__",
                            if mode.ends_with("-init") {
                                "true"
                            } else {
                                "false"
                            },
                        );
                    webview.eval(script).expect("注入启动核验规模观察");
                } else if matches!(
                    mode.as_str(),
                    "download-history" | "download-history-restart"
                ) {
                    let script = include_str!("../../scripts/webview-download-history-smoke.js")
                        .replace("__DOWNLOAD_HISTORY_MODE__", &mode);
                    webview.eval(script).expect("注入下载历史清理验证");
                } else if mode == "viewer-variant" {
                    let variant =
                        match std::env::var("ANIMEWALLPAPER_SMOKE_VIEWER_VARIANT").as_deref() {
                            Ok("sample") => "sample",
                            Ok("jpeg") => "jpeg",
                            _ => "original",
                        };
                    let post = std::env::var("ANIMEWALLPAPER_SMOKE_VIEWER_POST")
                        .ok()
                        .and_then(|value| value.parse::<u64>().ok())
                        .filter(|id| (1..=9_007_199_254_740_991).contains(id))
                        .unwrap_or(0);
                    let script = include_str!("../../scripts/webview-viewer-variant-smoke.js")
                        .replace("__VIEWER_VARIANT__", variant)
                        .replace("__VIEWER_POST__", &post.to_string());
                    webview.eval(script).expect("注入明确高清变体验证");
                } else if mode == "download-progress" {
                    let large = std::env::var("ANIMEWALLPAPER_DOWNLOAD_PROGRESS_LARGE").as_deref()
                        == Ok("1");
                    let script = include_str!("../../scripts/webview-download-progress-smoke.js")
                        .replace("__PROGRESS_LARGE__", if large { "true" } else { "false" });
                    webview.eval(script).expect("注入下载进度合成测试");
                } else if mode == "identity-check" {
                    webview
                        .eval(include_str!("../../scripts/webview-identity-smoke.js"))
                        .expect("注入身份检查冒烟测试");
                } else if mode == "account-sync-history" {
                    webview
                        .eval(include_str!("../../scripts/webview-sync-history-smoke.js"))
                        .expect("注入同步历史界面模拟测试");
                } else if matches!(
                    mode.as_str(),
                    "download-preference" | "download-preference-restart"
                ) {
                    let script = include_str!("../../scripts/webview-download-preference.js")
                        .replace("__DOWNLOAD_PREFERENCE_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入默认保存偏好验证");
                } else if mode == "backup-scale" {
                    if std::env::var("ANIMEWALLPAPER_BACKUP_SCALE_HISTORY").as_deref() == Ok("1") {
                        webview
                            .eval(include_str!(
                                "../../scripts/webview-large-download-history.js"
                            ))
                            .expect("注入大原JPEG历史清理验证");
                        return;
                    }
                    let count = std::env::var("ANIMEWALLPAPER_BACKUP_SCALE_COUNT")
                        .ok()
                        .and_then(|value| value.parse::<u32>().ok())
                        .filter(|value| [2, 8].contains(value))
                        .unwrap_or(2);
                    let script = include_str!("../../scripts/webview-backup-scale.js")
                        .replace("__BACKUP_SCALE_COUNT__", &count.to_string());
                    webview.eval(script).expect("注入备份容量验证");
                } else if mode == "account-viewer-selection" {
                    let script = if cfg!(feature = "account-write") {
                        include_str!("../../scripts/webview-viewer-account-write.js")
                    } else {
                        include_str!("../../scripts/webview-account-viewer-smoke.js")
                    };
                    webview.eval(script).expect("注入账号图片选择隔离测试");
                } else if mode == "account-samples" {
                    eprintln!("ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1");
                    webview
                        .eval(include_str!("../../scripts/webview-account-samples.js"))
                        .expect("注入只读样本界面测试");
                } else if mode == "account-verification" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-account-verification-smoke.js"
                        ))
                        .expect("注入账号核验界面模拟测试");
                } else if matches!(
                    mode.as_str(),
                    "popular-live"
                        | "popular-restore"
                        | "popular-matrix"
                        | "popular-matrix-restore"
                ) {
                    eprintln!("ANIMEWALLPAPER_POPULAR_MATRIX_V1");
                    let script = include_str!("../../scripts/webview-popular-smoke.js")
                        .replace("__POPULAR_MODE__", &mode);
                    webview.eval(script).expect("注入热门界面验证");
                } else if mode == "metadata-live" {
                    webview
                        .eval(include_str!("../../scripts/webview-metadata-smoke.js"))
                        .expect("注入独立元数据验证");
                } else if mode == "layout" {
                    let _ = webview.eval(include_str!("../../scripts/webview-layout-smoke.js"));
                } else if mode == "search-actions" {
                    webview
                        .eval(include_str!("../../scripts/webview-search-actions.js"))
                        .expect("注入搜索筛选操作验证");
                } else if mode == "numbered-pages" {
                    webview
                        .eval(include_str!("../../scripts/webview-numbered-pages.js"))
                        .expect("注入数字页码验证");
                } else if mode == "navigation-history" {
                    webview
                        .eval(include_str!("../../scripts/webview-navigation-history.js"))
                        .expect("注入浏览回退验证");
                } else if mode == "image-tag-search" {
                    webview
                        .eval(include_str!("../../scripts/webview-image-tag-search.js"))
                        .expect("注入详情标签搜索验证");
                } else if mode == "running-build" {
                    webview
                        .eval(include_str!("../../scripts/webview-running-build.js"))
                        .expect("注入运行程序标识验证");
                } else if mode == "saved-search-drafts" {
                    webview
                        .eval(include_str!("../../scripts/webview-saved-drafts.js"))
                        .expect("注入保存搜索草稿验证");
                } else if matches!(
                    mode.as_str(),
                    "saved-integer-seed" | "saved-integer-edit" | "saved-integer-restore"
                ) {
                    webview
                        .eval(
                            include_str!("../../scripts/webview-saved-integer.js").replace(
                                "__SAVED_INTEGER_MODE__",
                                &serde_json::to_string(&mode).expect("保存搜索整数模式"),
                            ),
                        )
                        .expect("注入保存搜索无损整数验证");
                } else if mode == "favorite-list-states" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-favorite-list-states.js"
                        ))
                        .expect("注入本地收藏列表验证");
                } else if mode == "grid-viewer-return" {
                    webview
                        .eval(include_str!("../../scripts/webview-grid-viewer-return.js"))
                        .expect("注入网格返回焦点验证");
                } else if mode == "viewer-favorite-state" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-viewer-favorite-state.js"
                        ))
                        .expect("注入详情收藏状态恢复验证");
                } else if mode == "viewer-preview-retry" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-viewer-preview-retry.js"
                        ))
                        .expect("注入详情预览重试验证");
                } else if mode == "download-submission" {
                    webview
                        .eval(include_str!("../../scripts/webview-download-submission.js"))
                        .expect("注入详情保存回执验证");
                } else if mode == "selection-read-states" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-selection-read-states.js"
                        ))
                        .expect("注入恢复选择读取状态验证");
                } else if mode == "directory-read-order" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-directory-read-order.js"
                        ))
                        .expect("注入目录偏好顺序验证");
                } else if mode == "export-directory-state" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-export-directory-state.js"
                        ))
                        .expect("注入导出目录状态验证");
                } else if mode == "import-readback" {
                    webview
                        .eval(include_str!("../../scripts/webview-import-readback.js"))
                        .expect("注入导入未知结果验证");
                } else if mode == "history-list-states" {
                    webview
                        .eval(include_str!("../../scripts/webview-history-list-states.js"))
                        .expect("注入历史列表验证");
                } else if matches!(
                    mode.as_str(),
                    "history-integer-seed" | "history-integer-read" | "history-integer-restore"
                ) {
                    webview
                        .eval(
                            include_str!("../../scripts/webview-history-integer.js").replace(
                                "__HISTORY_INTEGER_MODE__",
                                &serde_json::to_string(&mode).expect("历史整数模式"),
                            ),
                        )
                        .expect("注入历史无损整数验证");
                } else if mode == "account-previews-live" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-account-previews-live.js"
                        ))
                        .expect("注入账号单张匿名缩略图验证");
                } else if mode == "account-previews" {
                    webview
                        .eval(include_str!("../../scripts/webview-account-previews.js"))
                        .expect("注入账号缩略图验证");
                } else if mode == "account-list-states" {
                    webview
                        .eval(include_str!("../../scripts/webview-account-list-states.js"))
                        .expect("注入账号镜像列表验证");
                } else if mode == "saved-post-release" {
                    webview
                        .eval(include_str!("../../scripts/webview-saved-post-release.js"))
                        .expect("注入临时图片精确释放验证");
                } else if mode == "backup-write-states" {
                    webview
                        .eval(include_str!("../../scripts/webview-backup-write-states.js"))
                        .expect("注入备份创建未知结果验证");
                } else if mode.starts_with("snapshot-partial-") {
                    webview
                        .eval(
                            include_str!("../../scripts/webview-snapshot-partial.js")
                                .replace("__SNAPSHOT_PARTIAL_MODE__", &format!("{mode:?}")),
                        )
                        .expect("注入备份列表部分失败验证");
                } else if mode == "composition-input" {
                    webview
                        .eval(include_str!("../../scripts/webview-composition-input.js"))
                        .expect("注入组合输入验证");
                } else if mode == "composition-popup" {
                    webview
                        .eval(include_str!("../../scripts/webview-composition-popup.js"))
                        .expect("注入固定短窗候选验证");
                } else if matches!(
                    mode.as_str(),
                    "query-save-order-success" | "query-save-order-failure"
                ) {
                    let script = include_str!("../../scripts/webview-query-save-order.js").replace(
                        "__QUERY_SAVE_CASE__",
                        if mode.ends_with("failure") {
                            "failure"
                        } else {
                            "success"
                        },
                    );
                    webview.eval(script).expect("注入查询保存顺序验证");
                } else if mode == "download-list-states" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-download-list-states.js"
                        ))
                        .expect("注入下载列表状态验证");
                } else if matches!(mode.as_str(), "snapshots-create" | "snapshots-reopen") {
                    let script = include_str!("../../scripts/webview-snapshots-smoke.js")
                        .replace("__SNAPSHOT_MODE__", &mode)
                        .replace(
                            "__SNAPSHOT_PREVIEW_COUNT__",
                            &snapshot_fixture_count()
                                .expect("有界预览测试数量")
                                .to_string(),
                        );
                    webview.eval(script).expect("注入数据库快照验证");
                } else if mode == "instance-hold" {
                    webview
                        .eval(include_str!("../../scripts/webview-instance-smoke.js"))
                        .expect("注入单实例验证");
                } else if mode == "performance" {
                    webview
                        .eval(include_str!("../../scripts/webview-performance.js"))
                        .expect("注入性能测量");
                } else if mode == "preview-errors" {
                    webview
                        .eval(include_str!("../../scripts/webview-preview-errors.js"))
                        .expect("注入预览失败验证");
                } else if matches!(
                    mode.as_str(),
                    "performance-stability"
                        | "performance-stability-live"
                        | "performance-stability-live-grid"
                ) {
                    // 只注入已校验的数字／布尔字面量，不把任意环境文本拼入脚本。
                    let duration = std::env::var("ANIMEWALLPAPER_STABILITY_SECONDS")
                        .ok()
                        .and_then(|value| value.parse::<u32>().ok())
                        .filter(|value| (60..=1800).contains(value) && value % 30 == 0)
                        .unwrap_or(1800);
                    let script = include_str!("../../scripts/webview-stability.js")
                        .replace(
                            "__STABILITY_VISIBILITY_PROBE__",
                            include_str!("../../scripts/image-visibility-probe.js"),
                        )
                        .replace(
                            "__IMAGE_VISIBILITY_MODE__",
                            if mode == "performance-stability" {
                                match std::env::var("ANIMEWALLPAPER_STABILITY_IMAGE_VISIBILITY")
                                    .as_deref()
                                {
                                    Ok("visible") => "visible",
                                    Ok("hidden") => "hidden",
                                    _ => "default",
                                }
                            } else {
                                "default"
                            },
                        )
                        .replace("__STABILITY_SECONDS__", &duration.to_string())
                        .replace(
                            "__STABILITY_DOM_COHORT__",
                            if std::env::var("ANIMEWALLPAPER_STABILITY_DOM_COHORT").as_deref()
                                == Ok("1")
                            {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_IMAGE_COHORT__",
                            if std::env::var("ANIMEWALLPAPER_STABILITY_IMAGE_COHORT").as_deref()
                                == Ok("1")
                            {
                                eprintln!("ANIMEWALLPAPER_IMAGE_COHORT_V1");
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_NATIVE_FRAMES__",
                            if std::env::var("ANIMEWALLPAPER_STABILITY_NATIVE_FRAMES").as_deref()
                                == Ok("1")
                            {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_WEB_CACHE_IDLE_CONTROL__",
                            if mode == "performance-stability"
                                && std::env::var("ANIMEWALLPAPER_STABILITY_WEB_CACHE_IDLE_CONTROL")
                                    .as_deref()
                                    == Ok("1")
                            {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_WEB_CACHE_PROBE__",
                            if mode == "performance-stability"
                                && std::env::var("ANIMEWALLPAPER_STABILITY_WEB_CACHE_PROBE")
                                    .as_deref()
                                    == Ok("1")
                            {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_RESOURCE_URI_MODE__",
                            if mode == "performance-stability"
                                && std::env::var("ANIMEWALLPAPER_STABILITY_RESOURCE_URI_MODE")
                                    .as_deref()
                                    == Ok("stable-offline")
                                && std::env::var("ANIMEWALLPAPER_STABILITY_INTERACTIONS").as_deref()
                                    != Ok("1")
                                && std::env::var("ANIMEWALLPAPER_STABILITY_PREVIEW_MODE").as_deref()
                                    == Ok("normal")
                            {
                                "\"stable-offline\""
                            } else {
                                "\"unique\""
                            },
                        )
                        .replace(
                            "__STABILITY_IMAGE_READY_MODE__",
                            if mode == "performance-stability"
                                && std::env::var("ANIMEWALLPAPER_STABILITY_PREVIEW_MODE").as_deref()
                                    == Ok("normal")
                                && std::env::var("ANIMEWALLPAPER_STABILITY_INTERACTIONS").as_deref()
                                    != Ok("1")
                            {
                                match std::env::var("ANIMEWALLPAPER_STABILITY_IMAGE_READY_MODE")
                                    .as_deref()
                                {
                                    Ok("decode") => "\"decode\"",
                                    Ok("load") => "\"load\"",
                                    _ => "\"default\"",
                                }
                            } else {
                                "\"default\""
                            },
                        )
                        .replace(
                            "__STABILITY_PREVIEW_MODE__",
                            if mode == "performance-stability"
                                && std::env::var("ANIMEWALLPAPER_STABILITY_INTERACTIONS").as_deref()
                                    != Ok("1")
                            {
                                match std::env::var("ANIMEWALLPAPER_STABILITY_PREVIEW_MODE")
                                    .as_deref()
                                {
                                    Ok("placeholder") => "\"placeholder\"",
                                    Ok("lease-only") => "\"lease-only\"",
                                    _ => "\"normal\"",
                                }
                            } else {
                                "\"normal\""
                            },
                        )
                        .replace(
                            "__STABILITY_LIVE_GRID__",
                            if mode == "performance-stability-live-grid" {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_INSTRUMENTATION__",
                            match std::env::var("ANIMEWALLPAPER_STABILITY_INSTRUMENTATION")
                                .as_deref()
                            {
                                Ok("light") => "\"light\"",
                                _ => "\"full\"",
                            },
                        )
                        .replace(
                            "__STABILITY_CACHE_MODEL__",
                            match std::env::var("ANIMEWALLPAPER_STABILITY_CACHE_MODEL").as_deref() {
                                Ok("document-browser") => "\"document-browser\"",
                                Ok("document-viewer") => "\"document-viewer\"",
                                _ => "\"default\"",
                            },
                        )
                        .replace(
                            "__STABILITY_COVERAGE_GOAL__",
                            &std::env::var("ANIMEWALLPAPER_STABILITY_COVERAGE_GOAL")
                                .ok()
                                .and_then(|value| value.parse::<u32>().ok())
                                .filter(|value| {
                                    matches!(value, 48 | 300)
                                        && mode.ends_with("-live")
                                        && std::env::var("ANIMEWALLPAPER_STABILITY_INTERACTIONS")
                                            .as_deref()
                                            == Ok("1")
                                })
                                .unwrap_or(0)
                                .to_string(),
                        )
                        .replace(
                            "__STABILITY_INTERACTIONS__",
                            if std::env::var("ANIMEWALLPAPER_STABILITY_INTERACTIONS").as_deref()
                                == Ok("1")
                            {
                                "true"
                            } else {
                                "false"
                            },
                        )
                        .replace(
                            "__STABILITY_LIVE__",
                            if matches!(
                                mode.as_str(),
                                "performance-stability-live" | "performance-stability-live-grid"
                            ) {
                                "true"
                            } else {
                                "false"
                            },
                        );
                    webview.eval(script).expect("注入稳定性测量");
                } else if mode == "performance-live" {
                    let variant = std::env::var("ANIMEWALLPAPER_DOWNLOAD_VARIANT")
                        .ok()
                        .filter(|value| valid_measurement_download_variant(value))
                        .unwrap_or_else(|| "preview".into());
                    let selection = std::env::var("ANIMEWALLPAPER_ORIGINAL_FILE_SELECTION")
                        .ok()
                        .filter(|value| matches!(value.as_str(), "largest" | "smallest"))
                        .unwrap_or_else(|| "largest".into());
                    let format = std::env::var("ANIMEWALLPAPER_ORIGINAL_FORMAT")
                        .ok()
                        .filter(|value| matches!(value.as_str(), "all" | "jpeg" | "png"))
                        .unwrap_or_else(|| "all".into());
                    webview
                        .eval(
                            include_str!("../../scripts/webview-performance-live.js")
                                .replace("__DOWNLOAD_VARIANT__", &variant)
                                .replace("__ORIGINAL_FILE_SELECTION__", &selection)
                                .replace("__ORIGINAL_FORMAT__", &format),
                        )
                        .expect("注入真实预览性能测量");
                } else if matches!(
                    mode.as_str(),
                    "viewer-navigation-write-success" | "viewer-navigation-write-failure"
                ) {
                    let script = include_str!("../../scripts/webview-viewer-navigation-write.js")
                        .replace("__VIEWER_NAVIGATION_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入详情写入切图验证");
                } else if mode == "favorite-thumbnails-live" {
                    webview
                        .eval(include_str!(
                            "../../scripts/webview-favorite-previews-live.js"
                        ))
                        .expect("注入真实Safe收藏缩略图验证");
                } else if matches!(
                    mode.as_str(),
                    "favorite-thumbnails" | "favorite-thumbnails-restore"
                ) {
                    let script = include_str!("../../scripts/webview-favorite-previews.js")
                        .replace("__FAVORITE_PREVIEW_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入收藏缩略图验证");
                } else if matches!(
                    mode.as_str(),
                    "local-integer-import" | "local-integer-restore"
                ) {
                    let script = include_str!("../../scripts/webview-local-integer.js")
                        .replace("__LOCAL_INTEGER_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入本地整数精度验证");
                } else if matches!(
                    mode.as_str(),
                    "favorites-export-directory-save"
                        | "favorites-export-directory-cancel"
                        | "favorites-export-directory-restore"
                ) {
                    let script = include_str!("../../scripts/webview-favorite-export-directory.js")
                        .replace("__EXPORT_DIRECTORY_MODE__", &format!("\"{mode}\""));
                    webview.eval(script).expect("注入收藏导出目录验证");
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
        get_recovery_selection,
        review_recovery_selection,
        confirm_recovery_selection,
        cancel_recovery_selection,
        save_post_preview,
        save_post_sample,
        save_post_jpeg,
        save_post_original,
        get_download_preference,
        save_download_preference,
        retry_download,
        create_database_snapshot,
        get_database_snapshots,
        get_recovery_profiles,
        create_recovery_profile,
        create_database_recovery_profile,
        verify_recovery_profile,
        launch_recovery_profile,
        verify_database_snapshot,
        rehearse_database_snapshot,
        create_snapshot_preview_backup,
        verify_snapshot_preview_backup,
        rehearse_snapshot_preview_backup,
        open_database_snapshot_directory,
        get_download_tasks,
        review_download_history,
        clear_download_history,
        cancel_download_history_review,
        get_download_recovery,
        get_download_activity,
        cancel_download,
        verify_download,
        get_download_directory,
        get_download_directory_preferences,
        remember_download_directory,
        choose_download_directory,
        use_default_download_directory,
        open_download_file,
        open_download_directory,
        check_account_identity,
        check_account_collection,
        check_account_collection_semantics,
        connect_account_read,
        get_login_persistence_notice,
        checkpoint_navigation,
        restore_navigation,
        get_uploader_profile,
        get_account_read_status,
        get_account_mirror,
        get_account_sync_history,
        clear_account_sync_history,
        inspect_account_sync,
        refresh_account_mirror,
        continue_account_mirror,
        verify_account_mirror,
        probe_account_post,
        probe_account_unvoted,
        get_account_vote_availability,
        probe_account_pagination,
        #[cfg(all(feature = "account-write", feature = "smoke-test"))]
        configure_account_vote_smoke,
        get_account_vote_scope,
        review_account_vote,
        confirm_account_vote,
        cancel_account_vote_review,
        cancel_account_read,
        disconnect_account_read,
        cancel_account_identity,
        suggest_tags,
        cancel_tag_suggestions,
        list_posts,
        cancel_requests,
        get_running_build,
        cancel_list_request,
        clear_preview_cache,
        acquire_preview,
        acquire_viewer_sample,
        acquire_viewer_image,
        release_preview,
        set_preview_priority,
        get_preview_failure,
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
        begin_favorite_previews,
        begin_account_previews,
        load_favorite_preview,
        cancel_favorite_previews,
        export_local_favorites,
        get_favorite_export_directory,
        choose_favorite_export_directory,
        use_default_favorite_export_directory,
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
        release_saved_post,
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
            #[cfg(feature = "smoke-test")]
            if !allowed {
                security_validation::protocol_denied(context.webview_label());
            }
            tauri::async_runtime::spawn(async move {
                let result = if allowed {
                    #[cfg(feature = "smoke-test")]
                    let result =
                        if let Some(stable_token) = token.strip_prefix("diagnostic-stable-") {
                            if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref()
                                == Ok("performance-stability")
                                && std::env::var("ANIMEWALLPAPER_STABILITY_RESOURCE_URI_MODE")
                                    .as_deref()
                                    == Ok("stable-offline")
                                && std::env::var("ANIMEWALLPAPER_STABILITY_PREVIEW_MODE").as_deref()
                                    == Ok("normal")
                                && std::env::var("ANIMEWALLPAPER_STABILITY_INTERACTIONS").as_deref()
                                    != Ok("1")
                            {
                                state.read_stable_offline_preview(stable_token).await
                            } else {
                                Err(AppError::new("resource_denied", "离线资源诊断未启用"))
                            }
                        } else {
                            state.read(&token).await
                        };
                    #[cfg(not(feature = "smoke-test"))]
                    let result = state.read(&token).await;
                    result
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
        .run(context)
}
