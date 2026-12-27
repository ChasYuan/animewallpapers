//! 全新专属数据库的暖文件启动预检开销；不接触日常数据，不把结果当冷启动／GUI预算。
use anime_wallpaper::{core::Rating, storage::Database};
use rusqlite::Connection;
use serde_json::json;
use std::{fs, io::Write, path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = PathBuf::from(std::env::args().nth(1).ok_or("需要全新输出目录")?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&output)?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(&output)?;
    }
    let mut cases = Vec::new();
    for mib in [1, 32, 61] {
        let folder = output.join(format!("payload-{mib}MiB"));
        fs::create_dir(&folder)?;
        let path = folder.join("database.sqlite3");
        drop(Database::open(&path).map_err(|error| std::io::Error::other(error.code))?);
        let mut connection = Connection::open(&path)?;
        connection.execute_batch("PRAGMA journal_mode=DELETE; CREATE TABLE startup_payload(id INTEGER PRIMARY KEY,body BLOB NOT NULL); UPDATE settings SET rating='safe';")?;
        let tx = connection.transaction()?;
        for _ in 0..mib {
            tx.execute(
                "INSERT INTO startup_payload(body) VALUES(zeroblob(1048576))",
                [],
            )?;
        }
        tx.commit()?;
        drop(connection);
        let bytes = fs::metadata(&path)?.len();
        if bytes > 64 * 1024 * 1024 {
            return Err("unexpected_fixture_size".into());
        }
        let mut elapsed = Vec::new();
        for _ in 0..3 {
            let connection = Connection::open(&path)?;
            connection.execute_batch("PRAGMA journal_mode=DELETE;")?;
            drop(connection);
            for suffix in ["-wal", "-shm", "-journal"] {
                if folder.join(format!("database.sqlite3{suffix}")).exists() {
                    return Err("unexpected_sidecar".into());
                }
            }
            let began = Instant::now();
            let database =
                Database::open(&path).map_err(|error| std::io::Error::other(error.code))?;
            elapsed.push(began.elapsed().as_secs_f64() * 1000.);
            if database
                .settings()
                .map_err(|error| std::io::Error::other(error.code))?
                .rating
                != Rating::Safe
            {
                return Err("settings_changed".into());
            }
            drop(database);
            let connection = Connection::open(&path)?;
            let count: i64 = connection.query_row(
                "SELECT sum(length(body)) FROM startup_payload",
                [],
                |row| row.get(0),
            )?;
            let valid: String =
                connection.pragma_query_value(None, "quick_check", |row| row.get(0))?;
            if count != i64::from(mib) * 1048576 || valid != "ok" {
                return Err("business_or_integrity_changed".into());
            }
            let mut statement =
                connection.prepare("SELECT body FROM startup_payload ORDER BY id")?;
            for body in statement.query_map([], |row| row.get::<_, Vec<u8>>(0))? {
                let body = body?;
                if body.len() != 1048576 || body.iter().any(|byte| *byte != 0) {
                    return Err("payload_bytes_changed".into());
                }
            }
        }
        cases.push(json!({"payloadMiB":mib,"sourceBytes":bytes,"openMs":elapsed,"businessBytesPreserved":true,"samples":3}));
    }
    let report = json!({"schemaVersion":1,"passed":true,"cases":cases,"limits":["当前Linux、暖文件、每规模3次、独立合成数据库。","仅Database::open含私有副本校验与正常打开；不含GUI／全进程／冷磁盘，不冻结性能预算。","没有源站、账号、日常数据或宿主设置操作；原始库保留专属目录。"]});
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join("report.json"))?;
    file.write_all(serde_json::to_string_pretty(&report)?.as_bytes())?;
    file.sync_all()?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}
