use super::*;
use crate::resources::ViewerVariant;
use std::{fs, net::TcpListener, time::Duration};

pub(super) fn worker(root: &std::path::Path) -> Worker {
    let storage = Storage::start(root.to_owned()).unwrap();
    let (events, _) = std::sync::mpsc::sync_channel(8);
    let mut resources = Resources::new().unwrap();
    resources.client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    resources.begin(1).unwrap();
    Worker {
        bootstrap: root.to_owned(),
        selection: None,
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        _profile_guard: None,
        webpages: webpages::Webpages::new(false, events),
        accounts: crate::providers::account_read::AccountReader::new(storage.clone()),
        identity_checks: crate::providers::identity::IdentityChecks::new().unwrap(),
        persistence: crate::login_persistence::LoginPersistence::electron(root.to_owned()),
        directory: root.to_owned(),
        export_directory: crate::favorite_export::FavoriteExportDirectory::default(),
        imports: favorites::Imports::default(),
        downloads: Arc::new(crate::downloads::manager::Downloads::new(
            storage.clone(),
            root.join("saved-previews"),
        )),
        storage,
        resources: Arc::new(resources),
        streams: Mutex::new(Streams {
            next: 0,
            entries: HashMap::new(),
        }),
    }
}
async fn call(worker: &Worker, command: &str, args: Value) -> Result<Value, AppError> {
    let request = if args.as_object().is_some_and(serde_json::Map::is_empty) {
        json!({"command":command})
    } else {
        json!({"command":command,"args":args})
    };
    let (value, body) = worker
        .dispatch(serde_json::from_value(request).unwrap())
        .await?;
    assert!(body.is_empty());
    Ok(value)
}
async fn settled(worker: &Worker, id: i64) -> crate::storage::download_tasks::DownloadTask {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let task = worker.storage.download_task(id).await.unwrap();
            if task.state != "transferring"
                && !worker
                    .downloads
                    .activity()
                    .iter()
                    .any(|item| item.task_id == id)
            {
                return task;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
// 只替换已校验媒体的传输目标；业务解析、下载协调、文件校验与提交仍走生产实现。
fn serve(body: Vec<u8>) -> (reqwest::Url, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url =
        reqwest::Url::parse(&format!("http://{}/body", listener.local_addr().unwrap())).unwrap();
    let thread = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(start.elapsed() < Duration::from_secs(5));
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut headers = Vec::new();
        while !headers.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            headers.push(byte[0]);
            assert!(headers.len() < 8192);
        }
        let headers = String::from_utf8(headers).unwrap().to_lowercase();
        assert!(headers.starts_with("get /body http/1.1\r\n"));
        assert!(!headers.contains("cookie:") && !headers.contains("authorization:"));
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        stream.write_all(&body).unwrap();
    });
    (url, thread)
}
fn register(worker: &Worker, site: Site, body: &[u8]) -> Post {
    use md5::Digest;
    let hash = format!("{:x}", md5::Md5::digest(body));
    let mut rows: Value =
        serde_json::from_slice(include_bytes!("../../fixtures/yandere-variants.json")).unwrap();
    let row = &mut rows[0];
    for field in [
        "width",
        "sample_width",
        "jpeg_width",
        "actual_preview_width",
    ] {
        row[field] = json!(32);
    }
    for field in [
        "height",
        "sample_height",
        "jpeg_height",
        "actual_preview_height",
    ] {
        row[field] = json!(24);
    }
    for field in ["file_size", "sample_file_size", "jpeg_file_size"] {
        row[field] = json!(body.len());
    }
    row["file_ext"] = json!("jpg");
    row["md5"] = json!(hash);
    for (field, route) in [
        ("sample_url", "sample"),
        ("jpeg_url", "jpeg"),
        ("file_url", "image"),
    ] {
        row[field] = json!(match site {
            Site::Yandere => format!(
                "https://files.yande.re/{route}/{hash}/yande.re%201270237%20{}fixture.jpg",
                if route == "sample" { "sample%20" } else { "" }
            ),
            Site::Konachan => format!(
                "https://konachan.com/{route}/{hash}/Konachan.com%20-%201270237%20fixture.jpg"
            ),
        });
    }
    if site == Site::Konachan {
        row["preview_url"] =
            json!("https://konachan.com/data/preview/aa/bb/aabb0000000000000000000000000000.jpg");
    }
    let body = serde_json::to_vec(&json!({"posts":[row],"tags":{}})).unwrap();
    let parse = if site == Site::Konachan {
        crate::providers::lookup::parse_session_api
    } else {
        crate::providers::lookup::parse_api
    };
    let parsed = parse(
        &body,
        crate::storage::FavoriteKey {
            site,
            post_id: 1270237,
        },
        Rating::All,
    )
    .unwrap();
    worker
        .resources
        .register_list(
            &SearchSpec::new(site, Rating::All, 1, 1),
            1,
            1,
            Mode::Live,
            crate::providers::ProviderPage {
                posts: vec![parsed],
                connection: ConnectionPath::Webpage,
                fallback_reason: None,
                has_next: Some(false),
            },
        )
        .unwrap()
        .posts
        .remove(0)
}

async fn preview_case(worker: &Worker, post: &Post, body: &[u8]) -> String {
    let token = &post.preview_token;
    worker
        .resources
        .prime_preview_fixture(token, body.to_vec())
        .await
        .unwrap();
    let destination = worker.directory.join("saved-previews").join(
        crate::downloads::source_filename(
            worker
                .resources
                .download_preview(token)
                .unwrap()
                .source_url()
                .unwrap(),
            crate::core::image::FileFormat::Jpeg,
        )
        .unwrap(),
    );
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, b"existing-user-file").unwrap();
    let task = call(worker, "save_post_preview", json!({"token":token}))
        .await
        .unwrap();
    let task = settled(worker, task["taskId"].as_i64().unwrap()).await;
    assert_ne!(task.state, "completed");
    assert_eq!(fs::read(&destination).unwrap(), b"existing-user-file");
    fs::remove_file(&destination).unwrap();
    let verified = call(worker, "verify_download", json!({"taskId":task.task_id}))
        .await
        .unwrap();
    assert_eq!(verified["errorCode"], "file_missing");
    let retry = call(
        worker,
        "retry_download",
        json!({"taskId":task.task_id,"token":token}),
    )
    .await
    .unwrap();
    let retry = settled(worker, retry["taskId"].as_i64().unwrap()).await;
    assert_eq!(retry.state, "completed", "error={:?}", retry.error_code);
    assert_eq!(fs::read(&destination).unwrap(), body);
    retry.destination
}

#[tokio::test]
async fn both_site_download_media_requires_matching_site_and_post_identity() {
    let root = std::env::temp_dir().join(format!(
        "desktop-download-authority-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let worker = worker(&root);
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        let token = &post.preview_token;
        let trusted = |kind| match kind {
            ViewerVariant::Sample => worker.resources.trusted_sample(token),
            ViewerVariant::Jpeg => worker.resources.trusted_jpeg(token),
            ViewerVariant::Original => worker.resources.trusted_original(token),
        };
        for kind in [
            ViewerVariant::Sample,
            ViewerVariant::Jpeg,
            ViewerVariant::Original,
        ] {
            let sample = trusted(kind).unwrap();
            assert_eq!(sample.site, site);
            assert_eq!(sample.post_id, post.post_id);
            let mut foreign = sample.clone();
            foreign.site = if site == Site::Yandere {
                Site::Konachan
            } else {
                Site::Yandere
            };
            worker
                .resources
                .replace_image_for_test(token.clone(), kind, foreign);
            assert!(trusted(kind).is_err());
            let mut wrong_id = sample.clone();
            wrong_id.post_id += 1;
            worker
                .resources
                .replace_image_for_test(token.clone(), kind, wrong_id);
            assert!(trusted(kind).is_err());
            worker
                .resources
                .replace_image_for_test(token.clone(), kind, sample);
        }
    }
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
async fn concurrent_same_id_downloads_keep_two_site_scopes_in_shared_slots() {
    let _gate = crate::downloads::TEST_GATE.lock().await;
    let root = std::env::temp_dir().join(format!(
        "desktop-download-sites-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let worker = worker(&root);
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    let y = register(&worker, Site::Yandere, &body);
    let k = register(&worker, Site::Konachan, &body);
    call(&worker, "use_default_download_directory", json!({}))
        .await
        .unwrap();
    for post in [&y, &k] {
        worker
            .resources
            .prime_preview_fixture(&post.preview_token, body.clone())
            .await
            .unwrap();
    }
    let (y, k) = tokio::join!(
        call(
            &worker,
            "save_post_preview",
            json!({"token":y.preview_token})
        ),
        call(
            &worker,
            "save_post_preview",
            json!({"token":k.preview_token})
        ),
    );
    let y = settled(&worker, y.unwrap()["taskId"].as_i64().unwrap()).await;
    let k = settled(&worker, k.unwrap()["taskId"].as_i64().unwrap()).await;
    assert_eq!(y.state, "completed", "error={:?}", y.error_code);
    assert_eq!(k.state, "completed", "error={:?}", k.error_code);
    assert_ne!(y.task_id, k.task_id);
    assert_ne!(y.destination, k.destination);
    assert_eq!(y.site, Site::Yandere);
    assert_eq!(k.site, Site::Konachan);
    assert_eq!(y.post_id, k.post_id);
    for task in [y, k] {
        assert_eq!(fs::read(task.destination).unwrap(), body);
    }
    worker.downloads.shutdown().await;
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
async fn cached_previews_reuse_download_commands_without_overwrite_and_reject_after_shutdown() {
    let _gate = crate::downloads::TEST_GATE.lock().await;
    let root = std::env::temp_dir().join(format!(
        "desktop-preview-download-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let worker = worker(&root);
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    call(&worker, "use_default_download_directory", json!({}))
        .await
        .unwrap();
    let mut files = Vec::new();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        files.push(preview_case(&worker, &post, &body).await);
    }
    // 快照只从下载管理器已授权的目录取文件；恢复演练不触碰原下载。
    let mut snapshot = call(&worker, "create_database_snapshot", json!({}))
        .await
        .unwrap();
    snapshot.as_object_mut().unwrap().remove("path");
    snapshot.as_object_mut().unwrap().remove("summary");
    let args = json!({"expected":snapshot});
    let backup = call(&worker, "create_snapshot_preview_backup", args.clone())
        .await
        .unwrap();
    assert_eq!(backup["includedCount"], 2);
    // 每站还保留一次“同名文件冲突”的失败任务，不能把它们算作已备份。
    assert_eq!(backup["omittedCount"], 2);
    let restore = call(&worker, "rehearse_snapshot_preview_backup", args.clone())
        .await
        .unwrap();
    assert_eq!(restore["restoredCount"], 2);
    assert_eq!(restore["temporaryCopyRemoved"], true);
    let profile = call(&worker, "create_recovery_profile", args)
        .await
        .unwrap();
    assert_eq!(profile["restoredCount"], 2);
    assert_eq!(profile["sessionsRevoked"], true);
    let review = call(&worker, "review_download_history", json!({"before":null}))
        .await
        .unwrap();
    assert_eq!(
        call(
            &worker,
            "clear_download_history",
            json!({"reviewId":review["reviewId"]})
        )
        .await
        .unwrap(),
        2
    );
    for file in files {
        assert_eq!(fs::read(file).unwrap(), body);
    }
    let post = register(&worker, Site::Yandere, &body);
    worker.downloads.shutdown().await;
    assert_eq!(
        call(
            &worker,
            "save_post_preview",
            json!({"token":post.preview_token})
        )
        .await
        .unwrap_err()
        .code,
        "cancelled"
    );
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
async fn open_commands_recheck_both_site_files_before_system_launch() {
    let _gate = crate::downloads::TEST_GATE.lock().await;
    let root = std::env::temp_dir().join(format!(
        "desktop-open-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let worker = worker(&root);
    call(&worker, "use_default_download_directory", json!({}))
        .await
        .unwrap();
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        let path = preview_case(&worker, &post, &body).await;
        let task = worker.downloads.page(None).await.unwrap().items[0].clone();
        assert_eq!(task.site, site);
        // 同长度损坏也必须重新核验；失败不调用外部程序，不删除文件。
        fs::write(&path, vec![0; body.len()]).unwrap();
        assert_eq!(
            call(
                &worker,
                "open_download_file",
                json!({"taskId":task.task_id})
            )
            .await
            .unwrap_err()
            .code,
            "download_integrity"
        );
        assert!(std::path::Path::new(&path).exists());
        fs::remove_file(&path).unwrap();
        assert_eq!(
            call(
                &worker,
                "open_download_file",
                json!({"taskId":task.task_id})
            )
            .await
            .unwrap_err()
            .code,
            "download_open_denied"
        );
    }
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
#[ignore = "媒体传输需临时回环监听；与现有专项组一致，普通离线组不申请网络权限"]
async fn both_site_loopback_download_commands_reuse_media_validation_submission_retry_and_history()
{
    let root = std::env::temp_dir().join(format!(
        "desktop-download-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let worker = worker(&root);
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    let mut files = Vec::new();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        let token = &post.preview_token;
        if site == Site::Yandere {
            assert_eq!(
                call(&worker, "save_post_preview", json!({"token":token}))
                    .await
                    .unwrap_err()
                    .code,
                "download_directory_cancelled"
            );
            assert!(worker.downloads.page(None).await.unwrap().items.is_empty());
            call(&worker, "use_default_download_directory", json!({}))
                .await
                .unwrap();
        }
        for (kind, command) in [
            (ViewerVariant::Sample, "save_post_sample"),
            (ViewerVariant::Jpeg, "save_post_jpeg"),
            (ViewerVariant::Original, "save_post_original"),
        ] {
            let sample = match kind {
                ViewerVariant::Sample => worker.resources.trusted_sample(token),
                ViewerVariant::Jpeg => worker.resources.trusted_jpeg(token),
                ViewerVariant::Original => worker.resources.trusted_original(token),
            }
            .unwrap();
            // 同ID跨站媒体不能借用另一站许可。
            let mut foreign = sample.clone();
            foreign.site = if site == Site::Yandere {
                Site::Konachan
            } else {
                Site::Yandere
            };
            worker
                .resources
                .replace_image_for_test(token.clone(), kind, foreign);
            assert!(
                call(&worker, command, json!({"token":token}))
                    .await
                    .is_err()
            );
            let (url, server) = serve(body.clone());
            worker.resources.replace_image_for_test(
                token.clone(),
                kind,
                sample.loopback_for_transport_test(url),
            );
            let task = call(&worker, command, json!({"token":token}))
                .await
                .unwrap();
            let task = settled(&worker, task["taskId"].as_i64().unwrap()).await;
            server.join().unwrap();
            assert_eq!(task.state, "completed", "{task:?}");
            assert_eq!(task.site, site);
            assert_eq!(fs::read(&task.destination).unwrap(), body);
            files.push(task.destination);
        }
        files.push(preview_case(&worker, &post, &body).await);
    }
    let review = call(&worker, "review_download_history", json!({"before":null}))
        .await
        .unwrap();
    assert_eq!(review["items"].as_array().unwrap().len(), 8);
    assert_eq!(
        call(
            &worker,
            "clear_download_history",
            json!({"reviewId":review["reviewId"]})
        )
        .await
        .unwrap(),
        8
    );
    for file in files {
        assert_eq!(fs::read(file).unwrap(), body);
    }
    worker.downloads.shutdown().await;
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
async fn both_site_cache_reopen_and_clear_use_original_resource_pipeline_without_network() {
    let root = std::env::temp_dir().join(format!(
        "desktop-cache-pipeline-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let mut worker = worker(&root);
    let directory = root.join("preview-cache");
    // 本用例只访问资源层，先等待存储初始化，避免后台迁移与最后的目录删除竞争。
    worker.storage.settings().await.unwrap();
    worker
        .resources
        .enable_disk_cache(directory.clone(), 1)
        .unwrap();
    assert_eq!(
        call(&worker, "get_preview_cache_status", json!({}))
            .await
            .unwrap()["persistent"],
        true
    );
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    let mut replacement = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::from_pixel(
        32,
        24,
        ::image::Rgb([255, 0, 0]),
    ))
    .write_to(&mut replacement, ::image::ImageFormat::Jpeg)
    .unwrap();
    let replacement = replacement.into_inner();
    assert_ne!(body, replacement);

    for site in Site::ALL {
        let post = register(&worker, site, &body);
        worker
            .resources
            .prime_preview_fixture(&post.preview_token, body.clone())
            .await
            .unwrap();
    }
    // 重建资源层，内存与许可均已丢弃；提供不同正文，磁盘命中仍须返回原图。
    worker.resources.stop_disk_cache_fixture();
    worker.resources = Arc::new(Resources::new().unwrap());
    worker
        .resources
        .enable_disk_cache(directory.clone(), 1)
        .unwrap();
    worker.resources.begin(1).unwrap();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        worker
            .resources
            .prime_preview_fixture(&post.preview_token, replacement.clone())
            .await
            .unwrap();
        let lease = call(
            &worker,
            "acquire_preview",
            json!({"token":post.preview_token}),
        )
        .await
        .unwrap();
        let opened = call(&worker, "open_preview", json!({"resource":lease}))
            .await
            .unwrap();
        let (_, actual) = worker
            .dispatch(Command::Read {
                stream: opened["stream"].as_u64().unwrap(),
            })
            .await
            .unwrap();
        assert_eq!(actual, body);
    }
    assert_eq!(worker.resources.preview_read_stats().disk_hits, 2);
    assert_eq!(worker.resources.preview_read_stats().network_attempts, 0);
    call(&worker, "clear_preview_cache", json!({}))
        .await
        .unwrap();
    worker.resources.stop_disk_cache_fixture();
    worker.resources = Arc::new(Resources::new().unwrap());
    worker.resources.enable_disk_cache(directory, 1).unwrap();
    worker.resources.begin(1).unwrap();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        worker
            .resources
            .prime_preview_fixture(&post.preview_token, replacement.clone())
            .await
            .unwrap();
    }
    assert_eq!(worker.resources.preview_read_stats().disk_hits, 0);
    assert_eq!(worker.resources.preview_read_stats().network_attempts, 2);
    worker.resources.stop_disk_cache_fixture();
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
async fn failed_disk_cache_keeps_validated_memory_reads_and_foreign_file() {
    let root = std::env::temp_dir().join(format!(
        "desktop-cache-fallback-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let worker = worker(&root);
    let foreign = root.join("preview-cache");
    fs::write(&foreign, b"preserve-user-file").unwrap();
    worker
        .resources
        .enable_disk_cache(foreign.clone(), 1)
        .unwrap();
    assert_eq!(
        call(&worker, "get_preview_cache_status", json!({}))
            .await
            .unwrap_err()
            .code,
        "preview_cache"
    );
    let mut body = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(32, 24))
        .write_to(&mut body, ::image::ImageFormat::Jpeg)
        .unwrap();
    let body = body.into_inner();
    for site in Site::ALL {
        let post = register(&worker, site, &body);
        worker
            .resources
            .prime_preview_fixture(&post.preview_token, body.clone())
            .await
            .unwrap();
        worker
            .resources
            .prime_preview_fixture(&post.preview_token, Vec::new())
            .await
            .unwrap();
    }
    assert_eq!(worker.resources.preview_read_stats().disk_hits, 0);
    assert_eq!(fs::read(foreign).unwrap(), b"preserve-user-file");
    let storage_handle = worker.storage.take_worker_handle();
    drop(worker);
    if let Some(handle) = storage_handle {
        let _ = handle.join();
    }
    crate::platform::files::remove_test_dir(&root);
}
