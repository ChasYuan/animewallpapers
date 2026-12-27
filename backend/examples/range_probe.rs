//! 单张Safe公开Sample的有界Range／If-Range只读调查；不接入生产续传。
use anime_wallpaper::{
    core::{Rating, Site},
    providers,
    storage::FavoriteKey,
};
use reqwest::{
    StatusCode,
    header::{self, HeaderMap},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf};

fn selected_headers(headers: &HeaderMap) -> Value {
    let mut result = serde_json::Map::new();
    for name in [
        "content-type",
        "content-length",
        "content-range",
        "content-encoding",
        "accept-ranges",
        "etag",
        "last-modified",
        "cache-control",
        "age",
        "vary",
    ] {
        let values: Vec<_> = headers
            .get_all(name)
            .iter()
            .filter_map(|value| value.to_str().ok().filter(|text| text.len() <= 256))
            .collect();
        result.insert(name.into(), json!(values));
    }
    Value::Object(result)
}
fn strong_etag(headers: &HeaderMap) -> Option<String> {
    if headers.get_all(header::ETAG).iter().count() != 1 {
        return None;
    }
    let value = headers.get(header::ETAG)?.to_str().ok()?;
    if !(2..=256).contains(&value.len())
        || !value.starts_with('"')
        || !value.ends_with('"')
        || !value.as_bytes()[1..value.len() - 1]
            .iter()
            .all(|byte| *byte == 0x21 || (0x23..=0x7e).contains(byte))
    {
        return None;
    }
    Some(value.into())
}
fn correct_partial(
    status: StatusCode,
    headers: &HeaderMap,
    bytes: &[u8],
    reference: &[u8],
    start: usize,
    end: usize,
) -> bool {
    if start > end || end >= reference.len() {
        return false;
    }
    let range = format!("bytes {start}-{end}/{}", reference.len());
    status == StatusCode::PARTIAL_CONTENT
        && headers.get_all(header::CONTENT_RANGE).iter().count() == 1
        && headers
            .get(header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            == Some(range.as_str())
        && bytes == &reference[start..=end]
}
fn new_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

async fn investigate(
    post_id: i64,
    report: &mut Value,
    output: &std::path::Path,
) -> Result<(), &'static str> {
    let client = providers::client().map_err(|_| "client")?;
    let key = FavoriteKey {
        site: Site::Yandere,
        post_id,
    };
    let endpoint = providers::typed_api_url(
        providers::lookup::url(key, Rating::Safe).map_err(|_| "metadata_url")?,
    );
    let response = client
        .get(endpoint)
        .send()
        .await
        .map_err(|_| "metadata_network")?;
    report["metadataHttpStatus"] = json!(response.status().as_u16());
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    providers::check_status(response.status(), &mime).map_err(|_| "metadata_status")?;
    let metadata = providers::bounded_body(response, providers::MAX_METADATA_BYTES)
        .await
        .map_err(|_| "metadata_body")?;
    providers::lookup::parse_api(&metadata, key, Rating::Safe)
        .map_err(|_| "metadata_identity_rating")?;
    let data: Value = serde_json::from_slice(&metadata).map_err(|_| "metadata_json")?;
    let posts = data["posts"]
        .as_array()
        .filter(|posts| posts.len() == 1)
        .ok_or("metadata_shape")?;
    let post = &posts[0];
    let url = providers::sample::validate_url(
        post["sample_url"].as_str().ok_or("sample_url")?,
        u64::try_from(post_id).map_err(|_| "post_id")?,
    )
    .map_err(|_| "sample_scope")?;
    let declared = post["sample_file_size"]
        .as_u64()
        .filter(|size| *size >= 2048 && *size <= providers::sample::MAX_SAMPLE_BYTES as u64)
        .ok_or("sample_size")?;
    let expected_dimensions = (
        post["sample_width"].as_u64().ok_or("sample_width")?,
        post["sample_height"].as_u64().ok_or("sample_height")?,
    );
    if expected_dimensions.0 == 0
        || expected_dimensions.1 == 0
        || expected_dimensions.0 > 16384
        || expected_dimensions.1 > 16384
        || expected_dimensions.0 * expected_dimensions.1 > 64 * 1024 * 1024
    {
        return Err("metadata_dimensions");
    }
    report["origin"] = json!(url.origin().ascii_serialization());
    report["metadataSha256"] = json!(format!("{:x}", Sha256::digest(&metadata)));
    let response = client
        .get(url.clone())
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|_| "full_network")?;
    report["fullHttpStatus"] = json!(response.status().as_u16());
    report["fullHeaders"] = selected_headers(response.headers());
    if response.status() != StatusCode::OK
        || response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            != "image/jpeg"
        || response
            .headers()
            .get(header::CONTENT_ENCODING)
            .is_some_and(|value| value != "identity")
    {
        return Err("full_response");
    }
    let etag = strong_etag(response.headers());
    report["strongEtag"] = json!(etag);
    let reference = providers::bounded_body(response, providers::sample::MAX_SAMPLE_BYTES)
        .await
        .map_err(|_| "full_body")?;
    if reference.len() as u64 != declared {
        return Err("full_size");
    }
    let decode = reference.clone();
    let dimensions = tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::with_format(
            std::io::Cursor::new(&decode),
            image::ImageFormat::Jpeg,
        );
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(|_| "full_decode")?;
        Ok::<_, &'static str>((u64::from(image.width()), u64::from(image.height())))
    })
    .await
    .map_err(|_| "decode_worker")??;
    if dimensions != expected_dimensions || dimensions.0 * dimensions.1 > 64 * 1024 * 1024 {
        return Err("full_dimensions");
    }
    new_file(&output.join("sample-reference.jpg"), &reference).map_err(|_| "evidence_file")?;
    report["fullBodyVerified"] = json!(true);
    report["fullBytes"] = json!(reference.len());
    report["fullSha256"] = json!(format!("{:x}", Sha256::digest(&reference)));
    let mut cases = vec![("prefix", 0usize, 1023usize, None)];
    if let Some(etag) = &etag {
        cases.push(("matching-if-range", 1024, 2047, Some(etag.clone())));
    }
    let mismatch = if etag.as_deref() == Some("\"animewallpaper-deliberately-different-validator\"")
    {
        "\"animewallpaper-other-validator\""
    } else {
        "\"animewallpaper-deliberately-different-validator\""
    };
    cases.push(("mismatching-if-range", 1024, 2047, Some(mismatch.into())));
    for (name, start, end, validator) in cases {
        let mut request = client
            .get(url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::RANGE, format!("bytes={start}-{end}"));
        if let Some(validator) = &validator {
            request = request.header(header::IF_RANGE, validator);
        }
        let response = request.send().await.map_err(|_| "range_network")?;
        let status = response.status();
        let headers = response.headers().clone();
        let case = json!({"name":name,"rangeStart":start,"rangeEnd":end,"ifRange":validator,"httpStatus":status.as_u16(),"headers":selected_headers(&headers)});
        report["cases"]
            .as_array_mut()
            .ok_or("report_shape")?
            .push(case);
        if !matches!(status, StatusCode::OK | StatusCode::PARTIAL_CONTENT) {
            return Err("range_response");
        }
        let bytes = providers::bounded_body(response, providers::sample::MAX_SAMPLE_BYTES)
            .await
            .map_err(|_| "range_body")?;
        let case = report["cases"]
            .as_array_mut()
            .ok_or("report_shape")?
            .last_mut()
            .ok_or("report_shape")?;
        let representation = headers
            .get(header::CONTENT_ENCODING)
            .is_none_or(|value| value == "identity")
            && headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| {
                    value
                        .split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .eq_ignore_ascii_case("image/jpeg")
                });
        let partial =
            representation && correct_partial(status, &headers, &bytes, &reference, start, end);
        let replay = representation && status == StatusCode::OK && bytes == reference;
        case["receivedBytes"] = json!(bytes.len());
        case["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
        case["exactPartial"] = json!(partial);
        case["fullReplay"] = json!(replay);
        case["expectedSemanticsObserved"] = json!(if name == "mismatching-if-range" {
            replay
        } else {
            partial
        });
    }
    Ok(())
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = PathBuf::from(std::env::args().nth(1).ok_or("需要新的输出目录")?);
    let post_id = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "1270237".into())
        .parse::<i64>()?;
    if post_id <= 0 {
        return Err("invalid_post".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&output)?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(&output)?;
    }
    let mut report = json!({"schemaVersion":1,"postId":post_id,"fullBodyVerified":false,"cases":[],"productionResumeEnabled":false,"noCredentials":true});
    if let Err(error) = investigate(post_id, &mut report, &output).await {
        report["error"] = json!(error);
    }
    new_file(
        &output.join("report.json"),
        serde_json::to_string_pretty(&report)?.as_bytes(),
    )?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weak_missing_duplicate_or_malformed_etags_never_authorize_if_range() {
        for value in ["W/\"weak\"", "unquoted", "\"bad\"inside\""] {
            let mut headers = HeaderMap::new();
            headers.insert(header::ETAG, value.parse().unwrap());
            assert!(strong_etag(&headers).is_none());
        }
        let mut headers = HeaderMap::new();
        assert!(strong_etag(&headers).is_none());
        headers.insert(header::ETAG, "\"strong\"".parse().unwrap());
        assert_eq!(strong_etag(&headers).as_deref(), Some("\"strong\""));
        headers.append(header::ETAG, "\"other\"".parse().unwrap());
        assert!(strong_etag(&headers).is_none());
    }
    #[test]
    fn partial_requires_exact_status_range_total_and_body_and_never_accepts_full_replay() {
        let reference = b"abcdef";
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_RANGE, "bytes 1-2/6".parse().unwrap());
        assert!(correct_partial(
            StatusCode::PARTIAL_CONTENT,
            &headers,
            b"bc",
            reference,
            1,
            2
        ));
        assert!(!correct_partial(
            StatusCode::OK,
            &headers,
            reference,
            reference,
            1,
            2
        ));
        assert!(!correct_partial(
            StatusCode::PARTIAL_CONTENT,
            &headers,
            b"xx",
            reference,
            1,
            2
        ));
        headers.insert(header::CONTENT_RANGE, "bytes 1-2/7".parse().unwrap());
        assert!(!correct_partial(
            StatusCode::PARTIAL_CONTENT,
            &headers,
            b"bc",
            reference,
            1,
            2
        ));
    }
}
