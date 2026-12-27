//! 手动审阅与容量维护仅清理可信成功记录；不触碰图片、未决证据或ID高水位。
use super::*;
use std::sync::Arc;

const COMPLETED_METADATA: &str = "state='completed' AND error_code IS NULL AND expected_bytes>0 AND committed_bytes=expected_bytes AND length(sha256)=64 AND sha256 NOT GLOB '*[^0-9a-f]*' AND width>0 AND height>0";
const ELIGIBLE: &str = "state='completed' AND needs_verification=0 AND error_code IS NULL AND expected_bytes>0 AND committed_bytes=expected_bytes AND length(sha256)=64 AND sha256 NOT GLOB '*[^0-9a-f]*' AND width>0 AND height>0";

// 留出足够余量，避免每下载一张就清理一次；按ID保留最近的成功记录。
pub(super) fn trim_successful_history(
    connection: &rusqlite::Connection,
) -> Result<usize, AppError> {
    connection.execute(&format!(
        "DELETE FROM downloads WHERE task_id IN (SELECT task_id FROM downloads WHERE {ELIGIBLE} ORDER BY task_id DESC LIMIT 1000 OFFSET 500)"
    ), []).map_err(storage_error)
}

// 仅在已达 1000 条硬上限且常规裁剪仍无法腾挪时触发：对全部“历史已完整提交、无错、具备完整元数据”的已完成记录
// （合并已核验与仅因重启待复验行）按 task_id 保留最近 500 条并淘汰最旧超额行，杜绝 500+500=1000 边界死锁；
// 绝不删未完成/失败/异常/无元数据旧行，也不触碰磁盘文件。
pub(super) fn trim_unverified_completed_history(
    connection: &rusqlite::Connection,
) -> Result<usize, AppError> {
    connection.execute(&format!(
        "DELETE FROM downloads WHERE task_id IN (SELECT task_id FROM downloads WHERE {COMPLETED_METADATA} ORDER BY task_id DESC LIMIT 1000 OFFSET 500)"
    ), []).map_err(storage_error)
}

#[derive(Debug)]
pub struct DownloadHistoryReview {
    owner: Arc<()>,
    items: Vec<DownloadTask>,
}
impl DownloadHistoryReview {
    pub fn items(&self) -> &[DownloadTask] {
        &self.items
    }
}

impl Database {
    pub(super) fn review_download_history(
        &self,
        before: Option<i64>,
    ) -> Result<Vec<DownloadTask>, AppError> {
        if before.is_some_and(|id| id <= 0) {
            return Err(invalid());
        }
        let mut statement = self
            .connection
            .prepare(&format!(
                "{SELECT} WHERE {ELIGIBLE} AND (?1 IS NULL OR task_id<?1) ORDER BY task_id DESC LIMIT 24"
            ))
            .map_err(storage_error)?;
        statement
            .query_map([before], read)
            .map_err(storage_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(storage_error)
    }

    pub(super) fn clear_download_history(
        &mut self,
        items: Vec<DownloadTask>,
    ) -> Result<u32, AppError> {
        if items.is_empty()
            || items.len() > 24
            || items
                .iter()
                .any(|task| task.task_id <= 0 || task.revision < 0)
        {
            return Err(invalid());
        }
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        for task in &items {
            let changed = tx.execute(&format!(
                "DELETE FROM downloads WHERE task_id=?1 AND revision=?2 AND site=?3 AND post_id=?4 AND destination=?5 AND variant=?6 AND format=?7 AND {ELIGIBLE}"
            ), params![task.task_id, task.revision, task.site.name(), task.post_id as i64,
                task.destination, task.variant, if task.format == FileFormat::Png { "png" } else { "jpeg" }])
                .map_err(storage_error)?;
            if changed != 1 {
                return Err(AppError::new(
                    "download_history_stale",
                    "下载记录已变化，请重新审阅后清理",
                ));
            }
        }
        // AUTOINCREMENT序列不修改；新任务不会复用已删除的ID。
        tx.commit().map_err(storage_error)?;
        Ok(items.len() as u32)
    }
}

impl Storage {
    pub async fn review_download_history(
        &self,
        before: Option<i64>,
    ) -> Result<DownloadHistoryReview, AppError> {
        match self.download_request(Action::ReviewHistory(before)).await? {
            Response::History(items) => Ok(DownloadHistoryReview {
                owner: self.identity.clone(),
                items,
            }),
            _ => Err(invalid()),
        }
    }

    pub async fn clear_download_history(
        &self,
        review: DownloadHistoryReview,
    ) -> Result<u32, AppError> {
        if !Arc::ptr_eq(&self.identity, &review.owner) {
            return Err(AppError::new(
                "download_history_stale",
                "下载记录审阅已失效，请重新审阅",
            ));
        }
        match self
            .download_request(Action::ClearHistory(review.items))
            .await?
        {
            Response::Cleared(count) => Ok(count),
            _ => Err(invalid()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MIGRATIONS, migrate};

    fn database() -> Database {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn task(db: &mut Database, action: Action) -> DownloadTask {
        match db.download_action(action).unwrap() {
            Response::Task(task) => task,
            _ => panic!("缺少下载记录"),
        }
    }
    fn complete(db: &mut Database, post: u64, error: Option<&str>) -> DownloadTask {
        let first = task(
            db,
            Action::Create(Site::Yandere, post, format!("/preserved/{post}.jpg")),
        );
        let prepared = task(db, Action::Prepare(first, 100, "a".repeat(64), 32, 24));
        task(db, Action::Finish(prepared, true, error.map(str::to_owned)))
    }
    fn count(db: &Database) -> u32 {
        db.connection
            .query_row("SELECT count(*) FROM downloads", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn review_excludes_unresolved_errors_legacy_and_unverified_receipts() {
        let mut db = database();
        let clean = complete(&mut db, 1, None);
        complete(&mut db, 2, Some("download_cleanup"));
        let unknown = complete(&mut db, 3, None);
        db.connection
            .execute(
                "UPDATE downloads SET needs_verification=1 WHERE task_id=?1",
                [unknown.task_id],
            )
            .unwrap();
        let bad_hash = complete(&mut db, 4, None);
        db.connection
            .execute(
                "UPDATE downloads SET sha256=?1 WHERE task_id=?2",
                params!["x".repeat(64), bad_hash.task_id],
            )
            .unwrap();
        for (id, state) in [
            (5, "paused"),
            (6, "pending"),
            (7, "transferring"),
            (8, "failed"),
            (9, "completed"),
        ] {
            db.connection.execute("INSERT INTO downloads(site,post_id,destination,state) VALUES('yandere',?1,?2,?3)", params![id, format!("/keep/{id}"),state]).unwrap();
        }
        let review = db.review_download_history(None).unwrap();
        assert_eq!(
            review.iter().map(|task| task.task_id).collect::<Vec<_>>(),
            vec![clean.task_id]
        );
        assert_eq!(db.clear_download_history(review).unwrap(), 1);
        assert_eq!(count(&db), 8);
        assert!(db.review_download_history(Some(0)).is_err());
    }

    #[test]
    fn stale_last_revision_and_sql_failure_roll_back_the_entire_reviewed_batch() {
        let mut db = database();
        for id in 1..=3 {
            complete(&mut db, id, None);
        }
        let review = db.review_download_history(None).unwrap();
        let last = review.last().unwrap().task_id;
        db.connection
            .execute(
                "UPDATE downloads SET revision=revision+1 WHERE task_id=?1",
                [last],
            )
            .unwrap();
        assert_eq!(
            db.clear_download_history(review).unwrap_err().code,
            "download_history_stale"
        );
        assert_eq!(count(&db), 3);
        let review = db.review_download_history(None).unwrap();
        db.connection.execute_batch(&format!("CREATE TRIGGER refuse_history BEFORE DELETE ON downloads WHEN old.task_id={last} BEGIN SELECT RAISE(ABORT,'private file'); END;")).unwrap();
        let error = db.clear_download_history(review).unwrap_err();
        assert_eq!(error.code, "storage");
        assert!(!error.message.contains("private"));
        assert_eq!(count(&db), 3);
        assert!(db.clear_download_history(vec![]).is_err());
    }

    #[test]
    fn bounded_cleanup_restores_capacity_keeps_new_records_and_preserves_id_high_watermark() {
        let mut db = database();
        db.connection.execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000) INSERT INTO downloads(site,post_id,destination,state,revision,expected_bytes,committed_bytes,sha256,width,height,needs_verification) SELECT 'yandere',x,'/keep/'||x,'completed',1,100,100,?1,32,24,0 FROM n", ["a".repeat(64)]).unwrap();
        let created = task(&mut db, Action::Create(Site::Yandere, 1001, "/new".into()));
        assert_eq!(created.task_id, 1001);
        assert_eq!(count(&db), 501);
        assert!(db.download_find(500).unwrap().is_none());
        assert!(db.download_find(501).unwrap().is_some());
        let review = db.review_download_history(None).unwrap();
        assert_eq!(review.len(), 24);
        assert_eq!(review.first().unwrap().task_id, 1000);
        assert_eq!(review.last().unwrap().task_id, 977);
        assert_eq!(db.clear_download_history(review).unwrap(), 24);
        let newest = complete(&mut db, 1002, None);
        assert_eq!(newest.task_id, 1002);
        let older = db.review_download_history(Some(977)).unwrap();
        assert_eq!(older.len(), 24);
        complete(&mut db, 1003, None);
        assert_eq!(db.clear_download_history(older).unwrap(), 24);
        assert_eq!(db.download_get(newest.task_id).unwrap().state, "completed");
        let saved = db.review_download_history(None).unwrap();
        let duplicate = vec![saved[0].clone(), saved[0].clone()];
        let before = count(&db);
        assert!(db.clear_download_history(duplicate).is_err());
        assert_eq!(count(&db), before);
    }

    #[test]
    fn automatic_retention_keeps_unresolved_receipts_and_rolls_back_on_failure() {
        let mut db = database();
        db.connection.execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<800) INSERT INTO downloads(site,post_id,destination,state,revision,expected_bytes,committed_bytes,sha256,width,height,needs_verification) SELECT 'yandere',x,'/keep/'||x,'completed',1,100,100,?1,32,24,0 FROM n", ["a".repeat(64)]).unwrap();
        db.connection.execute_batch("UPDATE downloads SET needs_verification=1 WHERE task_id=1; UPDATE downloads SET state='failed' WHERE task_id=2; UPDATE downloads SET error_code='download_cleanup' WHERE task_id=3; UPDATE downloads SET state='transferring' WHERE task_id=4; CREATE TRIGGER refuse_retention BEFORE DELETE ON downloads WHEN OLD.task_id=6 BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
        assert!(
            db.download_action(Action::Create(Site::Yandere, 801, "/new".into()))
                .is_err()
        );
        assert_eq!(count(&db), 800);
        db.connection
            .execute_batch("DROP TRIGGER refuse_retention;")
            .unwrap();
        let newest = task(&mut db, Action::Create(Site::Yandere, 801, "/new".into()));
        assert_eq!(newest.task_id, 801);
        assert_eq!(count(&db), 505);
        for id in 1..=4 {
            assert!(db.download_find(id).unwrap().is_some());
        }
        assert!(db.download_find(300).unwrap().is_none());
        assert!(db.download_find(301).unwrap().is_some());
    }

    #[test]
    fn repeated_successful_downloads_stay_bounded_without_reusing_ids() {
        let mut db = database();
        for post in 1..=2400 {
            let saved = complete(&mut db, post, None);
            assert_eq!(saved.task_id, post as i64);
        }
        assert_eq!(count(&db), 600);
        assert!(db.download_find(1800).unwrap().is_none());
        assert_eq!(db.download_get(2400).unwrap().state, "completed");
    }

    #[tokio::test]
    async fn review_capability_cannot_cross_storage_instances_but_allows_the_original_clone() {
        let root = std::env::temp_dir().join(format!(
            "animewallpaper-download-history-owner-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let a = Storage::start(root.join("a")).unwrap();
        let b = Storage::start(root.join("b")).unwrap();
        for storage in [&a, &b] {
            let initial = storage
                .create_download(Site::Yandere, 1, "/preserved/1.jpg".into())
                .await
                .unwrap();
            let ready = storage
                .prepare_download(initial, 100, "a".repeat(64), 32, 24)
                .await
                .unwrap();
            storage.finish_download(ready, true, None).await.unwrap();
        }
        let review = a.review_download_history(None).await.unwrap();
        assert_eq!(
            b.clear_download_history(review).await.unwrap_err().code,
            "download_history_stale"
        );
        assert_eq!(a.download_page(None, 24).await.unwrap().items.len(), 1);
        assert_eq!(b.download_page(None, 24).await.unwrap().items.len(), 1);
        let review = a.review_download_history(None).await.unwrap();
        assert_eq!(a.clone().clear_download_history(review).await.unwrap(), 1);
        assert_eq!(b.download_page(None, 24).await.unwrap().items.len(), 1);
        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn thousand_unverified_completed_rows_trim_oldest_half_instead_of_deadlocking_capacity() {
        let mut db = database();
        // 插入 1 条失败记录和 999 条完整已提交记录，再模拟重启全部翻为待核验（例如未记住外置目录）。
        let failed = task(
            &mut db,
            Action::Create(Site::Yandere, 1, "/preserved/failed.jpg".into()),
        );
        task(
            &mut db,
            Action::Finish(failed, false, Some("download_integrity".into())),
        );
        for post in 2..=1000 {
            db.connection
                .execute(
                    "INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification) VALUES ('yandere',?1,?2,'completed',100,100,?3,32,24,0)",
                    params![post as i64, format!("/external/{post}.jpg"), "a".repeat(64)],
                )
                .unwrap();
        }
        super::recover(&db.connection).unwrap();
        assert_eq!(count(&db), 1000);
        // 第 1001 次创建不得因全为待复验历史而永久死锁，应仅裁剪最旧的一半完整历史并保留失败行。
        let newest = task(
            &mut db,
            Action::Create(Site::Yandere, 1001, "/external/1001.jpg".into()),
        );
        assert_eq!(newest.task_id, 1001);
        assert_eq!(count(&db), 502);
        assert!(
            db.download_find(1).unwrap().is_some(),
            "失败记录绝不可自动删除"
        );
        assert!(
            db.download_find(2).unwrap().is_none(),
            "最旧的待复验完整历史应被裁剪"
        );
        assert!(
            db.download_find(1000).unwrap().is_some(),
            "最近的待复验完整历史应保留"
        );
    }

    #[test]
    fn mixed_five_hundred_verified_and_five_hundred_unverified_rows_do_not_deadlock_capacity() {
        let mut db = database();
        for post in 1..=500 {
            db.connection
                .execute(
                    "INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification) VALUES ('yandere',?1,?2,'completed',100,100,?3,32,24,0)",
                    params![post as i64, format!("/verified/{post}.jpg"), "a".repeat(64)],
                )
                .unwrap();
        }
        for post in 501..=1000 {
            db.connection
                .execute(
                    "INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification) VALUES ('yandere',?1,?2,'completed',100,100,?3,32,24,1)",
                    params![post as i64, format!("/unverified/{post}.jpg"), "b".repeat(64)],
                )
                .unwrap();
        }
        assert_eq!(count(&db), 1000);
        let newest = task(
            &mut db,
            Action::Create(Site::Yandere, 1001, "/external/1001.jpg".into()),
        );
        assert_eq!(newest.task_id, 1001);
        assert_eq!(count(&db), 501);
        assert!(db.download_find(1).unwrap().is_none());
        assert!(db.download_find(500).unwrap().is_none());
        assert!(db.download_find(501).unwrap().is_some());
        assert!(db.download_find(1000).unwrap().is_some());
    }
}
