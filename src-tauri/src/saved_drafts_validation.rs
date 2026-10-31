//! 保存搜索界面故障注入；只用于独立离线场景，正常读写仍走真实Storage。
use crate::core::AppError;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

static READS: AtomicU64 = AtomicU64::new(0);
static MUTATIONS: AtomicU64 = AtomicU64::new(0);
static INITIAL_RELEASED: AtomicBool = AtomicBool::new(false);
static REJECT_READ: AtomicBool = AtomicBool::new(false);
static REJECT_MUTATION: AtomicBool = AtomicBool::new(false);
static LOST_MUTATION: AtomicU8 = AtomicU8::new(0);
static REJECT_READS: AtomicBool = AtomicBool::new(false);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    ReleaseInitial,
    RejectRead,
    RejectMutation,
    LoseMutationReceipt,
    LoseMutationAndRead,
    AllowReads,
}

#[derive(serde::Serialize)]
pub struct Stats {
    reads: u64,
    mutations: u64,
}

fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("saved-search-drafts")
}

pub fn stats(control: Option<Control>) -> Result<Stats, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供保存搜索草稿测试"));
    }
    match control {
        Some(Control::ReleaseInitial) => INITIAL_RELEASED.store(true, Ordering::SeqCst),
        Some(Control::RejectRead) => REJECT_READ.store(true, Ordering::SeqCst),
        Some(Control::RejectMutation) => REJECT_MUTATION.store(true, Ordering::SeqCst),
        Some(Control::LoseMutationReceipt) => LOST_MUTATION.store(1, Ordering::SeqCst),
        Some(Control::LoseMutationAndRead) => LOST_MUTATION.store(2, Ordering::SeqCst),
        Some(Control::AllowReads) => REJECT_READS.store(false, Ordering::SeqCst),
        None => {}
    }
    Ok(Stats {
        reads: READS.load(Ordering::SeqCst),
        mutations: MUTATIONS.load(Ordering::SeqCst),
    })
}

pub async fn before_read() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    if READS.fetch_add(1, Ordering::SeqCst) == 0 {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while !INITIAL_RELEASED.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .map_err(|_| AppError::new("storage", "合成初始读取等待结束"))?;
    }
    if REJECT_READ.swap(false, Ordering::SeqCst) || REJECT_READS.load(Ordering::SeqCst) {
        return Err(AppError::new("storage", "合成读取失败"));
    }
    Ok(())
}

pub fn after_mutation() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    match LOST_MUTATION.swap(0, Ordering::SeqCst) {
        1 => Err(AppError::new("storage", "合成保存搜索已提交但回执丢失")),
        2 => {
            REJECT_READS.store(true, Ordering::SeqCst);
            Err(AppError::new(
                "storage",
                "合成保存搜索已提交但回执及读取失败",
            ))
        }
        _ => Ok(()),
    }
}

pub fn before_mutation() -> Result<(), AppError> {
    if enabled() {
        MUTATIONS.fetch_add(1, Ordering::SeqCst);
        if REJECT_MUTATION.swap(false, Ordering::SeqCst) {
            return Err(AppError::new("storage", "合成保存失败"));
        }
    }
    Ok(())
}
