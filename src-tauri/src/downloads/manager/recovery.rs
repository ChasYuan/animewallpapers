//! 启动时只检查已登记的本地预览；不发网络、不覆盖／重下损坏文件。
use super::{Downloads, verify_and_cleanup};
use crate::core::AppError;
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
        tauri::async_runtime::spawn(async move {
            manager.run_recovery(Duration::from_millis(250)).await;
        });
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
            let page = self.page(before).await?;
            for task in page.items {
                visited += 1;
                if visited > 1000 {
                    return Err(AppError::cancelled());
                }
                if !task.needs_verification || task.state == "transferring" {
                    continue;
                }
                // 旧库／目录契约不明的记录只展示待核验，不能访问旧任意路径。
                if task.sha256.is_none() || self.task_path(&task).is_err() {
                    self.recovery.lock().expect("下载恢复状态锁").skipped += 1;
                    continue;
                }
                tokio::time::sleep(delay).await;
                let permit = self
                    .checks
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|_| AppError::cancelled())?;
                // 等待期间可能已由用户完成核验，重新读取修订／状态。
                let current = self.storage.download_task(task.task_id).await?;
                if !current.needs_verification || current.state == "transferring" {
                    continue;
                }
                let result = self
                    .verify_permit(task.task_id, verify_and_cleanup, permit)
                    .await;
                let mut status = self.recovery.lock().expect("下载恢复状态锁");
                status.checked += 1;
                match result {
                    Ok(found) if found.state == "completed" && !found.needs_verification => {
                        status.verified += 1
                    }
                    Ok(found) if found.error_code.as_deref() == Some("file_missing") => {
                        status.missing += 1
                    }
                    _ => status.failed += 1,
                }
            }
            before = page.next_before;
            if before.is_none() {
                return Ok(());
            }
        }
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
}
