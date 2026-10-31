//! 已核验快照的持久恢复副本；只创建新目录，以完整收据发布，不覆盖当前数据。
use super::*;
#[cfg(target_os = "linux")]
pub mod selection;
const MAX_PROFILES: usize = 4;
fn default_include_images() -> bool {
    true
}
fn includes_images(value: &bool) -> bool {
    *value
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub format_version: u32,
    pub id: String,
    pub source_id: String,
    pub source_sha256: String,
    pub created_at: u64,
    pub app_identifier: String,
    pub schema_version: u32,
    pub database_bytes: u64,
    pub database_sha256: String,
    pub restored_count: u32,
    pub omitted_count: u32,
    pub image_bytes: u64,
    pub summary: SnapshotSummary,
    pub sessions_revoked: bool,
    pub work_paused: bool,
    #[serde(
        default = "default_include_images",
        skip_serializing_if = "includes_images"
    )]
    pub include_images: bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub path: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profiles {
    pub items: Vec<Profile>,
    pub incomplete_count: u32,
    pub unreadable_count: u32,
}
fn failure(code: &'static str) -> AppError {
    AppError::new(
        code,
        "恢复副本未确认完成或已发生变化；原数据、快照与已有副本保留，请刷新列表并核验",
    )
}
fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}
fn valid_profile_id(value: &str) -> bool {
    if value.len() > 64 {
        return false;
    }
    value
        .strip_prefix("recovered-")
        .is_some_and(|tail| valid_id(&format!("snapshot-{tail}")))
}
fn directory(path: &Path) -> Result<(), AppError> {
    if !path.is_absolute() || !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir()) {
        return Err(failure("recovery_profile_path"));
    }
    Ok(())
}
fn profile_path(root: &Path, id: &str, app: &str) -> Result<PathBuf, AppError> {
    if !valid_profile_id(id) || !identifier(app) {
        return Err(failure("invalid_input"));
    }
    directory(root)?;
    let outer = root.join(id);
    directory(&outer)?;
    directory(&outer.join("cache"))?;
    directory(&outer.join("config"))?;
    let data = outer.join("data");
    directory(&data)?;
    let inner = data.join(app);
    directory(&inner)?;
    directory(&inner.join("saved-previews"))?;
    Ok(inner)
}
fn read(root: &Path, id: &str, app: &str) -> Result<Profile, AppError> {
    let path = profile_path(root, id, app)?;
    let receipt = root.join(id).join("receipt.json");
    regular(&receipt, 16 * 1024)?;
    let found: Manifest =
        serde_json::from_slice(&fs::read(receipt).map_err(|_| failure("recovery_profile_file"))?)
            .map_err(|_| failure("recovery_profile_file"))?;
    let sha = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    if !matches!(found.format_version, 1 | 2)
        || (found.format_version == 2) == found.include_images
        || found.id != id
        || found.app_identifier != app
        || !valid_id(&found.source_id)
        || found.created_at == 0
        || found.created_at > 8_640_000_000_000_000
        || found.schema_version == 0
        || found.schema_version as usize > MIGRATIONS.len()
        || found.database_bytes == 0
        || found.database_bytes > MAX_BYTES
        || !sha(&found.database_sha256)
        || !sha(&found.source_sha256)
        || found.restored_count > 1000
        || found.omitted_count > 1000
        || found.restored_count + found.omitted_count > 1000
        || u64::from(found.restored_count + found.omitted_count) != found.summary.download_records
        || found.image_bytes > 128 * 1024 * 1024
        || !found.sessions_revoked
        || !found.work_paused
        || (!found.include_images && (found.restored_count != 0 || found.image_bytes != 0))
    {
        return Err(failure("recovery_profile_file"));
    }
    // 创建基线另按64MiB核验；已启用副本后允许普通应用继续增长业务数据库。
    regular(&path.join("wallpaper.sqlite3"), u64::MAX)?;
    Ok(Profile {
        manifest: found,
        path: path
            .to_str()
            .ok_or_else(|| failure("recovery_profile_path"))?
            .into(),
    })
}
pub(super) fn list(root: &Path, app: &str) -> Result<Profiles, AppError> {
    if !identifier(app) || !root.is_absolute() {
        return Err(failure("invalid_input"));
    }
    let mut result = Profiles {
        items: Vec::new(),
        incomplete_count: 0,
        unreadable_count: 0,
    };
    if !root.exists() && !root.is_symlink() {
        return Ok(result);
    }
    directory(root)?;
    for entry in fs::read_dir(root)
        .map_err(|_| failure("recovery_profile_file"))?
        .take(17)
    {
        if result.items.len() + result.incomplete_count as usize + result.unreadable_count as usize
            >= 16
        {
            return Err(failure("recovery_profile_limit"));
        }
        let entry = entry.map_err(|_| failure("recovery_profile_file"))?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if !valid_profile_id(&id) {
            result.unreadable_count += 1;
            continue;
        }
        if !entry.path().join("receipt.json").exists() {
            result.incomplete_count += 1;
            continue;
        }
        match read(root, &id, app) {
            Ok(item) => result.items.push(item),
            Err(_) => result.unreadable_count += 1,
        }
    }
    result.items.sort_by(|a, b| {
        b.manifest
            .created_at
            .cmp(&a.manifest.created_at)
            .then_with(|| b.manifest.id.cmp(&a.manifest.id))
    });
    Ok(result)
}
pub(super) fn verify(root: &Path, id: &str, app: &str) -> Result<Profile, AppError> {
    let profile = read(root, id, app)?;
    let path = Path::new(&profile.path).join("wallpaper.sqlite3");
    if fs::metadata(&path)
        .map_err(|_| failure("recovery_profile_file"))?
        .len()
        != profile.manifest.database_bytes
        || hash(&path)? != profile.manifest.database_sha256
    {
        return Err(failure("recovery_profile_changed"));
    }
    inspect(&path, profile.manifest.schema_version)?;
    let connection = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| failure("recovery_profile_file"))?;
    if summary(&connection)? != profile.manifest.summary {
        return Err(failure("recovery_profile_changed"));
    }
    let unsafe_state:i64=connection.query_row("SELECT (SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL)+(SELECT count(*) FROM account_scans WHERE state='scanning')+(SELECT count(*) FROM sync_operations WHERE state IN ('pending','submitting'))+(SELECT count(*) FROM downloads WHERE state IN ('pending','transferring'))+(SELECT count(*) FROM download_directory_permission)",[],|row|row.get(0)).map_err(|_|failure("recovery_profile_file"))?;
    if unsafe_state != 0 {
        return Err(failure("recovery_profile_changed"));
    }
    drop(connection);
    let source = SnapshotReceipt {
        manifest: SnapshotManifest {
            format_version: 1,
            id: profile.manifest.source_id.clone(),
            created_at: profile.manifest.created_at,
            schema_version: profile.manifest.schema_version,
            bytes: profile.manifest.database_bytes,
            sha256: profile.manifest.database_sha256.clone(),
        },
        path: profile.path.clone() + "/wallpaper.sqlite3",
        summary: Some(profile.manifest.summary.clone()),
    };
    let actual =
        files::verify_profile_images(&source, &Path::new(&profile.path).join("saved-previews"))?;
    if actual
        != (
            profile.manifest.restored_count,
            profile.manifest.omitted_count,
            profile.manifest.image_bytes,
        )
        || hash(&path)? != profile.manifest.database_sha256
    {
        return Err(failure("recovery_profile_changed"));
    }
    Ok(profile)
}
struct Build {
    outer: PathBuf,
    published: bool,
}
impl Drop for Build {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(self.outer.join("receipt.pending"));
            for name in ["data", "cache", "config"] {
                let _ = fs::remove_dir(self.outer.join(name));
            }
            let _ = fs::remove_dir(&self.outer);
        }
    }
}
pub(super) fn create(
    snapshots: &Path,
    root: &Path,
    selected: &(impl SnapshotSource + ?Sized),
    app: &str,
) -> Result<Profile, AppError> {
    create_with_images(snapshots, root, selected, app, true)
}
fn create_with_images(
    snapshots: &Path,
    root: &Path,
    selected: &(impl SnapshotSource + ?Sized),
    app: &str,
    include_images: bool,
) -> Result<Profile, AppError> {
    let source_id = selected.snapshot_id();
    if !valid_id(source_id) || !identifier(app) || !root.is_absolute() {
        return Err(failure("invalid_input"));
    }
    super::verify(snapshots, selected)?;
    private_directory(root)?;
    let existing = list(root, app)?;
    if existing.items.len()
        + existing.incomplete_count as usize
        + existing.unreadable_count as usize
        >= MAX_PROFILES
    {
        return Err(failure("recovery_profile_limit"));
    }
    let created_at = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| failure("recovery_profile_file"))?
            .as_millis(),
    )
    .map_err(|_| failure("recovery_profile_file"))?;
    let id = format!(
        "recovered-{created_at}-{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let outer = root.join(&id);
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&outer)
        .map_err(|_| failure("recovery_profile_file"))?;
    let mut build = Build {
        outer: outer.clone(),
        published: false,
    };
    for name in ["data", "cache", "config"] {
        builder
            .create(outer.join(name))
            .map_err(|_| failure("recovery_profile_file"))?;
    }
    let path = outer.join("data").join(app);
    let prepared = if include_images {
        files::prepare_copy(snapshots, selected, path.clone(), "wallpaper.sqlite3")?
    } else {
        files::prepare_database_copy(snapshots, selected, path.clone(), "wallpaper.sqlite3")?
    };
    let report = &prepared.report;
    let manifest = Manifest {
        format_version: if include_images { 1 } else { 2 },
        id: id.clone(),
        source_id: source_id.into(),
        source_sha256: report.database_sha256.clone(),
        created_at,
        app_identifier: app.into(),
        schema_version: MIGRATIONS.len() as u32,
        database_bytes: fs::metadata(path.join("wallpaper.sqlite3"))
            .map_err(|_| failure("recovery_profile_file"))?
            .len(),
        database_sha256: hash(&path.join("wallpaper.sqlite3"))?,
        restored_count: report.restored_count,
        omitted_count: report.omitted_count,
        image_bytes: report.bytes,
        summary: report.summary.clone(),
        sessions_revoked: report.sessions_revoked,
        work_paused: report.work_paused,
        include_images,
    };
    let pending = outer.join("receipt.pending");
    let published = outer.join("receipt.json");
    let mut output = new_file(&pending)?;
    output
        .write_all(&serde_json::to_vec(&manifest).map_err(|_| failure("recovery_profile_file"))?)
        .and_then(|()| output.sync_all())
        .map_err(|_| failure("recovery_profile_file"))?;
    drop(output);
    fs::hard_link(&pending, &published).map_err(|_| failure("recovery_profile_file"))?;
    build.published = true;
    prepared.retain();
    fs::remove_file(pending).map_err(|_| failure("snapshot_unknown"))?;
    #[cfg(unix)]
    {
        for folder in [
            &path.join("saved-previews"),
            &path,
            &outer.join("data"),
            &outer.join("cache"),
            &outer.join("config"),
            &outer,
            &root.to_path_buf(),
            &root
                .parent()
                .ok_or_else(|| failure("recovery_profile_path"))?
                .to_path_buf(),
        ] {
            File::open(folder)
                .and_then(|f| f.sync_all())
                .map_err(|_| failure("snapshot_unknown"))?;
        }
    }
    verify(root, &id, app)
}
#[cfg(target_os = "linux")]
static LAUNCHES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

// 首次打开绑定创建基线；之后允许副本在普通应用中产生合法的新数据。
#[cfg(target_os = "linux")]
fn activate(
    root: &Path,
    id: &str,
    app: &str,
) -> Result<(PathBuf, crate::instance::InstanceGuard), AppError> {
    activate_checked(root, id, app, None)
}
#[cfg(target_os = "linux")]
fn activate_checked(
    root: &Path,
    id: &str,
    app: &str,
    expected: Option<&Manifest>,
) -> Result<(PathBuf, crate::instance::InstanceGuard), AppError> {
    let profile = read(root, id, app)?;
    if expected.is_some_and(|expected| expected != &profile.manifest) {
        return Err(failure("recovery_profile_changed"));
    }
    let guard = crate::instance::InstanceGuard::acquire(Path::new(&profile.path))
        .map_err(|_| failure("recovery_profile_busy"))?;
    let outer = root.join(id);
    let marker = outer.join("activation.receipt");
    let expected = format!(
        "recovery-v1\n{id}\n{}\n{}\n{}\n{app}\n",
        profile.manifest.source_id,
        profile.manifest.source_sha256,
        profile.manifest.database_sha256
    );
    if marker.exists() || marker.is_symlink() {
        regular(&marker, 1024)?;
        if fs::read(&marker).map_err(|_| failure("recovery_profile_file"))? != expected.as_bytes() {
            return Err(failure("recovery_profile_changed"));
        }
    } else {
        if verify(root, id, app)?.manifest != profile.manifest {
            return Err(failure("recovery_profile_changed"));
        }
        let mut output = new_file(&marker)?;
        output
            .write_all(expected.as_bytes())
            .and_then(|()| output.sync_all())
            .map_err(|_| failure("recovery_profile_file"))?;
        File::open(&outer)
            .and_then(|f| f.sync_all())
            .map_err(|_| failure("snapshot_unknown"))?;
    }
    if read(root, id, app)?.manifest != profile.manifest {
        return Err(failure("recovery_profile_changed"));
    }
    Ok((outer, guard))
}
#[cfg(target_os = "linux")]
fn recovery_launch_command(
    executable: &Path,
    read: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<std::process::Command, AppError> {
    // 恢复窗口拥有独立挂载；父窗口退出不会使子窗口的库和资源路径失效。
    let appdir = read("APPDIR").map(PathBuf::from);
    if appdir
        .as_ref()
        .is_some_and(|root| root.is_absolute() && executable.starts_with(root))
        && read("APPIMAGE").is_some()
    {
        let image = read("APPIMAGE")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
            .ok_or_else(|| failure("recovery_profile_launch"))?;
        let mut command = std::process::Command::new(image);
        crate::platform::restore_desktop_environment(&mut command, &read);
        // 新挂载重建库路径，但系统处理器仍应回到最初桌面的 XDG 环境。
        // launch 随后会把子应用的 XDG 目录设为恢复副本，不能把它们当成桌面目录。
        if read("ANIMEWALLPAPER_DESKTOP_ENV_V1").as_deref() == Some(std::ffi::OsStr::new("1")) {
            command.env("ANIMEWALLPAPER_DESKTOP_ENV_V1", "1");
            for key in [
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
                "XDG_CACHE_HOME",
                "GDK_BACKEND",
                "WEBKIT_DISABLE_DMABUF_RENDERER",
            ] {
                let backup = format!("ANIMEWALLPAPER_DESKTOP_{key}");
                if let Some(value) = read(&backup) {
                    command.env(backup, value);
                }
            }
        }
        command.arg("--appimage-extract-and-run");
        Ok(command)
    } else {
        Ok(std::process::Command::new(executable))
    }
}

pub(super) fn launch(
    root: &Path,
    expected: &Manifest,
    app: &str,
    executable: &Path,
) -> Result<(), AppError> {
    let id = expected.id.as_str();
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (root, id, expected, app, executable);
        Err(failure("recovery_profile_platform"))
    }
    #[cfg(target_os = "linux")]
    {
        let permit = LAUNCHES
            .try_acquire()
            .map_err(|_| failure("recovery_profile_busy"))?;
        #[cfg(feature = "smoke-test")]
        let mode = match std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() {
            Ok(
                "recovery-profile-launch"
                | "backup-write-states"
                | "recovery-profile-downloads-launch"
                | "startup-recovery-corrupt"
                | "startup-recovery-future"
                | "startup-recovery-truncated"
                | "startup-recovery-btree"
                | "startup-recovery-wal-future"
                | "startup-recovery-journal-settings"
                | "startup-recovery-journal-external"
                | "startup-recovery-plain-settings"
                | "startup-recovery-plain-btree",
            ) => "launch",
            Ok("startup-recovery-database" | "startup-recovery-database-corrupt-backup") => {
                "launch"
            }
            Ok(
                "recovery-profile-relaunch"
                | "recovery-profile-downloads-relaunch"
                | "startup-recovery-database-reopen",
            ) => "relaunch",
            _ => return Err(failure("recovery_profile_platform")),
        };
        let (outer, guard) = activate_checked(root, id, app, Some(expected))?;
        let mut command = recovery_launch_command(executable, |key| std::env::var_os(key))?;
        command
            .env("XDG_DATA_HOME", outer.join("data"))
            .env("XDG_CONFIG_HOME", outer.join("config"))
            .env("XDG_CACHE_HOME", outer.join("cache"))
            .env_remove("ANIMEWALLPAPER_SMOKE")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(feature = "smoke-test")]
        {
            command
                .env(
                    "ANIMEWALLPAPER_SMOKE",
                    if read(root, id, app)?.manifest.include_images {
                        if std::env::var("ANIMEWALLPAPER_SMOKE")
                            .is_ok_and(|mode| mode.starts_with("recovery-profile-downloads-"))
                        {
                            "recovery-profile-downloads-opened"
                        } else {
                            "recovery-profile-opened"
                        }
                    } else {
                        "recovery-database-opened"
                    },
                )
                .stdout(std::process::Stdio::from(new_file(
                    &outer.join(format!("{mode}-smoke.log")),
                )?));
        }
        drop(guard);
        let mut child = command
            .spawn()
            .map_err(|_| failure("recovery_profile_launch"))?;
        std::mem::drop(tauri::async_runtime::spawn_blocking(move || {
            let _permit = permit;
            let _ = child.wait();
        }));
        Ok(())
    }
}
#[cfg(feature = "smoke-test")]
pub(crate) fn child_status(
    root: &Path,
    id: &str,
    app: &str,
    relaunch: bool,
) -> Result<bool, AppError> {
    let profile = read(root, id, app)?;
    let log = root.join(id).join(if relaunch {
        "relaunch-smoke.log"
    } else {
        "launch-smoke.log"
    });
    regular(&log, 64 * 1024)?;
    let raw = fs::read_to_string(log).map_err(|_| failure("recovery_profile_file"))?;
    let reports: Vec<serde_json::Value> = raw
        .lines()
        .filter_map(|line| line.strip_prefix("M0_SMOKE "))
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .map_err(|_| failure("recovery_profile_file"))?;
    if reports.len() != 1
        || reports[0]["passed"] != true
        || reports[0]["stage"]
            != if profile.manifest.include_images {
                if std::env::var("ANIMEWALLPAPER_SMOKE")
                    .is_ok_and(|mode| mode.starts_with("recovery-profile-downloads-"))
                {
                    "recovery-profile-downloads-opened-complete"
                } else {
                    "recovery-profile-opened-complete"
                }
            } else {
                "recovery-database-opened-complete"
            }
    {
        return Ok(false);
    }
    Ok(crate::instance::InstanceGuard::acquire(Path::new(&profile.path)).is_ok())
}
impl Storage {
    pub async fn create_database_recovery_profile(
        &self,
        snapshots: PathBuf,
        root: PathBuf,
        expected: SnapshotManifest,
        app: String,
    ) -> Result<Profile, AppError> {
        self.run_preview_task(move || create_with_images(&snapshots, &root, &expected, &app, false))
            .await
    }
    pub async fn launch_recovery_profile(
        &self,
        root: PathBuf,
        expected: Manifest,
        app: String,
        executable: PathBuf,
    ) -> Result<(), AppError> {
        self.run_preview_task(move || launch(&root, &expected, &app, &executable))
            .await
    }
    pub async fn verify_recovery_profile(
        &self,
        root: PathBuf,
        expected: Manifest,
        app: String,
    ) -> Result<Profile, AppError> {
        self.run_preview_task(move || {
            let profile = verify(&root, &expected.id, &app)?;
            if profile.manifest != expected {
                return Err(failure("recovery_profile_changed"));
            }
            Ok(profile)
        })
        .await
    }
    pub async fn recovery_profiles(
        &self,
        root: PathBuf,
        app: String,
        id: Option<String>,
    ) -> Result<Profiles, AppError> {
        self.run_preview_task(move || match id {
            Some(id) => Ok(Profiles {
                items: vec![verify(&root, &id, &app)?],
                incomplete_count: 0,
                unreadable_count: 0,
            }),
            None => list(&root, &app),
        })
        .await
    }
    pub async fn create_recovery_profile(
        &self,
        snapshots: PathBuf,
        root: PathBuf,
        expected: SnapshotManifest,
        app: String,
    ) -> Result<Profile, AppError> {
        self.run_preview_task(move || create(&snapshots, &root, &expected, &app))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const APP: &str = "test.animewallpaper";
    #[cfg(target_os = "linux")]
    #[test]
    fn appimage_recovery_uses_independent_runtime_and_rejects_missing_image() {
        let fixture = Fixture::new();
        let appdir = fixture.directory.join("mount");
        let binary = appdir.join("usr/bin/anime-wallpaper");
        let image = fixture.directory.join("application.AppImage");
        fs::write(&image, b"test image path").unwrap();
        let read = |key: &str| match key {
            "APPDIR" => Some(appdir.as_os_str().to_owned()),
            "APPIMAGE" => Some(image.as_os_str().to_owned()),
            "ANIMEWALLPAPER_DESKTOP_ENV_V1" => Some("1".into()),
            "ANIMEWALLPAPER_DESKTOP_XDG_DATA_HOME" => Some("/original/desktop-data".into()),
            _ => None,
        };
        let command = recovery_launch_command(&binary, read).unwrap();
        assert_eq!(command.get_program(), image.as_os_str());
        let environment = command
            .get_envs()
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(
            environment.get(std::ffi::OsStr::new("ANIMEWALLPAPER_DESKTOP_XDG_DATA_HOME")),
            Some(&Some(std::ffi::OsStr::new("/original/desktop-data")))
        );
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["--appimage-extract-and-run"]
        );
        fs::remove_file(&image).unwrap();
        assert!(recovery_launch_command(&binary, read).is_err());
        assert_eq!(
            recovery_launch_command(&binary, |key| {
                (key == "APPDIR").then(|| appdir.as_os_str().to_owned())
            })
            .unwrap()
            .get_program(),
            binary.as_os_str()
        );
        let ordinary = fixture.directory.join("ordinary");
        assert_eq!(
            recovery_launch_command(&ordinary, read)
                .unwrap()
                .get_program(),
            ordinary.as_os_str()
        );
    }

    struct Fixture {
        directory: PathBuf,
        snapshots: PathBuf,
        profiles: PathBuf,
        source: SnapshotReceipt,
        body: Vec<u8>,
    }
    impl Fixture {
        fn new() -> Self {
            let directory = std::env::temp_dir().join(format!(
                "animewallpaper-recovery-profile-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&directory).unwrap();
            let previews = directory.join("saved-previews");
            fs::create_dir(&previews).unwrap();
            let mut cursor = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
                .write_to(&mut cursor, image::ImageFormat::Jpeg)
                .unwrap();
            let body = cursor.into_inner();
            let path = previews.join("yandere-1-preview.jpg");
            fs::write(&path, &body).unwrap();
            let mut database = Database::open(&directory.join("source.sqlite3")).unwrap();
            database.save_rating(crate::core::Rating::Safe).unwrap();
            database.connection.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height) VALUES (1,'yandere',1,?1,'completed',?2,?2,?3,32,24)",rusqlite::params![path.to_str().unwrap(),body.len() as i64,format!("{:x}",Sha256::digest(&body))]).unwrap();
            database.connection.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,expected_bytes) VALUES (2,'yandere',2,?1,'pending',1)",[previews.join("yandere-2-preview.jpg").to_str().unwrap()]).unwrap();
            #[cfg(target_os = "linux")]
            {
                let grant = crate::downloads::directory::DirectoryGrant::open(&previews).unwrap();
                database
                    .save_download_directory_permission(Some(grant.identity().unwrap()))
                    .unwrap();
            }
            let snapshots = directory.join("snapshots");
            let source = database.create_snapshot(&snapshots).unwrap();
            files::create(&snapshots, &source.manifest.id, &previews).unwrap();
            fs::remove_file(path).unwrap();
            let profiles = directory.join("profiles");
            Self {
                directory,
                snapshots,
                profiles,
                source,
                body,
            }
        }
        fn create(&self) -> Profile {
            create(
                &self.snapshots,
                &self.profiles,
                &self.source.manifest.id,
                APP,
            )
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    #[tokio::test]
    async fn database_only_copy_needs_no_image_backup_and_rebinds_all_history_without_source_reads()
    {
        let f = Fixture::new();
        fs::remove_dir_all(
            f.snapshots
                .join(&f.source.manifest.id)
                .join("preview-backup"),
        )
        .unwrap();
        let source_image = f.directory.join("saved-previews/yandere-1-preview.jpg");
        fs::write(&source_image, b"not-an-image-preserve").unwrap();
        let source_bytes = fs::read(&f.source.path).unwrap();
        let storage = Storage::start(f.directory.join("unrelated-live-data")).unwrap();
        let profile = storage
            .create_database_recovery_profile(
                f.snapshots.clone(),
                f.profiles.clone(),
                f.source.manifest.clone(),
                APP.into(),
            )
            .await
            .unwrap();
        assert_eq!(
            (
                profile.manifest.format_version,
                profile.manifest.include_images,
                profile.manifest.restored_count,
                profile.manifest.omitted_count,
                profile.manifest.image_bytes
            ),
            (2, false, 0, 2, 0)
        );
        storage
            .recovery_profiles(
                f.profiles.clone(),
                APP.into(),
                Some(profile.manifest.id.clone()),
            )
            .await
            .unwrap();
        let database = Database::open(&Path::new(&profile.path).join("wallpaper.sqlite3")).unwrap();
        let mut statement = database.connection.prepare("SELECT task_id,destination,state,error_code,committed_bytes,needs_verification FROM downloads ORDER BY task_id").unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, bool>(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        for row in &rows {
            assert_eq!(
                Path::new(&row.1).parent().unwrap(),
                Path::new(&profile.path).join("saved-previews")
            );
            assert_eq!(row.2, "paused");
            assert_eq!((row.4, row.5), (0, false));
        }
        assert_eq!(rows[0].3.as_deref(), Some("file_missing"));
        assert_eq!(rows[1].3.as_deref(), Some("interrupted"));
        assert_eq!(
            fs::read_dir(Path::new(&profile.path).join("saved-previews"))
                .unwrap()
                .count(),
            0
        );
        assert_eq!(
            database.settings().unwrap().rating,
            crate::core::Rating::Safe
        );
        assert!(database.download_directory_permission().unwrap().is_none());
        assert_eq!(fs::read(source_image).unwrap(), b"not-an-image-preserve");
        assert_eq!(fs::read(&f.source.path).unwrap(), source_bytes);
    }

    #[test]
    fn database_only_rejects_more_than_one_thousand_downloads_without_partial_publication() {
        let f = Fixture::new();
        let mut database = Database::open(&f.directory.join("source.sqlite3")).unwrap();
        database.connection.execute_batch("WITH RECURSIVE ids(x) AS (SELECT 3 UNION ALL SELECT x+1 FROM ids WHERE x<1001) INSERT INTO downloads(task_id,site,post_id,destination,state) SELECT x,'yandere',x,'/never-read-source-path','paused' FROM ids;").unwrap();
        let source = database.create_snapshot(&f.snapshots).unwrap();
        let original = fs::read(&source.path).unwrap();
        assert_eq!(
            create_with_images(&f.snapshots, &f.profiles, &source.manifest.id, APP, false)
                .unwrap_err()
                .code,
            "snapshot_backup_limit"
        );
        let found = list(&f.profiles, APP).unwrap();
        assert!(found.items.is_empty());
        assert_eq!((found.incomplete_count, found.unreadable_count), (0, 0));
        assert_eq!(fs::read(&source.path).unwrap(), original);
    }

    #[test]
    fn corrupt_image_backup_never_silently_falls_back_to_database_only() {
        let f = Fixture::new();
        let backup = f
            .snapshots
            .join(&f.source.manifest.id)
            .join("preview-backup/receipt.json");
        fs::write(&backup, b"corrupt-backup-preserve").unwrap();
        assert!(create(&f.snapshots, &f.profiles, &f.source.manifest.id, APP).is_err());
        assert!(list(&f.profiles, APP).unwrap().items.is_empty());
        let profile =
            create_with_images(&f.snapshots, &f.profiles, &f.source.manifest.id, APP, false)
                .unwrap();
        assert!(
            !verify(&f.profiles, &profile.manifest.id, APP)
                .unwrap()
                .manifest
                .include_images
        );
        assert_eq!(fs::read(backup).unwrap(), b"corrupt-backup-preserve");
    }

    #[test]
    fn database_only_restores_every_supported_schema_without_migrating_source_snapshot() {
        let f = Fixture::new();
        for version in 1..=MIGRATIONS.len() {
            let connection = Connection::open_in_memory().unwrap();
            for sql in &MIGRATIONS[..version] {
                connection.execute_batch(sql).unwrap();
            }
            connection
                .pragma_update(None, "user_version", version as u32)
                .unwrap();
            connection.execute_batch("INSERT INTO posts VALUES ('yandere',1,32,24,'synthetic','safe',3); INSERT INTO local_favorites(favorite_id,site,post_id) VALUES (42,'yandere',1); UPDATE settings SET rating='safe';").unwrap();
            let mut old = Database { connection };
            let root = f.directory.join(format!("snapshots-{version}"));
            let source = old.create_snapshot(&root).unwrap();
            let original = fs::read(&source.path).unwrap();
            let profiles = f.directory.join(format!("profiles-{version}"));
            let profile =
                create_with_images(&root, &profiles, &source.manifest.id, APP, false).unwrap();
            assert_eq!(profile.manifest.schema_version as usize, MIGRATIONS.len());
            assert_eq!(profile.manifest.summary.local_favorites, 1);
            assert_eq!(profile.manifest.omitted_count, 0);
            verify(&profiles, &profile.manifest.id, APP).unwrap();
            let copy = Connection::open_with_flags(
                Path::new(&profile.path).join("wallpaper.sqlite3"),
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            assert_eq!(
                copy.query_row("SELECT favorite_id FROM local_favorites", [], |row| row
                    .get::<_, i64>(0))
                    .unwrap(),
                42
            );
            assert_eq!(fs::read(&source.path).unwrap(), original);
        }
    }

    #[test]
    fn old_image_receipts_remain_unchanged_and_database_only_receipts_require_explicit_version() {
        let f = Fixture::new();
        let images = f.create();
        let old: serde_json::Value = serde_json::from_slice(
            &fs::read(f.profiles.join(&images.manifest.id).join("receipt.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(old["formatVersion"], 1);
        assert!(old.get("includeImages").is_none());
        verify(&f.profiles, &images.manifest.id, APP).unwrap();
        let profile =
            create_with_images(&f.snapshots, &f.profiles, &f.source.manifest.id, APP, false)
                .unwrap();
        let receipt = f.profiles.join(&profile.manifest.id).join("receipt.json");
        let mut invalid: serde_json::Value =
            serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
        invalid.as_object_mut().unwrap().remove("includeImages");
        fs::write(&receipt, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert_eq!(
            verify(&f.profiles, &profile.manifest.id, APP)
                .unwrap_err()
                .code,
            "recovery_profile_file"
        );
    }

    #[tokio::test]
    async fn corrupt_live_database_keeps_offline_recovery_available_and_all_source_bytes() {
        let f = Fixture::new();
        let main = f.directory.join("wallpaper.sqlite3");
        fs::write(&main, b"corrupt-live-database").unwrap();
        let mut originals = vec![(main.clone(), fs::read(&main).unwrap())];
        for suffix in ["-wal", "-shm", "-journal"] {
            let path = PathBuf::from(format!("{}{suffix}", main.display()));
            fs::write(&path, format!("preserve{suffix}")).unwrap();
            originals.push((path.clone(), fs::read(path).unwrap()));
        }
        originals.push((
            PathBuf::from(&f.source.path),
            fs::read(&f.source.path).unwrap(),
        ));
        let storage = Storage::start(f.directory.clone()).unwrap();
        assert_eq!(storage.settings().await.unwrap_err().code, "storage");
        assert!(storage.save_rating(crate::core::Rating::All).await.is_err());
        assert!(storage.create_snapshot(f.snapshots.clone()).await.is_err());
        assert_eq!(
            storage
                .snapshots(f.snapshots.clone())
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        let expected = f.source.manifest.clone();
        storage
            .verify_snapshot(f.snapshots.clone(), expected.clone())
            .await
            .unwrap();
        storage
            .rehearse_snapshot(f.snapshots.clone(), expected.clone())
            .await
            .unwrap();
        storage
            .rehearse_preview_backup(f.snapshots.clone(), expected.clone())
            .await
            .unwrap();
        let copy = storage
            .create_recovery_profile(
                f.snapshots.clone(),
                f.profiles.clone(),
                expected,
                APP.into(),
            )
            .await
            .unwrap();
        assert_eq!(copy.manifest.restored_count, 1);
        assert_eq!(
            storage
                .recovery_profiles(f.profiles.clone(), APP.into(), Some(copy.manifest.id))
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        for (path, bytes) in originals {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }

    #[tokio::test]
    async fn future_live_database_does_not_block_current_version_snapshot_recovery() {
        let f = Fixture::new();
        let path = f.directory.join("wallpaper.sqlite3");
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "user_version", (MIGRATIONS.len() + 1) as u32)
            .unwrap();
        drop(connection);
        let original = fs::read(&path).unwrap();
        let storage = Storage::start(f.directory.clone()).unwrap();
        assert_eq!(storage.settings().await.unwrap_err().code, "database_newer");
        storage
            .verify_snapshot(f.snapshots.clone(), f.source.manifest.clone())
            .await
            .unwrap();
        let profile = storage
            .create_recovery_profile(
                f.snapshots.clone(),
                f.profiles.clone(),
                f.source.manifest.clone(),
                APP.into(),
            )
            .await
            .unwrap();
        assert_eq!(profile.manifest.schema_version as usize, MIGRATIONS.len());
        assert_eq!(fs::read(path).unwrap(), original);
    }

    #[tokio::test]
    async fn failed_start_without_snapshots_reports_empty_and_never_creates_replacement_database() {
        let f = Fixture::new();
        let path = f.directory.join("wallpaper.sqlite3");
        fs::write(&path, b"preserve-original").unwrap();
        let missing = f.directory.join("no-backups");
        let storage = Storage::start(f.directory.clone()).unwrap();
        assert!(storage.settings().await.is_err());
        let listed = storage.snapshots(missing.clone()).await.unwrap();
        assert!(listed.items.is_empty());
        assert!(!missing.exists());
        assert!(
            storage
                .create_recovery_profile(
                    missing,
                    f.profiles.clone(),
                    f.source.manifest.clone(),
                    APP.into()
                )
                .await
                .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), b"preserve-original");
        assert!(list(&f.profiles, APP).unwrap().items.is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn read_only_live_directory_can_verify_but_cannot_publish_recovery_copy() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new();
        fs::write(f.directory.join("wallpaper.sqlite3"), b"preserve-readonly").unwrap();
        fs::set_permissions(&f.directory, fs::Permissions::from_mode(0o500)).unwrap();
        let storage = Storage::start(f.directory.clone()).unwrap();
        let failed = storage.settings().await.is_err();
        let checked = storage
            .verify_snapshot(f.snapshots.clone(), f.source.manifest.clone())
            .await
            .is_ok();
        let result = storage
            .create_recovery_profile(
                f.snapshots.clone(),
                f.profiles.clone(),
                f.source.manifest.clone(),
                APP.into(),
            )
            .await;
        fs::set_permissions(&f.directory, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(failed && checked);
        assert_eq!(result.unwrap_err().code, "snapshot_file");
        assert!(!f.profiles.exists());
        assert_eq!(
            fs::read(f.directory.join("wallpaper.sqlite3")).unwrap(),
            b"preserve-readonly"
        );
    }

    #[test]
    fn persistent_copy_restores_without_source_images_preserves_source_and_revokes_permissions() {
        let f = Fixture::new();
        let original = fs::read(&f.source.path).unwrap();
        let profile = f.create();
        assert_eq!(
            (
                profile.manifest.restored_count,
                profile.manifest.omitted_count
            ),
            (1, 1)
        );
        assert_eq!(
            fs::read(Path::new(&profile.path).join("saved-previews/yandere-1-preview.jpg"))
                .unwrap(),
            f.body
        );
        assert_eq!(fs::read(&f.source.path).unwrap(), original);
        assert_eq!(list(&f.profiles, APP).unwrap().items.len(), 1);
        verify(&f.profiles, &profile.manifest.id, APP).unwrap();
        let database = Database::open(&Path::new(&profile.path).join("wallpaper.sqlite3")).unwrap();
        assert_eq!(
            database.settings().unwrap().rating,
            crate::core::Rating::Safe
        );
        assert!(database.download_directory_permission().unwrap().is_none());
        let state: String = database
            .connection
            .query_row("SELECT state FROM downloads WHERE task_id=2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(state, "paused");
        assert_eq!(fs::read(&f.source.path).unwrap(), original);
    }
    #[test]
    fn corrupt_sources_and_capacity_preserve_existing_copies_and_unknown_files() {
        let f = Fixture::new();
        let profile = f.create();
        let original = fs::read(&f.source.path).unwrap();
        fs::write(&f.source.path, b"corrupt-source").unwrap();
        assert!(create(&f.snapshots, &f.profiles, &f.source.manifest.id, APP).is_err());
        assert_eq!(fs::read_dir(&f.profiles).unwrap().count(), 1);
        verify(&f.profiles, &profile.manifest.id, APP).unwrap();
        fs::write(&f.source.path, original).unwrap();
        for index in 0..3 {
            fs::write(f.profiles.join(format!("user-{index}")), b"keep").unwrap();
        }
        assert_eq!(
            create(&f.snapshots, &f.profiles, &f.source.manifest.id, APP)
                .unwrap_err()
                .code,
            "recovery_profile_limit"
        );
        for index in 0..3 {
            assert_eq!(
                fs::read(f.profiles.join(format!("user-{index}"))).unwrap(),
                b"keep"
            );
        }
    }
    #[test]
    fn changed_copy_receipt_or_image_is_not_reconfirmed_or_deleted() {
        let f = Fixture::new();
        let profile = f.create();
        let image = Path::new(&profile.path).join("saved-previews/yandere-1-preview.jpg");
        fs::write(&image, b"changed").unwrap();
        assert!(verify(&f.profiles, &profile.manifest.id, APP).is_err());
        assert_eq!(fs::read(&image).unwrap(), b"changed");
        fs::write(image, &f.body).unwrap();
        let receipt = f.profiles.join(&profile.manifest.id).join("receipt.json");
        let mut altered: serde_json::Value =
            serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
        altered["sourceId"] = "../private".into();
        fs::write(&receipt, serde_json::to_vec(&altered).unwrap()).unwrap();
        let rows = list(&f.profiles, APP).unwrap();
        assert!(rows.items.is_empty());
        assert_eq!(rows.unreadable_count, 1);
        assert!(receipt.exists());
    }
    #[cfg(unix)]
    #[test]
    fn replaced_image_directory_and_profile_links_never_authorize_external_reads() {
        let f = Fixture::new();
        let profile = f.create();
        let images = Path::new(&profile.path).join("saved-previews");
        let prior = images.with_extension("original");
        fs::rename(&images, &prior).unwrap();
        std::os::unix::fs::symlink(&prior, &images).unwrap();
        assert!(verify(&f.profiles, &profile.manifest.id, APP).is_err());
        assert_eq!(
            fs::read(prior.join("yandere-1-preview.jpg")).unwrap(),
            f.body
        );
        fs::remove_file(&images).unwrap();
        fs::rename(prior, images).unwrap();
        let outer = f.profiles.join(&profile.manifest.id);
        let moved = f.directory.join("moved-copy");
        fs::rename(&outer, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &outer).unwrap();
        assert!(verify(&f.profiles, &profile.manifest.id, APP).is_err());
        assert!(moved.join("receipt.json").exists());
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn selected_profile_metadata_changes_are_rejected_before_activation() {
        let f = Fixture::new();
        let profile = f.create();
        let storage = Storage::start(f.directory.join("consumer")).unwrap();
        let receipt = f.profiles.join(&profile.manifest.id).join("receipt.json");
        let marker = receipt.with_file_name("activation.receipt");
        let original = fs::read(&receipt).unwrap();
        for changed in [
            Manifest {
                source_id: "snapshot-1-1".into(),
                ..profile.manifest.clone()
            },
            Manifest {
                created_at: profile.manifest.created_at + 1,
                ..profile.manifest.clone()
            },
            Manifest {
                source_sha256: "c".repeat(64),
                ..profile.manifest.clone()
            },
        ] {
            let altered = serde_json::to_vec(&changed).unwrap();
            fs::write(&receipt, &altered).unwrap();
            // 新基线本身有效；失败来自与列表选择不符，而非损坏文件。
            assert_eq!(
                verify(&f.profiles, &changed.id, APP).unwrap().manifest,
                changed
            );
            assert_eq!(
                storage
                    .verify_recovery_profile(
                        f.profiles.clone(),
                        profile.manifest.clone(),
                        APP.into()
                    )
                    .await
                    .unwrap_err()
                    .code,
                "recovery_profile_changed"
            );
            let error = activate_checked(&f.profiles, &changed.id, APP, Some(&profile.manifest))
                .err()
                .unwrap();
            assert_eq!(error.code, "recovery_profile_changed");
            assert!(!marker.exists());
            assert_eq!(fs::read(&receipt).unwrap(), altered);
        }
        fs::write(&receipt, &original).unwrap();
        let confirmed = storage
            .verify_recovery_profile(f.profiles.clone(), profile.manifest.clone(), APP.into())
            .await
            .unwrap();
        assert_eq!(confirmed.manifest, profile.manifest);
        let (_, guard) = activate_checked(
            &f.profiles,
            &profile.manifest.id,
            APP,
            Some(&profile.manifest),
        )
        .unwrap();
        drop(guard);
        assert_eq!(fs::read(receipt).unwrap(), original);
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn activation_binds_initial_baseline_and_reopens_legitimately_changed_copy_after_exit() {
        let f = Fixture::new();
        let profile = f.create();
        let (_, guard) = activate_checked(
            &f.profiles,
            &profile.manifest.id,
            APP,
            Some(&profile.manifest),
        )
        .unwrap();
        assert!(
            matches!(activate(&f.profiles,&profile.manifest.id,APP),Err(error) if error.code=="recovery_profile_busy")
        );
        drop(guard);
        let mut database =
            Database::open(&Path::new(&profile.path).join("wallpaper.sqlite3")).unwrap();
        database.save_rating(crate::core::Rating::Explicit).unwrap();
        drop(database);
        assert!(verify(&f.profiles, &profile.manifest.id, APP).is_err());
        let (_, guard) = activate_checked(
            &f.profiles,
            &profile.manifest.id,
            APP,
            Some(&profile.manifest),
        )
        .unwrap();
        drop(guard);
        let marker = f
            .profiles
            .join(&profile.manifest.id)
            .join("activation.receipt");
        fs::write(&marker, b"unbound").unwrap();
        assert!(activate(&f.profiles, &profile.manifest.id, APP).is_err());
        assert_eq!(fs::read(marker).unwrap(), b"unbound");
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn first_activation_rejects_changed_copy_without_publishing_use_permission() {
        let f = Fixture::new();
        let profile = f.create();
        let path = Path::new(&profile.path).join("wallpaper.sqlite3");
        fs::write(&path, b"changed").unwrap();
        assert!(activate(&f.profiles, &profile.manifest.id, APP).is_err());
        assert!(
            !f.profiles
                .join(&profile.manifest.id)
                .join("activation.receipt")
                .exists()
        );
        assert_eq!(fs::read(path).unwrap(), b"changed");
    }
}
