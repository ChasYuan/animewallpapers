//! 目录／正文由Rust下载协调器提供，不接受IPC路径或URL。
use super::{Database, Storage, storage_error};
use crate::core::image::FileFormat;
use crate::core::{AppError, Site};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
mod history;
pub use history::DownloadHistoryReview;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub task_id: i64,
    pub site: Site,
    pub post_id: u64,
    pub destination: String,
    pub variant: String,
    pub format: FileFormat,
    pub state: String,
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub revision: i64,
    pub expected_bytes: u64,
    pub committed_bytes: u64,
    pub sha256: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub needs_verification: bool,
    pub error_code: Option<String>,
}
impl DownloadTask {
    pub fn filename(&self) -> Result<String, AppError> {
        self.file_limits()?;
        if self.post_id == 0 || self.post_id > 9_007_199_254_740_991 {
            return Err(invalid());
        }
        let legacy = format!(
            "{}-{}-{}.{}",
            self.site.name(),
            self.post_id,
            self.variant,
            self.format.extension()
        );
        let name = std::path::Path::new(&self.destination)
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(invalid)?;
        let prefix = match self.site {
            Site::Yandere => format!("yande.re {} ", self.post_id),
            Site::Konachan => format!("Konachan.com - {} ", self.post_id),
        };
        let preview_hash = self.variant == "preview"
            && name.strip_suffix(".jpg").is_some_and(|stem| {
                stem.len() == 32 && stem.bytes().all(|c| c.is_ascii_hexdigit())
            });
        if name.starts_with(&prefix) || preview_hash {
            crate::downloads::validate_filename(name, self.format)?;
            Ok(name.to_owned())
        } else {
            Ok(legacy)
        }
    }
    pub fn file_limits(&self) -> Result<(u64, u32, u64), AppError> {
        if self.format != FileFormat::Jpeg && self.variant != "original" {
            return Err(AppError::new(
                "download_legacy",
                "此任务格式不属于已验证变体",
            ));
        }
        match self.variant.as_str() {
            "preview" => Ok((
                crate::providers::MAX_PREVIEW_BYTES as u64,
                4096,
                4096 * 4096,
            )),
            "sample" | "jpeg" | "original" if crate::sites::capabilities(self.site).images => Ok((
                if self.variant == "original" {
                    crate::providers::sample::MAX_ORIGINAL_BYTES as u64
                } else if self.variant == "jpeg" {
                    crate::providers::sample::MAX_JPEG_BYTES as u64
                } else {
                    crate::providers::sample::MAX_SAMPLE_BYTES as u64
                },
                crate::providers::sample::MAX_SAMPLE_DIMENSION,
                crate::providers::sample::MAX_SAMPLE_PIXELS,
            )),
            _ => Err(AppError::new(
                "download_legacy",
                "下载变体尚未验证，原记录保留",
            )),
        }
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadPage {
    pub items: Vec<DownloadTask>,
    #[serde(serialize_with = "super::ipc_integer::serialize_option")]
    pub next_before: Option<i64>,
}
pub(crate) enum Action {
    Create(Site, u64, String),
    CreateVariant(Site, u64, String, String),
    CreateFormat(Site, u64, String, String, FileFormat),
    Page(Option<i64>, u32),
    Get(i64),
    Find(i64),
    Prepare(DownloadTask, u64, String, u32, u32),
    Finish(DownloadTask, bool, Option<String>),
    Absent(DownloadTask),
    ReviewHistory(Option<i64>),
    ClearHistory(Vec<DownloadTask>),
}
#[derive(Debug)]
pub(crate) enum Response {
    Task(DownloadTask),
    Found(Option<DownloadTask>),
    Page(DownloadPage),
    History(Vec<DownloadTask>),
    Cleared(u32),
}
fn invalid() -> AppError {
    AppError::new("invalid_input", "下载任务参数无效")
}
pub(super) fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadTask> {
    let site: String = row.get(1)?;
    let site = match site.as_str() {
        "yandere" => Site::Yandere,
        "konachan" => Site::Konachan,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(DownloadTask {
        task_id: row.get(0)?,
        site,
        post_id: u64::try_from(row.get::<_, i64>(2)?).map_err(|_| rusqlite::Error::InvalidQuery)?,
        destination: row.get(3)?,
        variant: row.get(13)?,
        format: match row.get::<_, String>(14)?.as_str() {
            "jpeg" => FileFormat::Jpeg,
            "png" => FileFormat::Png,
            _ => return Err(rusqlite::Error::InvalidQuery),
        },
        state: row.get(4)?,
        revision: row.get(5)?,
        expected_bytes: u64::try_from(row.get::<_, i64>(6)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        committed_bytes: u64::try_from(row.get::<_, i64>(7)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        sha256: row.get(8)?,
        width: row.get(9)?,
        height: row.get(10)?,
        needs_verification: row.get(11)?,
        error_code: row.get(12)?,
    })
}
pub(super) const SELECT_LEGACY: &str = "SELECT task_id,site,post_id,destination,state,revision,expected_bytes,committed_bytes,sha256,width,height,needs_verification,error_code";
pub(super) const SELECT: &str = "SELECT task_id,site,post_id,destination,state,revision,expected_bytes,committed_bytes,sha256,width,height,needs_verification,error_code,variant,format FROM downloads";
pub(super) fn recover(connection: &rusqlite::Connection) -> Result<(), AppError> {
    let tx = connection.unchecked_transaction().map_err(storage_error)?;
    tx.execute("UPDATE downloads SET state='paused',revision=revision+1,error_code='interrupted' WHERE state IN ('pending','transferring')",[]).map_err(storage_error)?;
    // 上次回执不能证明本次启动时文件仍存在／未被外部修改。
    tx.execute("UPDATE downloads SET needs_verification=1,revision=revision+1 WHERE state='completed' AND needs_verification=0", []).map_err(storage_error)?;
    tx.commit().map_err(storage_error)?;
    Ok(())
}
impl Database {
    fn download_find(&self, id: i64) -> Result<Option<DownloadTask>, AppError> {
        if id <= 0 {
            return Err(invalid());
        }
        self.connection
            .query_row(&format!("{SELECT} WHERE task_id=?1"), [id], read)
            .optional()
            .map_err(storage_error)
    }
    fn download_get(&self, id: i64) -> Result<DownloadTask, AppError> {
        self.download_find(id)?.ok_or_else(AppError::cancelled)
    }
    pub(super) fn download_action(&mut self, action: Action) -> Result<Response, AppError> {
        let action = match action {
            Action::Create(site, post, path) => {
                Action::CreateFormat(site, post, path, "preview".into(), FileFormat::Jpeg)
            }
            Action::CreateVariant(site, post, path, variant) => {
                Action::CreateFormat(site, post, path, variant, FileFormat::Jpeg)
            }
            other => other,
        };
        let id = match action {
            Action::ReviewHistory(before) => {
                return self.review_download_history(before).map(Response::History);
            }
            Action::ClearHistory(items) => {
                return self.clear_download_history(items).map(Response::Cleared);
            }
            Action::Find(id) => return self.download_find(id).map(Response::Found),
            Action::CreateFormat(site, post, path, variant, format) => {
                if post == 0
                    || post > 9_007_199_254_740_991
                    || path.is_empty()
                    || path.len() > 4096
                    || !matches!(variant.as_str(), "preview" | "sample" | "jpeg" | "original")
                    || (variant != "preview" && !crate::sites::capabilities(site).images)
                    || (format != FileFormat::Jpeg && variant != "original")
                {
                    return Err(invalid());
                }
                let tx = self
                    .connection
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(storage_error)?;
                let mut count: i64 = tx
                    .query_row("SELECT count(*) FROM downloads", [], |r| r.get(0))
                    .map_err(storage_error)?;
                if count >= 800 {
                    count -= history::trim_successful_history(&tx)? as i64;
                }
                if count >= 1000 {
                    count -= history::trim_unverified_completed_history(&tx)? as i64;
                }
                if count >= 1000 {
                    return Err(AppError::new(
                        "download_capacity",
                        "下载记录达到1000条上限，未完成、失败或缺少完整校验信息的记录不会自动删除，请先处理这些记录",
                    ));
                }
                let duplicate:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM downloads WHERE destination=?1 AND (state IN ('pending','transferring') OR needs_verification=1))",[&path],|r|r.get(0)).map_err(storage_error)?;
                if duplicate {
                    return Err(AppError::new(
                        "download_unresolved",
                        "此文件已有未完成或待核验任务，请先处理原记录",
                    ));
                }
                tx.execute("INSERT INTO downloads(site,post_id,destination,variant,format,state,needs_verification) VALUES (?1,?2,?3,?4,?5,'transferring',0)",params![site.name(),post as i64,path,variant,if format == FileFormat::Png {"png"}else{"jpeg"}]).map_err(storage_error)?;
                let id = tx.last_insert_rowid();
                tx.commit().map_err(storage_error)?;
                id
            }
            Action::Create(..) | Action::CreateVariant(..) => return Err(invalid()),
            Action::Page(before, limit) => {
                if !(1..=48).contains(&limit) || before.is_some_and(|id| id <= 0) {
                    return Err(invalid());
                }
                let mut items = if let Some(before) = before {
                    let mut stmt = self
                        .connection
                        .prepare(&format!(
                            "{SELECT} WHERE task_id<?1 ORDER BY task_id DESC LIMIT ?2"
                        ))
                        .map_err(storage_error)?;
                    stmt.query_map(params![before, limit + 1], read)
                        .map_err(storage_error)?
                        .collect::<rusqlite::Result<Vec<_>>>()
                        .map_err(storage_error)?
                } else {
                    let mut stmt = self
                        .connection
                        .prepare(&format!("{SELECT} ORDER BY task_id DESC LIMIT ?1"))
                        .map_err(storage_error)?;
                    stmt.query_map(params![limit + 1], read)
                        .map_err(storage_error)?
                        .collect::<rusqlite::Result<Vec<_>>>()
                        .map_err(storage_error)?
                };
                let more = items.len() > limit as usize;
                items.truncate(limit as usize);
                let next_before = if more {
                    items.last().map(|t| t.task_id)
                } else {
                    None
                };
                return Ok(Response::Page(DownloadPage { items, next_before }));
            }
            Action::Get(id) => id,
            Action::Absent(old) => {
                let n=self.connection.execute("UPDATE downloads SET state='paused',needs_verification=0,committed_bytes=0,error_code='file_missing',revision=revision+1 WHERE task_id=?1 AND revision=?2",params![old.task_id,old.revision]).map_err(storage_error)?;
                if n != 1 {
                    return Err(AppError::cancelled());
                }
                old.task_id
            }
            Action::Prepare(old, bytes, hash, w, h) => {
                let current = self.download_get(old.task_id)?;
                if current.revision != old.revision
                    || current.state != "transferring"
                    || current.site != old.site
                    || current.post_id != old.post_id
                    || current.variant != old.variant
                    || current.format != old.format
                    || current.destination != old.destination
                {
                    return Err(AppError::cancelled());
                }
                let (max_bytes, max_dimension, max_pixels) = current.file_limits()?;
                if bytes == 0
                    || bytes > max_bytes
                    || hash.len() != 64
                    || !hash
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    || w == 0
                    || h == 0
                    || w > max_dimension
                    || h > max_dimension
                    || u64::from(w) * u64::from(h) > max_pixels
                {
                    return Err(invalid());
                }
                let n=self.connection.execute("UPDATE downloads SET expected_bytes=?1,sha256=?2,width=?3,height=?4,needs_verification=1,revision=revision+1 WHERE task_id=?5 AND revision=?6 AND state='transferring'",params![bytes as i64,hash,w,h,old.task_id,old.revision]).map_err(storage_error)?;
                if n != 1 {
                    return Err(AppError::cancelled());
                }
                old.task_id
            }
            Action::Finish(old, complete, error) => {
                if complete && (old.sha256.is_none() || old.expected_bytes == 0) {
                    return Err(invalid());
                }
                let n=self.connection.execute("UPDATE downloads SET state=?1,committed_bytes=CASE WHEN ?2 THEN expected_bytes ELSE committed_bytes END,needs_verification=CASE WHEN ?2 THEN 0 WHEN sha256 IS NOT NULL THEN 1 ELSE needs_verification END,error_code=?3,revision=revision+1 WHERE task_id=?4 AND revision=?5",params![if complete{"completed"}else{"paused"},complete,error,old.task_id,old.revision]).map_err(storage_error)?;
                if n != 1 {
                    return Err(AppError::cancelled());
                }
                old.task_id
            }
        };
        self.download_get(id).map(Response::Task)
    }
}
impl Storage {
    pub async fn create_original_download_format(
        &self,
        site: Site,
        post: u64,
        path: String,
        format: FileFormat,
    ) -> Result<DownloadTask, AppError> {
        match self
            .download_request(Action::CreateFormat(
                site,
                post,
                path,
                "original".into(),
                format,
            ))
            .await?
        {
            Response::Task(task) => Ok(task),
            _ => Err(invalid()),
        }
    }
    pub async fn create_jpeg_download(
        &self,
        site: Site,
        post: u64,
        path: String,
    ) -> Result<DownloadTask, AppError> {
        match self
            .download_request(Action::CreateVariant(site, post, path, "jpeg".into()))
            .await?
        {
            Response::Task(task) => Ok(task),
            _ => Err(invalid()),
        }
    }
    pub async fn create_sample_download(
        &self,
        site: Site,
        post: u64,
        path: String,
    ) -> Result<DownloadTask, AppError> {
        match self
            .download_request(Action::CreateVariant(site, post, path, "sample".into()))
            .await?
        {
            Response::Task(task) => Ok(task),
            _ => Err(invalid()),
        }
    }
    async fn download_request(&self, action: Action) -> Result<Response, AppError> {
        match self.request(super::Action::Download(action)).await? {
            super::Response::Download(r) => Ok(r),
            _ => Err(invalid()),
        }
    }
    pub async fn create_download(
        &self,
        site: Site,
        post: u64,
        path: String,
    ) -> Result<DownloadTask, AppError> {
        match self
            .download_request(Action::Create(site, post, path))
            .await?
        {
            Response::Task(t) => Ok(t),
            _ => Err(invalid()),
        }
    }
    pub async fn download_page(
        &self,
        before: Option<i64>,
        limit: u32,
    ) -> Result<DownloadPage, AppError> {
        match self.download_request(Action::Page(before, limit)).await? {
            Response::Page(t) => Ok(t),
            _ => Err(invalid()),
        }
    }
    pub async fn download_task(&self, id: i64) -> Result<DownloadTask, AppError> {
        match self.download_request(Action::Get(id)).await? {
            Response::Task(t) => Ok(t),
            _ => Err(invalid()),
        }
    }
    // 后台页快照允许记录被用户明确清理；None仅表示不存在，读取错误仍传播。
    pub(crate) async fn download_task_if_present(
        &self,
        id: i64,
    ) -> Result<Option<DownloadTask>, AppError> {
        match self.download_request(Action::Find(id)).await? {
            Response::Found(task) => Ok(task),
            _ => Err(invalid()),
        }
    }
    pub async fn prepare_download(
        &self,
        old: DownloadTask,
        bytes: u64,
        hash: String,
        w: u32,
        h: u32,
    ) -> Result<DownloadTask, AppError> {
        match self
            .download_request(Action::Prepare(old, bytes, hash, w, h))
            .await?
        {
            Response::Task(t) => Ok(t),
            _ => Err(invalid()),
        }
    }
    pub async fn finish_download(
        &self,
        old: DownloadTask,
        complete: bool,
        error: Option<String>,
    ) -> Result<DownloadTask, AppError> {
        match self
            .download_request(Action::Finish(old, complete, error))
            .await?
        {
            Response::Task(t) => Ok(t),
            _ => Err(invalid()),
        }
    }
    pub async fn download_absent(&self, old: DownloadTask) -> Result<DownloadTask, AppError> {
        match self.download_request(Action::Absent(old)).await? {
            Response::Task(t) => Ok(t),
            _ => Err(invalid()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MIGRATIONS, migrate};
    fn revision_snapshot(db: &Database) -> Vec<String> {
        let mut statement = db
            .connection
            .prepare("SELECT * FROM downloads ORDER BY task_id")
            .unwrap();
        let columns = statement.column_count();
        statement
            .query_map([], |row| {
                Ok((0..columns)
                    .map(|column| format!("{:?}", row.get_ref(column).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }
    #[test]
    fn download_revision_exhaustion_preserves_each_transition_without_real_coercion() {
        for action in 0..3 {
            let mut db = database();
            let old = task(
                &mut db,
                Action::Create(Site::Yandere, 42, "/isolated/yandere-42-preview.jpg".into()),
            );
            db.connection
                .execute(
                    "UPDATE downloads SET revision=?1 WHERE task_id=?2",
                    params![i64::MAX, old.task_id],
                )
                .unwrap();
            let old = db.download_get(old.task_id).unwrap();
            let before = revision_snapshot(&db);
            let operation = match action {
                0 => Action::Absent(old),
                1 => Action::Prepare(old, 100, "a".repeat(64), 2, 2),
                _ => Action::Finish(old, false, Some("cancelled".into())),
            };
            let result = db.download_action(operation);
            assert_eq!(
                revision_snapshot(&db),
                before,
                "action {action} mutated the exhausted row"
            );
            assert_eq!(result.unwrap_err().code, "storage");
        }
    }
    #[test]
    fn download_revision_exhaustion_rolls_back_startup_recovery_as_one_batch() {
        for state in ["transferring", "completed"] {
            let mut db = database();
            for post in 1..=2 {
                task(
                    &mut db,
                    Action::Create(
                        Site::Yandere,
                        post,
                        format!("/isolated/yandere-{post}-preview.jpg"),
                    ),
                );
            }
            db.connection.execute("UPDATE downloads SET revision=?1,state=?2,needs_verification=0 WHERE task_id=2",params![i64::MAX,state]).unwrap();
            let before = revision_snapshot(&db);
            let result = recover(&db.connection);
            assert_eq!(
                revision_snapshot(&db),
                before,
                "startup recovery mutated {state} rows"
            );
            assert_eq!(result.unwrap_err().code, "storage");
        }
    }
    #[test]
    fn preparation_uses_authoritative_variant_format_and_dimension_limits_without_mutating_on_rejection()
     {
        let mut db = database();
        for (index, (variant, format, maximum)) in [
            ("preview", FileFormat::Jpeg, 512 * 1024),
            ("sample", FileFormat::Jpeg, 8 * 1024 * 1024),
            ("jpeg", FileFormat::Jpeg, 20 * 1024 * 1024),
            ("original", FileFormat::Jpeg, 100 * 1024 * 1024),
            ("original", FileFormat::Png, 100 * 1024 * 1024),
        ]
        .into_iter()
        .enumerate()
        {
            let initial = task(
                &mut db,
                Action::CreateFormat(
                    Site::Yandere,
                    (index + 1) as u64,
                    format!("/test/{index}.{}", format.extension()),
                    variant.into(),
                    format,
                ),
            );
            for (bytes, w, h) in [(maximum + 1, 1, 1), (1, 16385, 1), (1, 16384, 16384)] {
                assert!(
                    db.download_action(Action::Prepare(
                        initial.clone(),
                        bytes,
                        "a".repeat(64),
                        w,
                        h
                    ))
                    .is_err()
                );
                let unchanged = db.download_get(initial.task_id).unwrap();
                assert_eq!(unchanged.revision, initial.revision);
                assert!(unchanged.sha256.is_none());
            }
            let mut forged = initial.clone();
            forged.variant = if variant == "original" {
                "sample"
            } else {
                "original"
            }
            .into();
            assert_eq!(
                db.download_action(Action::Prepare(forged, 1, "a".repeat(64), 1, 1))
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            let accepted = task(
                &mut db,
                Action::Prepare(initial, maximum, "a".repeat(64), 1, 1),
            );
            assert_eq!(accepted.expected_bytes, maximum);
        }
    }
    #[test]
    fn optional_task_read_distinguishes_absence_from_invalid_input_and_storage_failure() {
        let mut db = database();
        assert!(db.download_find(1).unwrap().is_none());
        assert_eq!(db.download_find(0).unwrap_err().code, "invalid_input");
        assert_eq!(db.download_get(1).unwrap_err().code, "cancelled");
        let task = create(&mut db, 1);
        assert_eq!(db.download_find(task.task_id).unwrap().unwrap().post_id, 1);
        db.connection.execute("DROP TABLE downloads", []).unwrap();
        assert!(db.download_find(task.task_id).is_err());
    }
    fn database() -> Database {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn task(db: &mut Database, action: Action) -> DownloadTask {
        match db.download_action(action).unwrap() {
            Response::Task(t) => t,
            _ => panic!("缺任务"),
        }
    }
    fn create(db: &mut Database, id: u64) -> DownloadTask {
        task(
            db,
            Action::Create(Site::Yandere, id, format!("/test/yandere-{id}-preview.jpg")),
        )
    }
    #[test]
    fn format_migration_keeps_schema16_receipts_and_only_original_accepts_png() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..16]).unwrap();
        connection.execute_batch("INSERT INTO downloads(task_id,site,post_id,destination,state,variant,revision,sha256,expected_bytes,committed_bytes,needs_verification) VALUES (4,'yandere',12,'/preserved/yandere-12-original.jpg','completed','original',7,'kept-hash',8,8,0); INSERT INTO downloads(task_id,site,post_id,destination,state) VALUES(901,'yandere',901,'/deleted','paused'); DELETE FROM downloads WHERE task_id=901;").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut db = Database { connection };
        let old = db.download_get(4).unwrap();
        assert_eq!(old.format, FileFormat::Jpeg);
        assert_eq!(
            (old.revision, old.expected_bytes, old.committed_bytes),
            (7, 8, 8)
        );
        assert_eq!(old.sha256.as_deref(), Some("kept-hash"));
        assert_eq!(old.destination, "/preserved/yandere-12-original.jpg");
        let png = task(
            &mut db,
            Action::CreateFormat(
                Site::Yandere,
                22,
                "/test/yandere-22-original.png".into(),
                "original".into(),
                FileFormat::Png,
            ),
        );
        assert!(png.task_id > 901);
        assert_eq!(png.filename().unwrap(), "yandere-22-original.png");
        assert_eq!(png.format, FileFormat::Png);
        assert!(
            db.download_action(Action::CreateFormat(
                Site::Yandere,
                23,
                "/test/23.png".into(),
                "sample".into(),
                FileFormat::Png
            ))
            .is_err()
        );
        assert!(db.connection.execute("INSERT INTO downloads(site,post_id,destination,state,variant,format) VALUES('yandere',23,'/test/23.png','paused','preview','png')",[]).is_err());
        assert_eq!(
            db.connection
                .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
    #[test]
    fn konachan_migration_preserves_schema20_records_formats_and_deleted_sequence() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..20]).unwrap();
        connection.execute_batch("INSERT INTO downloads(task_id,site,post_id,destination,state,variant,format,revision,expected_bytes,committed_bytes,needs_verification) VALUES(5,'yandere',42,'/kept/original.png','paused','original','png',7,1024,128,1); INSERT INTO downloads(task_id,site,post_id,destination,state) VALUES(901,'konachan',1,'/deleted','paused'); DELETE FROM downloads WHERE task_id=901;").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut db = Database { connection };
        let old = db.download_get(5).unwrap();
        assert_eq!(
            (old.revision, old.committed_bytes, old.format),
            (7, 128, FileFormat::Png)
        );
        for (variant, format) in [
            ("sample", FileFormat::Jpeg),
            ("jpeg", FileFormat::Jpeg),
            ("original", FileFormat::Jpeg),
            ("original", FileFormat::Png),
        ] {
            let created = task(
                &mut db,
                Action::CreateFormat(
                    Site::Konachan,
                    42,
                    format!("/new/{variant}.{}", format.extension()),
                    variant.into(),
                    format,
                ),
            );
            assert!(created.task_id > 901);
            assert_eq!(created.site, Site::Konachan);
            assert!(created.file_limits().is_ok());
        }
        assert!(db.connection.execute("INSERT INTO downloads(site,post_id,destination,state,variant,format) VALUES('konachan',42,'/bad','paused','sample','png')", []).is_err());
        assert_eq!(
            db.connection
                .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
    #[test]
    fn original_migration_preserves_schema15_evidence_sequence_and_site_restrictions() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..15]).unwrap();
        connection.execute_batch("INSERT INTO downloads(task_id,site,post_id,destination,state,variant,revision,sha256,expected_bytes,committed_bytes,needs_verification) VALUES (4,'yandere',12,'/preserved/yandere-12-jpeg.jpg','paused','jpeg',7,'kept-hash',8,3,1); INSERT INTO downloads(task_id,site,post_id,destination,state) VALUES(901,'yandere',901,'/deleted','paused'); DELETE FROM downloads WHERE task_id=901;").unwrap();
        migrate(&mut connection, &MIGRATIONS[..17]).unwrap();
        let mut db = Database { connection };
        let old = db.download_get(4).unwrap();
        assert_eq!(
            (old.revision, old.expected_bytes, old.committed_bytes),
            (7, 8, 3)
        );
        assert_eq!(old.sha256.as_deref(), Some("kept-hash"));
        assert!(old.needs_verification);
        let original = task(
            &mut db,
            Action::CreateVariant(
                Site::Yandere,
                22,
                "/test/yandere-22-original.jpg".into(),
                "original".into(),
            ),
        );
        assert!(original.task_id > 901);
        assert_eq!(original.filename().unwrap(), "yandere-22-original.jpg");
        assert_eq!(original.file_limits().unwrap().0, 100 * 1024 * 1024);
        assert!(
            db.download_action(Action::CreateVariant(
                Site::Konachan,
                23,
                "/test/23.jpg".into(),
                "original".into()
            ))
            .is_err()
        );
        assert!(db.connection.execute("INSERT INTO downloads(site,post_id,destination,state,variant) VALUES('konachan',23,'/test/23.jpg','paused','original')",[]).is_err());
        assert_eq!(
            db.connection
                .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
    #[test]
    fn jpeg_migration_preserves_old_records_sequence_and_rejects_other_site_variants() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..14]).unwrap();
        connection.execute_batch("INSERT INTO downloads(task_id,site,post_id,destination,state,committed_bytes,revision,expected_bytes,sha256,width,height,needs_verification,error_code,variant) VALUES (4,'yandere',12,'/kept/sample.jpg','paused',3,7,8,'kept-hash',20,10,1,'interrupted','sample'); INSERT INTO downloads(task_id,site,post_id,destination,state) VALUES(90,'yandere',90,'/deleted','paused'); DELETE FROM downloads WHERE task_id=90;").unwrap();
        migrate(&mut connection, &MIGRATIONS[..17]).unwrap();
        let mut db = Database { connection };
        let old = db.download_get(4).unwrap();
        assert_eq!(
            (
                old.post_id,
                old.variant.as_str(),
                old.revision,
                old.expected_bytes,
                old.committed_bytes
            ),
            (12, "sample", 7, 8, 3)
        );
        assert_eq!(old.destination, "/kept/sample.jpg");
        assert_eq!(old.sha256.as_deref(), Some("kept-hash"));
        let jpeg = task(
            &mut db,
            Action::CreateVariant(
                Site::Yandere,
                22,
                "/test/yandere-22-jpeg.jpg".into(),
                "jpeg".into(),
            ),
        );
        assert!(jpeg.task_id > 90);
        assert_eq!(jpeg.filename().unwrap(), "yandere-22-jpeg.jpg");
        assert_eq!(jpeg.file_limits().unwrap().0, 20 * 1024 * 1024);
        assert!(
            db.download_action(Action::CreateVariant(
                Site::Konachan,
                23,
                "/test/23.jpg".into(),
                "jpeg".into()
            ))
            .is_err()
        );
        assert!(db.connection.execute("INSERT INTO downloads(site,post_id,destination,state,variant) VALUES('konachan',23,'/test/23.jpg','paused','jpeg')",[]).is_err());
        assert_eq!(
            db.connection
                .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
    #[test]
    fn jpeg_migration_keeps_deleted_task_id_high_watermark_even_for_an_empty_table() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..14]).unwrap();
        connection.execute_batch("INSERT INTO downloads(task_id,site,post_id,destination,state) VALUES(90,'yandere',90,'/deleted','paused'); DELETE FROM downloads;").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut db = Database { connection };
        assert!(create(&mut db, 12).task_id > 90);
    }
    #[test]
    fn download_receipt_is_prepared_before_completion_and_old_revisions_cannot_finish() {
        let mut db = database();
        let initial = create(&mut db, 1);
        assert!(
            db.download_action(Action::Finish(initial.clone(), true, None))
                .is_err()
        );
        let prepared = task(
            &mut db,
            Action::Prepare(initial.clone(), 1024, "a".repeat(64), 300, 200),
        );
        assert!(prepared.needs_verification);
        assert_eq!(
            db.download_action(Action::Finish(initial, true, None))
                .unwrap_err()
                .code,
            "invalid_input"
        );
        let done = task(&mut db, Action::Finish(prepared.clone(), true, None));
        assert_eq!(done.state, "completed");
        assert!(!done.needs_verification);
        assert_eq!(done.committed_bytes, 1024);
        assert_eq!(
            db.download_action(Action::Finish(prepared, false, Some("cancelled".into())))
                .unwrap_err()
                .code,
            "cancelled"
        );
    }
    #[test]
    fn restart_preserves_unknown_submission_and_missing_file_requires_explicit_retry() {
        let mut db = database();
        let initial = create(&mut db, 1);
        let prepared = task(
            &mut db,
            Action::Prepare(initial, 100, "a".repeat(64), 30, 20),
        );
        recover(&db.connection).unwrap();
        let restored = db.download_get(prepared.task_id).unwrap();
        assert_eq!(restored.state, "paused");
        assert!(restored.needs_verification);
        assert_eq!(
            db.download_action(Action::Finish(prepared, true, None))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            db.download_action(Action::Create(
                Site::Yandere,
                1,
                restored.destination.clone()
            ))
            .unwrap_err()
            .code,
            "download_unresolved"
        );
        let missing = task(&mut db, Action::Absent(restored));
        assert!(!missing.needs_verification);
        assert_eq!(missing.committed_bytes, 0);
        assert!(create(&mut db, 1).task_id > missing.task_id);
    }
    #[test]
    fn download_migration_preserves_legacy_records_and_does_not_trust_old_completion() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..12]).unwrap();
        connection.execute_batch("INSERT INTO downloads(site,post_id,destination,state,committed_bytes) VALUES ('yandere',1,'/old/1.jpg','completed',500),('konachan',2,'/old/2.jpg','transferring',200)").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        recover(&connection).unwrap();
        let db = Database { connection };
        let complete = db.download_get(1).unwrap();
        assert_eq!(complete.state, "completed");
        assert_eq!(complete.committed_bytes, 500);
        assert!(complete.needs_verification);
        assert!(complete.sha256.is_none());
        assert_eq!(db.download_get(2).unwrap().state, "paused");
    }
    #[test]
    fn download_pages_and_capacity_are_bounded_and_failed_write_keeps_evidence() {
        let mut db = database();
        let initial = create(&mut db, 1);
        db.connection.execute_batch("CREATE TRIGGER fail_download BEFORE UPDATE ON downloads BEGIN SELECT RAISE(ABORT,'private path'); END").unwrap();
        let error = db
            .download_action(Action::Prepare(
                initial.clone(),
                100,
                "a".repeat(64),
                30,
                20,
            ))
            .unwrap_err();
        assert_eq!(error.code, "storage");
        assert!(!error.message.contains("private"));
        assert_eq!(
            db.download_get(initial.task_id).unwrap().revision,
            initial.revision
        );
        db.connection.execute_batch("DROP TRIGGER fail_download; WITH RECURSIVE n(x) AS (VALUES(2) UNION ALL SELECT x+1 FROM n WHERE x<1000) INSERT INTO downloads(site,post_id,destination,state) SELECT 'yandere',x,'/test/'||x,'completed' FROM n").unwrap();
        assert_eq!(
            db.download_action(Action::Create(Site::Yandere, 1001, "/test/new".into()))
                .unwrap_err()
                .code,
            "download_capacity"
        );
        let page = match db.download_action(Action::Page(None, 24)).unwrap() {
            Response::Page(p) => p,
            _ => panic!(),
        };
        assert_eq!(page.items.len(), 24);
        assert_eq!(page.next_before, Some(977));
        for (before, limit) in [(None, 0), (None, 49), (Some(0), 1)] {
            assert_eq!(
                db.download_action(Action::Page(before, limit))
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
    }
}
