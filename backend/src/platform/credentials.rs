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
#[cfg(target_os = "linux")]
fn accepted(operation: &str, code: Option<i32>, output_empty: bool, errors_empty: bool) -> bool {
    errors_empty
        && (code == Some(0)
            || (code == Some(1) && matches!(operation, "lookup" | "clear") && output_empty))
}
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
    scoped_secret(site, operation, value, "remember-login-v1").await
}

pub(crate) async fn scoped_secret(
    site: Site,
    operation: &str,
    value: Option<&[u8]>,
    purpose: &str,
) -> Result<Zeroizing<Vec<u8>>, AppError> {
    if !matches!(operation, "lookup" | "store" | "clear") {
        return Err(unavailable());
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (site, value, purpose);
        Err(unavailable())
    }
    #[cfg(target_os = "linux")]
    {
        let operation = operation.to_owned();
        let purpose = purpose.to_owned();
        let value = value.map(|bytes| Zeroizing::new(bytes.to_vec()));
        tokio::task::spawn_blocking(move || {
            let mut command = Command::new(helper());
            // 剥离 AppImage 注入的库路径/桌面环境变量，避免系统 secret-tool 崩溃或读写错位。
            crate::platform::restore_desktop_environment(&mut command, |key| std::env::var_os(key));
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
                    &purpose,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = command.spawn().map_err(|_| unavailable())?;
            let run = (|| {
                // 并发有界排空 stdout/stderr，避免 64 KiB 管道写满死锁或子进程拉起守护进程继承 FD 导致无限挂起。
                let stdout = child.stdout.take().ok_or_else(unavailable)?;
                let stderr = child.stderr.take().ok_or_else(unavailable)?;
                let (out_tx, out_rx) = std::sync::mpsc::sync_channel(1);
                let (err_tx, err_rx) = std::sync::mpsc::sync_channel(1);
                let _ = std::thread::Builder::new()
                    .name("secret-tool-stdout".into())
                    .spawn(move || {
                        let mut buf = Zeroizing::new(Vec::new());
                        let ok = stdout.take(8193).read_to_end(&mut buf).is_ok();
                        let _ = out_tx.send(ok.then_some(buf));
                    });
                let _ = std::thread::Builder::new()
                    .name("secret-tool-stderr".into())
                    .spawn(move || {
                        let mut buf = Zeroizing::new(Vec::new());
                        let ok = stderr.take(4097).read_to_end(&mut buf).is_ok();
                        let _ = err_tx.send(ok.then_some(buf));
                    });
                let mut stdin = child.stdin.take().ok_or_else(unavailable)?;
                if let Some(value) = value {
                    stdin.write_all(&value).map_err(|_| unavailable())?;
                }
                drop(stdin);
                let deadline = Instant::now() + Duration::from_secs(30);
                let status = loop {
                    if let Some(status) = child.try_wait().map_err(|_| unavailable())? {
                        break status;
                    }
                    if Instant::now() >= deadline {
                        return Err(unavailable());
                    }
                    std::thread::sleep(Duration::from_millis(25));
                };
                // 进程已退出，管道余量应毫秒级可读；限制至 500ms 避免拉起的密钥环守护进程继承 FD 导致空等 30 秒。
                let drain = deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(500))
                    .max(Duration::from_millis(100));
                let output = out_rx
                    .recv_timeout(drain)
                    .ok()
                    .flatten()
                    .ok_or_else(unavailable)?;
                let drain = deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(500))
                    .max(Duration::from_millis(100));
                // libsecret无匹配时返回1且无stderr；真正钱包错误会写stderr。
                // 错误正文只在有界清零缓冲中判断是否为空，不送入日志或UI。
                let errors = err_rx
                    .recv_timeout(drain)
                    .ok()
                    .flatten()
                    .ok_or_else(unavailable)?;
                if output.len() > 8192
                    || errors.len() > 4096
                    || !accepted(
                        &operation,
                        status.code(),
                        output.is_empty(),
                        errors.is_empty(),
                    )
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn absent_entry_is_distinct_from_wallet_errors_and_signals() {
        for operation in ["lookup", "clear"] {
            assert!(accepted(operation, Some(1), true, true));
            assert!(!accepted(operation, Some(1), true, false));
            assert!(!accepted(operation, Some(1), false, true));
            assert!(!accepted(operation, None, true, true));
            assert!(!accepted(operation, Some(2), true, true));
        }
        assert!(!accepted("store", Some(1), true, true));
        assert!(accepted("store", Some(0), true, true));
        assert!(!accepted("store", Some(0), true, false));
    }

    #[tokio::test]
    #[ignore = "需当前桌面钱包；仅创建并清理独立随机诊断条目，不访问账号凭据"]
    async fn desktop_wallet_roundtrip() {
        let scope = format!(
            "electron-wallet-diagnostic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        for site in Site::ALL {
            let sample = b"synthetic-wallet-diagnostic-not-an-account";
            assert!(
                scoped_secret(site, "clear", None, &scope).await.is_ok(),
                "wallet_empty_clear_failed"
            );
            assert!(
                scoped_secret(site, "lookup", None, &scope)
                    .await
                    .is_ok_and(|value| value.is_empty()),
                "wallet_empty_lookup_failed"
            );
            let stored = scoped_secret(site, "store", Some(sample), &scope).await;
            let found = if stored.is_ok() {
                scoped_secret(site, "lookup", None, &scope).await
            } else {
                Err(unavailable())
            };
            let cleared = scoped_secret(site, "clear", None, &scope).await;
            assert!(stored.is_ok(), "wallet_store_unavailable");
            assert!(
                found.as_ref().is_ok_and(|value| value.as_slice() == sample),
                "wallet_roundtrip_failed"
            );
            assert!(cleared.is_ok(), "wallet_cleanup_failed");
        }
    }
}
