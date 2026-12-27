//! 受控恢复选择（Linux/Windows 共用）；不交换数据目录，只在下次启动应用明确确认的选择。
use super::*;
use crate::instance::InstanceGuard;
use crate::platform::files::{
    canonical_path, file_identity, is_canonical_non_symlink, path_identity, sync_directory,
};
use std::io::ErrorKind;
pub mod controller;

const RECORD: &str = "recovery-selection.json";
const PENDING: &str = "recovery-selection.pending";
const LIMIT: u64 = 512;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Selection {
    format_version: u32,
    #[serde(deserialize_with = "required_profile")]
    profile_id: Option<String>,
}
fn required_profile<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(deserializer)
}
fn selection_error(code: &'static str) -> AppError {
    AppError::new(
        code,
        if code == "recovery_selection_busy" {
            "应用数据目录已在使用，请返回已有窗口。"
        } else {
            "恢复选择未通过核验，未切换数据；请保留原目录并检查恢复副本"
        },
    )
}
fn io_error(_: std::io::Error) -> AppError {
    selection_error("recovery_selection_file")
}

// 保存目录身份至本次操作结束，拒绝审阅后同路径目录被更换。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DirectoryKey {
    device: u64,
    inode: u64,
}
#[derive(Clone)]
struct Identity {
    path: PathBuf,
    device: u64,
    inode: u64,
}
impl Identity {
    fn capture(path: &Path) -> Result<Self, AppError> {
        directory(path)?;
        if !is_canonical_non_symlink(path).map_err(io_error)? {
            return Err(selection_error("recovery_selection_path"));
        }
        let id = path_identity(path).map_err(io_error)?;
        Ok(Self {
            path: path.into(),
            device: id.device,
            inode: id.inode,
        })
    }
    fn check(&self) -> Result<(), AppError> {
        let now = Self::capture(&self.path)?;
        if (now.device, now.inode) != (self.device, self.inode) {
            return Err(selection_error("recovery_selection_changed"));
        }
        Ok(())
    }
    fn key(&self) -> DirectoryKey {
        DirectoryKey {
            device: self.device,
            inode: self.inode,
        }
    }
}
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Binding {
    format_version: u32,
    profile_id: String,
    app_identifier: String,
    directories: Vec<DirectoryKey>,
}
// 身份绑定独立存于固定注册表，随选择一起核验；不允许替换同ID目标后重新签发。
fn bind(
    root: &Path,
    id: &str,
    app: &str,
    identities: &[Identity],
    create: bool,
) -> Result<(), AppError> {
    let bindings = root.join("recovery-bindings");
    if create {
        private_directory(&bindings)?;
    }
    let directory = Identity::capture(&bindings)?;
    let path = bindings.join(format!("{id}.json"));
    let expected = Binding {
        format_version: 1,
        profile_id: id.into(),
        app_identifier: app.into(),
        directories: identities.iter().map(Identity::key).collect(),
    };
    if create && fs::symlink_metadata(&path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
    {
        let mut output = new_file(&path)?;
        output
            .write_all(
                &serde_json::to_vec(&expected)
                    .map_err(|_| selection_error("recovery_selection_file"))?,
            )
            .and_then(|()| output.sync_all())
            .map_err(io_error)?;
        drop(output);
        // 绑定发布早于选择提交；部分绑定失败时保留材料并拒绝该目标。
        sync_directory(&bindings).map_err(io_error)?;
        sync_directory(root).map_err(io_error)?;
    }
    regular(&path, 4096)?;
    let mut bytes = Vec::new();
    File::open(&path)
        .map_err(io_error)?
        .take(4097)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > 4096 {
        return Err(selection_error("recovery_selection_file"));
    }
    let actual: Binding =
        serde_json::from_slice(&bytes).map_err(|_| selection_error("recovery_selection_file"))?;
    directory.check()?;
    if actual != expected {
        return Err(selection_error("recovery_selection_changed"));
    }
    Ok(())
}
fn raw_selection(root: &Path) -> Result<Option<Vec<u8>>, AppError> {
    let path = root.join(RECORD);
    let before = match path_identity(&path) {
        Ok(id) => id,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    regular(&path, 64 * 1024)?;
    let mut file = File::open(&path).map_err(io_error)?;
    let opened = file_identity(&file).map_err(io_error)?;
    if (before.device, before.inode) != (opened.device, opened.inode) || opened.links != 1 {
        return Err(selection_error("recovery_selection_changed"));
    }
    let mut bytes = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take(64 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > 64 * 1024 {
        return Err(selection_error("recovery_selection_file"));
    }
    Ok(Some(bytes))
}
fn read_selection(root: &Path) -> Result<Option<Vec<u8>>, AppError> {
    let Some(bytes) = raw_selection(root)? else {
        return Ok(None);
    };
    if bytes.len() as u64 > LIMIT {
        return Err(selection_error("recovery_selection_file"));
    }
    let record: Selection =
        serde_json::from_slice(&bytes).map_err(|_| selection_error("recovery_selection_file"))?;
    if record.format_version != 1
        || record
            .profile_id
            .as_deref()
            .is_some_and(|id| !valid_profile_id(id))
    {
        return Err(selection_error("recovery_selection_file"));
    }
    Ok(Some(bytes))
}

/// 所有业务路径由同一个目标推导；注册表根始终留在原目录。
#[derive(Debug)]
pub struct Routes {
    pub data: PathBuf,
    pub cache: PathBuf,
    pub downloads: PathBuf,
    pub exports: PathBuf,
    pub snapshots: PathBuf,
    pub profiles: PathBuf,
}

/// 独立恢复窗口只锁目标，不取得正在运行的原库锁，也不读取或修改下次启动选择。
pub(crate) fn open_independent(
    root: &Path,
    expected: &Manifest,
    app: &str,
) -> Result<(Routes, InstanceGuard), AppError> {
    let identity = Identity::capture(root)?;
    let (data, cache, guard, identities) = open_profile(root, &expected.id, app, Some(expected))?;
    bind(root, &expected.id, app, &identities, true)?;
    identity.check()?;
    Ok((
        Routes {
            downloads: data.join("saved-previews"),
            exports: data.join("collection-exports"),
            snapshots: data.join("database-snapshots"),
            profiles: data.join("recovery-profiles"),
            data,
            cache,
        },
        guard,
    ))
}

fn open_profile(
    root: &Path,
    id: &str,
    app: &str,
    expected: Option<&Manifest>,
) -> Result<(PathBuf, PathBuf, InstanceGuard, Vec<Identity>), AppError> {
    let profiles = root.join("recovery-profiles");
    let mut identities = vec![Identity::capture(&profiles)?];
    let profile = read(&profiles, id, app)?;
    let outer = profiles.join(id);
    for path in [
        &outer,
        &outer.join("data"),
        Path::new(&profile.path),
        &outer.join("cache"),
        &outer.join("config"),
        &Path::new(&profile.path).join("saved-previews"),
    ] {
        identities.push(Identity::capture(path)?);
    }
    let (_, guard) = match expected {
        Some(expected) => activate_checked(&profiles, id, app, Some(expected))?,
        None => activate(&profiles, id, app)?,
    };
    super::super::super::startup::preflight_sidecars(
        &Path::new(&profile.path).join("wallpaper.sqlite3"),
    )?;
    for identity in &identities {
        identity.check()?;
    }
    Ok((
        PathBuf::from(profile.path),
        outer.join("cache").join(app),
        guard,
        identities,
    ))
}
pub struct Registry {
    root: Identity,
    app: String,
    default_cache: PathBuf,
    _guard: InstanceGuard,
}
pub struct Opened {
    pub routes: Routes,
    // 同时持有原目录和目标目录锁，独立恢复窗口不能同时打开目标。
    _registry: Registry,
    _target: Option<InstanceGuard>,
}
impl Opened {
    pub fn choose_next(&self, id: Option<&str>) -> Result<(), AppError> {
        self._registry.review(id)?.commit()
    }
}
pub struct Review<'a> {
    registry: &'a Registry,
    previous: Option<Vec<u8>>,
    next: Selection,
    identities: Vec<Identity>,
    _target: Option<InstanceGuard>,
    preserve_previous: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum CommitStage {
    Prepared,
    Published,
    Durable,
}

/// 只允许清理明确审阅过的孤立临时文件；不把其内容当作选择。
pub struct PendingReview<'a> {
    registry: &'a Registry,
    bytes: Vec<u8>,
    device: u64,
    inode: u64,
}
impl PendingReview<'_> {
    pub fn discard(self) -> Result<(), AppError> {
        self.registry.root.check()?;
        let path = self.registry.root.path.join(PENDING);
        regular(&path, LIMIT)?;
        let id = path_identity(&path).map_err(io_error)?;
        if (id.device, id.inode) != (self.device, self.inode)
            || fs::read(&path).map_err(io_error)? != self.bytes
        {
            return Err(selection_error("recovery_selection_changed"));
        }
        fs::remove_file(path).map_err(io_error)?;
        sync_directory(&self.registry.root.path)
            .map_err(|_| selection_error("recovery_selection_unknown"))
    }
}
impl Registry {
    pub fn open(root: &Path, app: &str, default_cache: PathBuf) -> Result<Self, AppError> {
        if !identifier(app) {
            return Err(selection_error("invalid_input"));
        }
        let identity = Identity::capture(root)?;
        let guard = InstanceGuard::acquire(root).map_err(|error| {
            selection_error(if error.kind() == ErrorKind::WouldBlock {
                "recovery_selection_busy"
            } else {
                "recovery_selection_file"
            })
        })?;
        identity.check()?;
        Ok(Self {
            root: identity,
            app: app.into(),
            default_cache,
            _guard: guard,
        })
    }
    fn target(
        &self,
        id: Option<&str>,
        create_binding: bool,
    ) -> Result<(Routes, Option<InstanceGuard>, Vec<Identity>), AppError> {
        self.root.check()?;
        let profiles = self.root.path.join("recovery-profiles");
        let (data, cache, guard, identities) = if let Some(id) = id {
            let (data, cache, guard, identities) =
                open_profile(&self.root.path, id, &self.app, None)?;
            bind(&self.root.path, id, &self.app, &identities, create_binding)?;
            (data, cache, Some(guard), identities)
        } else {
            (
                self.root.path.clone(),
                self.default_cache.clone(),
                None,
                Vec::new(),
            )
        };
        let routes = Routes {
            downloads: data.join("saved-previews"),
            exports: data.join("collection-exports"),
            snapshots: data.join("database-snapshots"),
            profiles,
            data,
            cache,
        };
        Ok((routes, guard, identities))
    }
    pub fn review(&self, id: Option<&str>) -> Result<Review<'_>, AppError> {
        self.root.check()?;
        let previous = read_selection(&self.root.path)?;
        let (_, guard, identities) = self.target(id, true)?;
        Ok(Review {
            registry: self,
            previous,
            next: Selection {
                format_version: 1,
                profile_id: id.map(str::to_owned),
            },
            identities,
            _target: guard,
            preserve_previous: false,
        })
    }
    pub fn review_repair(&self, id: Option<&str>) -> Result<Review<'_>, AppError> {
        self.root.check()?;
        if read_selection(&self.root.path).is_ok() {
            return self.review(id);
        }
        let previous = raw_selection(&self.root.path)?;
        if previous.is_none() {
            return Err(selection_error("recovery_selection_changed"));
        }
        let (_, guard, identities) = self.target(id, true)?;
        Ok(Review {
            registry: self,
            previous,
            next: Selection {
                format_version: 1,
                profile_id: id.map(str::to_owned),
            },
            identities,
            _target: guard,
            preserve_previous: true,
        })
    }
    fn selected_id(&self) -> Result<Option<String>, AppError> {
        self.root.check()?;
        read_selection(&self.root.path)?
            .map(|bytes| {
                serde_json::from_slice::<Selection>(&bytes)
                    .map(|selection| selection.profile_id)
                    .map_err(|_| selection_error("recovery_selection_file"))
            })
            .transpose()
            .map(Option::flatten)
    }
    pub fn pending(&self) -> Result<Option<PendingReview<'_>>, AppError> {
        self.root.check()?;
        let path = self.root.path.join(PENDING);
        let before = match path_identity(&path) {
            Ok(id) => id,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        regular(&path, LIMIT)?;
        let file = File::open(path).map_err(io_error)?;
        let opened = file_identity(&file).map_err(io_error)?;
        if (before.device, before.inode) != (opened.device, opened.inode) || opened.links != 1 {
            return Err(selection_error("recovery_selection_changed"));
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        if bytes.len() as u64 > LIMIT {
            return Err(selection_error("recovery_selection_file"));
        }
        Ok(Some(PendingReview {
            registry: self,
            bytes,
            device: before.device,
            inode: before.inode,
        }))
    }
    pub fn resolve(self) -> Result<Opened, AppError> {
        self.root.check()?;
        let id = self.selected_id()?;
        let (routes, guard, _) = self.target(id.as_deref(), false)?;
        Ok(Opened {
            routes,
            _registry: self,
            _target: guard,
        })
    }
}
impl Review<'_> {
    pub fn commit(self) -> Result<(), AppError> {
        self.commit_with(|_| Ok(()))
    }
    fn commit_with(
        self,
        mut checkpoint: impl FnMut(CommitStage) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        let root = &self.registry.root.path;
        let check = || {
            self.registry.root.check()?;
            for identity in &self.identities {
                identity.check()?;
            }
            if let Some(id) = self.next.profile_id.as_deref() {
                bind(root, id, &self.registry.app, &self.identities, false)?;
            }
            if raw_selection(root)? != self.previous {
                return Err(selection_error("recovery_selection_changed"));
            }
            Ok(())
        };
        check()?;
        if self.preserve_previous {
            let bytes = self
                .previous
                .as_deref()
                .ok_or_else(|| selection_error("recovery_selection_changed"))?;
            let archive = root.join(format!(
                "recovery-selection-rejected-{:x}.json",
                Sha256::digest(bytes)
            ));
            if archive.try_exists().map_err(io_error)? || archive.is_symlink() {
                regular(&archive, 64 * 1024)?;
                if fs::read(&archive).map_err(io_error)? != bytes {
                    return Err(selection_error("recovery_selection_changed"));
                }
            } else {
                let mut output = new_file(&archive)?;
                output
                    .write_all(bytes)
                    .and_then(|()| output.sync_all())
                    .map_err(io_error)?;
            }
            sync_directory(root).map_err(io_error)?;
        }
        let pending = root.join(PENDING);
        let mut file = new_file(&pending)?;
        let bytes = serde_json::to_vec(&self.next)
            .map_err(|_| selection_error("recovery_selection_file"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(io_error)?;
        drop(file);
        // 故障／进程终止遗留pending永不自动提升，旧选择保持权威。
        checkpoint(CommitStage::Prepared)?;
        check()?;
        regular(&pending, LIMIT)?;
        if fs::read(&pending).map_err(io_error)? != bytes {
            return Err(selection_error("recovery_selection_changed"));
        }
        fs::rename(&pending, root.join(RECORD)).map_err(io_error)?;
        checkpoint(CommitStage::Published)?;
        sync_directory(root).map_err(|_| selection_error("recovery_selection_unknown"))?;
        checkpoint(CommitStage::Durable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const APP: &str = "test.selection";
    pub(super) struct Fixture {
        pub(super) root: PathBuf,
        pub(super) id: String,
        pub(super) data: PathBuf,
    }
    impl Fixture {
        pub(super) fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "animewallpaper-selection-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let root = canonical_path(&root).unwrap();
            let mut database = Database::open(&root.join("wallpaper.sqlite3")).unwrap();
            database.save_rating(crate::core::Rating::Safe).unwrap();
            let snapshots = root.join("database-snapshots");
            let source = database.create_snapshot(&snapshots).unwrap();
            drop(database);
            let profile = create_with_images(
                &snapshots,
                &root.join("recovery-profiles"),
                &source.manifest.id,
                APP,
                false,
            )
            .unwrap();
            Self {
                root,
                id: profile.manifest.id,
                data: PathBuf::from(profile.path),
            }
        }
        fn registry(&self) -> Registry {
            Registry::open(&self.root, APP, self.root.join("original-cache")).unwrap()
        }
        pub(super) fn select(&self) {
            self.registry()
                .review(Some(&self.id))
                .unwrap()
                .commit()
                .unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    fn persisted_choice_routes_all_paths_and_reopens_valid_new_data_without_touching_original() {
        let f = Fixture::new();
        let original = fs::read(f.root.join("wallpaper.sqlite3")).unwrap();
        f.select();
        let bytes = fs::read(f.root.join(RECORD)).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            serde_json::json!({"formatVersion":1,"profileId":f.id})
        );
        for _ in 0..2 {
            let opened = f.registry().resolve().unwrap();
            assert_eq!(opened.routes.data, f.data);
            assert_eq!(opened.routes.downloads, f.data.join("saved-previews"));
            assert_eq!(opened.routes.exports, f.data.join("collection-exports"));
            assert_eq!(opened.routes.snapshots, f.data.join("database-snapshots"));
            assert_eq!(opened.routes.profiles, f.root.join("recovery-profiles"));
            assert_eq!(
                opened.routes.cache,
                f.root
                    .join("recovery-profiles")
                    .join(&f.id)
                    .join("cache")
                    .join(APP)
            );
            let mut database =
                Database::open(&opened.routes.data.join("wallpaper.sqlite3")).unwrap();
            database.save_rating(crate::core::Rating::Explicit).unwrap();
            drop(database);
        }
        assert_eq!(
            fs::read(f.root.join("wallpaper.sqlite3")).unwrap(),
            original
        );
        assert_eq!(
            Database::open(&f.data.join("wallpaper.sqlite3"))
                .unwrap()
                .settings()
                .unwrap()
                .rating,
            crate::core::Rating::Explicit
        );
    }
    #[test]
    fn absent_record_uses_original_and_explicit_original_choice_is_atomic() {
        let f = Fixture::new();
        assert_eq!(f.registry().resolve().unwrap().routes.data, f.root);
        f.select();
        f.registry().review(None).unwrap().commit().unwrap();
        let opened = f.registry().resolve().unwrap();
        assert_eq!(opened.routes.data, f.root);
        assert_eq!(opened.routes.cache, f.root.join("original-cache"));
        assert!(f.data.join("wallpaper.sqlite3").exists());
    }
    #[test]
    fn original_and_target_locks_block_conflicting_openers_and_release_on_drop() {
        let f = Fixture::new();
        let guard = InstanceGuard::acquire(&f.root).unwrap();
        assert!(Registry::open(&f.root, APP, PathBuf::new()).is_err());
        drop(guard);
        let (_, target) = activate(&f.root.join("recovery-profiles"), &f.id, APP).unwrap();
        assert!(f.registry().review(Some(&f.id)).is_err());
        drop(target);
        f.select();
        let opened = f.registry().resolve().unwrap();
        assert!(activate(&f.root.join("recovery-profiles"), &f.id, APP).is_err());
        assert!(InstanceGuard::acquire(&f.root).is_err());
        drop(opened);
        assert!(activate(&f.root.join("recovery-profiles"), &f.id, APP).is_ok());
    }
    #[test]
    fn malformed_future_unknown_fields_and_traversal_never_fall_back_or_modify_record() {
        let f = Fixture::new();
        for raw in [
            "broken".to_owned(),
            " ".repeat(513),
            r#"{"formatVersion":2,"profileId":null}"#.into(),
            r#"{"formatVersion":1,"profileId":"../escape"}"#.into(),
            r#"{"formatVersion":1,"profileId":null,"path":"/tmp"}"#.into(),
            r#"{"formatVersion":1}"#.into(),
        ] {
            fs::write(f.root.join(RECORD), &raw).unwrap();
            assert!(f.registry().resolve().is_err(), "accepted {raw}");
            assert_eq!(fs::read_to_string(f.root.join(RECORD)).unwrap(), raw);
        }
    }
    #[test]
    fn missing_or_corrupt_selected_target_does_not_open_original_or_recreate_target() {
        let f = Fixture::new();
        f.select();
        let database = f.data.join("wallpaper.sqlite3");
        fs::write(&database, b"corrupt-preserve").unwrap();
        assert!(f.registry().resolve().is_err());
        assert_eq!(fs::read(&database).unwrap(), b"corrupt-preserve");
        let outer = f.root.join("recovery-profiles").join(&f.id);
        fs::rename(&outer, outer.with_extension("preserved")).unwrap();
        assert!(f.registry().resolve().is_err());
        assert!(!outer.exists());
        assert!(f.root.join(RECORD).exists());
    }
    #[cfg(unix)]
    #[test]
    fn record_symlink_and_hardlink_are_rejected_without_rewriting_other_file() {
        let f = Fixture::new();
        let target = f.root.join("other");
        let raw = br#"{"formatVersion":1,"profileId":null}"#;
        fs::write(&target, raw).unwrap();
        std::os::unix::fs::symlink(&target, f.root.join(RECORD)).unwrap();
        assert!(f.registry().resolve().is_err());
        fs::remove_file(f.root.join(RECORD)).unwrap();
        fs::hard_link(&target, f.root.join(RECORD)).unwrap();
        assert!(f.registry().resolve().is_err());
        assert_eq!(fs::read(&target).unwrap(), raw);
    }
    #[test]
    fn interruption_before_publication_keeps_previous_choice_and_never_promotes_pending() {
        let f = Fixture::new();
        f.select();
        let previous = fs::read(f.root.join(RECORD)).unwrap();
        let registry = f.registry();
        assert!(
            registry
                .review(None)
                .unwrap()
                .commit_with(|_| Err(selection_error("interrupted")))
                .is_err()
        );
        drop(registry);
        assert_eq!(fs::read(f.root.join(RECORD)).unwrap(), previous);
        assert!(f.root.join(PENDING).exists());
        assert_eq!(f.registry().resolve().unwrap().routes.data, f.data);
        assert!(f.registry().review(None).unwrap().commit().is_err());
        assert_eq!(fs::read(f.root.join(RECORD)).unwrap(), previous);
    }
    #[test]
    fn stale_review_and_directory_replacement_are_rejected_before_publication() {
        let f = Fixture::new();
        let registry = f.registry();
        #[cfg(unix)]
        {
            let review = registry.review(Some(&f.id)).unwrap();
            fs::rename(&f.data, f.data.with_extension("preserved")).unwrap();
            fs::create_dir(&f.data).unwrap();
            assert!(review.commit().is_err());
            assert!(!f.root.join(RECORD).exists());
            assert!(!f.root.join(PENDING).exists());
        }
        let stale = registry.review(None).unwrap();
        fs::write(
            f.root.join(RECORD),
            br#"{"formatVersion":1,"profileId":null}"#,
        )
        .unwrap();
        assert!(stale.commit().is_err());
    }
    #[cfg(unix)]
    #[test]
    fn replaced_target_symlink_and_root_alias_are_rejected() {
        let f = Fixture::new();
        f.select();
        let moved = f.data.with_extension("preserved");
        fs::rename(&f.data, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &f.data).unwrap();
        assert!(f.registry().resolve().is_err());
        let alias = f.root.join("alias");
        std::os::unix::fs::symlink(&f.root, &alias).unwrap();
        assert!(Registry::open(&alias, APP, PathBuf::new()).is_err());
    }
    #[test]
    fn pending_cleanup_is_explicit_exact_and_cannot_apply_a_truncated_or_replaced_record() {
        let f = Fixture::new();
        f.select();
        let original = fs::read(f.root.join(RECORD)).unwrap();
        let registry = f.registry();
        fs::write(f.root.join(PENDING), b"partial").unwrap();
        let review = registry.pending().unwrap().unwrap();
        fs::write(f.root.join(PENDING), b"changed").unwrap();
        assert!(review.discard().is_err());
        assert_eq!(fs::read(f.root.join(PENDING)).unwrap(), b"changed");
        let review = registry.pending().unwrap().unwrap();
        let other = f.root.join("retained-pending");
        fs::rename(f.root.join(PENDING), &other).unwrap();
        fs::write(f.root.join(PENDING), b"changed").unwrap();
        assert!(review.discard().is_err());
        registry.pending().unwrap().unwrap().discard().unwrap();
        assert!(registry.pending().unwrap().is_none());
        assert_eq!(fs::read(other).unwrap(), b"changed");
        assert_eq!(fs::read(f.root.join(RECORD)).unwrap(), original);
        registry.review(None).unwrap().commit().unwrap();
    }
    #[test]
    fn persisted_binding_rejects_replaced_directory_even_with_identical_valid_receipts() {
        let f = Fixture::new();
        f.select();
        let outer = f.root.join("recovery-profiles").join(&f.id);
        // 不动数据库或收据，只把cache目录换成同名新目录；重启后也须拒绝。
        fs::rename(outer.join("cache"), outer.join("cache-preserved")).unwrap();
        fs::create_dir(outer.join("cache")).unwrap();
        assert!(f.registry().resolve().is_err());
        assert!(f.registry().review(Some(&f.id)).is_err());
        assert!(outer.join("receipt.json").exists());
        assert!(outer.join("activation.receipt").exists());
        f.registry().review(None).unwrap().commit().unwrap();
        assert_eq!(f.registry().resolve().unwrap().routes.data, f.root);
    }
    #[test]
    fn missing_corrupt_or_linked_binding_is_preserved_and_never_reissued_at_startup() {
        let f = Fixture::new();
        f.select();
        let path = f
            .root
            .join("recovery-bindings")
            .join(format!("{}.json", f.id));
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, b"partial-preserve").unwrap();
        assert!(f.registry().resolve().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"partial-preserve");
        fs::remove_file(&path).unwrap();
        assert!(f.registry().resolve().is_err());
        assert!(!path.exists());
        #[cfg(unix)]
        {
            let other = f.root.join("other-binding");
            fs::write(&other, bytes).unwrap();
            std::os::unix::fs::symlink(&other, &path).unwrap();
            assert!(f.registry().resolve().is_err());
            assert!(path.is_symlink());
        }
        #[cfg(not(unix))]
        let _ = bytes;
    }
    #[test]
    #[ignore = "仅由下方父测试以受控临时目录启动，验证无析构退出"]
    fn selection_crash_child() {
        let root = PathBuf::from(std::env::var_os("ANIMEWALLPAPER_SELECTION_TEST_ROOT").unwrap());
        assert_eq!(
            root.parent().unwrap(),
            canonical_path(&std::env::temp_dir()).unwrap()
        );
        assert!(
            root.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("animewallpaper-selection-")
        );
        let stage = std::env::var("ANIMEWALLPAPER_SELECTION_TEST_STAGE").unwrap();
        let requested = match stage.as_str() {
            "prepared" => CommitStage::Prepared,
            "published" => CommitStage::Published,
            "durable" => CommitStage::Durable,
            _ => panic!("invalid stage"),
        };
        let registry = Registry::open(&root, APP, root.join("original-cache")).unwrap();
        registry
            .review(None)
            .unwrap()
            .commit_with(|stage| {
                if stage == requested {
                    std::process::exit(87);
                }
                Ok(())
            })
            .unwrap();
        panic!("未触发指定退出点");
    }
    #[test]
    fn three_real_process_exit_points_reopen_one_complete_choice_and_preserve_both_databases() {
        for stage in ["prepared", "published", "durable"] {
            let f = Fixture::new();
            f.select();
            let original = fs::read(f.root.join("wallpaper.sqlite3")).unwrap();
            let recovered = fs::read(f.data.join("wallpaper.sqlite3")).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "storage::snapshots::profiles::selection::tests::selection_crash_child",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ANIMEWALLPAPER_SELECTION_TEST_ROOT", &f.root)
                .env("ANIMEWALLPAPER_SELECTION_TEST_STAGE", stage)
                .output()
                .unwrap();
            assert_eq!(
                output.status.code(),
                Some(87),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let registry = f.registry();
            if stage == "prepared" {
                assert!(registry.pending().unwrap().is_some());
                registry.pending().unwrap().unwrap().discard().unwrap();
            } else {
                assert!(registry.pending().unwrap().is_none());
            }
            let opened = registry.resolve().unwrap();
            assert_eq!(
                opened.routes.data,
                if stage == "prepared" {
                    &f.data
                } else {
                    &f.root
                }
                .to_path_buf()
            );
            assert_eq!(
                fs::read(f.root.join("wallpaper.sqlite3")).unwrap(),
                original
            );
            assert_eq!(
                fs::read(f.data.join("wallpaper.sqlite3")).unwrap(),
                recovered
            );
        }
    }
}
