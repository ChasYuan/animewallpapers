use super::export::{FavoriteArchive, MAX_BYTES};
use crate::core::AppError;
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReceipt {
    pub path: String,
    pub count: usize,
    pub bytes: usize,
    pub temporary_cleanup_failed: bool,
}
fn unavailable() -> AppError {
    AppError::new("export_file", "无法提交收藏导出文件，已有文件和收藏已保留")
}

pub(super) fn save(directory: &Path, archive: FavoriteArchive) -> Result<ExportReceipt, AppError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unavailable())?
        .as_nanos();
    let name = format!(
        "local-favorites-v1-{timestamp}-{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    save_named(directory, &name, archive)
}

fn save_named(
    directory: &Path,
    name: &str,
    archive: FavoriteArchive,
) -> Result<ExportReceipt, AppError> {
    if archive.bytes.len() > MAX_BYTES {
        return Err(AppError::new(
            "export_limit",
            "收藏导出超过16MiB上限，未生成文件",
        ));
    }
    // 路径只由应用数据目录和固定文件名生成，不接受IPC路径；拒绝导出目录符号链接。
    match fs::create_dir(directory) {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
                    .map_err(|_| unavailable())?;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(directory).map_err(|_| unavailable())?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err(unavailable());
            }
        }
        Err(_) => return Err(unavailable()),
    }
    let target = directory.join(format!("{name}.json"));
    let temporary = directory.join(format!("{name}.part"));
    let path = target.to_str().ok_or_else(unavailable)?.to_owned();
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).map_err(|_| unavailable())?;
    let written = file
        .write_all(&archive.bytes)
        .and_then(|()| file.sync_all());
    drop(file);
    // 硬链接提交完整文件：目标已存在时失败，避免rename覆盖其他导出。
    let committed = written.and_then(|()| fs::hard_link(&temporary, &target));
    let cleanup_failed = fs::remove_file(&temporary).is_err();
    committed.map_err(|_| unavailable())?;
    Ok(ExportReceipt {
        path,
        count: archive.count,
        bytes: archive.bytes.len(),
        temporary_cleanup_failed: cleanup_failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Directory(std::path::PathBuf);
    impl Directory {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-export-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn exports(&self) -> std::path::PathBuf {
            self.0.join("collection-exports")
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn archive() -> FavoriteArchive {
        FavoriteArchive {
            bytes: b"{\"format\":\"anime-wallpaper.local-favorites\",\"version\":1,\"items\":[]}\n"
                .to_vec(),
            count: 0,
        }
    }
    #[test]
    fn complete_file_is_committed_with_receipt_and_no_partial_left() {
        let directory = Directory::new();
        let bytes = archive().bytes;
        let first = save(&directory.exports(), archive()).unwrap();
        let second = save(&directory.exports(), archive()).unwrap();
        assert_ne!(first.path, second.path);
        assert_eq!(first.count, 0);
        assert_eq!(first.bytes, bytes.len());
        assert!(!first.temporary_cleanup_failed);
        assert_eq!(fs::read(&first.path).unwrap(), bytes);
        assert_eq!(fs::read_dir(directory.exports()).unwrap().count(), 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&first.path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
    #[test]
    fn existing_final_file_is_never_overwritten_on_commit_failure() {
        let directory = Directory::new();
        fs::create_dir(directory.exports()).unwrap();
        let target = directory.exports().join("collision.json");
        fs::write(&target, b"existing backup").unwrap();
        assert_eq!(
            save_named(&directory.exports(), "collision", archive())
                .unwrap_err()
                .code,
            "export_file"
        );
        assert_eq!(fs::read(target).unwrap(), b"existing backup");
        assert!(!directory.exports().join("collision.part").exists());
    }
    #[test]
    fn occupied_partial_is_preserved_and_no_final_is_created() {
        let directory = Directory::new();
        fs::create_dir(directory.exports()).unwrap();
        let partial = directory.exports().join("collision.part");
        fs::write(&partial, b"other operation").unwrap();
        assert!(save_named(&directory.exports(), "collision", archive()).is_err());
        assert_eq!(fs::read(partial).unwrap(), b"other operation");
        assert!(!directory.exports().join("collision.json").exists());
    }
    #[test]
    fn invalid_directory_and_oversized_input_leave_existing_data_intact() {
        let directory = Directory::new();
        fs::write(directory.exports(), b"existing file").unwrap();
        assert!(save(&directory.exports(), archive()).is_err());
        assert_eq!(fs::read(directory.exports()).unwrap(), b"existing file");
        let large = FavoriteArchive {
            bytes: vec![b'x'; MAX_BYTES + 1],
            count: 0,
        };
        let nonexistent = directory.0.join("not-created");
        assert_eq!(save(&nonexistent, large).unwrap_err().code, "export_limit");
        assert!(!nonexistent.exists());
    }
    #[cfg(unix)]
    #[test]
    fn symbolic_link_export_directory_is_rejected_without_writing_through_it() {
        let directory = Directory::new();
        let other = directory.0.join("other");
        fs::create_dir(&other).unwrap();
        std::os::unix::fs::symlink(&other, directory.exports()).unwrap();
        assert!(save(&directory.exports(), archive()).is_err());
        assert_eq!(fs::read_dir(other).unwrap().count(), 0);
    }
}
