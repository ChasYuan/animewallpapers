//! 有界匿名Sample／JPEG正文复验；不修改应用能力，不跟随重定向或携带凭据。
use anime_wallpaper::{
    core::Rating, core::Site, core::image::FileFormat, providers, storage::FavoriteKey,
};
use reqwest::Url;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const MAX_SAMPLE_BYTES: usize = providers::sample::MAX_SAMPLE_BYTES;
// 独立正文契约原型，不改变应用下载／查看入口。
fn body_limit(variant: &str, large_original: bool) -> Result<usize, &'static str> {
    if large_original && variant != "original" {
        return Err("较大正文原型仅用于JPEG原文件");
    }
    if variant == "metadata" {
        return Ok(0);
    }
    Ok(if large_original {
        16 * 1024 * 1024
    } else {
        MAX_SAMPLE_BYTES
    })
}

fn sample_url(raw: &str, post_id: i64) -> Result<Url, &'static str> {
    let id = u64::try_from(post_id).map_err(|_| "sample_url_invalid")?;
    providers::sample::validate_url(raw, id).map_err(|_| "sample_url_scope")
}
fn jpeg_url(raw: &str, post_id: i64) -> Result<Url, &'static str> {
    let id = u64::try_from(post_id).map_err(|_| "jpeg_url_scope")?;
    providers::sample::validate_jpeg_url(raw, id).map_err(|_| "jpeg_url_scope")
}
fn original_url(
    raw: &str,
    post_id: i64,
    md5: &str,
    format: FileFormat,
) -> Result<Url, &'static str> {
    let id = u64::try_from(post_id).map_err(|_| "original_url_scope")?;
    providers::sample::validate_original_url(raw, id, md5, format).map_err(|_| "original_url_scope")
}

fn positive(value: &Value, field: &str, limit: u64) -> Result<u64, &'static str> {
    value[field]
        .as_u64()
        .filter(|number| *number > 0 && *number <= limit)
        .ok_or("sample_metadata_invalid")
}

async fn probe(
    client: &reqwest::Client,
    post_id: i64,
    output: &Path,
    variant: &str,
    max_bytes: usize,
) -> Value {
    let started = Instant::now();
    let mut receipt = json!({"postId":post_id,"bodyVerified":false});
    let result = async {
        let key = FavoriteKey {site:Site::Yandere, post_id};
        let endpoint = providers::typed_api_url(providers::lookup::url(key,Rating::Safe).map_err(|_| "metadata_url_invalid")?);
        let response = client.get(endpoint).send().await.map_err(|_| "metadata_network")?;
        let status = response.status();
        let mime = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("").to_owned();
        receipt["metadataHttpStatus"] = json!(status.as_u16());
        providers::check_status(status,&mime).map_err(|_| "metadata_response")?;
        let body = providers::bounded_body(response,providers::MAX_METADATA_BYTES).await.map_err(|_| "metadata_body")?;
        let parsed=providers::lookup::parse_api(&body,key,Rating::Safe).map_err(|_| "metadata_identity_or_rating")?;
        receipt["metadataSha256"] = json!(format!("{:x}",Sha256::digest(&body)));
        if variant=="metadata" {
            receipt["metadataOnly"]=json!(true);receipt["metadataContractVerified"]=json!(true);
            receipt["parsedPostId"]=json!(parsed.post.post_id);receipt["parsedAggregateScore"]=json!(parsed.post.aggregate_score);
            return Ok(());
        }
        let metadata: Value = serde_json::from_slice(&body).map_err(|_| "metadata_json")?;
        let posts = metadata["posts"].as_array().filter(|posts| posts.len()==1).ok_or("metadata_shape")?;
        let post = &posts[0];
        let original = matches!(variant, "original" | "original-png");
        let format = if variant == "original-png" { FileFormat::Png } else { FileFormat::Jpeg };
        if original && (format == FileFormat::Png && post["file_ext"].as_str() != Some("png")
            || format == FileFormat::Jpeg && !matches!(post["file_ext"].as_str(), Some("jpg" | "jpeg"))) { return Err("original_format_unverified"); }
        let raw = post[if original { "file_url".to_owned() } else { format!("{variant}_url") }].as_str().ok_or("variant_url_missing")?;
        let route=Url::parse(raw).ok().and_then(|url|url.path_segments().and_then(|mut p|p.next()).map(str::to_owned));
        receipt["observedVariantRoute"]=json!(match route.as_deref(){Some("jpeg")=>"jpeg",Some("image")=>"image",Some("sample")=>"sample",_=>"other"});
        let url = match variant { "sample" => sample_url(raw,post_id)?, "jpeg" => jpeg_url(raw,post_id)?, _ => original_url(raw,post_id,post["md5"].as_str().ok_or("original_digest_missing")?, format)? };
        let expected_bytes = positive(post,&if original { "file_size".into() } else { format!("{variant}_file_size") },max_bytes as u64)?;
        let width = positive(post,&if original { "width".into() } else { format!("{variant}_width") },16384)? as u32;
        let height = positive(post,&if original { "height".into() } else { format!("{variant}_height") },16384)? as u32;
        if u64::from(width)*u64::from(height)>64*1024*1024 {return Err("sample_dimensions_too_large");}
        receipt[variant] = json!({"url":url.as_str(),"width":width,"height":height,"declaredBytes":expected_bytes});
        let body_started = Instant::now();
        let response = client.get(url).send().await.map_err(|error| {
            receipt["bodyRequestElapsedMs"] = json!(body_started.elapsed().as_millis());
            if error.is_timeout() {"sample_timeout"} else if error.is_connect() {"sample_connect"} else {"sample_network"}
        })?;
        let status = response.status();
        let mime = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim();
        receipt["bodyHttpStatus"] = json!(status.as_u16());
        if status!=reqwest::StatusCode::OK || !mime.eq_ignore_ascii_case(format.mime()) {return Err("image_response");}
        let bytes = providers::bounded_body(response,max_bytes).await.map_err(|_| "sample_body")?;
        receipt["receivedBytes"] = json!(bytes.len());
        if bytes.len() as u64 != expected_bytes || !bytes.starts_with(format.magic()) {return Err("sample_size_or_magic");}
        if format == FileFormat::Png && !bytes.ends_with(b"\x00\x00\x00\x00IEND\xae\x42\x60\x82") {return Err("png_framing");}
        let path = output.join(format!("{variant}-{post_id}.{}", format.extension()));
        let expected_md5 = if original { Some(post["md5"].as_str().ok_or("original_digest_missing")?.to_owned()) } else { None };
        let verified = tokio::task::spawn_blocking(move || {
            if expected_md5.as_deref().is_some_and(|expected| format!("{:x}", md5::Md5::digest(&bytes)) != expected) { return Err("original_body_digest"); }
            let mut reader = image::ImageReader::with_format(Cursor::new(&bytes),format.decoder_format());
            let mut limits = image::Limits::default();
            limits.max_image_width=Some(16384);limits.max_image_height=Some(16384);limits.max_alloc=Some(256*1024*1024);
            reader.limits(limits);
            let decoded = reader.decode().map_err(|_| "sample_decode")?;
            if (decoded.width(),decoded.height()) != (width,height) {return Err("sample_dimensions");}
            let digest = format!("{:x}",Sha256::digest(&bytes));
            let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|_| "evidence_file")?;
            file.write_all(&bytes).and_then(|()| file.sync_all()).map_err(|_| "evidence_file")?;
            Ok(json!({"sha256":digest,"width":decoded.width(),"height":decoded.height(),"bytes":bytes.len(),"md5Verified":expected_md5.is_some()}))
        }).await.map_err(|_| "decode_worker")??;
        receipt["decoded"] = verified;
        receipt["bodyVerified"] = json!(true);
        Ok::<_, &'static str>(())
    }.await;
    if let Err(error) = result {
        receipt["error"] = json!(error);
    }
    receipt["elapsedMs"] = json!(started.elapsed().as_millis());
    receipt
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let variant = std::env::args().nth(2).unwrap_or_else(|| "sample".into());
    if !matches!(
        variant.as_str(),
        "sample" | "jpeg" | "original" | "original-png" | "metadata"
    ) {
        return Err("只支持metadata／sample／jpeg／有界JPEG或PNG原文件正文复验".into());
    }
    let client = providers::client()?;
    let large_original = match std::env::args().nth(4).as_deref() {
        None => false,
        Some("--large-original-jpeg") => true,
        _ => return Err("未知正文原型选项".into()),
    };
    let max_bytes = body_limit(&variant, large_original)?;
    let ids = match std::env::args().nth(3) {
        None => vec![1270237, 1262252],
        Some(raw)
            if raw == "latest"
                && matches!(variant.as_str(), "jpeg" | "original" | "original-png") =>
        {
            let spec = anime_wallpaper::core::SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24);
            let body = providers::list_body(&client, &spec)
                .await
                .map_err(|_| "candidate_metadata_read")?;
            providers::parse_api_list(&body, &spec).map_err(|_| "candidate_metadata_contract")?;
            let data: Value = serde_json::from_slice(&body)?;
            let posts = data["posts"].as_array().ok_or("metadata_shape")?;
            let ids: Vec<i64> = posts
                .iter()
                .filter_map(|post| {
                    let id = post["id"].as_i64()?;
                    if matches!(variant.as_str(), "original" | "original-png") {
                        let format = if variant == "original-png" {
                            FileFormat::Png
                        } else {
                            FileFormat::Jpeg
                        };
                        if format == FileFormat::Png && post["file_ext"].as_str() != Some("png")
                            || format == FileFormat::Jpeg
                                && !matches!(post["file_ext"].as_str(), Some("jpg" | "jpeg"))
                        {
                            return None;
                        }
                        original_url(
                            post["file_url"].as_str()?,
                            id,
                            post["md5"].as_str()?,
                            format,
                        )
                        .ok()?;
                        positive(post, "file_size", max_bytes as u64).ok()?;
                    } else {
                        jpeg_url(post["jpeg_url"].as_str()?, id).ok()?;
                        positive(post, "jpeg_file_size", MAX_SAMPLE_BYTES as u64).ok()?;
                    }
                    Some(id)
                })
                .take(2)
                .collect();
            if ids.len() != 2 {
                return Err("当前Safe一页中不足两张所选JPEG变体候选，不扩大读取".into());
            }
            ids
        }
        Some(raw) => {
            let ids = raw
                .split(',')
                .map(str::parse::<i64>)
                .collect::<Result<Vec<_>, _>>()?;
            if !(ids.len() == 2 || (large_original || variant == "metadata") && ids.len() == 1)
                || ids.len() == 2 && ids[0] == ids[1]
                || ids
                    .iter()
                    .any(|id| !(1..=9_007_199_254_740_991).contains(id))
            {
                return Err(
                    "只接受两个不同且有效的图片ID；纯元数据／较大JPEG原型允许单个ID".into(),
                );
            }
            ids
        }
    };
    let output = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("需要全新项目.tools/runtime批次目录")?,
    );
    let allowed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("项目目录不可用")?
        .join(".tools/runtime")
        .canonicalize()?;
    if output.parent().ok_or("目录无效")?.canonicalize()? != allowed {
        return Err("输出只允许本项目.tools/runtime下的全新目录".into());
    }
    fs::create_dir(&output)?;
    let mut results = Vec::new();
    for post_id in ids {
        results.push(probe(&client, post_id, &output, &variant, max_bytes).await);
    }
    let report = json!({"capturedAtUnixSeconds":SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        "method":if variant=="metadata" {"Rust anonymous ID+Safe API v2 metadata only; normal shared provider numeric/identity/rating validation; no CDN/body request, redirects, credentials or remote writes; 8s connect/20s request and 2MiB metadata".to_owned()} else {format!("Rust anonymous HTTPS GET; no redirects/credentials/remote writes; fresh ID+Safe API v2 then validated files.yande.re variant URL; 8s connect/20s request; 2MiB metadata/{}MiB body; bounded full format-specific decode",max_bytes/(1024*1024))},
        "bodyLimitBytes":max_bytes,"largeOriginalJpegPrototype":large_original,
        "variant":variant,
        "applicationChanged":false,"results":results});
    let text = serde_json::to_string_pretty(&report)?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join("report.json"))?
        .write_all(text.as_bytes())?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn larger_body_prototype_does_not_expand_sample_jpeg_or_png_budget() {
        assert_eq!(body_limit("original", true).unwrap(), 16 * 1024 * 1024);
        for variant in ["sample", "jpeg", "original-png"] {
            assert!(body_limit(variant, true).is_err());
            assert_eq!(body_limit(variant, false).unwrap(), MAX_SAMPLE_BYTES);
        }
    }
    #[test]
    fn jpeg_probe_only_accepts_the_declared_identity_on_the_dedicated_jpeg_route() {
        let valid = "https://files.yande.re/jpeg/0123456789abcdef0123456789abcdef/yande.re%201270237%20tag.jpg";
        assert!(jpeg_url(valid, 1270237).is_ok());
        assert!(jpeg_url(valid, 1262252).is_err());
        for invalid in [
            valid.replace("https:", "http:"),
            valid.replace("files.yande.re", "other.invalid"),
            valid.replace("files.yande.re", "user:secret@files.yande.re"),
            format!("{valid}?key=x"),
            format!("{valid}#x"),
            valid.replace("/jpeg/", "/image/"),
            valid.replace("tag.jpg", "%2f.jpg"),
            valid.replace("tag.jpg", "tag.png"),
        ] {
            assert!(jpeg_url(&invalid, 1270237).is_err());
        }
    }
    #[test]
    fn sample_endpoint_is_fixed_to_identity_without_credentials_redirects_or_path_injection() {
        let valid = "https://files.yande.re/sample/0123456789abcdef0123456789abcdef/yande.re%201270237%20sample%20tag.jpg";
        assert!(sample_url(valid, 1270237).is_ok());
        assert!(sample_url(valid, 1262252).is_err());
        for invalid in [
            valid.replace("https:", "http:"),
            valid.replace("files.yande.re", "other.invalid"),
            valid.replace("files.yande.re", "user:secret@files.yande.re"),
            format!("{valid}?token=secret"),
            format!("{valid}#fragment"),
            valid.replace("tag.jpg", "%2Ffile.jpg"),
            valid.replace("/sample/", "/image/"),
        ] {
            assert!(sample_url(&invalid, 1270237).is_err());
        }
    }
    #[test]
    fn missing_zero_negative_and_out_of_budget_metadata_are_not_sample_contracts() {
        for value in [
            json!({}),
            json!({"bytes":0}),
            json!({"bytes":-1}),
            json!({"bytes":MAX_SAMPLE_BYTES+1}),
            json!({"bytes":"1"}),
        ] {
            assert!(positive(&value, "bytes", MAX_SAMPLE_BYTES as u64).is_err());
        }
        assert_eq!(
            positive(&json!({"bytes":1}), "bytes", MAX_SAMPLE_BYTES as u64).unwrap(),
            1
        );
    }
}
