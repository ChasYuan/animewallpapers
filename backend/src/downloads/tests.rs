use super::*;
use tokio::sync::Mutex;

// 限额是进程级契约，各测试不互相占用其两个写盘槽。
pub(crate) static TEST_GATE: Mutex<()> = Mutex::const_new(());

#[test]
fn ipc_task_ids_preserve_i64_storage_and_reject_rounded_json_numbers() {
    for id in [1, 9_007_199_254_740_991, 9_007_199_254_740_992, i64::MAX] {
        assert!(validate_ipc_task_id(id).is_ok());
    }
    for id in [i64::MIN, -1, 0] {
        assert_eq!(validate_ipc_task_id(id).unwrap_err().code, "invalid_input");
    }
    for id in [9_007_199_254_740_992, i64::MAX] {
        assert!(
            serde_json::from_value::<crate::storage::ipc_integer::Integer>(serde_json::json!(id))
                .is_err()
        );
        assert_eq!(
            serde_json::from_value::<crate::storage::ipc_integer::Integer>(serde_json::json!(
                id.to_string()
            ))
            .unwrap()
            .0,
            id
        );
    }
}

#[test]
fn completion_wakes_the_caller_only_after_actual_file_work_releases_its_slot() {
    use std::{
        future::Future,
        pin::Pin,
        task::{Context, Poll, Wake, Waker},
    };
    struct Observe {
        slots: Arc<Semaphore>,
        at_wake: AtomicU64,
    }
    impl Wake for Observe {
        fn wake(self: Arc<Self>) {
            self.at_wake
                .store(self.slots.available_permits() as u64, Ordering::SeqCst);
        }
    }
    let slots = Arc::new(Semaphore::new(1));
    let permit = slots.clone().try_acquire_owned().unwrap();
    let observer = Arc::new(Observe {
        slots,
        at_wake: AtomicU64::new(u64::MAX),
    });
    let (sender, mut receiver) = oneshot::channel();
    let waker = Waker::from(observer.clone());
    assert!(matches!(
        Pin::new(&mut receiver).poll(&mut Context::from_waker(&waker)),
        Poll::Pending
    ));
    complete_file_worker(permit, sender, Err(AppError::cancelled()));
    assert_eq!(observer.at_wake.load(Ordering::SeqCst), 1);
    assert_eq!(receiver.try_recv().unwrap().unwrap_err().code, "cancelled");
}

#[test]
fn storage_full_quota_and_permissions_are_classified_without_os_message_or_path() {
    use std::io::ErrorKind;
    for (kind, code) in [
        (ErrorKind::StorageFull, "download_space"),
        (ErrorKind::QuotaExceeded, "download_space"),
        (ErrorKind::PermissionDenied, "download_permission"),
        (ErrorKind::ReadOnlyFilesystem, "download_permission"),
        (ErrorKind::Other, "download_file"),
    ] {
        let error = file_io_error(std::io::Error::new(kind, "/private/raw/filesystem-error"));
        assert_eq!(error.code, code);
        assert!(!error.message.contains("/private") && !error.message.contains("filesystem-error"));
    }
}

#[tokio::test]
async fn closed_writer_channel_preserves_terminal_error_through_repeated_write_cancel_and_commit() {
    for cancel in [true, false] {
        let (sender, receiver) = mpsc::channel(QUEUE_CHUNKS);
        drop(receiver);
        let (completed, result) = oneshot::channel();
        completed
            .send(Err(file_io_error(std::io::Error::from(
                std::io::ErrorKind::StorageFull,
            ))))
            .unwrap();
        let mut file = FileTransaction {
            sender: Some(sender),
            completed: Some(result),
            cancelled: Arc::new(AtomicBool::new(false)),
            queued_bytes: 0,
            expected_bytes: 10,
            written_bytes: Arc::new(AtomicU64::new(0)),
            terminal_error: None,
        };
        assert_eq!(
            file.write(&body()).await.unwrap_err().code,
            "download_space"
        );
        assert_eq!(
            file.write(&body()).await.unwrap_err().code,
            "download_space"
        );
        assert_eq!(file.written_counter().load(Ordering::Acquire), 0);
        let error = if cancel {
            file.cancel().await.unwrap_err()
        } else {
            file.commit().await.unwrap_err()
        };
        assert_eq!(error.code, "download_space");
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "需非root用户的真实Linux目录权限，仅修改测试专属目录"]
async fn actual_directory_permission_failure_preserves_files_and_allows_explicit_new_transaction() {
    use std::os::unix::fs::PermissionsExt;
    let _gate = TEST_GATE.lock().await;
    let root = Directory::new();
    let grant = directory::DirectoryGrant::open(&root.0).unwrap();
    let user_file = root.0.join("user-file");
    fs::write(&user_file, b"keep").unwrap();
    let permissions = fs::metadata(&root.0).unwrap().permissions();
    fs::set_permissions(&root.0, fs::Permissions::from_mode(0o555)).unwrap();
    let failed = FileTransaction::start_approved(grant.clone(), spec(77)).await;
    // 先恢复本批目录权限，再检查断言；失败也不遗留只读测试目录。
    fs::set_permissions(&root.0, permissions).unwrap();
    assert!(matches!(failed, Err(error) if error.code == "download_permission"));
    settled().await;
    assert_eq!(fs::read(&user_file).unwrap(), b"keep");
    assert_eq!(root.files(), 1);
    let mut retried = FileTransaction::start_approved(grant, spec(77))
        .await
        .unwrap();
    retried.write(&body()).await.unwrap();
    let receipt = retried.commit().await.unwrap();
    assert_eq!(fs::read(receipt.path).unwrap(), body());
    assert_eq!(fs::read(user_file).unwrap(), b"keep");
    assert_eq!(root.files(), 2);
    settled().await;
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-download-{}-{}-{}",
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
    fn files(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// 只模拟格式签名和尾标记；本层不声称验证可解码图像。
fn body() -> Vec<u8> {
    vec![0xff, 0xd8, 0xff, 0xe0, 0, 2, 1, 2, 0xff, 0xd9]
}
#[test]
fn source_names_keep_spaces_tags_unicode_and_reject_unsafe_or_overlong_names() {
    let url = "https://konachan.com/image/0123456789abcdef0123456789abcdef/Konachan.com%20-%2042%20a%2Bb%20%E7%94%BB%E5%B8%88%20tag_(series).jpg";
    let name = source_filename(url, FileFormat::Jpeg).unwrap();
    assert_eq!(name, "Konachan.com - 42 a+b 画师 tag_(series).jpg");
    let mut file = spec(42);
    file.source_filename = Some(name.clone());
    assert_eq!(file.filename().unwrap(), name);
    for tail in [
        "%2Fprivate.jpg",
        "%5Cprivate.jpg",
        "%00.jpg",
        "%0a.jpg",
        "%FF.jpg",
        "%ZZ.jpg",
        &format!("{}.jpg", "a".repeat(256)),
    ] {
        assert!(
            source_filename(
                &format!("https://konachan.com/image/hash/{tail}"),
                FileFormat::Jpeg
            )
            .is_err()
        );
    }
}
fn spec(post_id: u64) -> FileSpec {
    FileSpec {
        source_filename: None,
        site: Site::Yandere,
        post_id,
        variant: FileVariant::Original,
        format: FileFormat::Jpeg,
        expected_bytes: body().len() as u64,
        expected_sha256: None,
        expected_dimensions: None,
        task_id: None,
    }
}
async fn settled() {
    for _ in 0..200 {
        if WORKERS.available_permits() == 2 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("写盘线程未实际退出或许可提前／错误释放");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn approved_directory_pins_writes_and_cleanup_when_selected_path_is_replaced() {
    let _gate = TEST_GATE.lock().await;
    let root = Directory::new();
    let selected = root.0.join("selected");
    let moved = root.0.join("moved");
    let outside = root.0.join("outside");
    fs::create_dir(&selected).unwrap();
    fs::create_dir(&outside).unwrap();
    let grant = directory::DirectoryGrant::open(&selected).unwrap();
    let mut file = FileTransaction::start_approved(grant.clone(), spec(42))
        .await
        .unwrap();
    fs::rename(&selected, &moved).unwrap();
    std::os::unix::fs::symlink(&outside, &selected).unwrap();
    file.write(&body()).await.unwrap();
    // 已打开的事务只能触及最初选择的目录；替换路径不能把写入引到outside。
    assert_eq!(
        file.commit().await.unwrap_err().code,
        "download_commit_unknown"
    );
    assert!(fs::read_dir(&outside).unwrap().next().is_none());
    assert_eq!(
        fs::read(moved.join("yandere-42-original.jpg")).unwrap(),
        body()
    );
    assert_eq!(fs::read_dir(&moved).unwrap().count(), 1);
    assert_eq!(
        grant.access().unwrap_err().code,
        "download_directory_denied"
    );
    assert!(
        matches!(FileTransaction::start_approved(grant, spec(43)).await,
        Err(e) if e.code == "download_directory_denied" || e.code == "download_file")
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn approved_directory_receipt_no_clobber_and_cancel_keep_original_files() {
    let _gate = TEST_GATE.lock().await;
    let root = Directory::new();
    let grant = directory::DirectoryGrant::open(&root.0).unwrap();
    let mut file = FileTransaction::start_approved(grant.clone(), spec(44))
        .await
        .unwrap();
    file.write(&body()).await.unwrap();
    let path = root.0.join("yandere-44-original.jpg");
    fs::write(&path, b"existing-user-file").unwrap();
    assert_eq!(file.commit().await.unwrap_err().code, "download_exists");
    assert_eq!(fs::read(&path).unwrap(), b"existing-user-file");
    let mut file = FileTransaction::start_approved(grant.clone(), spec(45))
        .await
        .unwrap();
    file.write(&body()).await.unwrap();
    file.cancel().await.unwrap();
    assert_eq!(root.files(), 1);
    let mut file = FileTransaction::start_approved(grant, spec(46))
        .await
        .unwrap();
    file.write(&body()).await.unwrap();
    let receipt = file.commit().await.unwrap();
    assert_eq!(
        receipt.path,
        root.0.join("yandere-46-original.jpg").to_str().unwrap()
    );
    assert_eq!(fs::read(&receipt.path).unwrap(), body());
}

#[tokio::test]
async fn complete_file_receipt_matches_bytes_digest_and_permissions() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let bytes = body();
    let checksum = format!("{:x}", Sha256::digest(&bytes));
    let mut metadata = spec(1270237);
    metadata.expected_sha256 = Some(checksum.clone());
    let mut task = FileTransaction::start(directory.0.clone(), metadata)
        .await
        .unwrap();
    let written = task.written_counter();
    assert_eq!(written.load(Ordering::Acquire), 0);
    assert_eq!(directory.files(), 1); // 只有临时文件，尚无成功记录。
    for chunk in bytes.chunks(2) {
        task.write(chunk).await.unwrap();
    }
    let receipt = task.commit().await.unwrap();
    assert_eq!(written.load(Ordering::Acquire), bytes.len() as u64);
    assert_eq!(
        Path::new(&receipt.path).file_name().unwrap(),
        "yandere-1270237-original.jpg"
    );
    assert_eq!(fs::read(&receipt.path).unwrap(), bytes);
    assert_eq!(receipt.bytes, 10);
    assert_eq!(receipt.sha256, checksum);
    assert!(!receipt.temporary_cleanup_failed);
    assert_eq!(directory.files(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&receipt.path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    settled().await;
}

#[tokio::test]
async fn short_body_wrong_digest_and_wrong_format_never_commit() {
    let _gate = TEST_GATE.lock().await;
    for failure in 0..3 {
        let directory = Directory::new();
        let mut metadata = spec(1);
        if failure == 1 {
            metadata.expected_sha256 = Some("0".repeat(64));
        }
        if failure == 2 {
            metadata.format = FileFormat::Png;
        }
        let mut task = FileTransaction::start(directory.0.clone(), metadata)
            .await
            .unwrap();
        let input = if failure == 0 {
            vec![0xff, 0xd8, 0xff]
        } else {
            body()
        };
        task.write(&input).await.unwrap();
        assert_eq!(task.commit().await.unwrap_err().code, "download_integrity");
        assert_eq!(directory.files(), 0);
        settled().await;
    }
}

#[tokio::test]
async fn oversized_chunk_and_extra_bytes_cancel_owned_partial() {
    let _gate = TEST_GATE.lock().await;
    for large in [true, false] {
        let directory = Directory::new();
        let mut task = FileTransaction::start(directory.0.clone(), spec(1))
            .await
            .unwrap();
        let input = if large {
            vec![0; CHUNK_BYTES + 1]
        } else {
            vec![0; 11]
        };
        assert_eq!(task.write(&input).await.unwrap_err().code, "download_size");
        task.cancel().await.unwrap();
        assert_eq!(directory.files(), 0);
        settled().await;
    }
}

#[tokio::test]
async fn cancellation_and_dropped_task_cleanup_without_final_file() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let mut task = FileTransaction::start(directory.0.clone(), spec(1))
        .await
        .unwrap();
    task.write(&body()).await.unwrap();
    task.cancel().await.unwrap();
    assert_eq!(directory.files(), 0);
    let mut dropped = FileTransaction::start(directory.0.clone(), spec(2))
        .await
        .unwrap();
    dropped.write(&body()).await.unwrap();
    drop(dropped);
    settled().await;
    assert_eq!(directory.files(), 0);
}

#[tokio::test]
async fn two_workers_are_bounded_and_released_after_real_cleanup() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let first = FileTransaction::start(directory.0.clone(), spec(1))
        .await
        .unwrap();
    let second = FileTransaction::start(directory.0.clone(), spec(2))
        .await
        .unwrap();
    let denied = FileTransaction::start(directory.0.clone(), spec(3)).await;
    assert!(matches!(denied, Err(error) if error.code == "download_busy"));
    assert_eq!(directory.files(), 2);
    first.cancel().await.unwrap();
    second.cancel().await.unwrap();
    settled().await;
    let replacement = FileTransaction::start(directory.0.clone(), spec(3))
        .await
        .unwrap();
    replacement.cancel().await.unwrap();
    assert_eq!(directory.files(), 0);
    settled().await;
}

#[tokio::test]
async fn failed_initialization_preserves_its_error_and_leaves_both_slots_ready() {
    let _gate = TEST_GATE.lock().await;
    settled().await;
    let directory = Directory::new();
    let target = directory.0.join("yandere-9-original.jpg");
    fs::write(&target, b"keep").unwrap();
    for _ in 0..32 {
        assert!(
            matches!(FileTransaction::start(directory.0.clone(), spec(9)).await,
            Err(error) if error.code == "download_exists")
        );
        assert_eq!(WORKERS.available_permits(), 2);
        let first = FileTransaction::start(directory.0.clone(), spec(1))
            .await
            .unwrap();
        let second = FileTransaction::start(directory.0.clone(), spec(2))
            .await
            .unwrap();
        first.cancel().await.unwrap();
        second.cancel().await.unwrap();
        assert_eq!(WORKERS.available_permits(), 2);
    }
    assert_eq!(fs::read(target).unwrap(), b"keep");
    assert_eq!(directory.files(), 1);
}

#[tokio::test]
async fn large_stream_keeps_order_and_small_queue_capacity() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let mut bytes = vec![23; CHUNK_BYTES * 8 + 3];
    bytes[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
    let end = bytes.len();
    bytes[end - 2..].copy_from_slice(&[0xff, 0xd9]);
    let mut metadata = spec(1);
    metadata.expected_bytes = bytes.len() as u64;
    let mut task = FileTransaction::start(directory.0.clone(), metadata)
        .await
        .unwrap();
    assert_eq!(task.sender.as_ref().unwrap().max_capacity(), QUEUE_CHUNKS);
    for chunk in bytes.chunks(CHUNK_BYTES) {
        task.write(chunk).await.unwrap();
    }
    let receipt = task.commit().await.unwrap();
    assert_eq!(fs::read(receipt.path).unwrap(), bytes);
    settled().await;
}

#[tokio::test]
async fn existing_and_racing_target_are_never_overwritten() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let existing = directory.0.join("yandere-1-original.jpg");
    fs::write(&existing, b"keep").unwrap();
    assert!(
        matches!(FileTransaction::start(directory.0.clone(), spec(1)).await, Err(error) if error.code == "download_exists")
    );
    assert_eq!(fs::read(&existing).unwrap(), b"keep");
    let mut task = FileTransaction::start(directory.0.clone(), spec(2))
        .await
        .unwrap();
    task.write(&body()).await.unwrap();
    let racing = directory.0.join("yandere-2-original.jpg");
    fs::write(&racing, b"other task").unwrap();
    assert_eq!(task.commit().await.unwrap_err().code, "download_exists");
    assert_eq!(fs::read(racing).unwrap(), b"other task");
    assert_eq!(directory.files(), 2);
    settled().await;
}

#[tokio::test]
async fn invalid_spec_and_directory_fail_before_creating_partial() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    for bad in 0..5 {
        let mut metadata = spec(1);
        match bad {
            0 => metadata.post_id = 0,
            1 => metadata.expected_bytes = 0,
            2 => metadata.expected_bytes = MAX_FILE_BYTES + 1,
            3 => metadata.expected_sha256 = Some("z".repeat(64)),
            _ => {
                metadata.variant = FileVariant::Jpeg;
                metadata.format = FileFormat::Png;
            }
        }
        assert!(
            matches!(FileTransaction::start(directory.0.clone(), metadata).await, Err(error) if error.code == "download_spec")
        );
    }
    fs::write(directory.0.join("not-directory"), b"keep").unwrap();
    for path in [
        directory.0.join("missing"),
        directory.0.join("not-directory"),
    ] {
        assert!(
            matches!(FileTransaction::start(path, spec(1)).await, Err(error) if error.code == "download_file")
        );
        settled().await;
    }
    assert_eq!(directory.files(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn symlink_directory_and_target_preserve_external_files() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let other = Directory::new();
    let linked = directory.0.join("linked");
    std::os::unix::fs::symlink(&other.0, &linked).unwrap();
    assert!(
        matches!(FileTransaction::start(linked, spec(1)).await, Err(error) if error.code == "download_file")
    );
    settled().await;
    let existing = other.0.join("keep.jpg");
    fs::write(&existing, b"keep").unwrap();
    std::os::unix::fs::symlink(&existing, directory.0.join("yandere-1-original.jpg")).unwrap();
    assert!(
        matches!(FileTransaction::start(directory.0.clone(), spec(1)).await, Err(error) if error.code == "download_exists")
    );
    settled().await;
    assert_eq!(fs::read(existing).unwrap(), b"keep");
    assert_eq!(other.files(), 1);
}

#[tokio::test]
async fn png_ending_split_across_chunks_and_other_site_filename_are_supported() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    let mut metadata = spec(23);
    metadata.site = Site::Konachan;
    metadata.format = FileFormat::Png;
    metadata.expected_bytes = bytes.len() as u64;
    let mut task = FileTransaction::start(directory.0.clone(), metadata)
        .await
        .unwrap();
    for byte in bytes {
        task.write(&[*byte]).await.unwrap();
    }
    let receipt = task.commit().await.unwrap();
    assert_eq!(
        Path::new(&receipt.path).file_name().unwrap(),
        "konachan-23-original.png"
    );
    assert_eq!(fs::read(receipt.path).unwrap(), bytes);
    settled().await;
}

#[test]
fn actual_write_error_aborts_before_commit_and_preserves_existing_data() {
    let directory = Directory::new();
    let temporary = directory.0.join("owned.part");
    let target = directory.0.join("keep.jpg");
    fs::write(&temporary, b"").unwrap();
    fs::write(&target, b"existing file").unwrap();
    // 用真实只读描述符触发写入错误，不修改宿主权限或消耗磁盘空间。
    let mut partial = Partial {
        path: temporary,
        file: Some(File::open(directory.0.join("owned.part")).unwrap()),
        owned: true,
    };
    let (sender, mut receiver) = mpsc::channel(QUEUE_CHUNKS);
    sender.try_send(Message::Chunk(body())).unwrap();
    sender.try_send(Message::Commit).unwrap();
    let error = stage(
        &mut partial,
        &target,
        &spec(1),
        &mut receiver,
        &AtomicBool::new(false),
        &AtomicU64::new(0),
    )
    .unwrap_err();
    assert_eq!(
        error.code,
        if cfg!(windows) {
            "download_permission"
        } else {
            "download_file"
        }
    );
    assert!(!partial.cleanup());
    assert_eq!(fs::read(target).unwrap(), b"existing file");
    assert_eq!(directory.files(), 1);
}

#[cfg(target_os = "linux")]
#[test]
fn directory_sync_failure_reports_unknown_after_preserving_complete_file() {
    let directory = Directory::new();
    let path = directory.0.join("owned.part");
    let target = directory.0.join("complete.jpg");
    let mut partial = Partial {
        file: Some(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .unwrap(),
        ),
        path,
        owned: true,
    };
    let (sender, mut receiver) = mpsc::channel(QUEUE_CHUNKS);
    sender.try_send(Message::Chunk(body())).unwrap();
    sender.try_send(Message::Commit).unwrap();
    let receipt = stage(
        &mut partial,
        &target,
        &spec(1),
        &mut receiver,
        &AtomicBool::new(false),
        &AtomicU64::new(0),
    )
    .unwrap();
    // 只读设备描述符的fsync会失败；不填满磁盘，不写设备或修改宿主配置。
    let result = finish(Ok(receipt), &mut partial, &File::open("/dev/null").unwrap());
    assert_eq!(result.unwrap_err().code, "download_commit_unknown");
    assert_eq!(fs::read(target).unwrap(), body());
    assert_eq!(directory.files(), 1);
}

#[tokio::test]
async fn full_decode_rejects_signature_only_bytes_and_wrong_dimensions_before_commit() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let mut fake = spec(1);
    fake.expected_dimensions = Some((32, 24));
    let mut file = FileTransaction::start(directory.0.clone(), fake)
        .await
        .unwrap();
    file.write(&body()).await.unwrap();
    assert_eq!(file.commit().await.unwrap_err().code, "download_integrity");
    assert_eq!(directory.files(), 0);
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
        .write_to(&mut cursor, image::ImageFormat::Jpeg)
        .unwrap();
    let body = cursor.into_inner();
    for (id, dimensions, success) in [(2, (33, 24), false), (3, (32, 24), true)] {
        let mut valid = spec(id);
        valid.variant = FileVariant::Preview;
        valid.expected_bytes = body.len() as u64;
        valid.expected_dimensions = Some(dimensions);
        let mut file = FileTransaction::start(directory.0.clone(), valid)
            .await
            .unwrap();
        file.write(&body).await.unwrap();
        let result = file.commit().await;
        assert_eq!(result.is_ok(), success);
    }
    assert!(directory.0.join("yandere-3-preview.jpg").exists());
    assert_eq!(directory.files(), 1);
}

#[tokio::test]
async fn streaming_finish_staging_verifies_md5_dimensions_and_commits_without_rehash() {
    let _gate = TEST_GATE.lock().await;
    let directory = Directory::new();
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
        .write_to(&mut cursor, image::ImageFormat::Png)
        .unwrap();
    let png = cursor.into_inner();
    let expected_md5 = format!("{:x}", md5::Md5::digest(&png));
    let expected_sha256 = format!("{:x}", Sha256::digest(&png));

    // MD5 不符时应在暂存阶段直接拒收并清理 .part，不产生目标文件。
    let bad_spec = FileSpec {
        source_filename: None,
        site: Site::Yandere,
        post_id: 10,
        variant: FileVariant::Original,
        format: FileFormat::Png,
        expected_bytes: png.len() as u64,
        expected_sha256: None,
        expected_dimensions: Some((32, 24)),
        task_id: Some(10),
    };
    let mut bad_file = FileTransaction::start(directory.0.clone(), bad_spec)
        .await
        .unwrap();
    for chunk in png.chunks(128) {
        bad_file.write(chunk).await.unwrap();
    }
    let error = bad_file
        .finish_staging(true, Some("0".repeat(32)), 16384, 64 * 1024 * 1024)
        .await
        .unwrap_err();
    assert_eq!(error.code, "download_integrity");
    assert_eq!(directory.files(), 0);

    // 正常两阶段流式暂存 -> finish_staging -> commit：返回准确摘要/尺寸并原子发布。
    let good_spec = FileSpec {
        source_filename: None,
        site: Site::Yandere,
        post_id: 11,
        variant: FileVariant::Original,
        format: FileFormat::Png,
        expected_bytes: png.len() as u64,
        expected_sha256: None,
        expected_dimensions: Some((32, 24)),
        task_id: Some(11),
    };
    let mut good_file = FileTransaction::start(directory.0.clone(), good_spec)
        .await
        .unwrap();
    for chunk in png.chunks(128) {
        good_file.write(chunk).await.unwrap();
    }
    let staged = good_file
        .finish_staging(true, Some(expected_md5), 16384, 64 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(staged.bytes, png.len() as u64);
    assert_eq!(staged.sha256, expected_sha256);
    assert_eq!((staged.width, staged.height), (32, 24));
    assert!(!directory.0.join("yandere-11-original.png").exists());
    let receipt = good_file.commit().await.unwrap();
    assert_eq!(receipt.bytes, png.len() as u64);
    assert_eq!(receipt.sha256, expected_sha256);
    assert!(!receipt.temporary_cleanup_failed);
    assert_eq!(
        fs::read(directory.0.join("yandere-11-original.png")).unwrap(),
        png
    );
    assert_eq!(directory.files(), 1);
}
