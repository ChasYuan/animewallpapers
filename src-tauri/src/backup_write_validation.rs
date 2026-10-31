//! 仅隔离备份创建冒烟：真实文件提交后注入回执与列表读取失败。
use crate::core::AppError;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

static CONTROL: AtomicU8 = AtomicU8::new(0);
static SNAPSHOTS: AtomicU32 = AtomicU32::new(0);
static PROFILES: AtomicU32 = AtomicU32::new(0);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Pass,
    LoseSnapshotAndRead,
    LoseProfileAndRead,
}

fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("backup-write-states")
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    snapshot_creates: u32,
    profile_creates: u32,
}

pub fn control(value: Option<Control>) -> Result<Stats, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供备份创建测试"));
    }
    if let Some(value) = value {
        CONTROL.store(
            match value {
                Control::Pass => 0,
                Control::LoseSnapshotAndRead => 1,
                Control::LoseProfileAndRead => 2,
            },
            Ordering::SeqCst,
        );
    }
    Ok(Stats {
        snapshot_creates: SNAPSHOTS.load(Ordering::SeqCst),
        profile_creates: PROFILES.load(Ordering::SeqCst),
    })
}

pub fn before_create(profile: bool) {
    if enabled() {
        (if profile { &PROFILES } else { &SNAPSHOTS }).fetch_add(1, Ordering::SeqCst);
    }
}

pub fn after_create(profile: bool) -> Result<(), AppError> {
    let armed = if profile { 2 } else { 1 };
    if enabled()
        && CONTROL
            .compare_exchange(armed, armed + 2, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        return Err(AppError::new("snapshot_unknown", "合成已提交但回执丢失"));
    }
    Ok(())
}

pub fn before_read(profile: bool) -> Result<(), AppError> {
    if enabled() && CONTROL.load(Ordering::SeqCst) == if profile { 4 } else { 3 } {
        return Err(AppError::new("storage", "合成备份列表读取失败"));
    }
    Ok(())
}
