//! 平台凭证后端；仅使用系统安全存储，不提供明文回退。
use crate::core::{AppError, Site};
#[cfg(target_os = "linux")]
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;
pub(crate) fn unavailable() -> AppError {
    AppError::new(
        "secure_storage_unavailable",
        "系统安全存储不可用，本次仅保留内存登录；请解锁桌面钱包后重新登录",
    )
}
#[cfg(target_os = "linux")]
fn helper() -> PathBuf {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|p| p.join("secret-tool")));
    bundled
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("/usr/bin/secret-tool"))
}
pub(crate) async fn secret(
    site: Site,
    operation: &str,
    value: Option<&[u8]>,
) -> Result<Zeroizing<Vec<u8>>, AppError> {
    if !matches!(operation, "lookup" | "store" | "clear") {
        return Err(unavailable());
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (site, value);
        Err(unavailable())
    }
    #[cfg(target_os = "linux")]
    {
        let operation = operation.to_owned();
        let value = value.map(|bytes| Zeroizing::new(bytes.to_vec()));
        tokio::task::spawn_blocking(move || {
            let mut command = Command::new(helper());
            command.arg(&operation);
            if operation == "store" {
                command.arg(format!("--label=animewallpapers · {}", site.name()));
            }
            command
                .args([
                    "application",
                    "io.github.ChasYuan.animewallpaper",
                    "site",
                    site.name(),
                    "purpose",
                    "remember-login-v1",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = command.spawn().map_err(|_| unavailable())?;
            let run = (|| {
                let mut stdin = child.stdin.take().ok_or_else(unavailable)?;
                if let Some(value) = value {
                    stdin.write_all(&value).map_err(|_| unavailable())?;
                }
                drop(stdin);
                let started = Instant::now();
                let status = loop {
                    if let Some(status) = child.try_wait().map_err(|_| unavailable())? {
                        break status;
                    }
                    if started.elapsed() >= Duration::from_secs(30) {
                        return Err(unavailable());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                };
                let mut output = Zeroizing::new(Vec::new());
                child
                    .stdout
                    .take()
                    .ok_or_else(unavailable)?
                    .take(8193)
                    .read_to_end(&mut output)
                    .map_err(|_| unavailable())?;
                if output.len() > 8192
                    || (!status.success() && !(operation == "lookup" && output.is_empty()))
                {
                    return Err(unavailable());
                }
                Ok(output)
            })();
            if run.is_err() {
                let _ = child.kill();
            }
            let _ = child.wait();
            run
        })
        .await
        .map_err(|_| unavailable())?
    }
}
