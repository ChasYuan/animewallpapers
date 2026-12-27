//! 同一应用数据目录只允许一个本体进程；锁文件保留，退出／崩溃由OS释放锁。
use std::{
    fs::{self, File},
    io,
    path::Path,
};

pub struct InstanceGuard {
    _file: File,
}
fn unavailable() -> io::Error {
    io::Error::other("无法保护应用数据目录，未启动数据库或恢复任务。")
}
impl InstanceGuard {
    pub fn acquire(directory: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(directory)
                .map_err(|_| unavailable())?;
        }
        #[cfg(not(unix))]
        fs::create_dir_all(directory).map_err(|_| unavailable())?;
        let directory =
            crate::platform::files::canonical_path(directory).map_err(|_| unavailable())?;
        let path = directory.join(".instance.lock");
        let mut options = File::options();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = {
            let mut attempt = 0u8;
            loop {
                match options.open(&path) {
                    Ok(file) => break file,
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        match fs::symlink_metadata(&path) {
                            Ok(metadata) => {
                                if !metadata.file_type().is_file()
                                    || crate::platform::files::is_symlink_or_reparse(&metadata)
                                {
                                    return Err(unavailable());
                                }
                            }
                            Err(meta_err)
                                if meta_err.kind() == io::ErrorKind::NotFound && attempt == 0 =>
                            {
                                attempt = 1;
                                continue;
                            }
                            Err(_) => return Err(unavailable()),
                        }
                        // 不用create或truncate打开既有路径，不改写锁文件内容。
                        match File::options().read(true).write(true).open(&path) {
                            Ok(file) => break file,
                            Err(open_err)
                                if open_err.kind() == io::ErrorKind::NotFound && attempt == 0 =>
                            {
                                attempt = 1;
                                continue;
                            }
                            Err(_) => return Err(unavailable()),
                        }
                    }
                    Err(_) => return Err(unavailable()),
                }
            }
        };
        let metadata = fs::symlink_metadata(&path).map_err(|_| unavailable())?;
        let opened = file.metadata().map_err(|_| unavailable())?;
        if !metadata.file_type().is_file()
            || crate::platform::files::is_symlink_or_reparse(&metadata)
            || !opened.is_file()
        {
            return Err(unavailable());
        }
        #[cfg(any(unix, windows))]
        {
            let path_id =
                crate::platform::files::path_identity(&path).map_err(|_| unavailable())?;
            let open_id =
                crate::platform::files::file_identity(&file).map_err(|_| unavailable())?;
            if path_id.device != open_id.device
                || path_id.inode != open_id.inode
                || open_id.links != 1
            {
                return Err(unavailable());
            }
        }
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(fs::TryLockError::WouldBlock) => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "应用数据目录已在使用，请返回已有窗口。",
            )),
            Err(fs::TryLockError::Error(_)) => Err(unavailable()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Directory(std::path::PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-instance-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn duplicate_same_directory_is_refused_and_drop_releases_without_deleting_lock_file() {
        let dir = Directory::new();
        let first = InstanceGuard::acquire(&dir.0).unwrap();
        assert_eq!(
            InstanceGuard::acquire(&dir.0).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(!dir.0.join("wallpaper.sqlite3").exists());
        let other = Directory::new();
        let _separate = InstanceGuard::acquire(&other.0).unwrap();
        drop(first);
        assert!(dir.0.join(".instance.lock").exists());
        assert!(InstanceGuard::acquire(&dir.0).is_ok());
    }
    #[test]
    fn existing_lock_content_and_invalid_path_are_preserved() {
        let dir = Directory::new();
        let path = dir.0.join(".instance.lock");
        fs::write(&path, b"preserve").unwrap();
        let guard = InstanceGuard::acquire(&dir.0).unwrap();
        drop(guard);
        assert_eq!(fs::read(&path).unwrap(), b"preserve");
        let blocked = dir.0.join("file");
        fs::write(&blocked, b"data").unwrap();
        assert!(InstanceGuard::acquire(&blocked).is_err());
        assert_eq!(fs::read(blocked).unwrap(), b"data");
    }
    #[cfg(unix)]
    #[test]
    fn lock_symlink_and_hard_link_are_rejected_and_directory_alias_shares_the_lock() {
        let dir = Directory::new();
        let target = dir.0.join("target");
        fs::write(&target, b"preserve").unwrap();
        let lock = dir.0.join(".instance.lock");
        std::os::unix::fs::symlink(&target, &lock).unwrap();
        assert!(InstanceGuard::acquire(&dir.0).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"preserve");
        fs::remove_file(&lock).unwrap();
        fs::hard_link(&target, &lock).unwrap();
        assert!(InstanceGuard::acquire(&dir.0).is_err());
        fs::remove_file(&lock).unwrap();
        let first = InstanceGuard::acquire(&dir.0).unwrap();
        let alias = dir.0.join("alias");
        std::os::unix::fs::symlink(&dir.0, &alias).unwrap();
        assert_eq!(
            InstanceGuard::acquire(&alias).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(first);
    }
    #[cfg(unix)]
    #[test]
    fn newly_created_data_directory_and_lock_are_private_without_changing_existing_directory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Directory::new();
        let previous = fs::metadata(&dir.0).unwrap().permissions().mode();
        let data = dir.0.join("new-data");
        let _guard = InstanceGuard::acquire(&data).unwrap();
        assert_eq!(fs::metadata(&data).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            fs::metadata(data.join(".instance.lock"))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
        assert_eq!(fs::metadata(&dir.0).unwrap().permissions().mode(), previous);
    }
}
