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
}
impl Default for FavoriteExportDirectory {
    fn default() -> Self {
        Self {
            choice: Mutex::new(Choice::default()),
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
            can_choose: cfg!(any(target_os = "linux", target_os = "windows")),
        })
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    use super::*;
    #[test]
    fn cancel_keeps_selection_reset_invalidates_late_choice_and_restart_uses_default() {
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-export-choice-{}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        let path = crate::platform::files::canonical_path(&path).unwrap();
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
