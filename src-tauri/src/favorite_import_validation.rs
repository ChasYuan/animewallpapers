//! 独立收藏导入测试：提交真实事务后丢失回执，或挂起／拒绝只读审阅。
use crate::core::AppError;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use tokio::sync::oneshot;

static FAIL_PREVIEW: AtomicBool = AtomicBool::new(false);
static LOSE_RECEIPT: AtomicBool = AtomicBool::new(false);
static PREVIEWS: AtomicU64 = AtomicU64::new(0);
static ATTEMPTS: AtomicU64 = AtomicU64::new(0);
static COMMITTED: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
static FINISHED: AtomicBool = AtomicBool::new(false);
static REPLY: Mutex<Option<oneshot::Receiver<()>>> = Mutex::new(None);
static RELEASE: Mutex<Option<oneshot::Sender<()>>> = Mutex::new(None);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    FailPreview,
    LoseReceipt,
    HoldPreview,
    ReleasePreview,
    Status,
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub previews: u64,
    pub attempts: u64,
    pub committed: u64,
    pub started: bool,
    pub finished: bool,
}
pub fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("import-readback")
}
pub fn control(value: Control) -> Result<Status, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    match value {
        Control::FailPreview => FAIL_PREVIEW.store(true, Ordering::SeqCst),
        Control::LoseReceipt => LOSE_RECEIPT.store(true, Ordering::SeqCst),
        Control::HoldPreview => {
            let (sender, receiver) = oneshot::channel();
            *RELEASE.lock().expect("导入测试锁") = Some(sender);
            *REPLY.lock().expect("导入测试锁") = Some(receiver);
            STARTED.store(false, Ordering::SeqCst);
            FINISHED.store(false, Ordering::SeqCst);
        }
        Control::ReleasePreview => {
            if let Some(sender) = RELEASE.lock().expect("导入测试锁").take() {
                let _ = sender.send(());
            }
        }
        Control::Status => {}
    }
    Ok(Status {
        previews: PREVIEWS.load(Ordering::SeqCst),
        attempts: ATTEMPTS.load(Ordering::SeqCst),
        committed: COMMITTED.load(Ordering::SeqCst),
        started: STARTED.load(Ordering::SeqCst),
        finished: FINISHED.load(Ordering::SeqCst),
    })
}
pub async fn after_preview() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    PREVIEWS.fetch_add(1, Ordering::SeqCst);
    if FAIL_PREVIEW.swap(false, Ordering::SeqCst) {
        return Err(AppError::contract());
    }
    let receiver = REPLY.lock().expect("导入测试锁").take();
    if let Some(receiver) = receiver {
        STARTED.store(true, Ordering::SeqCst);
        tokio::time::timeout(std::time::Duration::from_secs(8), receiver)
            .await
            .map_err(|_| AppError::contract())?
            .map_err(|_| AppError::cancelled())?;
        FINISHED.store(true, Ordering::SeqCst);
    }
    Ok(())
}
pub fn before_commit() {
    if enabled() {
        ATTEMPTS.fetch_add(1, Ordering::SeqCst);
    }
}
pub fn after_commit() -> Result<(), AppError> {
    if enabled() {
        COMMITTED.fetch_add(1, Ordering::SeqCst);
        if LOSE_RECEIPT.swap(false, Ordering::SeqCst) {
            return Err(AppError::contract());
        }
    }
    Ok(())
}
