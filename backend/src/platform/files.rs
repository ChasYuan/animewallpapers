//! 原生选择器签发的目录许可；重启按路径及Linux设备／inode重新核验。
use crate::core::AppError;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DirectoryIdentity {
    pub path: String,
    pub device: u64,
    pub inode: u64,
}
impl DirectoryIdentity {
    pub(crate) fn validate(&self) -> Result<(), AppError> {
        if self.path.len() > 3500
            || self.path.contains('\0')
            || !std::path::Path::new(&self.path).is_absolute()
            || self.inode == 0
        {
            return Err(AppError::new(
                "storage_contract",
                "保存目录授权无效，请重新选择",
            ));
        }
        Ok(())
    }
}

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
        if !path.is_absolute() {
            return Err(denied());
        }
        representable_path(path)?;
        let metadata = fs::symlink_metadata(path).map_err(|_| denied())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(denied());
        }
        let path = fs::canonicalize(path).map_err(|_| denied())?;
        // 中间目录链接可能让短UTF-8输入解析为超长或不可表示的实际路径。
        // 签发许可前复核，保证后续IPC读回和持久身份可以使用同一规范路径。
        representable_path(&path)?;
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

    pub(crate) fn identity(&self) -> Result<DirectoryIdentity, AppError> {
        self.access()?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let metadata = self.handle.metadata().map_err(|_| denied())?;
            Ok(DirectoryIdentity {
                path: self.path.to_str().ok_or_else(denied)?.to_owned(),
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        }
        #[cfg(not(target_os = "linux"))]
        Err(denied())
    }

    pub(crate) fn restore(identity: &DirectoryIdentity) -> Result<Arc<Self>, AppError> {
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

fn representable_path(path: &Path) -> Result<(), AppError> {
    if path
        .to_str()
        .is_none_or(|value| value.len() > 3500 || value.contains('\0'))
    {
        return Err(AppError::new(
            "download_directory_path",
            "目录路径过长或无法表示，请选择其他目录；已有文件保留。",
        ));
    }
    Ok(())
}

pub(crate) fn denied() -> AppError {
    AppError::new(
        "download_directory_denied",
        "目录未授权或已变化，请重新选择；已有文件保留",
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::{
        ffi::OsStringExt,
        fs::{PermissionsExt, symlink},
    };

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "animewallpaper-grant-canonical-{}-{stamp}",
                std::process::id()
            ));
            fs::create_dir(&root).unwrap();
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            Self(fs::canonicalize(root).unwrap())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn canonical_non_utf8_parent_is_rejected_before_issuing_unreadable_grant() {
        let fixture = Fixture::new();
        let physical = fixture
            .0
            .join(std::ffi::OsString::from_vec(b"parent-\xff".to_vec()));
        fs::create_dir(&physical).unwrap();
        let selected = physical.join("selected");
        fs::create_dir(&selected).unwrap();
        fs::write(selected.join("keep"), b"original sentinel").unwrap();
        symlink(&physical, fixture.0.join("alias")).unwrap();
        let logical = fixture.0.join("alias/selected");
        assert!(logical.to_str().is_some());
        let grant = DirectoryGrant::open(&logical);
        if let Ok(grant) = &grant {
            assert!(grant.identity().is_err());
        }
        assert_eq!(
            fs::read(selected.join("keep")).unwrap(),
            b"original sentinel"
        );
        assert_eq!(fs::read_dir(&selected).unwrap().count(), 1);
        assert!(
            grant.is_err(),
            "accepted a canonical path that cannot be returned through IPC"
        );
        assert_eq!(grant.unwrap_err().code, "download_directory_path");
    }

    #[test]
    fn canonical_parent_cannot_bypass_the_path_byte_limit_through_short_alias() {
        let fixture = Fixture::new();
        let mut physical = fixture.0.join("physical");
        fs::create_dir(&physical).unwrap();
        while physical.as_os_str().len() <= 3500 {
            physical.push("p".repeat(180));
            fs::create_dir(&physical).unwrap();
        }
        let selected = physical.join("selected");
        fs::create_dir(&selected).unwrap();
        fs::write(selected.join("keep"), b"long path sentinel").unwrap();
        symlink(&physical, fixture.0.join("short")).unwrap();
        let logical = fixture.0.join("short/selected");
        assert!(logical.as_os_str().len() < 3500);
        let grant = DirectoryGrant::open(&logical);
        assert_eq!(
            fs::read(selected.join("keep")).unwrap(),
            b"long path sentinel"
        );
        assert!(
            grant.is_err(),
            "canonical target exceeded the accepted input path limit"
        );
        assert_eq!(grant.unwrap_err().code, "download_directory_path");
    }

    #[test]
    fn representable_unicode_parent_alias_keeps_identity_access_and_permissions() {
        let fixture = Fixture::new();
        let physical = fixture.0.join("图片 保存 $目录");
        fs::create_dir(&physical).unwrap();
        fs::set_permissions(&physical, fs::Permissions::from_mode(0o750)).unwrap();
        let selected = physical.join("selected");
        fs::create_dir(&selected).unwrap();
        symlink(&physical, fixture.0.join("alias")).unwrap();
        let grant = DirectoryGrant::open(&fixture.0.join("alias/selected")).unwrap();
        assert_eq!(grant.path(), selected);
        assert_eq!(grant.identity().unwrap().path, selected.to_str().unwrap());
        fs::write(
            grant.access().unwrap().join("created"),
            b"descriptor anchored",
        )
        .unwrap();
        assert_eq!(
            fs::read(selected.join("created")).unwrap(),
            b"descriptor anchored"
        );
        assert_eq!(
            fs::metadata(&physical).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }
}

/// 完整临时文件同目录发布；目标已存在必须失败，不使用覆盖式rename。
/// 常规 POSIX 文件系统优先硬链接；在不支持硬链接的 exFAT/FAT32/部分 FUSE 盘上回退至 Linux 原子无覆盖 renameat2(RENAME_NOREPLACE)。
pub(crate) fn publish_no_replace(temporary: &Path, target: &Path) -> std::io::Result<()> {
    match fs::hard_link(temporary, target) {
        Ok(()) => Ok(()),
        #[cfg(target_os = "linux")]
        Err(error)
            if matches!(
                error.raw_os_error(),
                Some(libc::EPERM | libc::EOPNOTSUPP | libc::EXDEV | libc::EMLINK)
            ) =>
        {
            use std::{ffi::CString, os::unix::ffi::OsStrExt};
            let src = CString::new(temporary.as_os_str().as_bytes())
                .map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))?;
            let dst = CString::new(target.as_os_str().as_bytes())
                .map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))?;
            // SAFETY: 传入经 NUL 校验的有效 C 字符串指针及固定内核系统调用号与常量标志。
            let rc = unsafe {
                libc::syscall(
                    libc::SYS_renameat2,
                    libc::AT_FDCWD,
                    src.as_ptr(),
                    libc::AT_FDCWD,
                    dst.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            };
            if rc == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        }
        Err(error) => Err(error),
    }
}
