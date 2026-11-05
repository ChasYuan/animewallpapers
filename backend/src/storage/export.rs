use super::{Database, favorites, storage_error, viewed::ViewedPost};
use crate::core::{AppError, Rating, Site};
use std::io::{self, Write};

pub(super) const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_ITEMS: usize = 5000;

#[derive(Debug)]
pub(super) struct FavoriteArchive {
    pub bytes: Vec<u8>,
    pub count: usize,
}
struct BoundedWriter {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for BoundedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if buffer.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(io::Error::other("archive limit"));
        }
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn too_large() -> AppError {
    AppError::new(
        "export_limit",
        "收藏导出超过5000条或16MiB上限，未生成文件，原收藏已保留",
    )
}

impl Database {
    pub(super) fn favorite_archive(&mut self) -> Result<FavoriteArchive, AppError> {
        let tx = self.connection.transaction().map_err(storage_error)?;
        let count: i64 = tx
            .query_row("SELECT count(*) FROM local_favorites", [], |row| row.get(0))
            .map_err(storage_error)?;
        if count > MAX_ITEMS as i64 {
            return Err(too_large());
        }
        let mut writer = BoundedWriter {
            bytes: Vec::new(),
            limit: MAX_BYTES,
        };
        writer
            .write_all(b"{\"format\":\"anime-wallpaper.local-favorites\",\"version\":1,\"items\":[")
            .map_err(|_| too_large())?;
        let mut exported = 0;
        for site in [Site::Yandere, Site::Konachan] {
            let mut before = None;
            loop {
                let page = favorites::read(
                    &tx,
                    super::FavoriteQuery {
                        site,
                        rating: Rating::All,
                        tag: None,
                        before,
                        limit: 48,
                    },
                )?;
                for item in page.items {
                    let snapshot = ViewedPost {
                        site: item.site,
                        post_id: item.post_id as u64,
                        width: item.width,
                        height: item.height,
                        uploader: item.uploader,
                        content_rating: item.content_rating,
                        aggregate_score: item.aggregate_score,
                        tags: item.tags,
                    };
                    snapshot.validate().map_err(|_| {
                        AppError::new(
                            "storage_contract",
                            "收藏快照结构无效，原记录已保留，未生成文件",
                        )
                    })?;
                    if exported != 0 {
                        writer.write_all(b",").map_err(|_| too_large())?;
                    }
                    serde_json::to_writer(&mut writer, &snapshot).map_err(|_| too_large())?;
                    exported += 1;
                    if exported > MAX_ITEMS {
                        return Err(too_large());
                    }
                }
                before = page.next_before;
                if before.is_none() {
                    break;
                }
            }
        }
        if exported as i64 != count {
            return Err(AppError::new(
                "storage_contract",
                "收藏与元数据数量不一致，原记录已保留，未生成文件",
            ));
        }
        writer.write_all(b"]}\n").map_err(|_| too_large())?;
        tx.commit().map_err(storage_error)?;
        Ok(FavoriteArchive {
            bytes: writer.bytes,
            count: exported,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{ContentRating, Post, SearchSpec},
        storage::{MIGRATIONS, migrate},
    };
    use rusqlite::Connection;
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
            uploader: "投稿者\"\\\n".into(),
            content_rating: rating,
            aggregate_score: 12,
            tags: vec!["tattoo".into(), "括号(测试)".into()],
            preview_token: "not-exported".into(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: Vec::new(),
        }
    }
    #[test]
    fn export_includes_both_sites_and_hidden_ratings_but_only_public_snapshot_fields() {
        let mut db = database();
        for (site, id, rating) in [
            (Site::Yandere, 42, ContentRating::Unknown),
            (Site::Yandere, 43, ContentRating::Explicit),
            (Site::Konachan, 42, ContentRating::Safe),
        ] {
            db.add_favorite(post(site, id, rating)).unwrap();
        }
        db.save_rating(Rating::Safe).unwrap();
        db.save_search(SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24))
            .unwrap();
        db.record_view(post(Site::Yandere, 99, ContentRating::Safe))
            .unwrap();
        db.connection.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',999,42,3,1); INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',42,'private-file','completed');").unwrap();
        let settings = serde_json::to_string(&db.settings().unwrap()).unwrap();
        let archive = db.favorite_archive().unwrap();
        assert_eq!(archive.count, 3);
        let json: serde_json::Value = serde_json::from_slice(&archive.bytes).unwrap();
        assert_eq!(json["format"], "anime-wallpaper.local-favorites");
        assert_eq!(json["version"], 1);
        assert_eq!(json.as_object().unwrap().len(), 3);
        let items = json["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["postId"], 43);
        assert_eq!(items[0]["contentRating"], "explicit");
        assert_eq!(items[1]["contentRating"], "unknown");
        assert_eq!(items[2]["site"], "konachan");
        for item in items {
            assert_eq!(item.as_object().unwrap().len(), 8);
            assert!(serde_json::from_value::<ViewedPost>(item.clone()).is_ok());
        }
        let text = String::from_utf8(archive.bytes).unwrap();
        for excluded in [
            "not-exported",
            "private-file",
            "account",
            "myVote",
            "previewToken",
            "favoriteId",
            "history",
        ] {
            assert!(!text.contains(excluded));
        }
        assert_eq!(
            serde_json::to_string(&db.settings().unwrap()).unwrap(),
            settings
        );
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn empty_export_is_valid_and_multiple_pages_are_complete_in_stable_order() {
        let mut db = database();
        let empty = db.favorite_archive().unwrap();
        assert_eq!(empty.count, 0);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&empty.bytes).unwrap()["items"],
            serde_json::json!([])
        );
        for id in 1..=101 {
            db.add_favorite(post(Site::Yandere, id, ContentRating::Safe))
                .unwrap();
        }
        let first = db.favorite_archive().unwrap();
        let second = db.favorite_archive().unwrap();
        assert_eq!(first.bytes, second.bytes);
        assert_eq!(first.count, 101);
        let json: serde_json::Value = serde_json::from_slice(&first.bytes).unwrap();
        let ids: Vec<u64> = json["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["postId"].as_u64().unwrap())
            .collect();
        assert_eq!(ids, (1..=101).rev().collect::<Vec<_>>());
    }
    #[test]
    fn item_and_encoded_byte_limits_reject_instead_of_truncating() {
        let mut db = database();
        db.connection.execute_batch("WITH RECURSIVE ids(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM ids WHERE n<5001) INSERT INTO posts SELECT 'yandere',n,1,1,'','safe',0 FROM ids; INSERT INTO local_favorites(site,post_id) SELECT site,post_id FROM posts;").unwrap();
        assert_eq!(db.favorite_archive().unwrap_err().code, "export_limit");
        db.connection
            .execute("DELETE FROM local_favorites WHERE post_id>5000", [])
            .unwrap();
        assert_eq!(db.favorite_archive().unwrap().count, 5000);
        let mut writer = BoundedWriter {
            bytes: vec![],
            limit: 3,
        };
        writer.write_all(b"abc").unwrap();
        assert!(writer.write_all(b"d").is_err());
        assert_eq!(writer.bytes, b"abc");
        let mut large = database();
        let mut item = post(Site::Yandere, 1, ContentRating::Safe);
        item.tags = vec!["x".repeat(32768)];
        for id in 1..=520 {
            item.post_id = id;
            large.add_favorite(item.clone()).unwrap();
        }
        assert_eq!(large.favorite_archive().unwrap_err().code, "export_limit");
        assert_eq!(
            large
                .connection
                .query_row("SELECT count(*) FROM local_favorites", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            520
        );
    }
    #[test]
    fn corrupt_tags_and_missing_metadata_fail_without_altering_original_records() {
        let mut db = database();
        db.add_favorite(post(Site::Yandere, 42, ContentRating::Safe))
            .unwrap();
        db.connection
            .execute(
                "UPDATE post_tags SET tag='invalid tag' WHERE tag='tattoo'",
                [],
            )
            .unwrap();
        assert_eq!(db.favorite_archive().unwrap_err().code, "storage_contract");
        assert_eq!(
            db.connection
                .query_row(
                    "SELECT tag FROM post_tags WHERE tag='invalid tag'",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "invalid tag"
        );
        db.connection.execute("DELETE FROM post_tags", []).unwrap();
        // 构造历史损坏库，正常运行仍启用外键约束。
        db.connection
            .execute_batch("PRAGMA foreign_keys=OFF;")
            .unwrap();
        db.connection.execute("DELETE FROM posts", []).unwrap();
        assert_eq!(db.favorite_archive().unwrap_err().code, "storage_contract");
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM local_favorites", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}
