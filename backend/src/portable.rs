//! Windows 单文件便携版自解压与缓存复用核心（跨平台可单测）。
//! 格式：[原生 launcher PE][zlib 压缩的 AWPE0001 归档流][64 字节 AWPORT01 尾标]。
use flate2::read::ZlibDecoder;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const RUNTIME_DIR_NAME: &str = "io.github.ChasYuan.animewallpaper.portable-runtime";
pub const TRAILER_MAGIC: &[u8; 8] = b"AWPORT01";
pub const ARCHIVE_MAGIC: &[u8; 8] = b"AWPE0001";
pub const TRAILER_SIZE: u64 = 64;

const READY_MARKER: &str = ".portable-ready.v1";
const APP_EXE_REL: &str = "animewallpapers.exe";
const WORKER_EXE_REL: &str = "resources/app/worker/desktop-worker.exe";
const MAX_ARCHIVE_FILES: usize = 1024;
const MAX_PATH_BYTES: usize = 240;
const MAX_SINGLE_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_COMPRESSED_BYTES: u64 = 512 * 1024 * 1024;

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trailer {
    pub payload_offset: u64,
    pub payload_size: u64,
    pub unpacked_bytes: u64,
    pub payload_sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedRuntime {
    pub runtime_dir: PathBuf,
    pub app_exe: PathBuf,
    pub worker_exe: PathBuf,
    pub payload_sha256: String,
    pub unpacked_bytes: u64,
    pub extracted: bool,
}

pub fn default_runtime_base() -> PathBuf {
    if let Some(raw) = std::env::var_os("ANIMEWALLPAPER_PORTABLE_RUNTIME_DIR")
        && !raw.is_empty()
    {
        let candidate = PathBuf::from(raw);
        if candidate.is_absolute() {
            return candidate;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("APPDATA").filter(|v| !v.is_empty()))
        {
            return PathBuf::from(base).join(RUNTIME_DIR_NAME);
        }
    }
    std::env::temp_dir().join(RUNTIME_DIR_NAME)
}

pub fn read_trailer(file: &mut File) -> Result<Trailer, String> {
    let file_len = file
        .metadata()
        .map_err(|_| "无法读取便携程序文件元数据".to_string())?
        .len();
    if file_len < TRAILER_SIZE {
        return Err("便携程序文件不完整（缺少校验尾标）".into());
    }
    file.seek(SeekFrom::End(-(TRAILER_SIZE as i64)))
        .map_err(|_| "无法定位便携程序校验尾标".to_string())?;
    let mut raw = [0u8; TRAILER_SIZE as usize];
    file.read_exact(&mut raw)
        .map_err(|_| "无法读取便携程序校验尾标".to_string())?;
    if &raw[..8] != TRAILER_MAGIC {
        return Err("便携程序未包含有效内嵌运行时".into());
    }
    let payload_offset = u64::from_le_bytes(raw[8..16].try_into().unwrap());
    let payload_size = u64::from_le_bytes(raw[16..24].try_into().unwrap());
    let unpacked_bytes = u64::from_le_bytes(raw[24..32].try_into().unwrap());
    let mut payload_sha256 = [0u8; 32];
    payload_sha256.copy_from_slice(&raw[32..64]);

    let end = payload_offset
        .checked_add(payload_size)
        .and_then(|v| v.checked_add(TRAILER_SIZE))
        .ok_or_else(|| "便携程序负载偏移溢出".to_string())?;
    if payload_offset == 0
        || payload_size == 0
        || payload_size > MAX_COMPRESSED_BYTES
        || unpacked_bytes == 0
        || unpacked_bytes > MAX_UNPACKED_BYTES
        || end != file_len
    {
        return Err("便携程序负载尺寸或边界校验失败".into());
    }
    Ok(Trailer {
        payload_offset,
        payload_size,
        unpacked_bytes,
        payload_sha256,
    })
}

pub fn extract_or_reuse(
    exe_path: &Path,
    runtime_base: &Path,
    version: &str,
) -> Result<PreparedRuntime, String> {
    let mut exe_file =
        File::open(exe_path).map_err(|_| "无法打开当前便携可执行文件".to_string())?;
    let trailer = read_trailer(&mut exe_file)?;
    let hex_sha = hex_encode(&trailer.payload_sha256);

    ensure_safe_dir(runtime_base)?;
    let safe_version: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        .take(32)
        .collect();
    let dir_name = format!(
        "v{}-{}",
        if safe_version.is_empty() {
            "0"
        } else {
            &safe_version
        },
        &hex_sha[..16]
    );
    let runtime_dir = runtime_base.join(&dir_name);

    if is_ready_runtime(&runtime_dir, &hex_sha) {
        return Ok(PreparedRuntime {
            app_exe: runtime_dir.join(APP_EXE_REL),
            worker_exe: runtime_dir.join(WORKER_EXE_REL),
            runtime_dir,
            payload_sha256: hex_sha,
            unpacked_bytes: trailer.unpacked_bytes,
            extracted: false,
        });
    }

    if runtime_dir.exists() || fs::symlink_metadata(&runtime_dir).is_ok() {
        remove_incomplete_dir(&runtime_dir)?;
    }

    let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    let staging_dir = runtime_base.join(format!(".staging-{}-{seq}", std::process::id()));
    let mut guard = StagingGuard::create(&staging_dir)?;

    extract_verified_payload(&mut exe_file, &trailer, &staging_dir)?;

    if !is_regular_non_empty(&staging_dir.join(APP_EXE_REL))
        || !is_regular_non_empty(&staging_dir.join(WORKER_EXE_REL))
    {
        return Err("便携程序缺少核心运行文件，已中止启动".into());
    }

    write_ready_marker(&staging_dir, &hex_sha)?;

    match fs::rename(&staging_dir, &runtime_dir) {
        Ok(()) => {
            guard.disarm();
            cleanup_stale_runtimes(runtime_base, &dir_name);
            Ok(PreparedRuntime {
                app_exe: runtime_dir.join(APP_EXE_REL),
                worker_exe: runtime_dir.join(WORKER_EXE_REL),
                runtime_dir,
                payload_sha256: hex_sha,
                unpacked_bytes: trailer.unpacked_bytes,
                extracted: true,
            })
        }
        Err(_) if is_ready_runtime(&runtime_dir, &hex_sha) => {
            // 并发双击时另一实例已完成原子提交；清理本实例临时目录并直接复用。
            drop(guard);
            Ok(PreparedRuntime {
                app_exe: runtime_dir.join(APP_EXE_REL),
                worker_exe: runtime_dir.join(WORKER_EXE_REL),
                runtime_dir,
                payload_sha256: hex_sha,
                unpacked_bytes: trailer.unpacked_bytes,
                extracted: false,
            })
        }
        Err(_) => {
            Err("无法提交便携运行时目录，请检查本地磁盘权限或关闭正在运行的同版本实例".into())
        }
    }
}

struct Sha256Reader<R> {
    inner: R,
    hasher: Sha256,
    bytes: u64,
}

impl<R: Read> Sha256Reader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(self) -> ([u8; 32], u64) {
        let digest = self.hasher.finalize();
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        (out, self.bytes)
    }
}

impl<R: Read> Read for Sha256Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.bytes = self.bytes.saturating_add(n as u64);
        }
        Ok(n)
    }
}

struct StagingGuard {
    path: PathBuf,
    armed: bool,
}

impl StagingGuard {
    fn create(path: &Path) -> Result<Self, String> {
        crate::platform::files::private_dir_builder()
            .create(path)
            .map_err(|_| "无法创建便携解压临时目录".to_string())?;
        Ok(Self {
            path: path.to_path_buf(),
            armed: true,
        })
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn extract_verified_payload(
    exe_file: &mut File,
    trailer: &Trailer,
    staging_dir: &Path,
) -> Result<(), String> {
    exe_file
        .seek(SeekFrom::Start(trailer.payload_offset))
        .map_err(|_| "无法定位便携负载起始位置".to_string())?;
    let bounded = exe_file.take(trailer.payload_size);
    let hashing = Sha256Reader::new(bounded);
    let mut decoder = ZlibDecoder::new(hashing);

    let mut magic = [0u8; 8];
    decoder
        .read_exact(&mut magic)
        .map_err(|_| "无法读取便携归档文件头（文件可能损坏）".to_string())?;
    if &magic != ARCHIVE_MAGIC {
        return Err("便携归档格式不受支持或已损坏".into());
    }

    let mut count = 0usize;
    let mut total_unpacked = 0u64;
    let mut copy_buf = vec![0u8; 64 * 1024];
    loop {
        let mut len_buf = [0u8; 4];
        decoder
            .read_exact(&mut len_buf)
            .map_err(|_| "便携归档条目意外截断".to_string())?;
        let path_len = u32::from_le_bytes(len_buf) as usize;
        if path_len == 0 {
            break;
        }
        count += 1;
        if count > MAX_ARCHIVE_FILES || path_len > MAX_PATH_BYTES {
            return Err("便携归档条目数量或路径超出安全上限".into());
        }
        let mut path_bytes = vec![0u8; path_len];
        decoder
            .read_exact(&mut path_bytes)
            .map_err(|_| "无法读取便携归档条目路径".to_string())?;
        let rel_path = std::str::from_utf8(&path_bytes)
            .map_err(|_| "便携归档包含非法 UTF-8 路径".to_string())?;
        let target = safe_join(staging_dir, rel_path)?;

        let mut size_buf = [0u8; 8];
        decoder
            .read_exact(&mut size_buf)
            .map_err(|_| "无法读取便携归档条目长度".to_string())?;
        let file_len = u64::from_le_bytes(size_buf);
        if file_len > MAX_SINGLE_FILE_BYTES {
            return Err("便携归档单个文件超出安全上限".into());
        }
        total_unpacked = total_unpacked
            .checked_add(file_len)
            .ok_or_else(|| "便携归档总大小溢出".to_string())?;
        if total_unpacked > trailer.unpacked_bytes || total_unpacked > MAX_UNPACKED_BYTES {
            return Err("便携归档解压大小超出校验声明".into());
        }

        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|_| "无法创建便携运行时子目录".to_string())?;
        }
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|_| "无法写入便携运行时文件（存在重复路径或权限受限）".to_string())?;
        let mut remaining = file_len;
        while remaining > 0 {
            let chunk = (remaining as usize).min(copy_buf.len());
            decoder
                .read_exact(&mut copy_buf[..chunk])
                .map_err(|_| "便携归档文件内容意外截断".to_string())?;
            out.write_all(&copy_buf[..chunk])
                .map_err(|_| "写入便携运行时文件失败（磁盘空间可能不足）".to_string())?;
            remaining -= chunk as u64;
        }
    }

    if total_unpacked != trailer.unpacked_bytes {
        return Err("便携归档解压字节数与校验声明不一致".into());
    }
    // 读尽 zlib 尾部（Adler-32）与所有剩余压缩字节，保证 SHA-256 覆盖完整 payload_size。
    let mut trailing = [0u8; 64];
    if decoder
        .read(&mut trailing)
        .map_err(|_| "便携归档压缩校验失败".to_string())?
        != 0
    {
        return Err("便携归档末尾包含未声明数据".into());
    }
    let mut hashing = decoder.into_inner();
    let mut drain = [0u8; 1024];
    while hashing
        .read(&mut drain)
        .map_err(|_| "读取便携负载余量失败".to_string())?
        > 0
    {}
    let (actual_sha, read_bytes) = hashing.finish();
    if read_bytes != trailer.payload_size || actual_sha != trailer.payload_sha256 {
        return Err("便携程序完整性校验失败（SHA-256 不匹配），请重新下载完整安装包".into());
    }
    Ok(())
}

pub fn safe_join(base: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty()
        || rel.len() > MAX_PATH_BYTES
        || rel.starts_with('/')
        || rel.ends_with('/')
        || rel.contains('\\')
        || rel.contains('\0')
        || rel.contains(':')
    {
        return Err("便携归档包含非法路径".into());
    }
    let mut out = base.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(' ')
            || part.ends_with('.')
            || part.chars().any(|c| c.is_control())
            || is_windows_reserved_name(part)
        {
            return Err("便携归档包含非法路径片段".into());
        }
        out.push(part);
    }
    Ok(out)
}

fn is_windows_reserved_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("");
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn ensure_safe_dir(path: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("便携运行时基目录路径不安全（不能为符号链接或文件）".into());
        }
    } else {
        fs::create_dir_all(path).map_err(|_| "无法创建便携运行时缓存目录".to_string())?;
    }
    if !crate::platform::files::is_canonical_non_symlink(path).unwrap_or(false) {
        return Err("便携运行时基目录祖先路径包含符号链接或挂载点".into());
    }
    Ok(())
}

fn is_regular_non_empty(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| !meta.file_type().is_symlink() && meta.is_file() && meta.len() > 0)
        .unwrap_or(false)
}

fn is_ready_runtime(runtime_dir: &Path, expected_sha: &str) -> bool {
    let Ok(meta) = fs::symlink_metadata(runtime_dir) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return false;
    }
    if !crate::platform::files::is_canonical_non_symlink(runtime_dir).unwrap_or(false) {
        return false;
    }
    let marker_path = runtime_dir.join(READY_MARKER);
    let Ok(marker_meta) = fs::symlink_metadata(&marker_path) else {
        return false;
    };
    if marker_meta.file_type().is_symlink() || !marker_meta.is_file() || marker_meta.len() > 128 {
        return false;
    }
    let Ok(content) = fs::read_to_string(&marker_path) else {
        return false;
    };
    content.trim() == expected_sha
        && is_regular_non_empty(&runtime_dir.join(APP_EXE_REL))
        && is_regular_non_empty(&runtime_dir.join(WORKER_EXE_REL))
}

fn write_ready_marker(staging_dir: &Path, hex_sha: &str) -> Result<(), String> {
    let mut file = File::create(staging_dir.join(READY_MARKER))
        .map_err(|_| "无法写入便携运行时就绪标记".to_string())?;
    file.write_all(hex_sha.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.sync_all())
        .map_err(|_| "无法刷新便携运行时就绪标记".to_string())
}

fn remove_incomplete_dir(path: &Path) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("便携运行时目标路径被非目录或符号链接占用，已停止覆盖".into());
    }
    fs::remove_dir_all(path)
        .map_err(|_| "旧残缺便携运行时目录正在被占用，请关闭已运行实例后重试".to_string())
}

fn cleanup_stale_runtimes(base: &Path, active_name: &str) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str == active_name {
            continue;
        }
        if !(name_str.starts_with('v') || name_str.starts_with(".staging-")) {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && !meta.file_type().is_symlink()
            && meta.is_dir()
        {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::ZlibEncoder};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-portable-test-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            crate::platform::files::remove_test_dir(&self.0);
        }
    }

    fn build_bundle(entries: &[(&str, &[u8])]) -> (Vec<u8>, [u8; 32], u64) {
        let mut raw = Vec::new();
        raw.extend_from_slice(ARCHIVE_MAGIC);
        let mut unpacked = 0u64;
        for (path, body) in entries {
            raw.extend_from_slice(&(path.len() as u32).to_le_bytes());
            raw.extend_from_slice(path.as_bytes());
            raw.extend_from_slice(&(body.len() as u64).to_le_bytes());
            raw.extend_from_slice(body);
            unpacked += body.len() as u64;
        }
        raw.extend_from_slice(&0u32.to_le_bytes());
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&raw).unwrap();
        let compressed = encoder.finish().unwrap();
        let digest = Sha256::digest(&compressed);
        let mut sha = [0u8; 32];
        sha.copy_from_slice(&digest);

        let stub = b"MZ-STUB-FIXTURE-0123456789";
        let mut exe = Vec::new();
        exe.extend_from_slice(stub);
        exe.extend_from_slice(&compressed);
        exe.extend_from_slice(TRAILER_MAGIC);
        exe.extend_from_slice(&(stub.len() as u64).to_le_bytes());
        exe.extend_from_slice(&(compressed.len() as u64).to_le_bytes());
        exe.extend_from_slice(&unpacked.to_le_bytes());
        exe.extend_from_slice(&sha);
        (exe, sha, unpacked)
    }

    #[test]
    fn extracts_verifies_caches_and_cleans_stale_runtimes_without_touching_foreign_dirs() {
        let temp = TempDir::new("ok");
        let exe_path = temp.0.join("animewallpapers-1.0.18-win32-x64-portable.exe");
        let cache = temp.0.join("cache");
        let stale = cache.join("v1.0.17-0000000000000000");
        let foreign = cache.join("user-note");
        fs::create_dir_all(&stale).unwrap();
        fs::create_dir_all(&foreign).unwrap();
        fs::write(stale.join("old.bin"), b"old").unwrap();
        fs::write(foreign.join("keep.txt"), b"keep").unwrap();

        let (bytes, sha, unpacked) = build_bundle(&[
            (APP_EXE_REL, b"MZ-electron-fixture"),
            (WORKER_EXE_REL, b"MZ-worker-fixture"),
            ("resources/app/desktop/main.cjs", b"module.exports = {};"),
        ]);
        fs::write(&exe_path, &bytes).unwrap();

        let first = extract_or_reuse(&exe_path, &cache, "1.0.18").unwrap();
        assert!(first.extracted);
        assert_eq!(first.payload_sha256, hex_encode(&sha));
        assert_eq!(first.unpacked_bytes, unpacked);
        assert_eq!(fs::read(&first.app_exe).unwrap(), b"MZ-electron-fixture");
        assert_eq!(fs::read(&first.worker_exe).unwrap(), b"MZ-worker-fixture");
        assert!(!stale.exists(), "旧版本运行时缓存应自动清理");
        assert_eq!(
            fs::read(foreign.join("keep.txt")).unwrap(),
            b"keep",
            "无关目录必须原样保留"
        );

        let second = extract_or_reuse(&exe_path, &cache, "1.0.18").unwrap();
        assert!(!second.extracted, "二次启动必须命中缓存秒开");
        assert_eq!(second.runtime_dir, first.runtime_dir);
    }

    #[test]
    fn rejects_tampered_payload_and_leaves_no_staging_dir() {
        let temp = TempDir::new("tampered");
        let exe_path = temp.0.join("tampered.exe");
        let cache = temp.0.join("cache");
        let (mut bytes, _, _) = build_bundle(&[
            (APP_EXE_REL, b"MZ-electron-fixture"),
            (WORKER_EXE_REL, b"MZ-worker-fixture"),
        ]);
        let mid = bytes.len() - (TRAILER_SIZE as usize) - 2;
        bytes[mid] ^= 0xFF;
        fs::write(&exe_path, &bytes).unwrap();

        assert!(extract_or_reuse(&exe_path, &cache, "1.0.18").is_err());
        let entries: Vec<_> = fs::read_dir(&cache).unwrap().collect();
        assert!(entries.is_empty(), "校验失败不能留下半成品目录");
    }

    #[test]
    fn rejects_path_traversal_reserved_names_and_missing_core_binaries() {
        let temp = TempDir::new("unsafe");
        let cache = temp.0.join("cache");
        for bad_path in [
            "../outside.txt",
            "/absolute.txt",
            "a\\b.txt",
            "C:evil.txt",
            "dir/./file",
            "CON.txt",
            "dir/NUL",
            "trailing.",
        ] {
            assert!(safe_join(&cache, bad_path).is_err(), "{bad_path}");
            let exe_path = temp.0.join("bad.exe");
            let (bytes, _, _) = build_bundle(&[
                (APP_EXE_REL, b"MZ"),
                (WORKER_EXE_REL, b"MZ"),
                (bad_path, b"evil"),
            ]);
            fs::write(&exe_path, &bytes).unwrap();
            assert!(extract_or_reuse(&exe_path, &cache, "1.0.18").is_err());
            assert!(!temp.0.join("outside.txt").exists());
        }

        let missing_core = temp.0.join("missing.exe");
        let (bytes, _, _) = build_bundle(&[("README.txt", b"only-readme")]);
        fs::write(&missing_core, &bytes).unwrap();
        assert!(extract_or_reuse(&missing_core, &cache, "1.0.18").is_err());
    }
}
