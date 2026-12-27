use crate::core::{AppError, Rating, SearchSpec, Site};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::mpsc, time::Duration};
use tokio::sync::oneshot;
pub(crate) mod download_directory;
mod download_preferences;
pub mod download_tasks;
mod export;
mod export_file;
mod favorites;
mod history;
mod import;
pub(crate) mod ipc_integer;
mod lifecycle;
pub mod mirror;
mod searches;
pub mod snapshots;
mod startup;
pub(crate) use startup::self_contained_journal;
pub mod sync_queue;
mod viewed;
pub use download_preferences::DownloadPreference;
pub use export_file::ExportReceipt;
pub use favorites::{FavoriteBatch, FavoriteKey, FavoritePage, FavoriteQuery, LocalFavorite};
pub use history::{HistoryPage, HistoryQuery};
pub use import::ImportReview;
pub use searches::{SavedSearch, SavedSearchAction};
pub use viewed::{ViewPage, ViewQuery, ViewedPost};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001-local.sql"),
    include_str!("../migrations/002-private-tasks.sql"),
    include_str!("../migrations/003-display.sql"),
    include_str!("../migrations/004-last-search.sql"),
    include_str!("../migrations/005-saved-searches.sql"),
    include_str!("../migrations/006-home-search.sql"),
    include_str!("../migrations/007-local-favorite-tags.sql"),
    include_str!("../migrations/008-search-history.sql"),
    include_str!("../migrations/009-view-history.sql"),
    include_str!("../migrations/010-account-scans.sql"),
    include_str!("../migrations/011-mirror-revisions.sql"),
    include_str!("../migrations/012-sync-revisions.sql"),
    include_str!("../migrations/013-download-lifecycle.sql"),
    include_str!("../migrations/014-download-variants.sql"),
    include_str!("../migrations/015-download-jpeg.sql"),
    include_str!("../migrations/016-download-original-jpeg.sql"),
    include_str!("../migrations/017-download-format.sql"),
    include_str!("../migrations/018-download-directory.sql"),
    include_str!("../migrations/019-download-preference.sql"),
    include_str!("../migrations/020-image-cache.sql"),
    include_str!("../migrations/021-konachan-downloads.sql"),
    include_str!("../migrations/022-glass-preference.sql"),
    include_str!("../migrations/023-query-indexes.sql"),
];

fn storage_error(_: rusqlite::Error) -> AppError {
    // 数据库错误可能携带路径或数据，不进入 IPC／日志。
    AppError::new("storage", "本地数据库不可用，原数据已保留")
}

fn preflight_database(path: &std::path::Path) -> Result<(), AppError> {
    use std::io::Read;
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(AppError::new("storage", "本地数据库不可读，原数据已保留")),
    };
    let invalid = || AppError::new("storage", "本地数据库文件头无效，原数据与旁文件已保留");
    if !metadata.file_type().is_file() {
        return Err(invalid());
    }
    // 先读主文件，避免SQLite在发现明显损坏／未来版本之前处理原journal或WAL。
    // WAL中尚未checkpoint的版本仍由正常迁移再次校验，此处不猜测或清理旁文件。
    let mut header = [0; 100];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| invalid())?;
    if &header[..16] != b"SQLite format 3\0"
        || !matches!(header[18], 1 | 2)
        || !matches!(header[19], 1 | 2)
    {
        return Err(invalid());
    }
    let version = u32::from_be_bytes(header[60..64].try_into().map_err(|_| invalid())?);
    if version as usize > MIGRATIONS.len() {
        return Err(AppError::new(
            "database_newer",
            "数据库来自较新版本，请使用对应版本打开",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    Standard,
    Spacious,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DisplayPreferences {
    pub show_info: bool,
    #[serde(default = "default_glass")]
    pub glass: bool,
    pub theme: Theme,
    pub density: Density,
}
fn default_glass() -> bool {
    true
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub cache_limit_gib: u32,
    pub rating: Rating,
    pub display: DisplayPreferences,
    pub last_search: Option<SearchSpec>,
    pub home_search: Option<SearchSpec>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FavoriteRef {
    pub favorite_id: i64,
    pub post_id: i64,
}

pub struct Database {
    connection: Connection,
}

impl Database {
    pub fn favorite_page(
        &self,
        site: Site,
        rating: Rating,
        before: Option<i64>,
        limit: u32,
    ) -> Result<Vec<FavoriteRef>, AppError> {
        if limit == 0 || limit > 48 || before.is_some_and(|id| id <= 0) {
            return Err(AppError::new("invalid_input", "本地收藏分页参数无效"));
        }
        let filter = match rating {
            Rating::All => "all",
            Rating::Safe => "safe",
            Rating::Questionable => "questionable",
            Rating::Explicit => "explicit",
        };
        let mut statement = self
            .connection
            .prepare(
                "SELECT f.favorite_id, f.post_id FROM local_favorites f
             JOIN posts p ON p.site=f.site AND p.post_id=f.post_id
             WHERE f.site=?1 AND f.favorite_id<=?2 AND (?3='all' OR p.content_rating=?3)
             ORDER BY f.favorite_id DESC LIMIT ?4",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map(
                params![
                    site.name(),
                    before.map_or(i64::MAX, |id| id - 1),
                    filter,
                    limit
                ],
                |row| {
                    Ok(FavoriteRef {
                        favorite_id: row.get(0)?,
                        post_id: row.get(1)?,
                    })
                },
            )
            .map_err(storage_error)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(storage_error)
    }
    pub fn open(path: &std::path::Path) -> Result<Self, AppError> {
        preflight_database(path)?;
        startup::preflight_sidecars(path)?;
        Self::open_validated(path)
    }

    fn open_validated(path: &std::path::Path) -> Result<Self, AppError> {
        let mut connection = Connection::open(path).map_err(storage_error)?;
        connection
            .busy_timeout(Duration::from_millis(2000))
            .map_err(storage_error)?;
        connection
            .execute_batch("PRAGMA foreign_keys=ON;")
            .map_err(storage_error)?;
        migrate(&mut connection, MIGRATIONS)?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-16384;",
            )
            .map_err(storage_error)?;
        mirror::recover(&mut connection)?;
        sync_queue::recover(&connection, None)?;
        download_tasks::recover(&connection)?;
        let database = Self { connection };
        database.download_preference()?;
        Ok(database)
    }

    pub fn settings(&self) -> Result<Settings, AppError> {
        let (cache_limit_gib, name, show_info, theme, density, glass, saved, home_id): (
            u32,
            String,
            bool,
            String,
            String,
            bool,
            Option<String>,
            Option<i64>,
        ) = self
            .connection
            .query_row(
                "SELECT cache_limit_gib, rating, show_info, theme, density, glass, last_search, home_search_id FROM settings WHERE singleton=1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .map_err(storage_error)?;
        if !(1..=100).contains(&cache_limit_gib) {
            return Err(AppError::new(
                "storage_contract",
                "图片缓存设置无效，原设置已保留",
            ));
        }
        let rating = match name.as_str() {
            "all" => Rating::All,
            "safe" => Rating::Safe,
            "questionable" => Rating::Questionable,
            "explicit" => Rating::Explicit,
            _ => {
                return Err(AppError::new(
                    "storage_contract",
                    "本地设置结构无效，原数据已保留",
                ));
            }
        };
        let invalid = || AppError::new("storage_contract", "本地显示设置结构无效，原数据已保留");
        let theme = match theme.as_str() {
            "system" => Theme::System,
            "light" => Theme::Light,
            "dark" => Theme::Dark,
            _ => return Err(invalid()),
        };
        let density = match density.as_str() {
            "compact" => Density::Compact,
            "standard" => Density::Standard,
            "spacious" => Density::Spacious,
            _ => return Err(invalid()),
        };
        let last_search = saved
            .map(|json| {
                let invalid =
                    || AppError::new("storage_contract", "本地查询结构无效，原数据已保留");
                let mut spec: SearchSpec = serde_json::from_str(&json).map_err(|_| invalid())?;
                spec = spec.normalized().map_err(|_| invalid())?;
                crate::sites::validate_query(&spec).map_err(|_| invalid())?;
                // 恢复查询从第一页开始，分级始终服从独立的全局设置。
                spec.page = 1;
                spec.rating = rating;
                Ok(spec)
            })
            .transpose()?;
        let home_search = home_id
            .map(|id| {
                let mut spec = self
                    .saved_searches()?
                    .into_iter()
                    .find(|item| item.id == id)
                    .ok_or_else(|| {
                        AppError::new("storage_contract", "首页搜索记录缺失，原数据已保留")
                    })?
                    .spec;
                spec.page = 1;
                spec.rating = rating;
                Ok(spec)
            })
            .transpose()?;
        Ok(Settings {
            cache_limit_gib,
            rating,
            last_search,
            home_search,
            display: DisplayPreferences {
                show_info,
                glass,
                theme,
                density,
            },
        })
    }

    pub fn save_search(&mut self, spec: SearchSpec) -> Result<Settings, AppError> {
        let mut spec = spec.normalized()?;
        crate::sites::validate_query(&spec)?;
        spec.page = 1;
        let json = serde_json::to_string(&spec)
            .map_err(|_| AppError::new("invalid_input", "无法保存查询条件"))?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        history::read(&tx)?;
        let changed = tx
            .execute(
                "UPDATE settings SET last_search=?1 WHERE singleton=1",
                params![json],
            )
            .map_err(storage_error)?;
        if changed != 1 {
            return Err(AppError::new(
                "storage_contract",
                "本地设置记录缺失，原数据已保留",
            ));
        }
        tx.execute("DELETE FROM search_history WHERE spec=?1", params![json])
            .map_err(storage_error)?;
        tx.execute(
            "INSERT INTO search_history(spec) VALUES (?1)",
            params![json],
        )
        .map_err(storage_error)?;
        tx.execute("DELETE FROM search_history WHERE history_id NOT IN (SELECT history_id FROM search_history ORDER BY history_id DESC LIMIT 100)", []).map_err(storage_error)?;
        tx.commit().map_err(storage_error)?;
        self.settings()
    }

    pub fn save_rating(&mut self, rating: Rating) -> Result<Settings, AppError> {
        let name = match rating {
            Rating::All => "all",
            Rating::Safe => "safe",
            Rating::Questionable => "questionable",
            Rating::Explicit => "explicit",
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        if tx
            .execute(
                "UPDATE settings SET rating=?1 WHERE singleton=1",
                params![name],
            )
            .map_err(storage_error)?
            != 1
        {
            return Err(AppError::new(
                "storage_contract",
                "本地设置记录缺失，原数据已保留",
            ));
        }
        tx.commit().map_err(storage_error)?;
        self.settings()
    }

    pub fn save_cache_limit(&mut self, limit_gib: u32) -> Result<Settings, AppError> {
        if !(1..=100).contains(&limit_gib) {
            return Err(AppError::new(
                "invalid_input",
                "缓存大小须为 1–100 GB 的整数",
            ));
        }
        if self
            .connection
            .execute(
                "UPDATE settings SET cache_limit_gib=?1 WHERE singleton=1",
                [limit_gib],
            )
            .map_err(storage_error)?
            != 1
        {
            return Err(AppError::new(
                "storage_contract",
                "本地设置记录缺失，原设置已保留",
            ));
        }
        self.settings()
    }

    pub fn save_display(&mut self, display: DisplayPreferences) -> Result<Settings, AppError> {
        let theme = match display.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let density = match display.density {
            Density::Compact => "compact",
            Density::Standard => "standard",
            Density::Spacious => "spacious",
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        if tx
            .execute(
                "UPDATE settings SET show_info=?1, theme=?2, density=?3, glass=?4 WHERE singleton=1",
                params![display.show_info, theme, density, display.glass],
            )
            .map_err(storage_error)?
            != 1
        {
            return Err(AppError::new(
                "storage_contract",
                "本地设置记录缺失，原数据已保留",
            ));
        }
        tx.commit().map_err(storage_error)?;
        self.settings()
    }
}

fn migrate(connection: &mut Connection, migrations: &[&str]) -> Result<(), AppError> {
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage_error)?;
    let version: i64 = tx
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(storage_error)?;
    let version = usize::try_from(version)
        .map_err(|_| AppError::new("storage_contract", "数据库迁移版本无效"))?;
    if version > migrations.len() {
        return Err(AppError::new(
            "database_newer",
            "数据库来自较新版本，请使用对应版本打开",
        ));
    }
    for (index, sql) in migrations.iter().enumerate().skip(version) {
        tx.execute_batch(sql).map_err(storage_error)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)
            .map_err(storage_error)?;
    }
    tx.commit().map_err(storage_error)
}

enum Action {
    #[cfg(test)]
    HoldWorker(mpsc::Sender<()>, mpsc::Receiver<()>),
    Shutdown,
    ReadDownloadDirectory,
    SaveDownloadDirectory(Option<download_directory::DirectoryIdentity>),
    SnapshotCreate(PathBuf, tokio::sync::OwnedSemaphorePermit),
    Download(download_tasks::Action),
    Sync(sync_queue::Action),
    Mirror(mirror::Action),
    ReadSettings,
    SaveRating(Rating),
    SaveDisplay(DisplayPreferences),
    SaveCacheLimit(u32),
    SaveSearch(SearchSpec),
    SaveSearchVersioned(SearchSpec, u64),
    ReadSavedSearches,
    ChangeSavedSearch(SavedSearchAction),
    IsFavorite(FavoriteKey),
    AddFavorite(crate::core::Post),
    RemoveFavorite(FavoriteKey),
    LocalFavorites(FavoriteQuery),
    RemoveFavorites(FavoriteBatch),
    SearchHistory(HistoryQuery),
    ClearSearchHistory,
    RecordView(crate::core::Post),
    ViewHistory(ViewQuery),
    ClearViewHistory,
    ExportFavorites(tokio::sync::OwnedSemaphorePermit),
    PreviewImport(String),
    ImportFavorites(String, ImportReview),
}
#[derive(Debug)]
enum Response {
    #[cfg(test)]
    WorkerReleased,
    DownloadDirectory(Option<download_directory::DirectoryIdentity>),
    Snapshot(snapshots::SnapshotReceipt),
    Download(download_tasks::Response),
    Sync(sync_queue::Response),
    Mirror(mirror::Response),
    Settings(Box<Settings>),
    SavedSearches(Vec<SavedSearch>),
    Favorite(bool),
    Favorites(FavoritePage),
    RemovedFavorites(usize),
    History(HistoryPage),
    HistoryCleared,
    ViewRecorded,
    Views(ViewPage),
    ViewsCleared,
    FavoriteArchive(export::FavoriteArchive, tokio::sync::OwnedSemaphorePermit),
    ImportReviewed(ImportReview),
}
struct Request {
    action: Action,
    reply: oneshot::Sender<Result<Response, AppError>>,
}

/// 单连接专用线程及有界队列，不在 UI 或异步执行器上运行 SQLite。
#[derive(Clone)]
pub struct Storage {
    sender: mpsc::SyncSender<Request>,
    stopping: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: std::sync::Arc<std::sync::Mutex<Option<std::thread::JoinHandle<()>>>>,
    snapshots: std::sync::Arc<tokio::sync::Semaphore>,
    exports: std::sync::Arc<tokio::sync::Semaphore>,
    identity: std::sync::Arc<()>,
}

impl Storage {
    /// 取出存储线程句柄，供进程优雅退出在释放全部 `Storage` 克隆后显式 `join`，确保 SQLite WAL checkpoint 完成。
    pub(crate) fn take_worker_handle(&self) -> Option<std::thread::JoinHandle<()>> {
        self.worker.lock().ok().and_then(|mut guard| guard.take())
    }

    /// 显式通知存储线程立即结束循环并执行 WAL 截断收尾，防止后台孤立任务持有克隆 `Sender` 导致 `join()` 死等。
    pub(crate) fn shutdown(&self) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::Release);
        let (reply, _) = oneshot::channel();
        let _ = self.sender.try_send(Request {
            action: Action::Shutdown,
            reply,
        });
    }

    #[cfg(test)]
    pub(crate) fn hold_requests_for_test(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered, waiting) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let (reply, _) = oneshot::channel();
        assert!(
            self.sender
                .try_send(Request {
                    action: Action::HoldWorker(entered, held),
                    reply
                })
                .is_ok()
        );
        (waiting, release)
    }

    pub fn start(directory: PathBuf) -> Result<Self, AppError> {
        Self::start_with(Ok(directory))
    }

    /// 恢复选择失效时不打开任何业务数据库，仍允许读取已发布快照。
    pub fn start_unavailable(error: AppError) -> Result<Self, AppError> {
        Self::start_with(Err(error))
    }

    fn start_with(directory: Result<PathBuf, AppError>) -> Result<Self, AppError> {
        let (sender, receiver) = mpsc::sync_channel::<Request>(32);
        let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stopping = stopping.clone();
        let worker = std::thread::Builder::new()
            .name("wallpaper-storage".into())
            .spawn(move || {
                let lease = directory.and_then(|directory| {
                    std::fs::create_dir_all(&directory)
                        .map_err(|_| AppError::new("storage", "无法创建应用数据目录"))
                        .and_then(|()| lifecycle::Lease::acquire(&directory))
                });
                let mut database = lease
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|lease| Database::open(&lease.directory().join("wallpaper.sqlite3")));
                // 只比较此actor已成功保存的UI代次；重开／恢复不会沿用旧进程水位。
                let mut saved_search_generation = 0;
                while let Ok(request) = receiver.recv() {
                    if matches!(request.action, Action::Shutdown) {
                        let _ = request
                            .reply
                            .send(Err(AppError::new("storage", "本地数据线程已停止")));
                        break;
                    }
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        match request.action {
                            Action::Shutdown => unreachable!(),
                            #[cfg(test)]
                            Action::HoldWorker(entered, release) => {
                                let _ = entered.send(());
                                let _ = release.recv_timeout(Duration::from_secs(2));
                                Ok(Response::WorkerReleased)
                            }
                            action => match &mut database {
                                Ok(database) => match action {
                                    Action::Shutdown => unreachable!(),
                                    #[cfg(test)]
                                    Action::HoldWorker(..) => unreachable!(),
                                    Action::ReadDownloadDirectory => database
                                        .download_directory_permission()
                                        .map(Response::DownloadDirectory),
                                    Action::SaveDownloadDirectory(identity) => database
                                        .save_download_directory_permission(identity)
                                        .map(Response::DownloadDirectory),
                                    Action::SnapshotCreate(root, _permit) => {
                                        database.create_snapshot(&root).map(Response::Snapshot)
                                    }
                                    Action::Download(action) => {
                                        database.download_action(action).map(Response::Download)
                                    }
                                    Action::Sync(action) => {
                                        database.sync_action(action).map(Response::Sync)
                                    }
                                    Action::Mirror(action) => {
                                        database.mirror_action(action).map(Response::Mirror)
                                    }
                                    Action::PreviewImport(json) => {
                                        database.preview_import(&json).map(Response::ImportReviewed)
                                    }
                                    Action::ImportFavorites(json, expected) => database
                                        .import_favorites(&json, expected)
                                        .map(Response::ImportReviewed),
                                    Action::ExportFavorites(permit) => database
                                        .favorite_archive()
                                        .map(|archive| Response::FavoriteArchive(archive, permit)),
                                    Action::RecordView(post) => {
                                        database.record_view(post).map(|()| Response::ViewRecorded)
                                    }
                                    Action::ViewHistory(query) => {
                                        database.view_history(query).map(Response::Views)
                                    }
                                    Action::ClearViewHistory => database
                                        .clear_view_history()
                                        .map(|()| Response::ViewsCleared),
                                    Action::SearchHistory(query) => {
                                        database.search_history(query).map(Response::History)
                                    }
                                    Action::ClearSearchHistory => database
                                        .clear_search_history()
                                        .map(|()| Response::HistoryCleared),
                                    Action::RemoveFavorites(batch) => database
                                        .remove_favorites(batch)
                                        .map(Response::RemovedFavorites),
                                    Action::IsFavorite(key) => {
                                        database.is_favorite(key).map(Response::Favorite)
                                    }
                                    Action::AddFavorite(post) => {
                                        database.add_favorite(post).map(Response::Favorite)
                                    }
                                    Action::RemoveFavorite(key) => {
                                        database.remove_favorite(key).map(Response::Favorite)
                                    }
                                    Action::LocalFavorites(query) => {
                                        database.local_favorites(query).map(Response::Favorites)
                                    }
                                    Action::ReadSettings => database
                                        .settings()
                                        .map(|value| Response::Settings(Box::new(value))),
                                    Action::SaveRating(rating) => database
                                        .save_rating(rating)
                                        .map(|value| Response::Settings(Box::new(value))),
                                    Action::SaveDisplay(display) => database
                                        .save_display(display)
                                        .map(|value| Response::Settings(Box::new(value))),
                                    Action::SaveCacheLimit(limit) => database
                                        .save_cache_limit(limit)
                                        .map(|value| Response::Settings(Box::new(value))),
                                    Action::SaveSearch(spec) => database
                                        .save_search(spec)
                                        .map(|value| Response::Settings(Box::new(value))),
                                    Action::SaveSearchVersioned(spec, generation) => {
                                        let result = if generation <= saved_search_generation {
                                            database.settings()
                                        } else {
                                            database.save_search(spec)
                                        };
                                        if result.is_ok() {
                                            saved_search_generation =
                                                saved_search_generation.max(generation);
                                        }
                                        result.map(|value| Response::Settings(Box::new(value)))
                                    }
                                    Action::ReadSavedSearches => {
                                        database.saved_searches().map(Response::SavedSearches)
                                    }
                                    Action::ChangeSavedSearch(action) => database
                                        .change_saved_search(action)
                                        .map(Response::SavedSearches),
                                },
                                Err(error) => Err(error.clone()),
                            },
                        }
                    }))
                    .unwrap_or_else(|_| {
                        Err(AppError::new("storage", "本地数据操作异常，原数据已保留"))
                    });
                    let _ = request.reply.send(result);
                    if worker_stopping.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                }
                // 显式执行 PRAGMA wal_checkpoint(TRUNCATE) 复用 busy_timeout 截断合并 WAL，
                // 避免 sqlite3WalClose 非阻塞拿锁失败残留 -wal/-shm 导致下次启动退化为全库复制预检。
                if let Ok(ref db) = database {
                    let _ = db
                        .connection
                        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
                }
                drop(database);
                drop(lease);
            })
            .map_err(|_| AppError::new("storage", "无法启动本地数据线程"))?;
        Ok(Self {
            sender,
            stopping,
            worker: std::sync::Arc::new(std::sync::Mutex::new(Some(worker))),
            snapshots: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            exports: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            identity: std::sync::Arc::new(()),
        })
    }

    async fn request(&self, action: Action) -> Result<Response, AppError> {
        let (reply, result) = oneshot::channel();
        self.sender
            .try_send(Request { action, reply })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => {
                    AppError::new("busy", "本地数据队列已满，请稍后重试")
                }
                mpsc::TrySendError::Disconnected(_) => {
                    AppError::new("storage", "本地数据线程已停止")
                }
            })?;
        result
            .await
            .map_err(|_| AppError::new("storage", "本地数据请求未完成"))?
    }

    pub async fn settings(&self) -> Result<Settings, AppError> {
        self.request_settings(Action::ReadSettings).await
    }
    pub async fn save_rating(&self, rating: Rating) -> Result<Settings, AppError> {
        self.request_settings(Action::SaveRating(rating)).await
    }
    pub async fn save_display(&self, display: DisplayPreferences) -> Result<Settings, AppError> {
        self.request_settings(Action::SaveDisplay(display)).await
    }
    pub async fn save_cache_limit(&self, limit_gib: u32) -> Result<Settings, AppError> {
        self.request_settings(Action::SaveCacheLimit(limit_gib))
            .await
    }
    pub async fn save_search(&self, spec: SearchSpec) -> Result<Settings, AppError> {
        self.request_settings(Action::SaveSearch(spec)).await
    }
    /// UI保存必须携带已接受查询的代次；旧／重复提交不改缓存和历史。
    pub async fn save_search_versioned(
        &self,
        spec: SearchSpec,
        generation: u64,
    ) -> Result<Settings, AppError> {
        if !(1..=9_007_199_254_740_991).contains(&generation) {
            return Err(AppError::new("invalid_input", "查询保存代次无效"));
        }
        let spec = spec.normalized()?;
        crate::sites::validate_query(&spec)?;
        self.request_settings(Action::SaveSearchVersioned(spec, generation))
            .await
    }
    async fn request_settings(&self, action: Action) -> Result<Settings, AppError> {
        match self.request(action).await? {
            Response::Settings(settings) => Ok(*settings),
            _ => Err(AppError::new("storage_contract", "本地设置响应无效")),
        }
    }
    async fn request_searches(&self, action: Action) -> Result<Vec<SavedSearch>, AppError> {
        match self.request(action).await? {
            Response::SavedSearches(searches) => Ok(searches),
            _ => Err(AppError::new("storage_contract", "保存搜索响应无效")),
        }
    }
    pub async fn saved_searches(&self) -> Result<Vec<SavedSearch>, AppError> {
        self.request_searches(Action::ReadSavedSearches).await
    }
    async fn request_favorite(&self, action: Action) -> Result<bool, AppError> {
        match self.request(action).await? {
            Response::Favorite(value) => Ok(value),
            _ => Err(AppError::new("storage_contract", "本地收藏响应无效")),
        }
    }
    pub async fn is_favorite(&self, key: FavoriteKey) -> Result<bool, AppError> {
        key.validate()?;
        self.request_favorite(Action::IsFavorite(key)).await
    }
    pub async fn add_favorite(&self, post: crate::core::Post) -> Result<bool, AppError> {
        self.request_favorite(Action::AddFavorite(post)).await
    }
    pub async fn remove_favorite(&self, key: FavoriteKey) -> Result<bool, AppError> {
        key.validate()?;
        self.request_favorite(Action::RemoveFavorite(key)).await
    }
    pub async fn local_favorites(&self, query: FavoriteQuery) -> Result<FavoritePage, AppError> {
        query.validate()?;
        match self.request(Action::LocalFavorites(query)).await? {
            Response::Favorites(value) => Ok(value),
            _ => Err(AppError::new("storage_contract", "本地收藏响应无效")),
        }
    }
    pub async fn remove_favorites(&self, batch: FavoriteBatch) -> Result<usize, AppError> {
        batch.validate()?;
        match self.request(Action::RemoveFavorites(batch)).await? {
            Response::RemovedFavorites(count) => Ok(count),
            _ => Err(AppError::new("storage_contract", "批量取消响应无效")),
        }
    }
    pub async fn search_history(&self, query: HistoryQuery) -> Result<HistoryPage, AppError> {
        query.validate()?;
        match self.request(Action::SearchHistory(query)).await? {
            Response::History(page) => Ok(page),
            _ => Err(AppError::new("storage_contract", "查询历史响应无效")),
        }
    }
    pub async fn clear_search_history(&self) -> Result<(), AppError> {
        match self.request(Action::ClearSearchHistory).await? {
            Response::HistoryCleared => Ok(()),
            _ => Err(AppError::new("storage_contract", "清空查询历史响应无效")),
        }
    }
    pub async fn record_view(&self, post: crate::core::Post) -> Result<(), AppError> {
        match self.request(Action::RecordView(post)).await? {
            Response::ViewRecorded => Ok(()),
            _ => Err(AppError::new("storage_contract", "保存查看历史响应无效")),
        }
    }
    pub async fn view_history(&self, query: ViewQuery) -> Result<ViewPage, AppError> {
        query.validate()?;
        match self.request(Action::ViewHistory(query)).await? {
            Response::Views(page) => Ok(page),
            _ => Err(AppError::new("storage_contract", "查看历史响应无效")),
        }
    }
    pub async fn clear_view_history(&self) -> Result<(), AppError> {
        match self.request(Action::ClearViewHistory).await? {
            Response::ViewsCleared => Ok(()),
            _ => Err(AppError::new("storage_contract", "清空查看历史响应无效")),
        }
    }
    pub async fn export_favorites(&self, directory: PathBuf) -> Result<ExportReceipt, AppError> {
        self.export_with(move |archive| export_file::save(&directory, archive))
            .await
    }
    pub(crate) async fn export_favorites_approved(
        &self,
        grant: std::sync::Arc<crate::platform::files::DirectoryGrant>,
    ) -> Result<ExportReceipt, AppError> {
        self.export_with(move |archive| export_file::save_approved(&grant, archive))
            .await
    }
    async fn export_with<F>(&self, writer: F) -> Result<ExportReceipt, AppError>
    where
        F: FnOnce(export::FavoriteArchive) -> Result<ExportReceipt, AppError> + Send + 'static,
    {
        let permit = self
            .exports
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::new("export_busy", "已有收藏导出尚未结束，请稍后再试"))?;
        let Response::FavoriteArchive(archive, permit) =
            self.request(Action::ExportFavorites(permit)).await?
        else {
            return Err(AppError::new("storage_contract", "收藏导出响应无效"));
        };
        // 许可从数据库构建快照起一直跟随实际文件线程；关闭调用不提前释放容量。
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            writer(archive)
        })
        .await
        .map_err(|_| {
            AppError::new(
                "export_commit_unknown",
                "导出结果尚未确认，请先检查所选目录；未自动重试",
            )
        })?
    }
    pub async fn preview_import(&self, json: String) -> Result<ImportReview, AppError> {
        if json.len() > export::MAX_BYTES {
            return Err(AppError::new("import_limit", "收藏文件超过16MiB"));
        }
        match self.request(Action::PreviewImport(json)).await? {
            Response::ImportReviewed(review) => Ok(review),
            _ => Err(AppError::new("storage_contract", "收藏导入响应无效")),
        }
    }
    pub async fn import_favorites(
        &self,
        json: String,
        expected: ImportReview,
    ) -> Result<ImportReview, AppError> {
        if json.len() > export::MAX_BYTES {
            return Err(AppError::new("import_limit", "收藏文件超过16MiB"));
        }
        match self
            .request(Action::ImportFavorites(json, expected))
            .await?
        {
            Response::ImportReviewed(review) => Ok(review),
            _ => Err(AppError::new("storage_contract", "收藏导入响应无效")),
        }
    }
    pub async fn change_saved_search(
        &self,
        action: SavedSearchAction,
    ) -> Result<Vec<SavedSearch>, AppError> {
        action.validate()?;
        self.request_searches(Action::ChangeSavedSearch(action))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn cache_limit_upgrade_and_restart_preserve_applied_settings() {
        let directory = TestDirectory::new();
        let mut connection = Connection::open(directory.database()).unwrap();
        migrate(&mut connection, &MIGRATIONS[..19]).unwrap();
        connection.execute_batch("UPDATE settings SET rating='safe',show_info=0,theme='dark',density='compact'; UPDATE download_preferences SET variant='original';").unwrap();
        connection
            .execute(
                "UPDATE settings SET last_search=?1",
                [r#"{"site":"yandere","rating":"safe","page":1,"limit":24,"tags":["landscape"]}"#],
            )
            .unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut database = Database { connection };
        assert_eq!(database.settings().unwrap().cache_limit_gib, 5);
        database.save_cache_limit(9).unwrap();
        for invalid in [0, 101, u32::MAX] {
            assert!(database.save_cache_limit(invalid).is_err());
        }
        assert_eq!(database.settings().unwrap().cache_limit_gib, 9);
        drop(database);
        let reopened = Database::open(&directory.database()).unwrap();
        let settings = reopened.settings().unwrap();
        assert_eq!(settings.cache_limit_gib, 9);
        assert_eq!(settings.rating, Rating::Safe);
        assert!(!settings.display.show_info);
        assert_eq!(settings.display.theme, Theme::Dark);
        assert_eq!(settings.display.density, Density::Compact);
        assert_eq!(settings.last_search.unwrap().tags, vec!["landscape"]);
        assert_eq!(
            reopened.download_preference().unwrap(),
            DownloadPreference::Original
        );
    }
    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let directory = std::env::temp_dir().join(format!(
                "animewallpaper-storage-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&directory).unwrap();
            Self(directory)
        }
        fn database(&self) -> PathBuf {
            self.0.join("test.sqlite3")
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            crate::platform::files::remove_test_dir(&self.0);
        }
    }

    fn add_post(connection: &Connection, site: Site, id: i64, rating: &str) {
        connection
            .execute(
                "INSERT INTO posts VALUES (?1, ?2, 100, 100, 'test uploader', ?3, 100)",
                params![site.name(), id, rating],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO local_favorites(site, post_id) VALUES (?1, ?2)",
                params![site.name(), id],
            )
            .unwrap();
    }
    #[tokio::test]
    async fn slow_export_does_not_block_sqlite_and_cancelled_call_keeps_actual_writer_capacity() {
        let directory = TestDirectory::new();
        let storage = Storage::start(directory.0.join("data")).unwrap();
        let destination = directory.0.join("exports");
        let mut releases = Vec::new();
        let mut remaining = None;
        for index in 0..2 {
            let copy = storage.clone();
            let output = destination.clone();
            let (entered, ready) = mpsc::channel();
            let (release, held) = mpsc::channel();
            releases.push(release);
            let pending = tokio::spawn(async move {
                copy.export_with(move |archive| {
                    entered.send(()).unwrap();
                    held.recv_timeout(Duration::from_secs(5)).unwrap();
                    export_file::save(&output, archive)
                })
                .await
            });
            tokio::task::spawn_blocking(move || {
                ready.recv_timeout(Duration::from_secs(2)).unwrap()
            })
            .await
            .unwrap();
            tokio::time::timeout(Duration::from_millis(500), storage.settings())
                .await
                .unwrap()
                .unwrap();
            assert!(!destination.exists());
            if index == 0 {
                pending.abort();
                assert!(pending.await.unwrap_err().is_cancelled());
                assert_eq!(storage.exports.available_permits(), 1);
            } else {
                remaining = Some(pending);
            }
        }
        assert_eq!(storage.exports.available_permits(), 0);
        let forbidden = directory.0.join("not-created");
        assert_eq!(
            storage
                .export_favorites(forbidden.clone())
                .await
                .unwrap_err()
                .code,
            "export_busy"
        );
        assert!(!forbidden.exists());
        for release in releases {
            release.send(()).unwrap();
        }
        remaining.unwrap().await.unwrap().unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while storage.exports.available_permits() != 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let files: Vec<_> = std::fs::read_dir(destination).unwrap().collect();
        assert_eq!(files.len(), 2);
        for file in files {
            let path = file.unwrap().path();
            assert_eq!(path.extension(), Some(std::ffi::OsStr::new("json")));
            let json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(json["items"].as_array().unwrap().len(), 0);
        }
    }

    #[tokio::test]
    async fn unavailable_worker_never_opens_business_data_but_can_verify_published_snapshots() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        database.save_rating(Rating::Safe).unwrap();
        let snapshots = directory.0.join("snapshots");
        let receipt = database.create_snapshot(&snapshots).unwrap();
        drop(database);
        let source = std::fs::read(directory.database()).unwrap();
        let storage =
            Storage::start_unavailable(AppError::new("recovery_selection_file", "test blocked"))
                .unwrap();
        let clone = storage.clone();
        assert_eq!(
            storage.settings().await.unwrap_err().code,
            "recovery_selection_file"
        );
        assert_eq!(
            clone.save_rating(Rating::Explicit).await.unwrap_err().code,
            "recovery_selection_file"
        );
        let forbidden = directory.0.join("must-not-create");
        assert_eq!(
            storage
                .create_snapshot(forbidden.clone())
                .await
                .unwrap_err()
                .code,
            "recovery_selection_file"
        );
        assert_eq!(
            storage
                .export_favorites(forbidden.clone())
                .await
                .unwrap_err()
                .code,
            "recovery_selection_file"
        );
        assert!(!forbidden.exists());
        assert_eq!(
            storage
                .snapshots(snapshots.clone())
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        let verified = storage
            .verify_snapshot(snapshots, receipt.manifest.clone())
            .await
            .unwrap();
        assert_eq!(verified.manifest.sha256, receipt.manifest.sha256);
        assert_eq!(std::fs::read(directory.database()).unwrap(), source);
        assert!(!directory.0.join("wallpaper.sqlite3").exists());
    }

    #[test]
    fn last_search_reopens_normalized_at_first_page_with_global_rating() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        assert!(database.settings().unwrap().last_search.is_none());
        let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 9, 24);
        spec.tags = vec!["landscape".into(), "landscape".into()];
        database.save_search(spec).unwrap();
        database.save_rating(Rating::Safe).unwrap();
        drop(database);
        let mut database = Database::open(&directory.database()).unwrap();
        let saved = database.settings().unwrap().last_search.unwrap();
        assert_eq!(saved.page, 1);
        assert_eq!(saved.rating, Rating::Safe);
        assert_eq!(saved.tags, vec!["landscape"]);
        let mut invalid = saved.clone();
        invalid.tags = vec!["rating:e".into()];
        assert_eq!(
            database.save_search(invalid).unwrap_err().code,
            "invalid_input"
        );
        let mut unverified = saved.clone();
        unverified.site = Site::Konachan;
        unverified.tags = vec!["one".into(), "two".into(), "three".into()];
        assert_eq!(
            database.save_search(unverified).unwrap_err().code,
            "query_unverified"
        );
        assert_eq!(database.settings().unwrap().last_search.unwrap(), saved);
        let empty = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
        database.save_search(empty).unwrap();
        assert!(
            database
                .settings()
                .unwrap()
                .last_search
                .unwrap()
                .tags
                .is_empty()
        );
        assert_eq!(database.settings().unwrap().rating, Rating::Safe);
    }

    #[test]
    fn uploader_query_reopens_without_changing_normal_query_serialization() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        database.save_rating(Rating::Safe).unwrap();
        let mut spec = SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24);
        assert!(
            serde_json::to_value(&spec)
                .unwrap()
                .get("uploader")
                .is_none()
        );
        spec.uploader = Some("sample_uploader".into());
        database.save_search(spec.clone()).unwrap();
        drop(database);
        let database = Database::open(&directory.database()).unwrap();
        assert_eq!(database.settings().unwrap().last_search, Some(spec));
    }

    #[test]
    fn popular_home_and_last_query_survive_restart_with_global_rating_and_calendar_date() {
        use crate::core::query::{CalendarDate, CalendarPeriod, Discovery};
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        let mut spec = SearchSpec::new(Site::Yandere, Rating::Explicit, 1, 40);
        spec.discovery = Discovery::Calendar {
            period: CalendarPeriod::Week,
            date: CalendarDate {
                year: 2026,
                month: 10,
                day: 10,
            },
        };
        database.save_search(spec.clone()).unwrap();
        let saved = database
            .change_saved_search(searches::SavedSearchAction::Create {
                name: "周热门".into(),
                spec: spec.clone(),
            })
            .unwrap();
        database
            .change_saved_search(searches::SavedSearchAction::SetHome {
                id: Some(saved[0].id),
            })
            .unwrap();
        database.save_rating(Rating::Safe).unwrap();
        drop(database);
        let database = Database::open(&directory.database()).unwrap();
        let settings = database.settings().unwrap();
        for restored in [settings.home_search.unwrap(), settings.last_search.unwrap()] {
            assert_eq!(restored.discovery, spec.discovery);
            assert_eq!(restored.rating, Rating::Safe);
            assert_eq!(restored.limit, 40);
            assert_eq!(restored.page, 1);
        }
        assert_eq!(database.saved_searches().unwrap()[0].spec, spec);
    }

    #[test]
    fn version_three_search_migration_preserves_business_and_display_data() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..3]).unwrap();
        connection
            .execute("UPDATE settings SET rating='safe', theme='dark'", [])
            .unwrap();
        add_post(&connection, Site::Yandere, 42, "safe");
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let database = Database { connection };
        let settings = database.settings().unwrap();
        assert!(settings.last_search.is_none());
        assert_eq!(settings.rating, Rating::Safe);
        assert_eq!(settings.display.theme, Theme::Dark);
        assert_eq!(
            database
                .favorite_page(Site::Yandere, Rating::All, None, 24)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn corrupt_search_is_reported_and_not_deleted() {
        let directory = TestDirectory::new();
        let database = Database::open(&directory.database()).unwrap();
        database
            .connection
            .execute("UPDATE settings SET last_search='broken'", [])
            .unwrap();
        assert_eq!(database.settings().unwrap_err().code, "storage_contract");
        assert!(
            database
                .connection
                .execute(
                    "UPDATE settings SET last_search=?1",
                    params!["x".repeat(8193)]
                )
                .is_err()
        );
        drop(database);
        let before = std::fs::read(directory.database()).unwrap();
        let error = match Database::open(&directory.database()) {
            Ok(_) => panic!("坏查询不得越过启动预检"),
            Err(error) => error,
        };
        assert_eq!(error.code, "storage_contract");
        assert_eq!(std::fs::read(directory.database()).unwrap(), before);
        let readonly = Connection::open_with_flags(
            directory.database(),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let raw: String = readonly
            .query_row("SELECT last_search FROM settings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(raw, "broken");
    }

    #[tokio::test]
    async fn storage_thread_search_and_rating_remain_independent() {
        let directory = TestDirectory::new();
        let storage = Storage::start(directory.0.join("worker")).unwrap();
        let mut spec = SearchSpec::new(Site::Yandere, Rating::Explicit, 2, 24);
        spec.excluded_tags = vec!["landscape".into()];
        storage.save_search(spec).await.unwrap();
        storage.save_rating(Rating::Safe).await.unwrap();
        let settings = storage.settings().await.unwrap();
        assert_eq!(settings.rating, Rating::Safe);
        let saved = settings.last_search.unwrap();
        assert_eq!(saved.page, 1);
        assert_eq!(saved.rating, Rating::Safe);
        assert_eq!(saved.excluded_tags, vec!["landscape"]);
    }

    #[test]
    fn default_all_and_each_rating_survive_reopen() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        assert_eq!(database.settings().unwrap().rating, Rating::All);
        for rating in [
            Rating::Safe,
            Rating::Questionable,
            Rating::Explicit,
            Rating::All,
        ] {
            database.save_rating(rating).unwrap();
            drop(database);
            database = Database::open(&directory.database()).unwrap();
            assert_eq!(database.settings().unwrap().rating, rating);
        }
    }

    #[test]
    fn display_defaults_and_all_choices_survive_reopen_without_changing_rating() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        assert_eq!(
            database.settings().unwrap().display,
            DisplayPreferences {
                show_info: true,
                glass: true,
                theme: Theme::System,
                density: Density::Standard
            }
        );
        database.save_rating(Rating::Safe).unwrap();
        for theme in [Theme::System, Theme::Light, Theme::Dark] {
            for density in [Density::Compact, Density::Standard, Density::Spacious] {
                for show_info in [false, true] {
                    let display = DisplayPreferences {
                        show_info,
                        glass: !show_info,
                        theme,
                        density,
                    };
                    database.save_display(display.clone()).unwrap();
                    drop(database);
                    database = Database::open(&directory.database()).unwrap();
                    let settings = database.settings().unwrap();
                    assert_eq!(settings.rating, Rating::Safe);
                    assert_eq!(settings.display, display);
                    assert_eq!(database.save_rating(Rating::Safe).unwrap().display, display);
                }
            }
        }
    }

    #[test]
    fn version_two_display_migration_preserves_rating_favorites_and_private_records() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..2]).unwrap();
        connection
            .execute("UPDATE settings SET rating='questionable'", [])
            .unwrap();
        add_post(&connection, Site::Yandere, 42, "safe");
        connection
            .execute(
                "INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere', 1, 42, 3, NULL)",
                [],
            )
            .unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let database = Database { connection };
        let settings = database.settings().unwrap();
        assert_eq!(settings.rating, Rating::Questionable);
        assert_eq!(settings.display.density, Density::Standard);
        assert_eq!(
            database
                .favorite_page(Site::Yandere, Rating::All, None, 24)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            database
                .connection
                .query_row("SELECT my_vote FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            3
        );
    }

    #[test]
    fn display_input_and_database_constraints_reject_invalid_preferences() {
        for invalid in [
            r#"{"showInfo":true,"theme":"unknown","density":"standard"}"#,
            r#"{"showInfo":true,"theme":"system","density":"unknown"}"#,
            r#"{"showInfo":1,"theme":"system","density":"standard"}"#,
            r#"{"showInfo":true,"theme":"system","density":"standard","path":"other"}"#,
            r#"{"showInfo":true,"glass":1,"theme":"system","density":"standard"}"#,
        ] {
            assert!(serde_json::from_str::<DisplayPreferences>(invalid).is_err());
        }
        let directory = TestDirectory::new();
        let database = Database::open(&directory.database()).unwrap();
        for sql in [
            "UPDATE settings SET theme='other'",
            "UPDATE settings SET density='other'",
            "UPDATE settings SET show_info=2",
            "UPDATE settings SET glass=2",
        ] {
            assert!(database.connection.execute(sql, []).is_err());
        }
        assert_eq!(database.settings().unwrap().display.theme, Theme::System);
    }

    #[test]
    fn glass_migration_preserves_existing_display_and_old_requests_default_enabled() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..21]).unwrap();
        connection
            .execute_batch(
                "UPDATE settings SET rating='safe',theme='dark',density='compact',show_info=0",
            )
            .unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let database = Database { connection };
        let settings = database.settings().unwrap();
        assert!(settings.display.glass);
        assert!(!settings.display.show_info);
        assert_eq!(settings.rating, Rating::Safe);
        assert_eq!(settings.display.theme, Theme::Dark);
        assert_eq!(settings.display.density, Density::Compact);
        let legacy: DisplayPreferences =
            serde_json::from_str(r#"{"showInfo":true,"theme":"system","density":"standard"}"#)
                .unwrap();
        assert!(legacy.glass);
    }

    #[test]
    fn upgrade_is_idempotent_and_preserves_existing_business_data() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..1]).unwrap();
        connection
            .execute("UPDATE settings SET rating='explicit'", [])
            .unwrap();
        add_post(&connection, Site::Yandere, 1, "safe");
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let database = Database { connection };
        assert_eq!(database.settings().unwrap().rating, Rating::Explicit);
        assert_eq!(
            database
                .favorite_page(Site::Yandere, Rating::All, None, 24)
                .unwrap()
                .len(),
            1
        );
        let version: i64 = database
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
    }

    #[test]
    fn failed_migration_rolls_back_schema_data_and_version_together() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..1]).unwrap();
        connection
            .execute("UPDATE settings SET rating='safe'", [])
            .unwrap();
        let broken = [
            MIGRATIONS[0],
            "CREATE TABLE partial(id INTEGER); UPDATE settings SET rating='explicit'; SELECT nonexistent FROM missing;",
        ];
        assert!(migrate(&mut connection, &broken).is_err());
        assert!(!connection.table_exists(None, "partial").unwrap());
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            connection
                .query_row("SELECT rating FROM settings", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "safe"
        );
    }

    #[test]
    fn newer_and_corrupt_files_are_preserved_without_reset() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        database.save_rating(Rating::Explicit).unwrap();
        database
            .connection
            .pragma_update(None, "user_version", 99)
            .unwrap();
        drop(database);
        assert_eq!(
            Database::open(&directory.database()).err().unwrap().code,
            "database_newer"
        );
        let connection = Connection::open(directory.database()).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            99
        );
        assert_eq!(
            connection
                .query_row("SELECT rating FROM settings", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "explicit"
        );
        drop(connection);
        let corrupt = directory.0.join("corrupt.sqlite3");
        let bytes = b"existing invalid database data";
        std::fs::write(&corrupt, bytes).unwrap();
        assert!(Database::open(&corrupt).is_err());
        assert_eq!(std::fs::read(corrupt).unwrap(), bytes);
    }

    #[test]
    fn account_keys_do_not_alias_and_remote_removal_keeps_local_favorites() {
        let directory = TestDirectory::new();
        let database = Database::open(&directory.database()).unwrap();
        add_post(&database.connection, Site::Yandere, 42, "safe");
        for (site, account, score) in [("yandere", 1, 3), ("yandere", 2, 1), ("konachan", 1, 0)] {
            database
                .connection
                .execute(
                    "INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES (?1, ?2, 42, ?3, NULL)",
                    params![site, account, score],
                )
                .unwrap();
        }
        database
            .connection
            .execute(
                "DELETE FROM account_mirror WHERE site='yandere' AND remote_user_id=1",
                [],
            )
            .unwrap();
        let count: i64 = database
            .connection
            .query_row("SELECT count(*) FROM account_mirror", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            database
                .favorite_page(Site::Yandere, Rating::All, None, 24)
                .unwrap()
                .len(),
            1
        );
        assert!(
            database
                .connection
                .execute(
                    "INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere', 0, 42, 3, 1)",
                    []
                )
                .is_err()
        );
        assert!(
            database
                .connection
                .execute(
                    "INSERT INTO local_favorites(site, post_id) VALUES ('yandere', 999)",
                    []
                )
                .is_err()
        );
    }

    #[test]
    fn keyset_pages_are_bounded_disjoint_and_rating_filtered() {
        let directory = TestDirectory::new();
        let database = Database::open(&directory.database()).unwrap();
        for id in 1..=70 {
            add_post(
                &database.connection,
                Site::Yandere,
                id,
                if id % 2 == 0 { "safe" } else { "unknown" },
            );
        }
        add_post(&database.connection, Site::Konachan, 70, "safe");
        let first = database
            .favorite_page(Site::Yandere, Rating::Safe, None, 24)
            .unwrap();
        assert_eq!(first.len(), 24);
        let next = database
            .favorite_page(
                Site::Yandere,
                Rating::Safe,
                Some(first.last().unwrap().favorite_id),
                24,
            )
            .unwrap();
        assert_eq!(next.len(), 11);
        assert!(first.iter().chain(&next).all(|item| item.post_id % 2 == 0));
        assert!(first.iter().all(|item| !next.contains(item)));
        assert_eq!(
            database
                .favorite_page(Site::Konachan, Rating::All, None, 24)
                .unwrap()
                .len(),
            1
        );
        assert!(
            database
                .favorite_page(Site::Yandere, Rating::All, None, 49)
                .is_err()
        );
        assert!(
            database
                .favorite_page(Site::Yandere, Rating::All, Some(0), 24)
                .is_err()
        );
        let plan: String = database.connection.query_row("EXPLAIN QUERY PLAN SELECT favorite_id FROM local_favorites WHERE site='yandere' AND favorite_id<99 ORDER BY favorite_id DESC LIMIT 24", [], |row| row.get(3)).unwrap();
        assert!(plan.contains("local_favorites_site_page"));
    }

    #[tokio::test]
    async fn saved_search_worker_rejects_invalid_actions_and_keeps_settings_independent() {
        let directory = TestDirectory::new();
        let storage = Storage::start(directory.0.join("search-worker")).unwrap();
        assert!(storage.saved_searches().await.unwrap().is_empty());
        storage.save_rating(Rating::Safe).await.unwrap();
        let spec = SearchSpec::new(Site::Yandere, Rating::Explicit, 9, 48);
        let result = storage
            .change_saved_search(SavedSearchAction::Create {
                name: "全部".into(),
                spec,
            })
            .await
            .unwrap();
        assert_eq!(result[0].spec.page, 1);
        assert_eq!(result[0].spec.rating, Rating::Explicit);
        assert_eq!(storage.settings().await.unwrap().rating, Rating::Safe);
        assert_eq!(
            storage
                .change_saved_search(SavedSearchAction::Delete { id: 0 })
                .await
                .unwrap_err()
                .code,
            "invalid_input"
        );
        assert_eq!(storage.saved_searches().await.unwrap(), result);
    }

    fn query_tag(tag: &str) -> SearchSpec {
        let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 2, 24);
        spec.tags = vec![tag.into()];
        spec
    }

    #[tokio::test]
    async fn versioned_query_late_and_duplicate_saves_do_not_replace_settings_or_history() {
        let directory = TestDirectory::new();
        let storage = Storage::start(directory.0.join("query-versioned")).unwrap();
        storage
            .save_search_versioned(query_tag("newer"), 20)
            .await
            .unwrap();
        for (tag, generation) in [("older", 10), ("duplicate", 20)] {
            let result = storage
                .save_search_versioned(query_tag(tag), generation)
                .await
                .unwrap();
            assert_eq!(result.last_search.unwrap().tags, ["newer"]);
        }
        let history = storage
            .search_history(HistoryQuery {
                before: None,
                limit: 20,
            })
            .await
            .unwrap();
        assert_eq!(history.items.len(), 1);
        assert_eq!(history.items[0].spec.tags, ["newer"]);
        assert_eq!(history.items[0].spec.page, 1);
    }

    #[tokio::test]
    async fn versioned_query_invalid_generation_or_spec_never_poison_worker_watermark() {
        let directory = TestDirectory::new();
        let storage = Storage::start(directory.0.join("query-invalid")).unwrap();
        for generation in [0, 9_007_199_254_740_992, u64::MAX] {
            assert_eq!(
                storage
                    .save_search_versioned(query_tag("invalid"), generation)
                    .await
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        let mut invalid = query_tag("invalid");
        invalid.tags = vec!["a".into(), "b".into(), "c".into()];
        assert!(
            storage
                .save_search_versioned(invalid.clone(), 100)
                .await
                .is_err()
        );
        storage
            .save_search_versioned(query_tag("valid"), 1)
            .await
            .unwrap();
        assert!(storage.save_search_versioned(invalid, 1).await.is_err());
        assert_eq!(
            storage.settings().await.unwrap().last_search.unwrap().tags,
            ["valid"]
        );
    }

    #[tokio::test]
    async fn versioned_query_failed_transaction_does_not_advance_generation() {
        let directory = TestDirectory::new();
        let path = directory.0.join("query-failed");
        let storage = Storage::start(path.clone()).unwrap();
        storage.settings().await.unwrap();
        let external = Connection::open(path.join("wallpaper.sqlite3")).unwrap();
        external.execute_batch("CREATE TRIGGER reject_query BEFORE UPDATE OF last_search ON settings BEGIN SELECT RAISE(ABORT, 'synthetic'); END;").unwrap();
        assert_eq!(
            storage
                .save_search_versioned(query_tag("rejected"), 100)
                .await
                .unwrap_err()
                .code,
            "storage"
        );
        external
            .execute_batch("DROP TRIGGER reject_query;")
            .unwrap();
        assert_eq!(
            storage
                .save_search_versioned(query_tag("recovered"), 1)
                .await
                .unwrap()
                .last_search
                .unwrap()
                .tags,
            ["recovered"]
        );
        assert_eq!(
            storage
                .search_history(HistoryQuery {
                    before: None,
                    limit: 20
                })
                .await
                .unwrap()
                .items
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn versioned_query_clones_share_watermark_and_independent_workers_do_not() {
        let directory = TestDirectory::new();
        let first = Storage::start(directory.0.join("query-first")).unwrap();
        let clone = first.clone();
        first
            .save_search_versioned(query_tag("first"), 20)
            .await
            .unwrap();
        assert_eq!(
            clone
                .save_search_versioned(query_tag("stale"), 19)
                .await
                .unwrap()
                .last_search
                .unwrap()
                .tags,
            ["first"]
        );
        let second = Storage::start(directory.0.join("query-second")).unwrap();
        assert_eq!(
            second
                .save_search_versioned(query_tag("second"), 1)
                .await
                .unwrap()
                .last_search
                .unwrap()
                .tags,
            ["second"]
        );
        assert_eq!(
            first.settings().await.unwrap().last_search.unwrap().tags,
            ["first"]
        );
    }

    #[tokio::test]
    async fn versioned_query_reopen_resets_watermark_and_preserves_business_data() {
        let directory = TestDirectory::new();
        let path = directory.0.join("query-reopen");
        let storage = Storage::start(path.clone()).unwrap();
        storage.save_rating(Rating::Safe).await.unwrap();
        storage
            .change_saved_search(SavedSearchAction::Create {
                name: "保留".into(),
                spec: query_tag("saved"),
            })
            .await
            .unwrap();
        storage
            .save_search_versioned(query_tag("before"), 1000)
            .await
            .unwrap();
        drop(storage);
        let reopened = Storage::start(path).unwrap();
        assert_eq!(reopened.settings().await.unwrap().rating, Rating::Safe);
        assert_eq!(reopened.saved_searches().await.unwrap().len(), 1);
        assert_eq!(
            reopened
                .save_search_versioned(query_tag("after"), 1)
                .await
                .unwrap()
                .last_search
                .unwrap()
                .tags,
            ["after"]
        );
    }

    #[test]
    fn saved_search_crud_order_and_reopen_preserve_identity_and_query() {
        use searches::MoveDirection;
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        for name in [" A ", "B", "C"] {
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: name.into(),
                    spec: SearchSpec::new(Site::Yandere, Rating::Safe, 4, 24),
                })
                .unwrap();
        }
        let original = database.saved_searches().unwrap();
        let b = original[1].id;
        database
            .change_saved_search(SavedSearchAction::Rename {
                id: b,
                name: "新名称".into(),
            })
            .unwrap();
        let mut changed = SearchSpec::new(Site::Yandere, Rating::All, 9, 48);
        changed.tags = vec!["tattoo".into()];
        changed.aspect_ratio = Some(crate::core::query::Range {
            min: Some(0.5),
            max: Some(2.0),
        });
        changed.width = Some(crate::core::query::Range {
            min: Some(2400),
            max: Some(4000),
        });
        changed.height = Some(crate::core::query::Range {
            min: Some(2000),
            max: Some(4100),
        });
        changed.aggregate_score = Some(crate::core::query::Range {
            min: Some(3),
            max: Some(11),
        });
        changed.excluded_tags = vec!["genshin_impact".into()];
        database
            .change_saved_search(SavedSearchAction::Replace {
                id: b,
                spec: changed.clone(),
            })
            .unwrap();
        let reordered = database
            .change_saved_search(SavedSearchAction::Move {
                id: b,
                direction: MoveDirection::Up,
            })
            .unwrap();
        changed.page = 1;
        assert_eq!(reordered[0].spec, changed);
        assert_eq!(reordered[0].id, b);
        assert_eq!(reordered[0].name, "新名称");
        assert_eq!(
            database
                .change_saved_search(SavedSearchAction::Move {
                    id: b,
                    direction: MoveDirection::Up
                })
                .unwrap(),
            reordered
        );
        drop(database);
        let mut database = Database::open(&directory.database()).unwrap();
        assert_eq!(database.saved_searches().unwrap(), reordered);
        database
            .change_saved_search(SavedSearchAction::Delete { id: original[0].id })
            .unwrap();
        let last = database
            .change_saved_search(SavedSearchAction::Move {
                id: b,
                direction: MoveDirection::Down,
            })
            .unwrap();
        assert_eq!(
            last.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![original[2].id, b]
        );
        assert_eq!(
            database
                .change_saved_search(SavedSearchAction::Delete { id: original[0].id })
                .unwrap_err()
                .code,
            "saved_search_missing"
        );
        assert_eq!(database.saved_searches().unwrap(), last);
    }
    #[test]
    fn saved_search_batch_delete_is_atomic_and_preserves_home_and_large_ids() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        for name in ["A", "B", "C"] {
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: name.into(),
                    spec: query_tag(name),
                })
                .unwrap();
        }
        let base = 9_007_199_254_741_000_i64;
        database
            .connection
            .execute("UPDATE saved_searches SET search_id=search_id+?1", [base])
            .unwrap();
        let rows = database.saved_searches().unwrap();
        database
            .change_saved_search(SavedSearchAction::SetHome {
                id: Some(rows[1].id),
            })
            .unwrap();
        let before = database.saved_searches().unwrap();
        let reversed_ids: Vec<_> = before.iter().rev().map(|item| item.id).collect();
        let ordered = database
            .change_saved_search(SavedSearchAction::Reorder {
                ids: reversed_ids.clone(),
            })
            .unwrap();
        assert_eq!(
            ordered.iter().map(|item| item.id).collect::<Vec<_>>(),
            reversed_ids
        );
        assert_eq!(
            ordered.iter().find(|item| item.is_home).unwrap().id,
            rows[1].id
        );
        assert!(
            database
                .change_saved_search(SavedSearchAction::Reorder {
                    ids: vec![rows[0].id]
                })
                .is_err()
        );
        database
            .change_saved_search(SavedSearchAction::Reorder {
                ids: before.iter().map(|item| item.id).collect(),
            })
            .unwrap();
        for ids in [
            vec![],
            vec![rows[0].id, rows[0].id],
            vec![rows[0].id, base + 100],
            vec![0],
            vec![rows[0].id; 21],
        ] {
            assert!(
                database
                    .change_saved_search(SavedSearchAction::DeleteMany { ids })
                    .is_err()
            );
            assert_eq!(database.saved_searches().unwrap(), before);
        }
        database.connection.execute_batch("CREATE TRIGGER fail_batch_delete BEFORE DELETE ON saved_searches WHEN OLD.name='B' BEGIN SELECT RAISE(ABORT, 'test rollback'); END;").unwrap();
        let ids = vec![rows[0].id, rows[1].id];
        assert!(
            database
                .change_saved_search(SavedSearchAction::DeleteMany { ids: ids.clone() })
                .is_err()
        );
        assert_eq!(database.saved_searches().unwrap(), before);
        database
            .connection
            .execute_batch("DROP TRIGGER fail_batch_delete;")
            .unwrap();
        let wire = serde_json::json!({"kind":"deleteMany","ids":ids.iter().map(i64::to_string).collect::<Vec<_>>()});
        let result = database
            .change_saved_search(serde_json::from_value(wire).unwrap())
            .unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, rows[2].id);
        assert!(!result[0].is_home);
        drop(database);
        assert_eq!(
            Database::open(&directory.database())
                .unwrap()
                .saved_searches()
                .unwrap(),
            result
        );
    }

    #[test]
    fn saved_search_limits_names_and_unverified_specs_leave_records_unchanged() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        let spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
        let first = database
            .change_saved_search(SavedSearchAction::Create {
                name: "已有".into(),
                spec: spec.clone(),
            })
            .unwrap();
        for name in [
            "已有".to_owned(),
            " ".to_owned(),
            "x\n".to_owned(),
            "图".repeat(61),
        ] {
            assert!(
                database
                    .change_saved_search(SavedSearchAction::Create {
                        name,
                        spec: spec.clone()
                    })
                    .is_err()
            );
        }
        let mut unverified = spec.clone();
        unverified.discovery = crate::core::query::Discovery::Random {};
        assert_eq!(
            database
                .change_saved_search(SavedSearchAction::Replace {
                    id: first[0].id,
                    spec: unverified
                })
                .unwrap_err()
                .code,
            "query_unverified"
        );
        assert_eq!(database.saved_searches().unwrap(), first);
        for index in 1..20 {
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: format!("查询{index}"),
                    spec: spec.clone(),
                })
                .unwrap();
        }
        let full = database.saved_searches().unwrap();
        assert_eq!(
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: "第21条".into(),
                    spec: spec.clone()
                })
                .unwrap_err()
                .code,
            "saved_search_limit"
        );
        assert_eq!(database.saved_searches().unwrap(), full);
        database
            .change_saved_search(SavedSearchAction::Delete { id: full[10].id })
            .unwrap();
        assert_eq!(
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: "释放后新增".into(),
                    spec
                })
                .unwrap()
                .len(),
            20
        );
    }

    #[test]
    fn saved_search_migration_preserves_recent_query_and_business_data() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..4]).unwrap();
        let mut database = Database { connection };
        let spec = SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24);
        database
            .connection
            .execute(
                "UPDATE settings SET rating='safe', last_search=?1",
                params![serde_json::to_string(&spec).unwrap()],
            )
            .unwrap();
        add_post(&database.connection, Site::Yandere, 42, "safe");
        database
            .connection
            .execute(
                "INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere', 1, 42, 3, 1)",
                [],
            )
            .unwrap();
        migrate(&mut database.connection, MIGRATIONS).unwrap();
        migrate(&mut database.connection, MIGRATIONS).unwrap();
        assert!(database.saved_searches().unwrap().is_empty());
        assert_eq!(database.settings().unwrap().last_search.unwrap(), spec);
        assert_eq!(
            database
                .favorite_page(Site::Yandere, Rating::Safe, None, 24)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            database
                .connection
                .query_row("SELECT my_vote FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            3
        );
    }

    #[test]
    fn saved_search_corruption_and_sql_failure_roll_back_without_reset() {
        use searches::MoveDirection;
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        for name in ["A", "B"] {
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: name.into(),
                    spec: SearchSpec::new(Site::Yandere, Rating::All, 1, 24),
                })
                .unwrap();
        }
        let before = database.saved_searches().unwrap();
        database.connection.execute_batch("CREATE TRIGGER fail_second BEFORE UPDATE OF position ON saved_searches WHEN OLD.name='A' BEGIN SELECT RAISE(ABORT, 'test failure'); END;").unwrap();
        assert!(
            database
                .change_saved_search(SavedSearchAction::Move {
                    id: before[0].id,
                    direction: MoveDirection::Down
                })
                .is_err()
        );
        assert_eq!(database.saved_searches().unwrap(), before);
        database
            .connection
            .execute_batch(
                "DROP TRIGGER fail_second; UPDATE saved_searches SET spec='broken' WHERE name='A';",
            )
            .unwrap();
        assert_eq!(
            database.saved_searches().unwrap_err().code,
            "storage_contract"
        );
        assert_eq!(
            database
                .change_saved_search(SavedSearchAction::Delete { id: before[0].id })
                .unwrap_err()
                .code,
            "storage_contract"
        );
        let raw: String = database
            .connection
            .query_row(
                "SELECT spec FROM saved_searches WHERE name='A'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(raw, "broken");
    }

    #[test]
    fn saved_search_ipc_rejects_unknown_fields_actions_and_invalid_ids() {
        for raw in [
            r#"{"kind":"delete","id":1,"path":"other"}"#,
            r#"{"kind":"move","id":1,"direction":"other"}"#,
            r#"{"kind":"unknown"}"#,
            r#"{"kind":"setHome","id":1,"extra":true}"#,
            r#"{"kind":"create","name":"A","spec":{"site":"yandere","rating":"all","page":1,"limit":24,"url":"https://other"}}"#,
        ] {
            assert!(serde_json::from_str::<SavedSearchAction>(raw).is_err());
        }
        assert!(
            serde_json::from_str::<SavedSearchAction>(r#"{"kind":"delete","id":-1}"#)
                .unwrap()
                .validate()
                .is_err()
        );
    }

    #[test]
    fn saved_search_large_identity_ipc_preserves_adjacent_rules_and_restart() {
        let directory = TestDirectory::new();
        let mut db = Database::open(&directory.database()).unwrap();
        for name in ["甲", "乙"] {
            db.change_saved_search(SavedSearchAction::Create {
                name: name.into(),
                spec: saved_spec(),
            })
            .unwrap();
        }
        let base = 9_007_199_254_740_992_i64;
        db.connection
            .execute("UPDATE saved_searches SET search_id=search_id+?1", [base])
            .unwrap();
        let rows = db.saved_searches().unwrap();
        let wire = serde_json::to_value(&rows).unwrap();
        assert_eq!(wire[0]["id"], (base + 1).to_string());
        assert_eq!(wire[1]["id"], (base + 2).to_string());
        for id in [base + 1, base + 2, i64::MAX] {
            for kind in ["delete", "setHome"] {
                assert!(
                    serde_json::from_value::<SavedSearchAction>(
                        serde_json::json!({"kind":kind,"id":id})
                    )
                    .is_err()
                );
            }
        }
        let action: SavedSearchAction = serde_json::from_value(
            serde_json::json!({"kind":"rename","id":wire[0]["id"],"name":"新甲"}),
        )
        .unwrap();
        db.change_saved_search(action).unwrap();
        let action: SavedSearchAction =
            serde_json::from_value(serde_json::json!({"kind":"setHome","id":wire[1]["id"]}))
                .unwrap();
        db.change_saved_search(action).unwrap();
        drop(db);
        let mut db = Database::open(&directory.database()).unwrap();
        let rows = db.saved_searches().unwrap();
        assert_eq!(rows[0].id, base + 1);
        assert_eq!(rows[0].name, "新甲");
        assert_eq!(rows[1].id, base + 2);
        assert_eq!(rows[1].name, "乙");
        assert!(rows[1].is_home);
        let action: SavedSearchAction =
            serde_json::from_value(serde_json::json!({"kind":"delete","id":wire[0]["id"]}))
                .unwrap();
        let remaining = db.change_saved_search(action).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, base + 2);
        assert!(remaining[0].is_home);
        assert_eq!(remaining[0].spec, saved_spec());
    }

    #[test]
    fn home_search_tracks_identity_updates_and_reopens_with_global_rating() {
        use searches::MoveDirection;
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        let mut home = saved_spec();
        home.tags = vec!["tattoo".into()];
        for (name, spec) in [("首页", home.clone()), ("最近", saved_spec())] {
            database
                .change_saved_search(SavedSearchAction::Create {
                    name: name.into(),
                    spec,
                })
                .unwrap();
        }
        let id = database.saved_searches().unwrap()[0].id;
        database
            .change_saved_search(SavedSearchAction::SetHome { id: Some(id) })
            .unwrap();
        database
            .change_saved_search(SavedSearchAction::Rename {
                id,
                name: "新首页".into(),
            })
            .unwrap();
        database
            .change_saved_search(SavedSearchAction::Move {
                id,
                direction: MoveDirection::Down,
            })
            .unwrap();
        home.excluded_tags = vec!["genshin_impact".into()];
        database
            .change_saved_search(SavedSearchAction::Replace {
                id,
                spec: home.clone(),
            })
            .unwrap();
        database.save_search(saved_spec()).unwrap();
        database.save_rating(Rating::Safe).unwrap();
        drop(database);
        let mut database = Database::open(&directory.database()).unwrap();
        home.rating = Rating::Safe;
        assert_eq!(database.settings().unwrap().home_search, Some(home));
        let entries = database.saved_searches().unwrap();
        assert!(!entries[0].is_home);
        assert!(entries[1].is_home);
        assert_eq!(entries[1].spec.rating, Rating::All);
        database
            .change_saved_search(SavedSearchAction::SetHome {
                id: Some(entries[0].id),
            })
            .unwrap();
        assert!(database.saved_searches().unwrap()[0].is_home);
        database
            .change_saved_search(SavedSearchAction::SetHome { id: None })
            .unwrap();
        assert!(database.settings().unwrap().home_search.is_none());
        database
            .change_saved_search(SavedSearchAction::SetHome { id: Some(id) })
            .unwrap();
        database
            .change_saved_search(SavedSearchAction::Delete { id })
            .unwrap();
        assert!(database.settings().unwrap().home_search.is_none());
        assert!(database.settings().unwrap().last_search.is_some());
    }

    fn saved_spec() -> SearchSpec {
        SearchSpec::new(Site::Yandere, Rating::All, 1, 24)
    }

    #[tokio::test]
    async fn next_actor_waits_for_old_connection_close_without_blocking_other_directories() {
        let directory = TestDirectory::new();
        let path = directory.0.join("serialized-worker");
        let first = Storage::start(path.clone()).unwrap();
        first.save_rating(Rating::Safe).await.unwrap();
        let (entered, waiting) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let (reply, finished) = oneshot::channel();
        first
            .sender
            .send(Request {
                action: Action::HoldWorker(entered, held),
                reply,
            })
            .unwrap();
        waiting.recv_timeout(Duration::from_secs(1)).unwrap();
        drop(first);
        let second = Storage::start(path).unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(50), second.settings())
                .await
                .is_err()
        );
        let independent = Storage::start(directory.0.join("independent-worker")).unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_millis(500), independent.settings())
                .await
                .unwrap()
                .unwrap()
                .rating,
            Rating::All
        );
        release.send(()).unwrap();
        assert!(matches!(
            finished.await.unwrap().unwrap(),
            Response::WorkerReleased
        ));
        assert_eq!(second.settings().await.unwrap().rating, Rating::Safe);
    }

    #[tokio::test]
    async fn local_favorites_worker_reopens_without_credentials_or_resource_tokens() {
        let directory = TestDirectory::new();
        let path = directory.0.join("favorite-worker");
        let storage = Storage::start(path.clone()).unwrap();
        let post = crate::core::Post {
            site: Site::Yandere,
            post_id: 42,
            width: 1920,
            height: 1080,
            uploader: "作者".into(),
            content_rating: crate::core::ContentRating::Safe,
            aggregate_score: 1,
            tags: vec!["tattoo".into()],
            preview_token: "temporary".into(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: Vec::new(),
        };
        assert!(storage.add_favorite(post).await.unwrap());
        drop(storage);
        let storage = Storage::start(path).unwrap();
        let query = FavoriteQuery {
            site: Site::Yandere,
            rating: Rating::Safe,
            tag: Some("tattoo".into()),
            before: None,
            limit: 24,
        };
        let page = storage.local_favorites(query).await.unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].post_id, 42);
        let json = serde_json::to_string(&page).unwrap();
        assert!(!json.contains("temporary"));
        assert!(!json.contains("previewToken"));
    }

    #[test]
    fn home_search_missing_invalid_and_failed_delete_preserve_selection() {
        let directory = TestDirectory::new();
        let mut database = Database::open(&directory.database()).unwrap();
        let entries = database
            .change_saved_search(SavedSearchAction::Create {
                name: "首页".into(),
                spec: saved_spec(),
            })
            .unwrap();
        let id = entries[0].id;
        database
            .change_saved_search(SavedSearchAction::SetHome { id: Some(id) })
            .unwrap();
        for (invalid, code) in [(0, "invalid_input"), (id + 1, "saved_search_missing")] {
            assert_eq!(
                database
                    .change_saved_search(SavedSearchAction::SetHome { id: Some(invalid) })
                    .unwrap_err()
                    .code,
                code
            );
            assert!(database.saved_searches().unwrap()[0].is_home);
        }
        database.connection.execute_batch("CREATE TRIGGER fail_delete BEFORE DELETE ON saved_searches BEGIN SELECT RAISE(ABORT, 'test failure'); END;").unwrap();
        assert!(
            database
                .change_saved_search(SavedSearchAction::Delete { id })
                .is_err()
        );
        assert!(database.settings().unwrap().home_search.is_some());
        database
            .connection
            .execute_batch("UPDATE saved_searches SET spec='broken';")
            .unwrap();
        assert_eq!(database.settings().unwrap_err().code, "storage_contract");
        assert!(
            database
                .change_saved_search(SavedSearchAction::SetHome { id: None })
                .is_err()
        );
        assert_eq!(
            database
                .connection
                .query_row("SELECT home_search_id FROM settings", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            id
        );
    }

    #[test]
    fn home_search_migration_keeps_saved_searches_and_defaults_to_recent() {
        let directory = TestDirectory::new();
        let mut connection = Connection::open(directory.database()).unwrap();
        migrate(&mut connection, &MIGRATIONS[..5]).unwrap();
        let json = serde_json::to_string(&saved_spec()).unwrap();
        connection
            .execute(
                "INSERT INTO saved_searches(name,spec,position) VALUES ('保留',?1,0)",
                params![json],
            )
            .unwrap();
        connection
            .execute("UPDATE settings SET last_search=?1", params![json])
            .unwrap();
        drop(connection);
        let mut database = Database::open(&directory.database()).unwrap();
        assert!(database.settings().unwrap().home_search.is_none());
        assert_eq!(database.settings().unwrap().last_search, Some(saved_spec()));
        assert_eq!(database.saved_searches().unwrap()[0].name, "保留");
        migrate(&mut database.connection, MIGRATIONS).unwrap();
        assert!(
            database
                .connection
                .execute("UPDATE settings SET home_search_id=999", [])
                .is_err()
        );
    }

    #[tokio::test]
    async fn full_worker_queue_rejects_instead_of_growing() {
        let (sender, _receiver) = mpsc::sync_channel(32);
        for _ in 0..32 {
            let (reply, _) = oneshot::channel();
            sender
                .try_send(Request {
                    action: Action::ReadSettings,
                    reply,
                })
                .unwrap();
        }
        let storage = Storage {
            sender,
            stopping: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            worker: std::sync::Arc::new(std::sync::Mutex::new(None)),
            snapshots: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            exports: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
            identity: std::sync::Arc::new(()),
        };
        assert_eq!(storage.settings().await.unwrap_err().code, "busy");
    }

    #[test]
    fn schema23_query_indexes_upgrade_and_are_selected_by_query_planner() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..22]).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            22
        );
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            23
        );
        let plan = |sql: &str| -> String {
            let mut stmt = connection
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .unwrap();
            stmt.query_map([], |row| row.get::<_, String>(3))
                .unwrap()
                .map(|row| row.unwrap())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let download_plan = plan(
            "SELECT EXISTS(SELECT 1 FROM downloads WHERE destination='/tmp/a.jpg' AND (state IN ('pending','transferring') OR needs_verification=1))",
        );
        assert!(
            download_plan.contains("downloads_destination"),
            "期望命中 downloads_destination 索引，实际计划: {download_plan}"
        );
        let sync_plan = plan(
            "SELECT operation_id FROM sync_operations WHERE state IN ('pending','submitting') AND site='yandere'",
        );
        assert!(
            sync_plan.contains("sync_operations_state_site"),
            "期望命中 sync_operations_state_site 索引，实际计划: {sync_plan}"
        );
        let view_plan = plan(
            "SELECT history_id,site,post_id,snapshot FROM view_history WHERE site='yandere' AND history_id<100 ORDER BY history_id DESC LIMIT 201",
        );
        assert!(
            view_plan.contains("view_history_site_page"),
            "期望命中 view_history_site_page 索引，实际计划: {view_plan}"
        );
    }
}
