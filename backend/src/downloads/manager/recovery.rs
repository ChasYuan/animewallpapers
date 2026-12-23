//! 启动时只检查已登记的本地预览；不发网络、不覆盖／重下损坏文件。
use super::{Downloads, verify_and_cleanup};
use crate::{core::AppError, storage::download_tasks::DownloadTask};
use serde::Serialize;
use std::{sync::Arc, sync::atomic::Ordering, time::Duration};

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryStatus {
    pub running: bool,
    pub checked: u32,
    pub verified: u32,
    pub missing: u32,
    pub failed: u32,
    pub skipped: u32,
    pub incomplete: bool,
}

impl Downloads {
    pub fn recovery_status(&self) -> RecoveryStatus {
        self.recovery.lock().expect("下载恢复状态锁").clone()
    }
    pub fn start_recovery(self: &Arc<Self>) {
        if self.recovery_started.swap(true, Ordering::AcqRel) {
            return;
        }
        self.recovery.lock().expect("下载恢复状态锁").running = true;
        let manager = self.clone();
        let handle = crate::runtime::spawn(async move {
            manager.run_recovery(Duration::from_millis(250)).await;
        });
        *self.recovery_task.lock().expect("下载恢复任务锁") = Some(handle);
    }
    async fn run_recovery(&self, delay: Duration) {
        let result = self.recover_pages(delay).await;
        let mut status = self.recovery.lock().expect("下载恢复状态锁");
        status.running = false;
        status.incomplete = result.is_err();
    }
    async fn recover_pages(&self, delay: Duration) -> Result<(), AppError> {
        let mut before = None;
        let mut visited = 0;
        loop {
            if self.stopping.load(Ordering::Acquire) {
                return Err(AppError::cancelled());
            }
            let page = self.page(before).await?;
            for task in page.items {
                if self.stopping.load(Ordering::Acquire) {
                    return Err(AppError::cancelled());
                }
                visited += 1;
                if visited > 1000 {
                    return Err(AppError::cancelled());
                }
                self.recover_task(task, delay).await?;
            }
            before = page.next_before;
            if before.is_none() {
                return Ok(());
            }
        }
    }
    async fn recover_task(&self, task: DownloadTask, delay: Duration) -> Result<(), AppError> {
        if self.stopping.load(Ordering::Acquire) {
            return Err(AppError::cancelled());
        }
        if !task.needs_verification || task.state == "transferring" {
            return Ok(());
        }
        // 旧库／目录契约不明的记录只展示待核验，不能访问旧任意路径。
        if task.sha256.is_none() || self.task_path(&task).is_err() {
            self.recovery.lock().expect("下载恢复状态锁").skipped += 1;
            return Ok(());
        }
        if !delay.is_zero() {
            let shutdown = self.shutdown_notify.notified();
            tokio::pin!(shutdown);
            shutdown.as_mut().enable();
            if self.stopping.load(Ordering::Acquire) {
                return Err(AppError::cancelled());
            }
            tokio::select! {
                biased;
                _ = shutdown => return Err(AppError::cancelled()),
                _ = tokio::time::sleep(delay) => {}
            }
        }
        if self.stopping.load(Ordering::Acquire) {
            return Err(AppError::cancelled());
        }
        let permit = {
            let shutdown = self.shutdown_notify.notified();
            tokio::pin!(shutdown);
            shutdown.as_mut().enable();
            if self.stopping.load(Ordering::Acquire) {
                return Err(AppError::cancelled());
            }
            tokio::select! {
                biased;
                _ = shutdown => return Err(AppError::cancelled()),
                acquired = self.checks.clone().acquire_owned() => {
                    acquired.map_err(|_| AppError::cancelled())?
                }
            }
        };
        struct RecoveryCheckGuard<'a>(&'a std::sync::atomic::AtomicBool);
        impl Drop for RecoveryCheckGuard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        self.recovery_holding_check.store(true, Ordering::Release);
        let _holding = RecoveryCheckGuard(&self.recovery_holding_check);
        if self.stopping.load(Ordering::Acquire) {
            return Err(AppError::cancelled());
        }
        // 等待期间可能已由用户完成核验，重新读取修订／状态。
        let Some(current) = self.storage.download_task_if_present(task.task_id).await? else {
            // 明确清理只移除历史行，不能中断其余页或重建已清理记录。
            return Ok(());
        };
        if !current.needs_verification || current.state == "transferring" {
            return Ok(());
        }
        let result = self
            .verify_permit(task.task_id, verify_and_cleanup, permit)
            .await;
        drop(_holding);
        let mut status = self.recovery.lock().expect("下载恢复状态锁");
        status.checked += 1;
        match result {
            Ok(found) if found.state == "completed" && !found.needs_verification => {
                status.verified += 1
            }
            Ok(found) if found.error_code.as_deref() == Some("file_missing") => status.missing += 1,
            _ => status.failed += 1,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use sha2::{Digest, Sha256};
    use std::{fs, path::PathBuf};
    struct Directory(PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    async fn fixture(count: u32, faults: bool) -> (Directory, Arc<Downloads>, Vec<u8>) {
        let root = std::env::temp_dir().join(format!(
            "animewallpaper-startup-recovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let data = root.join("data");
        let directory = root.join("saved-previews");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir(&directory).unwrap();
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
            .write_to(&mut cursor, image::ImageFormat::Jpeg)
            .unwrap();
        let body = cursor.into_inner();
        let hash = format!("{:x}", Sha256::digest(&body));
        let path = data.join("wallpaper.sqlite3");
        drop(crate::storage::Database::open(&path).unwrap());
        let connection = rusqlite::Connection::open(&path).unwrap();
        for id in 1..=count {
            let file = if faults && id == 3 {
                root.join("foreign.jpg")
            } else {
                directory.join(format!("yandere-{id}-preview.jpg"))
            };
            if !faults || id != 1 {
                fs::write(
                    &file,
                    if faults && id == 2 {
                        vec![0; body.len()]
                    } else {
                        body.clone()
                    },
                )
                .unwrap();
            }
            let sha = if faults && id == 4 {
                None
            } else {
                Some(hash.clone())
            };
            connection.execute("INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification) VALUES ('yandere',?1,?2,'completed',?3,?3,?4,32,24,0)", rusqlite::params![id,file.to_str().unwrap(),body.len() as i64,sha]).unwrap();
        }
        drop(connection);
        let storage = Storage::start(data).unwrap();
        // 等到启动恢复迁移完成，首次读取必须撤销旧完成信任。
        let page = storage.download_page(None, 24).await.unwrap();
        assert!(page.items.iter().all(|task| task.needs_verification));
        (
            Directory(root),
            Arc::new(Downloads::new(storage, directory)),
            body,
        )
    }
    #[tokio::test]
    async fn startup_pages_verify_real_files_and_preserve_missing_corrupt_legacy_and_foreign_records()
     {
        let (dir, manager, body) = fixture(28, true).await;
        manager.run_recovery(Duration::ZERO).await;
        let status = manager.recovery_status();
        assert!(!status.running && !status.incomplete);
        assert_eq!(
            (
                status.checked,
                status.verified,
                status.missing,
                status.failed,
                status.skipped
            ),
            (26, 24, 1, 1, 2)
        );
        let absent = manager.storage.download_task(1).await.unwrap();
        assert_eq!(absent.error_code.as_deref(), Some("file_missing"));
        assert!(!absent.needs_verification);
        let corrupt = manager.storage.download_task(2).await.unwrap();
        assert_eq!(corrupt.error_code.as_deref(), Some("download_integrity"));
        assert!(corrupt.needs_verification);
        assert_eq!(
            fs::read(dir.0.join("saved-previews/yandere-2-preview.jpg")).unwrap(),
            vec![0; body.len()]
        );
        assert_eq!(fs::read(dir.0.join("foreign.jpg")).unwrap(), body);
        for id in [3, 4] {
            let task = manager.storage.download_task(id).await.unwrap();
            assert!(task.needs_verification);
            assert_eq!(task.revision, 1);
        }
        assert_eq!(manager.page(None).await.unwrap().items.len(), 24);
        assert_eq!(manager.page(Some(5)).await.unwrap().items.len(), 4);
    }
    #[tokio::test]
    async fn history_cleared_after_page_snapshot_does_not_abort_remaining_recovery() {
        let (dir, manager, body) = fixture(3, false).await;
        let page = manager.page(None).await.unwrap();
        assert_eq!(page.items[0].task_id, 3);
        // 确定性地重现：后台页快照已取出，用户先核验并明确清理其中一行。
        manager.verify(3).await.unwrap();
        let review = manager.review_history(None).await.unwrap();
        assert_eq!(review.items.len(), 1);
        assert_eq!(
            manager
                .clear_history(review.review_id.as_deref().unwrap())
                .await
                .unwrap(),
            1
        );
        for task in page.items {
            manager
                .recover_task(task, Duration::ZERO)
                .await
                .expect("已明确清理的行不能中断剩余恢复");
        }
        let status = manager.recovery_status();
        assert_eq!((status.checked, status.verified, status.failed), (2, 2, 0));
        assert_eq!(manager.page(None).await.unwrap().items.len(), 2);
        assert!(manager.storage.download_task(3).await.is_err());
        for id in 1..=3 {
            assert_eq!(
                fs::read(
                    dir.0
                        .join(format!("saved-previews/yandere-{id}-preview.jpg"))
                )
                .unwrap(),
                body
            );
        }
        assert!(manager.checks.clone().try_acquire_owned().is_ok());
    }
    #[tokio::test]
    async fn clearing_the_snapshot_page_cursor_preserves_later_page_recovery_and_all_images() {
        let (dir, manager, body) = fixture(28, false).await;
        let first = manager.page(None).await.unwrap();
        assert_eq!(first.items.len(), 24);
        let cursor = first.next_before.unwrap();
        assert_eq!(cursor, 5);
        manager.verify(cursor).await.unwrap();
        let review = manager.review_history(None).await.unwrap();
        assert_eq!(review.items.len(), 1);
        assert_eq!(
            manager
                .clear_history(review.review_id.as_deref().unwrap())
                .await
                .unwrap(),
            1
        );
        for task in first.items {
            manager.recover_task(task, Duration::ZERO).await.unwrap();
        }
        // 游标行已不存在，下一页仍必须按原数值取到剩下四条，而非提前结束。
        let last = manager.page(Some(cursor)).await.unwrap();
        assert_eq!(last.items.len(), 4);
        assert!(last.next_before.is_none());
        for task in last.items {
            manager.recover_task(task, Duration::ZERO).await.unwrap();
        }
        let status = manager.recovery_status();
        assert_eq!(
            (status.checked, status.verified, status.failed),
            (27, 27, 0)
        );
        assert!(
            manager
                .storage
                .download_task_if_present(cursor)
                .await
                .unwrap()
                .is_none()
        );
        for id in 1..=28 {
            assert_eq!(
                fs::read(
                    dir.0
                        .join(format!("saved-previews/yandere-{id}-preview.jpg"))
                )
                .unwrap(),
                body
            );
        }
        assert!(manager.checks.clone().try_acquire_owned().is_ok());
    }
    #[tokio::test]
    async fn snapshot_recovery_does_not_treat_unavailable_storage_as_a_removed_history_row() {
        let (dir, manager, body) = fixture(1, false).await;
        let task = manager.page(None).await.unwrap().items.remove(0);
        let blocked = Downloads::new(
            Storage::start_unavailable(AppError::new(
                "storage_test_unavailable",
                "本次测试存储不可用",
            ))
            .unwrap(),
            manager.directory.clone(),
        );
        assert_eq!(
            blocked
                .recover_task(task, Duration::ZERO)
                .await
                .unwrap_err()
                .code,
            "storage_test_unavailable"
        );
        assert_eq!(blocked.recovery_status().checked, 0);
        assert_eq!(
            fs::read(dir.0.join("saved-previews/yandere-1-preview.jpg")).unwrap(),
            body
        );
    }
    #[tokio::test]
    async fn background_waits_for_manual_worker_and_does_not_repeat_a_completed_verification() {
        let (_dir, manager, _body) = fixture(1, false).await;
        let permit = manager.checks.clone().acquire_owned().await.unwrap();
        let copy = manager.clone();
        let background = tokio::spawn(async move {
            copy.run_recovery(Duration::ZERO).await;
        });
        tokio::task::yield_now().await;
        assert_eq!(manager.recovery_status().checked, 0);
        let done = manager
            .verify_permit(1, verify_and_cleanup, permit)
            .await
            .unwrap();
        background.await.unwrap();
        assert_eq!(manager.recovery_status().checked, 0);
        assert_eq!(
            manager.storage.download_task(1).await.unwrap().revision,
            done.revision
        );
        assert!(manager.checks.clone().try_acquire_owned().is_ok());
    }
    #[tokio::test]
    async fn repeated_start_is_single_run_and_preserves_verified_file() {
        let (dir, manager, body) = fixture(1, false).await;
        manager.start_recovery();
        manager.start_recovery();
        tokio::time::timeout(Duration::from_secs(3), async {
            while manager.recovery_status().running {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let revision = manager.storage.download_task(1).await.unwrap().revision;
        manager.start_recovery();
        assert_eq!(manager.recovery_status().verified, 1);
        assert_eq!(
            manager.storage.download_task(1).await.unwrap().revision,
            revision
        );
        assert_eq!(
            fs::read(dir.0.join("saved-previews/yandere-1-preview.jpg")).unwrap(),
            body
        );
    }
    #[tokio::test]
    async fn unavailable_storage_finishes_incomplete_and_preserves_existing_files() {
        let (dir, _manager, body) = fixture(1, false).await;
        let blocked = dir.0.join("not-a-directory");
        fs::write(&blocked, b"preserve").unwrap();
        let manager = Downloads::new(
            Storage::start(blocked.clone()).unwrap(),
            dir.0.join("saved-previews"),
        );
        manager.run_recovery(Duration::ZERO).await;
        let status = manager.recovery_status();
        assert!(status.incomplete && !status.running);
        assert_eq!(status.checked, 0);
        assert_eq!(fs::read(&blocked).unwrap(), b"preserve");
        assert_eq!(
            fs::read(dir.0.join("saved-previews/yandere-1-preview.jpg")).unwrap(),
            body
        );
    }

    #[tokio::test]
    async fn shutdown_cancels_background_recovery_immediately() {
        let (_dir, manager, _body) = fixture(3, false).await;
        let copy = manager.clone();
        let handle = tokio::spawn(async move {
            copy.run_recovery(Duration::from_secs(30)).await;
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        manager.shutdown().await;
        tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .expect("shutdown 必须立即唤醒并中止后台恢复")
            .unwrap();
        let status = manager.recovery_status();
        assert!(!status.running && status.incomplete);
        assert_eq!(status.checked, 0);
    }

    #[tokio::test]
    async fn manual_verify_waits_for_background_recovery_instead_of_returning_busy() {
        let (_dir, manager, _body) = fixture(1, false).await;
        let permit = manager.checks.clone().acquire_owned().await.unwrap();
        manager
            .recovery_holding_check
            .store(true, Ordering::Release);
        let copy = manager.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            copy.recovery_holding_check.store(false, Ordering::Release);
            drop(permit);
        });
        let verified = manager
            .verify(1)
            .await
            .expect("后台核验让路后用户手动核验应顺利完成");
        assert_eq!(verified.state, "completed");
        assert!(!verified.needs_verification);
    }
}
