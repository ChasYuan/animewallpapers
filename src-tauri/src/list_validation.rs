//! 仅独立 search-actions 冒烟可用；不替换 Tauri 的只读 IPC 方法。
use crate::core::AppError;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static STARTED: AtomicU64 = AtomicU64::new(0);
static READY: AtomicU64 = AtomicU64::new(0);
static CANCELLED: AtomicU64 = AtomicU64::new(0);
static LAST_GENERATION: AtomicU64 = AtomicU64::new(0);
static DELAY_CANCEL: AtomicBool = AtomicBool::new(false);
static REJECT_CANCEL: AtomicBool = AtomicBool::new(false);
static DELAY_REPLY: AtomicBool = AtomicBool::new(false);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    DelayCancel,
    RejectCancel,
    DelayReply,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Stats {
    started: u64,
    ready: u64,
    cancelled: u64,
    last_generation: u64,
}

impl Stats {
    pub fn valid(&self) -> bool {
        self.started <= 64
            && self.ready <= self.started
            && self.cancelled <= self.started
            && (self.started == 0 || (1..=9_007_199_254_740_991).contains(&self.last_generation))
    }
}

fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("search-actions" | "image-tag-search")
    )
}

pub fn stats(control: Option<Control>) -> Result<Stats, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供搜索操作测试"));
    }
    match control {
        Some(Control::DelayCancel) => DELAY_CANCEL.store(true, Ordering::SeqCst),
        Some(Control::RejectCancel) => REJECT_CANCEL.store(true, Ordering::SeqCst),
        Some(Control::DelayReply) => DELAY_REPLY.store(true, Ordering::SeqCst),
        None => {}
    }
    let ready = READY.load(Ordering::SeqCst);
    let cancelled = CANCELLED.load(Ordering::SeqCst);
    Ok(Stats {
        started: STARTED.load(Ordering::SeqCst),
        ready,
        cancelled,
        last_generation: LAST_GENERATION.load(Ordering::SeqCst),
    })
}

pub fn started(generation: u64) {
    if enabled() {
        STARTED.fetch_add(1, Ordering::SeqCst);
        LAST_GENERATION.store(generation, Ordering::SeqCst);
    }
}

pub async fn completed(success: bool, cancelled: bool) {
    if !enabled() {
        return;
    }
    if cancelled {
        CANCELLED.fetch_add(1, Ordering::SeqCst);
    }
    if success {
        READY.fetch_add(1, Ordering::SeqCst);
        if DELAY_REPLY.swap(false, Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
    }
}

pub async fn before_cancel() -> Result<(), AppError> {
    if enabled() {
        if REJECT_CANCEL.swap(false, Ordering::SeqCst) {
            return Err(AppError::new("contract", "合成取消失败"));
        }
        if DELAY_CANCEL.swap(false, Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
    Ok(())
}
