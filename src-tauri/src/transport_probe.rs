//! 测量构建独占的回环图片传输；共用原租约／正文读取，不接收任意URL或远端内容。
use crate::{core::AppError, resources::Resources};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const PROTOCOL: &str = "ANIMEWALLPAPER_TRANSPORT_PROBE_V1";
static SERVER: OnceLock<Arc<Server>> = OnceLock::new();
struct Server {
    origin: String,
    active: AtomicUsize,
    stats: Mutex<Report>,
}
#[derive(Clone, Default, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Report {
    pub protocol: String,
    pub requests: u64,
    pub completed: u64,
    pub denied: u64,
    pub disconnected: u64,
    pub bytes: u64,
    pub active: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Configuration {
    origin: Option<String>,
    report: Option<Report>,
}
pub(crate) fn valid(report: &Report) -> bool {
    report.protocol == PROTOCOL
        && report.active == 0
        && report.completed > 0
        && report.bytes >= report.completed
        && report
            .completed
            .checked_add(report.denied)
            .is_some_and(|count| report.requests >= count)
}
pub(crate) fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("performance-stability")
        && std::env::var("ANIMEWALLPAPER_STABILITY_TRANSPORT").as_deref() == Ok("loopback")
}
fn token(header: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(header).ok()?;
    let mut lines = text.split("\r\n");
    let first = lines.next()?;
    let token = first
        .strip_prefix("GET /image/")?
        .strip_suffix(" HTTP/1.1")?;
    if token.is_empty()
        || token.len() > 384
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_~".contains(&b))
    {
        return None;
    }
    if lines.any(|line| {
        line.split_once(':').is_some_and(|(key, _)| {
            key.eq_ignore_ascii_case("cookie") || key.eq_ignore_ascii_case("authorization")
        })
    }) {
        return None;
    }
    Some(token)
}
fn serve(mut stream: TcpStream, state: &Server, resources: &Resources) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut header = Vec::new();
    while !header.windows(4).any(|part| part == b"\r\n\r\n") {
        let mut chunk = [0; 1024];
        let count = stream.read(&mut chunk)?;
        if count == 0 || header.len() + count > 8192 {
            return Err(std::io::Error::other("invalid_probe_header"));
        }
        header.extend_from_slice(&chunk[..count]);
    }
    let body = token(&header)
        .ok_or_else(AppError::cancelled)
        .and_then(|token| tauri::async_runtime::block_on(resources.read_transport_probe(token)));
    state.stats.lock().expect("传输观察锁").requests += 1;
    match body {
        Ok((body, mime)) => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )?;
            stream.write_all(&body)?;
            let mut stats = state.stats.lock().expect("传输观察锁");
            stats.completed += 1;
            stats.bytes += body.len() as u64;
        }
        Err(_) => {
            state.stats.lock().expect("传输观察锁").denied += 1;
            stream.write_all(
                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
        }
    }
    Ok(())
}
#[tauri::command]
pub(crate) fn get_transport_probe(
    resources: tauri::State<'_, Arc<Resources>>,
) -> Result<Configuration, AppError> {
    if !enabled() {
        return Ok(Configuration {
            origin: None,
            report: None,
        });
    }
    if SERVER.get().is_none() {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| AppError::network())?;
        listener
            .set_nonblocking(true)
            .map_err(|_| AppError::network())?;
        let state = Arc::new(Server {
            origin: format!(
                "http://{}",
                listener.local_addr().map_err(|_| AppError::network())?
            ),
            active: AtomicUsize::new(0),
            stats: Mutex::new(Report {
                protocol: PROTOCOL.into(),
                ..Report::default()
            }),
        });
        SERVER
            .set(state.clone())
            .map_err(|_| AppError::cancelled())?;
        let resources = resources.inner().clone();
        std::thread::Builder::new()
            .name("image-transport-probe".into())
            .spawn(move || {
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(720) {
                    match listener.accept() {
                        Ok((stream, address)) if address.ip().is_loopback() => {
                            if state.active.fetch_add(1, Ordering::AcqRel) >= 16 {
                                state.active.fetch_sub(1, Ordering::AcqRel);
                                state.stats.lock().expect("传输观察锁").denied += 1;
                                continue;
                            }
                            let state = state.clone();
                            let resources = resources.clone();
                            // 上限16个实际连接线程；退出后才归还，不为每个历史请求保留句柄。
                            let worker_state = state.clone();
                            if std::thread::Builder::new()
                                .name("image-probe-response".into())
                                .spawn(move || {
                                    if serve(stream, &worker_state, &resources).is_err() {
                                        worker_state
                                            .stats
                                            .lock()
                                            .expect("传输观察锁")
                                            .disconnected += 1;
                                    }
                                    worker_state.active.fetch_sub(1, Ordering::AcqRel);
                                })
                                .is_err()
                            {
                                state.active.fetch_sub(1, Ordering::AcqRel);
                                state.stats.lock().expect("传输观察锁").denied += 1;
                            }
                        }
                        Ok(_) => break,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(1))
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|_| AppError::cancelled())?;
    }
    let state = SERVER.get().ok_or_else(AppError::cancelled)?;
    let mut report = state.stats.lock().expect("传输观察锁").clone();
    report.active = state.active.load(Ordering::Acquire);
    Ok(Configuration {
        origin: Some(state.origin.clone()),
        report: Some(report),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accounting_rejects_overflow_and_active_or_empty_receipts() {
        let mut report = Report {
            protocol: PROTOCOL.into(),
            requests: 4,
            completed: 3,
            denied: 1,
            bytes: 900,
            ..Report::default()
        };
        assert!(valid(&report));
        report.active = 1;
        assert!(!valid(&report));
        report.active = 0;
        report.completed = u64::MAX;
        report.bytes = u64::MAX;
        assert!(!valid(&report));
    }
    #[test]
    fn only_bounded_image_lease_requests_without_credentials_are_accepted() {
        assert_eq!(
            token(b"GET /image/g1-yandere-7~1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            Some("g1-yandere-7~1")
        );
        for request in [
            "POST /image/x HTTP/1.1\r\n\r\n",
            "GET /image/../x HTTP/1.1\r\n\r\n",
            "GET /image/x?q=1 HTTP/1.1\r\n\r\n",
            "GET /image/x HTTP/1.1\r\nCookie: secret\r\n\r\n",
            "GET /image/x HTTP/1.1\r\nAUTHORIZATION: secret\r\n\r\n",
        ] {
            assert!(token(request.as_bytes()).is_none());
        }
    }
}
