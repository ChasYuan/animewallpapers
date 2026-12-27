use super::{Database, export::MAX_BYTES, favorites, storage_error, viewed::ViewedPost};
use crate::core::AppError;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MAX_ITEMS: usize = 5000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    format: String,
    version: u32,
    items: Vec<ViewedPost>,
}
#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportReview {
    pub digest: String,
    pub total: usize,
    pub existing: usize,
    pub added: usize,
}
fn invalid() -> AppError {
    AppError::new(
        "import_format",
        "收藏文件格式无效、版本不支持或超出5000条／16MiB限制",
    )
}
fn parse(json: &str) -> Result<Archive, AppError> {
    if json.len() > MAX_BYTES {
        return Err(invalid());
    }
    let archive: Archive = serde_json::from_str(json).map_err(|_| invalid())?;
    if archive.format != "anime-wallpaper.local-favorites"
        || archive.version != 1
        || archive.items.len() > MAX_ITEMS
    {
        return Err(invalid());
    }
    let mut keys = HashSet::new();
    for post in &archive.items {
        post.validate().map_err(|_| invalid())?;
        if !keys.insert((post.site.name(), post.post_id)) {
            return Err(invalid());
        }
        let tags: HashSet<_> = post.tags.iter().collect();
        if tags.len() != post.tags.len() {
            return Err(invalid());
        }
    }
    Ok(archive)
}
// 已存在但未收藏的记录也保留；先校验，不能用导入文件悄悄覆盖损坏数据。
fn existing_post(connection: &Connection, post: &ViewedPost) -> Result<bool, AppError> {
    let record = connection.query_row(
        "SELECT width,height,uploader,content_rating,aggregate_score FROM posts WHERE site=?1 AND post_id=?2",
        params![post.site.name(), post.post_id as i64],
        |row| Ok((row.get::<_,u32>(0)?,row.get::<_,u32>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?,row.get::<_,i64>(4)?)),
    ).optional().map_err(storage_error)?;
    let Some((width, height, uploader, rating, aggregate_score)) = record else {
        return Ok(false);
    };
    let mut statement = connection
        .prepare("SELECT tag FROM post_tags WHERE site=?1 AND post_id=?2 ORDER BY tag LIMIT 32769")
        .map_err(storage_error)?;
    let tags = statement
        .query_map(params![post.site.name(), post.post_id as i64], |row| {
            row.get(0)
        })
        .map_err(storage_error)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(storage_error)?;
    ViewedPost {
        site: post.site,
        post_id: post.post_id,
        width,
        height,
        uploader,
        content_rating: favorites::content_rating(&rating)?,
        aggregate_score,
        tags,
    }
    .validate()
    .map_err(|_| AppError::new("storage_contract", "已有图片元数据损坏，导入未执行"))?;
    Ok(true)
}
fn review(
    connection: &Connection,
    archive: &Archive,
    json: &str,
) -> Result<ImportReview, AppError> {
    let mut existing = 0;
    for post in &archive.items {
        let has_post = existing_post(connection, post)?;
        let favorite: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM local_favorites WHERE site=?1 AND post_id=?2)",
                params![post.site.name(), post.post_id as i64],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        if favorite && !has_post {
            return Err(AppError::new(
                "storage_contract",
                "已有收藏元数据缺失，导入未执行",
            ));
        }
        existing += usize::from(favorite);
    }
    let total = archive.items.len();
    let count: i64 = connection
        .query_row("SELECT count(*) FROM local_favorites", [], |row| row.get(0))
        .map_err(storage_error)?;
    if count as usize + total - existing > MAX_ITEMS {
        return Err(AppError::new(
            "import_limit",
            "合并后本地收藏超过5000条，导入未执行",
        ));
    }
    Ok(ImportReview {
        digest: format!("{:x}", Sha256::digest(json.as_bytes())),
        total,
        existing,
        added: total - existing,
    })
}
impl Database {
    pub fn preview_import(&mut self, json: &str) -> Result<ImportReview, AppError> {
        let archive = parse(json)?;
        let tx = self.connection.transaction().map_err(storage_error)?;
        let result = review(&tx, &archive, json)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }
    pub fn import_favorites(
        &mut self,
        json: &str,
        expected: ImportReview,
    ) -> Result<ImportReview, AppError> {
        let archive = parse(json)?;
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        let result = review(&tx, &archive, json)?;
        if expected != result {
            return Err(AppError::new(
                "import_changed",
                "文件或收藏已变化，请重新选择文件并审阅",
            ));
        }
        // 文件内从新到旧，逆序插入保证新增收藏保留同站点顺序。
        for post in archive.items.iter().rev() {
            let inserted = tx.execute("INSERT INTO posts(site,post_id,width,height,uploader,content_rating,aggregate_score) VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(site,post_id) DO NOTHING",params![post.site.name(),post.post_id as i64,post.width,post.height,post.uploader,favorites::content_name(post.content_rating),post.aggregate_score]).map_err(storage_error)?;
            if inserted > 0 {
                for tag in &post.tags {
                    tx.execute(
                        "INSERT INTO post_tags(site,post_id,tag) VALUES (?1,?2,?3)",
                        params![post.site.name(), post.post_id as i64, tag],
                    )
                    .map_err(storage_error)?;
                }
            }
            tx.execute("INSERT INTO local_favorites(site,post_id) SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM local_favorites WHERE site=?1 AND post_id=?2)",params![post.site.name(),post.post_id as i64]).map_err(storage_error)?;
        }
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{ContentRating, Post, Rating, Site},
        storage::{FavoriteKey, FavoriteQuery, MIGRATIONS, migrate},
    };
    fn database() -> Database {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn post(site: Site, id: u64) -> Post {
        Post {
            site,
            post_id: id,
            width: 100,
            height: 200,
            uploader: "原投稿者".into(),
            content_rating: ContentRating::Unknown,
            aggregate_score: -5,
            tags: vec!["original".into()],
            preview_token: "must-not-import".into(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: Vec::new(),
        }
    }
    fn archive(posts: Vec<Post>) -> String {
        serde_json::json!({"format":"anime-wallpaper.local-favorites","version":1,"items":posts.into_iter().map(ViewedPost::from).collect::<Vec<_>>()}).to_string()
    }
    fn merge(db: &mut Database, json: &str) -> ImportReview {
        let expected = db.preview_import(json).unwrap();
        db.import_favorites(json, expected).unwrap()
    }
    #[test]
    fn imported_adjacent_large_ids_are_lossless_in_ipc_and_archive_and_remove_exactly_one() {
        let mut db = database();
        let left = 9_007_199_254_740_992u64;
        let right = left + 1;
        merge(
            &mut db,
            &archive(vec![
                post(Site::Yandere, left),
                post(Site::Yandere, right),
                post(Site::Konachan, right),
            ]),
        );
        let query = || super::favorites::FavoriteQuery {
            site: Site::Yandere,
            rating: crate::core::Rating::All,
            tag: None,
            before: None,
            limit: 24,
        };
        let page = db.local_favorites(query()).unwrap();
        let wire = serde_json::to_value(&page).unwrap();
        assert_eq!(wire["items"][0]["postId"], left.to_string());
        assert_eq!(wire["items"][1]["postId"], right.to_string());
        let key: FavoriteKey = serde_json::from_value(
            serde_json::json!({"site":"yandere","postId":right.to_string()}),
        )
        .unwrap();
        db.remove_favorite(key).unwrap();
        assert!(
            db.is_favorite(FavoriteKey {
                site: Site::Yandere,
                post_id: left as i64
            })
            .unwrap()
        );
        assert!(
            db.is_favorite(FavoriteKey {
                site: Site::Konachan,
                post_id: right as i64
            })
            .unwrap()
        );
        let bytes = db.favorite_archive().unwrap().bytes;
        let decoded: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(decoded["items"][0]["postId"].as_u64(), Some(left));
        let mut maximum = post(Site::Yandere, i64::MAX as u64);
        maximum.aggregate_score = i64::MIN;
        merge(&mut db, &archive(vec![maximum]));
        let wire = serde_json::to_value(db.local_favorites(query()).unwrap()).unwrap();
        assert_eq!(wire["items"][0]["postId"], i64::MAX.to_string());
        assert_eq!(wire["items"][0]["aggregateScore"], i64::MIN.to_string());
        let bytes = db.favorite_archive().unwrap().bytes;
        let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(file["items"][0]["postId"].as_u64(), Some(i64::MAX as u64));
        assert_eq!(file["items"][0]["aggregateScore"].as_i64(), Some(i64::MIN));
        db.connection
            .execute(
                "UPDATE local_favorites SET favorite_id=favorite_id+9007199254740991",
                [],
            )
            .unwrap();
        let mut one = query();
        one.limit = 1;
        let first = db.local_favorites(one).unwrap();
        let cursor = serde_json::to_value(first).unwrap()["nextBefore"].clone();
        assert!(cursor.is_string());
        let next: crate::storage::FavoriteQuery=serde_json::from_value(serde_json::json!({"site":"yandere","rating":"all","tag":null,"before":cursor,"limit":1})).unwrap();
        assert_eq!(
            db.local_favorites(next).unwrap().items[0].post_id,
            left as i64
        );
        let batch: crate::storage::FavoriteBatch = serde_json::from_value(
            serde_json::json!({"site":"yandere","postIds":[left.to_string(),i64::MAX.to_string()]}),
        )
        .unwrap();
        assert_eq!(db.remove_favorites(batch).unwrap(), 2);
        assert!(db.local_favorites(query()).unwrap().items.is_empty());
        assert!(
            db.is_favorite(FavoriteKey {
                site: Site::Konachan,
                post_id: right as i64
            })
            .unwrap()
        );
    }
    #[test]
    fn merge_preserves_existing_reimports_removed_metadata_and_keeps_other_business_data() {
        let mut db = database();
        db.save_rating(Rating::Safe).unwrap();
        db.add_favorite(post(Site::Yandere, 1)).unwrap();
        db.add_favorite(post(Site::Yandere, 2)).unwrap();
        db.remove_favorite(FavoriteKey {
            site: Site::Yandere,
            post_id: 2,
        })
        .unwrap();
        db.record_view(post(Site::Yandere, 1)).unwrap();
        let original_id: i64 = db
            .connection
            .query_row("SELECT favorite_id FROM local_favorites", [], |row| {
                row.get(0)
            })
            .unwrap();
        let settings = serde_json::to_string(&db.settings().unwrap()).unwrap();
        let mut existing = post(Site::Yandere, 1);
        existing.uploader = "新文件不可覆盖".into();
        existing.tags = vec!["replacement".into()];
        let mut cancelled = post(Site::Yandere, 2);
        cancelled.width = 999;
        let json = archive(vec![
            post(Site::Yandere, 4),
            post(Site::Yandere, 3),
            existing,
            cancelled,
            post(Site::Konachan, 1),
        ]);
        let preview = db.preview_import(&json).unwrap();
        assert_eq!((preview.total, preview.existing, preview.added), (5, 1, 4));
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM local_favorites", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        db.import_favorites(&json, preview).unwrap();
        let page = db
            .local_favorites(FavoriteQuery {
                site: Site::Yandere,
                rating: Rating::All,
                tag: None,
                before: None,
                limit: 48,
            })
            .unwrap();
        assert_eq!(
            page.items.iter().map(|p| p.post_id).collect::<Vec<_>>(),
            vec![4, 3, 2, 1]
        );
        assert_eq!(page.items[3].favorite_id, original_id);
        assert_eq!(page.items[3].uploader, "原投稿者");
        assert_eq!(page.items[3].tags, vec!["original"]);
        assert_eq!(page.items[2].width, 999);
        assert_eq!(page.items[0].content_rating, ContentRating::Unknown);
        assert_eq!(
            serde_json::to_string(&db.settings().unwrap()).unwrap(),
            settings
        );
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM view_history", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let repeated = merge(&mut db, &json);
        assert_eq!((repeated.added, repeated.existing), (0, 5));
        assert_eq!(
            db.local_favorites(FavoriteQuery {
                site: Site::Yandere,
                rating: Rating::Safe,
                tag: None,
                before: None,
                limit: 48
            })
            .unwrap()
            .items
            .len(),
            0
        );
    }
    #[test]
    fn invalid_archives_are_rejected_entirely_without_echoing_input() {
        let mut db = database();
        let valid = archive(vec![post(Site::Yandere, 1)]);
        for json in [
            "not json".to_string(),
            valid.replace("\"version\":1", "\"version\":2"),
            valid.replace("anime-wallpaper.local-favorites", "other"),
            valid.replace("\"postId\":1", "\"postId\":0"),
            valid.replace("\"site\":\"yandere\"", "\"site\":\"other\""),
            valid.replace("\"unknown\"", "\"unrated\""),
            valid.replace("\"width\":100", "\"width\":0"),
            valid.replace("\"original\"", "\"has space\""),
            valid.replace("\"original\"", "\"original\",\"original\""),
            valid.replace(
                "\"items\":",
                "\"password\":\"secret-do-not-echo\",\"items\":",
            ),
            valid.replace(
                "\"width\":100",
                "\"cookie\":\"secret-do-not-echo\",\"width\":100",
            ),
            archive(vec![post(Site::Yandere, 1), post(Site::Yandere, 1)]),
        ] {
            let error = db.preview_import(&json).unwrap_err();
            assert_eq!(error.code, "import_format");
            assert!(!error.message.contains("secret-do-not-echo"));
        }
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM posts", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(merge(&mut db, &archive(vec![])).added, 0);
    }
    #[test]
    fn changed_bytes_or_changed_membership_require_new_review() {
        let mut db = database();
        let json = archive(vec![post(Site::Yandere, 1)]);
        let review = db.preview_import(&json).unwrap();
        assert_eq!(
            db.import_favorites(&(json.clone() + " "), review)
                .unwrap_err()
                .code,
            "import_changed"
        );
        let review = db.preview_import(&json).unwrap();
        db.add_favorite(post(Site::Yandere, 1)).unwrap();
        assert_eq!(
            db.import_favorites(&json, review).unwrap_err().code,
            "import_changed"
        );
    }
    #[test]
    fn failure_after_first_insert_rolls_back_posts_tags_and_markers() {
        let mut db = database();
        let json = archive(vec![post(Site::Yandere, 1), post(Site::Konachan, 2)]);
        let expected = db.preview_import(&json).unwrap();
        db.connection.execute_batch("CREATE TRIGGER reject_import BEFORE INSERT ON local_favorites WHEN NEW.site='yandere' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert_eq!(
            db.import_favorites(&json, expected).unwrap_err().code,
            "storage"
        );
        for table in ["posts", "post_tags", "local_favorites"] {
            assert_eq!(
                db.connection
                    .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
    #[test]
    fn corrupt_existing_metadata_is_preserved_and_rejected() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 1)).unwrap();
        db.connection
            .execute("UPDATE posts SET uploader=?1", ["x".repeat(513)])
            .unwrap();
        assert_eq!(
            db.preview_import(&archive(vec![post(Site::Yandere, 1)]))
                .unwrap_err()
                .code,
            "storage_contract"
        );
        assert_eq!(
            db.connection
                .query_row("SELECT length(uploader) FROM posts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            513
        );
    }
    #[test]
    fn item_byte_and_result_capacity_limits_are_enforced() {
        let mut db = database();
        let json = archive((1..=5000).map(|id| post(Site::Yandere, id)).collect());
        assert_eq!(merge(&mut db, &json).added, 5000);
        assert_eq!(
            db.preview_import(&archive(vec![post(Site::Konachan, 1)]))
                .unwrap_err()
                .code,
            "import_limit"
        );
        assert_eq!(
            db.preview_import(&archive(
                (1..=5001).map(|id| post(Site::Yandere, id)).collect()
            ))
            .unwrap_err()
            .code,
            "import_format"
        );
        assert_eq!(
            db.preview_import(&" ".repeat(MAX_BYTES + 1))
                .unwrap_err()
                .code,
            "import_format"
        );
        let empty = archive(vec![]);
        let exact = empty.clone() + &" ".repeat(MAX_BYTES - empty.len());
        assert_eq!(db.preview_import(&exact).unwrap().total, 0);
    }
    #[test]
    fn exported_archive_round_trips_through_disk_database_restart() {
        let mut source = database();
        source.add_favorite(post(Site::Yandere, 42)).unwrap();
        source.add_favorite(post(Site::Konachan, 42)).unwrap();
        let json = String::from_utf8(source.favorite_archive().unwrap().bytes).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "animewallpaper-import-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("test.sqlite3");
        {
            let mut db = Database::open(&path).unwrap();
            assert_eq!(merge(&mut db, &json).added, 2);
        }
        {
            let mut db = Database::open(&path).unwrap();
            assert_eq!(merge(&mut db, &json).existing, 2);
            assert_eq!(db.favorite_archive().unwrap().count, 2);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}
