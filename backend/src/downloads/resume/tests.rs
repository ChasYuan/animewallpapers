use super::*;
use std::{
    os::unix::fs::symlink,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture {
    root: PathBuf,
    binding: ResumeBinding,
    body: Vec<u8>,
    headers: HeaderMap,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "animewallpaper-resume-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            super::super::NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("destination")).unwrap();
        let mut image = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
            .write_to(&mut image, image::ImageFormat::Jpeg)
            .unwrap();
        let body = image.into_inner();
        let spec = FileSpec {
            source_filename: None,
            site: Site::Yandere,
            post_id: 42,
            variant: FileVariant::Sample,
            format: FileFormat::Jpeg,
            expected_bytes: body.len() as u64,
            expected_sha256: Some(digest(&body)),
            expected_dimensions: Some((32, 24)),
            task_id: Some(7),
        };
        let binding = ResumeBinding::new(&spec, 2, "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%2042%20sample%20test.jpg", &root.join("destination")).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, "image/jpeg".parse().unwrap());
        headers.insert(
            header::CONTENT_LENGTH,
            body.len().to_string().parse().unwrap(),
        );
        headers.insert(header::ETAG, "\"strong\"".parse().unwrap());
        Self {
            root,
            binding,
            body,
            headers,
        }
    }
    fn path(&self) -> PathBuf {
        self.root.join("checkpoint")
    }
    fn checkpoint(&self) -> Checkpoint {
        Checkpoint::create(
            &self.path(),
            self.binding.clone(),
            &self.headers,
            &self.body[..100],
        )
        .unwrap()
    }
    fn suffix_headers(&self) -> HeaderMap {
        let mut headers = self.headers.clone();
        headers.insert(
            header::CONTENT_RANGE,
            format!("bytes 100-{}/{}", self.body.len() - 1, self.body.len())
                .parse()
                .unwrap(),
        );
        headers.insert(
            header::CONTENT_LENGTH,
            (self.body.len() - 100).to_string().parse().unwrap(),
        );
        headers
    }
    fn target(&self) -> PathBuf {
        self.root.join("destination/yandere-42-sample.jpg")
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[tokio::test]
async fn cancelling_replayed_prefix_cleans_only_new_transaction_and_preserves_checkpoint() {
    let _gate = super::super::tests::TEST_GATE.lock().await;
    let fixture = Fixture::new();
    let checkpoint = fixture.checkpoint();
    let transaction = checkpoint.begin(ResponseKind::Suffix).await.unwrap();
    transaction.cancel().await.unwrap();
    assert!(!fixture.target().exists());
    assert!(
        !fixture
            .root
            .join("destination/.download-task-7.part")
            .exists()
    );
    let loaded = Checkpoint::load(&fixture.path(), &fixture.binding).unwrap();
    let (_, receipt) = loaded
        .complete(
            StatusCode::PARTIAL_CONTENT,
            &fixture.suffix_headers(),
            &fixture.body[100..],
        )
        .await
        .unwrap();
    assert_eq!(fs::read(receipt.path).unwrap(), fixture.body);
}

#[test]
fn etag_and_initial_representation_must_be_unambiguous_strong_and_bounded() {
    for value in ["W/\"weak\"", "not-quoted", "\"embedded\"quote\"", "\"a b\""] {
        let mut headers = HeaderMap::new();
        headers.insert(header::ETAG, value.parse().unwrap());
        assert!(strong_etag(&headers).is_none());
    }
    let fixture = Fixture::new();
    let mut headers = fixture.headers.clone();
    headers.append(header::ETAG, "\"duplicate\"".parse().unwrap());
    assert!(
        Checkpoint::create(
            &fixture.path(),
            fixture.binding.clone(),
            &headers,
            &fixture.body[..100]
        )
        .is_err()
    );
    assert!(!fixture.path().exists());
    for prefix in [&[][..], fixture.body.as_slice()] {
        assert!(
            Checkpoint::create(
                &fixture.path(),
                fixture.binding.clone(),
                &fixture.headers,
                prefix
            )
            .is_err()
        );
    }
}

#[test]
fn reopen_requires_current_task_revision_source_variant_and_directory_binding() {
    let fixture = Fixture::new();
    fixture.checkpoint();
    for field in [
        "task",
        "revision",
        "source",
        "site",
        "post",
        "variant",
        "format",
        "bytes",
        "hash",
        "dimensions",
        "directory",
    ] {
        let mut binding = fixture.binding.clone();
        match field {
            "task" => binding.task_id += 1,
            "revision" => binding.revision += 1,
            "source" => binding.source_sha256 = "0".repeat(64),
            "site" => binding.site = Site::Konachan,
            "post" => binding.post_id += 1,
            "variant" => binding.variant = "original".into(),
            "format" => binding.format = FileFormat::Png,
            "bytes" => binding.total += 1,
            "hash" => binding.sha256 = "0".repeat(64),
            "dimensions" => binding.dimensions.0 += 1,
            "directory" => binding.destination.inode += 1,
            _ => unreachable!(),
        }
        assert!(
            Checkpoint::load(&fixture.path(), &binding).is_err(),
            "{field}"
        );
    }
    let checkpoint = Checkpoint::load(&fixture.path(), &fixture.binding).unwrap();
    assert_eq!(checkpoint.offset(), 100);
    let headers = checkpoint.request_headers();
    assert_eq!(headers[header::IF_RANGE], "\"strong\"");
    assert_eq!(
        headers[header::RANGE],
        format!("bytes=100-{}", fixture.body.len() - 1)
    );
    assert!(fixture.path().join("prefix.bin").is_file());
}

#[test]
fn replaced_truncated_modified_symlinked_or_hardlinked_prefix_is_rejected_and_preserved() {
    for fault in ["replaced", "truncated", "modified", "symlink", "hardlink"] {
        let fixture = Fixture::new();
        fixture.checkpoint();
        let path = fixture.path().join("prefix.bin");
        match fault {
            "replaced" => {
                fs::rename(&path, fixture.root.join("original")).unwrap();
                fs::write(&path, &fixture.body[..100]).unwrap();
            }
            "truncated" => {
                OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_len(99)
                    .unwrap();
            }
            "modified" => {
                fs::write(&path, vec![1; 100]).unwrap();
            }
            "symlink" => {
                fs::rename(&path, fixture.root.join("original")).unwrap();
                symlink(fixture.root.join("original"), &path).unwrap();
            }
            "hardlink" => {
                fs::hard_link(&path, fixture.root.join("alias")).unwrap();
            }
            _ => unreachable!(),
        }
        assert!(
            Checkpoint::load(&fixture.path(), &fixture.binding).is_err(),
            "{fault}"
        );
        assert!(fs::symlink_metadata(&path).is_ok());
    }
}

#[test]
fn interrupted_or_future_manifest_is_never_claimed_and_existing_checkpoint_is_not_overwritten() {
    for fault in [
        "missing",
        "truncated",
        "future",
        "oversize",
        "symlink",
        "unknown",
    ] {
        let fixture = Fixture::new();
        fixture.checkpoint();
        let path = fixture.path().join("manifest.json");
        match fault {
            "missing" => fs::remove_file(&path).unwrap(),
            "truncated" => fs::write(&path, b"{").unwrap(),
            "future" | "unknown" => {
                let mut json: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                if fault == "future" {
                    json["version"] = 2.into();
                } else {
                    json["url"] = "https://untrusted.invalid".into();
                }
                fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
            }
            "oversize" => fs::write(&path, vec![b' '; MAX_MANIFEST as usize + 1]).unwrap(),
            "symlink" => {
                fs::rename(&path, fixture.root.join("manifest-original")).unwrap();
                symlink(fixture.root.join("manifest-original"), &path).unwrap();
            }
            _ => unreachable!(),
        }
        assert!(
            Checkpoint::load(&fixture.path(), &fixture.binding).is_err(),
            "{fault}"
        );
        assert!(
            Checkpoint::create(
                &fixture.path(),
                fixture.binding.clone(),
                &fixture.headers,
                &fixture.body[..100]
            )
            .is_err()
        );
        assert_eq!(
            fs::read(fixture.path().join("prefix.bin")).unwrap(),
            fixture.body[..100]
        );
    }
}

#[test]
fn responses_require_exact_offset_total_etag_encoding_and_received_length() {
    let fixture = Fixture::new();
    let checkpoint = fixture.checkpoint();
    let suffix_len = fixture.body.len() - 100;
    for (name, value) in [
        (
            header::CONTENT_RANGE,
            format!("bytes 99-{}/{}", fixture.body.len() - 1, fixture.body.len()),
        ),
        (
            header::CONTENT_RANGE,
            format!("bytes 100-{}/*", fixture.body.len() - 1),
        ),
        (header::CONTENT_RANGE, "bytes 100-101/102".into()),
        (header::ETAG, "\"changed\"".into()),
        (header::ETAG, "W/\"strong\"".into()),
        (header::CONTENT_ENCODING, "gzip".into()),
        (header::CONTENT_TYPE, "multipart/byteranges".into()),
        (header::CONTENT_LENGTH, "100".into()),
    ] {
        let mut headers = fixture.suffix_headers();
        headers.insert(name, value.parse().unwrap());
        assert!(
            checkpoint
                .response_kind(StatusCode::PARTIAL_CONTENT, &headers, suffix_len)
                .is_err()
        );
    }
    for name in [header::CONTENT_RANGE, header::ETAG, header::CONTENT_TYPE] {
        let mut headers = fixture.suffix_headers();
        headers.remove(&name);
        assert!(
            checkpoint
                .response_kind(StatusCode::PARTIAL_CONTENT, &headers, suffix_len)
                .is_err()
        );
        let mut headers = fixture.suffix_headers();
        headers.append(name.clone(), headers[&name].clone());
        assert!(
            checkpoint
                .response_kind(StatusCode::PARTIAL_CONTENT, &headers, suffix_len)
                .is_err()
        );
    }
    for status in [
        StatusCode::RANGE_NOT_SATISFIABLE,
        StatusCode::FOUND,
        StatusCode::FORBIDDEN,
        StatusCode::NOT_MODIFIED,
    ] {
        assert!(
            checkpoint
                .response_kind(status, &fixture.headers, fixture.body.len())
                .is_err()
        );
    }
    for bytes in [suffix_len - 1, suffix_len + 1] {
        assert!(
            checkpoint
                .response_kind(
                    StatusCode::PARTIAL_CONTENT,
                    &fixture.suffix_headers(),
                    bytes
                )
                .is_err()
        );
    }
    assert_eq!(
        checkpoint
            .response_kind(
                StatusCode::PARTIAL_CONTENT,
                &fixture.suffix_headers(),
                suffix_len
            )
            .unwrap(),
        ResponseKind::Suffix
    );
    assert!(
        checkpoint
            .response_kind(StatusCode::OK, &fixture.suffix_headers(), suffix_len)
            .is_err()
    );
    assert_eq!(
        checkpoint
            .response_kind(StatusCode::OK, &fixture.headers, fixture.body.len())
            .unwrap(),
        ResponseKind::FullReplay
    );
}

#[tokio::test]
async fn real_file_transaction_resumes_or_restarts_without_appending_a_200_or_overwriting_target() {
    let _gate = super::super::tests::TEST_GATE.lock().await;
    for full in [false, true] {
        let fixture = Fixture::new();
        fixture.checkpoint();
        let checkpoint = Checkpoint::load(&fixture.path(), &fixture.binding).unwrap();
        let (status, headers, body) = if full {
            (
                StatusCode::OK,
                fixture.headers.clone(),
                fixture.body.as_slice(),
            )
        } else {
            (
                StatusCode::PARTIAL_CONTENT,
                fixture.suffix_headers(),
                &fixture.body[100..],
            )
        };
        let (kind, receipt) = checkpoint.complete(status, &headers, body).await.unwrap();
        assert_eq!(
            kind,
            if full {
                ResponseKind::FullReplay
            } else {
                ResponseKind::Suffix
            }
        );
        assert_eq!(fs::read(&receipt.path).unwrap(), fixture.body);
        assert_eq!(receipt.sha256, digest(&fixture.body));
        assert!(
            !fixture
                .root
                .join("destination/.download-task-7.part")
                .exists()
        );
        let retry = Checkpoint::load(&fixture.path(), &fixture.binding)
            .unwrap()
            .complete(status, &headers, body)
            .await;
        assert!(matches!(retry,Err(error) if error.code=="download_exists"));
        assert_eq!(fs::read(fixture.target()).unwrap(), fixture.body);
        assert!(fixture.path().join("manifest.json").is_file());
    }
}

#[tokio::test]
async fn corrupt_suffix_never_commits_and_directory_replacement_revokes_restored_binding() {
    let _gate = super::super::tests::TEST_GATE.lock().await;
    let fixture = Fixture::new();
    let checkpoint = fixture.checkpoint();
    let mut suffix = fixture.body[100..].to_vec();
    suffix[0] ^= 1;
    let result = checkpoint
        .complete(
            StatusCode::PARTIAL_CONTENT,
            &fixture.suffix_headers(),
            &suffix,
        )
        .await;
    assert!(matches!(result,Err(error) if error.code=="download_integrity"));
    assert!(!fixture.target().exists());
    assert!(
        !fixture
            .root
            .join("destination/.download-task-7.part")
            .exists()
    );
    fs::rename(
        fixture.root.join("destination"),
        fixture.root.join("old-destination"),
    )
    .unwrap();
    fs::create_dir(fixture.root.join("destination")).unwrap();
    assert!(Checkpoint::load(&fixture.path(), &fixture.binding).is_err());
    assert!(fixture.path().join("prefix.bin").exists());
}

#[tokio::test]
#[ignore = "专项HTTP断流模拟需临时回环监听；普通离线组不申请监听权限"]
async fn http_disconnect_and_changed_responses_preserve_checkpoint_until_explicit_valid_retry() {
    use std::{net::TcpListener, time::Duration};
    let _gate = super::super::tests::TEST_GATE.lock().await;
    let fixture = Fixture::new();
    fixture.checkpoint();
    for case in [
        "disconnect",
        "changed-etag",
        "wrong-total",
        "416",
        "full",
        "suffix",
    ] {
        // 仅本机模拟HTTP；远端绑定仍由固定合成Sample元数据构造，不改生产URL许可。
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let total = fixture.body.len();
        let body = if case == "full" {
            fixture.body.clone()
        } else {
            fixture.body[100..].to_vec()
        };
        let server = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(error) => panic!("模拟服务器未收到请求: {error}"),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                assert_eq!(stream.read(&mut byte).unwrap(), 1);
                request.push(byte[0]);
                assert!(request.len() <= 8192);
            }
            let status = if case == "full" {
                "200 OK"
            } else if case == "416" {
                "416 Range Not Satisfiable"
            } else {
                "206 Partial Content"
            };
            let etag = if case == "changed-etag" {
                "\"changed\""
            } else {
                "\"strong\""
            };
            let range = if case == "full" {
                String::new()
            } else if case == "416" {
                format!("Content-Range: bytes */{total}\r\n")
            } else {
                format!(
                    "Content-Range: bytes 100-{}/{}\r\n",
                    total - 1,
                    if case == "wrong-total" {
                        total + 1
                    } else {
                        total
                    }
                )
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: image/jpeg\r\nETag: {etag}\r\n{range}Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream
                .write_all(if case == "disconnect" {
                    &body[..body.len() / 2]
                } else {
                    &body
                })
                .unwrap();
            drop(stream);
            String::from_utf8(request).unwrap().to_ascii_lowercase()
        });
        let checkpoint = Checkpoint::load(&fixture.path(), &fixture.binding).unwrap();
        let response = crate::providers::client()
            .unwrap()
            .get(format!("http://{address}/sample"))
            .headers(checkpoint.request_headers())
            .send()
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = crate::providers::bounded_body(response, sample::MAX_SAMPLE_BYTES).await;
        let request = server.join().unwrap();
        assert!(request.contains(&format!("range: bytes=100-{}", total - 1)));
        assert!(request.contains("if-range: \"strong\""));
        assert!(!request.contains("authorization:") && !request.contains("cookie:"));
        if case == "disconnect" {
            assert!(body.is_err());
            assert!(!fixture.target().exists());
        } else if ["changed-etag", "wrong-total", "416"].contains(&case) {
            assert!(
                checkpoint
                    .complete(status, &headers, &body.unwrap())
                    .await
                    .is_err()
            );
            assert!(!fixture.target().exists());
        } else {
            let (kind, receipt) = checkpoint
                .complete(status, &headers, &body.unwrap())
                .await
                .unwrap();
            assert_eq!(
                kind,
                if case == "full" {
                    ResponseKind::FullReplay
                } else {
                    ResponseKind::Suffix
                }
            );
            assert_eq!(fs::read(&receipt.path).unwrap(), fixture.body);
            // 仅清理本测试刚创建的结果，使下一种模拟响应仍使用同一未被改写的检查点。
            fs::remove_file(receipt.path).unwrap();
        }
        assert_eq!(
            Checkpoint::load(&fixture.path(), &fixture.binding)
                .unwrap()
                .offset(),
            100
        );
        assert!(
            !fixture
                .root
                .join("destination/.download-task-7.part")
                .exists()
        );
    }
}
