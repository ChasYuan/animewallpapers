//! 凭据只经管道交给系统 Secret Service，不落入文件、数据库、参数或日志。
use crate::{
    core::{AppError, Site},
    providers::{
        account_read::{AccountReader, ReadStatus},
        identity::{CheckInput, IdentityChecks},
    },
};
use std::{
    io::{Read, Write},
    path::PathBuf,
};
use tokio::sync::Mutex;
use zeroize::Zeroizing;

#[derive(Default)]
struct State {
    attempted: bool,
    notice: String,
    login_generation: u64,
}
pub struct LoginPersistence {
    state: [Mutex<State>; 2],
    enabled: [PathBuf; 2],
    #[cfg(test)]
    wallet_calls: Option<std::sync::atomic::AtomicUsize>,
}
use crate::platform::credentials::{secret as platform_secret, unavailable};

impl LoginPersistence {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            state: Site::ALL.map(|_| Mutex::new(State::default())),
            enabled: [
                directory.join("remember-login.enabled"),
                directory.join("remember-login-konachan.enabled"),
            ],
            #[cfg(test)]
            wallet_calls: None,
        }
    }
    async fn secret(
        &self,
        site: Site,
        operation: &str,
        value: Option<&[u8]>,
    ) -> Result<Zeroizing<Vec<u8>>, AppError> {
        // 回归即使把清理顺序改错，也只能访问模拟钱包，不能删除开发机真实条目。
        #[cfg(test)]
        if let Some(calls) = &self.wallet_calls {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Err(unavailable());
        }
        platform_secret(site, operation, value).await
    }
    fn disable(&self, site: Site) -> Result<(), AppError> {
        match std::fs::remove_file(&self.enabled[site.index()]) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(AppError::new(
                "storage",
                "无法关闭自动登录，请检查数据目录权限",
            )),
        }
    }
    fn enable(&self, site: Site, user_id: u64) -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // 不跟随被替换的标记链接，也不覆盖任何既有文件。
        let mut file = options.open(&self.enabled[site.index()])?;
        file.write_all(user_id.to_string().as_bytes())
    }
    fn remembered_user(&self, site: Site) -> Option<u64> {
        let metadata = std::fs::symlink_metadata(&self.enabled[site.index()]).ok()?;
        if !metadata.is_file() || metadata.len() > 16 {
            return None;
        }
        let mut value = String::new();
        std::fs::File::open(&self.enabled[site.index()])
            .ok()?
            .take(17)
            .read_to_string(&mut value)
            .ok()?;
        value
            .parse::<u64>()
            .ok()
            .filter(|id| (1..=9_007_199_254_740_991).contains(id))
    }
    pub async fn notice(&self, site: Site) -> String {
        self.state[site.index()].lock().await.notice.clone()
    }
    pub async fn connect(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        input: CheckInput,
        generation: u64,
        remember: bool,
    ) -> Result<ReadStatus, AppError> {
        input.validate()?;
        let site = input.site();
        let mut state = self.state[site.index()].lock().await;
        if generation == 0
            || generation > 9_007_199_254_740_991
            || generation <= state.login_generation
        {
            return Err(AppError::cancelled());
        }
        state.login_generation = generation;
        state.attempted = true;
        // 先撤销上次保存，失败不能留下会被下次重启自动登录的旧账号。
        self.disable(site)?;
        let cleared = self.secret(site, "clear", None).await.is_ok();
        let saved = remember.then(|| input.saved_secret(1)).transpose()?;
        let result = reader.login(checks, input, generation).await?;
        state.notice.clear();
        if let (Some(saved), Some(identity)) = (saved, &result.identity) {
            let (_, copy) = CheckInput::from_saved(&saved, site)?;
            let value = copy.saved_secret(identity.remote_user_id)?;
            if !cleared
                || self.secret(site, "store", Some(&value)).await.is_err()
                || self.enable(site, identity.remote_user_id).is_err()
            {
                state.notice = unavailable().message.into();
            }
        }
        Ok(result)
    }
    pub async fn restore(&self, reader: &AccountReader, checks: &IdentityChecks, site: Site) {
        if !crate::sites::capabilities(site).account_read {
            return;
        }
        let mut state = self.state[site.index()].lock().await;
        if state.attempted {
            return;
        }
        state.attempted = true;
        state.login_generation = 1;
        let Some(expected_user) = self.remembered_user(site) else {
            return;
        };
        let value = match self.secret(site, "lookup", None).await {
            Ok(value) => value,
            Err(_) => {
                state.notice = unavailable().message.into();
                return;
            }
        };
        if value.is_empty() {
            let _ = self.disable(site);
            state.notice = "保存的登录已不存在，请重新登录".into();
            return;
        }
        let Ok((expected, input)) = CheckInput::from_saved(&value, site) else {
            let _ = self.disable(site);
            let _ = self.secret(site, "clear", None).await;
            return;
        };
        if expected_user != expected {
            let _ = self.disable(site);
            return;
        }
        match reader
            .login_expected(checks, input, 1, Some(expected))
            .await
        {
            Ok(status)
                if status
                    .identity
                    .as_ref()
                    .is_some_and(|id| id.remote_user_id == expected) =>
            {
                state.notice.clear()
            }
            result => {
                let _ = reader.logout(checks, site, 2).await;
                if result.is_ok()
                    || result.as_ref().is_err_and(|e| {
                        e.code == "credentials_rejected" || e.code == "identity_mismatch"
                    })
                {
                    let _ = self.disable(site);
                    let _ = self.secret(site, "clear", None).await;
                }
                state.notice = "自动登录未完成，请检查网络或重新登录；本地收藏与镜像已保留".into();
            }
        }
    }
    pub async fn disconnect(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        site: Site,
        generation: u64,
    ) -> Result<(), AppError> {
        // 先校验代次并撤销账号许可；钱包锁定、标记删除失败或正在登录都不能延迟退出。
        // 迟到的退出不能先删掉新账号的标记或钱包条目。
        reader.logout(checks, site, generation).await?;
        let mut state = self.state[site.index()].lock().await;
        if generation <= state.login_generation {
            return Err(AppError::cancelled());
        }
        state.login_generation = generation;
        state.attempted = true;
        self.disable(site)?;
        let cleared = self.secret(site, "clear", None).await;
        state.notice.clear();
        cleared.map(|_| ())
    }
    pub async fn cancel(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        site: Site,
        generation: u64,
    ) -> Result<(), AppError> {
        // 先取消网络与账号许可，再等待安全存储收尾；迟到取消不能清除新账号。
        reader.cancel(checks, site, generation).await?;
        let state = self.state[site.index()].lock().await;
        if state.login_generation == generation {
            self.disable(site)?;
            let _ = self.secret(site, "clear", None).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn unsupported_restore_never_accesses_wallet_and_site_markers_are_independent() {
        let directory = Directory::new();
        let persistence = isolated(directory.0.clone());
        persistence.enable(Site::Yandere, 42).unwrap();
        persistence.enable(Site::Konachan, 7).unwrap();
        persistence.disable(Site::Konachan).unwrap();
        assert_eq!(persistence.remembered_user(Site::Yandere), Some(42));
        let first = persistence.state[Site::Yandere.index()].lock().await;
        let reader =
            AccountReader::new(crate::storage::Storage::start(directory.0.clone()).unwrap());
        let checks = IdentityChecks::new().unwrap();
        persistence.restore(&reader, &checks, Site::Konachan).await;
        assert!(!first.attempted);
        assert_eq!(
            persistence
                .wallet_calls
                .as_ref()
                .unwrap()
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
    }

    #[test]
    fn saved_credentials_are_versioned_scoped_and_legacy_is_yandere_only() {
        let old = br#"[42,"sample_user","synthetic-test-only"]"#;
        let (_, input) = CheckInput::from_saved(old, Site::Yandere).unwrap();
        assert!(CheckInput::from_saved(old, Site::Konachan).is_err());
        let current = input.saved_secret(42).unwrap();
        assert_eq!(
            CheckInput::from_saved(&current, Site::Yandere).unwrap().0,
            42
        );
        assert!(CheckInput::from_saved(&current, Site::Konachan).is_err());
        assert!(
            CheckInput::from_saved(
                br#"[9,"yandere",42,"sample_user","synthetic-test-only"]"#,
                Site::Yandere
            )
            .is_err()
        );
    }
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "animewallpaper-login-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn isolated(directory: PathBuf) -> LoginPersistence {
        let mut persistence = LoginPersistence::new(directory);
        persistence.wallet_calls = Some(std::sync::atomic::AtomicUsize::new(0));
        persistence
    }
    #[tokio::test]
    async fn stale_or_invalid_logout_preserves_remembered_account() {
        let directory = Directory::new();
        let reader =
            AccountReader::new(crate::storage::Storage::start(directory.0.clone()).unwrap());
        let checks = IdentityChecks::new().unwrap();
        let persistence = isolated(directory.0.clone());
        persistence.enable(Site::Yandere, 42).unwrap();
        reader.logout(&checks, Site::Yandere, 10).await.unwrap();
        for generation in [0, 9, 10, 9_007_199_254_740_992] {
            assert_eq!(
                persistence
                    .disconnect(&reader, &checks, Site::Yandere, generation)
                    .await
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            assert_eq!(
                std::fs::read(&persistence.enabled[Site::Yandere.index()]).unwrap(),
                b"42"
            );
        }
        assert_eq!(
            persistence
                .wallet_calls
                .as_ref()
                .unwrap()
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
    }

    #[tokio::test]
    async fn logout_revokes_reader_even_when_disabling_remember_fails() {
        let directory = Directory::new();
        let reader =
            AccountReader::new(crate::storage::Storage::start(directory.0.clone()).unwrap());
        let checks = IdentityChecks::new().unwrap();
        let persistence = isolated(directory.0.clone());
        std::fs::create_dir(&persistence.enabled[Site::Yandere.index()]).unwrap();
        // 模拟另一个登录仍持有持久化锁（例如正在等待钱包）。
        let wallet = persistence.state[Site::Yandere.index()].lock().await;
        let (disconnect, ()) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(biased;
                persistence.disconnect(&reader, &checks, Site::Yandere, 10),
                async {
                    assert_eq!(reader.logout(&checks, Site::Yandere, 10).await.unwrap_err().code, "cancelled");
                    drop(wallet);
                }
            )
        }).await.unwrap();
        assert_eq!(disconnect.unwrap_err().code, "storage");
        assert_eq!(
            persistence
                .wallet_calls
                .as_ref()
                .unwrap()
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        // 退出已推进账号代次；同代次请求不能再被接受，不曾调用真实钱包。
        assert_eq!(
            reader
                .logout(&checks, Site::Yandere, 10)
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
    }

    #[cfg(unix)]
    #[test]
    fn enabling_remember_never_follows_links_or_overwrites_existing_files() {
        let directory = Directory::new();
        let persistence = isolated(directory.0.clone());
        let target = directory.0.join("keep");
        std::fs::write(&target, b"keep").unwrap();
        std::os::unix::fs::symlink(&target, &persistence.enabled[Site::Yandere.index()]).unwrap();
        assert!(persistence.enable(Site::Yandere, 42).is_err());
        assert_eq!(persistence.remembered_user(Site::Yandere), None);
        assert_eq!(std::fs::read(&target).unwrap(), b"keep");
        persistence.disable(Site::Yandere).unwrap();
        persistence.enable(Site::Yandere, 42).unwrap();
        assert_eq!(persistence.remembered_user(Site::Yandere), Some(42));
        assert!(persistence.enable(Site::Yandere, 99).is_err());
        assert_eq!(
            std::fs::read(&persistence.enabled[Site::Yandere.index()]).unwrap(),
            b"42"
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&persistence.enabled[Site::Yandere.index()])
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    #[test]
    fn invalid_or_oversized_marker_never_enables_restore() {
        let directory = Directory::new();
        let persistence = isolated(directory.0.clone());
        for value in [
            "0",
            "-1",
            "9007199254740992",
            "42\n",
            "x",
            "99999999999999999",
        ] {
            std::fs::write(&persistence.enabled[Site::Yandere.index()], value).unwrap();
            assert_eq!(persistence.remembered_user(Site::Yandere), None);
        }
        std::fs::File::create(&persistence.enabled[Site::Yandere.index()])
            .unwrap()
            .set_len(128 * 1024 * 1024)
            .unwrap();
        assert_eq!(persistence.remembered_user(Site::Yandere), None);
    }
    #[test]
    fn saved_input_validates_identity_and_redacts_debug() {
        let bytes = br#"[42,"sample_user","synthetic-test-only"]"#;
        let (id, input) = CheckInput::from_saved(bytes, Site::Yandere).unwrap();
        assert_eq!(id, 42);
        assert!(!format!("{input:?}").contains("synthetic"));
        assert_eq!(
            CheckInput::from_saved(&input.saved_secret(id).unwrap(), Site::Yandere)
                .unwrap()
                .0,
            id
        );
        assert!(
            CheckInput::from_saved(br#"[0,"sample_user","synthetic-test-only"]"#, Site::Yandere)
                .is_err()
        );
        assert!(CheckInput::from_saved(br#"[42,"sample_user",""]"#, Site::Yandere).is_err());
    }
    #[test]
    fn disabling_remember_never_requires_an_unlocked_wallet() {
        let root =
            std::env::temp_dir().join(format!("animewallpaper-login-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let persistence = isolated(root.clone());
        std::fs::write(&persistence.enabled[Site::Yandere.index()], b"42").unwrap();
        persistence.disable(Site::Yandere).unwrap();
        persistence.disable(Site::Yandere).unwrap();
        assert!(!persistence.enabled[Site::Yandere.index()].exists());
        std::fs::remove_dir(root).unwrap();
    }
}
