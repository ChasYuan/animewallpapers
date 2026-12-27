//! 启动选择与一次性审阅协调；文件核验在blocking线程执行。
use super::*;
use std::{
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

const TTL: Duration = Duration::from_secs(300);
use crate::core::recovery::{
    SelectionReview as ReviewReply, SelectionStatus as Status, SelectionTarget,
};
#[derive(PartialEq, Eq)]
struct FileProof {
    name: &'static str,
    key: DirectoryKey,
    bytes: u64,
    sha256: String,
}
fn fingerprint(root: &Path) -> Result<Vec<FileProof>, AppError> {
    let mut result = Vec::new();
    let mut total = 0;
    for name in [
        "wallpaper.sqlite3",
        "wallpaper.sqlite3-wal",
        "wallpaper.sqlite3-shm",
        "wallpaper.sqlite3-journal",
    ] {
        let path = root.join(name);
        let before = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(io_error(error)),
        };
        regular(&path, MAX_BYTES)?;
        let before_id = path_identity(&path).map_err(io_error)?;
        total += before.len();
        if total > 1024 * 1024 * 1024 {
            return Err(selection_error("recovery_selection_limit"));
        }
        let file = File::open(&path).map_err(io_error)?;
        let opened = file_identity(&file).map_err(io_error)?;
        if (before_id.device, before_id.inode) != (opened.device, opened.inode) || opened.links != 1
        {
            return Err(selection_error("recovery_selection_changed"));
        }
        let mut digest = Sha256::new();
        let mut input = file.take(MAX_BYTES + 1);
        let mut buffer = [0; 64 * 1024];
        let mut bytes = 0;
        loop {
            let count = input.read(&mut buffer).map_err(io_error)?;
            if count == 0 {
                break;
            }
            bytes += count as u64;
            if bytes > MAX_BYTES {
                return Err(selection_error("recovery_selection_limit"));
            }
            digest.update(&buffer[..count]);
        }
        let after = fs::symlink_metadata(&path).map_err(io_error)?;
        let after_id = path_identity(&path).map_err(io_error)?;
        if (
            before_id.device,
            before_id.inode,
            before.len(),
            before.modified().ok(),
        ) != (
            after_id.device,
            after_id.inode,
            after.len(),
            after.modified().ok(),
        ) || bytes != before.len()
        {
            return Err(selection_error("recovery_selection_changed"));
        }
        result.push(FileProof {
            name,
            key: DirectoryKey {
                device: before_id.device,
                inode: before_id.inode,
            },
            bytes,
            sha256: format!("{:x}", digest.finalize()),
        });
    }
    Ok(result)
}
enum Intent {
    Select {
        id: Option<String>,
        previous: Option<Vec<u8>>,
        files: Option<Vec<FileProof>>,
    },
    Discard {
        bytes: Vec<u8>,
        key: DirectoryKey,
    },
}
struct Proof {
    token: String,
    created: Instant,
    issued_wall: SystemTime,
    intent: Intent,
}

pub struct Controller {
    registry: Registry,
    pub routes: Option<Routes>,
    pub startup_error: Option<AppError>,
    current_profile_id: Option<String>,
    _target: Option<InstanceGuard>,
    active_identities: Vec<Identity>,
    proof: Mutex<Option<Proof>>,
    prepare_generation: std::sync::atomic::AtomicU64,
}
impl Controller {
    pub fn start(root: &Path, app: &str, cache: PathBuf) -> Result<Self, AppError> {
        match fs::metadata(root) {
            Ok(metadata) if metadata.is_dir() => (),
            Ok(_) => return Err(selection_error("recovery_selection_path")),
            Err(error) if error.kind() == ErrorKind::NotFound => private_directory(root)?,
            Err(error) => return Err(io_error(error)),
        }
        // Tauri/XDG的原根允许合法目录别名；固定到真实根后再加锁，副本仍逐层拒绝链接。
        let root = canonical_path(root).map_err(io_error)?;
        let registry = Registry::open(&root, app, cache)?;
        let active = registry.selected_id().and_then(|id| {
            registry
                .target(id.as_deref(), false)
                .map(|(routes, guard, identities)| (id, routes, guard, identities))
        });
        let (current_profile_id, routes, target, active_identities, startup_error) = match active {
            Ok((id, routes, guard, identities)) => (id, Some(routes), guard, identities, None),
            Err(error) => (None, None, None, Vec::new(), Some(error)),
        };
        Ok(Self {
            registry,
            routes,
            startup_error,
            current_profile_id,
            _target: target,
            active_identities,
            proof: Mutex::new(None),
            prepare_generation: std::sync::atomic::AtomicU64::new(0),
        })
    }
    pub fn bootstrap(&self) -> &Path {
        &self.registry.root.path
    }
    fn make_review(&self, id: Option<&str>) -> Result<Review<'_>, AppError> {
        if self.routes.is_some() && id == self.current_profile_id.as_deref() {
            self.registry.root.check()?;
            if self
                .registry
                .selected_id()
                .is_ok_and(|next| next.as_deref() == id)
            {
                return Err(selection_error("recovery_selection_current"));
            }
            for identity in &self.active_identities {
                identity.check()?;
            }
            // 当前目标的锁由整个会话持有。明确取消下次切换，不重新打开正在使用的库。
            return Ok(Review {
                registry: &self.registry,
                previous: raw_selection(self.bootstrap())?,
                next: Selection {
                    format_version: 1,
                    profile_id: id.map(str::to_owned),
                },
                identities: self.active_identities.clone(),
                _target: None,
                preserve_previous: read_selection(self.bootstrap()).is_err(),
            });
        }
        self.registry.review_repair(id)
    }
    pub fn status(&self) -> Result<Status, AppError> {
        let _proof = self
            .proof
            .lock()
            .map_err(|_| selection_error("recovery_selection_busy"))?;
        self.registry.root.check()?;
        let next = self.registry.selected_id();
        let selection_error = next
            .as_ref()
            .err()
            .or(self.startup_error.as_ref())
            .map(|error| error.code.to_owned());
        let pending = match fs::symlink_metadata(self.bootstrap().join(PENDING)) {
            Ok(_) => true,
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => return Err(io_error(error)),
        };
        Ok(Status {
            supported: true,
            current_profile_id: self.current_profile_id.clone(),
            next_known: next.is_ok(),
            next_profile_id: next.ok().flatten(),
            blocked: self.routes.is_none(),
            pending,
            selection_error,
        })
    }
    pub fn prepare(
        &self,
        id: Option<&str>,
        discard_pending: bool,
    ) -> Result<ReviewReply, AppError> {
        // 先在短锁内递增代次并作废旧审阅令牌，将耗时的磁盘指纹哈希与 SQLite 预检放到锁外执行。
        let generation = {
            let mut proof = self
                .proof
                .lock()
                .map_err(|_| selection_error("recovery_selection_busy"))?;
            *proof = None;
            self.prepare_generation.fetch_add(1, Ordering::AcqRel) + 1
        };
        let (intent, preserves_invalid_selection, target) = if discard_pending {
            if id.is_some() {
                return Err(selection_error("invalid_input"));
            }
            let pending = self
                .registry
                .pending()?
                .ok_or_else(|| selection_error("recovery_selection_changed"))?;
            (
                Intent::Discard {
                    bytes: pending.bytes,
                    key: DirectoryKey {
                        device: pending.device,
                        inode: pending.inode,
                    },
                },
                false,
                SelectionTarget::Pending,
            )
        } else {
            let keeping_current = self.routes.is_some() && id == self.current_profile_id.as_deref();
            let review = self.make_review(id)?;
            let data = id
                .map(|id| {
                    self.bootstrap()
                        .join("recovery-profiles")
                        .join(id)
                        .join("data")
                        .join(&self.registry.app)
                })
                .unwrap_or_else(|| self.bootstrap().to_path_buf());
            let (files, target) = if keeping_current {
                (None, SelectionTarget::Current)
            } else {
                let before = fingerprint(&data)?;
                let summary = super::super::super::super::startup::review_summary(
                    &data.join("wallpaper.sqlite3"),
                )?;
                let after = fingerprint(&data)?;
                if before != after {
                    return Err(selection_error("recovery_selection_changed"));
                }
                let target = match summary {
                    Some(summary) => SelectionTarget::Existing { summary },
                    None if id.is_none() => SelectionTarget::Empty,
                    None => return Err(selection_error("recovery_selection_changed")),
                };
                (Some(after), target)
            };
            let preserves = review.preserve_previous;
            (
                Intent::Select {
                    id: id.map(str::to_owned),
                    previous: review.previous,
                    files,
                },
                preserves,
                target,
            )
        };
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| selection_error("recovery_selection_file"))?
            .as_nanos();
        let token = format!(
            "{:08x}{stamp:x}-{:x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut proof = self
            .proof
            .lock()
            .map_err(|_| selection_error("recovery_selection_busy"))?;
        if self.prepare_generation.load(Ordering::Acquire) != generation {
            return Err(selection_error("recovery_selection_changed"));
        }
        *proof = Some(Proof {
            token: token.clone(),
            created: Instant::now(),
            issued_wall: SystemTime::now(),
            intent,
        });
        Ok(ReviewReply {
            token,
            profile_id: id.map(str::to_owned),
            discard_pending,
            preserves_invalid_selection,
            expires_in_seconds: 300,
            target,
        })
    }
    pub fn confirm(&self, token: &str) -> Result<(), AppError> {
        if token.is_empty() || token.len() > 96 {
            return Err(selection_error("invalid_input"));
        }
        let mut guard = self
            .proof
            .lock()
            .map_err(|_| selection_error("recovery_selection_busy"))?;
        if !guard.as_ref().is_some_and(|proof| proof.token == token) {
            return Err(selection_error("recovery_selection_stale"));
        }
        let proof = guard
            .take()
            .ok_or_else(|| selection_error("recovery_selection_stale"))?;
        if proof.created.elapsed() >= TTL
            || !proof
                .issued_wall
                .elapsed()
                .is_ok_and(|elapsed| elapsed < TTL)
        {
            return Err(selection_error("recovery_selection_stale"));
        }
        match proof.intent {
            Intent::Select {
                id,
                previous,
                files,
            } => {
                let review = self.make_review(id.as_deref())?;
                let data = id
                    .as_deref()
                    .map(|id| {
                        self.bootstrap()
                            .join("recovery-profiles")
                            .join(id)
                            .join("data")
                            .join(&self.registry.app)
                    })
                    .unwrap_or_else(|| self.bootstrap().to_path_buf());
                let files_changed = match files {
                    Some(files) => fingerprint(&data)? != files,
                    None => self.routes.is_none() || id != self.current_profile_id,
                };
                if review.previous != previous || files_changed {
                    return Err(selection_error("recovery_selection_changed"));
                }
                review.commit()
            }
            Intent::Discard { bytes, key } => {
                let pending = self
                    .registry
                    .pending()?
                    .ok_or_else(|| selection_error("recovery_selection_changed"))?;
                if pending.bytes != bytes
                    || (pending.device, pending.inode) != (key.device, key.inode)
                {
                    return Err(selection_error("recovery_selection_changed"));
                }
                pending.discard()
            }
        }
    }
    pub fn cancel(&self, token: &str) -> Result<(), AppError> {
        if token.is_empty() || token.len() > 96 {
            return Err(selection_error("invalid_input"));
        }
        let mut guard = self
            .proof
            .lock()
            .map_err(|_| selection_error("recovery_selection_busy"))?;
        if guard.as_ref().is_some_and(|proof| proof.token == token) {
            *guard = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{APP, Fixture};
    use super::*;
    fn start(f: &Fixture) -> Controller {
        Controller::start(&f.root, APP, f.root.join("cache")).unwrap()
    }

    #[test]
    fn wall_clock_expired_or_preissue_confirmation_preserves_choices_and_pending_files() {
        for discard in [false, true] {
            for reversed in [false, true] {
                let f = Fixture::new();
                if discard {
                    fs::write(f.root.join(PENDING), b"preserve-expired-pending").unwrap();
                }
                let original = fs::read(f.root.join("wallpaper.sqlite3")).unwrap();
                let target = fs::read(f.data.join("wallpaper.sqlite3")).unwrap();
                let controller = start(&f);
                let id = if discard { None } else { Some(f.id.as_str()) };
                let review = controller.prepare(id, discard).unwrap();
                controller
                    .proof
                    .lock()
                    .unwrap()
                    .as_mut()
                    .unwrap()
                    .issued_wall = if reversed {
                    SystemTime::now() + Duration::from_secs(3600)
                } else {
                    SystemTime::now() - TTL - Duration::from_secs(1)
                };
                assert_eq!(
                    controller.confirm(&review.token).unwrap_err().code,
                    "recovery_selection_stale"
                );
                assert!(controller.proof.lock().unwrap().is_none());
                assert!(!f.root.join(RECORD).exists());
                assert_eq!(
                    fs::read(f.root.join("wallpaper.sqlite3")).unwrap(),
                    original
                );
                assert_eq!(fs::read(f.data.join("wallpaper.sqlite3")).unwrap(), target);
                if discard {
                    assert_eq!(
                        fs::read(f.root.join(PENDING)).unwrap(),
                        b"preserve-expired-pending"
                    );
                }
                assert!(controller.confirm(&review.token).is_err());
                assert!(InstanceGuard::acquire(&f.data).is_ok());
                let fresh = controller.prepare(id, discard).unwrap();
                controller.confirm(&fresh.token).unwrap();
                assert!(controller.confirm(&fresh.token).is_err());
                assert_eq!(f.root.join(RECORD).exists(), !discard);
                assert!(!f.root.join(PENDING).exists());
                assert_eq!(
                    fs::read(f.root.join("wallpaper.sqlite3")).unwrap(),
                    original
                );
                assert_eq!(fs::read(f.data.join("wallpaper.sqlite3")).unwrap(), target);
            }
        }
    }

    #[test]
    fn confirmation_only_changes_next_start_and_token_is_single_use_and_instance_bound() {
        let f = Fixture::new();
        let controller = start(&f);
        let review = controller.prepare(Some(&f.id), false).unwrap();
        assert!(!f.root.join(RECORD).exists());
        let other = Fixture::new();
        assert!(start(&other).confirm(&review.token).is_err());
        controller.confirm(&review.token).unwrap();
        assert!(controller.confirm(&review.token).is_err());
        assert_eq!(controller.routes.as_ref().unwrap().data, f.root);
        assert_eq!(
            controller.status().unwrap().next_profile_id.as_deref(),
            Some(f.id.as_str())
        );
        drop(controller);
        let reopened = start(&f);
        assert_eq!(reopened.routes.as_ref().unwrap().data, f.data);
        assert_eq!(
            reopened.status().unwrap().current_profile_id.as_deref(),
            Some(f.id.as_str())
        );
        assert!(reopened.prepare(Some(&f.id), false).is_err());
    }
    #[test]
    fn cancel_replacement_and_expiry_never_publish_a_choice() {
        let f = Fixture::new();
        let controller = start(&f);
        let first = controller.prepare(Some(&f.id), false).unwrap();
        controller.cancel(&first.token).unwrap();
        assert!(controller.confirm(&first.token).is_err());
        let old = controller.prepare(Some(&f.id), false).unwrap();
        let fresh = controller.prepare(Some(&f.id), false).unwrap();
        controller.cancel(&old.token).unwrap();
        assert!(controller.confirm(&old.token).is_err());
        controller.proof.lock().unwrap().as_mut().unwrap().created = Instant::now() - TTL;
        assert!(controller.confirm(&fresh.token).is_err());
        assert!(!f.root.join(RECORD).exists());
        assert!(InstanceGuard::acquire(&f.data).is_ok());
    }
    #[test]
    fn legitimate_target_changes_after_review_require_a_new_review() {
        let f = Fixture::new();
        let controller = start(&f);
        let old = controller.prepare(Some(&f.id), false).unwrap();
        {
            let (_, guard) = activate(&f.root.join("recovery-profiles"), &f.id, APP).unwrap();
            let mut database = Database::open(&f.data.join("wallpaper.sqlite3")).unwrap();
            database.save_rating(crate::core::Rating::Explicit).unwrap();
            drop(database);
            drop(guard);
        }
        assert_eq!(
            controller.confirm(&old.token).unwrap_err().code,
            "recovery_selection_changed"
        );
        assert!(!f.root.join(RECORD).exists());
        let fresh = controller.prepare(Some(&f.id), false).unwrap();
        controller.confirm(&fresh.token).unwrap();
        drop(controller);
        assert_eq!(start(&f).routes.as_ref().unwrap().data, f.data);
    }
    #[test]
    fn invalid_selector_keeps_bootstrap_lock_and_original_bytes_then_explicitly_archives_and_repairs()
     {
        let f = Fixture::new();
        fs::write(f.root.join(RECORD), b"corrupt-preserve").unwrap();
        let original = fs::read(f.root.join("wallpaper.sqlite3")).unwrap();
        let controller = start(&f);
        assert!(controller.routes.is_none());
        assert!(controller.startup_error.is_some());
        assert!(InstanceGuard::acquire(&f.root).is_err());
        let status = controller.status().unwrap();
        assert!(status.blocked && !status.next_known);
        let review = controller.prepare(Some(&f.id), false).unwrap();
        assert!(review.preserves_invalid_selection);
        controller.confirm(&review.token).unwrap();
        assert!(controller.routes.is_none());
        assert_eq!(
            fs::read(f.root.join("wallpaper.sqlite3")).unwrap(),
            original
        );
        let archive = fs::read_dir(&f.root)
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("recovery-selection-rejected-")
            })
            .unwrap();
        assert_eq!(fs::read(archive.path()).unwrap(), b"corrupt-preserve");
        drop(controller);
        assert_eq!(start(&f).routes.as_ref().unwrap().data, f.data);
    }
    #[test]
    fn selected_missing_target_can_explicitly_return_to_original_without_creating_a_new_target() {
        let f = Fixture::new();
        fs::write(
            f.root.join(RECORD),
            br#"{"formatVersion":1,"profileId":"recovered-1-1"}"#,
        )
        .unwrap();
        let controller = start(&f);
        assert!(controller.status().unwrap().blocked);
        let review = controller.prepare(None, false).unwrap();
        controller.confirm(&review.token).unwrap();
        assert!(!f.root.join("recovery-profiles/recovered-1-1").exists());
        drop(controller);
        assert_eq!(start(&f).routes.as_ref().unwrap().data, f.root);
    }
    #[test]
    fn pending_discard_is_reviewed_single_use_and_rejects_changed_file() {
        let f = Fixture::new();
        fs::write(f.root.join(PENDING), b"partial").unwrap();
        let controller = start(&f);
        assert!(controller.status().unwrap().pending);
        let old = controller.prepare(None, true).unwrap();
        fs::write(f.root.join(PENDING), b"new-partial").unwrap();
        assert!(controller.confirm(&old.token).is_err());
        assert_eq!(fs::read(f.root.join(PENDING)).unwrap(), b"new-partial");
        let fresh = controller.prepare(None, true).unwrap();
        assert!(fresh.discard_pending);
        controller.confirm(&fresh.token).unwrap();
        assert!(!controller.status().unwrap().pending);
        assert!(!f.root.join(RECORD).exists());
    }
    #[test]
    fn scheduled_switch_can_be_explicitly_cancelled_while_current_data_remains_in_use() {
        let f = Fixture::new();
        let controller = start(&f);
        let next = controller.prepare(Some(&f.id), false).unwrap();
        controller.confirm(&next.token).unwrap();
        let keep = controller.prepare(None, false).unwrap();
        controller.confirm(&keep.token).unwrap();
        assert_eq!(controller.status().unwrap().next_profile_id, None);
        drop(controller);
        f.select();
        let controller = start(&f);
        let next = controller.prepare(None, false).unwrap();
        controller.confirm(&next.token).unwrap();
        let keep = controller.prepare(Some(&f.id), false).unwrap();
        controller.confirm(&keep.token).unwrap();
        assert_eq!(
            controller.status().unwrap().next_profile_id.as_deref(),
            Some(f.id.as_str())
        );
        assert!(InstanceGuard::acquire(&f.data).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn bootstrap_alias_resolves_once_and_shares_original_lock_without_loosening_profile_checks() {
        let f = Fixture::new();
        let alias = f.root.join("root-alias");
        std::os::unix::fs::symlink(&f.root, &alias).unwrap();
        let controller = Controller::start(&alias, APP, f.root.join("cache")).unwrap();
        assert_eq!(controller.bootstrap(), f.root);
        assert!(Controller::start(&f.root, APP, f.root.join("cache")).is_err());
        drop(controller);
        let controller = start(&f);
        assert!(Controller::start(&alias, APP, f.root.join("cache")).is_err());
        drop(controller);
    }
    #[test]
    fn invalid_bootstrap_lock_is_not_misreported_as_another_running_window() {
        let f = Fixture::new();
        fs::create_dir(f.root.join(".instance.lock")).unwrap();
        let error = Controller::start(&f.root, APP, f.root.join("cache"))
            .err()
            .unwrap();
        assert_eq!(error.code, "recovery_selection_file");
        assert!(f.root.join(".instance.lock").is_dir());
    }
    #[test]
    fn review_shows_current_target_summary_after_legitimate_new_data_without_source_writes() {
        let f = Fixture::new();
        let controller = start(&f);
        let first = controller.prepare(Some(&f.id), false).unwrap();
        controller.cancel(&first.token).unwrap();
        let mut database = Database::open(&f.data.join("wallpaper.sqlite3")).unwrap();
        database
            .save_search(crate::core::SearchSpec::new(
                crate::core::Site::Yandere,
                crate::core::Rating::Safe,
                1,
                24,
            ))
            .unwrap();
        drop(database);
        let original = fingerprint(&f.data).unwrap();
        let review = controller.prepare(Some(&f.id), false).unwrap();
        match review.target {
            SelectionTarget::Existing { summary } => {
                assert_eq!(summary.search_history, 1);
                assert_eq!(summary.download_records, 0);
            }
            _ => panic!("current summary missing"),
        }
        assert!(fingerprint(&f.data).unwrap() == original);
        controller.confirm(&review.token).unwrap();
    }
    #[test]
    fn empty_original_target_is_explicit_and_review_never_creates_the_missing_database() {
        let f = Fixture::new();
        f.select();
        let controller = start(&f);
        fs::remove_file(f.root.join("wallpaper.sqlite3")).unwrap();
        let review = controller.prepare(None, false).unwrap();
        assert!(matches!(review.target, SelectionTarget::Empty));
        assert!(!f.root.join("wallpaper.sqlite3").exists());
        controller.confirm(&review.token).unwrap();
        assert!(!f.root.join("wallpaper.sqlite3").exists());
        assert!(f.data.join("wallpaper.sqlite3").exists());
    }
    #[test]
    #[ignore = "专项Release暖文件规模测量，仅项目专属TMPDIR内执行"]
    fn warm_review_scale_probe_preserves_source_and_never_commits_choice() {
        if cfg!(debug_assertions) {
            panic!("optimized Release test binary required");
        }
        let temporary = std::env::temp_dir();
        let runtime = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".tools/runtime")
            .canonicalize()
            .unwrap();
        let folder = temporary.parent().unwrap();
        assert_eq!(folder.parent().unwrap().canonicalize().unwrap(), runtime);
        assert!(
            folder
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("recovery-review-scale-")
        );
        assert_eq!(temporary.file_name().unwrap(), "temp");
        eprintln!("ANIMEWALLPAPER_RECOVERY_REVIEW_SCALE_V1");
        for payload_mib in [1u64, 32, 61] {
            let f = Fixture::new();
            let controller = start(&f);
            let first = controller.prepare(Some(&f.id), false).unwrap();
            controller.cancel(&first.token).unwrap();
            let database = Database::open(&f.data.join("wallpaper.sqlite3")).unwrap();
            database
                .connection
                .execute_batch("CREATE TABLE review_scale_payload(data BLOB NOT NULL);")
                .unwrap();
            database
                .connection
                .execute(
                    "INSERT INTO review_scale_payload VALUES(zeroblob(?1))",
                    [(payload_mib * 1024 * 1024) as i64],
                )
                .unwrap();
            drop(database);
            let database_bytes = fs::metadata(f.data.join("wallpaper.sqlite3"))
                .unwrap()
                .len();
            assert!(database_bytes <= MAX_BYTES);
            let original = fingerprint(&f.data).unwrap();
            let mut elapsed_ms = Vec::new();
            for _ in 0..3 {
                let began = Instant::now();
                let reply = controller.prepare(Some(&f.id), false).unwrap();
                elapsed_ms.push(began.elapsed().as_secs_f64() * 1000.0);
                assert!(matches!(reply.target, SelectionTarget::Existing { .. }));
                controller.cancel(&reply.token).unwrap();
                assert!(fingerprint(&f.data).unwrap() == original);
                assert!(!f.root.join(RECORD).exists());
            }
            let candidate_met = elapsed_ms.iter().all(|elapsed| *elapsed <= 1000.0);
            eprintln!(
                "RECOVERY_REVIEW_SCALE_PROOF {}",
                serde_json::json!({"payloadMiB":payload_mib,"databaseBytes":database_bytes,"elapsedMs":elapsed_ms,"candidateMs":1000,"candidateMet":candidate_met,"sourcePreserved":true,"choiceNotCommitted":true,"payload":"zeroblob","build":"release","files":"warm"})
            );
            if !candidate_met {
                break;
            }
        }
    }
}
