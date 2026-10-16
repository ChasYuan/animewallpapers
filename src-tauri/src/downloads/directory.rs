//! 原生选择器签发的目录许可；重启按路径及Linux设备／inode重新核验。
use crate::core::AppError;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug)]
pub(crate) struct DirectoryGrant {
    path: PathBuf,
    handle: File,
}

impl DirectoryGrant {
    pub(crate) fn open(path: &Path) -> Result<Arc<Self>, AppError> {
        if !path.is_absolute()
            || path
                .to_str()
                .is_none_or(|s| s.len() > 3500 || s.contains('\0'))
        {
            return Err(denied());
        }
        let metadata = fs::symlink_metadata(path).map_err(|_| denied())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(denied());
        }
        let path = fs::canonicalize(path).map_err(|_| denied())?;
        let handle = File::open(&path).map_err(|_| denied())?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let opened = handle.metadata().map_err(|_| denied())?;
            if opened.dev() != metadata.dev() || opened.ino() != metadata.ino() {
                return Err(denied());
            }
        }
        let grant = Arc::new(Self { path, handle });
        grant.access()?;
        Ok(grant)
    }
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn identity(
        &self,
    ) -> Result<crate::storage::download_directory::DirectoryIdentity, AppError> {
        self.access()?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let metadata = self.handle.metadata().map_err(|_| denied())?;
            Ok(crate::storage::download_directory::DirectoryIdentity {
                path: self.path.to_str().ok_or_else(denied)?.to_owned(),
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        }
        #[cfg(not(target_os = "linux"))]
        Err(denied())
    }

    pub(crate) fn restore(
        identity: &crate::storage::download_directory::DirectoryIdentity,
    ) -> Result<Arc<Self>, AppError> {
        let grant = Self::open(Path::new(&identity.path))?;
        if grant.identity()? != *identity {
            return Err(denied());
        }
        Ok(grant)
    }

    pub(crate) fn access(&self) -> Result<PathBuf, AppError> {
        let current = fs::symlink_metadata(&self.path).map_err(|_| denied())?;
        let opened = self.handle.metadata().map_err(|_| denied())?;
        if !current.is_dir() || current.file_type().is_symlink() || !opened.is_dir() {
            return Err(denied());
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
            if current.dev() != opened.dev() || current.ino() != opened.ino() {
                return Err(denied());
            }
            // 持有handle期间，后续同目录文件操作锚定原目录，避免路径被换成链接后写入别处。
            Ok(PathBuf::from(format!(
                "/proc/self/fd/{}/.",
                self.handle.as_raw_fd()
            )))
        }
        #[cfg(not(target_os = "linux"))]
        Err(AppError::new(
            "platform_unavailable",
            "此平台尚未验证自选下载目录",
        ))
    }
}

pub(crate) fn denied() -> AppError {
    AppError::new(
        "download_directory_denied",
        "目录未授权或已变化，请重新选择；已有文件保留",
    )
}
