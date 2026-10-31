//! 收藏导出独立的进程内目录选择；不继承下载目录或持久权限。
use crate::{core::AppError, downloads::directory::DirectoryGrant};
use serde::Serialize;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Choice {
    revision: u64,
    grant: Option<Arc<DirectoryGrant>>,
}
pub(crate) struct FavoriteExportDirectory {
    choice: Mutex<Choice>,
    pub choosers: Arc<tokio::sync::Semaphore>,
}
impl Default for FavoriteExportDirectory {
    fn default() -> Self {
        Self {
            choice: Mutex::new(Choice::default()),
            choosers: Arc::new(tokio::sync::Semaphore::new(1)),
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preferences {
    pub directory: String,
    pub external: bool,
    pub can_choose: bool,
}
impl FavoriteExportDirectory {
    pub fn begin(&self) -> Result<u64, AppError> {
        let mut choice = self.choice.lock().expect("导出目录锁");
        choice.revision = choice
            .revision
            .checked_add(1)
            .ok_or_else(AppError::cancelled)?;
        Ok(choice.revision)
    }
    pub fn finish(
        &self,
        revision: u64,
        grant: Option<Arc<DirectoryGrant>>,
    ) -> Result<(), AppError> {
        let mut choice = self.choice.lock().expect("导出目录锁");
        if choice.revision != revision {
            return Err(AppError::cancelled());
        }
        if let Some(grant) = grant {
            choice.grant = Some(grant);
        }
        Ok(())
    }
    pub fn reset(&self) -> Result<(), AppError> {
        let mut choice = self.choice.lock().expect("导出目录锁");
        choice.revision = choice
            .revision
            .checked_add(1)
            .ok_or_else(AppError::cancelled)?;
        choice.grant = None;
        Ok(())
    }
    pub fn grant(&self) -> Option<Arc<DirectoryGrant>> {
        self.choice.lock().expect("导出目录锁").grant.clone()
    }
    pub fn preferences(&self, default: &Path) -> Result<Preferences, AppError> {
        let grant = self.grant();
        let directory = grant
            .as_ref()
            .map_or(default, |grant| grant.path())
            .to_str()
            .ok_or_else(|| AppError::new("export_directory_changed", "导出目录不可用，请重新选择"))?
            .to_owned();
        Ok(Preferences {
            directory,
            external: grant.is_some(),
            can_choose: cfg!(target_os = "linux"),
        })
    }
}

#[cfg(feature = "smoke-test")]
pub(crate) mod validation {
    use crate::core::AppError;
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    };
    use tokio::sync::oneshot;
    static FAIL_READ: AtomicBool = AtomicBool::new(false);
    static FAIL_WRITE: AtomicBool = AtomicBool::new(false);
    static FAIL_EXPORT: AtomicBool = AtomicBool::new(false);
    static WRITES: AtomicU64 = AtomicU64::new(0);
    static EXPORTS: AtomicU64 = AtomicU64::new(0);
    static STARTED: AtomicBool = AtomicBool::new(false);
    static FINISHED: AtomicBool = AtomicBool::new(false);
    static REPLY: Mutex<Option<oneshot::Receiver<()>>> = Mutex::new(None);
    static RELEASE: Mutex<Option<oneshot::Sender<()>>> = Mutex::new(None);

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum Control {
        Seed,
        FailRead,
        FailWriteReceipt,
        FailExportReceipt,
        HoldRead,
        ReleaseRead,
        Status,
    }
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Status {
        pub started: bool,
        pub finished: bool,
        pub writes: u64,
        pub exports: u64,
    }
    pub fn enabled() -> bool {
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("export-directory-state")
    }
    pub fn control(value: Control) -> Result<Status, AppError> {
        if !enabled() {
            return Err(AppError::contract());
        }
        match value {
            Control::FailRead => FAIL_READ.store(true, Ordering::SeqCst),
            Control::FailWriteReceipt => FAIL_WRITE.store(true, Ordering::SeqCst),
            Control::FailExportReceipt => FAIL_EXPORT.store(true, Ordering::SeqCst),
            Control::HoldRead => {
                let (sender, receiver) = oneshot::channel();
                *RELEASE.lock().expect("导出测试锁") = Some(sender);
                *REPLY.lock().expect("导出测试锁") = Some(receiver);
                STARTED.store(false, Ordering::SeqCst);
                FINISHED.store(false, Ordering::SeqCst);
            }
            Control::ReleaseRead => {
                if let Some(sender) = RELEASE.lock().expect("导出测试锁").take() {
                    let _ = sender.send(());
                }
            }
            _ => {}
        }
        Ok(Status {
            started: STARTED.load(Ordering::SeqCst),
            finished: FINISHED.load(Ordering::SeqCst),
            writes: WRITES.load(Ordering::SeqCst),
            exports: EXPORTS.load(Ordering::SeqCst),
        })
    }
    pub async fn after_read() -> Result<(), AppError> {
        if !enabled() {
            return Ok(());
        }
        if FAIL_READ.swap(false, Ordering::SeqCst) {
            return Err(AppError::contract());
        }
        let receiver = REPLY.lock().expect("导出测试锁").take();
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
        if enabled() {
            WRITES.fetch_add(1, Ordering::SeqCst);
            if FAIL_WRITE.swap(false, Ordering::SeqCst) {
                return Err(AppError::contract());
            }
        }
        Ok(())
    }
    pub fn after_export() -> Result<(), AppError> {
        if enabled() {
            EXPORTS.fetch_add(1, Ordering::SeqCst);
            if FAIL_EXPORT.swap(false, Ordering::SeqCst) {
                return Err(AppError::new(
                    "export_commit_unknown",
                    "导出提交结果未知，请检查当前导出目录；未自动重试",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[test]
    fn cancel_keeps_selection_reset_invalidates_late_choice_and_restart_uses_default() {
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-export-choice-{}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        let state = FavoriteExportDirectory::default();
        let grant = DirectoryGrant::open(&path).unwrap();
        let revision = state.begin().unwrap();
        state.finish(revision, Some(grant.clone())).unwrap();
        let revision = state.begin().unwrap();
        state.finish(revision, None).unwrap();
        assert_eq!(state.grant().unwrap().path(), path);
        let late = state.begin().unwrap();
        state.reset().unwrap();
        assert!(state.finish(late, Some(grant)).is_err());
        assert!(state.grant().is_none());
        assert!(
            !FavoriteExportDirectory::default()
                .preferences(&path)
                .unwrap()
                .external
        );
        std::fs::remove_dir(path).unwrap();
    }
}
