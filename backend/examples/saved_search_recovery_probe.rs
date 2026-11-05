//! 三条64位规则经生产快照／恢复选择及独立进程重启；只写新建的项目专属夹具。
#[cfg(target_os = "linux")]
mod probe {
    use anime_wallpaper::storage::{
        Database, Storage, snapshots::profiles::selection::controller::Controller,
    };
    use rusqlite::{Connection, OpenFlags, params};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{
        error::Error,
        fs,
        io::Write,
        path::{Path, PathBuf},
        process::Command,
    };

    type Result<T> = std::result::Result<T, Box<dyn Error>>;
    const APP: &str = "io.github.ChasYuan.animewallpaper";
    const PROTOCOL: &str = "ANIMEWALLPAPER_SAVED_SEARCH_RECOVERY_V1";
    const IDS: [i64; 3] = [
        9_007_199_254_740_995,
        9_007_199_254_740_993,
        9_007_199_254_740_994,
    ];
    const NAMES: [&str; 3] = ["恢复顺序甲", "恢复首页乙", "恢复顺序丙"];
    // 刻意保留不同JSON空白，核验恢复没有重新编码或截断查询原文。
    const SPECS: [&str; 3] = [
        "{ \"site\": \"yandere\", \"rating\": \"all\", \"page\":1, \"limit\":24, \"tags\":[\"tattoo\"], \"excludedTags\":[\"comic\"] }",
        "{\n\"site\":\"yandere\",\"rating\":\"safe\",\"page\":1,\"limit\":24,\"tags\":[\"seifuku\"],\"excludedTags\":[]\n}",
        "{\"site\":\"yandere\",\"rating\":\"all\",\"page\":1,\"limit\":24,\"tags\":[\"highres\"],\"excludedTags\":[]}",
    ];

    fn require(condition: bool, error: &'static str) -> Result<()> {
        if condition { Ok(()) } else { Err(error.into()) }
    }
    fn directory(path: &Path) -> Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)?;
        Ok(())
    }
    fn save(path: &Path, value: &Value) -> Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
    fn digest(path: &Path) -> Result<String> {
        Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
    }
    fn validate_root(root: &Path) -> Result<()> {
        let runtime = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../.tools/runtime")
            .canonicalize()?;
        require(
            root.is_absolute()
                && root.parent() == Some(runtime.as_path())
                && root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.starts_with("saved-search-recovery-")),
            "dedicated_recovery_root_required",
        )?;
        if root.exists() {
            require(root.canonicalize()? == root, "linked_recovery_root")?;
        }
        Ok(())
    }
    fn seed(root: &Path) -> Result<()> {
        drop(Database::open(&root.join("wallpaper.sqlite3")).map_err(|e| e.code)?);
        let mut db = Connection::open(root.join("wallpaper.sqlite3"))?;
        let tx = db.transaction()?;
        for index in 0..3 {
            tx.execute(
                "INSERT INTO saved_searches(search_id,name,spec,position) VALUES(?1,?2,?3,?4)",
                params![IDS[index], NAMES[index], SPECS[index], index as i64],
            )?;
        }
        tx.execute(
            "UPDATE settings SET home_search_id=?1,rating='safe' WHERE singleton=1",
            [IDS[1]],
        )?;
        tx.commit()?;
        Ok(())
    }
    fn audit(root: &Path) -> Result<Value> {
        let path = root.join("wallpaper.sqlite3");
        let database = Database::open(&path).map_err(|e| e.code)?;
        let rules = database.saved_searches().map_err(|e| e.code)?;
        require(
            rules.iter().map(|s| s.id).collect::<Vec<_>>() == IDS,
            "recovery_rule_ids_or_order_changed",
        )?;
        require(
            rules.iter().map(|s| s.is_home).collect::<Vec<_>>() == [false, true, false],
            "recovery_home_identity_changed",
        )?;
        let dto = serde_json::to_value(&rules)?;
        require(
            dto.as_array()
                .ok_or("recovery_dto")?
                .iter()
                .map(|s| s["id"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
                == IDS.map(|id| Some(id.to_string())),
            "recovery_ipc_ids_not_exact_strings",
        )?;
        let home = database
            .settings()
            .map_err(|e| e.code)?
            .home_search
            .ok_or("recovery_home_missing")?;
        require(
            home.tags == ["seifuku"]
                && home.page == 1
                && home.rating == anime_wallpaper::core::Rating::Safe,
            "recovery_home_query_changed",
        )?;
        drop(database);
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        require(
            db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? == "ok",
            "recovery_integrity",
        )?;
        require(
            db.prepare("PRAGMA foreign_key_check")?
                .query([])?
                .next()?
                .is_none(),
            "recovery_foreign_keys",
        )?;
        let rows=db.prepare("SELECT search_id,name,spec,position FROM saved_searches ORDER BY position,search_id")?
            .query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?)))?.collect::<std::result::Result<Vec<_>,_>>()?;
        require(rows.len() == 3, "recovery_rule_count")?;
        for (index, row) in rows.iter().enumerate() {
            require(
                row == &(
                    IDS[index],
                    NAMES[index].into(),
                    SPECS[index].into(),
                    index as i64,
                ),
                "recovery_raw_query_changed",
            )?;
        }
        require(
            db.query_row(
                "SELECT home_search_id FROM settings WHERE singleton=1",
                [],
                |r| r.get::<_, i64>(0),
            )? == IDS[1],
            "recovery_home_reference_changed",
        )?;
        require(
            db.query_row(
                "SELECT seq FROM sqlite_sequence WHERE name='saved_searches'",
                [],
                |r| r.get::<_, i64>(0),
            )? == IDS[0],
            "recovery_sequence_changed",
        )?;
        for table in [
            "local_favorites",
            "downloads",
            "account_mirror",
            "sync_operations",
            "view_history",
            "search_history",
        ] {
            require(
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                    r.get::<_, i64>(0)
                })? == 0,
                "recovery_unrelated_business_write",
            )?;
        }
        Ok(
            json!({"ids":IDS.map(|id|id.to_string()),"homeId":IDS[1].to_string(),"rawQueriesPreserved":true,"ipcStringIds":true,"integrity":"ok","unrelatedBusinessRows":0}),
        )
    }
    fn child(root: &Path, phase: &str) -> Result<Value> {
        validate_root(root)?;
        require(root.canonicalize()? == root, "recovery_root_changed")?;
        let fixture: Value = serde_json::from_slice(&fs::read(root.join("fixture.json"))?)?;
        require(fixture["protocol"] == PROTOCOL, "recovery_fixture_protocol")?;
        let bootstrap = root.join("data");
        let controller =
            Controller::start(&bootstrap, APP, root.join("cache")).map_err(|e| e.code)?;
        let status = controller.status().map_err(|e| e.code)?;
        let recovered = phase != "original";
        require(
            if recovered {
                status.current_profile_id.as_deref() == fixture["profileId"].as_str()
            } else {
                status.current_profile_id.is_none()
            },
            "recovery_wrong_startup_target",
        )?;
        require(
            !status.blocked && !status.pending,
            "recovery_startup_blocked",
        )?;
        let routes = controller
            .routes
            .as_ref()
            .ok_or("recovery_routes_missing")?;
        let audit = audit(&routes.data)?;
        if phase == "recovered-return" {
            let review = controller.prepare(None, false).map_err(|e| e.code)?;
            controller.confirm(&review.token).map_err(|e| e.code)?;
            require(
                controller
                    .status()
                    .map_err(|e| e.code)?
                    .next_profile_id
                    .is_none(),
                "recovery_return_not_scheduled",
            )?;
        }
        Ok(
            json!({"phase":phase,"pid":std::process::id(),"recovered":recovered,"audit":audit,"passed":true}),
        )
    }
    async fn parent(root: PathBuf) -> Result<Value> {
        validate_root(&root)?;
        // create不接管已有目录，所有后续写入均在本次夹具内。
        directory(&root)?;
        let data = root.join("data");
        directory(&data)?;
        seed(&data)?;
        let before = audit(&data)?;
        let storage = Storage::start(data.clone()).map_err(|e| e.code)?;
        let snapshots = data.join("database-snapshots");
        let snapshot = storage
            .create_snapshot(snapshots.clone())
            .await
            .map_err(|e| e.code)?;
        let snapshot_before = digest(Path::new(&snapshot.path))?;
        let profile = storage
            .create_database_recovery_profile(
                snapshots,
                data.join("recovery-profiles"),
                snapshot.manifest,
                APP.into(),
            )
            .await
            .map_err(|e| e.code)?;
        let controller = Controller::start(&data, APP, root.join("cache")).map_err(|e| e.code)?;
        let review = controller
            .prepare(Some(&profile.manifest.id), false)
            .map_err(|e| e.code)?;
        controller.confirm(&review.token).map_err(|e| e.code)?;
        save(
            &root.join("fixture.json"),
            &json!({"protocol":PROTOCOL,"profileId":profile.manifest.id}),
        )?;
        drop(controller);
        drop(storage);
        let mut phases = Vec::new();
        for phase in ["recovered-first", "recovered-return", "original"] {
            let output = Command::new(std::env::current_exe()?)
                .arg(&root)
                .arg(phase)
                .output()?;
            if !output.status.success() {
                return Err(format!(
                    "recovery_child_failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                )
                .into());
            }
            let result: Value = serde_json::from_slice(&output.stdout)?;
            require(
                result["audit"] == before && result["passed"] == true,
                "recovery_child_audit_changed",
            )?;
            phases.push(result);
        }
        require(
            snapshot_before == digest(Path::new(&snapshot.path))?,
            "recovery_source_snapshot_changed",
        )?;
        require(
            audit(&data)? == before && audit(Path::new(&profile.path))? == before,
            "recovery_final_data_changed",
        )?;
        let report = json!({"protocol":PROTOCOL,"passed":true,"method":"production-storage-and-startup-controller-in-independent-processes","gui":false,"parentPid":std::process::id(),"phases":phases,"snapshotSha256":snapshot_before,"sourceSnapshotUnchanged":true,"sourceAndCopyPreserved":true});
        save(&root.join("report.json"), &report)?;
        Ok(report)
    }
    pub fn run() -> Result<Value> {
        let args = std::env::args_os().skip(1).collect::<Vec<_>>();
        let root = PathBuf::from(args.first().ok_or("recovery_root_required")?);
        match args.len() {
            1 => tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(parent(root)),
            2 => {
                let phase = args[1].to_str().ok_or("recovery_phase")?;
                require(
                    ["recovered-first", "recovered-return", "original"].contains(&phase),
                    "recovery_phase",
                )?;
                child(&root, phase)
            }
            _ => Err("recovery_arguments".into()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        struct Fixture(PathBuf);
        impl Fixture {
            fn new() -> Self {
                let root = std::env::temp_dir().join(format!(
                    "animewallpaper-saved-recovery-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                directory(&root).unwrap();
                seed(&root).unwrap();
                Self(root)
            }
        }
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        #[test]
        fn audit_rejects_rounding_raw_query_rewrites_home_changes_and_unrelated_writes() {
            for sql in [
                "UPDATE saved_searches SET search_id=9007199254740992 WHERE position=0",
                "UPDATE saved_searches SET spec=json(spec) WHERE position=0",
                "UPDATE settings SET home_search_id=9007199254740995 WHERE singleton=1",
                "UPDATE saved_searches SET position=19 WHERE position=2",
                "INSERT INTO search_history(spec) VALUES('{}')",
            ] {
                let fixture = Fixture::new();
                assert!(audit(&fixture.0).is_ok());
                let db = Connection::open(fixture.0.join("wallpaper.sqlite3")).unwrap();
                db.execute_batch(sql).unwrap();
                drop(db);
                assert!(audit(&fixture.0).is_err(), "{sql}");
            }
        }
        #[test]
        fn arbitrary_paths_and_existing_fixture_outputs_are_not_taken_over() {
            assert!(validate_root(Path::new("/tmp/saved-search-recovery-unrelated")).is_err());
            let fixture = Fixture::new();
            assert!(directory(&fixture.0).is_err());
            assert!(audit(&fixture.0).is_ok());
        }
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    match probe::run() {
        Ok(report) => {
            println!("{report}");
            return;
        }
        Err(error) => eprintln!("saved_search_recovery_probe_failed: {error}"),
    }
    #[cfg(not(target_os = "linux"))]
    eprintln!("saved_search_recovery_probe_requires_linux");
    std::process::exit(1);
}
