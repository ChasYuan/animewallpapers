//! 续读交互替身；不联网、不写镜像，持久扫描另由真实SQLite离线测试覆盖。
use crate::{
    core::{AppError, Site},
    providers::account_read::ReadStatus,
    storage::mirror::{ScanCoverage, ScanProgress, ScanState},
};
use std::sync::Mutex;
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Ready,
    CompleteNext,
    Failure,
    LostReceipt,
    Capacity,
    PageLimit,
    Delayed,
    Disabled,
}
struct Fixture {
    control: Control,
    active: bool,
    phase: u32,
    cancelled: bool,
    epoch: u64,
}
static STATE: Mutex<Fixture> = Mutex::new(Fixture {
    control: Control::Disabled,
    active: false,
    phase: 0,
    cancelled: false,
    epoch: 0,
});
#[tauri::command]
pub fn configure_continuation_smoke(control: Control) -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("account-samples") {
        return Err(AppError::contract());
    }
    let mut state = STATE.lock().expect("续读夹具锁");
    state.control = control;
    state.active = !matches!(control, Control::Disabled);
    state.phase = if matches!(control, Control::CompleteNext) {
        1
    } else {
        0
    };
    state.cancelled = false;
    state.epoch += 1;
    Ok(())
}
pub fn cancel() {
    let mut state = STATE.lock().expect("续读夹具锁");
    if state.active {
        state.cancelled = true;
        state.epoch += 1;
    }
}
pub fn progress(connected: bool) -> (bool, Option<ScanProgress>) {
    let state = STATE.lock().expect("续读夹具锁");
    if !state.active || !connected {
        return (false, None);
    }
    if matches!(state.control, Control::PageLimit) {
        let stopped = state.phase > 0;
        return (
            !stopped,
            Some(ScanProgress {
                scan_id: 77,
                state: ScanState::Limited,
                coverage: ScanCoverage::Filtered,
                next_page: if stopped { 1001 } else { 999 },
                seen: if stopped { 24000 } else { 23952 },
            }),
        );
    }
    let complete = state.phase >= 2;
    (
        !complete && !state.cancelled,
        Some(ScanProgress {
            scan_id: 77,
            state: if state.cancelled {
                ScanState::Paused
            } else if complete {
                ScanState::Complete
            } else {
                ScanState::Limited
            },
            coverage: ScanCoverage::Filtered,
            next_page: if complete { 6 } else { 3 + state.phase * 2 },
            seen: if complete {
                98
            } else {
                48 + state.phase as usize * 48
            },
        }),
    )
}

pub fn restart_if_active(site: Site, session: u64) -> Result<Option<ReadStatus>, AppError> {
    {
        let mut state = STATE.lock().expect("续读夹具锁");
        if !state.active {
            return Ok(None);
        }
        if site != Site::Yandere || session != 1 {
            return Err(AppError::contract());
        }
        state.phase = 0;
        state.cancelled = false;
        state.epoch += 1;
    }
    super::status(site).map(Some)
}
pub async fn run(site: Site, session: u64) -> Result<ReadStatus, AppError> {
    if site != Site::Yandere || session != 1 || !super::status(site)?.can_continue {
        return Err(AppError::contract());
    }
    let (control, epoch) = {
        let state = STATE.lock().expect("续读夹具锁");
        (state.control, state.epoch)
    };
    if matches!(control, Control::Delayed) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    {
        let mut state = STATE.lock().expect("续读夹具锁");
        if epoch != state.epoch {
            return Err(AppError::cancelled());
        }
        if matches!(control, Control::Failure) {
            state.cancelled = true;
            return Err(AppError::new(
                "collection_changed",
                "synthetic_private_continuation_body",
            ));
        }
        if matches!(control, Control::Capacity) {
            state.cancelled = true;
            return Err(AppError::new(
                "mirror_capacity",
                "synthetic_private_continuation_body",
            ));
        }
        state.phase += 1;
    }
    if matches!(control, Control::LostReceipt) {
        return Err(AppError::new(
            "storage",
            "synthetic_private_continuation_body",
        ));
    }
    super::status(site)
}
