//! 独立本地收藏界面冒烟，仅注入读取延迟／失败，查询仍走真实存储。
use crate::core::AppError;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

static READS: AtomicU64 = AtomicU64::new(0);
static CONTROL: AtomicU8 = AtomicU8::new(0);
static REJECT_WRITE_RECEIPT: AtomicBool = AtomicBool::new(false);
static WRONG_BATCH_COUNT: AtomicBool = AtomicBool::new(false);
static WRITES: AtomicU64 = AtomicU64::new(0);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Pass,
    SlowFailure,
    Failure,
    SlowRead,
    RejectWriteReceipt,
    WrongBatchCount,
    WrongCursor,
    UnorderedRecords,
    WrongSite,
    InvalidMetadata,
    OutsideWindow,
}

fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("favorite-list-states" | "viewer-favorite-state")
    )
}

pub fn control(control: Option<Control>) -> Result<u64, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供本地收藏列表测试"));
    }
    if let Some(control) = control {
        if matches!(control, Control::WrongBatchCount) {
            WRONG_BATCH_COUNT.store(true, Ordering::SeqCst);
            return Ok(READS.load(Ordering::SeqCst));
        }
        if matches!(control, Control::RejectWriteReceipt) {
            REJECT_WRITE_RECEIPT.store(true, Ordering::SeqCst);
            return Ok(READS.load(Ordering::SeqCst));
        }
        CONTROL.store(
            match control {
                Control::Pass => 0,
                Control::SlowFailure => 1,
                Control::Failure => 2,
                Control::SlowRead => 3,
                Control::WrongCursor => 4,
                Control::UnorderedRecords => 5,
                Control::WrongSite => 6,
                Control::InvalidMetadata => 7,
                Control::OutsideWindow => 8,
                Control::RejectWriteReceipt | Control::WrongBatchCount => unreachable!(),
            },
            Ordering::SeqCst,
        );
    }
    Ok(READS.load(Ordering::SeqCst))
}

pub fn after_read(mut page: crate::storage::FavoritePage) -> crate::storage::FavoritePage {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("favorite-list-states") {
        return page;
    }
    match CONTROL.load(Ordering::SeqCst) {
        4 => page.next_before = Some(i64::MAX),
        5 => page.items.reverse(),
        6 => {
            if let Some(item) = page.items.first_mut() {
                item.site = match item.site {
                    crate::core::Site::Yandere => crate::core::Site::Konachan,
                    crate::core::Site::Konachan => crate::core::Site::Yandere,
                };
            }
        }
        7 => {
            if let Some(item) = page.items.first_mut() {
                item.width = 0;
            }
        }
        8 => {
            if let Some(item) = page.items.first_mut() {
                item.favorite_id = i64::MAX;
            }
        }
        _ => {}
    }
    page
}

pub async fn before_read() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    READS.fetch_add(1, Ordering::SeqCst);
    let control = CONTROL.load(Ordering::SeqCst);
    if control == 1 || control == 3 {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    if control == 1 || control == 2 {
        return Err(AppError::new("storage", "合成本地收藏读取失败"));
    }
    Ok(())
}

pub fn viewer_enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("viewer-favorite-state")
}
pub fn batch_count(count: usize) -> usize {
    if enabled() && WRONG_BATCH_COUNT.swap(false, Ordering::SeqCst) {
        count.saturating_add(1)
    } else {
        count
    }
}

pub fn after_write() -> Result<(), AppError> {
    if enabled() {
        WRITES.fetch_add(1, Ordering::SeqCst);
        if REJECT_WRITE_RECEIPT.swap(false, Ordering::SeqCst) {
            return Err(AppError::new("storage", "合成已提交收藏回执丢失"));
        }
    }
    Ok(())
}

pub fn writes() -> Result<u64, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    Ok(WRITES.load(Ordering::SeqCst))
}
