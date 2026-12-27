//! 只读当前进程的实际可执行文件；不接受路径，也不依赖启动路径仍指向原文件。
use crate::core::AppError;
use std::sync::OnceLock;

#[cfg(any(target_os = "linux", target_os = "windows", test))]
use {sha2::Digest, std::io::Read};

#[cfg(any(target_os = "linux", target_os = "windows", test))]
#[cfg(not(debug_assertions))]
const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;
// 开发worker包含调试符号；普通Release仍保留原256MiB上限。
#[cfg(all(
    any(target_os = "linux", target_os = "windows", test),
    debug_assertions
))]
const MAX_BINARY_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningBuild {
    pub version: String,
    pub sha256: String,
    pub bytes: u64,
}

static IDENTITY: OnceLock<RunningBuild> = OnceLock::new();
static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub async fn running_build() -> Result<RunningBuild, AppError> {
    if let Some(identity) = IDENTITY.get() {
        return Ok(identity.clone());
    }
    let permit = SLOT
        .try_acquire()
        .map_err(|_| AppError::new("build_identity_busy", "正在读取程序标识，请稍后重试"))?;
    crate::runtime::spawn_blocking(move || {
        let _permit = permit;
        if let Some(identity) = IDENTITY.get() {
            return Ok(identity.clone());
        }
        let identity = read_running_build()?;
        let _ = IDENTITY.set(identity.clone());
        Ok(identity)
    })
    .await
    .map_err(|_| unavailable())?
}

fn unavailable() -> AppError {
    AppError::new("build_identity_unavailable", "无法读取运行程序标识")
}

fn read_running_build() -> Result<RunningBuild, AppError> {
    #[cfg(target_os = "linux")]
    let file = std::fs::File::open("/proc/self/exe").map_err(|_| unavailable())?;
    #[cfg(target_os = "windows")]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        let exe = std::env::current_exe().map_err(|_| unavailable())?;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .open(exe)
            .map_err(|_| unavailable())?
    };
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let before = file.metadata().map_err(|_| unavailable())?;
        if !before.is_file() {
            return Err(unavailable());
        }
        let sha256 = digest_exact(&file, before.len())?;
        let after = file.metadata().map_err(|_| unavailable())?;
        if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
            return Err(unavailable());
        }
        Ok(RunningBuild {
            version: env!("CARGO_PKG_VERSION").into(),
            sha256,
            bytes: before.len(),
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    Err(unavailable())
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn digest_exact(reader: impl Read, expected: u64) -> Result<String, AppError> {
    if !(1..=MAX_BINARY_BYTES).contains(&expected) {
        return Err(unavailable());
    }
    let mut reader = reader.take(expected + 1);
    let mut digest = sha2::Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0;
    loop {
        let count = match reader.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            result => result.map_err(|_| unavailable())?,
        };
        if count == 0 {
            break;
        }
        total += count as u64;
        digest.update(&buffer[..count]);
    }
    if total != expected {
        return Err(unavailable());
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_symbol_budget_does_not_expand_release_identity_reads() {
        struct Probe<'a>(&'a std::cell::Cell<bool>);
        impl Read for Probe<'_> {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                self.0.set(true);
                Err(std::io::Error::other("fixture"))
            }
        }
        let read = std::cell::Cell::new(false);
        assert!(digest_exact(Probe(&read), 256 * 1024 * 1024 + 1).is_err());
        assert_eq!(read.get(), cfg!(debug_assertions));
    }

    #[test]
    fn exact_running_file_digest_is_full_sha256() {
        assert_eq!(
            digest_exact(&b"abc"[..], 3).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn short_or_growing_file_never_produces_an_identity() {
        for expected in [1, 2, 4] {
            assert!(digest_exact(&b"abc"[..], expected).is_err());
        }
    }

    #[test]
    fn empty_or_oversized_metadata_is_rejected_without_reading() {
        struct MustNotRead;
        impl Read for MustNotRead {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                panic!("越界元数据不得读取正文");
            }
        }
        for expected in [0, MAX_BINARY_BYTES + 1, u64::MAX] {
            assert!(digest_exact(MustNotRead, expected).is_err());
        }
    }

    #[test]
    fn reader_error_is_sanitized_and_not_returned_as_a_digest() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("private-path-and-system-error"))
            }
        }
        let error = digest_exact(Failed, 1).unwrap_err();
        assert_eq!(error.code, "build_identity_unavailable");
        assert!(!error.message.contains("private"));
    }

    #[test]
    fn interrupted_fragmented_reads_produce_the_same_identity() {
        struct Fragmented {
            interrupted: bool,
            body: &'static [u8],
        }
        impl Read for Fragmented {
            fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
                if !self.interrupted {
                    self.interrupted = true;
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                if self.body.is_empty() {
                    return Ok(0);
                }
                output[0] = self.body[0];
                self.body = &self.body[1..];
                Ok(1)
            }
        }
        assert_eq!(
            digest_exact(
                Fragmented {
                    interrupted: false,
                    body: b"abc"
                },
                3
            )
            .unwrap(),
            digest_exact(&b"abc"[..], 3).unwrap()
        );
    }
}
