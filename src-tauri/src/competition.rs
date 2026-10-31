//! 有界持续竞争方法短验；整个模块不链接到普通Release。
use crate::{core::AppError, downloads::manager::Downloads, resources::Resources};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::State;

static STARTED: AtomicBool = AtomicBool::new(false);
static SERVER: LazyLock<Mutex<Option<Arc<Mutex<ServerReport>>>>> =
    LazyLock::new(|| Mutex::new(None));
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ServerReport {
    pub requests: Vec<Connection>,
    pub failed: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Connection {
    pub started_ms: u64,
    pub finished_ms: u64,
    pub bytes: u64,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Fixture {
    pub task_ids: Vec<i64>,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Sample {
    pub at_ms: f64,
    pub active: u32,
    pub reading: u32,
    pub received_bytes: u64,
    pub completed: u32,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Operation {
    pub name: String,
    pub elapsed_ms: f64,
    pub active: u32,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Report {
    pub control: bool,
    pub fixture: Fixture,
    pub samples: Vec<Sample>,
    pub server: ServerReport,
    pub operations: Vec<Operation>,
}

fn chunk_delay(bytes: usize) -> Duration {
    // 编码器的采样策略会改变生成JPEG长度；整条正文固定约14秒，低于20秒生产超时。
    Duration::from_millis(14_000 / (bytes.div_ceil(8192).saturating_sub(1).max(1) as u64))
}
fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("competition-local" | "window-close-active")
    )
}
pub(crate) fn control() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("competition-local")
        && std::env::var("ANIMEWALLPAPER_COMPETITION_CONTROL").as_deref() == Ok("1")
}

struct ServerFixture {
    url: reqwest::Url,
    bytes: u64,
    sha256: String,
    report: Arc<Mutex<ServerReport>>,
}
fn fixture_server() -> Result<ServerFixture, AppError> {
    let mut seed = 20261017u32;
    let pixels = image::RgbImage::from_fn(512, 384, |_, _| {
        image::Rgb(std::array::from_fn(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        }))
    });
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode_image(&image::DynamicImage::ImageRgb8(pixels))
        .map_err(|_| AppError::contract())?;
    if !(160_000..=512_000).contains(&bytes.len()) {
        return Err(AppError::contract());
    }
    let size = bytes.len() as u64;
    let delay = chunk_delay(bytes.len());
    eprintln!(
        "COMPETITION_FIXTURE bytes={size} chunk_delay_ms={}",
        delay.as_millis()
    );
    let sha = format!("{:x}", Sha256::digest(&bytes));
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| AppError::network())?;
    listener
        .set_nonblocking(true)
        .map_err(|_| AppError::network())?;
    let url = reqwest::Url::parse(&format!(
        "http://{}/body",
        listener.local_addr().map_err(|_| AppError::network())?
    ))
    .map_err(|_| AppError::contract())?;
    let report = Arc::new(Mutex::new(ServerReport::default()));
    let state = report.clone();
    thread::Builder::new().name("competition-loopback".into()).spawn(move || {
        let origin = Instant::now();
        let run = || -> std::io::Result<()> {
            for _ in 0..2 {
                let mut stream = loop {
                    if origin.elapsed() > Duration::from_secs(60) { return Ok(()); }
                    match listener.accept() {
                        Ok((stream, address)) if address.ip().is_loopback() => break stream,
                        Ok(_) => return Err(std::io::Error::other("non_loopback")),
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
                        Err(error) => return Err(error),
                    }
                };
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                let mut request = Vec::new();
                while !request.windows(4).any(|p| p == b"\r\n\r\n") {
                    let mut buffer = [0; 1024]; let count = stream.read(&mut buffer)?;
                    if count == 0 || request.len() + count > 8192 { return Err(std::io::Error::other("invalid_request")); }
                    request.extend_from_slice(&buffer[..count]);
                }
                let header = String::from_utf8_lossy(&request).to_ascii_lowercase();
                if !header.starts_with("get /body http/1.1\r\n") || header.contains("authorization:") || header.contains("cookie:") {
                    return Err(std::io::Error::other("unexpected_request"));
                }
                let start = origin.elapsed().as_millis() as u64;
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n")?;
                let chunks = bytes.chunks(8192);
                let count = chunks.len();
                for (index, chunk) in chunks.enumerate() {
                    stream.write_all(chunk)?; stream.flush()?;
                    if index + 1 < count { thread::sleep(delay); }
                }
                state.lock().expect("回环状态锁").requests.push(Connection { started_ms: start, finished_ms: origin.elapsed().as_millis() as u64, bytes: size });
            }
            Ok(())
        };
        if run().is_err() { state.lock().expect("回环状态锁").failed = true; }
    }).map_err(|_| AppError::cancelled())?;
    Ok(ServerFixture {
        url,
        bytes: size,
        sha256: sha,
        report,
    })
}

#[tauri::command]
pub(crate) async fn start_local_competition(
    resources: State<'_, Arc<Resources>>,
    downloads: State<'_, Arc<Downloads>>,
) -> Result<Fixture, AppError> {
    if !enabled()
        || STARTED.swap(true, Ordering::AcqRel)
        || !downloads.page(None).await?.items.is_empty()
    {
        return Err(AppError::cancelled());
    }
    let ServerFixture {
        url,
        bytes,
        sha256,
        report: server,
    } = tauri::async_runtime::spawn_blocking(fixture_server)
        .await
        .map_err(|_| AppError::cancelled())??;
    *SERVER.lock().expect("回环服务器锁") = Some(server);
    let tokens = resources.register_competition(&url, bytes)?;
    let mut task_ids = Vec::new();
    if !control() {
        let (a, b) = tokio::try_join!(
            downloads.start_sample(resources.inner().clone(), tokens[0].clone()),
            downloads.start_sample(resources.inner().clone(), tokens[1].clone())
        )?;
        task_ids.extend([a.task_id, b.task_id]);
    }
    let fixture = Fixture {
        task_ids,
        bytes,
        sha256,
    };
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("window-close-active") {
        eprintln!(
            "NATIVE_CLOSE_FIXTURE {}",
            serde_json::to_string(&fixture).map_err(|_| AppError::contract())?
        );
    }
    Ok(fixture)
}

#[tauri::command]
pub(crate) fn get_local_competition() -> Result<ServerReport, AppError> {
    if !enabled() {
        return Err(AppError::cancelled());
    }
    SERVER
        .lock()
        .expect("回环服务器锁")
        .as_ref()
        .map(|s| s.lock().expect("回环状态锁").clone())
        .ok_or_else(AppError::cancelled)
}

pub(crate) fn valid(report: &Report) -> bool {
    let count = if report.control { 0 } else { 2 };
    let size = report.fixture.bytes;
    if report.fixture.task_ids.len() != count
        || report.fixture.task_ids.iter().any(|id| *id <= 0)
        || (count == 2 && report.fixture.task_ids[0] == report.fixture.task_ids[1])
        || !(160_000..=512_000).contains(&size)
        || report.fixture.sha256.len() != 64
        || !report
            .fixture
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || report.server.failed
        || report.server.requests.len() != count
        || report.server.requests.iter().any(|r| {
            r.bytes != size
                || r.finished_ms < r.started_ms + 10_000
                || r.finished_ms > r.started_ms + 20_000
        })
        || !(200..=600).contains(&report.samples.len())
        || report
            .samples
            .windows(2)
            .any(|w| w[1].at_ms <= w[0].at_ms || w[1].at_ms - w[0].at_ms > 1000.0)
        || report.samples.iter().any(|s| {
            !s.at_ms.is_finite()
                || !(0.0..=60000.0).contains(&s.at_ms)
                || s.active > count as u32
                || s.reading > s.active
                || s.completed > count as u32
                || s.received_bytes > size * 2
        })
        || report
            .samples
            .last()
            .is_none_or(|s| s.at_ms < 29000.0 || s.active != 0 || s.completed != count as u32)
        || report.samples.first().is_none_or(|s| s.at_ms > 1000.0)
        || report.operations.len() != 4
        || report
            .operations
            .iter()
            .map(|o| o.name.as_str())
            .collect::<std::collections::HashSet<_>>()
            != std::collections::HashSet::from([
                "page",
                "settings-open",
                "settings-close",
                "activity",
            ])
        || report.operations.iter().any(|o| {
            !o.elapsed_ms.is_finite()
                || !(0.0..=10000.0).contains(&o.elapsed_ms)
                || o.active > count as u32
        })
    {
        return false;
    }
    if report.control {
        return report
            .samples
            .iter()
            .all(|s| s.active == 0 && s.completed == 0 && s.received_bytes == 0);
    }
    let mut first: Option<&Sample> = None;
    let mut sustained = false;
    for sample in &report.samples {
        if sample.active != 2 {
            first = None;
            continue;
        }
        let start = first.get_or_insert(sample);
        sustained |=
            sample.at_ms - start.at_ms >= 10_000.0 && sample.received_bytes > start.received_bytes;
    }
    sustained && report.operations.iter().all(|o| o.active == 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_jpeg_cadence_fits_the_unchanged_production_timeout() {
        for size in [160_000usize, 176_809, 366_000, 512_000] {
            let duration = chunk_delay(size).as_millis() * (size.div_ceil(8192) - 1) as u128;
            assert!((13_900..=14_000).contains(&duration));
        }
    }
    fn fixture() -> serde_json::Value {
        let samples: Vec<_> = (0..=300).map(|index| serde_json::json!({"atMs":index*100,
            "active":if index<130 {2} else if index<260 {1} else {0},
            "reading":if index<260 {1} else {0},"completed":if index<130 {0} else if index<260 {1} else {2},
            "receivedBytes":if index<130 {index*1000} else if index<260 {(index-130)*1000} else {0}})).collect();
        serde_json::json!({"control":false,"fixture":{"taskIds":[1,2],"bytes":176809,"sha256":"a".repeat(64)},
            "server":{"requests":[{"startedMs":1,"finishedMs":12601,"bytes":176809},{"startedMs":12602,"finishedMs":25202,"bytes":176809}],"failed":false},
            "samples":samples,"operations":(["page","settings-open","settings-close","activity"].map(|name|serde_json::json!({"name":name,"elapsedMs":10,"active":2})))})
    }
    #[test]
    fn competition_receipt_requires_sustained_progress_and_full_terminal_state() {
        let check = |value| serde_json::from_value::<Report>(value).is_ok_and(|r| valid(&r));
        assert!(check(fixture()));
        for (field, value) in [
            ("active", serde_json::json!(1)),
            ("receivedBytes", serde_json::json!(0)),
        ] {
            let mut data = fixture();
            if field == "active" {
                data["samples"][65][field] = value;
            } else {
                for sample in data["samples"].as_array_mut().unwrap() {
                    sample[field] = value.clone();
                }
            }
            assert!(!check(data));
        }
        let mut data = fixture();
        data["samples"][300]["completed"] = 1.into();
        assert!(!check(data));
        let mut data = fixture();
        data["server"]["requests"][0]["finishedMs"] = 10.into();
        assert!(!check(data));
        let mut data = fixture();
        data["operations"][0]["name"] = "other".into();
        assert!(!check(data));
        let mut data = fixture();
        data["samples"].as_array_mut().unwrap().drain(10..21);
        assert!(!check(data));
    }
}
