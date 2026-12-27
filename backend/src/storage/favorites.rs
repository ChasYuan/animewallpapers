use super::{Database, storage_error};
use crate::core::{AppError, ContentRating, Post, Rating, Site};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FavoriteKey {
    pub site: Site,
    #[serde(deserialize_with = "super::ipc_integer::deserialize")]
    pub post_id: i64,
}
impl FavoriteKey {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.post_id <= 0 {
            return Err(AppError::new("invalid_input", "图片标识无效"));
        }
        Ok(())
    }
}

pub(super) fn validate_post_fields(
    site: Site,
    post_id: u64,
    width: u32,
    height: u32,
    uploader: &str,
    tags: &[String],
) -> Result<i64, AppError> {
    let id = i64::try_from(post_id).map_err(|_| AppError::new("invalid_input", "图片标识无效"))?;
    FavoriteKey { site, post_id: id }.validate()?;
    if width == 0
        || height == 0
        || uploader.len() > 512
        || tags
            .iter()
            .map(|tag| tag.len() + 1)
            .sum::<usize>()
            .saturating_sub(1)
            > 32768
        || tags
            .iter()
            .any(|tag| tag.is_empty() || tag.chars().any(|c| c.is_whitespace() || c.is_control()))
    {
        return Err(AppError::new("invalid_input", "图片元数据超出本地记录范围"));
    }
    Ok(id)
}

pub(super) fn validate_post(post: &Post) -> Result<i64, AppError> {
    validate_post_fields(
        post.site,
        post.post_id,
        post.width,
        post.height,
        &post.uploader,
        &post.tags,
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FavoriteBatch {
    pub site: Site,
    #[serde(deserialize_with = "super::ipc_integer::deserialize_vec")]
    pub post_ids: Vec<i64>,
}
impl FavoriteBatch {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.post_ids.is_empty()
            || self.post_ids.len() > 48
            || self.post_ids.iter().any(|id| *id <= 0)
        {
            return Err(AppError::new(
                "invalid_input",
                "批量取消需为同站点的1～48个不同图片标识",
            ));
        }
        let unique: std::collections::HashSet<_> = self.post_ids.iter().collect();
        if unique.len() != self.post_ids.len() {
            return Err(AppError::new(
                "invalid_input",
                "批量取消不能包含重复图片标识",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FavoriteQuery {
    pub site: Site,
    pub rating: Rating,
    pub tag: Option<String>,
    #[serde(default, deserialize_with = "super::ipc_integer::deserialize_option")]
    pub before: Option<i64>,
    pub limit: u32,
}
impl FavoriteQuery {
    pub fn validate(&self) -> Result<(), AppError> {
        if !(1..=48).contains(&self.limit)
            || self.before.is_some_and(|id| id <= 0)
            || self.tag.as_ref().is_some_and(|tag| {
                tag.is_empty()
                    || tag.len() > 256
                    || tag.chars().any(|c| c.is_whitespace() || c.is_control())
            })
        {
            return Err(AppError::new("invalid_input", "本地收藏查询参数无效"));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFavorite {
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub favorite_id: i64,
    pub site: Site,
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub post_id: i64,
    pub width: u32,
    pub height: u32,
    pub uploader: String,
    pub content_rating: ContentRating,
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub aggregate_score: i64,
    pub tags: Vec<String>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoritePage {
    pub items: Vec<LocalFavorite>,
    #[serde(serialize_with = "super::ipc_integer::serialize_option")]
    pub next_before: Option<i64>,
}

fn rating_name(rating: Rating) -> &'static str {
    match rating {
        Rating::All => "all",
        Rating::Safe => "safe",
        Rating::Questionable => "questionable",
        Rating::Explicit => "explicit",
    }
}
pub(super) fn content_name(rating: ContentRating) -> &'static str {
    match rating {
        ContentRating::Safe => "safe",
        ContentRating::Questionable => "questionable",
        ContentRating::Explicit => "explicit",
        ContentRating::Unknown => "unknown",
    }
}
pub(super) fn content_rating(name: &str) -> Result<ContentRating, AppError> {
    match name {
        "safe" => Ok(ContentRating::Safe),
        "questionable" => Ok(ContentRating::Questionable),
        "explicit" => Ok(ContentRating::Explicit),
        "unknown" => Ok(ContentRating::Unknown),
        _ => Err(AppError::new(
            "storage_contract",
            "本地收藏结构无效，原数据已保留",
        )),
    }
}

impl Database {
    pub fn remove_favorites(&mut self, batch: FavoriteBatch) -> Result<usize, AppError> {
        batch.validate()?;
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        let mut removed = 0;
        for id in batch.post_ids {
            let changed = tx
                .execute(
                    "DELETE FROM local_favorites WHERE site=?1 AND post_id=?2",
                    params![batch.site.name(), id],
                )
                .map_err(storage_error)?;
            if changed > 0 {
                // 仅删除本次取消条目的专属元数据；标签由外键级联删除。
                tx.execute(
                    "DELETE FROM posts WHERE site=?1 AND post_id=?2",
                    params![batch.site.name(), id],
                )
                .map_err(storage_error)?;
            }
            removed += changed;
        }
        tx.commit().map_err(storage_error)?;
        Ok(removed)
    }
    pub fn is_favorite(&self, key: FavoriteKey) -> Result<bool, AppError> {
        key.validate()?;
        self.connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM local_favorites WHERE site=?1 AND post_id=?2)",
                params![key.site.name(), key.post_id],
                |row| row.get(0),
            )
            .map_err(storage_error)
    }
    pub fn add_favorite(&mut self, post: Post) -> Result<bool, AppError> {
        let id = validate_post(&post)?;
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        tx.execute("INSERT INTO posts(site,post_id,width,height,uploader,content_rating,aggregate_score) VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(site,post_id) DO UPDATE SET width=excluded.width,height=excluded.height,uploader=excluded.uploader,content_rating=excluded.content_rating,aggregate_score=excluded.aggregate_score", params![post.site.name(),id,post.width,post.height,post.uploader,content_name(post.content_rating),post.aggregate_score]).map_err(storage_error)?;
        tx.execute(
            "DELETE FROM post_tags WHERE site=?1 AND post_id=?2",
            params![post.site.name(), id],
        )
        .map_err(storage_error)?;
        for tag in post.tags {
            tx.execute(
                "INSERT OR IGNORE INTO post_tags(site,post_id,tag) VALUES (?1,?2,?3)",
                params![post.site.name(), id, tag],
            )
            .map_err(storage_error)?;
        }
        tx.execute("INSERT INTO local_favorites(site,post_id) VALUES (?1,?2) ON CONFLICT(site,post_id) DO NOTHING", params![post.site.name(),id]).map_err(storage_error)?;
        tx.commit().map_err(storage_error)?;
        Ok(true)
    }
    pub fn remove_favorite(&mut self, key: FavoriteKey) -> Result<bool, AppError> {
        key.validate()?;
        self.remove_favorites(FavoriteBatch {
            site: key.site,
            post_ids: vec![key.post_id],
        })?;
        Ok(false)
    }
    pub fn local_favorites(&self, query: FavoriteQuery) -> Result<FavoritePage, AppError> {
        read(&self.connection, query)
    }
}

pub(super) fn read(
    connection: &rusqlite::Connection,
    query: FavoriteQuery,
) -> Result<FavoritePage, AppError> {
    query.validate()?;
    let mut statement = connection.prepare("SELECT f.favorite_id,p.post_id,p.width,p.height,p.uploader,p.content_rating,p.aggregate_score FROM local_favorites f JOIN posts p ON p.site=f.site AND p.post_id=f.post_id WHERE f.site=?1 AND f.favorite_id<=?2 AND (?3='all' OR p.content_rating=?3) AND (?4 IS NULL OR EXISTS(SELECT 1 FROM post_tags t WHERE t.site=f.site AND t.post_id=f.post_id AND t.tag=?4)) ORDER BY f.favorite_id DESC LIMIT ?5").map_err(storage_error)?;
    let rows = statement
        .query_map(
            params![
                query.site.name(),
                query.before.map_or(i64::MAX, |id| id - 1),
                rating_name(query.rating),
                query.tag,
                query.limit + 1
            ],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, u32>(2)?,
                    row.get::<_, u32>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            },
        )
        .map_err(storage_error)?;
    let mut tags_statement = connection
        .prepare("SELECT tag FROM post_tags WHERE site=?1 AND post_id=?2 ORDER BY tag LIMIT 32769")
        .map_err(storage_error)?;
    let mut items = Vec::new();
    for row in rows {
        let (favorite_id, post_id, width, height, uploader, rating, aggregate_score) =
            row.map_err(storage_error)?;
        let tags: Vec<String> = tags_statement
            .query_map(params![query.site.name(), post_id], |row| row.get(0))
            .map_err(storage_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(storage_error)?;
        if uploader.len() > 512
            || tags.iter().any(|tag| {
                tag.is_empty() || tag.chars().any(|c| c.is_whitespace() || c.is_control())
            })
            || tags
                .iter()
                .map(|tag| tag.len() + 1)
                .sum::<usize>()
                .saturating_sub(1)
                > 32768
        {
            return Err(AppError::new(
                "storage_contract",
                "本地标签结构无效，原数据已保留",
            ));
        }
        items.push(LocalFavorite {
            favorite_id,
            site: query.site,
            post_id,
            width,
            height,
            uploader,
            content_rating: content_rating(&rating)?,
            aggregate_score,
            tags,
        });
    }
    let has_next = items.len() > query.limit as usize;
    items.truncate(query.limit as usize);
    let next_before = if has_next {
        items.last().map(|item| item.favorite_id)
    } else {
        None
    };
    Ok(FavoritePage { items, next_before })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MIGRATIONS, migrate};
    use rusqlite::Connection;
    fn database() -> Database {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn post(site: Site, id: u64) -> Post {
        Post {
            site,
            post_id: id,
            width: 1920,
            height: 1080,
            uploader: "投稿者".into(),
            content_rating: ContentRating::Safe,
            aggregate_score: 42,
            tags: vec!["tattoo".into(), "100%".into()],
            preview_token: "不持久化".into(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: Vec::new(),
        }
    }
    fn query(site: Site) -> FavoriteQuery {
        FavoriteQuery {
            site,
            rating: Rating::All,
            tag: None,
            before: None,
            limit: 24,
        }
    }
    #[test]
    fn local_favorites_are_idempotent_site_scoped_and_removal_keeps_metadata() {
        let mut db = database();
        for site in [Site::Yandere, Site::Konachan] {
            db.add_favorite(post(site, 42)).unwrap();
        }
        let first = db.local_favorites(query(Site::Yandere)).unwrap().items[0].favorite_id;
        let mut updated = post(Site::Yandere, 42);
        updated.tags = vec!["landscape".into()];
        updated.aggregate_score = 99;
        db.add_favorite(updated).unwrap();
        let page = db.local_favorites(query(Site::Yandere)).unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].favorite_id, first);
        assert_eq!(page.items[0].tags, ["landscape"]);
        assert_eq!(page.items[0].aggregate_score, 99);
        db.connection
            .execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',1,42,3,1);")
            .unwrap();
        let key = FavoriteKey {
            site: Site::Yandere,
            post_id: 42,
        };
        assert!(db.is_favorite(key).unwrap());
        assert!(!db.remove_favorite(key).unwrap());
        assert!(!db.remove_favorite(key).unwrap());
        assert!(!db.is_favorite(key).unwrap());
        assert_eq!(
            db.local_favorites(query(Site::Konachan))
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM posts", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.connection
                .query_row("SELECT my_vote FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            3
        );
    }
    #[test]
    fn local_favorite_filters_keep_unknown_out_of_safe_and_match_literal_tags() {
        let mut db = database();
        for (id, rating) in [
            (1, ContentRating::Safe),
            (2, ContentRating::Unknown),
            (3, ContentRating::Explicit),
        ] {
            let mut item = post(Site::Yandere, id);
            item.content_rating = rating;
            db.add_favorite(item).unwrap();
        }
        let mut spec = query(Site::Yandere);
        spec.rating = Rating::Safe;
        assert_eq!(
            db.local_favorites(spec)
                .unwrap()
                .items
                .iter()
                .map(|p| p.post_id)
                .collect::<Vec<_>>(),
            [1]
        );
        let mut spec = query(Site::Yandere);
        spec.tag = Some("100%".into());
        assert_eq!(db.local_favorites(spec).unwrap().items.len(), 3);
        let mut spec = query(Site::Yandere);
        spec.tag = Some("100".into());
        assert!(db.local_favorites(spec).unwrap().items.is_empty());
    }
    #[test]
    fn local_favorite_keyset_pages_stay_bounded_across_insert_and_remove() {
        let mut db = database();
        for id in 1..=55 {
            db.add_favorite(post(Site::Yandere, id)).unwrap();
        }
        let first = db.local_favorites(query(Site::Yandere)).unwrap();
        assert_eq!(first.items.len(), 24);
        db.add_favorite(post(Site::Yandere, 56)).unwrap();
        db.remove_favorite(FavoriteKey {
            site: Site::Yandere,
            post_id: 30,
        })
        .unwrap();
        let mut spec = query(Site::Yandere);
        spec.before = first.next_before;
        let second = db.local_favorites(spec).unwrap();
        assert_eq!(second.items.len(), 24);
        assert!(
            second
                .items
                .iter()
                .all(|item| item.favorite_id < first.next_before.unwrap())
        );
        assert!(second.items.iter().all(|item| item.post_id != 30));
        let mut spec = query(Site::Yandere);
        spec.before = second.next_before;
        let last = db.local_favorites(spec).unwrap();
        assert_eq!(last.items.len(), 6);
        assert!(last.next_before.is_none());
        let plan:String = db.connection.query_row("EXPLAIN QUERY PLAN SELECT post_id FROM post_tags WHERE site='yandere' AND tag='tattoo'",[],|row|row.get(3)).unwrap();
        assert!(plan.contains("post_tags_search"));
    }
    #[test]
    fn local_favorite_failed_metadata_refresh_rolls_back_entire_snapshot() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 42)).unwrap();
        db.connection.execute_batch("CREATE TRIGGER fail_tag BEFORE INSERT ON post_tags WHEN NEW.tag='bad' BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        let mut item = post(Site::Yandere, 42);
        item.aggregate_score = 999;
        item.tags = vec!["bad".into()];
        assert!(db.add_favorite(item).is_err());
        let saved = db.local_favorites(query(Site::Yandere)).unwrap();
        assert_eq!(saved.items[0].aggregate_score, 42);
        assert_eq!(saved.items[0].tags, ["100%", "tattoo"]);
        let mut invalid = post(Site::Yandere, u64::MAX);
        assert!(db.add_favorite(invalid.clone()).is_err());
        invalid.post_id = 43;
        invalid.tags = vec!["a b".into()];
        assert!(db.add_favorite(invalid).is_err());
        assert_eq!(
            db.local_favorites(query(Site::Yandere))
                .unwrap()
                .items
                .len(),
            1
        );
    }
    #[test]
    fn local_favorite_corrupt_tags_are_errors_and_preserved() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 42)).unwrap();
        db.connection
            .execute_batch("UPDATE post_tags SET tag='corrupt tag' WHERE tag='tattoo';")
            .unwrap();
        assert_eq!(
            db.local_favorites(query(Site::Yandere)).unwrap_err().code,
            "storage_contract"
        );
        assert_eq!(
            db.connection
                .query_row(
                    "SELECT tag FROM post_tags WHERE tag='corrupt tag'",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "corrupt tag"
        );
    }
    #[test]
    fn local_favorite_query_and_key_inputs_are_strict_and_bounded() {
        for raw in [
            r#"{"site":"yandere","postId":1,"url":"other"}"#,
            r#"{"site":"other","postId":1}"#,
        ] {
            assert!(serde_json::from_str::<FavoriteKey>(raw).is_err());
        }
        assert!(
            FavoriteKey {
                site: Site::Yandere,
                post_id: 0
            }
            .validate()
            .is_err()
        );
        for (limit, before, tag) in [
            (0, None, None),
            (49, None, None),
            (24, Some(0), None),
            (24, None, Some("a b".into())),
            (24, None, Some("x".repeat(257))),
        ] {
            assert!(
                FavoriteQuery {
                    site: Site::Yandere,
                    rating: Rating::All,
                    limit,
                    before,
                    tag
                }
                .validate()
                .is_err()
            );
        }
    }
    #[test]
    fn local_favorite_tags_migration_preserves_old_favorites_and_settings() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..6]).unwrap();
        connection.execute_batch("INSERT INTO posts VALUES ('yandere',42,1920,1080,'投稿者','unknown',2); INSERT INTO local_favorites(site,post_id) VALUES ('yandere',42); UPDATE settings SET rating='safe';").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let db = Database { connection };
        assert_eq!(db.settings().unwrap().rating, Rating::Safe);
        let page = db.local_favorites(query(Site::Yandere)).unwrap();
        assert_eq!(page.items.len(), 1);
        assert!(page.items[0].tags.is_empty());
        assert_eq!(page.items[0].content_rating, ContentRating::Unknown);
    }

    #[test]
    fn favorite_batch_is_explicit_site_scoped_idempotent_and_keeps_business_data() {
        let mut db = database();
        for site in [Site::Yandere, Site::Konachan] {
            for id in 1..=4 {
                db.add_favorite(post(site, id)).unwrap();
            }
        }
        db.connection.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',1,2,3,1); INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',2,'test-file','completed');").unwrap();
        assert_eq!(
            db.remove_favorites(FavoriteBatch {
                site: Site::Yandere,
                post_ids: vec![2, 4, 99]
            })
            .unwrap(),
            2
        );
        assert_eq!(
            db.remove_favorites(FavoriteBatch {
                site: Site::Yandere,
                post_ids: vec![2, 4, 99]
            })
            .unwrap(),
            0
        );
        assert_eq!(
            db.local_favorites(query(Site::Yandere))
                .unwrap()
                .items
                .iter()
                .map(|item| item.post_id)
                .collect::<Vec<_>>(),
            [3, 1]
        );
        assert_eq!(
            db.local_favorites(query(Site::Konachan))
                .unwrap()
                .items
                .len(),
            4
        );
        for (table, count) in [
            ("posts", 6),
            ("post_tags", 12),
            ("account_mirror", 1),
            ("downloads", 1),
        ] {
            assert_eq!(
                db.connection
                    .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                count
            );
        }
    }
    #[test]
    fn favorite_batch_rejects_empty_duplicate_invalid_and_unbounded_ids_before_write() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 1)).unwrap();
        for ids in [
            vec![],
            vec![1, 1],
            vec![1, 0],
            vec![1, -1],
            (1..=49).collect(),
        ] {
            assert_eq!(
                db.remove_favorites(FavoriteBatch {
                    site: Site::Yandere,
                    post_ids: ids
                })
                .unwrap_err()
                .code,
                "invalid_input"
            );
            assert!(
                db.is_favorite(FavoriteKey {
                    site: Site::Yandere,
                    post_id: 1
                })
                .unwrap()
            );
        }
        for raw in [
            r#"{"site":"yandere","postIds":[1],"all":true}"#,
            r#"{"site":"yandere"}"#,
            r#"{"site":"other","postIds":[1]}"#,
        ] {
            assert!(serde_json::from_str::<FavoriteBatch>(raw).is_err());
        }
    }
    #[test]
    fn favorite_batch_sql_failure_after_first_delete_rolls_back_all_markers() {
        let mut db = database();
        for id in 1..=3 {
            db.add_favorite(post(Site::Yandere, id)).unwrap();
        }
        db.connection.execute_batch("CREATE TRIGGER fail_batch BEFORE DELETE ON local_favorites WHEN OLD.post_id=2 BEGIN SELECT RAISE(ABORT,'test failure'); END;").unwrap();
        assert!(
            db.remove_favorites(FavoriteBatch {
                site: Site::Yandere,
                post_ids: vec![1, 2, 3]
            })
            .is_err()
        );
        assert_eq!(
            db.local_favorites(query(Site::Yandere))
                .unwrap()
                .items
                .iter()
                .map(|item| item.post_id)
                .collect::<Vec<_>>(),
            [3, 2, 1]
        );
    }

    #[test]
    fn repeated_add_remove_does_not_accumulate_metadata_and_delete_failure_is_atomic() {
        let mut db = database();
        db.add_favorite(post(Site::Konachan, 42)).unwrap();
        for id in 1..=2400 {
            db.add_favorite(post(Site::Yandere, id)).unwrap();
            db.remove_favorite(FavoriteKey {
                site: Site::Yandere,
                post_id: id as i64,
            })
            .unwrap();
        }
        let count: i64 = db
            .connection
            .query_row("SELECT count(*) FROM posts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let tags: i64 = db
            .connection
            .query_row("SELECT count(*) FROM post_tags", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tags, 2);
        db.add_favorite(post(Site::Yandere, 5000)).unwrap();
        db.connection.execute_batch("CREATE TRIGGER refuse_metadata_delete BEFORE DELETE ON posts WHEN OLD.site='yandere' BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
        let key = FavoriteKey {
            site: Site::Yandere,
            post_id: 5000,
        };
        assert!(db.remove_favorite(key).is_err());
        assert!(db.is_favorite(key).unwrap());
        assert_eq!(
            db.local_favorites(query(Site::Yandere)).unwrap().items[0]
                .tags
                .len(),
            2
        );
    }
    #[test]
    fn favorite_batch_does_not_expand_selection_to_hidden_or_new_favorites() {
        let mut db = database();
        let mut hidden = post(Site::Yandere, 1);
        hidden.content_rating = ContentRating::Unknown;
        db.add_favorite(hidden).unwrap();
        db.add_favorite(post(Site::Yandere, 2)).unwrap();
        let mut spec = query(Site::Yandere);
        spec.rating = Rating::Safe;
        let ids = db
            .local_favorites(spec)
            .unwrap()
            .items
            .iter()
            .map(|item| item.post_id)
            .collect();
        db.add_favorite(post(Site::Yandere, 3)).unwrap();
        assert_eq!(
            db.remove_favorites(FavoriteBatch {
                site: Site::Yandere,
                post_ids: ids
            })
            .unwrap(),
            1
        );
        assert_eq!(
            db.local_favorites(query(Site::Yandere))
                .unwrap()
                .items
                .iter()
                .map(|item| item.post_id)
                .collect::<Vec<_>>(),
            [3, 1]
        );
    }
}
