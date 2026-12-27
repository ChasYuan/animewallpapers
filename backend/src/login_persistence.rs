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
    // 取消只能撤销该次登录新保存的凭据，恢复操作沿用的钱包条目由显式退出清理。
    saved_by_generation: Option<u64>,
}
pub struct LoginPersistence {
    state: [Mutex<State>; 2],
    enabled: [PathBuf; 2],
    purpose: String,
    #[cfg(test)]
    wallet_calls: Option<std::sync::atomic::AtomicUsize>,
    #[cfg(test)]
    wallet: Option<std::sync::Arc<TestWallet>>,
}
#[cfg(test)]
#[derive(Default)]
pub(crate) struct TestWallet {
    pub unavailable: std::sync::atomic::AtomicBool,
    value: [std::sync::Mutex<Option<Zeroizing<Vec<u8>>>>; 2],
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
            purpose: "remember-login-v1".into(),
            #[cfg(test)]
            wallet_calls: None,
            #[cfg(test)]
            wallet: None,
        }
    }
    pub fn electron(directory: PathBuf) -> Self {
        use sha2::Digest;
        let identity = crate::platform::files::canonical_path(&directory)
            .unwrap_or_else(|_| directory.clone());
        let scope = format!(
            "electron-api-login-v1-{:x}",
            sha2::Sha256::digest(identity.as_os_str().as_encoded_bytes())
        );
        let persistence = Self {
            enabled: [
                directory.join("electron-api-login-v1.enabled"),
                directory.join("electron-api-login-konachan-v1.enabled"),
            ],
            purpose: scope,
            ..Self::new(directory)
        };
        #[cfg(test)]
        let persistence = Self {
            wallet_calls: Some(std::sync::atomic::AtomicUsize::new(0)),
            ..persistence
        };
        persistence
    }
    #[cfg(test)]
    pub(crate) fn with_wallet(mut self, wallet: std::sync::Arc<TestWallet>) -> Self {
        self.wallet = Some(wallet);
        self
    }
    async fn secret(
        &self,
        site: Site,
        operation: &str,
        value: Option<&[u8]>,
    ) -> Result<Zeroizing<Vec<u8>>, AppError> {
        // 回归即使把清理顺序改错，也只能访问模拟钱包，不能删除开发机真实条目。
        #[cfg(test)]
        if let Some(wallet) = &self.wallet {
            if wallet
                .unavailable
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                return Err(unavailable());
            }
            let mut stored = wallet.value[site.index()].lock().unwrap();
            return match operation {
                "lookup" => Ok(stored.clone().unwrap_or_default()),
                "store" => {
                    *stored = Some(Zeroizing::new(value.unwrap().to_vec()));
                    Ok(Zeroizing::new(Vec::new()))
                }
                "clear" => {
                    *stored = None;
                    Ok(Zeroizing::new(Vec::new()))
                }
                _ => Err(unavailable()),
            };
        }
        #[cfg(test)]
        if let Some(calls) = &self.wallet_calls {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Err(unavailable());
        }
        if self.purpose == "remember-login-v1" {
            platform_secret(site, operation, value).await
        } else {
            crate::platform::credentials::scoped_secret(site, operation, value, &self.purpose).await
        }
    }
    #[cfg(test)]
    fn disable(&self, site: Site) -> Result<(), AppError> {
        disable_path(&self.enabled[site.index()])
    }
    #[cfg(test)]
    fn enable(&self, site: Site, user_id: u64) -> std::io::Result<()> {
        enable_path(&self.enabled[site.index()], user_id)
    }
    async fn disable_async(&self, site: Site) -> Result<(), AppError> {
        let path = self.enabled[site.index()].clone();
        tokio::task::spawn_blocking(move || disable_path(&path))
            .await
            .map_err(|_| AppError::new("storage", "无法关闭自动登录，请检查数据目录权限"))?
    }
    async fn enable_async(&self, site: Site, user_id: u64) -> std::io::Result<()> {
        let path = self.enabled[site.index()].clone();
        tokio::task::spawn_blocking(move || enable_path(&path, user_id))
            .await
            .map_err(|_| std::io::Error::other("enable_task_failed"))?
    }
    #[cfg(test)]
    fn remembered_user(&self, site: Site) -> Option<u64> {
        remembered_user_path(&self.enabled[site.index()])
    }
    pub(crate) async fn remembered_user_async(&self, site: Site) -> Option<u64> {
        let path = self.enabled[site.index()].clone();
        tokio::task::spawn_blocking(move || remembered_user_path(&path))
            .await
            .ok()
            .flatten()
    }
    pub async fn notice(&self, site: Site) -> String {
        self.state[site.index()].lock().await.notice.clone()
    }

    pub async fn connect_after_cleanup<F>(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        input: CheckInput,
        options: (u64, bool),
        cleanup: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: std::future::Future<Output = Result<(), AppError>>,
    {
        input.validate()?;
        let site = input.site();
        if options.0 > 1 && options.0 <= 9_007_199_254_740_991 {
            // 与 Konachan 路径保持一致：不等钱包锁先使旧自动恢复失效，避免手动登录被卡住。
            reader.cancel(checks, site, options.0 - 1).await?;
            checks
                .wait_idle(site, std::time::Duration::from_millis(100))
                .await;
        }
        self.connect_via(reader, input, options, |input| {
            reader.login_after_cleanup(checks, input, options.0, None, async {
                self.disable_async(site).await?;
                cleanup.await
            })
        })
        .await
    }
    pub(crate) async fn connect_session<F, R>(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        input: CheckInput,
        options: (u64, bool),
        login: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: FnOnce(CheckInput) -> R,
        R: std::future::Future<Output = Result<crate::providers::identity::CheckReport, AppError>>,
    {
        input.session_credentials()?;
        if options.0 > 1 && options.0 <= 9_007_199_254_740_991 {
            // 不等钱包锁：先使旧自动恢复失效，避免切换期间迟到认证发布旧账号。
            reader.cancel(checks, Site::Konachan, options.0 - 1).await?;
            checks
                .wait_idle(Site::Konachan, std::time::Duration::from_millis(100))
                .await;
        }
        self.connect_via(reader, input, options, |input| {
            reader.login_session(checks, options.0, async {
                // 许可先由AccountReader撤销，再关闭旧恢复资格，最后开始受限认证。
                self.disable_async(Site::Konachan).await?;
                login(input).await
            })
        })
        .await
    }
    async fn connect_via<F, R>(
        &self,
        reader: &AccountReader,
        input: CheckInput,
        options: (u64, bool),
        login: F,
    ) -> Result<ReadStatus, AppError>
    where
        F: FnOnce(CheckInput) -> R,
        R: std::future::Future<Output = Result<ReadStatus, AppError>>,
    {
        let (generation, remember) = options;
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
        let saved = remember.then(|| input.saved_secret(1)).transpose()?;
        let had_saved = self.remembered_user_async(site).await.is_some();
        let result = match login(input).await {
            Ok(status) => status,
            Err(error) => {
                // login 回调已删除 .enabled 标记；若之前保存过凭据，失败或取消时同步清除孤立钱包条目。
                if had_saved {
                    let _ = self.secret(site, "clear", None).await;
                }
                return Err(error);
            }
        };
        // 钱包锁定不能吃掉API认证的超时预算；不记住且无旧标记时完全不访问钱包。
        let cleared = if remember || had_saved {
            self.secret(site, "clear", None).await.is_ok()
        } else {
            true
        };
        state.notice.clear();
        if let (Some(saved), Some(identity)) = (saved, &result.identity) {
            if reader.status(site).await?.session_generation != Some(generation) {
                return Err(AppError::cancelled());
            }
            let (_, copy) = CheckInput::from_saved(&saved, site)?;
            let value = copy.saved_secret(identity.remote_user_id)?;
            if !cleared
                || self.secret(site, "store", Some(&value)).await.is_err()
                || self
                    .enable_async(site, identity.remote_user_id)
                    .await
                    .is_err()
            {
                // 钱包或标记持久化失败均不可在下次启动恢复半完成的记住操作。
                let _ = self.disable_async(site).await;
                state.notice = unavailable().message.into();
            } else {
                state.saved_by_generation = Some(generation);
            }
            // 账号可能在钱包等待期间被取消；迟到保存不得重新开启恢复。
            let current = reader.status(site).await?;
            if current.session_generation != Some(generation) {
                self.disable_async(site).await?;
                let _ = self.secret(site, "clear", None).await;
                return Err(AppError::cancelled());
            }
        }
        Ok(result)
    }
    pub async fn restore(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        site: Site,
        retry: Option<u64>,
    ) -> Result<(), AppError> {
        if site != Site::Yandere {
            return Err(AppError::contract());
        }
        if let Some(generation) = retry.filter(|value| *value > 1 && *value < 9_007_199_254_740_991)
        {
            reader.cancel(checks, site, generation - 1).await?;
            checks
                .wait_idle(site, std::time::Duration::from_millis(100))
                .await;
        }
        self.restore_via(
            reader,
            checks,
            site,
            retry,
            |input, generation, expected| {
                reader.login_expected(checks, input, generation, Some(expected))
            },
        )
        .await
    }
    pub(crate) async fn restore_session<F, R>(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        generation: Option<u64>,
        login: F,
    ) -> Result<(), AppError>
    where
        F: FnOnce(CheckInput) -> R,
        R: std::future::Future<Output = Result<crate::providers::identity::CheckReport, AppError>>,
    {
        if let Some(generation) =
            generation.filter(|value| *value > 1 && *value < 9_007_199_254_740_991)
        {
            reader
                .cancel(checks, Site::Konachan, generation - 1)
                .await?;
            checks
                .wait_idle(Site::Konachan, std::time::Duration::from_millis(100))
                .await;
        }
        self.restore_via(
            reader,
            checks,
            Site::Konachan,
            generation,
            |input, generation, expected| {
                reader.login_session_expected(checks, generation, Some(expected), login(input))
            },
        )
        .await
    }
    #[cfg(test)]
    pub(crate) fn remembered(&self, site: Site) -> bool {
        self.remembered_user(site).is_some()
    }
    async fn restore_via<F, R>(
        &self,
        reader: &AccountReader,
        checks: &IdentityChecks,
        site: Site,
        retry: Option<u64>,
        login: F,
    ) -> Result<(), AppError>
    where
        F: FnOnce(CheckInput, u64, u64) -> R,
        R: std::future::Future<Output = Result<ReadStatus, AppError>>,
    {
        if !crate::sites::capabilities(site).account_read {
            return Err(AppError::contract());
        }
        let mut state = self.state[site.index()].lock().await;
        if retry.is_none() && state.attempted {
            return Ok(());
        }
        let generation = retry.unwrap_or(1);
        if generation == 0
            || generation >= 9_007_199_254_740_991
            || generation <= state.login_generation
        {
            return Err(AppError::cancelled());
        }
        state.attempted = true;
        let Some(expected_user) = self.remembered_user_async(site).await else {
            return if retry.is_none() {
                Ok(())
            } else {
                Err(AppError::new(
                    "login_not_saved",
                    "没有已保存的登录，请输入账号密码",
                ))
            };
        };
        state.login_generation = generation;
        // 释放站点状态锁后再访问系统钱包，避免 KWallet 解锁弹窗阻塞用户手动登录或退出长达 30s。
        drop(state);
        let value = match self.secret(site, "lookup", None).await {
            Ok(value) => value,
            Err(_) => {
                let mut state = self.state[site.index()].lock().await;
                if state.login_generation != generation {
                    return Err(AppError::cancelled());
                }
                state.notice = unavailable().message.into();
                return Err(unavailable());
            }
        };
        {
            let mut state = self.state[site.index()].lock().await;
            if state.login_generation != generation {
                return Err(AppError::cancelled());
            }
            if value.is_empty() {
                let _ = self.disable_async(site).await;
                state.notice = "保存的登录已不存在，请重新登录".into();
                return Err(AppError::new(
                    "login_not_saved",
                    "保存的登录已不存在，请重新登录",
                ));
            }
        }
        let Ok((expected, input)) = CheckInput::from_saved(&value, site) else {
            let state = self.state[site.index()].lock().await;
            if state.login_generation != generation {
                return Err(AppError::cancelled());
            }
            let _ = self.disable_async(site).await;
            let _ = self.secret(site, "clear", None).await;
            return Err(AppError::contract());
        };
        if expected_user != expected {
            let state = self.state[site.index()].lock().await;
            if state.login_generation != generation {
                return Err(AppError::cancelled());
            }
            let _ = self.disable_async(site).await;
            let _ = self.secret(site, "clear", None).await;
            return Err(AppError::new(
                "identity_mismatch",
                "保存的账号身份不一致，请重新登录",
            ));
        }
        let result = login(input, generation, expected).await;
        let mut state = self.state[site.index()].lock().await;
        if state.login_generation != generation {
            return Err(AppError::cancelled());
        }
        match result {
            Ok(status)
                if status
                    .identity
                    .as_ref()
                    .is_some_and(|id| id.remote_user_id == expected) =>
            {
                state.notice.clear();
                Ok(())
            }
            result => {
                if reader.logout(checks, site, generation + 1).await.is_ok() {
                    state.login_generation = generation + 1;
                }
                if result.is_ok()
                    || result.as_ref().is_err_and(|e| {
                        e.code == "credentials_rejected" || e.code == "identity_mismatch"
                    })
                {
                    let _ = self.disable_async(site).await;
                    let _ = self.secret(site, "clear", None).await;
                }
                state.notice = "自动登录未完成，请检查网络或重新登录；本地收藏与镜像已保留".into();
                result.map(|_| ()).and(Err(AppError::new(
                    "identity_mismatch",
                    "保存的账号身份不一致，请重新登录",
                )))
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
        let remembered = self.remembered_user_async(site).await.is_some();
        self.disable_async(site).await?;
        let cleared = if remembered {
            self.secret(site, "clear", None).await
        } else {
            Ok(Zeroizing::new(Vec::new()))
        };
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
        let mut state = self.state[site.index()].lock().await;
        if state.login_generation == generation && state.saved_by_generation == Some(generation) {
            self.disable_async(site).await?;
            let _ = self.secret(site, "clear", None).await;
            state.saved_by_generation = None;
        }
        Ok(())
    }
}

fn disable_path(path: &std::path::Path) -> Result<(), AppError> {
    match std::fs::remove_file(path) {
        Ok(()) => {
            crate::platform::files::sync_directory(path.parent().ok_or_else(AppError::contract)?)
                .map_err(|_| AppError::new("storage", "无法持久关闭自动登录，请检查数据目录权限"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(AppError::new(
            "storage",
            "无法关闭自动登录，请检查数据目录权限",
        )),
    }
}

fn enable_path(path: &std::path::Path, user_id: u64) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // 不跟随被替换的标记链接，也不覆盖任何既有文件。
    let mut file = options.open(path)?;
    file.write_all(user_id.to_string().as_bytes())?;
    file.sync_all()?;
    drop(file);
    crate::platform::files::sync_directory(
        path.parent()
            .ok_or_else(|| std::io::Error::other("missing_login_directory"))?,
    )
}

fn remembered_user_path(path: &std::path::Path) -> Option<u64> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > 16 {
        return None;
    }
    let mut value = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(17)
        .read_to_string(&mut value)
        .ok()?;
    value
        .parse::<u64>()
        .ok()
        .filter(|id| (1..=9_007_199_254_740_991).contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn session_input() -> CheckInput {
        serde_json::from_value(serde_json::json!({
            "site":"konachan","username":"synthetic","password":"synthetic-test-only"
        }))
        .unwrap()
    }
    fn session_identity(id: u64) -> crate::providers::identity::CheckReport {
        crate::providers::identity::CheckReport {
            site: Site::Konachan,
            remote_user_id: id,
            username: "synthetic".into(),
            application_login: true,
        }
    }
    fn reader(storage: &crate::storage::Storage) -> AccountReader {
        AccountReader::new(storage.clone())
    }
    #[tokio::test]
    async fn session_wallet_restart_challenge_retry_mismatch_and_site_isolation() {
        let directory = Directory::new();
        let storage = crate::storage::Storage::start(directory.0.clone()).unwrap();
        let wallet = std::sync::Arc::new(TestWallet::default());
        let persistence =
            LoginPersistence::electron(directory.0.clone()).with_wallet(wallet.clone());
        let accounts = reader(&storage);
        let checks = IdentityChecks::new().unwrap();
        persistence
            .connect_session(&accounts, &checks, session_input(), (10, true), |_| async {
                Ok(session_identity(7))
            })
            .await
            .unwrap();
        assert!(persistence.remembered(Site::Konachan));
        persistence.enable(Site::Yandere, 42).unwrap();
        assert!(
            session_input().validate().is_err(),
            "K不能走Rust普通HTTP认证"
        );
        let restarted = reader(&storage);
        let checks = IdentityChecks::new().unwrap();
        let restored = LoginPersistence::electron(directory.0.clone()).with_wallet(wallet.clone());
        restored
            .restore_session(&restarted, &checks, None, |_| async {
                Err(AppError::new("challenge", "synthetic"))
            })
            .await
            .unwrap_err();
        assert!(restored.remembered(Site::Konachan));
        assert!(
            restarted
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        // 普通状态刷新不再次认证；用户完成验证后才显式重试。
        restored
            .restore_session(&restarted, &checks, None, |_| async {
                panic!("不能自动重试")
            })
            .await
            .unwrap();
        restored
            .restore_session(&restarted, &checks, Some(20), |_| async {
                Ok(session_identity(7))
            })
            .await
            .unwrap();
        assert_eq!(
            restarted
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .unwrap()
                .remote_user_id,
            7
        );
        restored
            .cancel(&restarted, &checks, Site::Konachan, 20)
            .await
            .unwrap();
        assert!(restored.remembered(Site::Konachan));
        assert!(
            restarted
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        let again = reader(&storage);
        let checks = IdentityChecks::new().unwrap();
        let restored = LoginPersistence::electron(directory.0.clone()).with_wallet(wallet);
        let error = restored
            .restore_session(&again, &checks, None, |_| async { Ok(session_identity(8)) })
            .await
            .unwrap_err();
        assert_eq!(error.code, "identity_mismatch");
        assert!(
            again
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        assert!(!restored.remembered(Site::Konachan));
        assert!(restored.remembered(Site::Yandere));
    }
    #[tokio::test]
    async fn switching_session_cancels_saved_restore_before_waiting_for_its_wallet_lock() {
        let directory = Directory::new();
        let storage = crate::storage::Storage::start(directory.0.clone()).unwrap();
        let wallet = std::sync::Arc::new(TestWallet::default());
        let persistence =
            LoginPersistence::electron(directory.0.clone()).with_wallet(wallet.clone());
        let accounts = reader(&storage);
        let checks = IdentityChecks::new().unwrap();
        persistence
            .connect_session(&accounts, &checks, session_input(), (10, true), |_| async {
                Ok(session_identity(7))
            })
            .await
            .unwrap();
        let restored = LoginPersistence::electron(directory.0.clone()).with_wallet(wallet);
        let accounts = reader(&storage);
        let checks = IdentityChecks::new().unwrap();
        let (entered, started) = tokio::sync::oneshot::channel();
        let old = restored.restore_session(&accounts, &checks, None, |_| async {
            let _ = entered.send(());
            std::future::pending().await
        });
        let new = async {
            started.await.unwrap();
            restored
                .connect_session(
                    &accounts,
                    &checks,
                    session_input(),
                    (20, false),
                    |_| async { Ok(session_identity(8)) },
                )
                .await
        };
        let (old, new) =
            tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(old, new) })
                .await
                .unwrap();
        assert_eq!(old.unwrap_err().code, "cancelled");
        assert_eq!(new.unwrap().identity.unwrap().remote_user_id, 8);
        assert!(!restored.remembered(Site::Konachan));
    }
    #[tokio::test]
    async fn session_wallet_unavailable_keeps_memory_and_logout_disables_before_wallet_error() {
        use std::sync::atomic::Ordering;
        let directory = Directory::new();
        let storage = crate::storage::Storage::start(directory.0.clone()).unwrap();
        let wallet = std::sync::Arc::new(TestWallet::default());
        let persistence =
            LoginPersistence::electron(directory.0.clone()).with_wallet(wallet.clone());
        let accounts = reader(&storage);
        let checks = IdentityChecks::new().unwrap();
        wallet.unavailable.store(true, Ordering::Relaxed);
        let status = persistence
            .connect_session(&accounts, &checks, session_input(), (10, true), |_| async {
                Ok(session_identity(7))
            })
            .await
            .unwrap();
        assert!(status.identity.is_some());
        assert!(!persistence.remembered(Site::Konachan));
        assert!(!persistence.notice(Site::Konachan).await.is_empty());
        wallet.unavailable.store(false, Ordering::Relaxed);
        persistence
            .connect_session(&accounts, &checks, session_input(), (20, true), |_| async {
                Ok(session_identity(7))
            })
            .await
            .unwrap();
        wallet.unavailable.store(true, Ordering::Relaxed);
        assert_eq!(
            persistence
                .disconnect(&accounts, &checks, Site::Konachan, 30)
                .await
                .unwrap_err()
                .code,
            "secure_storage_unavailable"
        );
        assert!(!persistence.remembered(Site::Konachan));
        assert!(
            accounts
                .status(Site::Konachan)
                .await
                .unwrap()
                .identity
                .is_none()
        );
        let restored = LoginPersistence::electron(directory.0.clone()).with_wallet(wallet);
        restored
            .restore_session(&reader(&storage), &checks, None, |_| async {
                panic!("退出后不能认证")
            })
            .await
            .unwrap();
    }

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
        assert!(
            persistence
                .restore(&reader, &checks, Site::Konachan, None)
                .await
                .is_err()
        );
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
