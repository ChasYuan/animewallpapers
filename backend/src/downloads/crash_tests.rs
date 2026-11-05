//! 真正子进程退出绕过Rust析构，验证文件事务与持久记录之间的恢复边界。
use super::*;
use crate::storage::Storage;
use std::sync::atomic::{AtomicU64, Ordering};
const APP: &str = "io.github.ChasYuan.animewallpaper";
static NEXT: AtomicU64 = AtomicU64::new(0);

#[tokio::test]
async fn crash_writer_child() {
    let Some(root) = std::env::var_os("ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH") else {
        return;
    };
    let root = PathBuf::from(root);
    assert_eq!(root.file_name().unwrap(), APP);
    assert_eq!(root.parent().unwrap().file_name().unwrap(), "data");
    assert!(
        root.parent()
            .unwrap()
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("animewallpaper-download-process-")
    );
    assert!(!root.join("wallpaper.sqlite3").exists());
    let mode = std::env::var("ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH_MODE").unwrap();
    assert!(matches!(
        mode.as_str(),
        "partial" | "committed" | "published"
    ));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
        .write_to(&mut cursor, image::ImageFormat::Jpeg)
        .unwrap();
    let body = cursor.into_inner();
    let hash = format!("{:x}", Sha256::digest(&body));
    fs::create_dir_all(&root).unwrap();
    let mut original = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("crash-fixture.jpg"))
        .unwrap();
    original.write_all(&body).unwrap();
    original.sync_all().unwrap();
    drop(original);
    let directory = root.join("saved-previews");
    fs::create_dir(&directory).unwrap();
    let storage = Storage::start(root.clone()).unwrap();
    let destination = directory.join("yandere-1-preview.jpg");
    let task = storage
        .create_download(Site::Yandere, 1, destination.to_str().unwrap().into())
        .await
        .unwrap();
    let task = storage
        .prepare_download(task, body.len() as u64, hash.clone(), 32, 24)
        .await
        .unwrap();
    let mut file = FileTransaction::start(
        directory,
        FileSpec {
            source_filename: None,
            site: Site::Yandere,
            post_id: 1,
            variant: FileVariant::Preview,
            format: FileFormat::Jpeg,
            expected_bytes: body.len() as u64,
            expected_sha256: Some(hash.clone()),
            expected_dimensions: Some((32, 24)),
            task_id: Some(task.task_id),
        },
    )
    .await
    .unwrap();
    let written = if mode == "partial" {
        body.len() / 2
    } else {
        body.len()
    };
    file.write(&body[..written]).await.unwrap();
    if mode != "partial" {
        file.commit().await.unwrap();
    } else {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while file.written_counter().load(Ordering::Acquire) != written as u64 {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        // 保持事务活着；退出时不调用Drop，留下真实部分文件。
        std::mem::forget(file);
    }
    assert_eq!(
        storage.download_task(task.task_id).await.unwrap().state,
        "transferring"
    );
    eprintln!(
        "DOWNLOAD_CRASH_FIXTURE {}",
        serde_json::json!({"mode":mode,"taskId":task.task_id,"expectedBytes":body.len(),"writtenBytes":written,"sha256":hash})
    );
    std::process::exit(0);
}

pub(super) fn exit_after_publication(target: &Path, spec: &FileSpec, bytes: u64, hash: &str) {
    if std::env::var("ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH_MODE").as_deref() != Ok("published")
        || !target
            .ancestors()
            .nth(4)
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("animewallpaper-download-process-"))
    {
        return;
    }
    eprintln!(
        "DOWNLOAD_CRASH_FIXTURE {}",
        serde_json::json!({"mode":"published","taskId":spec.task_id,"expectedBytes":spec.expected_bytes,"writtenBytes":bytes,"sha256":hash})
    );
    std::process::exit(86);
}
struct Fixture(PathBuf);
impl Fixture {
    fn create(mode: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "animewallpaper-download-process-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let data = root.join("data").join(APP);
        fs::create_dir_all(&data).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "downloads::crash_tests::crash_writer_child",
                "--nocapture",
            ])
            .env("ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH", &data)
            .env("ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH_MODE", mode)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(if mode == "published" { 86 } else { 0 })
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("DOWNLOAD_CRASH_FIXTURE"));
        Self(root)
    }
    fn data(&self) -> PathBuf {
        self.0.join("data").join(APP)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn real_process_exit_with_partial_bytes_pauses_and_verifies_missing_without_touching_other_tasks()
 {
    let f = Fixture::create("partial");
    let data = f.data();
    let directory = data.join("saved-previews");
    let body = fs::read(data.join("crash-fixture.jpg")).unwrap();
    let partial = directory.join(".download-task-1.part");
    assert_eq!(fs::read(&partial).unwrap(), body[..body.len() / 2]);
    assert!(!directory.join("yandere-1-preview.jpg").exists());
    let foreign = directory.join(".download-task-999.part");
    fs::write(&foreign, b"other-task-preserve").unwrap();
    let storage = Storage::start(data).unwrap();
    let manager = manager::Downloads::new(storage.clone(), directory);
    let task = manager.page(None).await.unwrap().items.remove(0);
    assert_eq!(task.state, "paused");
    assert_eq!(task.error_code.as_deref(), Some("interrupted"));
    let result = manager.verify(task.task_id).await.unwrap();
    assert_eq!(result.state, "paused");
    assert_eq!(result.error_code.as_deref(), Some("file_missing"));
    assert!(!result.needs_verification);
    assert!(!partial.exists());
    assert_eq!(fs::read(foreign).unwrap(), b"other-task-preserve");
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        1
    );
}

#[tokio::test]
async fn real_process_exit_after_file_commit_is_confirmed_once_without_duplicate_task_or_overwrite()
{
    let f = Fixture::create("committed");
    let data = f.data();
    let directory = data.join("saved-previews");
    let target = directory.join("yandere-1-preview.jpg");
    let original = fs::read(&target).unwrap();
    assert_eq!(original, fs::read(data.join("crash-fixture.jpg")).unwrap());
    let storage = Storage::start(data).unwrap();
    let manager = manager::Downloads::new(storage.clone(), directory);
    let task = manager.page(None).await.unwrap().items.remove(0);
    assert_eq!(task.state, "paused");
    assert!(task.needs_verification);
    for _ in 0..2 {
        let verified = manager.verify(task.task_id).await.unwrap();
        assert_eq!(verified.state, "completed");
        assert!(!verified.needs_verification);
    }
    assert_eq!(fs::read(target).unwrap(), original);
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        1
    );
}

#[cfg(unix)]
#[tokio::test]
async fn real_process_exit_between_publication_and_cleanup_keeps_final_and_only_removes_own_alias()
{
    use std::os::unix::fs::MetadataExt;
    let f = Fixture::create("published");
    let data = f.data();
    let directory = data.join("saved-previews");
    let target = directory.join("yandere-1-preview.jpg");
    let partial = directory.join(".download-task-1.part");
    let original = fs::read(&target).unwrap();
    assert_eq!(
        fs::metadata(&target).unwrap().ino(),
        fs::metadata(&partial).unwrap().ino()
    );
    assert_eq!(fs::metadata(&target).unwrap().nlink(), 2);
    let foreign = directory.join(".download-task-999.part");
    fs::write(&foreign, b"other-task-preserve").unwrap();
    let storage = Storage::start(data).unwrap();
    let manager = manager::Downloads::new(storage.clone(), directory);
    let verified = manager.verify(1).await.unwrap();
    assert_eq!(verified.state, "completed");
    assert!(!verified.needs_verification);
    assert!(!partial.exists());
    assert_eq!(fs::metadata(&target).unwrap().nlink(), 1);
    assert_eq!(fs::read(target).unwrap(), original);
    assert_eq!(fs::read(foreign).unwrap(), b"other-task-preserve");
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        1
    );
}
