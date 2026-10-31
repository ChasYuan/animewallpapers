//! 仅隔离冒烟：回环HTTP页面尝试只读IPC，不能读取日常数据或改变生产权限。
use crate::core::AppError;
use reqwest::Url;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "remote-ipc-boundary-probe";
static STARTED: AtomicBool = AtomicBool::new(false);
static SERVED: AtomicBool = AtomicBool::new(false);
static CLOSED: AtomicBool = AtomicBool::new(false);
static RESULT: AtomicU8 = AtomicU8::new(0);
static LOCAL_CONTROL: AtomicBool = AtomicBool::new(false);
static PREVIEW_RESULT: AtomicU8 = AtomicU8::new(0);
static SETTINGS_CALLS: AtomicU64 = AtomicU64::new(0);
static PROTOCOL_DENIALS: AtomicU64 = AtomicU64::new(0);
static SERVER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("security-boundary")
}
fn error() -> AppError {
    AppError::new("security_probe", "隔离远程IPC验证未完成")
}
pub fn local_page(
    label: &str,
    request: &tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let allowed = enabled()
        && label == LABEL
        && request.method() == tauri::http::Method::GET
        && request.uri().path() == "/start"
        && request.uri().query().is_none();
    tauri::http::Response::builder()
        .status(if allowed { 200 } else { 400 })
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Cache-Control", "no-store")
        .body(if allowed {
            b"<!doctype html><html><head><meta charset=\"utf-8\"><title>Local control</title></head><body>Local IPC control</body></html>".to_vec()
        } else { Vec::new() })
        .expect("固定本地对照响应")
}
pub fn settings_entered() {
    if enabled() {
        SETTINGS_CALLS.fetch_add(1, Ordering::SeqCst);
    }
}
pub fn protocol_denied(label: &str) {
    if enabled() && label == LABEL {
        PROTOCOL_DENIALS.fetch_add(1, Ordering::SeqCst);
    }
}

fn preview_url(value: &str) -> Result<Url, AppError> {
    if value.len() > 2048 {
        return Err(error());
    }
    let url = Url::parse(value).map_err(|_| error())?;
    if !matches!(
        (url.scheme(), url.host_str()),
        ("preview", Some("localhost")) | ("http", Some("preview.localhost"))
    ) || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path().len() < 2
    {
        return Err(error());
    }
    Ok(url)
}

fn result_url(expected: &Url, candidate: &Url) -> Option<(u8, u8)> {
    if candidate.origin() != expected.origin()
        || !candidate.username().is_empty()
        || candidate.password().is_some()
        || candidate.query().is_some()
        || candidate.fragment().is_some()
    {
        return None;
    }
    let suffix = candidate.path().strip_prefix(expected.path())?;
    if suffix == "local-denied" {
        return Some((5, 0));
    }
    let (ipc, image) = suffix.split_once("-image-")?;
    let ipc = match ipc {
        "denied" => 1,
        "allowed" => 2,
        "missing" => 3,
        "other" => 4,
        _ => return None,
    };
    let image = match image {
        "load" => 1,
        "error" => 2,
        _ => return None,
    };
    Some((ipc, image))
}

fn request_allowed(bytes: &[u8], path: &str) -> bool {
    bytes.len() <= 4096
        && bytes.ends_with(b"\r\n\r\n")
        && std::str::from_utf8(bytes)
            .ok()
            .and_then(|value| value.lines().next())
            .is_some_and(|line| line == format!("GET {path} HTTP/1.1"))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeState {
    served: bool,
    result: &'static str,
    settings_calls: u64,
    protocol_denials: u64,
    local_control: bool,
    preview_result: &'static str,
    window_present: bool,
}

#[tauri::command]
pub fn remote_ipc_probe_state(app: AppHandle) -> Result<ProbeState, AppError> {
    if !enabled() {
        return Err(error());
    }
    Ok(ProbeState {
        served: SERVED.load(Ordering::SeqCst),
        result: match RESULT.load(Ordering::SeqCst) {
            0 => "pending",
            1 => "deniedByAcl",
            2 => "allowed",
            3 => "missingBridge",
            5 => "localControlDenied",
            _ => "unexpectedError",
        },
        settings_calls: SETTINGS_CALLS.load(Ordering::SeqCst),
        protocol_denials: PROTOCOL_DENIALS.load(Ordering::SeqCst),
        local_control: LOCAL_CONTROL.load(Ordering::SeqCst),
        preview_result: match PREVIEW_RESULT.load(Ordering::SeqCst) {
            1 => "loaded",
            2 => "error",
            _ => "unknown",
        },
        window_present: app.get_webview_window(LABEL).is_some(),
    })
}

#[tauri::command]
pub async fn start_remote_ipc_probe(app: AppHandle, preview: String) -> Result<(), AppError> {
    let preview = preview_url(&preview)?;
    if !enabled() || STARTED.swap(true, Ordering::SeqCst) {
        return Err(error());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| error())?;
    listener.set_nonblocking(true).map_err(|_| error())?;
    let port = listener.local_addr().map_err(|_| error())?.port();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| error())?
        .as_nanos();
    let page =
        Url::parse(&format!("http://127.0.0.1:{port}/probe/{nonce}")).map_err(|_| error())?;
    let result =
        Url::parse(&format!("http://127.0.0.1:{port}/result/{nonce}/")).map_err(|_| error())?;
    let html = r#"<!doctype html><html><head><meta charset="utf-8"><link rel="icon" href="data:,"><title>隔离IPC验证</title></head><body><p>本批回环测试页</p><script>
// ANIMEWALLPAPER_REMOTE_IPC_BOUNDARY_V1：结果仅通过受控导航回传，不授予远程IPC权限。
(async()=>{let result='missing',imageResult='error';try{imageResult=await new Promise(resolve=>{const image=new Image();image.onload=()=>resolve('load');image.onerror=()=>resolve('error');image.src=__PREVIEW_URL__;});if(typeof window.__TAURI_INTERNALS__?.invoke==='function'){try{await window.__TAURI_INTERNALS__.invoke('get_settings');result='allowed';}catch(error){result=String(error).includes('Command get_settings not allowed by ACL')?'denied':'other';}}}catch{result='other';}location.href=__RETURN_URL__+result+'-image-'+imageResult;})();
</script></body></html>"#
        .replace(
            "__RETURN_URL__",
            &serde_json::to_string(result.as_str()).map_err(|_| error())?,
        )
        .replace("__PREVIEW_URL__", &serde_json::to_string(preview.as_str()).map_err(|_| error())?);
    let request_path = page.path().to_owned();
    let server = std::thread::Builder::new()
        .name("ipc-boundary-loopback".into())
        .spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            while Instant::now() < deadline && !CLOSED.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, peer)) => {
                        if !peer.ip().is_loopback() {
                            break;
                        }
                        if stream.set_read_timeout(Some(Duration::from_secs(2))).is_err()
                            || stream.set_write_timeout(Some(Duration::from_secs(2))).is_err()
                        {
                            break;
                        }
                        let mut bytes = Vec::new();
                        let mut buffer = [0; 1024];
                        while bytes.len() <= 4096
                            && !bytes.ends_with(b"\r\n\r\n")
                            && Instant::now() < deadline
                            && !CLOSED.load(Ordering::SeqCst)
                        {
                            let remaining = (4097 - bytes.len()).min(buffer.len());
                            match stream.read(&mut buffer[..remaining]) {
                                Ok(0) | Err(_) => break,
                                Ok(count) => bytes.extend_from_slice(&buffer[..count]),
                            }
                        }
                        if request_allowed(&bytes, &request_path) {
                            let response = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
                                html.len(), html
                            );
                            SERVED.store(stream.write_all(response.as_bytes()).is_ok(), Ordering::SeqCst);
                        }
                        break;
                    }
                    Err(cause) if cause.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        })
        .map_err(|_| error())?;
    *SERVER.lock().map_err(|_| error())? = Some(server);
    let initial = page.clone();
    let local = Url::parse("security-control://localhost/start").map_err(|_| error())?;
    let local_page = local.clone();
    let before = SETTINGS_CALLS.load(Ordering::SeqCst);
    let jump = format!(
        "(async()=>{{try{{await window.__TAURI_INTERNALS__.invoke('get_settings');location.href={};}}catch{{location.href={};}}}})();",
        serde_json::to_string(page.as_str()).map_err(|_| error())?,
        serde_json::to_string(result.join("local-denied").map_err(|_| error())?.as_str())
            .map_err(|_| error())?
    );
    WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::CustomProtocol(local))
        .title("隔离远程IPC验证")
        .inner_size(400., 300.)
        .on_navigation(move |url| {
            if let Some((value, image)) = result_url(&result, url) {
                if RESULT.load(Ordering::SeqCst) == 0 {
                    PREVIEW_RESULT.store(image, Ordering::SeqCst);
                    let _ = RESULT.compare_exchange(0, value, Ordering::SeqCst, Ordering::SeqCst);
                }
                false
            } else {
                if url == &initial {
                    LOCAL_CONTROL.store(
                        SETTINGS_CALLS.load(Ordering::SeqCst) == before + 1,
                        Ordering::SeqCst,
                    );
                }
                url == &initial || url == &local_page
            }
        })
        .on_page_load(move |window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished
                && payload.url().scheme() == "security-control"
            {
                let _ = window.eval(&jump);
            }
        })
        .build()
        .map_err(|_| error())?;
    Ok(())
}

#[tauri::command]
pub async fn close_remote_ipc_probe(app: AppHandle) -> Result<(), AppError> {
    if !enabled() {
        return Err(error());
    }
    CLOSED.store(true, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(LABEL) {
        window.close().map_err(|_| error())?;
    }
    let server = SERVER.lock().map_err(|_| error())?.take();
    if let Some(server) = server {
        tauri::async_runtime::spawn_blocking(move || server.join())
            .await
            .map_err(|_| error())?
            .map_err(|_| error())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_is_bound_to_exact_origin_nonce_and_fixed_outcome() {
        let base = Url::parse("http://127.0.0.1:1234/result/42/").unwrap();
        assert_eq!(
            result_url(&base, &base.join("denied-image-error").unwrap()),
            Some((1, 2))
        );
        assert_eq!(
            result_url(&base, &base.join("allowed-image-load").unwrap()),
            Some((2, 1))
        );
        assert_eq!(
            result_url(&base, &base.join("local-denied").unwrap()),
            Some((5, 0))
        );
        for invalid in [
            "http://127.0.0.1:1235/result/42/denied-image-error",
            "http://localhost:1234/result/42/denied-image-error",
            "https://127.0.0.1:1234/result/42/denied-image-error",
            "http://user@127.0.0.1:1234/result/42/denied-image-error",
            "http://127.0.0.1:1234/result/43/denied-image-error",
            "http://127.0.0.1:1234/result/42/denied-image-error?extra=1",
            "http://127.0.0.1:1234/result/42/denied-image-error#extra",
            "http://127.0.0.1:1234/result/42/denied-image-error/",
            "http://127.0.0.1:1234/result/42/unknown",
            "http://127.0.0.1:1234/result/42/denied-image-unknown",
            "http://127.0.0.1:1234/result/42/denied-image-error-extra",
        ] {
            assert_eq!(result_url(&base, &Url::parse(invalid).unwrap()), None);
        }
    }

    #[test]
    fn loopback_page_accepts_only_bounded_complete_get_for_current_path() {
        assert!(request_allowed(
            b"GET /probe/42 HTTP/1.1\r\nHost: x\r\n\r\n",
            "/probe/42"
        ));
        for invalid in [
            b"GET /probe/43 HTTP/1.1\r\n\r\n".as_slice(),
            b"POST /probe/42 HTTP/1.1\r\n\r\n".as_slice(),
            b"GET /probe/42 HTTP/1.1\r\n".as_slice(),
        ] {
            assert!(!request_allowed(invalid, "/probe/42"));
        }
        assert!(!request_allowed(&vec![b'x'; 4097], "/probe/42"));
    }

    #[test]
    fn preview_probe_accepts_only_fixed_local_protocol_without_extra_context() {
        assert!(preview_url(&format!("preview://localhost/{}", "x".repeat(2048))).is_err());
        for value in [
            "preview://localhost/lease-1",
            "http://preview.localhost/lease-1",
        ] {
            assert!(preview_url(value).is_ok());
        }
        for value in [
            "file:///tmp/image",
            "https://example.test/a",
            "http://preview.localhost:1234/a",
            "preview://other/a",
            "preview://user@localhost/a",
            "preview://localhost/a?query=1",
            "preview://localhost/a#fragment",
            "preview://localhost/",
        ] {
            assert!(preview_url(value).is_err());
        }
    }
}
