//! 专属合成库的缓存对照子进程；缓存状态由外层工具准备和观测，不操作系统配置。
use anime_wallpaper::{core::Rating, storage::Database};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

fn root(value: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = PathBuf::from(value);
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../.tools/runtime")
        .canonicalize()?;
    if !path.is_absolute()
        || path.canonicalize()? != path
        || path.parent() != Some(runtime.as_path())
        || !path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("startup-cache-"))
    {
        return Err("dedicated_startup_cache_root_required".into());
    }
    Ok(path)
}
fn payload(row: u64) -> Vec<u8> {
    let mut state = row.wrapping_add(1).wrapping_mul(0x9e3779b97f4a7c15);
    let mut body = Vec::with_capacity(1048576);
    for _ in 0..1048576 / 8 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        body.extend_from_slice(&state.to_le_bytes());
    }
    body
}
fn verify(path: &Path, mib: u32) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::open(path)?;
    let integrity: String = connection.pragma_query_value(None, "quick_check", |row| row.get(0))?;
    let count: u32 =
        connection.query_row("SELECT count(*) FROM startup_payload", [], |row| row.get(0))?;
    if integrity != "ok" || count != mib {
        return Err("cache_fixture_integrity_changed".into());
    }
    let mut statement = connection.prepare("SELECT id,body FROM startup_payload ORDER BY id")?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, u32>(0)?, row.get::<_, Vec<u8>>(1)?))
    })? {
        let (id, body) = row?;
        if body != payload(u64::from(id)) {
            return Err("cache_fixture_payload_changed".into());
        }
    }
    Ok(())
}
fn run() -> Result<Value, Box<dyn std::error::Error>> {
    let args = std::env::args().collect::<Vec<_>>();
    if args.len() != 4 {
        return Err("expected_prepare_or_open_root_and_mib".into());
    }
    let root = root(&args[2])?;
    let mib: u32 = args[3].parse()?;
    if ![1, 32, 61].contains(&mib) {
        return Err("unsupported_cache_fixture_scale".into());
    }
    let folder = root.join(format!("payload-{mib}MiB"));
    let path = folder.join("database.sqlite3");
    let mut elapsed = None;
    match args[1].as_str() {
        "prepare" => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new().mode(0o700).create(&folder)?;
            }
            #[cfg(not(unix))]
            {
                fs::create_dir(&folder)?;
            }
            drop(Database::open(&path).map_err(|error| std::io::Error::other(error.code))?);
            let mut connection = Connection::open(&path)?;
            connection.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE startup_payload(id INTEGER PRIMARY KEY,body BLOB NOT NULL); UPDATE settings SET rating='safe';")?;
            let tx = connection.transaction()?;
            for id in 1..=mib {
                tx.execute(
                    "INSERT INTO startup_payload(id,body) VALUES(?1,?2)",
                    rusqlite::params![id, payload(u64::from(id))],
                )?;
            }
            tx.commit()?;
            drop(connection);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            }
            fs::File::open(&path)?.sync_all()?;
        }
        "open" => {
            if fs::symlink_metadata(&path)?.file_type().is_symlink() || path.canonicalize()? != path
            {
                return Err("cache_fixture_path_changed".into());
            }
            let began = Instant::now();
            let database =
                Database::open(&path).map_err(|error| std::io::Error::other(error.code))?;
            elapsed = Some(began.elapsed().as_secs_f64() * 1000.);
            if database
                .settings()
                .map_err(|error| std::io::Error::other(error.code))?
                .rating
                != Rating::Safe
            {
                return Err("cache_fixture_settings_changed".into());
            }
            drop(database);
        }
        _ => return Err("unsupported_cache_probe_operation".into()),
    }
    let bytes = fs::metadata(&path)?.len();
    if bytes > 64 * 1024 * 1024 {
        return Err("cache_fixture_size_budget".into());
    }
    verify(&path, mib)?;
    if fs::read_dir(&folder)?.count() != 1 {
        return Err("cache_fixture_sidecar_or_temporary_residue".into());
    }
    Ok(
        json!({"passed":true,"payloadMiB":mib,"sourceBytes":bytes,"openMs":elapsed,"settingsSafe":true,"payloadBytesPreserved":true,"integrity":"ok","sidecarAndTemporaryResidue":false,"sourceSha256":format!("{:x}",Sha256::digest(include_str!("startup_cache_probe.rs").as_bytes()))}),
    )
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", run()?);
    Ok(())
}
