//! 最多两条活动任务的内存快照；字节计数不代表已提交文件。
use serde::Serialize;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadPhase {
    Waiting,
    Reading,
    Validating,
    Writing,
    Committing,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadActivity {
    #[serde(serialize_with = "crate::storage::ipc_integer::serialize")]
    pub task_id: i64,
    pub phase: DownloadPhase,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub written_bytes: u64,
    pub cancel_requested: bool,
}

struct State {
    phase: DownloadPhase,
    received: u64,
    total: Option<u64>,
    written: Option<Arc<AtomicU64>>,
}
pub(super) struct Progress {
    state: Mutex<State>,
}
impl Progress {
    pub fn new(total: Option<u64>) -> Self {
        Self {
            state: Mutex::new(State {
                phase: DownloadPhase::Waiting,
                received: 0,
                total,
                written: None,
            }),
        }
    }
    pub fn reading(&self, received: usize) {
        let mut state = self.state.lock().expect("下载进度锁");
        state.phase = DownloadPhase::Reading;
        state.received = received as u64;
    }
    pub fn body_received(&self, bytes: usize) {
        let mut state = self.state.lock().expect("下载进度锁");
        state.phase = DownloadPhase::Validating;
        state.received = bytes as u64;
        state.total = Some(bytes as u64);
    }
    pub fn writing(&self, counter: Arc<AtomicU64>) {
        let mut state = self.state.lock().expect("下载进度锁");
        state.phase = DownloadPhase::Writing;
        state.written = Some(counter);
    }
    pub fn committing(&self) {
        self.state.lock().expect("下载进度锁").phase = DownloadPhase::Committing;
    }
    pub fn snapshot(&self, task_id: i64, cancel_requested: bool) -> DownloadActivity {
        let state = self.state.lock().expect("下载进度锁");
        DownloadActivity {
            task_id,
            phase: state.phase,
            received_bytes: state.received,
            total_bytes: state.total,
            written_bytes: state
                .written
                .as_ref()
                .map_or(0, |n| n.load(Ordering::Acquire)),
            cancel_requested,
        }
    }
}

#[cfg(feature = "smoke-test")]
impl super::Downloads {
    /// 固定的纯合成活动记录，专用于阶段UI；不读取网络、不创建图片。
    pub async fn configure_progress_smoke(&self, step: u8) -> Result<(), crate::core::AppError> {
        use super::ActiveDownload;
        use crate::core::{AppError, Site};
        if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("download-progress") || step > 7 {
            return Err(AppError::cancelled());
        }
        let large = std::env::var("ANIMEWALLPAPER_DOWNLOAD_PROGRESS_LARGE").as_deref() == Ok("1");
        let bytes = if large { 16 * 1024 * 1024 } else { 100 };
        if step == 0 {
            let busy = !self.active.lock().expect("下载状态锁").is_empty();
            if busy || !self.page(None).await?.items.is_empty() {
                return Err(AppError::cancelled());
            }
            for post in [1, 2] {
                let variant = if large { "original" } else { "preview" };
                let path = self.directory.join(format!("yandere-{post}-{variant}.jpg"));
                let path = path.to_str().ok_or_else(AppError::cancelled)?.into();
                let task = if large {
                    self.storage
                        .create_original_download(Site::Yandere, post, path)
                        .await?
                } else {
                    self.storage
                        .create_download(Site::Yandere, post, path)
                        .await?
                };
                let (cancel, _receiver) = tokio::sync::watch::channel(false);
                self.active.lock().expect("下载状态锁").insert(
                    task.task_id,
                    ActiveDownload {
                        starting_scope: None,
                        cancel,
                        progress: Arc::new(Progress::new((post == 2).then_some(bytes as u64))),
                    },
                );
            }
            return Ok(());
        }
        if step == 6 {
            // 仅测试：丢弃活动而不收尾数据库，交给正常分页入口恢复。
            self.active.lock().expect("下载状态锁").clear();
            return Ok(());
        }
        let items: Vec<_> = self
            .active
            .lock()
            .expect("下载状态锁")
            .iter()
            .map(|(id, task)| (*id, task.progress.clone()))
            .collect();
        if items.len() != 2 {
            return Err(AppError::cancelled());
        }
        for (id, progress) in &items {
            match step {
                1 => progress.reading(if large { bytes - 1 } else { 24 }),
                2 => progress.body_received(bytes),
                3 => progress.writing(Arc::new(AtomicU64::new(0))),
                4 => progress
                    .state
                    .lock()
                    .expect("下载进度锁")
                    .written
                    .as_ref()
                    .ok_or_else(AppError::cancelled)?
                    .store(bytes as u64, Ordering::Release),
                5 => progress.committing(),
                7 => {
                    let task = self.storage.download_task(*id).await?;
                    self.storage
                        .finish_download(task, false, Some("interrupted".into()))
                        .await?;
                }
                _ => return Err(AppError::cancelled()),
            }
        }
        if step == 7 {
            self.active.lock().expect("下载状态锁").clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshots_keep_unknown_total_and_actual_written_bytes_separate_from_completion() {
        let progress = Progress::new(None);
        let initial = progress.snapshot(8, false);
        assert_eq!(initial.phase, DownloadPhase::Waiting);
        assert_eq!(initial.total_bytes, None);
        progress.reading(3);
        assert_eq!(progress.snapshot(8, false).received_bytes, 3);
        progress.body_received(9);
        let counter = Arc::new(AtomicU64::new(0));
        progress.writing(counter.clone());
        let before = progress.snapshot(8, false);
        counter.store(5, Ordering::Release);
        assert_eq!(before.written_bytes, 0);
        assert_eq!(progress.snapshot(8, false).written_bytes, 5);
        progress.committing();
        let end = progress.snapshot(8, true);
        assert_eq!(end.phase, DownloadPhase::Committing);
        assert_eq!(end.total_bytes, Some(9));
        assert_eq!(end.written_bytes, 5);
        assert!(end.cancel_requested);
        let json = serde_json::to_string(&end).unwrap();
        assert!(!json.contains("completed") && !json.contains("path") && !json.contains("url"));
    }
}
