use crate::core::{AppError, Rating, Site};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::mpsc, time::Duration};
use tokio::sync::oneshot;

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001-local.sql"),
    include_str!("../migrations/002-private-tasks.sql"),
    include_str!("../migrations/003-display.sql"),
];

fn storage_error(_: rusqlite::Error) -> AppError {
    // 数据库错误可能携带路径或数据，不进入 IPC／日志。
    AppError::new("storage", "本地数据库不可用，原数据已保留")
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
    pub theme: Theme,
    pub density: Density,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub rating: Rating,
    pub display: DisplayPreferences,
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
        let mut connection = Connection::open(path).map_err(storage_error)?;
        connection
            .busy_timeout(Duration::from_millis(250))
            .map_err(storage_error)?;
        connection
            .execute_batch("PRAGMA foreign_keys=ON;")
            .map_err(storage_error)?;
        migrate(&mut connection, MIGRATIONS)?;
        connection
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
            .map_err(storage_error)?;
        Ok(Self { connection })
    }

    pub fn settings(&self) -> Result<Settings, AppError> {
        let (name, show_info, theme, density): (String, bool, String, String) = self
            .connection
            .query_row(
                "SELECT rating, show_info, theme, density FROM settings WHERE singleton=1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(storage_error)?;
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
        Ok(Settings {
            rating,
            display: DisplayPreferences {
                show_info,
                theme,
                density,
            },
        })
    }

    pub fn save_rating(&mut self, rating: Rating) -> Result<Settings, AppError> {
        let name = match rating {
            Rating::All => "all",
            Rating::Safe => "safe",
            Rating::Questionable => "questionable",
            Rating::Explicit => "explicit",
        };
        let tx = self.connection.transaction().map_err(storage_error)?;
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
        let tx = self.connection.transaction().map_err(storage_error)?;
        if tx
            .execute(
                "UPDATE settings SET show_info=?1, theme=?2, density=?3 WHERE singleton=1",
                params![display.show_info, theme, density],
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
    ReadSettings,
    SaveRating(Rating),
    SaveDisplay(DisplayPreferences),
}
struct Request {
    action: Action,
    reply: oneshot::Sender<Result<Settings, AppError>>,
}

/// 单连接专用线程及有界队列，不在 UI 或异步执行器上运行 SQLite。
pub struct Storage {
    sender: mpsc::SyncSender<Request>,
}

impl Storage {
    pub fn start(directory: PathBuf) -> Result<Self, AppError> {
        let (sender, receiver) = mpsc::sync_channel::<Request>(32);
        std::thread::Builder::new()
            .name("wallpaper-storage".into())
            .spawn(move || {
                let mut database = std::fs::create_dir_all(&directory)
                    .map_err(|_| AppError::new("storage", "无法创建应用数据目录"))
                    .and_then(|()| Database::open(&directory.join("wallpaper.sqlite3")));
                while let Ok(request) = receiver.recv() {
                    let result = match &mut database {
                        Ok(database) => match request.action {
                            Action::ReadSettings => database.settings(),
                            Action::SaveRating(rating) => database.save_rating(rating),
                            Action::SaveDisplay(display) => database.save_display(display),
                        },
                        Err(error) => Err(error.clone()),
                    };
                    let _ = request.reply.send(result);
                }
            })
            .map_err(|_| AppError::new("storage", "无法启动本地数据线程"))?;
        Ok(Self { sender })
    }

    async fn request(&self, action: Action) -> Result<Settings, AppError> {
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
        self.request(Action::ReadSettings).await
    }
    pub async fn save_rating(&self, rating: Rating) -> Result<Settings, AppError> {
        self.request(Action::SaveRating(rating)).await
    }
    pub async fn save_display(&self, display: DisplayPreferences) -> Result<Settings, AppError> {
        self.request(Action::SaveDisplay(display)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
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
            std::fs::remove_dir_all(&self.0).unwrap();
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
                "INSERT INTO account_mirror VALUES ('yandere', 1, 42, 3, NULL)",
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
        ] {
            assert!(serde_json::from_str::<DisplayPreferences>(invalid).is_err());
        }
        let directory = TestDirectory::new();
        let database = Database::open(&directory.database()).unwrap();
        for sql in [
            "UPDATE settings SET theme='other'",
            "UPDATE settings SET density='other'",
            "UPDATE settings SET show_info=2",
        ] {
            assert!(database.connection.execute(sql, []).is_err());
        }
        assert_eq!(database.settings().unwrap().display.theme, Theme::System);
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
        assert_eq!(version, 3);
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
                    "INSERT INTO account_mirror VALUES (?1, ?2, 42, ?3, NULL)",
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
                    "INSERT INTO account_mirror VALUES ('yandere', 0, 42, 3, 1)",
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
        let storage = Storage { sender };
        assert_eq!(storage.settings().await.unwrap_err().code, "busy");
    }
}
