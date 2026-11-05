//! 单Sample、两进程持久恢复探针；输出目录只允许新建，不接生产任务或IPC。
#[cfg(target_os = "linux")]
mod linux {
    use anime_wallpaper::{
        core::{Rating, Site},
        downloads::{
            FileFormat, FileSpec, FileVariant,
            resume::{Checkpoint, ResponseKind, ResumeBinding},
        },
        providers,
        storage::FavoriteKey,
    };
    use reqwest::{StatusCode, header};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{Read, Write},
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
        path::Path,
    };

    type ProbeResult<T> = Result<T, &'static str>;
    struct Source {
        client: reqwest::Client,
        url: reqwest::Url,
        bytes: u64,
        dimensions: (u32, u32),
    }
    fn sha(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }
    fn new_file(path: &Path, bytes: &[u8]) -> ProbeResult<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|_| "output_create")?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| "output_write")
    }
    async fn source(post_id: i64) -> ProbeResult<Source> {
        let client = providers::client().map_err(|_| "client")?;
        let key = FavoriteKey {
            site: Site::Yandere,
            post_id,
        };
        let url = providers::typed_api_url(
            providers::lookup::url(key, Rating::Safe).map_err(|_| "metadata_url")?,
        );
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|_| "metadata_network")?;
        let mime = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        providers::check_status(response.status(), mime).map_err(|_| "metadata_status")?;
        let body = providers::bounded_body(response, providers::MAX_METADATA_BYTES)
            .await
            .map_err(|_| "metadata_body")?;
        providers::lookup::parse_api(&body, key, Rating::Safe).map_err(|_| "metadata_scope")?;
        let value: Value = serde_json::from_slice(&body).map_err(|_| "metadata_json")?;
        let posts = value["posts"]
            .as_array()
            .filter(|p| p.len() == 1)
            .ok_or("metadata_shape")?;
        let post = &posts[0];
        let url = providers::sample::validate_url(
            post["sample_url"].as_str().ok_or("sample_url")?,
            post_id as u64,
        )
        .map_err(|_| "sample_scope")?;
        let bytes = post["sample_file_size"]
            .as_u64()
            .filter(|size| *size >= 2048 && *size <= providers::sample::MAX_SAMPLE_BYTES as u64)
            .ok_or("sample_size")?;
        let width = post["sample_width"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= 16384)
            .ok_or("sample_width")? as u32;
        let height = post["sample_height"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= 16384)
            .ok_or("sample_height")? as u32;
        if u64::from(width) * u64::from(height) > 64 * 1024 * 1024 {
            return Err("sample_pixels");
        }
        Ok(Source {
            client,
            url,
            bytes,
            dimensions: (width, height),
        })
    }
    async fn spec(source: &Source, post_id: i64, reference: &[u8]) -> ProbeResult<FileSpec> {
        if reference.len() as u64 != source.bytes {
            return Err("reference_size");
        }
        let reference = reference.to_vec();
        let dimensions = source.dimensions;
        let bytes = source.bytes;
        tokio::task::spawn_blocking(move || {
            let mut reader = image::ImageReader::with_format(
                std::io::Cursor::new(&reference),
                image::ImageFormat::Jpeg,
            );
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(16384);
            limits.max_image_height = Some(16384);
            limits.max_alloc = Some(256 * 1024 * 1024);
            reader.limits(limits);
            let image = reader.decode().map_err(|_| "reference_decode")?;
            if (image.width(), image.height()) != dimensions {
                return Err("reference_dimensions");
            }
            Ok(FileSpec {
                source_filename: None,
                site: Site::Yandere,
                post_id: post_id as u64,
                variant: FileVariant::Sample,
                format: FileFormat::Jpeg,
                expected_bytes: bytes,
                expected_sha256: Some(sha(&reference)),
                expected_dimensions: Some(dimensions),
                task_id: Some(1),
            })
        })
        .await
        .map_err(|_| "decode_worker")?
    }
    async fn prepare(output: &Path, post_id: i64, report: &mut Value) -> ProbeResult<()> {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(output)
            .map_err(|_| "output_exists")?;
        fs::create_dir(output.join("destination")).map_err(|_| "destination")?;
        let source = source(post_id).await?;
        let response = source
            .client
            .get(source.url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .send()
            .await
            .map_err(|_| "baseline_network")?;
        if response.status() != StatusCode::OK {
            return Err("baseline_status");
        }
        let reference = providers::bounded_body(response, providers::sample::MAX_SAMPLE_BYTES)
            .await
            .map_err(|_| "baseline_body")?;
        let spec = spec(&source, post_id, &reference).await?;
        new_file(&output.join("reference.jpg"), &reference)?;
        let binding =
            ResumeBinding::new(&spec, 1, source.url.as_str(), &output.join("destination"))
                .map_err(|_| "binding")?;
        let mut response = source
            .client
            .get(source.url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .send()
            .await
            .map_err(|_| "prefix_network")?;
        if response.status() != StatusCode::OK {
            return Err("prefix_status");
        }
        let headers = response.headers().clone();
        let limit = (source.bytes / 2).min(64 * 1024) as usize;
        let mut prefix = Vec::new();
        let mut received = 0;
        while prefix.len() < limit {
            let chunk = response
                .chunk()
                .await
                .map_err(|_| "prefix_stream")?
                .ok_or("prefix_eof")?;
            let count = chunk.len().min(limit - prefix.len());
            received += chunk.len();
            prefix.extend_from_slice(&chunk[..count]);
        }
        drop(response);
        if prefix != reference[..prefix.len()] {
            return Err("prefix_changed");
        }
        let path = output.join("checkpoint");
        let checkpoint = tokio::task::spawn_blocking(move || {
            Checkpoint::create(&path, binding, &headers, &prefix)
        })
        .await
        .map_err(|_| "checkpoint_worker")?
        .map_err(|_| "checkpoint_create")?;
        report["offset"] = json!(checkpoint.offset());
        report["total"] = json!(source.bytes);
        report["referenceSha256"] = json!(sha(&reference));
        report["responseDroppedWithoutReadingEof"] = json!(true);
        report["applicationReceivedBytes"] = json!(received);
        report["checkpointPublished"] = json!(true);
        Ok(())
    }
    async fn finish(output: &Path, post_id: i64, report: &mut Value) -> ProbeResult<()> {
        let prepared: Value = serde_json::from_slice(
            &fs::read(output.join("prepare.json")).map_err(|_| "prepare_report")?,
        )
        .map_err(|_| "prepare_json")?;
        if prepared["pid"].as_u64() == Some(u64::from(std::process::id())) {
            return Err("same_process");
        }
        let source = source(post_id).await?;
        let reference_path = output.join("reference.jpg");
        let reference = tokio::task::spawn_blocking(move || {
            let mut reference = Vec::new();
            fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(reference_path)
                .and_then(|file| {
                    file.take(providers::sample::MAX_SAMPLE_BYTES as u64 + 1)
                        .read_to_end(&mut reference)
                })
                .map_err(|_| "reference_read")?;
            if reference.len() > providers::sample::MAX_SAMPLE_BYTES {
                return Err("reference_size");
            }
            Ok(reference)
        })
        .await
        .map_err(|_| "reference_worker")??;
        let spec = spec(&source, post_id, &reference).await?;
        let binding =
            ResumeBinding::new(&spec, 1, source.url.as_str(), &output.join("destination"))
                .map_err(|_| "binding")?;
        let path = output.join("checkpoint");
        let checkpoint = tokio::task::spawn_blocking(move || Checkpoint::load(&path, &binding))
            .await
            .map_err(|_| "load_worker")?
            .map_err(|_| "checkpoint_load")?;
        let offset = checkpoint.offset();
        report["offset"] = json!(offset);
        report["range"] = json!(
            checkpoint.request_headers()[header::RANGE]
                .to_str()
                .map_err(|_| "range_header")?
        );
        report["ifRange"] = json!(
            checkpoint.request_headers()[header::IF_RANGE]
                .to_str()
                .map_err(|_| "etag_header")?
        );
        let response = source
            .client
            .get(source.url.clone())
            .headers(checkpoint.request_headers())
            .send()
            .await
            .map_err(|_| "suffix_network")?;
        let status = response.status();
        let headers = response.headers().clone();
        report["httpStatus"] = json!(status.as_u16());
        report["contentRange"] = json!(
            headers
                .get(header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
        );
        let body = providers::bounded_body(response, providers::sample::MAX_SAMPLE_BYTES)
            .await
            .map_err(|_| "suffix_body")?;
        let kind = checkpoint
            .response_kind(status, &headers, body.len())
            .map_err(|_| "suffix_protocol")?;
        if kind != ResponseKind::Suffix || body != reference[offset as usize..] {
            return Err("suffix_not_exact");
        }
        report["receivedBytes"] = json!(body.len());
        report["exactSuffix"] = json!(true);
        let (kind, receipt) = checkpoint
            .complete(status, &headers, &body)
            .await
            .map_err(|_| "transaction")?;
        let saved = fs::read(&receipt.path).map_err(|_| "saved_read")?;
        if saved != reference || receipt.sha256 != sha(&reference) {
            return Err("saved_mismatch");
        }
        report["responseKind"] = json!(kind);
        report["savedBytes"] = json!(receipt.bytes);
        report["savedSha256"] = json!(receipt.sha256);
        report["checkpointPreserved"] = json!(output.join("checkpoint/manifest.json").is_file());
        report["transactionPartialRemoved"] =
            json!(!output.join("destination/.download-task-1.part").exists());
        report["previousPid"] = prepared["pid"].clone();
        report["verified"] = json!(true);
        Ok(())
    }
    pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
        let args: Vec<_> = std::env::args().collect();
        if args.len() < 3 || !["prepare", "finish"].contains(&args[1].as_str()) {
            return Err("usage: resume_probe prepare|finish NEW_OUTPUT [POST_ID]".into());
        }
        let output = std::path::PathBuf::from(&args[2]);
        let post_id = args.get(3).map_or(Ok(1270237), |v| v.parse::<i64>())?;
        if post_id <= 0 {
            return Err("post_id".into());
        }
        let mut report = json!({"schemaVersion":1,"phase":args[1],"postId":post_id,"pid":std::process::id(),"productionResumeEnabled":false,"noCredentials":true});
        let result = if args[1] == "prepare" {
            prepare(&output, post_id, &mut report).await
        } else {
            finish(&output, post_id, &mut report).await
        };
        if let Err(error) = result {
            report["error"] = json!(error);
        }
        let report_path = output.join(format!("{}.json", args[1]));
        if output.is_dir() {
            new_file(
                &report_path,
                serde_json::to_string_pretty(&report)?.as_bytes(),
            )
            .map_err(std::io::Error::other)?;
        }
        println!("{}", serde_json::to_string(&report)?);
        if result.is_err() {
            return Err("probe_failed_see_report".into());
        }
        Ok(())
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    linux::run().await
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("resume_probe仅支持已验证的Linux目录身份");
}
