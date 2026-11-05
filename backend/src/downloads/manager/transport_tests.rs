//! 专项回环HTTP故障：实际接收前缀，不注入下载错误或绕过持久协调器。
use super::*;
use crate::{
    core::{
        Rating, SearchSpec, Site,
        image::{ImageVariant, VariantKind},
    },
    providers::sample::Sample,
};
use std::{
    io::Write,
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
enum Fault {
    Disconnect,
    Timeout,
    Cancel,
    Shutdown,
}
struct Server {
    url: reqwest::Url,
    requests: Arc<AtomicUsize>,
    release: mpsc::SyncSender<()>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn new(body: Vec<u8>) -> Self {
        Self::with_completion(body, false)
    }
    fn with_completion(body: Vec<u8>, complete_first: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = reqwest::Url::parse(&format!("http://{}/body", listener.local_addr().unwrap()))
            .unwrap();
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (release, ready) = mpsc::sync_channel(1);
        let (count, stopped) = (requests.clone(), stop.clone());
        let worker = thread::spawn(move || {
            for index in 0..2 {
                let deadline = Instant::now() + Duration::from_secs(6);
                let mut stream = loop {
                    if stopped.load(Ordering::Acquire) {
                        return;
                    }
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < deadline, "test HTTP accept timeout");
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("test HTTP accept: {error}"),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.windows(4).any(|part| part == b"\r\n\r\n") {
                    let mut chunk = [0; 1024];
                    let read = stream.read(&mut chunk).unwrap();
                    assert!(read > 0 && request.len() + read <= 8192);
                    request.extend_from_slice(&chunk[..read]);
                }
                let headers = String::from_utf8(request).unwrap().to_ascii_lowercase();
                assert!(headers.starts_with("get /body http/1.1\r\n"));
                assert!(!headers.contains("authorization:") && !headers.contains("cookie:"));
                count.fetch_add(1, Ordering::AcqRel);
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                if index == 0 {
                    stream.write_all(&body[..body.len() / 2]).unwrap();
                    stream.flush().unwrap();
                    // 第一个响应始终等测试观察到真实前缀，再决定断流／等待超时／取消。
                    if ready.recv_timeout(Duration::from_secs(4)).is_err() {
                        return;
                    }
                    if complete_first {
                        let _ = stream.write_all(&body[body.len() / 2..]);
                        let _ = stream.flush();
                        return;
                    }
                } else {
                    stream.write_all(&body).unwrap();
                    stream.flush().unwrap();
                }
            }
        });
        Self {
            url,
            requests,
            release,
            stop,
            worker: Some(worker),
        }
    }
    fn close_first(&self) {
        self.release.send(()).unwrap();
    }
}

#[tokio::test]
#[ignore = "预览保存与查看生命周期隔离需临时回环监听"]
async fn preview_save_survives_viewer_release_and_new_list_generation() {
    preview_owner_case(false, false).await;
    preview_owner_case(true, false).await;
    preview_owner_case(false, true).await;
}

async fn preview_owner_case(cancel: bool, clear_cache: bool) {
    let temporary = Temporary::new();
    let body = generated_body();
    let server = Server::with_completion(body.clone(), true);
    let storage = Storage::start(temporary.0.join("data")).unwrap();
    let directory = temporary.0.join("saved-previews");
    fs::create_dir(&directory).unwrap();
    let manager = Arc::new(Downloads::new(storage.clone(), directory));
    let resources = resources_for(3);
    let mut parsed = crate::providers::parse_list(
        include_bytes!("../../../fixtures/yandere-safe.json"),
        &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
    )
    .unwrap()
    .remove(0);
    parsed.preview_url = server.url.clone();
    let preview = parsed
        .post
        .image_variants
        .iter_mut()
        .find(|item| item.kind == VariantKind::Preview)
        .unwrap();
    preview.width = Some(32);
    preview.height = Some(24);
    let post = resources.register_lookup(1, 0, parsed, false).unwrap();
    let task = manager
        .start(resources.clone(), post.preview_token.clone())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while server.requests.load(Ordering::Acquire) != 1 {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    resources.release_saved_post(&post.preview_token).unwrap();
    if clear_cache {
        resources.clear_preview_cache().await.unwrap();
    } else {
        resources.begin(2).unwrap();
    }
    if cancel {
        manager.cancel(task.task_id).await.unwrap();
    }
    server.close_first();
    let completed = idle(&manager, &storage, task.task_id).await;
    if cancel {
        assert_eq!(completed.state, "paused");
        assert_eq!(completed.error_code.as_deref(), Some("cancelled"));
        assert!(!std::path::Path::new(&completed.destination).exists());
    } else {
        assert_eq!(completed.state, "completed");
        assert!(!completed.needs_verification);
        assert_eq!(fs::read(&completed.destination).unwrap(), body);
    }
    assert_eq!(server.requests.load(Ordering::Acquire), 1);
    slots_released(&resources);
    assert_eq!(resources.preview_read_stats().memory_cache_entries, Some(0));
    eprintln!(
        "DOWNLOAD_PREVIEW_OWNERSHIP_PROOF {}",
        serde_json::json!({"passed":true,"bytes":body.len(),"requests":1,"viewerReleased":true,"listGenerationChanged":!clear_cache,"cacheCleared":clear_cache,"explicitCancel":cancel,"taskCompleted":!cancel,"oldGenerationCacheNotRefilled":true})
    );
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.release.try_send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
struct Temporary(PathBuf);
impl Temporary {
    fn new() -> Self {
        static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-download-transport-{}-{stamp}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
async fn idle(manager: &Downloads, storage: &Storage, id: i64) -> DownloadTask {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if !manager
                .activity()
                .iter()
                .any(|activity| activity.task_id == id)
            {
                let task = storage.download_task(id).await.unwrap();
                if task.state != "transferring" {
                    return task;
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("download failed to settle")
}
fn slots_released(resources: &Resources) {
    let stats = resources.preview_read_stats();
    assert_eq!(stats.network_active, Some(0));
    assert_eq!(stats.network_waiting, Some(0));
}
fn generated_body() -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
        .write_to(&mut cursor, image::ImageFormat::Jpeg)
        .unwrap();
    cursor.into_inner()
}
fn resources_for(timeout_seconds: u64) -> Arc<Resources> {
    let mut resources = Resources::new().unwrap();
    resources.client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(timeout_seconds))
        .build()
        .unwrap();
    resources.begin(1).unwrap();
    Arc::new(resources)
}
fn register_sample(
    resources: &Resources,
    parsed: crate::providers::ParsedPost,
    server: &Server,
    bytes: usize,
) -> crate::core::Post {
    let post = resources.register_lookup(1, 0, parsed, false).unwrap();
    let raw = format!(
        "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%20{}%20sample%20test.jpg",
        post.post_id
    );
    let metadata = ImageVariant {
        kind: VariantKind::Sample,
        width: Some(32),
        height: Some(24),
        size_bytes: Some(bytes as u64),
        format: Some("jpg".into()),
        download_available: true,
    };
    let sample = Sample::from_metadata(Site::Yandere, post.post_id, Some(&raw), &metadata)
        .unwrap()
        .loopback_for_transport_test(server.url.clone());
    resources.replace_image_for_test(
        post.preview_token.clone(),
        crate::resources::ViewerVariant::Sample,
        sample,
    );
    post
}

async fn case(fault: Fault, preview: bool) {
    let temporary = Temporary::new();
    let body = generated_body();
    let server = Server::new(body.clone());
    let storage = Storage::start(temporary.0.join("data")).unwrap();
    let directory = temporary.0.join("saved-previews");
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("sentinel.keep"), b"preserve").unwrap();
    let manager = Arc::new(Downloads::new(storage.clone(), directory.clone()));
    let resources = resources_for(1);
    let mut parsed = crate::providers::parse_list(
        include_bytes!("../../../fixtures/yandere-safe.json"),
        &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
    )
    .unwrap()
    .remove(0);
    let post = if preview {
        parsed.preview_url = server.url.clone();
        let variant = parsed
            .post
            .image_variants
            .iter_mut()
            .find(|item| item.kind == VariantKind::Preview)
            .unwrap();
        variant.width = Some(32);
        variant.height = Some(24);
        resources.register_lookup(1, 0, parsed, false).unwrap()
    } else {
        register_sample(&resources, parsed, &server, body.len())
    };
    let task = if preview {
        manager
            .start(resources.clone(), post.preview_token.clone())
            .await
            .unwrap()
    } else {
        manager
            .start_sample(resources.clone(), post.preview_token.clone())
            .await
            .unwrap()
    };
    let observed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(activity) = manager.activity().into_iter().find(|activity| {
                activity.task_id == task.task_id
                    && (activity.received_bytes > 0
                        || preview && server.requests.load(Ordering::Acquire) == 1)
            }) {
                return activity;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("no actual HTTP prefix observed");
    assert_eq!(observed.phase, super::progress::DownloadPhase::Reading);
    assert_eq!(
        observed.received_bytes as usize,
        if preview { 0 } else { body.len() / 2 }
    );
    if !preview {
        assert_eq!(observed.total_bytes, Some(body.len() as u64));
    }
    assert_eq!(observed.written_bytes, 0);
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    match fault {
        Fault::Disconnect => server.close_first(),
        Fault::Cancel => manager.cancel(task.task_id).await.unwrap(),
        Fault::Shutdown => tokio::time::timeout(Duration::from_secs(2), manager.shutdown())
            .await
            .unwrap(),
        Fault::Timeout => (),
    }
    let failed = idle(&manager, &storage, task.task_id).await;
    if !matches!(fault, Fault::Disconnect) {
        server.close_first();
    }
    assert_eq!(failed.state, "paused");
    assert_eq!(
        failed.error_code.as_deref(),
        Some(if matches!(fault, Fault::Cancel | Fault::Shutdown) {
            "cancelled"
        } else {
            "network"
        })
    );
    assert_eq!(
        (
            failed.expected_bytes,
            failed.committed_bytes,
            failed.sha256.as_ref()
        ),
        (0, 0, None)
    );
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    slots_released(&resources);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        server.requests.load(Ordering::Acquire),
        1,
        "must not automatically replay"
    );
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        1
    );
    let missing = manager.verify(task.task_id).await.unwrap();
    assert_eq!(missing.error_code.as_deref(), Some("file_missing"));
    assert!(!missing.needs_verification);
    if matches!(fault, Fault::Shutdown) {
        assert_eq!(
            manager
                .start_sample(resources.clone(), post.preview_token.clone())
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(server.requests.load(Ordering::Acquire), 1);
        return;
    }
    let retry = manager
        .retry(resources.clone(), task.task_id, post.preview_token.clone())
        .await
        .unwrap();
    assert!(retry.task_id > task.task_id);
    assert_eq!(retry.destination, task.destination);
    let completed = idle(&manager, &storage, retry.task_id).await;
    assert!(resources.trusted_post(&post.preview_token).is_err());
    assert_eq!(completed.state, "completed");
    assert!(!completed.needs_verification);
    assert_eq!(completed.committed_bytes, body.len() as u64);
    assert_eq!(fs::read(&completed.destination).unwrap(), body);
    assert_eq!(
        completed.sha256.as_deref(),
        Some(format!("{:x}", Sha256::digest(&body)).as_str())
    );
    assert_eq!(server.requests.load(Ordering::Acquire), 2);
    assert_eq!(
        storage.download_task(task.task_id).await.unwrap().state,
        "paused"
    );
    assert!(
        manager
            .retry(resources.clone(), task.task_id, post.preview_token)
            .await
            .is_err()
    );
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        2
    );
    slots_released(&resources);
    drop(manager);
    drop(storage);
    let reopened = Storage::start(temporary.0.join("data")).unwrap();
    let recovered = Arc::new(Downloads::new(reopened.clone(), directory.clone()));
    recovered.start_recovery();
    tokio::time::timeout(Duration::from_secs(3), async {
        while recovered.recovery_status().running {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("restart verification failed to settle");
    assert!(!recovered.recovery_status().incomplete);
    let checked = reopened.download_task(retry.task_id).await.unwrap();
    assert_eq!(checked.state, "completed");
    assert!(!checked.needs_verification);
    assert_eq!(fs::read(&checked.destination).unwrap(), body);
    assert_eq!(
        fs::read(directory.join("sentinel.keep")).unwrap(),
        b"preserve"
    );
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
    assert_eq!(server.requests.load(Ordering::Acquire), 2);
    eprintln!(
        "DOWNLOAD_TRANSPORT_PROOF {}",
        serde_json::json!({"case":format!("{fault:?}"),"variant":if preview {"preview"} else {"sample"},"passed":true,"prefixBytes":observed.received_bytes,"expectedBytes":body.len(),"requests":2,"oldTaskId":task.task_id,"newTaskId":retry.task_id,"sourceFailure":failed.error_code,"networkReleased":true,"lookupReleased":true,"noPrematureFile":true,"restartVerified":true,"sentinelPreserved":true})
    );
}

#[tokio::test]
#[ignore = "退出中的传输取消需临时回环监听，普通离线组不申请网络权限"]
async fn shutdown_cancels_partial_body_and_rejects_late_submissions_without_replay() {
    case(Fault::Shutdown, false).await;
}

#[tokio::test]
#[ignore = "专项协调器传输故障需临时回环监听，普通离线组不申请网络权限"]
async fn actual_body_disconnect_timeout_cancel_and_explicit_retry_preserve_old_records() {
    eprintln!("ANIMEWALLPAPER_DOWNLOAD_TRANSPORT_TEST_V1");
    for fault in [Fault::Disconnect, Fault::Timeout, Fault::Cancel] {
        case(fault, false).await;
    }
    case(Fault::Disconnect, true).await;
}

#[tokio::test]
#[ignore = "专项排队取消需临时回环监听，普通离线组不申请网络权限"]
async fn queued_sample_cancel_never_sends_request_and_capacity_is_reusable() {
    eprintln!("ANIMEWALLPAPER_DOWNLOAD_QUEUE_TEST_V1");
    let temporary = Temporary::new();
    let body = generated_body();
    let server = Server::new(body.clone());
    let storage = Storage::start(temporary.0.join("data")).unwrap();
    let directory = temporary.0.join("saved-previews");
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("sentinel.keep"), b"preserve").unwrap();
    let manager = Arc::new(Downloads::new(storage.clone(), directory.clone()));
    let resources = resources_for(3);
    let parsed = || {
        crate::providers::parse_list(
            include_bytes!("../../../fixtures/yandere-safe.json"),
            &SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3),
        )
        .unwrap()
    };
    let mut posts = parsed().into_iter();
    let first = register_sample(&resources, posts.next().unwrap(), &server, body.len());
    let running = manager
        .start_sample(resources.clone(), first.preview_token)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while !manager.activity().iter().any(|activity| {
            activity.task_id == running.task_id
                && activity.received_bytes == (body.len() / 2) as u64
        }) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("first response prefix not observed");
    let second = register_sample(&resources, posts.next().unwrap(), &server, body.len());
    let queued = manager
        .start_sample(resources.clone(), second.preview_token)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while resources.preview_read_stats().network_waiting != Some(1) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("second task did not wait behind prefetch slot");
    let waiting = manager
        .activity()
        .into_iter()
        .find(|activity| activity.task_id == queued.task_id)
        .unwrap();
    assert_eq!(waiting.phase, super::progress::DownloadPhase::Waiting);
    assert_eq!((waiting.received_bytes, waiting.written_bytes), (0, 0));
    let third = register_sample(&resources, posts.next().unwrap(), &server, body.len());
    assert_eq!(
        manager
            .start_sample(resources.clone(), third.preview_token)
            .await
            .unwrap_err()
            .code,
        "download_busy"
    );
    assert_eq!(manager.activity().len(), 2);
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        2
    );
    assert_eq!(server.requests.load(Ordering::Acquire), 1);
    manager.cancel(queued.task_id).await.unwrap();
    let stopped = idle(&manager, &storage, queued.task_id).await;
    assert_eq!(stopped.error_code.as_deref(), Some("cancelled"));
    assert_eq!(manager.activity().len(), 1);
    assert_eq!(resources.preview_read_stats().network_waiting, Some(0));
    assert_eq!(resources.preview_read_stats().network_active, Some(1));
    assert_eq!(server.requests.load(Ordering::Acquire), 1);
    manager.cancel(running.task_id).await.unwrap();
    assert_eq!(
        idle(&manager, &storage, running.task_id)
            .await
            .error_code
            .as_deref(),
        Some("cancelled")
    );
    server.close_first();
    assert!(manager.activity().is_empty());
    slots_released(&resources);
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    let second = register_sample(&resources, parsed().remove(1), &server, body.len());
    let retried = manager
        .retry(resources.clone(), queued.task_id, second.preview_token)
        .await
        .unwrap();
    assert_eq!(retried.task_id, 3);
    let complete = idle(&manager, &storage, retried.task_id).await;
    assert_eq!(complete.state, "completed");
    assert_eq!(fs::read(&complete.destination).unwrap(), body);
    assert_eq!(server.requests.load(Ordering::Acquire), 2);
    assert_eq!(
        storage.download_page(None, 24).await.unwrap().items.len(),
        3
    );
    slots_released(&resources);
    assert_eq!(
        fs::read(directory.join("sentinel.keep")).unwrap(),
        b"preserve"
    );
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
    eprintln!(
        "DOWNLOAD_TRANSPORT_PROOF {}",
        serde_json::json!({"case":"QueuedCancel","passed":true,"prefixBytes":body.len()/2,"expectedBytes":body.len(),"requests":2,"maxActive":2,"thirdRejected":true,"queuedRequestNotSent":true,"queuedSlotReleased":true,"oldTaskId":queued.task_id,"newTaskId":retried.task_id,"networkReleased":true,"noPrematureFile":true,"sentinelPreserved":true})
    );
}
