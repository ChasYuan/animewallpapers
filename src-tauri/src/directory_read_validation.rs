//! 仅独立目录偏好测试挂起一份已取得的读取回执，不改变生产目录选择契约。
use crate::core::AppError;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::oneshot;

static REPLY: Mutex<Option<oneshot::Receiver<()>>> = Mutex::new(None);
static RELEASE: Mutex<Option<oneshot::Sender<()>>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);
static FINISHED: AtomicBool = AtomicBool::new(false);
static FAIL_READ: AtomicBool = AtomicBool::new(false);
static FAIL_WRITE: AtomicBool = AtomicBool::new(false);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Seed,
    Hold,
    Release,
    Status,
    FailRead,
    FailWriteReceipt,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub started: bool,
    pub finished: bool,
}

pub fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("directory-read-order")
}

pub fn control(control: Control) -> Result<Status, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供目录偏好顺序测试"));
    }
    match control {
        Control::Hold => {
            let (sender, receiver) = oneshot::channel();
            *RELEASE.lock().expect("目录测试锁") = Some(sender);
            *REPLY.lock().expect("目录测试锁") = Some(receiver);
            STARTED.store(false, Ordering::SeqCst);
            FINISHED.store(false, Ordering::SeqCst);
        }
        Control::Release => {
            if let Some(sender) = RELEASE.lock().expect("目录测试锁").take() {
                let _ = sender.send(());
            }
        }
        Control::FailRead => FAIL_READ.store(true, Ordering::SeqCst),
        Control::FailWriteReceipt => FAIL_WRITE.store(true, Ordering::SeqCst),
        _ => {}
    }
    Ok(Status {
        started: STARTED.load(Ordering::SeqCst),
        finished: FINISHED.load(Ordering::SeqCst),
    })
}

pub async fn after_read() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    if FAIL_READ.swap(false, Ordering::SeqCst) {
        return Err(AppError::contract());
    }
    let receiver = REPLY.lock().expect("目录测试锁").take();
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

pub fn after_write() -> Result<(), AppError> {
    if enabled() && FAIL_WRITE.swap(false, Ordering::SeqCst) {
        return Err(AppError::contract());
    }
    Ok(())
}
