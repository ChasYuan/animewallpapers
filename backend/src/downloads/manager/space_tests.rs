//! 在独立用户／挂载／网络命名空间的小tmpfs验证真实空间／只读故障；数据库在普通文件系统。
use super::*;
use crate::core::{Rating, SearchSpec, Site};
use std::{fs::File, io::Write, os::fd::AsRawFd, path::Path, time::Duration};

async fn terminal(manager: &Downloads, id: i64) -> DownloadTask {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let task = manager.storage.download_task(id).await.unwrap();
            if task.state != "transferring" && manager.active.lock().unwrap().is_empty() {
                return task;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

fn bounded_tmpfs(path: &Path) -> (u64, u64, u64) {
    let file = File::open(path).unwrap();
    let mut value = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // fd存活，输出为有效的statfs栈缓冲；仅在系统调用成功后读取。
    assert_eq!(
        unsafe { libc::fstatfs(file.as_raw_fd(), value.as_mut_ptr()) },
        0
    );
    let value = unsafe { value.assume_init() };
    assert_eq!(value.f_type, libc::TMPFS_MAGIC);
    let total = value.f_blocks.checked_mul(value.f_bsize as u64).unwrap();
    assert!(
        total > 0 && total <= 512 * 1024,
        "拒绝填充未限定容量的文件系统"
    );
    (
        total,
        value.f_bavail.checked_mul(value.f_bsize as u64).unwrap(),
        value.f_ffree,
    )
}

fn private_root() -> PathBuf {
    let root =
        PathBuf::from(std::env::var_os("ANIMEWALLPAPER_TEST_SPACE_ROOT").expect("专属测试根目录"));
    assert!(
        root.is_absolute()
            && root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("download-space-")
    );
    assert!(
        !fs::symlink_metadata(&root)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    for name in ["mnt", "net"] {
        let current = fs::read_link(format!("/proc/self/ns/{name}")).unwrap();
        assert_ne!(
            current.to_string_lossy(),
            fs::read_to_string(root.join(format!("host-{name}-namespace"))).unwrap()
        );
    }
    let uid_map = fs::read_to_string("/proc/self/uid_map").unwrap();
    let fields: Vec<_> = uid_map.split_whitespace().collect();
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0], "0");
    assert_eq!(fields[2], "1");
    root
}

fn fill_bytes(target: &Path) -> (PathBuf, u64, i32) {
    let total = bounded_tmpfs(target).0;
    let filler = target.join("test-only-filler");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&filler)
        .unwrap();
    let mut filled = 0;
    loop {
        match file.write(&[0u8; 65536]) {
            Ok(0) => panic!("填充写入未前进"),
            Ok(bytes) => {
                filled += bytes as u64;
                assert!(filled <= total);
            }
            Err(error) => {
                assert_eq!(error.raw_os_error(), Some(libc::ENOSPC));
                return (filler, filled, libc::ENOSPC);
            }
        }
    }
}

fn remount_private_target(target: &Path, readonly: bool) {
    let root = private_root();
    assert_eq!(target, root.join("enospc-target"));
    bounded_tmpfs(target);
    use std::os::unix::ffi::OsStrExt;
    let target = std::ffi::CString::new(target.as_os_str().as_bytes()).unwrap();
    let flags = libc::MS_REMOUNT | if readonly { libc::MS_RDONLY } else { 0 };
    // 只改变已核对私有tmpfs的标志；不经mount工具重载命名空间外的uid挂载选项。
    // target在调用期间存活，其余指针为允许的NULL，数据参数不引入文件系统选项。
    let result = unsafe {
        libc::mount(
            std::ptr::null(),
            target.as_ptr(),
            std::ptr::null(),
            flags,
            std::ptr::null(),
        )
    };
    assert_eq!(
        result,
        0,
        "私有tmpfs重新挂载失败：{}",
        std::io::Error::last_os_error()
    );
}

// 只链接Linux测试库；第一块真实写盘后消耗专属tmpfs，后续写入由内核失败。
pub(in crate::downloads) fn consume_space_after_chunk(partial: &Path, written: u64) {
    if std::env::var("ANIMEWALLPAPER_TEST_SPACE_PRESSURE").as_deref() != Ok("midwrite")
        || written != CHUNK_BYTES as u64
    {
        return;
    }
    let root = private_root();
    let evidence = root.join("midwrite-pressure.json");
    if evidence.exists() {
        return; // 一次故障；后续显式重试不再消耗空间。
    }
    let target = root.join("enospc-target");
    use std::os::unix::fs::MetadataExt;
    let expected = fs::metadata(&target).unwrap();
    let actual = fs::metadata(partial.parent().unwrap()).unwrap();
    assert_eq!(
        (actual.dev(), actual.ino()),
        (expected.dev(), expected.ino())
    );
    assert_eq!(fs::metadata(partial).unwrap().len(), written);
    let (total, before, _) = bounded_tmpfs(&target);
    assert!(before >= CHUNK_BYTES as u64);
    let (_, filled, errno) = fill_bytes(&target);
    let (_, available, inodes) = bounded_tmpfs(&target);
    assert_eq!(available, 0);
    let receipt = serde_json::json!({"protocol":"ANIMEWALLPAPER_TMPFS_MIDWRITE_V1","first_chunk_written_bytes":written,"partial_file_bytes":written,
        "filesystem_bytes":total,"available_before_pressure":before,"available_bytes_at_failure":available,
        "free_inodes_at_failure":inodes,"filled_bytes":filled,"errno":errno});
    fs::write(evidence, serde_json::to_vec_pretty(&receipt).unwrap()).unwrap();
}

#[tokio::test]
#[ignore = "仅由measure_download_space.py在专属私有namespace/小tmpfs内执行，无网络"]
async fn real_tmpfs_full_pauses_and_explicit_retry_survives_restart() {
    let root = private_root();
    let target = root.join("enospc-target");
    let total = bounded_tmpfs(&target).0;
    let pressure =
        std::env::var("ANIMEWALLPAPER_TEST_SPACE_PRESSURE").unwrap_or_else(|_| "bytes".into());
    assert!(matches!(
        pressure.as_str(),
        "bytes" | "inodes" | "midwrite" | "readonly"
    ));
    assert!(fs::read_dir(&target).unwrap().next().is_none());
    let sentinel = target.join("user-file");
    fs::write(&sentinel, b"keep-user-file").unwrap();
    let mut fillers = Vec::new();
    let mut filled = 0u64;
    let mut errno = if matches!(pressure.as_str(), "midwrite" | "readonly") {
        0
    } else if pressure == "bytes" {
        let (filler, bytes, errno) = fill_bytes(&target);
        fillers.push(filler);
        filled = bytes;
        errno
    } else {
        loop {
            assert!(fillers.len() < 128, "拒绝无界创建元数据文件");
            let path = target.join(format!("test-only-inode-{}", fillers.len()));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    drop(file);
                    fillers.push(path);
                }
                Err(error) => {
                    assert_eq!(error.raw_os_error(), Some(libc::ENOSPC));
                    break error.raw_os_error().unwrap();
                }
            }
        }
    };
    let (_, mut available_bytes, mut free_inodes) = bounded_tmpfs(&target);
    if pressure == "inodes" {
        assert_eq!(free_inodes, 0);
        assert!(available_bytes > 4096);
    } else if pressure == "bytes" {
        assert_eq!(available_bytes, 0);
    }
    let storage = Storage::start(root.join("data")).unwrap();
    let default = root.join("saved-previews");
    let manager = Arc::new(Downloads::new(storage.clone(), default.clone()));
    manager.select_directory(target.clone()).await.unwrap();
    manager.remember_directory(true).await.unwrap();
    let readonly_identity = if pressure == "readonly" {
        use std::os::unix::fs::MetadataExt;
        let before = fs::metadata(&target).unwrap();
        remount_private_target(&target, true);
        let after = fs::metadata(&target).unwrap();
        assert_eq!((before.dev(), before.ino()), (after.dev(), after.ino()));
        let probe = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target.join("readonly-probe"))
            .unwrap_err();
        errno = probe.raw_os_error().unwrap();
        assert_eq!(errno, libc::EROFS);
        assert!(available_bytes > 4096 && free_inodes > 0);
        Some((before.dev(), before.ino()))
    } else {
        None
    };
    let resources = Arc::new(Resources::new().unwrap());
    resources.begin(1).unwrap();
    let mut item = crate::providers::parse_list(
        include_bytes!("../../../fixtures/yandere-safe.json"),
        &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
    )
    .unwrap()
    .remove(0);
    let (width, height) = if pressure == "midwrite" {
        (384, 384)
    } else {
        (32, 24)
    };
    let mut image = image::RgbImage::new(width, height);
    if pressure == "midwrite" {
        let mut noise = 0x5eeda11u32;
        for value in image.as_mut() {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            *value = noise as u8;
        }
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    let body = bytes.into_inner();
    if pressure == "midwrite" {
        assert!(body.len() > CHUNK_BYTES && body.len() < total as usize - 4096);
    }
    for variant in &mut item.post.image_variants {
        if variant.kind == crate::core::image::VariantKind::Preview {
            variant.width = Some(width);
            variant.height = Some(height);
        }
    }
    let post = resources.register_lookup(1, 0, item, false).unwrap();
    resources
        .prime_preview_fixture(&post.preview_token, body.clone())
        .await
        .unwrap();
    let started = manager
        .start(resources.clone(), post.preview_token.clone())
        .await
        .unwrap();
    let failed = terminal(&manager, started.task_id).await;
    let midwrite = if pressure == "midwrite" {
        let evidence: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("midwrite-pressure.json")).unwrap())
                .unwrap();
        assert_eq!(evidence["first_chunk_written_bytes"], CHUNK_BYTES as u64);
        assert_eq!(evidence["partial_file_bytes"], CHUNK_BYTES as u64);
        filled = evidence["filled_bytes"].as_u64().unwrap();
        errno = evidence["errno"].as_i64().unwrap() as i32;
        available_bytes = evidence["available_bytes_at_failure"].as_u64().unwrap();
        free_inodes = evidence["free_inodes_at_failure"].as_u64().unwrap();
        assert_eq!(errno, libc::ENOSPC);
        assert_eq!(available_bytes, 0);
        fillers.push(target.join("test-only-filler"));
        Some(evidence)
    } else {
        None
    };
    assert_eq!(failed.state, "paused");
    assert_eq!(
        failed.error_code.as_deref(),
        Some(if readonly_identity.is_some() {
            "download_permission"
        } else {
            "download_space"
        })
    );
    assert!(failed.needs_verification);
    assert_eq!(failed.committed_bytes, 0);
    assert_eq!(fs::read_dir(&target).unwrap().count(), fillers.len() + 1);
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep-user-file");
    assert!(!Path::new(&failed.destination).exists());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(manager.page(None).await.unwrap().items.len(), 1);
    assert!(manager.activity().is_empty());
    let checked = manager.verify(failed.task_id).await.unwrap();
    assert!(!checked.needs_verification);
    assert_eq!(checked.error_code.as_deref(), Some("file_missing"));
    let readonly = readonly_identity.map(|identity| {
        use std::os::unix::fs::MetadataExt;
        remount_private_target(&target, false);
        let current = fs::metadata(&target).unwrap();
        assert_eq!(identity, (current.dev(), current.ino()));
        serde_json::json!({"protocol":"ANIMEWALLPAPER_TMPFS_READONLY_V1", "errno":errno,
            "filesystem_bytes":total,"available_bytes_at_failure":available_bytes,
            "free_inodes_at_failure":free_inodes,"target_identity_preserved":true,
            "read_only_probe_failed":true,"read_write_restored":true})
    });
    for filler in &fillers {
        fs::remove_file(filler).unwrap();
    }
    let retried = manager
        .retry(
            resources.clone(),
            checked.task_id,
            post.preview_token.clone(),
        )
        .await
        .unwrap();
    assert_ne!(retried.task_id, failed.task_id);
    let complete = terminal(&manager, retried.task_id).await;
    assert_eq!(complete.state, "completed");
    assert!(!complete.needs_verification);
    assert_eq!(fs::read(&complete.destination).unwrap(), body);
    let hash = format!("{:x}", Sha256::digest(&body));
    assert_eq!(complete.sha256.as_deref(), Some(hash.as_str()));
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2);
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep-user-file");
    assert_eq!(manager.page(None).await.unwrap().items.len(), 2);
    resources.clear_preview_cache().await.unwrap();
    assert_eq!(fs::read(&complete.destination).unwrap(), body);
    drop(manager);
    drop(storage);
    let restored = Arc::new(Downloads::new(
        Storage::start(root.join("data")).unwrap(),
        default,
    ));
    restored.restore_directory().await;
    assert_eq!(restored.selected_directory(), target);
    restored.start_recovery();
    tokio::time::timeout(Duration::from_secs(5), async {
        while restored.recovery_status().running {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let page = restored.page(None).await.unwrap();
    assert_eq!(page.items.len(), 2);
    let done = page
        .items
        .iter()
        .find(|task| task.task_id == complete.task_id)
        .unwrap();
    assert_eq!(done.state, "completed");
    assert!(!done.needs_verification);
    let prior = page
        .items
        .iter()
        .find(|task| task.task_id == failed.task_id)
        .unwrap();
    assert_eq!(prior.state, "paused");
    assert_eq!(prior.error_code.as_deref(), Some("file_missing"));
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep-user-file");
    let connection = rusqlite::Connection::open_with_flags(
        root.join("data/wallpaper.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    assert_eq!(
        connection
            .pragma_query_value(None, "quick_check", |row| row.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert!(
        !connection
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .exists([])
            .unwrap()
    );
    fs::write(root.join("written-preview.jpg"), &body).unwrap();
    let scope = if readonly.is_some() {
        "initial real read-only filesystem after directory authorization; not mid-write remount, fsync failure, network, GUI or power failure"
    } else if midwrite.is_some() {
        "space exhausted after first actual 64KiB image write; not network streaming, quota, fsync failure, physical disk or GUI input"
    } else {
        "blocks or inodes exhausted before first image write; not mid-transfer, quota, fsync failure, physical disk or GUI input"
    };
    let receipt = serde_json::json!({"passed":true,"filesystem":"private-tmpfs","pressure":pressure,"filesystem_bytes":total,"filled_bytes":filled,"filler_count":fillers.len(),"available_bytes_at_failure":available_bytes,"free_inodes_at_failure":free_inodes,"errno":errno,"source":"synthetic JPEG cached through registered resource; no real provider network","body_bytes":body.len(),"sha256":hash,"failed_task_id":failed.task_id,"retry_task_id":complete.task_id,"task_count":2,"failure_paused_as_space":readonly.is_none(),"failure_paused_as_permission":readonly.is_some(),"no_automatic_retry":true,"partial_files_removed":true,"missing_checked_before_explicit_retry":true,"restart_verified":true,"user_file_preserved":true,"cache_clear_preserved_file":true,"database_integrity":"ok","midwrite":midwrite,"readonly":readonly,"scope":scope});
    fs::write(
        root.join("receipt.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
    println!("DOWNLOAD_SPACE {receipt}");
}
