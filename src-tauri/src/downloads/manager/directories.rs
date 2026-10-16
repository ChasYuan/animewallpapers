//! 一条显式记住的目录许可；先恢复许可，再执行本地下载启动核验。
use super::{DirectoryGrant, Downloads, directory_denied};
use crate::core::AppError;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPreferences {
    pub remembered: bool,
    pub external: bool,
    pub restore_error: Option<String>,
}
impl Downloads {
    pub(crate) fn backup_directories(&self) -> crate::storage::snapshots::files::BackupDirectories {
        crate::storage::snapshots::files::BackupDirectories {
            default: self.directory.clone(),
            grants: self
                .directories
                .lock()
                .expect("下载目录锁")
                .grants
                .values()
                .cloned()
                .collect(),
        }
    }
    pub async fn directory_preferences(&self) -> Result<DirectoryPreferences, AppError> {
        let _update = self.directory_updates.lock().await;
        let persisted = self.storage.download_directory_permission().await;
        let selection = self.directories.lock().expect("下载目录锁");
        let persisted = match persisted {
            Ok(identity) => identity,
            Err(_) if selection.restore_error.is_some() => None,
            Err(error) => return Err(error),
        };
        let identity = selection
            .selected
            .as_ref()
            .and_then(|grant| grant.identity().ok());
        Ok(DirectoryPreferences {
            remembered: identity.is_some() && identity == persisted,
            external: selection.selected.is_some(),
            restore_error: selection.restore_error.clone(),
        })
    }
    pub async fn remember_directory(
        &self,
        remember: bool,
    ) -> Result<DirectoryPreferences, AppError> {
        {
            let _update = self.directory_updates.lock().await;
            let identity = if remember {
                self.directories
                    .lock()
                    .expect("下载目录锁")
                    .selected
                    .as_ref()
                    .ok_or_else(directory_denied)?
                    .identity()?
            } else {
                // 清除持久授权不删除文件，不中断本次运行中已获许可的任务。
                self.storage
                    .save_download_directory_permission(None)
                    .await?;
                drop(_update);
                return self.directory_preferences().await;
            };
            self.storage
                .save_download_directory_permission(Some(identity))
                .await?;
        }
        self.directory_preferences().await
    }
    pub async fn restore_directory(&self) {
        let _update = self.directory_updates.lock().await;
        let result = async {
            let Some(identity) = self.storage.download_directory_permission().await? else {
                return Ok(None);
            };
            tauri::async_runtime::spawn_blocking(move || DirectoryGrant::restore(&identity))
                .await
                .map_err(|_| directory_denied())?
                .map(Some)
        }
        .await;
        let mut selection = self.directories.lock().expect("下载目录锁");
        match result {
            Ok(Some(grant)) => {
                selection
                    .grants
                    .insert(grant.path().to_owned(), grant.clone());
                selection.selected = Some(grant);
            }
            Ok(None) => {}
            Err(error) => selection.restore_error = Some(error.code.to_owned()),
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use std::{fs, path::PathBuf};
    static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    struct Fixture {
        root: PathBuf,
        storage: Storage,
        default: PathBuf,
        external: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "animewallpaper-directory-permission-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let external = root.join("external");
            fs::create_dir(&external).unwrap();
            Self {
                storage: Storage::start(root.join("data")).unwrap(),
                default: root.join("default"),
                root,
                external,
            }
        }
        fn manager(&self) -> Downloads {
            Downloads::new(self.storage.clone(), self.default.clone())
        }
        fn connection(&self) -> rusqlite::Connection {
            rusqlite::Connection::open(self.root.join("data/wallpaper.sqlite3")).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[tokio::test]
    async fn explicit_remember_restores_identity_and_forget_preserves_files() {
        let f = Fixture::new();
        let manager = f.manager();
        manager.select_directory(f.external.clone()).await.unwrap();
        assert!(!manager.directory_preferences().await.unwrap().remembered);
        fs::write(f.external.join("user-file"), b"keep").unwrap();
        assert!(manager.remember_directory(true).await.unwrap().remembered);
        let restored = f.manager();
        restored.restore_directory().await;
        assert_eq!(restored.selected_directory(), f.external);
        assert!(restored.directory_preferences().await.unwrap().remembered);
        restored
            .directory_grant(&f.external)
            .unwrap()
            .unwrap()
            .access()
            .unwrap();
        assert!(!restored.remember_directory(false).await.unwrap().remembered);
        assert_eq!(restored.selected_directory(), f.external);
        let revoked = f.manager();
        revoked.restore_directory().await;
        assert_eq!(revoked.selected_directory(), f.default);
        assert_eq!(
            revoked.directory_grant(&f.external).unwrap_err().code,
            "download_directory_denied"
        );
        assert_eq!(fs::read(f.external.join("user-file")).unwrap(), b"keep");
    }
    #[tokio::test]
    async fn replaced_missing_and_symlink_directory_cannot_restore_permission() {
        for replacement in ["directory", "missing", "symlink"] {
            let f = Fixture::new();
            let manager = f.manager();
            manager.select_directory(f.external.clone()).await.unwrap();
            manager.remember_directory(true).await.unwrap();
            let original = f.root.join("original");
            fs::rename(&f.external, &original).unwrap();
            match replacement {
                "directory" => fs::create_dir(&f.external).unwrap(),
                "symlink" => std::os::unix::fs::symlink(&original, &f.external).unwrap(),
                _ => {}
            }
            let restored = f.manager();
            restored.restore_directory().await;
            assert_eq!(restored.selected_directory(), f.default);
            let state = restored.directory_preferences().await.unwrap();
            assert!(!state.remembered && !state.external);
            assert_eq!(
                state.restore_error.as_deref(),
                Some("download_directory_denied")
            );
            assert!(restored.directory_grant(&f.external).is_err());
            assert!(original.exists());
        }
    }
    #[tokio::test]
    async fn selecting_new_directory_and_default_revokes_persistence_but_preserves_runtime_grants()
    {
        let f = Fixture::new();
        let manager = f.manager();
        manager.select_directory(f.external.clone()).await.unwrap();
        manager.remember_directory(true).await.unwrap();
        let revision = manager.begin_directory_selection();
        manager.use_default_directory().await.unwrap();
        assert_eq!(
            manager
                .complete_directory_selection(f.external.clone(), revision)
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert!(
            f.storage
                .download_directory_permission()
                .await
                .unwrap()
                .is_none()
        );
        manager.select_directory(f.external.clone()).await.unwrap();
        manager.remember_directory(true).await.unwrap();
        let other = f.root.join("other");
        fs::create_dir(&other).unwrap();
        manager.select_directory(other).await.unwrap();
        assert!(
            f.storage
                .download_directory_permission()
                .await
                .unwrap()
                .is_none()
        );
        assert!(manager.directory_grant(&f.external).unwrap().is_some());
    }
    #[tokio::test]
    async fn database_failure_preserves_selection_and_existing_permission() {
        let f = Fixture::new();
        let manager = f.manager();
        manager.select_directory(f.external.clone()).await.unwrap();
        manager.remember_directory(true).await.unwrap();
        f.connection().execute_batch("CREATE TRIGGER deny_directory_delete BEFORE DELETE ON download_directory_permission BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
        assert_eq!(
            manager.use_default_directory().await.unwrap_err().code,
            "storage"
        );
        let other = f.root.join("other");
        fs::create_dir(&other).unwrap();
        assert_eq!(
            manager
                .select_directory(other.clone())
                .await
                .unwrap_err()
                .code,
            "storage"
        );
        assert_eq!(manager.selected_directory(), f.external);
        assert!(manager.directory_preferences().await.unwrap().remembered);
        assert!(
            !manager
                .directories
                .lock()
                .unwrap()
                .grants
                .contains_key(&other)
        );
        assert_eq!(
            manager.remember_directory(false).await.unwrap_err().code,
            "storage"
        );
    }
    #[tokio::test]
    async fn malformed_permission_is_visible_and_can_be_cleared_without_accessing_its_path() {
        let f = Fixture::new();
        f.storage.download_directory_permission().await.unwrap();
        f.connection()
            .execute(
                "INSERT INTO download_directory_permission VALUES(1,?1)",
                [r#"{"path":"relative","device":1,"inode":2}"#],
            )
            .unwrap();
        let manager = f.manager();
        manager.restore_directory().await;
        assert_eq!(manager.selected_directory(), f.default);
        assert_eq!(
            manager
                .directory_preferences()
                .await
                .unwrap()
                .restore_error
                .as_deref(),
            Some("storage_contract")
        );
        manager.use_default_directory().await.unwrap();
        assert!(
            manager
                .directory_preferences()
                .await
                .unwrap()
                .restore_error
                .is_none()
        );
    }
}
