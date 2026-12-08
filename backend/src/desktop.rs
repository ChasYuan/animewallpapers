//! 原界面桌面适配：离线浏览与既有本地操作；真实网页能力随 D2 接入。
//! 旧 Tauri 命令在替代功能验收前保留；两端复用同一业务与资源实现。
use crate::{core::*, resources::Resources, storage::Storage};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, Read, Write},
    sync::{Arc, Mutex},
};

const MAX_REQUEST: u64 = 16 * 1024;
const CHUNK: usize = 64 * 1024;
const MAX_STREAMS: usize = 4;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Budgets {
    ordinary_seconds: u64,
    webpage_seconds: u64,
    stream_seconds: u64,
    webpage_commands: Vec<String>,
    live_commands: Vec<String>,
}
fn command_timeout(command: &str, args: Option<&Value>) -> u64 {
    static BUDGETS: std::sync::OnceLock<Budgets> = std::sync::OnceLock::new();
    let budgets = BUDGETS.get_or_init(|| {
        serde_json::from_str(include_str!("../../desktop/protocol.json"))
            .expect("项目桌面预算配置必须有效")
    });
    if budgets.webpage_commands.iter().any(|name| name == command)
        || (budgets.live_commands.iter().any(|name| name == command)
            && args
                .and_then(|args| args.get("mode"))
                .and_then(Value::as_str)
                == Some("live"))
    {
        budgets.webpage_seconds
    } else if command == "open_preview" {
        budgets.stream_seconds
    } else {
        budgets.ordinary_seconds
    }
}
const APP_IDENTIFIER: &str = "io.github.ChasYuan.animewallpaper";
#[cfg(target_os = "linux")]
use crate::storage::snapshots::profiles::selection::controller::Controller as RecoverySelection;
#[cfg(target_os = "linux")]
static SELECTION_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static SNAPSHOT_OPEN_SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
#[cfg(all(test, target_os = "linux"))]
mod account_api_tests;
#[cfg(test)]
mod api_tests;
#[cfg(all(test, target_os = "linux"))]
mod download_tests;
mod favorites;
mod jpeg;
mod webpages;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    v: u8,
    id: u64,
    command: String,
    args: Option<Value>,
}
#[derive(Deserialize)]
#[serde(
    tag = "command",
    content = "args",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Command {
    #[serde(rename = "probe_session_account_identity")]
    ProbeSessionAccountIdentity { site: Site, name: String },
    #[serde(rename = "probe_session_account_negative")]
    ProbeSessionAccountNegative { site: Site },
    // 仅宿主诊断，不在主界面IPC白名单中；公开读取不能授予账号许可。
    #[serde(rename = "probe_session_api")]
    ProbeSessionApi {
        site: Site,
        #[serde(default)]
        typed: bool,
    },
    #[serde(rename = "probe_session_uploader")]
    ProbeSessionUploader { site: Site, name: String },
    #[serde(rename = "probe_session_tag")]
    ProbeSessionTag { site: Site, name: String },
    #[serde(rename = "probe_jpeg_source")]
    ProbeJpegSource { token: String },
    #[serde(rename = "probe_session_jpeg")]
    ProbeSessionJpeg { token: String },
    #[serde(rename = "get_account_vote_scope")]
    AccountVoteScope { post_id: Option<u64> },
    #[serde(rename = "review_account_vote")]
    ReviewAccountVote {
        query: crate::providers::account_read::VoteReviewQuery,
        generation: u64,
    },
    #[serde(rename = "cancel_account_vote_review")]
    CancelAccountVoteReview {
        query: crate::providers::account_read::VoteReviewScope,
    },
    #[serde(rename = "open_post_link")]
    OpenPostLink {
        token: String,
        target: crate::platform::LinkTarget,
    },
    #[serde(rename = "get_recovery_selection")]
    SelectionStatus,
    #[serde(rename = "review_recovery_selection")]
    ReviewSelection {
        profile_id: Option<String>,
        discard_pending: bool,
    },
    #[serde(rename = "confirm_recovery_selection")]
    ConfirmSelection { token: String },
    #[serde(rename = "cancel_recovery_selection")]
    CancelSelection { token: String },
    #[serde(rename = "get_database_snapshots")]
    Snapshots,
    #[serde(rename = "open_database_snapshot_directory")]
    OpenSnapshots,
    #[serde(rename = "create_database_snapshot")]
    CreateSnapshot,
    #[serde(rename = "verify_database_snapshot")]
    VerifySnapshot {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "rehearse_database_snapshot")]
    RehearseSnapshot {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "create_snapshot_preview_backup")]
    BackupPreviews {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "verify_snapshot_preview_backup")]
    VerifyBackup {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "rehearse_snapshot_preview_backup")]
    RehearseBackup {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "get_recovery_profiles")]
    RecoveryProfiles,
    #[serde(rename = "create_recovery_profile")]
    CreateProfile {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "create_database_recovery_profile")]
    CreateDatabaseProfile {
        expected: crate::storage::snapshots::SnapshotManifest,
    },
    #[serde(rename = "verify_recovery_profile")]
    VerifyProfile {
        expected: crate::storage::snapshots::profiles::Manifest,
    },
    #[serde(rename = "get_account_read_status")]
    AccountStatus { site: Site },
    #[serde(rename = "has_saved_account_login")]
    HasSavedLogin { site: Site },
    #[serde(rename = "restore_account_login")]
    RestoreApiLogin { site: Site, generation: u64 },
    #[serde(rename = "get_account_vote_availability")]
    AccountVoteAvailability {
        query: crate::providers::account_read::VerifyQuery,
    },
    #[serde(rename = "confirm_account_vote")]
    ConfirmAccountVote {
        query: crate::providers::account_read::VoteConfirmation,
        generation: u64,
    },
    #[serde(rename = "connect_account_read")]
    ApiAccountLogin {
        input: crate::providers::identity::CheckInput,
        generation: u64,
        remember: bool,
    },
    #[serde(rename = "disconnect_account_read")]
    AccountLogout { site: Site, generation: u64 },
    #[serde(rename = "cancel_account_read")]
    AccountCancel { site: Site, generation: u64 },
    #[serde(rename = "get_account_mirror")]
    AccountMirror {
        query: crate::providers::account_read::ReadQuery,
    },
    #[serde(rename = "get_account_sync_history")]
    AccountSyncHistory {
        query: crate::providers::account_read::SyncHistoryQuery,
    },
    #[serde(rename = "clear_account_sync_history")]
    ClearAccountSyncHistory {
        query: crate::providers::account_read::ClearHistoryQuery,
    },
    #[serde(rename = "inspect_account_sync")]
    InspectAccountSync {
        query: crate::providers::account_read::SyncInspectionQuery,
        generation: u64,
    },
    #[serde(rename = "probe_account_post")]
    AccountProbe {
        query: crate::providers::account_read::VerifyQuery,
        generation: u64,
    },
    #[serde(rename = "probe_account_unvoted")]
    AccountUnvoted {
        query: crate::providers::account_read::VerifyQuery,
        generation: u64,
    },
    #[serde(rename = "probe_account_pagination")]
    AccountPagination {
        query: crate::providers::account_read::PaginationQuery,
        generation: u64,
    },
    #[serde(rename = "verify_account_mirror")]
    AccountVerify {
        query: crate::providers::account_read::VerifyQuery,
        generation: u64,
    },
    #[serde(rename = "refresh_account_mirror")]
    AccountRefresh {
        site: Site,
        session_generation: u64,
        generation: u64,
    },
    #[serde(rename = "continue_account_mirror")]
    AccountContinue {
        site: Site,
        session_generation: u64,
        generation: u64,
    },
    #[serde(rename = "get_login_persistence_notice")]
    LoginNotice { site: Site },
    #[serde(rename = "get_capabilities")]
    Capabilities,
    #[serde(rename = "get_settings")]
    Settings,
    #[serde(rename = "get_uploader_profile")]
    Uploader { site: Site, name: String },
    #[serde(rename = "get_preview_cache_status")]
    CacheStatus,
    #[serde(rename = "suggest_tags")]
    Suggest {
        query: crate::providers::tags::Request,
    },
    #[serde(rename = "cancel_tag_suggestions")]
    CancelSuggestions { generation: u64 },
    #[serde(rename = "get_favorite_export_directory")]
    ExportDirectory,
    #[serde(rename = "use_default_favorite_export_directory")]
    DefaultExportDirectory,
    #[serde(rename = "prepare_favorite_export_directory")]
    PrepareExportDirectory,
    #[serde(rename = "complete_favorite_export_directory")]
    CompleteExportDirectory {
        path: Option<std::path::PathBuf>,
        revision: u64,
    },
    #[serde(rename = "export_local_favorites")]
    Export,
    #[serde(rename = "begin_favorite_import")]
    BeginImport,
    #[serde(rename = "append_favorite_import")]
    AppendImport { transfer: u64, chunk: String },
    #[serde(rename = "review_favorite_import")]
    ReviewImport { transfer: u64 },
    #[serde(rename = "commit_favorite_import")]
    CommitImport {
        transfer: u64,
        expected: crate::storage::ImportReview,
    },
    #[serde(rename = "cancel_favorite_import")]
    CancelImport { transfer: u64 },
    #[serde(rename = "list_posts")]
    List {
        spec: SearchSpec,
        generation: u64,
        mode: Option<Mode>,
        connection: Option<ConnectionPreference>,
        retain_tokens: Option<Vec<String>>,
    },
    #[serde(rename = "get_running_build")]
    Build,
    #[serde(rename = "save_rating")]
    SaveRating { rating: Rating },
    #[serde(rename = "save_display")]
    SaveDisplay {
        display: crate::storage::DisplayPreferences,
    },
    #[serde(rename = "save_cache_limit")]
    SaveCache { limit_gib: u32 },
    #[serde(rename = "clear_preview_cache")]
    ClearCache,
    #[serde(rename = "save_search")]
    SaveSearch { spec: SearchSpec, generation: u64 },
    #[serde(rename = "get_saved_searches")]
    SavedSearches,
    #[serde(rename = "change_saved_search")]
    ChangeSearch {
        action: crate::storage::SavedSearchAction,
    },
    #[serde(rename = "checkpoint_navigation")]
    Checkpoint { tokens: Vec<String>, keep: Vec<u64> },
    #[serde(rename = "restore_navigation")]
    Restore {
        id: u64,
        generation: u64,
        #[serde(default)]
        preserve: bool,
    },
    #[serde(rename = "cancel_requests")]
    CancelAll,
    #[serde(rename = "is_local_favorite")]
    IsFavorite { key: crate::storage::FavoriteKey },
    #[serde(rename = "add_local_favorite")]
    AddFavorite { token: String },
    #[serde(rename = "remove_local_favorite")]
    RemoveFavorite { key: crate::storage::FavoriteKey },
    #[serde(rename = "remove_local_favorites")]
    RemoveFavorites {
        batch: crate::storage::FavoriteBatch,
    },
    #[serde(rename = "get_local_favorites")]
    Favorites {
        query: crate::storage::FavoriteQuery,
    },
    #[serde(rename = "begin_favorite_previews")]
    BeginFavorites {
        query: crate::storage::FavoriteQuery,
    },
    #[serde(rename = "begin_account_previews")]
    BeginAccountPreviews {
        query: crate::providers::account_read::ReadQuery,
    },
    #[serde(rename = "load_favorite_preview")]
    FavoritePreview {
        session: String,
        key: crate::storage::FavoriteKey,
        mode: Mode,
        connection: ConnectionPreference,
    },
    #[serde(rename = "cancel_favorite_previews")]
    CancelFavorites { session: String },
    #[serde(rename = "reopen_saved_post")]
    Reopen {
        key: crate::storage::FavoriteKey,
        mode: Mode,
        connection: Option<ConnectionPreference>,
        generation: Option<u64>,
    },
    #[serde(rename = "release_saved_post")]
    ReleaseSaved { token: String },
    #[serde(rename = "cancel_saved_post")]
    CancelSaved { generation: Option<u64> },
    #[serde(rename = "record_view")]
    RecordView { token: String },
    #[serde(rename = "get_view_history")]
    Views { query: crate::storage::ViewQuery },
    #[serde(rename = "clear_view_history")]
    ClearViews,
    #[serde(rename = "get_search_history")]
    Searches { query: crate::storage::HistoryQuery },
    #[serde(rename = "clear_search_history")]
    ClearSearches,
    #[serde(rename = "get_download_preference")]
    DownloadPreference,
    #[serde(rename = "save_download_preference")]
    SaveDownloadPreference {
        variant: crate::storage::DownloadPreference,
    },
    #[serde(rename = "prepare_download_directory")]
    PrepareDownloadDirectory { force: bool },
    #[serde(rename = "complete_download_directory")]
    CompleteDownloadDirectory {
        path: std::path::PathBuf,
        revision: u64,
    },
    #[serde(rename = "get_download_directory")]
    DownloadDirectory,
    #[serde(rename = "open_download_directory")]
    OpenDownloadDirectory,
    #[serde(rename = "open_download_file")]
    OpenDownloadFile {
        task_id: crate::storage::ipc_integer::Integer,
    },
    #[serde(rename = "get_download_directory_preferences")]
    DownloadDirectoryPreferences,
    #[serde(rename = "use_default_download_directory")]
    DefaultDownloadDirectory,
    #[serde(rename = "remember_download_directory")]
    RememberDownloadDirectory { remember: bool },
    #[serde(rename = "save_post_preview")]
    SavePreview { token: String },
    #[serde(rename = "save_post_sample")]
    SaveSample { token: String },
    #[serde(rename = "save_post_jpeg")]
    SaveJpeg { token: String },
    #[serde(rename = "save_post_original")]
    SaveOriginal { token: String },
    #[serde(rename = "get_download_tasks")]
    DownloadTasks {
        before: Option<crate::storage::ipc_integer::Integer>,
    },
    #[serde(rename = "get_download_activity")]
    DownloadActivity,
    #[serde(rename = "get_download_recovery")]
    DownloadRecovery,
    #[serde(rename = "verify_download")]
    VerifyDownload {
        task_id: crate::storage::ipc_integer::Integer,
    },
    #[serde(rename = "cancel_download")]
    CancelDownload {
        task_id: crate::storage::ipc_integer::Integer,
    },
    #[serde(rename = "retry_download")]
    RetryDownload {
        task_id: crate::storage::ipc_integer::Integer,
        token: String,
    },
    #[serde(rename = "review_download_history")]
    ReviewDownloads {
        before: Option<crate::storage::ipc_integer::Integer>,
    },
    #[serde(rename = "clear_download_history")]
    ClearDownloads { review_id: String },
    #[serde(rename = "cancel_download_history_review")]
    CancelDownloadReview { review_id: String },
    #[serde(rename = "cancel_list_request")]
    Cancel { generation: u64 },
    #[serde(rename = "acquire_preview")]
    Acquire {
        token: String,
        priority: Option<crate::resources::PreviewPriority>,
    },
    #[serde(rename = "acquire_viewer_sample")]
    AcquireSample {
        token: String,
        priority: Option<crate::resources::PreviewPriority>,
    },
    #[serde(rename = "acquire_viewer_image")]
    AcquireImage {
        token: String,
        variant: crate::resources::ViewerVariant,
        priority: Option<crate::resources::PreviewPriority>,
    },
    #[serde(rename = "release_preview")]
    Release { resource: String },
    #[serde(rename = "get_preview_failure")]
    Failure { resource: String },
    #[serde(rename = "set_preview_priority")]
    Priority {
        resource: String,
        priority: crate::resources::PreviewPriority,
        revision: u64,
    },
    #[serde(rename = "open_preview")]
    Open { resource: String },
    #[serde(rename = "read_preview")]
    Read { stream: u64 },
    #[serde(rename = "close_preview")]
    Close { stream: u64 },
}
struct Stream {
    body: Vec<u8>,
    offset: usize,
    resource: String,
}
struct Streams {
    next: u64,
    entries: HashMap<u64, Option<Stream>>,
}
// 打开读取被超时或任务取消丢弃时，也须归还预占容量。
struct StreamReservation<'a> {
    streams: &'a Mutex<Streams>,
    id: u64,
    active: bool,
}
impl Drop for StreamReservation<'_> {
    fn drop(&mut self) {
        if self.active
            && let Ok(mut streams) = self.streams.lock()
        {
            streams.entries.remove(&self.id);
        }
    }
}
struct Worker {
    bootstrap: std::path::PathBuf,
    #[cfg(target_os = "linux")]
    selection: Option<Arc<RecoverySelection>>,
    #[cfg(target_os = "linux")]
    _profile_guard: Option<crate::instance::InstanceGuard>,
    webpages: webpages::Webpages,
    accounts: crate::providers::account_read::AccountReader,
    persistence: crate::login_persistence::LoginPersistence,
    identity_checks: crate::providers::identity::IdentityChecks,
    directory: std::path::PathBuf,
    export_directory: crate::favorite_export::FavoriteExportDirectory,
    imports: favorites::Imports,
    resources: Arc<Resources>,
    storage: Storage,
    downloads: Arc<crate::downloads::manager::Downloads>,
    streams: Mutex<Streams>,
}
type Reply = Result<(Value, Vec<u8>), AppError>;

fn dto(value: impl serde::Serialize) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(|_| AppError::contract())
}
fn require_offline(mode: Mode) -> Result<(), AppError> {
    if mode != Mode::Offline {
        return Err(AppError::new(
            "migration_pending",
            "此动作的在线读取尚未迁入；网页列表之外的能力请使用原日常版本",
        ));
    }
    Ok(())
}

fn capabilities(webpages: bool, api_reads: bool, api_votes: bool) -> Value {
    let mut value = crate::capabilities::current();
    for site in &mut value.sites {
        site.browsing = webpages || site.site == Site::Yandere;
        site.api = webpages && (site.site == Site::Yandere || api_reads);
        site.webpage = false;
        site.tags = webpages;
        site.uploader = webpages;
        site.account_read = webpages;
        site.account_write = webpages && (site.site != Site::Konachan || !api_reads || api_votes);
        site.images = webpages;
        site.query.ranking = webpages;
        site.query.random = webpages;
        site.query.dates = webpages;
    }
    value.platform = crate::platform::PlatformCapabilities {
        directory_picker: true,
        persistent_directory: true,
        secure_storage: cfg!(target_os = "linux"),
        recovery_selection: cfg!(target_os = "linux"),
        system_open: crate::platform::capabilities().system_open,
    };
    let mut value = json!(value);
    value["offlineOnly"] = json!(!webpages);
    value
}

fn token(value: &str) -> Result<(), AppError> {
    if value.is_empty()
        || value.len() > 160
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'~'))
    {
        return Err(AppError::new("invalid_input", "无效资源标识"));
    }
    Ok(())
}
impl Worker {
    #[cfg(target_os = "linux")]
    async fn selection_work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&RecoverySelection) -> Result<T, AppError> + Send + 'static,
    ) -> Result<T, AppError> {
        let permit = SELECTION_SLOTS.try_acquire().map_err(|_| {
            AppError::new("recovery_selection_busy", "恢复选择仍在核验，请稍后再试")
        })?;
        let selection = self.selection.clone().ok_or_else(AppError::contract)?;
        crate::runtime::spawn_blocking(move || {
            let _permit = permit;
            work(&selection)
        })
        .await
        .map_err(|_| AppError::contract())?
    }
    fn require_download_directory(&self, value: &str) -> Result<(), AppError> {
        token(value)?;
        // 主进程完成原生选择后仍复核许可，不能绕过首次目录确认直接保存。
        if !self.downloads.directory_confirmed() {
            return Err(AppError::new(
                "download_directory_cancelled",
                "请先选择下载目录，未开始下载",
            ));
        }
        Ok(())
    }
    async fn read_detail(
        &self,
        key: crate::storage::FavoriteKey,
        rating: Rating,
    ) -> Result<crate::providers::ParsedPost, AppError> {
        if !self.webpages.enabled {
            require_offline(Mode::Live)?;
        }
        if key.site == Site::Yandere {
            return Ok(crate::providers::lookup::read(
                &self.resources.client,
                key,
                rating,
                false,
                ConnectionPreference::Api,
                self.resources.parsers.clone(),
            )
            .await?
            .post);
        }
        let body = self.webpages.read_detail(key).await?;

        let permit = self
            .resources
            .parsers
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
        crate::runtime::spawn_blocking(move || {
            let _permit = permit;
            crate::providers::lookup::parse_session_api(&body, key, rating)
        })
        .await
        .map_err(|_| AppError::contract())?
    }

    async fn dispatch(&self, command: Command) -> Reply {
        // API账号流程的Future较大；在IPC边界分配，避免每个调用方把全部分支嵌入线程栈。
        Box::pin(self.dispatch_inner(command)).await
    }

    async fn dispatch_inner(&self, command: Command) -> Reply {
        // 选择损坏时只开放既有恢复材料与审阅；不加载官网或改变业务状态。
        #[cfg(target_os = "linux")]
        if let Some(error) = self
            .selection
            .as_ref()
            .and_then(|selection| selection.startup_error.as_ref())
            && !matches!(
                command,
                Command::SelectionStatus
                    | Command::ReviewSelection { .. }
                    | Command::ConfirmSelection { .. }
                    | Command::CancelSelection { .. }
                    | Command::Capabilities
                    | Command::Build
                    | Command::Snapshots
                    | Command::OpenSnapshots
                    | Command::VerifySnapshot { .. }
                    | Command::RehearseSnapshot { .. }
                    | Command::VerifyBackup { .. }
                    | Command::RehearseBackup { .. }
                    | Command::RecoveryProfiles
                    | Command::CreateProfile { .. }
                    | Command::CreateDatabaseProfile { .. }
                    | Command::VerifyProfile { .. }
            )
        {
            return Err(error.clone());
        }
        // 路径只由进程的独立数据根派生；渲染器只提交原有完整清单。
        let snapshots = self.bootstrap.join("database-snapshots");
        let profiles = self.bootstrap.join("recovery-profiles");
        let app = APP_IDENTIFIER.to_owned();
        let result = match command {
            Command::ProbeSessionAccountIdentity { site, name } => {
                self.webpages.probe_account_identity(site, &name).await?;
                json!({"site":site,"identityVerified":true,"applicationLogin":false})
            }
            Command::ProbeSessionAccountNegative { site } => {
                self.webpages.probe_account_negative(site).await?;
                json!({"site":site,"credentialsRejected":true,"identityVerified":false,"applicationLogin":false})
            }
            Command::ProbeSessionApi { site, typed: true } => {
                let (count, tags, classified) = self
                    .webpages
                    .probe_typed_api(site, self.resources.parsers.clone())
                    .await?;
                json!({"site":site,"count":count,"tagCount":tags,"classifiedTags":classified,"identityVerified":false})
            }
            Command::ProbeSessionApi { site, typed: false } => json!({
                "site": site,
                "count": self.webpages.probe_api(site).await?,
                "identityVerified": false,
            }),
            Command::ProbeSessionTag { site, name } => {
                let tag = self
                    .webpages
                    .probe_tag_api(site, &name, self.resources.parsers.clone())
                    .await?;
                json!({"site":site,"matched":true,"tagType":tag.tag_type,"identityVerified":false})
            }
            Command::ProbeJpegSource { token } => {
                let post = self.resources.trusted_live_post(&token)?;
                if post.site != Site::Konachan
                    || post.content_rating != crate::core::ContentRating::Safe
                {
                    return Err(AppError::new(
                        "invalid_input",
                        "仅核验当前Safe图片的JPEG响应头",
                    ));
                }
                let image = self.resources.trusted_jpeg(&token)?;
                json!({"site":image.site,"postId":image.post_id,"url":image.request_key(),"bytes":image.bytes})
            }
            Command::ProbeSessionJpeg { token } => {
                let post = self.resources.trusted_live_post(&token)?;
                if !self.webpages.api_reads
                    || post.site != Site::Konachan
                    || post.content_rating != crate::core::ContentRating::Safe
                {
                    return Err(AppError::new(
                        "invalid_input",
                        "仅核验当前Safe JPEG会话正文",
                    ));
                }
                let image = self.resources.trusted_jpeg(&token)?;
                let body = self.resources.read_sample(&image).await?;
                self.resources.trusted_live_post(&token)?;
                let permit = self
                    .resources
                    .parsers
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| AppError::new("busy", "JPEG验证繁忙"))?;
                crate::runtime::spawn_blocking(move||{
                    let _permit=permit;
                    crate::downloads::validate_image_bytes(&body,crate::downloads::FileFormat::Jpeg,(image.width,image.height))?;
                    Ok(json!({"bytes":body.len(),"width":image.width,"height":image.height,"jpegDecoded":true,"identityVerified":false}))
                }).await.map_err(|_|AppError::contract())??
            }
            Command::ProbeSessionUploader { site, name } => {
                self.webpages
                    .probe_uploader_api(site, &name, self.resources.parsers.clone())
                    .await?;
                json!({"site":site,"matched":true,"identityVerified":false})
            }
            Command::OpenPostLink { token, target } => {
                self.resources
                    .open_post_link(&token, target, self.storage.settings().await?.rating)
                    .await?;
                Value::Null
            }
            Command::SelectionStatus => {
                #[cfg(target_os = "linux")]
                {
                    match &self.selection {
                        Some(_) => dto(self.selection_work(RecoverySelection::status).await?)?,
                        None => dto(crate::core::recovery::SelectionStatus {
                            supported: false,
                            current_profile_id: None,
                            next_profile_id: None,
                            next_known: true,
                            blocked: false,
                            pending: false,
                            selection_error: None,
                        })?,
                    }
                }
                #[cfg(not(target_os = "linux"))]
                {
                    dto(crate::core::recovery::SelectionStatus {
                        supported: false,
                        current_profile_id: None,
                        next_profile_id: None,
                        next_known: true,
                        blocked: false,
                        pending: false,
                        selection_error: None,
                    })?
                }
            }
            Command::ReviewSelection {
                profile_id,
                discard_pending,
            } => {
                #[cfg(target_os = "linux")]
                {
                    dto(self
                        .selection_work(move |selection| {
                            selection.prepare(profile_id.as_deref(), discard_pending)
                        })
                        .await?)?
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = (profile_id, discard_pending);
                    return Err(AppError::new(
                        "recovery_profile_platform",
                        "当前平台尚不支持下次启动选择",
                    ));
                }
            }
            Command::ConfirmSelection { token } => {
                #[cfg(target_os = "linux")]
                self.selection_work(move |selection| selection.confirm(&token))
                    .await?;
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = token;
                    return Err(AppError::new(
                        "recovery_profile_platform",
                        "当前平台尚不支持下次启动选择",
                    ));
                }
                Value::Null
            }
            Command::CancelSelection { token } => {
                #[cfg(target_os = "linux")]
                self.selection_work(move |selection| selection.cancel(&token))
                    .await?;
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = token;
                    return Err(AppError::new(
                        "recovery_profile_platform",
                        "当前平台尚不支持下次启动选择",
                    ));
                }
                Value::Null
            }
            Command::OpenSnapshots => {
                let permit = SNAPSHOT_OPEN_SLOT
                    .try_acquire()
                    .map_err(|_| AppError::new("snapshot_busy", "已有目录打开操作尚未结束"))?;
                crate::runtime::spawn_blocking(move || {
                    let _permit = permit;
                    crate::platform::open_local(&snapshots, crate::platform::LocalTarget::Directory)
                })
                .await
                .map_err(|_| AppError::new("snapshot_file", "快照目录未打开"))??;
                Value::Null
            }
            Command::Snapshots => dto(self.storage.snapshots(snapshots).await?)?,
            Command::CreateSnapshot => dto(self.storage.create_snapshot(snapshots).await?)?,
            Command::VerifySnapshot { expected } => {
                dto(self.storage.verify_snapshot(snapshots, expected).await?)?
            }
            Command::RehearseSnapshot { expected } => {
                dto(self.storage.rehearse_snapshot(snapshots, expected).await?)?
            }
            Command::BackupPreviews { expected } => dto(self
                .storage
                .preview_backup_authorized(snapshots, expected, self.downloads.backup_directories())
                .await?)?,
            Command::VerifyBackup { expected } => dto(self
                .storage
                .preview_backup(snapshots, expected, None)
                .await?)?,
            Command::RehearseBackup { expected } => dto(self
                .storage
                .rehearse_preview_backup(snapshots, expected)
                .await?)?,
            Command::RecoveryProfiles => {
                dto(self.storage.recovery_profiles(profiles, app, None).await?)?
            }
            Command::CreateProfile { expected } => dto(self
                .storage
                .create_recovery_profile(snapshots, profiles, expected, app)
                .await?)?,
            Command::CreateDatabaseProfile { expected } => dto(self
                .storage
                .create_database_recovery_profile(snapshots, profiles, expected, app)
                .await?)?,
            Command::VerifyProfile { expected } => dto(self
                .storage
                .verify_recovery_profile(profiles, expected, app)
                .await?)?,
            Command::AccountStatus { site } => {
                if site == Site::Yandere && self.webpages.enabled {
                    let _ = self
                        .persistence
                        .restore(&self.accounts, &self.identity_checks, site, None)
                        .await;
                } else if site == Site::Konachan && self.webpages.api_reads {
                    let _ = self
                        .persistence
                        .restore_session(&self.accounts, &self.identity_checks, None, |input| {
                            self.webpages.login_session(input, 1)
                        })
                        .await;
                }
                dto(self.accounts.status(site).await?)?
            }
            Command::HasSavedLogin { site } => json!(self.persistence.remembered(site)),
            Command::RestoreApiLogin {
                site: Site::Yandere,
                generation,
            } if self.webpages.enabled => {
                self.persistence
                    .restore(
                        &self.accounts,
                        &self.identity_checks,
                        Site::Yandere,
                        Some(generation),
                    )
                    .await?;
                dto(self.accounts.status(Site::Yandere).await?)?
            }
            Command::RestoreApiLogin {
                site: site @ Site::Konachan,
                generation,
            } if self.webpages.api_reads => {
                self.persistence
                    .restore_session(
                        &self.accounts,
                        &self.identity_checks,
                        Some(generation),
                        |input| self.webpages.login_session(input, generation),
                    )
                    .await?;
                dto(self.accounts.status(site).await?)?
            }
            Command::RestoreApiLogin { .. } => return Err(AppError::contract()),
            Command::AccountVoteAvailability { query } => dto(self
                .accounts
                .vote_availability_with_session_votes(query, self.webpages.api_votes)
                .await?)?,
            Command::ConfirmAccountVote { query, generation }
                if self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await? =>
            {
                dto(self
                    .accounts
                    .confirm_vote(&self.identity_checks, query, generation)
                    .await?)?
            }
            Command::ConfirmAccountVote { query, generation } => dto(self
                .accounts
                .confirm_webpage_vote(&self.identity_checks, query, generation, &self.webpages)
                .await?)?,
            Command::ApiAccountLogin {
                input,
                generation,
                remember,
            } if input.site() == Site::Konachan && self.webpages.api_reads => dto(self
                .persistence
                .connect_session(
                    &self.accounts,
                    &self.identity_checks,
                    input,
                    (generation, remember),
                    |input| self.webpages.login_session(input, generation),
                )
                .await?)?,
            Command::ApiAccountLogin {
                input,
                generation,
                remember,
            } => {
                if !self.webpages.enabled {
                    require_offline(Mode::Live)?;
                }
                input.validate()?;
                let site = input.site();
                dto(self
                    .persistence
                    .connect_after_cleanup(
                        &self.accounts,
                        &self.identity_checks,
                        input,
                        (generation, remember),
                        async {
                            self.webpages
                                .account(site, generation, true)
                                .await
                                .map(|_| ())
                        },
                    )
                    .await?)?
            }
            Command::AccountLogout { site, generation } => {
                let revoked = self
                    .persistence
                    .disconnect(&self.accounts, &self.identity_checks, site, generation)
                    .await;
                if revoked
                    .as_ref()
                    .is_err_and(|error| error.code == "cancelled")
                {
                    return revoked.map(|_| (Value::Null, Vec::new()));
                }
                let cleared = self.webpages.account(site, generation, true).await;
                revoked?;
                cleared?;
                Value::Null
            }
            Command::AccountCancel { site, generation } => {
                self.persistence
                    .cancel(&self.accounts, &self.identity_checks, site, generation)
                    .await?;
                Value::Null
            }
            Command::AccountMirror { query } => dto(self.accounts.page(query).await?)?,
            Command::AccountVoteScope { post_id } => {
                dto(crate::providers::account_read::vote_scope(post_id)?)?
            }
            Command::ReviewAccountVote { query, generation }
                if self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await? =>
            {
                dto(self
                    .accounts
                    .review_vote(&self.identity_checks, query, generation)
                    .await?)?
            }
            Command::ReviewAccountVote { query, generation } => dto(self
                .accounts
                .review_webpage_vote(&self.identity_checks, query, generation, &self.webpages)
                .await?)?,
            Command::CancelAccountVoteReview { query } => {
                self.accounts.cancel_vote_review(query).await?;
                Value::Null
            }
            Command::AccountSyncHistory { query } => {
                dto(self.accounts.sync_history(query).await?)?
            }
            Command::ClearAccountSyncHistory { query } => {
                dto(self.accounts.clear_sync_history(query).await?)?
            }
            Command::InspectAccountSync { query, generation }
                if self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await? =>
            {
                dto(self
                    .accounts
                    .inspect_sync(&self.identity_checks, query, generation)
                    .await?)?
            }
            Command::InspectAccountSync { query, generation } => dto(self
                .accounts
                .inspect_webpage_sync(&self.identity_checks, query, generation, &self.webpages)
                .await?)?,
            Command::AccountUnvoted { query, generation } => {
                if !self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await?
                {
                    return Err(AppError::new(
                        "api_contract_pending",
                        "此账号尚未开放未评分API核验",
                    ));
                }
                dto(self
                    .accounts
                    .probe_unvoted(&self.identity_checks, query, generation)
                    .await?)?
            }
            Command::AccountPagination { query, generation } => {
                if !self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await?
                {
                    return Err(AppError::new(
                        "api_contract_pending",
                        "此账号尚未开放收藏分页API核验",
                    ));
                }
                dto(self
                    .accounts
                    .probe_pagination(
                        &self.identity_checks,
                        query.site,
                        query.session_generation,
                        generation,
                    )
                    .await?)?
            }
            Command::AccountProbe { query, generation }
                if self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await? =>
            {
                dto(self
                    .accounts
                    .probe(&self.identity_checks, query, generation)
                    .await?)?
            }
            Command::AccountProbe { query, generation } => dto(self
                .accounts
                .probe_webpage(&self.identity_checks, query, generation, &self.webpages)
                .await?)?,
            Command::AccountVerify { query, generation }
                if self
                    .accounts
                    .uses_api_session(query.site, query.session_generation)
                    .await? =>
            {
                dto(self
                    .accounts
                    .verify(&self.identity_checks, query, generation)
                    .await?)?
            }
            Command::AccountVerify { query, generation } => dto(self
                .accounts
                .verify_webpage(&self.identity_checks, query, generation, &self.webpages)
                .await?)?,
            Command::AccountRefresh {
                site,
                session_generation,
                generation,
            } if self
                .accounts
                .uses_api_session(site, session_generation)
                .await? =>
            {
                dto(self
                    .accounts
                    .refresh(&self.identity_checks, site, session_generation, generation)
                    .await?)?
            }
            Command::AccountRefresh {
                site,
                session_generation,
                generation,
            } => dto(self
                .accounts
                .read_webpage_chunk(
                    &self.identity_checks,
                    site,
                    session_generation,
                    generation,
                    false,
                    &self.webpages,
                )
                .await?)?,
            Command::AccountContinue {
                site,
                session_generation,
                generation,
            } if self
                .accounts
                .uses_api_session(site, session_generation)
                .await? =>
            {
                dto(self
                    .accounts
                    .continue_read(&self.identity_checks, site, session_generation, generation)
                    .await?)?
            }
            Command::AccountContinue {
                site,
                session_generation,
                generation,
            } => dto(self
                .accounts
                .read_webpage_chunk(
                    &self.identity_checks,
                    site,
                    session_generation,
                    generation,
                    true,
                    &self.webpages,
                )
                .await?)?,
            Command::LoginNotice { site } => {
                json!(if site == Site::Yandere || self.webpages.api_reads {
                    self.persistence.notice(site).await
                } else {
                    "当前网页登录仅在本次应用运行期间有效；记住登录尚待安全存储与重启验证。"
                        .to_owned()
                })
            }
            Command::Suggest { mut query } if query.site == Site::Yandere => {
                if !self.webpages.enabled {
                    require_offline(query.mode)?;
                }
                query.connection = ConnectionPreference::Api;
                dto(self
                    .resources
                    .suggestions
                    .read(
                        query,
                        self.resources.client.clone(),
                        self.resources.parsers.clone(),
                    )
                    .await?)?
            }
            Command::Suggest { query } => dto(self
                .resources
                .suggestions
                .read_api(
                    query,
                    self.resources.parsers.clone(),
                    |site, prefix| async move { self.webpages.read_tags(site, &prefix).await },
                )
                .await?)?,
            Command::Uploader {
                site: Site::Yandere,
                name,
            } => {
                if !self.webpages.enabled {
                    require_offline(Mode::Live)?;
                }
                dto(
                    crate::providers::uploader::read(&self.resources.client, Site::Yandere, &name)
                        .await?,
                )?
            }
            Command::Uploader { site, name } => dto(self
                .webpages
                .uploader(site, &name, self.resources.parsers.clone())
                .await?)?,
            Command::CancelSuggestions { generation } => {
                self.resources.suggestions.cancel(generation)?;
                Value::Null
            }
            Command::Capabilities => {
                let mut value = capabilities(
                    self.webpages.enabled,
                    self.webpages.api_reads,
                    self.webpages.api_votes,
                );
                #[cfg(target_os = "linux")]
                {
                    value["platform"]["recoverySelection"] = json!(self.selection.is_some());
                }
                value
            }
            Command::ExportDirectory => dto(self
                .export_directory
                .preferences(&self.directory.join("collection-exports"))?)?,
            Command::DefaultExportDirectory => {
                self.export_directory.reset()?;
                dto(self
                    .export_directory
                    .preferences(&self.directory.join("collection-exports"))?)?
            }
            Command::PrepareExportDirectory => {
                json!({"revision": self.export_directory.begin()?, "path":
                    self.export_directory.preferences(&self.directory.join("collection-exports"))?.directory})
            }
            Command::CompleteExportDirectory { path, revision } => {
                let grant = if let Some(path) = path {
                    Some(
                        tokio::task::spawn_blocking(move || {
                            crate::platform::files::DirectoryGrant::open(&path)
                        })
                        .await
                        .map_err(|_| AppError::contract())?
                        .map_err(|_| {
                            AppError::new("export_directory_changed", "导出目录不可用，请重新选择")
                        })?,
                    )
                } else {
                    None
                };
                self.export_directory.finish(revision, grant)?;
                dto(self
                    .export_directory
                    .preferences(&self.directory.join("collection-exports"))?)?
            }
            Command::Export => dto(match self.export_directory.grant() {
                Some(grant) => self.storage.export_favorites_approved(grant).await?,
                None => {
                    self.storage
                        .export_favorites(self.directory.join("collection-exports"))
                        .await?
                }
            })?,
            Command::BeginImport => dto(self.imports.begin()?)?,
            Command::AppendImport { transfer, chunk } => {
                self.imports.append(transfer, &chunk)?;
                Value::Null
            }
            Command::ReviewImport { transfer } => dto(self
                .storage
                .preview_import(self.imports.take(transfer)?)
                .await?)?,
            Command::CommitImport { transfer, expected } => dto(self
                .storage
                .import_favorites(self.imports.take(transfer)?, expected)
                .await?)?,
            Command::CancelImport { transfer } => {
                self.imports.cancel(transfer);
                Value::Null
            }
            Command::Settings => serde_json::to_value(self.storage.settings().await?)
                .map_err(|_| AppError::contract())?,
            Command::CacheStatus => json!({"persistent":self.resources.disk_cache_ready().await?}),
            Command::Build => dto(crate::build_identity::running_build().await?)?,
            Command::SaveRating { rating } => dto(self.storage.save_rating(rating).await?)?,
            Command::SaveDisplay { display } => dto(self.storage.save_display(display).await?)?,
            Command::SaveCache { limit_gib } => {
                let _change = self.resources.cache_configuration.lock().await;
                let saved = self.storage.save_cache_limit(limit_gib).await?;
                self.resources
                    .set_cache_limit_gib(saved.cache_limit_gib)
                    .await?;
                dto(saved)?
            }
            Command::ClearCache => {
                self.resources.clear_preview_cache().await?;
                self.streams
                    .lock()
                    .map_err(|_| AppError::contract())?
                    .entries
                    .clear();
                Value::Null
            }
            Command::SaveSearch { spec, generation } => {
                self.storage.save_search_versioned(spec, generation).await?;
                Value::Null
            }
            Command::SavedSearches => dto(self.storage.saved_searches().await?)?,
            Command::ChangeSearch { action } => {
                dto(self.storage.change_saved_search(action).await?)?
            }
            Command::Checkpoint { tokens, keep } => {
                dto(self.resources.checkpoint_navigation(tokens, &keep)?)?
            }
            Command::Restore {
                id,
                generation,
                preserve,
            } => {
                if !(1..=9_007_199_254_740_991).contains(&generation) {
                    return Err(AppError::cancelled());
                }
                dto(self
                    .resources
                    .restore_navigation(id, generation, preserve)?)?
            }
            Command::CancelAll => {
                self.resources.cancel();
                self.streams
                    .lock()
                    .map_err(|_| AppError::contract())?
                    .entries
                    .clear();
                Value::Null
            }
            Command::IsFavorite { key } => dto(self.storage.is_favorite(key).await?)?,
            Command::AddFavorite { token } => dto(self
                .storage
                .add_favorite(self.resources.trusted_post(&token)?)
                .await?)?,
            Command::RemoveFavorite { key } => dto(self.storage.remove_favorite(key).await?)?,
            Command::RemoveFavorites { batch } => {
                dto(self.storage.remove_favorites(batch).await?)?
            }
            Command::Favorites { query } => dto(self.storage.local_favorites(query).await?)?,
            Command::BeginFavorites { query } => {
                dto(crate::read_favorite_previews(query, &self.resources, &self.storage).await?)?
            }
            Command::BeginAccountPreviews { query } => dto(crate::read_account_previews(
                query,
                &self.accounts,
                &self.resources,
                &self.storage,
            )
            .await?)?,
            Command::FavoritePreview {
                session,
                key,
                mode,
                connection,
            } => {
                if mode == Mode::Live {
                    if key.site != Site::Yandere
                        && !self.webpages.api_reads
                        && connection == ConnectionPreference::Api
                    {
                        return Err(AppError::new(
                            "webpage_only",
                            "此入口只使用同站Electron网页，不使用业务API",
                        ));
                    }
                    dto(self
                        .resources
                        .load_favorite_preview_with(&session, key, false, &self.storage, |rating| {
                            self.read_detail(key, rating)
                        })
                        .await?)?
                } else {
                    dto(self
                        .resources
                        .load_favorite_preview(&session, key, mode, connection, &self.storage)
                        .await?)?
                }
            }
            Command::CancelFavorites { session } => {
                self.resources.cancel_favorite_previews(&session);
                Value::Null
            }
            Command::Reopen {
                key,
                mode,
                connection,
                generation,
            } => {
                if mode == Mode::Live {
                    if key.site != Site::Yandere
                        && !self.webpages.api_reads
                        && connection == Some(ConnectionPreference::Api)
                    {
                        return Err(AppError::new(
                            "webpage_only",
                            "此入口只使用同站Electron网页，不使用业务API",
                        ));
                    }
                    let reopened = crate::read_saved_post_using(
                        key,
                        mode,
                        generation,
                        &self.resources,
                        &self.storage,
                        |key, rating, _offline| async move {
                            let post = self.read_detail(key, rating).await?;
                            Ok(crate::providers::lookup::LookupPost {
                                post,
                                connection: if key.site == Site::Yandere || self.webpages.api_reads
                                {
                                    ConnectionPath::Api
                                } else {
                                    ConnectionPath::Webpage
                                },
                                fallback_reason: None,
                            })
                        },
                    )
                    .await?;
                    dto(reopened)?
                } else {
                    dto(crate::read_saved_post(
                        key,
                        mode,
                        connection,
                        generation,
                        &self.resources,
                        &self.storage,
                    )
                    .await?)?
                }
            }
            Command::ReleaseSaved { token } => {
                self.resources.release_saved_post(&token)?;
                Value::Null
            }
            Command::CancelSaved { generation } => {
                self.resources.cancel_saved_request(generation)?;
                Value::Null
            }
            Command::RecordView { token } => {
                self.storage
                    .record_view(self.resources.trusted_post(&token)?)
                    .await?;
                Value::Null
            }
            Command::Views { query } => dto(self.storage.view_history(query).await?)?,
            Command::ClearViews => {
                self.storage.clear_view_history().await?;
                Value::Null
            }
            Command::Searches { query } => dto(self.storage.search_history(query).await?)?,
            Command::ClearSearches => {
                self.storage.clear_search_history().await?;
                Value::Null
            }
            Command::DownloadPreference => dto(self.storage.download_preference().await?)?,
            Command::PrepareDownloadDirectory { force } => {
                json!({"revision": if force || !self.downloads.directory_confirmed() {
                    Some(self.downloads.begin_directory_selection())
                } else { None }, "path": self.downloads.directory()?})
            }
            Command::CompleteDownloadDirectory { path, revision } => {
                if !path.is_absolute()
                    || path.as_os_str().len() > 4096
                    || !(1..=9_007_199_254_740_991).contains(&revision)
                {
                    return Err(AppError::new("invalid_input", "下载目录选择无效"));
                }
                dto(self
                    .downloads
                    .complete_directory_selection(path, revision)
                    .await?)?
            }
            Command::DownloadDirectory => dto(self.downloads.directory()?)?,
            Command::OpenDownloadDirectory => {
                self.downloads.open_directory().await?;
                Value::Null
            }
            Command::OpenDownloadFile { task_id } => {
                crate::downloads::validate_ipc_task_id(task_id.0)?;
                self.downloads.open_file(task_id.0).await?;
                Value::Null
            }
            Command::DownloadDirectoryPreferences => {
                dto(self.downloads.directory_preferences().await?)?
            }
            Command::DefaultDownloadDirectory => {
                dto(self.downloads.use_default_directory().await?)?
            }
            Command::RememberDownloadDirectory { remember } => {
                dto(self.downloads.remember_directory(remember).await?)?
            }
            Command::SavePreview { token } => {
                self.require_download_directory(&token)?;
                dto(self.downloads.start(self.resources.clone(), token).await?)?
            }
            Command::SaveSample { token } => {
                self.require_download_directory(&token)?;
                dto(self
                    .downloads
                    .start_sample(self.resources.clone(), token)
                    .await?)?
            }
            Command::SaveJpeg { token } => {
                self.require_download_directory(&token)?;
                dto(self
                    .downloads
                    .start_jpeg(self.resources.clone(), token)
                    .await?)?
            }
            Command::SaveOriginal { token } => {
                self.require_download_directory(&token)?;
                dto(self
                    .downloads
                    .start_original(self.resources.clone(), token)
                    .await?)?
            }
            Command::DownloadTasks { before } => {
                let before = before.map(|id| id.0);
                if let Some(id) = before {
                    crate::downloads::validate_ipc_task_id(id)?;
                }
                dto(self.downloads.page(before).await?)?
            }
            Command::DownloadActivity => dto(self.downloads.activity())?,
            Command::DownloadRecovery => dto(self.downloads.recovery_status())?,
            Command::VerifyDownload { task_id } => {
                crate::downloads::validate_ipc_task_id(task_id.0)?;
                dto(self.downloads.verify(task_id.0).await?)?
            }
            Command::CancelDownload { task_id } => {
                crate::downloads::validate_ipc_task_id(task_id.0)?;
                self.downloads.cancel(task_id.0).await?;
                Value::Null
            }
            Command::RetryDownload { task_id, token } => {
                crate::downloads::validate_ipc_task_id(task_id.0)?;
                dto(self
                    .downloads
                    .retry(self.resources.clone(), task_id.0, token)
                    .await?)?
            }
            Command::ReviewDownloads { before } => {
                let before = before.map(|id| id.0);
                if let Some(id) = before {
                    crate::downloads::validate_ipc_task_id(id)?;
                }
                dto(self.downloads.review_history(before).await?)?
            }
            Command::ClearDownloads { review_id } => {
                dto(self.downloads.clear_history(&review_id).await?)?
            }
            Command::CancelDownloadReview { review_id } => {
                self.downloads.cancel_history_review(&review_id)?;
                Value::Null
            }
            Command::SaveDownloadPreference { variant } => {
                dto(self.storage.save_download_preference(variant).await?)?
            }
            Command::List {
                spec,
                generation,
                mode,
                connection,
                retain_tokens,
            } => {
                let mode = mode.unwrap_or(Mode::Offline);
                if mode == Mode::Live && !self.webpages.enabled {
                    require_offline(mode)?;
                }
                if mode == Mode::Live
                    && spec.site != Site::Yandere
                    && !self.webpages.api_reads
                    && connection == Some(ConnectionPreference::Api)
                {
                    return Err(AppError::new(
                        "webpage_only",
                        "此入口只使用同站Electron网页，不使用业务API",
                    ));
                }
                if !(1..=9_007_199_254_740_991).contains(&generation) {
                    return Err(AppError::new("invalid_input", "列表请求代次无效"));
                }
                let spec = if mode == Mode::Live {
                    crate::providers::live_spec(&spec)?
                } else {
                    spec
                };
                // 列表生命周期与资源登记保持共用，只替换实时元数据读取。
                let page = crate::read_list_posts_using(
                    spec,
                    mode,
                    generation,
                    retain_tokens,
                    &self.resources,
                    |spec| async move {
                        if spec.site == Site::Yandere {
                            return crate::providers::fetch_list(
                                &self.resources.client,
                                &spec,
                                ConnectionPreference::Api,
                                self.resources.parsers.clone(),
                            )
                            .await;
                        }
                        let body = self.webpages.read(&spec).await?;
                        crate::providers::parse_session_api_body(
                            body,
                            spec,
                            self.resources.parsers.clone(),
                        )
                        .await
                    },
                )
                .await?;
                dto(page)?
            }
            Command::Cancel { generation } => {
                self.resources.cancel_list_request(generation)?;
                Value::Null
            }
            Command::Acquire {
                token: value,
                priority,
            } => {
                token(&value)?;
                json!(
                    self.resources
                        .acquire_preview_with_priority(&value, priority.unwrap_or_default())?
                )
            }
            Command::AcquireSample {
                token: value,
                priority,
            } => {
                token(&value)?;
                dto(match priority {
                    Some(priority) => self.resources.acquire_viewer_with_priority(
                        &value,
                        crate::resources::ViewerVariant::Sample,
                        priority,
                    )?,
                    None => self.resources.acquire_viewer_sample(&value)?,
                })?
            }
            Command::AcquireImage {
                token: value,
                variant,
                priority,
            } => {
                token(&value)?;
                dto(match priority {
                    Some(priority) => self
                        .resources
                        .acquire_viewer_with_priority(&value, variant, priority)?,
                    None => self.resources.acquire_viewer_image(&value, variant)?,
                })?
            }
            Command::Release { resource } => {
                token(&resource)?;
                self.resources.release_preview(&resource);
                self.streams
                    .lock()
                    .map_err(|_| AppError::contract())?
                    .entries
                    .retain(|_, entry| entry.as_ref().is_none_or(|s| s.resource != resource));
                Value::Null
            }
            Command::Failure { resource } => {
                token(&resource)?;
                json!(self.resources.preview_failure(&resource)?)
            }
            Command::Priority {
                resource,
                priority,
                revision,
            } => {
                token(&resource)?;
                self.resources
                    .set_preview_priority(&resource, priority, revision)?;
                Value::Null
            }
            Command::Open { resource } => {
                token(&resource)?;
                let id = {
                    let mut streams = self.streams.lock().map_err(|_| AppError::contract())?;
                    // 优先清理已被换代/取消作废的旧流，避免僵尸流占满 MAX_STREAMS 导致永久 busy。
                    streams.entries.retain(|_, entry| {
                        entry
                            .as_ref()
                            .is_none_or(|stream| self.resources.lease_active(&stream.resource))
                    });
                    if streams.entries.len() >= MAX_STREAMS {
                        return Err(AppError::new("busy", "图片流繁忙，请稍后重试"));
                    }
                    streams.next += 1;
                    let id = streams.next;
                    streams.entries.insert(id, None);
                    id
                };
                let mut reservation = StreamReservation {
                    streams: &self.streams,
                    id,
                    active: true,
                };
                let read = self.resources.read(&resource).await;
                let mut streams = self.streams.lock().map_err(|_| AppError::contract())?;
                // 释放可能发生在读取结束和登记流之间。
                if !self.resources.lease_active(&resource) {
                    streams.entries.remove(&id);
                    return Err(read.err().unwrap_or_else(AppError::cancelled));
                }
                match read {
                    Ok((body, mime)) if body.len() <= crate::core::image_policy::ORIGINAL_BYTES => {
                        let size = body.len();
                        streams.entries.insert(
                            id,
                            Some(Stream {
                                body,
                                offset: 0,
                                resource,
                            }),
                        );
                        reservation.active = false;
                        json!({"stream": id, "mime": mime, "size": size})
                    }
                    other => {
                        streams.entries.remove(&id);
                        return Err(other.err().unwrap_or_else(AppError::contract));
                    }
                }
            }
            Command::Read { stream } => {
                let mut streams = self.streams.lock().map_err(|_| AppError::contract())?;
                let entry = streams
                    .entries
                    .get_mut(&stream)
                    .and_then(Option::as_mut)
                    .ok_or_else(AppError::cancelled)?;
                if !self.resources.lease_active(&entry.resource) {
                    streams.entries.remove(&stream);
                    return Err(AppError::cancelled());
                }
                let end = (entry.offset + CHUNK).min(entry.body.len());
                let body = entry.body[entry.offset..end].to_vec();
                entry.offset = end;
                let done = end == entry.body.len();
                if done {
                    streams.entries.remove(&stream);
                }
                return Ok((json!({"done": done}), body));
            }
            Command::Close { stream } => {
                self.streams
                    .lock()
                    .map_err(|_| AppError::contract())?
                    .entries
                    .remove(&stream);
                Value::Null
            }
        };
        Ok((result, Vec::new()))
    }
}
fn reply_parts(id: u64, result: Reply) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
    let (header, body) = match result {
        Ok((result, body)) => (
            json!({"v": 1, "id": id, "result": result, "bodyBytes": body.len()}),
            body,
        ),
        Err(error) => (
            json!({"v": 1, "id": id, "error": error, "bodyBytes": 0}),
            Vec::new(),
        ),
    };
    let header = serde_json::to_vec(&header)?;
    if header.len() > 1024 * 1024 || body.len() > CHUNK {
        let error = AppError::new(
            "response_too_large",
            "业务回执超过传输上限，请缩小当前读取范围",
        );
        return Ok((
            serde_json::to_vec(&json!({"v":1,"id":id,"error":error,"bodyBytes":0}))?,
            Vec::new(),
        ));
    }
    Ok((header, body))
}
fn write_frame_to(output: &mut impl Write, header: &[u8], body: &[u8]) -> std::io::Result<()> {
    output.write_all(&(header.len() as u32).to_be_bytes())?;
    output.write_all(header)?;
    output.write_all(body)?;
    output.flush()
}

const MAX_OUTBOUND_REPLIES: usize = 128;
const MAX_OUTBOUND_EVENTS: usize = 32;
const MAX_OUTBOUND_CANCELS: usize = 64;

struct PendingReply {
    header: Vec<u8>,
    body: Vec<u8>,
    exit_after: bool,
}

#[derive(Default)]
struct OutboundQueue {
    cancels: std::collections::VecDeque<webpages::Event>,
    events: std::collections::VecDeque<webpages::Event>,
    replies: std::collections::VecDeque<PendingReply>,
    eof: bool,
    closed: bool,
}

enum OutboundItem {
    Event(webpages::Event),
    Reply(PendingReply),
}

/// 单一专属 `stdout` 写线程的并发安全发送句柄：
/// - `stdin` 主循环与 Tokio 任务只入队不直接写 `stdout`，消除双向管道死锁与锁争用；
/// - `api_cancel` / `webpage_cancel` / `jpeg_cancel` 走独立优先队列，避免在 `Drop` 中触发进程退出或静默丢弃。
#[derive(Clone)]
struct Outbound {
    inner: Arc<(Mutex<OutboundQueue>, std::sync::Condvar)>,
}

impl Outbound {
    fn start() -> std::io::Result<(Self, std::thread::JoinHandle<()>)> {
        Self::start_with_writer(|| Box::new(std::io::stdout().lock()) as Box<dyn Write>)
    }

    fn start_with_writer<F>(make_writer: F) -> std::io::Result<(Self, std::thread::JoinHandle<()>)>
    where
        F: FnOnce() -> Box<dyn Write> + Send + 'static,
    {
        let inner = Arc::new((
            Mutex::new(OutboundQueue::default()),
            std::sync::Condvar::new(),
        ));
        let worker_inner = inner.clone();
        let handle = std::thread::Builder::new()
            .name("stdout-writer".into())
            .spawn(move || {
                let mut output = make_writer();
                let (lock, condvar) = &*worker_inner;
                loop {
                    let item = {
                        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
                        loop {
                            if let Some(event) = queue.cancels.pop_front() {
                                condvar.notify_all();
                                break Some(OutboundItem::Event(event));
                            }
                            if let Some(event) = queue.events.pop_front() {
                                condvar.notify_all();
                                break Some(OutboundItem::Event(event));
                            }
                            if let Some(reply) = queue.replies.pop_front() {
                                condvar.notify_all();
                                break Some(OutboundItem::Reply(reply));
                            }
                            if queue.eof || queue.closed {
                                break None;
                            }
                            queue = condvar.wait(queue).unwrap_or_else(|p| p.into_inner());
                        }
                    };
                    let Some(item) = item else {
                        break;
                    };
                    let (write_result, exit_after) = match item {
                        OutboundItem::Event(event) => {
                            let mut header = json!({
                                "v": 1,
                                "id": 0,
                                "event": event.name,
                                "request": event.request,
                                "bodyBytes": 0
                            });
                            if let Some(bytes) = event.jpeg_bytes {
                                header["request"]["bytes"] = json!(bytes);
                            }
                            let body = event.login_body.unwrap_or_default();
                            header["bodyBytes"] = json!(body.len());
                            let encoded = serde_json::to_vec(&header).expect("网页有限事件");
                            let result = write_frame_to(&mut output, &encoded, &body);
                            drop(body);
                            (result, false)
                        }
                        OutboundItem::Reply(PendingReply {
                            header,
                            body,
                            exit_after,
                        }) => (write_frame_to(&mut output, &header, &body), exit_after),
                    };
                    if write_result.is_err() {
                        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
                        queue.closed = true;
                        condvar.notify_all();
                        drop(queue);
                        if cfg!(not(test)) {
                            std::process::exit(1);
                        }
                        break;
                    }
                    if exit_after && cfg!(not(test)) {
                        std::process::exit(1);
                    }
                }
            })?;
        Ok((Self { inner }, handle))
    }

    fn try_push_reply(&self, reply: PendingReply) -> Result<(), Option<PendingReply>> {
        let (lock, condvar) = &*self.inner;
        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
        if queue.closed || queue.eof {
            return Err(None);
        }
        if queue.replies.len() >= MAX_OUTBOUND_REPLIES {
            return Err(Some(reply));
        }
        queue.replies.push_back(reply);
        condvar.notify_one();
        Ok(())
    }

    fn push_reply_blocking(&self, reply: PendingReply) -> std::io::Result<()> {
        let (lock, condvar) = &*self.inner;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
        while queue.replies.len() >= MAX_OUTBOUND_REPLIES && !queue.closed && !queue.eof {
            let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "输出管道背压超时",
                ));
            };
            let (next, _) = condvar
                .wait_timeout(queue, remaining)
                .unwrap_or_else(|p| p.into_inner());
            queue = next;
        }
        if queue.closed || queue.eof {
            return Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "输出管道已关闭",
            ));
        }
        queue.replies.push_back(reply);
        condvar.notify_one();
        Ok(())
    }

    fn send_reply_sync(&self, id: u64, result: Reply, exit_after: bool) -> std::io::Result<()> {
        let (header, body) = reply_parts(id, result)?;
        match self.try_push_reply(PendingReply {
            header,
            body,
            exit_after,
        }) {
            Ok(()) => Ok(()),
            Err(Some(reply)) => self.push_reply_blocking(reply),
            Err(None) => Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "输出管道已关闭",
            )),
        }
    }

    async fn send_reply_async(
        &self,
        id: u64,
        result: Reply,
        exit_after: bool,
    ) -> std::io::Result<()> {
        let (header, body) = reply_parts(id, result)?;
        match self.try_push_reply(PendingReply {
            header,
            body,
            exit_after,
        }) {
            Ok(()) => Ok(()),
            Err(Some(reply)) => {
                let outbound = self.clone();
                crate::runtime::spawn_blocking(move || outbound.push_reply_blocking(reply))
                    .await
                    .map_err(|_| std::io::Error::other("输出排队异常"))?
            }
            Err(None) => Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "输出管道已关闭",
            )),
        }
    }

    fn send_event(&self, event: webpages::Event) -> Result<(), AppError> {
        let (lock, condvar) = &*self.inner;
        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
        if queue.closed || queue.eof || queue.events.len() >= MAX_OUTBOUND_EVENTS {
            return Err(AppError::new("busy", "通信队列繁忙"));
        }
        queue.events.push_back(event);
        condvar.notify_one();
        Ok(())
    }

    fn send_cancel(&self, event: webpages::Event) -> bool {
        let (lock, condvar) = &*self.inner;
        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
        if queue.closed || queue.eof || queue.cancels.len() >= MAX_OUTBOUND_CANCELS {
            return false;
        }
        queue.cancels.push_back(event);
        condvar.notify_one();
        true
    }

    fn finish(&self) {
        let (lock, condvar) = &*self.inner;
        let mut queue = lock.lock().unwrap_or_else(|p| p.into_inner());
        queue.eof = true;
        condvar.notify_all();
    }
}
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().len() != 1 {
        return Err("业务进程不接受命令行参数".into());
    }
    #[cfg(target_os = "linux")]
    {
        let parent = unsafe { libc::getppid() };
        // 私有管道 EOF 负责正常退出；父进程被强杀时不留下写库进程。
        if parent <= 1
            || unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) } != 0
            || unsafe { libc::getppid() } != parent
        {
            return Err("无法绑定父进程生命周期".into());
        }
    }
    let root = std::env::var_os("ANIMEWALLPAPER_DESKTOP_DATA")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("缺少独立数据目录")?;
    #[cfg(target_os = "linux")]
    let independent = std::env::var("ANIMEWALLPAPER_DESKTOP_RECOVERY")
        .ok()
        .map(|raw| -> Result<_, Box<dyn std::error::Error>> {
            if raw.len() > 16 * 1024 {
                return Err("恢复清单过长".into());
            }
            let expected = serde_json::from_str(&raw)?;
            crate::storage::snapshots::profiles::selection::open_independent(
                &root,
                &expected,
                APP_IDENTIFIER,
            )
            .map_err(|error| std::io::Error::other(error.message).into())
        })
        .transpose()?;
    #[cfg(target_os = "linux")]
    let selection = if independent.is_none() {
        Some(Arc::new(
            RecoverySelection::start(&root, APP_IDENTIFIER, root.join("preview-cache"))
                .map_err(|error| std::io::Error::other(error.message))?,
        ))
    } else {
        None
    };
    #[cfg(not(target_os = "linux"))]
    let _guard = crate::instance::InstanceGuard::acquire(&root)?;
    #[cfg(target_os = "linux")]
    let routes = independent.as_ref().map(|(routes, _)| routes).or_else(|| {
        selection
            .as_ref()
            .and_then(|selection| selection.routes.as_ref())
    });
    #[cfg(target_os = "linux")]
    let directory = routes
        .map(|routes| routes.data.clone())
        .unwrap_or_else(|| selection.as_ref().expect("普通启动").bootstrap().to_owned());
    #[cfg(not(target_os = "linux"))]
    let directory = root.clone();
    #[cfg(target_os = "linux")]
    let storage = match selection
        .as_ref()
        .and_then(|selection| selection.startup_error.as_ref())
    {
        Some(error) => Storage::start_unavailable(error.clone()),
        None => Storage::start(directory.clone()),
    }
    .map_err(|error| std::io::Error::other(error.message))?;
    #[cfg(not(target_os = "linux"))]
    let storage =
        Storage::start(directory.clone()).map_err(|error| std::io::Error::other(error.message))?;
    let settings = crate::runtime::block_on(storage.settings());
    let resources = Arc::new(Resources::new()?);
    // 复用原缓存线程与配额；恢复选择无效或业务库不可读时不创建缓存。
    if let Ok(settings) = &settings {
        #[cfg(target_os = "linux")]
        let cache = routes.map(|routes| routes.cache.clone());
        #[cfg(not(target_os = "linux"))]
        let cache = Some(root.join("preview-cache"));
        if cache.is_some_and(|cache| {
            resources
                .enable_disk_cache(cache, settings.cache_limit_gib)
                .is_err()
        }) {
            eprintln!("无法启动图片磁盘缓存线程；继续使用内存缓存");
        }
    }
    let (outbound, writer_handle) = Outbound::start()?;
    let downloads = Arc::new(crate::downloads::manager::Downloads::new(
        storage.clone(),
        directory.join("saved-previews"),
    ));
    if settings.is_ok() {
        crate::runtime::block_on(downloads.restore_directory());
        downloads.start_recovery();
    }
    let webpages = webpages::Webpages::new(
        std::env::var("ANIMEWALLPAPER_DESKTOP_WEBPAGES").as_deref() == Ok("1"),
        outbound.clone(),
    )
    .with_api_reads(std::env::var("ANIMEWALLPAPER_DESKTOP_SESSION_API").as_deref() == Ok("1"))
    .with_api_votes(if cfg!(feature = "account-write") {
        std::env::var("ANIMEWALLPAPER_K_API_WRITE_TRIAL").as_deref() == Ok("1")
    } else {
        std::env::var("ANIMEWALLPAPER_K_API_WRITE").as_deref() == Ok("1")
    });
    if webpages.api_reads {
        resources.set_jpeg_transport(webpages.jpeg.clone());
    }
    let worker = Arc::new(Worker {
        #[cfg(target_os = "linux")]
        bootstrap: selection
            .as_ref()
            .map(|selection| selection.bootstrap().to_owned())
            .unwrap_or_else(|| directory.clone()),
        #[cfg(not(target_os = "linux"))]
        bootstrap: root,
        #[cfg(target_os = "linux")]
        selection,
        #[cfg(target_os = "linux")]
        _profile_guard: independent.map(|(_, guard)| guard),
        webpages,
        accounts: crate::providers::account_read::AccountReader::new(storage.clone()),
        identity_checks: crate::providers::identity::IdentityChecks::new()
            .map_err(|_| std::io::Error::other("identity_initialization_failed"))?,
        persistence: crate::login_persistence::LoginPersistence::electron(directory.clone()),
        directory,
        export_directory: crate::favorite_export::FavoriteExportDirectory::default(),
        imports: favorites::Imports::default(),
        storage,
        downloads,
        resources,
        streams: Mutex::new(Streams {
            next: 0,
            entries: HashMap::new(),
        }),
    });
    let slots = Arc::new(tokio::sync::Semaphore::new(16));
    let control_slots = Arc::new(tokio::sync::Semaphore::new(16));
    let mut input = std::io::stdin().lock();
    let mut last_id = 0;
    loop {
        let mut line = zeroize::Zeroizing::new(Vec::new());
        let size = input
            .by_ref()
            .take(webpages::MAX_REPLY + 1)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        if size as u64 > webpages::MAX_REPLY || line.last() != Some(&b'\n') {
            return Err("请求超过边界或未完整结束".into());
        }
        let request: Request = serde_json::from_slice(&line)?;
        zeroize::Zeroize::zeroize(&mut *line);
        if !matches!(request.command.as_str(), "webpage_result" | "api_result")
            && size as u64 > MAX_REQUEST
        {
            return Err("请求超过边界".into());
        }
        if request.v != 1 || request.id <= last_id || request.id > 9_007_199_254_740_991 {
            return Err("协议版本或请求标识无效".into());
        }
        last_id = request.id;
        if request.command == "jpeg_chunk" {
            let chunk: jpeg::Chunk = serde_json::from_value(request.args.ok_or("JPEG回复缺失")?)?;
            if chunk.body_bytes > jpeg::CHUNK_BYTES {
                return Err("JPEG块超过边界".into());
            }
            let mut body = vec![0; chunk.body_bytes];
            input.read_exact(&mut body)?;
            worker
                .webpages
                .jpeg
                .resolve(chunk, body)
                .map_err(|_| "JPEG回复范围无效")?;
            continue;
        }
        if request.command == "api_result" {
            let response: webpages::ApiResponse =
                serde_json::from_value(request.args.ok_or("API回复缺失")?)?;
            worker
                .webpages
                .resolve_api(response)
                .map_err(|_| "API回复范围无效")?;
            continue;
        }
        if request.command == "webpage_result" {
            let response: webpages::Response =
                serde_json::from_value(request.args.ok_or("网页回复缺失")?)?;
            worker
                .webpages
                .resolve(response)
                .map_err(|_| "网页回复范围无效")?;
            continue;
        }
        let timeout = command_timeout(&request.command, request.args.as_ref());
        let mut operation = json!({"command": request.command});
        if let Some(args) = request.args {
            operation["args"] = args;
        }
        let command: Command = serde_json::from_value(operation)?;
        // 释放只更新内存中的租约与流，业务槽位用满也必须执行；通过异步出站队列写出，避免阻塞 stdin 读循环。
        if matches!(command, Command::Release { .. }) {
            outbound.send_reply_sync(
                request.id,
                crate::runtime::block_on(worker.dispatch(command)),
                false,
            )?;
            continue;
        }
        // 取消、关闭与优先级调整使用独立控制槽，防止慢业务占满 16 槽后出现“无法取消”的优先级反转。
        let control = matches!(
            command,
            Command::CancelAll
                | Command::Cancel { .. }
                | Command::CancelSaved { .. }
                | Command::CancelFavorites { .. }
                | Command::CancelSuggestions { .. }
                | Command::Close { .. }
                | Command::ReleaseSaved { .. }
                | Command::Priority { .. }
                | Command::CancelDownload { .. }
                | Command::AccountCancel { .. }
                | Command::CancelAccountVoteReview { .. }
        );
        let pool = if control { &control_slots } else { &slots };
        let permit = match pool.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                outbound.send_reply_sync(
                    request.id,
                    Err(AppError::new("busy", "业务请求繁忙")),
                    false,
                )?;
                continue;
            }
        };
        let worker = worker.clone();
        let outbound = outbound.clone();
        crate::runtime::spawn(async move {
            let _permit = permit;
            // 内层独立 spawn 捕获意外 panic，立即经专属写线程回传错误帧后再退出，而非让宿主 IPC 静默挂起。
            let dispatched = crate::runtime::spawn(async move {
                tokio::time::timeout(
                    std::time::Duration::from_secs(timeout),
                    worker.dispatch(command),
                )
                .await
                .unwrap_or_else(|_| Err(AppError::new("timeout", "业务请求超时")))
            })
            .await;
            let panicked = dispatched.is_err();
            let result = dispatched
                .unwrap_or_else(|_| Err(AppError::new("internal", "桌面业务处理异常，请稍后重试")));
            if outbound
                .send_reply_async(request.id, result, panicked)
                .await
                .is_err()
            {
                std::process::exit(1);
            }
        });
    }
    worker.resources.cancel();
    // 停止接单、撤销图片许可并有界排空本地操作；未提交事务由SQLite回滚。
    // 已提交但丢失回执的操作不得因进程重启自动重放。
    crate::runtime::block_on(async {
        let _ =
            tokio::time::timeout(std::time::Duration::from_secs(2), slots.acquire_many(16)).await;
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            control_slots.acquire_many(16),
        )
        .await;
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            worker.downloads.shutdown(),
        )
        .await;
    });
    outbound.finish();
    let _ = writer_handle.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_webpage_actions_keep_the_interactive_budget_and_local_actions_stay_bounded() {
        for command in [
            "probe_account_post",
            "verify_account_mirror",
            "inspect_account_sync",
            "review_account_vote",
            "confirm_account_vote",
        ] {
            assert_eq!(command_timeout(command, None), 315);
        }
        assert_eq!(
            command_timeout("load_favorite_preview", Some(&json!({"mode":"live"}))),
            315
        );
        assert_eq!(
            command_timeout("load_favorite_preview", Some(&json!({"mode":"offline"}))),
            30
        );
        assert_eq!(command_timeout("get_settings", None), 30);
        assert_eq!(command_timeout("open_preview", None), 60);
    }
    #[tokio::test]
    async fn both_site_viewer_streams_reuse_validated_cache_and_revoke_without_json_bodies() {
        use md5::Digest;
        let root = std::env::temp_dir().join(format!(
            "desktop-viewer-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let (events, _incoming) = std::sync::mpsc::sync_channel(8);
        let storage = Storage::start(root.clone()).unwrap();
        let worker = Worker {
            bootstrap: root.clone(),
            #[cfg(target_os = "linux")]
            selection: None,
            #[cfg(target_os = "linux")]
            _profile_guard: None,
            webpages: webpages::Webpages::new(false, events),
            accounts: crate::providers::account_read::AccountReader::new(storage.clone()),
            identity_checks: crate::providers::identity::IdentityChecks::new().unwrap(),
            persistence: crate::login_persistence::LoginPersistence::electron(root.clone()),
            directory: root.clone(),
            export_directory: crate::favorite_export::FavoriteExportDirectory::default(),
            imports: favorites::Imports::default(),
            storage: storage.clone(),
            downloads: Arc::new(crate::downloads::manager::Downloads::new(
                storage,
                root.join("saved-previews"),
            )),
            resources: Arc::new(Resources::new().unwrap()),
            streams: Mutex::new(Streams {
                next: 0,
                entries: HashMap::new(),
            }),
        };
        worker.resources.begin(1).unwrap();
        let mut encoded = std::io::Cursor::new(Vec::new());
        ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
            .write_to(&mut encoded, ::image::ImageFormat::Jpeg)
            .unwrap();
        // 有效JPEG注释段使正文超过原预览上限，验证高清仍按64KiB分块。
        let mut body = vec![0xff, 0xd8];
        for _ in 0..40 {
            body.extend_from_slice(&[0xff, 0xfe, 0xff, 0xff]);
            body.extend(vec![0; 65533]);
        }
        body.extend_from_slice(&encoded.into_inner()[2..]);
        assert!(body.len() > crate::providers::MAX_PREVIEW_BYTES);
        let hash = format!("{:x}", md5::Md5::digest(&body));
        for site in Site::ALL {
            let mut raw: Value =
                serde_json::from_slice(include_bytes!("../fixtures/yandere-variants.json"))
                    .unwrap();
            let post = &mut raw[0];
            for name in ["width", "sample_width", "jpeg_width"] {
                post[name] = json!(32);
            }
            for name in ["height", "sample_height", "jpeg_height"] {
                post[name] = json!(24);
            }
            for name in ["file_size", "sample_file_size", "jpeg_file_size"] {
                post[name] = json!(body.len());
            }
            post["file_ext"] = json!("jpg");
            post["md5"] = json!(hash);
            for (field, route) in [
                ("sample_url", "sample"),
                ("jpeg_url", "jpeg"),
                ("file_url", "image"),
            ] {
                post[field] = json!(match site {
                    Site::Yandere => format!(
                        "https://files.yande.re/{route}/{hash}/yande.re%201270237%20{}fixture.jpg",
                        if route == "sample" { "sample%20" } else { "" }
                    ),
                    Site::Konachan => format!(
                        "https://konachan.com/{route}/{hash}/Konachan.com%20-%201270237%20fixture.jpg"
                    ),
                });
            }
            if site == Site::Konachan {
                post["preview_url"] = json!(
                    "https://konachan.com/data/preview/aa/bb/aabb0000000000000000000000000000.jpg"
                );
            }
            let metadata = serde_json::to_vec(&json!({"posts":[post],"tags":{}})).unwrap();
            let parse = if site == Site::Konachan {
                crate::providers::lookup::parse_session_api
            } else {
                crate::providers::lookup::parse_api
            };
            let parsed = parse(
                &metadata,
                crate::storage::FavoriteKey {
                    site,
                    post_id: 1270237,
                },
                Rating::All,
            )
            .unwrap();
            let post = worker
                .resources
                .register_lookup(1, *worker.resources.lookup.borrow(), parsed, false)
                .unwrap();
            let visible = dto(&post).unwrap();
            for kind in ["sample", "jpeg", "original"] {
                let variant = visible["imageVariants"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v["kind"] == kind)
                    .unwrap();
                assert_eq!(variant["downloadAvailable"], true);
                assert_eq!(
                    variant["view"]["available"], true,
                    "{site:?} {kind}: {variant}"
                );
                let command = if kind == "sample" {
                    json!({"command":"acquire_viewer_sample","args":{"token":post.preview_token}})
                } else {
                    json!({"command":"acquire_viewer_image","args":{"token":post.preview_token,"variant":kind}})
                };
                let (lease, empty) = worker
                    .dispatch(serde_json::from_value(command).unwrap())
                    .await
                    .unwrap();
                assert!(empty.is_empty());
                let resource = lease.as_str().unwrap().to_owned();
                worker
                    .resources
                    .prime_viewer_fixture(&resource, body.clone())
                    .await
                    .unwrap();
                let (opened, empty) = worker
                    .dispatch(Command::Open {
                        resource: resource.clone(),
                    })
                    .await
                    .unwrap();
                assert!(empty.is_empty());
                assert_eq!(opened["mime"], "image/jpeg");
                assert_eq!(opened["size"], body.len());
                let stream = opened["stream"].as_u64().unwrap();
                let mut received = Vec::new();
                loop {
                    let (header, chunk) = worker.dispatch(Command::Read { stream }).await.unwrap();
                    assert!(chunk.len() <= CHUNK);
                    received.extend(chunk);
                    if header["done"] == true {
                        break;
                    }
                }
                assert_eq!(received, body);
                let (opened, _) = worker
                    .dispatch(Command::Open {
                        resource: resource.clone(),
                    })
                    .await
                    .unwrap();
                let stream = opened["stream"].as_u64().unwrap();
                worker
                    .dispatch(Command::Release { resource })
                    .await
                    .unwrap();
                assert_eq!(
                    worker
                        .dispatch(Command::Read { stream })
                        .await
                        .unwrap_err()
                        .code,
                    "cancelled"
                );
                assert!(worker.streams.lock().unwrap().entries.is_empty());
            }
            worker.resources.cancel_lookup();
            assert!(
                worker
                    .resources
                    .acquire_viewer_sample(&post.preview_token)
                    .is_err()
            );
        }
        drop(worker);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn oversized_metadata_returns_bounded_error_instead_of_ending_the_process() {
        for response in [
            Ok((json!("x".repeat(1024 * 1024)), Vec::new())),
            Ok((Value::Null, vec![0; CHUNK + 1])),
        ] {
            let (header, body) = reply_parts(17, response).unwrap();
            assert!(header.len() < 1024);
            assert!(body.is_empty());
            let value: Value = serde_json::from_slice(&header).unwrap();
            assert_eq!(value["id"], 17);
            assert_eq!(value["error"]["code"], "response_too_large");
        }
    }
    #[test]
    fn opening_preview_timeout_releases_reserved_capacity() {
        let streams = Mutex::new(Streams {
            next: 1,
            entries: HashMap::from([(1, None)]),
        });
        crate::runtime::block_on(async {
            let opening = async {
                let reservation = StreamReservation {
                    streams: &streams,
                    id: 1,
                    active: true,
                };
                std::future::pending::<()>().await;
                drop(reservation);
            };
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(1), opening)
                    .await
                    .is_err()
            );
        });
        assert!(streams.lock().unwrap().entries.is_empty());
    }

    #[test]
    fn outbound_writer_prioritizes_cancels_and_flushes_all_frames_cleanly() {
        let written = Arc::new(Mutex::new(Vec::<u8>::new()));
        struct SharedSink(Arc<Mutex<Vec<u8>>>);
        impl Write for SharedSink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let sink = written.clone();
        // 先暂停写线程以确定性地塞入 reply + cancel，再唤醒验证 cancel 优先于普通 reply 且全部完整落盘。
        let (gate_tx, gate_rx) = std::sync::mpsc::sync_channel::<()>(1);
        let (outbound, handle) = Outbound::start_with_writer(move || {
            let _ = gate_rx.recv();
            Box::new(SharedSink(sink))
        })
        .unwrap();
        outbound
            .send_reply_sync(1, Ok((json!({"ok": true}), Vec::new())), false)
            .unwrap();
        assert!(outbound.send_cancel(webpages::Event {
            login_body: None,
            jpeg_bytes: None,
            name: "jpeg_cancel",
            request: webpages::Request {
                rid: 7,
                site: Site::Konachan,
                url: "https://konachan.com/jpeg/a/b.jpg".into(),
                generation: None,
                purpose: None,
                vote: None,
            },
        }));
        outbound.finish();
        gate_tx.send(()).unwrap();
        handle.join().unwrap();
        let bytes = written.lock().unwrap();
        let mut cursor = 0usize;
        let mut frames = Vec::new();
        while cursor < bytes.len() {
            let len = u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
            cursor += 4;
            let header: Value = serde_json::from_slice(&bytes[cursor..cursor + len]).unwrap();
            cursor += len;
            let body_len = header["bodyBytes"].as_u64().unwrap() as usize;
            cursor += body_len;
            frames.push(header);
        }
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0]["event"], "jpeg_cancel");
        assert_eq!(frames[1]["id"], 1);
        assert_eq!(frames[1]["result"]["ok"], true);
    }
}
