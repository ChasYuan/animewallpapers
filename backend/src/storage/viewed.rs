use super::{
    Database,
    favorites::{validate_post, validate_post_fields},
    storage_error,
};
use crate::core::{AppError, ContentRating, Post, Rating, Site};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

const MAX_HISTORY: usize = 200;

// 只保存公开元数据快照，不能持久化会话标识、远端URL或凭据。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewedPost {
    pub site: Site,
    pub post_id: u64,
    pub width: u32,
    pub height: u32,
    pub uploader: String,
    pub content_rating: ContentRating,
    pub aggregate_score: i64,
    pub tags: Vec<String>,
}
impl From<Post> for ViewedPost {
    fn from(post: Post) -> Self {
        Self {
            site: post.site,
            post_id: post.post_id,
            width: post.width,
            height: post.height,
            uploader: post.uploader,
            content_rating: post.content_rating,
            aggregate_score: post.aggregate_score,
            tags: post.tags,
        }
    }
}
impl ViewedPost {
    pub(super) fn validate(&self) -> Result<(), AppError> {
        validate_post_fields(
            self.site,
            self.post_id,
            self.width,
            self.height,
            &self.uploader,
            &self.tags,
        )
        .map(|_| ())
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewEntry {
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub id: i64,
    #[serde(serialize_with = "serialize_history_post")]
    pub post: ViewedPost,
}
// 仅历史IPC使用无损整数；ViewedPost本身仍按原数字格式保存SQLite快照。
fn serialize_history_post<S: serde::Serializer>(
    post: &ViewedPost,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Wire<'a> {
        site: Site,
        #[serde(serialize_with = "super::ipc_integer::serialize_unsigned")]
        post_id: u64,
        width: u32,
        height: u32,
        uploader: &'a str,
        content_rating: ContentRating,
        #[serde(serialize_with = "super::ipc_integer::serialize")]
        aggregate_score: i64,
        tags: &'a [String],
    }
    Wire {
        site: post.site,
        post_id: post.post_id,
        width: post.width,
        height: post.height,
        uploader: &post.uploader,
        content_rating: post.content_rating,
        aggregate_score: post.aggregate_score,
        tags: &post.tags,
    }
    .serialize(serializer)
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewQuery {
    pub site: Site,
    pub rating: Rating,
    #[serde(default, deserialize_with = "super::ipc_integer::deserialize_option")]
    pub before: Option<i64>,
    pub limit: u32,
}
impl ViewQuery {
    pub fn validate(&self) -> Result<(), AppError> {
        if !(1..=48).contains(&self.limit) || self.before.is_some_and(|id| id <= 0) {
            return Err(AppError::new("invalid_input", "查看历史分页参数无效"));
        }
        Ok(())
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewPage {
    pub items: Vec<ViewEntry>,
    #[serde(serialize_with = "super::ipc_integer::serialize_option")]
    pub next_before: Option<i64>,
}

fn decode_row(row: (i64, String, i64, String)) -> Result<ViewEntry, AppError> {
    let invalid = || AppError::new("storage_contract", "查看历史结构无效，原记录已保留");
    let (id, site, post_id, json) = row;
    if id <= 0 || json.len() > 131072 {
        return Err(invalid());
    }
    let post: ViewedPost = serde_json::from_str(&json).map_err(|_| invalid())?;
    post.validate().map_err(|_| invalid())?;
    if post.site.name() != site || post.post_id != post_id as u64 {
        return Err(invalid());
    }
    Ok(ViewEntry { id, post })
}

fn read(connection: &Connection) -> Result<Vec<ViewEntry>, AppError> {
    let mut statement = connection.prepare("SELECT history_id,site,post_id,snapshot FROM view_history ORDER BY history_id DESC LIMIT 201").map_err(storage_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(storage_error)?;
    let invalid = || AppError::new("storage_contract", "查看历史结构无效，原记录已保留");
    let mut items = Vec::new();
    for row in rows {
        items.push(decode_row(row.map_err(storage_error)?)?);
    }
    if items.len() > MAX_HISTORY {
        return Err(invalid());
    }
    Ok(items)
}

impl Database {
    pub fn record_view(&mut self, post: Post) -> Result<(), AppError> {
        let id = validate_post(&post)?;
        let snapshot = ViewedPost::from(post);
        let json = serde_json::to_string(&snapshot)
            .map_err(|_| AppError::new("invalid_input", "无法保存查看历史"))?;
        if json.len() > 131072 {
            return Err(AppError::new("invalid_input", "查看历史快照超出上限"));
        }
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        read(&tx)?;
        tx.execute(
            "DELETE FROM view_history WHERE site=?1 AND post_id=?2",
            params![snapshot.site.name(), id],
        )
        .map_err(storage_error)?;
        tx.execute(
            "INSERT INTO view_history(site,post_id,snapshot) VALUES (?1,?2,?3)",
            params![snapshot.site.name(), id, json],
        )
        .map_err(storage_error)?;
        tx.execute("DELETE FROM view_history WHERE history_id NOT IN (SELECT history_id FROM view_history ORDER BY history_id DESC LIMIT 200)", []).map_err(storage_error)?;
        tx.commit().map_err(storage_error)
    }
    pub fn view_history(&self, query: ViewQuery) -> Result<ViewPage, AppError> {
        query.validate()?;
        let invalid = || AppError::new("storage_contract", "查看历史结构无效，原记录已保留");
        let overflow: bool = self
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM view_history LIMIT 1 OFFSET 200)",
                [],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        if overflow {
            return Err(invalid());
        }
        // 下推 site 与 history_id 游标到 view_history_site_page 索引，仅惰性解码当前页所需快照。
        let mut statement = self
            .connection
            .prepare(if query.before.is_some() {
                "SELECT history_id,site,post_id,snapshot FROM view_history WHERE site=?1 AND history_id<?2 ORDER BY history_id DESC LIMIT 201"
            } else {
                "SELECT history_id,site,post_id,snapshot FROM view_history WHERE site=?1 ORDER BY history_id DESC LIMIT 201"
            })
            .map_err(storage_error)?;
        let map_row = |row: &rusqlite::Row<'_>| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        };
        let rows = if let Some(before) = query.before {
            statement
                .query_map(params![query.site.name(), before], map_row)
                .map_err(storage_error)?
        } else {
            statement
                .query_map([query.site.name()], map_row)
                .map_err(storage_error)?
        };
        let target = query.limit as usize + 1;
        let mut items = Vec::with_capacity(target);
        for row in rows {
            let entry = decode_row(row.map_err(storage_error)?)?;
            if query.rating.allows(entry.post.content_rating) {
                items.push(entry);
                if items.len() >= target {
                    break;
                }
            }
        }
        let has_next = items.len() > query.limit as usize;
        items.truncate(query.limit as usize);
        let next_before = if has_next {
            items.last().map(|entry| entry.id)
        } else {
            None
        };
        Ok(ViewPage { items, next_before })
    }
    pub fn clear_view_history(&mut self) -> Result<(), AppError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        read(&tx)?;
        tx.execute("DELETE FROM view_history", [])
            .map_err(storage_error)?;
        tx.commit().map_err(storage_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::SearchSpec;
    use crate::storage::{FavoriteKey, MIGRATIONS, migrate};
    fn database() -> Database {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn post(site: Site, id: u64, rating: ContentRating) -> Post {
        Post {
            site,
            post_id: id,
            width: 1920,
            height: 1080,
            uploader: "投稿者".into(),
            content_rating: rating,
            aggregate_score: 12,
            tags: vec!["tattoo".into()],
            preview_token: "会话标识不能入库".into(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: Vec::new(),
        }
    }
    fn query(site: Site, rating: Rating) -> ViewQuery {
        ViewQuery {
            site,
            rating,
            before: None,
            limit: 20,
        }
    }
    #[test]
    fn history_wire_preserves_i64_metadata_but_database_snapshot_keeps_numeric_format() {
        let mut db = database();
        let base = 9_007_199_254_740_992_i64;
        let mut first = post(Site::Yandere, base as u64, ContentRating::Safe);
        first.aggregate_score = i64::MIN;
        db.record_view(first).unwrap();
        db.record_view(post(Site::Yandere, (base + 1) as u64, ContentRating::Safe))
            .unwrap();
        db.connection
            .execute("UPDATE view_history SET history_id=history_id+?1", [base])
            .unwrap();
        let raw: String = db
            .connection
            .query_row(
                "SELECT snapshot FROM view_history WHERE post_id=?1",
                [base],
                |row| row.get(0),
            )
            .unwrap();
        let stored: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(stored["postId"].as_u64(), Some(base as u64));
        assert_eq!(stored["aggregateScore"].as_i64(), Some(i64::MIN));
        let first = db
            .view_history(ViewQuery {
                limit: 1,
                ..query(Site::Yandere, Rating::All)
            })
            .unwrap();
        let wire = serde_json::to_value(&first).unwrap();
        assert_eq!(wire["items"][0]["id"], (base + 2).to_string());
        assert_eq!(wire["items"][0]["post"]["postId"], (base + 1).to_string());
        let next:ViewQuery=serde_json::from_value(serde_json::json!({"site":"yandere","rating":"all","before":wire["nextBefore"],"limit":1})).unwrap();
        let second = serde_json::to_value(db.view_history(next).unwrap()).unwrap();
        assert_eq!(second["items"][0]["post"]["postId"], base.to_string());
        assert_eq!(
            second["items"][0]["post"]["aggregateScore"],
            i64::MIN.to_string()
        );
        assert_eq!(
            db.connection
                .query_row(
                    "SELECT snapshot FROM view_history WHERE post_id=?1",
                    [base],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            raw
        );
        assert!(
            serde_json::from_value::<ViewQuery>(
                serde_json::json!({"site":"yandere","rating":"all","before":base,"limit":1})
            )
            .is_err()
        );
    }
    #[test]
    fn view_history_is_bounded_promoted_and_keyset_paged() {
        let mut db = database();
        for id in 1..=205 {
            db.record_view(post(Site::Yandere, id, ContentRating::Safe))
                .unwrap();
        }
        assert_eq!(read(&db.connection).unwrap().len(), 200);
        assert_eq!(
            read(&db.connection).unwrap().last().unwrap().post.post_id,
            6
        );
        let mut updated = post(Site::Yandere, 6, ContentRating::Safe);
        updated.aggregate_score = 99;
        db.record_view(updated).unwrap();
        let all = read(&db.connection).unwrap();
        assert_eq!(all.len(), 200);
        assert_eq!(all[0].post.post_id, 6);
        assert_eq!(all[0].post.aggregate_score, 99);
        let mut before = None;
        let mut ids = Vec::new();
        let mut pages = 0;
        loop {
            let mut spec = query(Site::Yandere, Rating::All);
            spec.before = before;
            let page = db.view_history(spec).unwrap();
            pages += 1;
            ids.extend(page.items.iter().map(|item| item.post.post_id));
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        assert_eq!(pages, 10);
        assert_eq!(ids.len(), 200);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 200);
    }
    #[test]
    fn site_rating_and_snapshot_are_independent_of_favorite_metadata() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 42, ContentRating::Safe))
            .unwrap();
        db.record_view(post(Site::Yandere, 42, ContentRating::Unknown))
            .unwrap();
        db.record_view(post(Site::Konachan, 42, ContentRating::Explicit))
            .unwrap();
        assert!(
            db.view_history(query(Site::Yandere, Rating::Safe))
                .unwrap()
                .items
                .is_empty()
        );
        assert_eq!(
            db.view_history(query(Site::Yandere, Rating::All))
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(
            db.view_history(query(Site::Konachan, Rating::Explicit))
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(
            db.view_history(query(Site::Konachan, Rating::Safe))
                .unwrap()
                .items
                .is_empty()
        );
        let favorite_rating: String = db
            .connection
            .query_row("SELECT content_rating FROM posts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(favorite_rating, "safe");
        let raw: String = db
            .connection
            .query_row("SELECT snapshot FROM view_history LIMIT 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert!(!raw.contains("previewToken"));
        assert!(!raw.contains("会话标识"));
        assert!(!raw.contains("url"));
    }
    #[test]
    fn insert_failure_preserves_order_metadata_and_eviction_candidates() {
        let mut db = database();
        for id in 1..=200 {
            db.record_view(post(Site::Yandere, id, ContentRating::Safe))
                .unwrap();
        }
        let before = serde_json::to_string(&read(&db.connection).unwrap()).unwrap();
        db.connection.execute_batch("CREATE TRIGGER fail_view BEFORE INSERT ON view_history BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(
            db.record_view(post(Site::Yandere, 1, ContentRating::Explicit))
                .is_err()
        );
        assert!(
            db.record_view(post(Site::Yandere, 201, ContentRating::Safe))
                .is_err()
        );
        assert_eq!(
            serde_json::to_string(&read(&db.connection).unwrap()).unwrap(),
            before
        );
    }
    #[test]
    fn clear_keeps_queries_favorites_settings_and_private_business_records() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 42, ContentRating::Safe))
            .unwrap();
        db.save_search(SearchSpec::new(Site::Yandere, Rating::All, 1, 24))
            .unwrap();
        db.save_rating(Rating::Safe).unwrap();
        let spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
        db.change_saved_search(
            serde_json::from_value(serde_json::json!({"kind":"create","name":"首页","spec":spec}))
                .unwrap(),
        )
        .unwrap();
        db.change_saved_search(
            serde_json::from_value(serde_json::json!({"kind":"setHome","id":1})).unwrap(),
        )
        .unwrap();
        db.connection.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',1,42,3,1); INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',42,'test-file','completed');").unwrap();
        let settings = serde_json::to_string(&db.settings().unwrap()).unwrap();
        db.record_view(post(Site::Yandere, 42, ContentRating::Safe))
            .unwrap();
        db.record_view(post(Site::Konachan, 42, ContentRating::Unknown))
            .unwrap();
        db.clear_view_history().unwrap();
        assert!(read(&db.connection).unwrap().is_empty());
        assert_eq!(
            serde_json::to_string(&db.settings().unwrap()).unwrap(),
            settings
        );
        assert!(
            db.is_favorite(FavoriteKey {
                site: Site::Yandere,
                post_id: 42
            })
            .unwrap()
        );
        assert_eq!(db.saved_searches().unwrap().len(), 1);
        assert_eq!(
            db.search_history(super::super::HistoryQuery {
                before: None,
                limit: 20
            })
            .unwrap()
            .items
            .len(),
            1
        );
        assert_eq!(
            db.connection
                .query_row("SELECT my_vote FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert_eq!(
            db.connection
                .query_row("SELECT destination FROM downloads", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "test-file"
        );
    }
    #[test]
    fn invalid_inputs_and_corrupt_snapshots_are_rejected_and_preserved() {
        let mut db = database();
        for (limit, before) in [(0, None), (49, None), (20, Some(0))] {
            let mut spec = query(Site::Yandere, Rating::All);
            spec.limit = limit;
            spec.before = before;
            assert!(db.view_history(spec).is_err());
        }
        assert!(
            serde_json::from_str::<ViewQuery>(
                r#"{"site":"yandere","rating":"all","limit":20,"allSites":true}"#
            )
            .is_err()
        );
        for id in [0, u64::MAX] {
            assert!(
                db.record_view(post(Site::Yandere, id, ContentRating::Safe))
                    .is_err()
            );
        }
        let mut invalid = post(Site::Yandere, 42, ContentRating::Safe);
        invalid.tags = vec!["invalid tag".into()];
        assert!(db.record_view(invalid).is_err());
        db.record_view(post(Site::Yandere, 42, ContentRating::Safe))
            .unwrap();
        db.connection
            .execute("UPDATE view_history SET post_id=43", [])
            .unwrap();
        assert_eq!(
            db.view_history(query(Site::Yandere, Rating::All))
                .unwrap_err()
                .code,
            "storage_contract"
        );
        assert!(db.clear_view_history().is_err());
        assert!(
            db.record_view(post(Site::Yandere, 44, ContentRating::Safe))
                .is_err()
        );
        assert_eq!(
            db.connection
                .query_row("SELECT post_id FROM view_history", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            43
        );
        let mut raw = serde_json::to_value(ViewedPost::from(post(
            Site::Yandere,
            42,
            ContentRating::Safe,
        )))
        .unwrap();
        raw["previewToken"] = serde_json::json!("forbidden");
        assert!(serde_json::from_value::<ViewedPost>(raw).is_err());
    }
    #[test]
    fn migration_preserves_queries_and_starts_with_empty_image_history() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..8]).unwrap();
        let mut db = Database { connection };
        // 构造版本 8 的记录，不能调用会读回最新 Settings 的保存入口。
        let spec =
            serde_json::to_string(&SearchSpec::new(Site::Yandere, Rating::All, 1, 24)).unwrap();
        db.connection
            .execute("UPDATE settings SET last_search=?1", [&spec])
            .unwrap();
        db.connection
            .execute("INSERT INTO search_history(spec) VALUES (?1)", [&spec])
            .unwrap();
        db.add_favorite(post(Site::Yandere, 42, ContentRating::Safe))
            .unwrap();
        migrate(&mut db.connection, MIGRATIONS).unwrap();
        migrate(&mut db.connection, MIGRATIONS).unwrap();
        assert!(read(&db.connection).unwrap().is_empty());
        assert!(
            db.is_favorite(FavoriteKey {
                site: Site::Yandere,
                post_id: 42
            })
            .unwrap()
        );
        assert!(db.settings().unwrap().last_search.is_some());
        assert_eq!(
            db.search_history(super::super::HistoryQuery {
                before: None,
                limit: 20
            })
            .unwrap()
            .items
            .len(),
            1
        );
    }
}
