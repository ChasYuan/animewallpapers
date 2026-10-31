//! 仅暂挂首次查询保存，让后续保存先完成；不改变查询或数据库响应。
use crate::core::AppError;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static ATTEMPTS: AtomicU64 = AtomicU64::new(0);
static COMPLETED: AtomicU64 = AtomicU64::new(0);
static WAITING: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);

#[derive(serde::Serialize)]
pub struct Stats {
    attempts: u64,
    completed: u64,
    waiting: bool,
}

fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("query-save-order-success" | "query-save-order-failure")
    )
}

pub fn stats(release: bool) -> Result<Stats, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供查询保存顺序测试"));
    }
    if release {
        RELEASED.store(true, Ordering::SeqCst);
    }
    Ok(Stats {
        attempts: ATTEMPTS.load(Ordering::SeqCst),
        completed: COMPLETED.load(Ordering::SeqCst),
        waiting: WAITING.load(Ordering::SeqCst),
    })
}

pub async fn before_save() -> Result<(), AppError> {
    if enabled() && ATTEMPTS.fetch_add(1, Ordering::SeqCst) == 0 {
        WAITING.store(true, Ordering::SeqCst);
        let result = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            while !RELEASED.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await;
        WAITING.store(false, Ordering::SeqCst);
        result.map_err(|_| AppError::new("storage", "合成保存等待结束"))?;
    }
    Ok(())
}

pub fn completed() {
    if enabled() {
        COMPLETED.fetch_add(1, Ordering::SeqCst);
    }
}
