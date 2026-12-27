//! 原生选择器签发的目录许可与跨平台文件原语；重启按路径及平台卷/文件索引重新核验。
use crate::core::AppError;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileIdentity {
    pub device: u64,
    pub inode: u64,
    pub links: u64,
}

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
            || !Path::new(&self.path).is_absolute()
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

pub(crate) fn is_symlink_or_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        metadata.file_type().is_symlink()
            || (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

/// 去除 Windows `fs::canonicalize` 返回的常规盘符 verbatim 前缀 `\\?\C:\...`，
/// 避免内部前缀泄露至 IPC、UI 或 SQLite URI；拒绝 UNC 网络共享路径。
pub(crate) fn normalize_canonical_path(path: PathBuf) -> io::Result<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(raw) = path.to_str() {
            if let Some(rest) = raw.strip_prefix(r"\\?\") {
                if rest.starts_with("UNC\\") || rest.starts_with("unc\\") {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "不支持网络共享路径",
                    ));
                }
                let bytes = rest.as_bytes();
                if bytes.len() >= 3
                    && bytes[0].is_ascii_alphabetic()
                    && bytes[1] == b':'
                    && bytes[2] == b'\\'
                {
                    return Ok(PathBuf::from(rest));
                }
            } else if raw.starts_with(r"\\") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "不支持网络共享路径",
                ));
            }
        }
    }
    Ok(path)
}

pub(crate) fn canonical_path(path: &Path) -> io::Result<PathBuf> {
    normalize_canonical_path(fs::canonicalize(path)?)
}

/// 跨平台私有目录构建器：POSIX 设置 `0700`，Windows 继承当前用户私有 ACL。
pub(crate) fn private_dir_builder() -> fs::DirBuilder {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder
    }
    #[cfg(not(unix))]
    {
        fs::DirBuilder::new()
    }
}

/// 确认路径本身及全部祖先不含符号链接/重解析点；在 Windows 上允许 8.3 短路径名（如 `RUNNER~1`）
/// 在无重解析点、目标身份 `(device, inode)` 一致且路径段数相同时通过。
pub(crate) fn is_canonical_non_symlink(path: &Path) -> io::Result<bool> {
    let canonical = canonical_path(path)?;
    #[cfg(not(target_os = "windows"))]
    {
        Ok(canonical == path)
    }
    #[cfg(target_os = "windows")]
    {
        if !path.is_absolute()
            || path.components().any(|component| {
                matches!(
                    component,
                    std::path::Component::CurDir | std::path::Component::ParentDir
                )
            })
        {
            return Ok(false);
        }
        if canonical == path {
            let metadata = fs::symlink_metadata(path)?;
            return Ok(!is_symlink_or_reparse(&metadata));
        }
        for ancestor in path.ancestors() {
            if ancestor.as_os_str().is_empty() {
                continue;
            }
            let metadata = fs::symlink_metadata(ancestor)?;
            if is_symlink_or_reparse(&metadata) {
                return Ok(false);
            }
        }
        let target_id = path_identity(path)?;
        let canonical_id = path_identity(&canonical)?;
        Ok(
            (target_id.device, target_id.inode) == (canonical_id.device, canonical_id.inode)
                && path.components().count() == canonical.components().count(),
        )
    }
}

pub(crate) fn file_identity(file: &File) -> io::Result<FileIdentity> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        Ok(FileIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
            links: metadata.nlink(),
        })
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
        };
        let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
        // SAFETY: 传入有效的文件/目录句柄与对齐的输出结构体指针。
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: GetFileInformationByHandle 成功返回后 info 已完整初始化。
        let info = unsafe { info.assume_init() };
        if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "拒绝符号链接或重解析点",
            ));
        }
        let inode = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        Ok(FileIdentity {
            device: u64::from(info.dwVolumeSerialNumber),
            inode,
            links: u64::from(info.nNumberOfLinks),
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "当前平台不支持文件身份核验",
        ))
    }
}

pub(crate) fn path_identity(path: &Path) -> io::Result<FileIdentity> {
    let metadata = fs::symlink_metadata(path)?;
    if is_symlink_or_reparse(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "拒绝符号链接或重解析点",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(FileIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
            links: metadata.nlink(),
        })
    }
    #[cfg(windows)]
    {
        let handle = if metadata.is_dir() {
            open_directory_handle(path)?
        } else {
            open_regular_readonly(path)?
        };
        file_identity(&handle)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "当前平台不支持路径身份核验",
        ))
    }
}

/// 打开目录句柄：Linux 使用普通只读 FD；Windows 必须带 `FILE_FLAG_BACKUP_SEMANTICS` 并拒绝重解析点。
pub(crate) fn open_directory_handle(path: &Path) -> io::Result<File> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || is_symlink_or_reparse(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "目标不是普通目录",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        // 核验句柄本身并非重解析点。
        file_identity(&handle)?;
        Ok(handle)
    }
    #[cfg(not(windows))]
    {
        File::open(path)
    }
}

/// 打开普通只读文件，拒绝跟随符号链接/重解析点。
pub(crate) fn open_regular_readonly(path: &Path) -> io::Result<File> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || is_symlink_or_reparse(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "目标不是普通文件",
        ));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        options
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    #[cfg(windows)]
    {
        file_identity(&file)?;
    }
    Ok(file)
}

/// 目录元数据落盘：POSIX 执行目录 `fsync`；Windows 不支持对目录句柄 `FlushFileBuffers`，仅复核目录仍有效。
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(path).and_then(|file| file.sync_all())
    }
    #[cfg(windows)]
    {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_dir() || is_symlink_or_reparse(&metadata) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "目录已变化或无效",
            ));
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Ok(())
    }
}

pub(crate) fn sync_directory_handle(file: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        file.sync_all()
    }
    #[cfg(windows)]
    {
        let _ = file;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
        Ok(())
    }
}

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
        if !metadata.is_dir() || is_symlink_or_reparse(&metadata) {
            return Err(denied());
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let before_id = path_identity(path).map_err(|_| denied())?;
        let path = canonical_path(path).map_err(|_| denied())?;
        // 中间目录链接可能让短UTF-8输入解析为超长或不可表示的实际路径。
        // 签发许可前复核，保证后续IPC读回和持久身份可以使用同一规范路径。
        representable_path(&path)?;
        let handle = open_directory_handle(&path).map_err(|_| denied())?;
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            let opened_id = file_identity(&handle).map_err(|_| denied())?;
            if opened_id.device != before_id.device || opened_id.inode != before_id.inode {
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
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            let id = file_identity(&self.handle).map_err(|_| denied())?;
            Ok(DirectoryIdentity {
                path: self.path.to_str().ok_or_else(denied)?.to_owned(),
                device: id.device,
                inode: id.inode,
            })
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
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
        if !current.is_dir() || is_symlink_or_reparse(&current) || !opened.is_dir() {
            return Err(denied());
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let cur_id = path_identity(&self.path).map_err(|_| denied())?;
            let open_id = file_identity(&self.handle).map_err(|_| denied())?;
            if cur_id.device != open_id.device || cur_id.inode != open_id.inode {
                return Err(denied());
            }
            // 持有handle期间，后续同目录文件操作锚定原目录，避免路径被换成链接后写入别处。
            Ok(PathBuf::from(format!(
                "/proc/self/fd/{}/.",
                self.handle.as_raw_fd()
            )))
        }
        #[cfg(target_os = "windows")]
        {
            let cur_id = path_identity(&self.path).map_err(|_| denied())?;
            let open_id = file_identity(&self.handle).map_err(|_| denied())?;
            if cur_id.device != open_id.device || cur_id.inode != open_id.inode {
                return Err(denied());
            }
            // Windows 打开目录句柄期间系统内核锁定原目录防止删除/改名；复核身份后返回规范路径。
            Ok(self.path.clone())
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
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

#[cfg(windows)]
pub(crate) fn to_wide_null(value: &std::ffi::OsStr) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = value.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "路径包含非法空字符",
        ));
    }
    wide.push(0);
    Ok(wide)
}

/// 完整临时文件同目录发布；目标已存在必须失败，不使用覆盖式rename。
/// Linux：常规 POSIX 优先硬链接，不支持硬链接的外置盘回退 `renameat2(RENAME_NOREPLACE)`。
/// Windows：直接调用 `MoveFileExW(src, dst, 0)`（不传 `MOVEFILE_REPLACE_EXISTING`），在 NTFS/exFAT/FAT32 均原子不覆盖。
pub(crate) fn publish_no_replace(temporary: &Path, target: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let src = to_wide_null(temporary.as_os_str())?;
        let dst = to_wide_null(target.as_os_str())?;
        // SAFETY: src 与 dst 均为经 NUL 检查的 UTF-16 结尾字符串，flags=0 拒绝覆盖已有目标。
        let ok = unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) };
        if ok != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(not(target_os = "windows"))]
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
                .map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
            let dst = CString::new(target.as_os_str().as_bytes())
                .map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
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
                Err(io::Error::last_os_error())
            }
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
pub(crate) fn remove_test_dir(path: &Path) {
    for attempt in 0..40 {
        match fs::remove_dir_all(path) {
            Ok(()) => return,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(_) if attempt + 1 < 40 => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => return,
        }
    }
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
