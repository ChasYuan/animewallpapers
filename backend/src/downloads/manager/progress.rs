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
    pub fn attach_written(&self, counter: Arc<AtomicU64>) {
        let mut state = self.state.lock().expect("下载进度锁");
        state.written = Some(counter);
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
