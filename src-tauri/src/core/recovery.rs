//! 恢复选择的结构化IPC结果；不接收任意目录或数据库路径。
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSummary {
    pub local_favorites: u64,
    pub search_history: u64,
    pub view_history: u64,
    pub saved_searches: u64,
    pub mirror_records: u64,
    pub sync_records: u64,
    pub download_records: u64,
}
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SelectionTarget {
    Current,
    Existing { summary: SnapshotSummary },
    Empty,
    Pending,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionStatus {
    pub supported: bool,
    pub current_profile_id: Option<String>,
    pub next_profile_id: Option<String>,
    pub next_known: bool,
    pub blocked: bool,
    pub pending: bool,
    pub selection_error: Option<String>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionReview {
    pub token: String,
    pub profile_id: Option<String>,
    pub discard_pending: bool,
    pub preserves_invalid_selection: bool,
    pub expires_in_seconds: u32,
    pub target: SelectionTarget,
}
