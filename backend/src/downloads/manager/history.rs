use super::*;
use crate::storage::download_tasks::DownloadHistoryReview;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(1);
const REVIEW_LIFETIME: Duration = Duration::from_secs(300);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadHistoryPage {
    pub review_id: Option<String>,
    pub items: Vec<DownloadTask>,
}
struct Review {
    id: String,
    created_at: Instant,
    issued_wall: SystemTime,
    records: DownloadHistoryReview,
}
#[derive(Default)]
pub(super) struct Reviews {
    generation: u64,
    current: Option<Review>,
}
fn stale() -> AppError {
    AppError::new(
        "download_history_stale",
        "下载记录审阅已失效，请重新审阅后确认",
    )
}

impl Downloads {
    pub async fn review_history(
        &self,
        before: Option<i64>,
    ) -> Result<DownloadHistoryPage, AppError> {
        if !self.active.lock().expect("下载状态锁").is_empty() {
            return Err(AppError::new(
                "download_busy",
                "请等待当前下载结束后审阅记录",
            ));
        }
        let generation = {
            let mut reviews = self.history_reviews.lock().expect("下载审阅锁");
            reviews.generation = reviews.generation.checked_add(1).ok_or_else(stale)?;
            reviews.current = None;
            reviews.generation
        };
        let records = self.storage.review_download_history(before).await?;
        let items = records.items().to_vec();
        let serial = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| stale())?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| stale())?
            .as_nanos();
        let id = format!("{nanos:x}-{:x}-{serial:x}", std::process::id());
        let mut reviews = self.history_reviews.lock().expect("下载审阅锁");
        if reviews.generation != generation {
            return Err(stale());
        }
        let review_id = if items.is_empty() {
            None
        } else {
            reviews.current = Some(Review {
                id: id.clone(),
                created_at: Instant::now(),
                issued_wall: SystemTime::now(),
                records,
            });
            Some(id)
        };
        Ok(DownloadHistoryPage { review_id, items })
    }

    pub fn cancel_history_review(&self, id: &str) -> Result<(), AppError> {
        if id.is_empty() || id.len() > 128 {
            return Err(stale());
        }
        let mut reviews = self.history_reviews.lock().expect("下载审阅锁");
        if reviews
            .current
            .as_ref()
            .is_some_and(|review| review.id == id)
        {
            reviews.current = None;
        }
        Ok(())
    }

    pub async fn clear_history(&self, id: &str) -> Result<u32, AppError> {
        if id.is_empty() || id.len() > 128 {
            return Err(stale());
        }
        let review = {
            let mut reviews = self.history_reviews.lock().expect("下载审阅锁");
            if !reviews
                .current
                .as_ref()
                .is_some_and(|review| review.id == id)
            {
                return Err(stale());
            }
            reviews.current.take().ok_or_else(stale)?
        };
        if review.created_at.elapsed() >= REVIEW_LIFETIME
            || !review
                .issued_wall
                .elapsed()
                .is_ok_and(|elapsed| elapsed < REVIEW_LIFETIME)
        {
            return Err(stale());
        }
        if !self.active.lock().expect("下载状态锁").is_empty() {
            return Err(AppError::new(
                "download_busy",
                "下载正在进行，请结束后重新审阅",
            ));
        }
        self.storage.clear_download_history(review.records).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Site;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-download-history-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn manager(&self) -> Downloads {
            Downloads::new(
                Storage::start(self.0.join("data")).unwrap(),
                self.0.join("images"),
            )
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    async fn complete(manager: &Downloads, id: u64) -> DownloadTask {
        fs::create_dir_all(&manager.directory).unwrap();
        let path = manager.directory.join(format!("yandere-{id}-preview.jpg"));
        let body = b"dedicated-image-must-survive-history-cleanup";
        fs::write(&path, body).unwrap();
        let initial = manager
            .storage
            .create_download(Site::Yandere, id, path.to_str().unwrap().into())
            .await
            .unwrap();
        let prepared = manager
            .storage
            .prepare_download(
                initial,
                body.len() as u64,
                format!("{:x}", Sha256::digest(body)),
                32,
                24,
            )
            .await
            .unwrap();
        manager
            .storage
            .finish_download(prepared, true, None)
            .await
            .unwrap()
    }
    fn token(page: DownloadHistoryPage) -> String {
        page.review_id.unwrap()
    }

    #[tokio::test]
    async fn wall_clock_expiry_or_preissue_time_does_not_clear_history_or_images() {
        for reversed in [false, true] {
            let fixture = Fixture::new();
            let manager = fixture.manager();
            let original = complete(&manager, 1).await;
            let id = token(manager.review_history(None).await.unwrap());
            manager
                .history_reviews
                .lock()
                .unwrap()
                .current
                .as_mut()
                .unwrap()
                .issued_wall = if reversed {
                SystemTime::now() + Duration::from_secs(3600)
            } else {
                SystemTime::now() - REVIEW_LIFETIME - Duration::from_secs(1)
            };
            assert_eq!(
                manager.clear_history(&id).await.unwrap_err().code,
                "download_history_stale"
            );
            assert_eq!(manager.page(None).await.unwrap().items.len(), 1);
            assert_eq!(
                fs::read(&original.destination).unwrap(),
                b"dedicated-image-must-survive-history-cleanup"
            );
            assert_eq!(
                manager.clear_history(&id).await.unwrap_err().code,
                "download_history_stale"
            );
            let fresh = token(manager.review_history(None).await.unwrap());
            assert_eq!(manager.clear_history(&fresh).await.unwrap(), 1);
            assert_eq!(
                fs::read(&original.destination).unwrap(),
                b"dedicated-image-must-survive-history-cleanup"
            );
        }
    }

    #[tokio::test]
    async fn cancel_replacement_cross_manager_and_replay_do_not_delete_without_the_current_review()
    {
        let fixture = Fixture::new();
        let manager = fixture.manager();
        let original = complete(&manager, 1).await;
        let cancelled = token(manager.review_history(None).await.unwrap());
        manager.cancel_history_review(&cancelled).unwrap();
        assert_eq!(
            manager.clear_history(&cancelled).await.unwrap_err().code,
            "download_history_stale"
        );
        let old = token(manager.review_history(None).await.unwrap());
        let current = token(manager.review_history(None).await.unwrap());
        assert_eq!(
            manager.clear_history(&old).await.unwrap_err().code,
            "download_history_stale"
        );
        let other = Downloads::new(manager.storage.clone(), manager.directory.clone());
        assert_eq!(
            other.clear_history(&current).await.unwrap_err().code,
            "download_history_stale"
        );
        manager.cancel_history_review(&old).unwrap();
        assert_eq!(manager.clear_history(&current).await.unwrap(), 1);
        assert_eq!(
            manager.clear_history(&current).await.unwrap_err().code,
            "download_history_stale"
        );
        assert_eq!(
            fs::read(original.destination).unwrap(),
            b"dedicated-image-must-survive-history-cleanup"
        );
        let empty = manager.review_history(None).await.unwrap();
        assert!(empty.review_id.is_none());
        assert!(empty.items.is_empty());
    }

    #[tokio::test]
    async fn expiry_active_download_and_changed_receipts_preserve_all_records_and_files() {
        let fixture = Fixture::new();
        let manager = fixture.manager();
        let original = complete(&manager, 1).await;
        let expired = token(manager.review_history(None).await.unwrap());
        manager
            .history_reviews
            .lock()
            .unwrap()
            .current
            .as_mut()
            .unwrap()
            .created_at = Instant::now() - Duration::from_secs(301);
        assert_eq!(
            manager.clear_history(&expired).await.unwrap_err().code,
            "download_history_stale"
        );
        let active_review = token(manager.review_history(None).await.unwrap());
        let (cancel, _) = watch::channel(false);
        manager.active.lock().unwrap().insert(
            99,
            ActiveDownload {
                cancel,
                progress: Arc::new(Progress::new(None)),
                starting_scope: None,
            },
        );
        assert_eq!(
            manager
                .clear_history(&active_review)
                .await
                .unwrap_err()
                .code,
            "download_busy"
        );
        assert_eq!(
            manager.review_history(None).await.unwrap_err().code,
            "download_busy"
        );
        manager.active.lock().unwrap().clear();
        let changed = token(manager.review_history(None).await.unwrap());
        manager
            .storage
            .finish_download(original.clone(), true, None)
            .await
            .unwrap();
        assert_eq!(
            manager.clear_history(&changed).await.unwrap_err().code,
            "download_history_stale"
        );
        assert_eq!(
            manager
                .storage
                .download_page(None, 24)
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(PathBuf::from(&original.destination).is_file());
        let current = token(manager.review_history(None).await.unwrap());
        let latest = complete(&manager, 2).await;
        assert_eq!(manager.clear_history(&current).await.unwrap(), 1);
        let remaining = manager.storage.download_page(None, 24).await.unwrap().items;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].task_id, latest.task_id);
        assert!(PathBuf::from(original.destination).is_file());
        assert!(PathBuf::from(latest.destination).is_file());
    }

    #[tokio::test]
    async fn late_review_response_cannot_replace_the_newer_review() {
        let fixture = Fixture::new();
        let manager = Arc::new(fixture.manager());
        complete(&manager, 1).await;
        let (entered, release) = manager.storage.hold_requests_for_test();
        entered.recv_timeout(Duration::from_secs(1)).unwrap();
        let first = manager.clone();
        let first = tokio::spawn(async move { first.review_history(None).await });
        tokio::time::timeout(Duration::from_secs(1), async {
            while manager.history_reviews.lock().unwrap().generation != 1 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let second = manager.clone();
        let second = tokio::spawn(async move { second.review_history(None).await });
        tokio::time::timeout(Duration::from_secs(1), async {
            while manager.history_reviews.lock().unwrap().generation != 2 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        release.send(()).unwrap();
        assert_eq!(
            first.await.unwrap().unwrap_err().code,
            "download_history_stale"
        );
        let current = token(second.await.unwrap().unwrap());
        assert_eq!(manager.clear_history(&current).await.unwrap(), 1);
    }
}
