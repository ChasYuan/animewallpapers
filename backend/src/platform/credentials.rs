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
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (site, value, purpose);
        Err(unavailable())
    }
    #[cfg(target_os = "windows")]
    {
        let operation = operation.to_owned();
        let purpose = purpose.to_owned();
        let value = value.map(|bytes| Zeroizing::new(bytes.to_vec()));
        tokio::task::spawn_blocking(move || windows_secret(site, &operation, value, &purpose))
            .await
            .map_err(|_| unavailable())?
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

#[cfg(target_os = "windows")]
fn windows_secret(
    site: Site,
    operation: &str,
    value: Option<Zeroizing<Vec<u8>>>,
    purpose: &str,
) -> Result<Zeroizing<Vec<u8>>, AppError> {
    use std::ffi::OsStr;
    use windows_sys::Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
            CredReadW, CredWriteW,
        },
    };
    // Windows 通用凭据 blob 上限为 CRED_MAX_CREDENTIAL_BLOB_SIZE (5 * 512 = 2560 字节)。
    const MAX_WIN_CRED_BYTES: usize = 2560;
    let target_str = format!(
        "io.github.ChasYuan.animewallpaper/{purpose}/{}",
        site.name()
    );
    let mut target =
        crate::platform::files::to_wide_null(OsStr::new(&target_str)).map_err(|_| unavailable())?;
    match operation {
        "lookup" => {
            let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: target 为 NUL 结尾 UTF-16，ptr 接收系统分配的 CREDENTIALW 指针，下方用 CredFree 释放。
            let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
            if ok == 0 {
                let code = unsafe { GetLastError() };
                return if code == ERROR_NOT_FOUND {
                    Ok(Zeroizing::new(Vec::new()))
                } else {
                    Err(unavailable())
                };
            }
            if ptr.is_null() {
                return Err(unavailable());
            }
            // SAFETY: CredReadW 成功且 ptr 非空，CredentialBlob 在 CredentialBlobSize 字节内可读可写，结束前清零并释放。
            let copied = unsafe {
                let cred = &*ptr;
                let len = cred.CredentialBlobSize as usize;
                let result = if len == 0 {
                    Ok(Zeroizing::new(Vec::new()))
                } else if len > MAX_WIN_CRED_BYTES || cred.CredentialBlob.is_null() {
                    Err(unavailable())
                } else {
                    let slice = std::slice::from_raw_parts_mut(cred.CredentialBlob, len);
                    let data = Zeroizing::new(slice.to_vec());
                    zeroize::Zeroize::zeroize(slice);
                    Ok(data)
                };
                CredFree(ptr.cast());
                result
            };
            copied
        }
        "store" => {
            let mut payload = value.ok_or_else(unavailable)?;
            if payload.len() > MAX_WIN_CRED_BYTES {
                return Err(unavailable());
            }
            let mut username = crate::platform::files::to_wide_null(OsStr::new(site.name()))
                .map_err(|_| unavailable())?;
            let mut comment = crate::platform::files::to_wide_null(OsStr::new("animewallpapers"))
                .map_err(|_| unavailable())?;
            let cred = CREDENTIALW {
                Flags: 0,
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                Comment: comment.as_mut_ptr(),
                LastWritten: unsafe { std::mem::zeroed() },
                CredentialBlobSize: payload.len() as u32,
                CredentialBlob: payload.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                AttributeCount: 0,
                Attributes: std::ptr::null_mut(),
                TargetAlias: std::ptr::null_mut(),
                UserName: username.as_mut_ptr(),
            };
            // SAFETY: 所有指针在本调用期间保持有效，payload 在函数返回时经 Zeroizing 自动清零。
            let ok = unsafe { CredWriteW(&cred, 0) };
            if ok != 0 {
                Ok(Zeroizing::new(Vec::new()))
            } else {
                Err(unavailable())
            }
        }
        "clear" => {
            // SAFETY: target 为有效的 NUL 结尾 UTF-16 字符串。
            let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if ok != 0 {
                Ok(Zeroizing::new(Vec::new()))
            } else {
                let code = unsafe { GetLastError() };
                if code == ERROR_NOT_FOUND {
                    Ok(Zeroizing::new(Vec::new()))
                } else {
                    Err(unavailable())
                }
            }
        }
        _ => Err(unavailable()),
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
