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
    process::{Command, Stdio},
    time::{Duration, Instant},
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
    state: Mutex<State>,
    enabled: PathBuf,
}
fn unavailable() -> AppError {
    AppError::new(
        "secure_storage_unavailable",
        "系统安全存储不可用，本次仅保留内存登录；请解锁桌面钱包后重新登录",
    )
}
fn helper() -> PathBuf {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|p| p.join("secret-tool")));
    bundled
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("/usr/bin/secret-tool"))
}
async fn secret(operation: &str, value: Option<&[u8]>) -> Result<Zeroizing<Vec<u8>>, AppError> {
    let operation = operation.to_owned();
    let value = value.map(|bytes| Zeroizing::new(bytes.to_vec()));
    tokio::task::spawn_blocking(move || {
        let mut command = Command::new(helper());
        command.arg(&operation);
        if operation == "store" {
            command.arg("--label=animewallpapers · yande.re");
        }
        command
            .args([
                "application",
                "io.github.ChasYuan.animewallpaper",
                "site",
                "yandere",
                "purpose",
                "remember-login-v1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|_| unavailable())?;
        let run = (|| {
            let mut stdin = child.stdin.take().ok_or_else(unavailable)?;
            if let Some(value) = value {
                stdin.write_all(&value).map_err(|_| unavailable())?;
            }
            drop(stdin);
            let started = Instant::now();
            let status = loop {
                if let Some(status) = child.try_wait().map_err(|_| unavailable())? {
                    break status;
                }
                if started.elapsed() >= Duration::from_secs(30) {
                    return Err(unavailable());
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            let mut output = Zeroizing::new(Vec::new());
            child
                .stdout
                .take()
                .ok_or_else(unavailable)?
                .take(8193)
                .read_to_end(&mut output)
                .map_err(|_| unavailable())?;
            if output.len() > 8192
                || (!status.success() && !(operation == "lookup" && output.is_empty()))
            {
                return Err(unavailable());
            }
            Ok(output)
        })();
        if run.is_err() {
            let _ = child.kill();
        }
        let _ = child.wait();
        run
    })
    .await
    .map_err(|_| unavailable())?
}

impl LoginPersistence {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            state: Mutex::new(State::default()),
            enabled: directory.join("remember-login.enabled"),
        }
    }
    fn disable(&self) -> Result<(), AppError> {
        match std::fs::remove_file(&self.enabled) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(AppError::new(
                "storage",
                "无法关闭自动登录，请检查数据目录权限",
            )),
        }
    }
    pub async fn notice(&self) -> String {
        self.state.lock().await.notice.clone()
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
        let mut state = self.state.lock().await;
        if generation == 0 || generation <= state.login_generation {
            return Err(AppError::cancelled());
        }
        state.login_generation = generation;
        state.attempted = true;
        // 先撤销上次保存，失败不能留下会被下次重启自动登录的旧账号。
        self.disable()?;
        let cleared = secret("clear", None).await.is_ok();
        let saved = input.saved_secret(1)?;
        let result = reader.login(checks, input, generation).await?;
        state.notice.clear();
        if remember && let Some(identity) = &result.identity {
            let (_, copy) = CheckInput::from_saved(&saved)?;
            let value = copy.saved_secret(identity.remote_user_id)?;
            if !cleared
                || secret("store", Some(&value)).await.is_err()
                || std::fs::write(&self.enabled, identity.remote_user_id.to_string()).is_err()
            {
                state.notice = unavailable().message.into();
            }
        }
        Ok(result)
    }
    pub async fn restore(&self, reader: &AccountReader, checks: &IdentityChecks) {
        let mut state = self.state.lock().await;
        if state.attempted {
            return;
        }
        state.attempted = true;
        state.login_generation = 1;
        if !self.enabled.is_file() {
            return;
        }
        let value = match secret("lookup", None).await {
            Ok(value) => value,
            Err(_) => {
                state.notice = unavailable().message.into();
                return;
            }
        };
        if value.is_empty() {
            let _ = self.disable();
            state.notice = "保存的登录已不存在，请重新登录".into();
            return;
        }
        let Ok((expected, input)) = CheckInput::from_saved(&value) else {
            let _ = self.disable();
            let _ = secret("clear", None).await;
            return;
        };
        if std::fs::read_to_string(&self.enabled)
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            != Some(expected)
        {
            let _ = self.disable();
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
                let _ = reader.logout(checks, Site::Yandere, 2).await;
                if result.is_ok()
                    || result.as_ref().is_err_and(|e| {
                        e.code == "credentials_rejected" || e.code == "identity_mismatch"
                    })
                {
                    let _ = self.disable();
                    let _ = secret("clear", None).await;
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
        let mut state = self.state.lock().await;
        state.attempted = true;
        self.disable()?;
        let cleared = secret("clear", None).await;
        reader.logout(checks, site, generation).await?;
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
        let state = self.state.lock().await;
        if state.login_generation == generation {
            self.disable()?;
            let _ = secret("clear", None).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_input_validates_identity_and_redacts_debug() {
        let bytes = br#"[42,"sample_user","synthetic-test-only"]"#;
        let (id, input) = CheckInput::from_saved(bytes).unwrap();
        assert_eq!(id, 42);
        assert!(!format!("{input:?}").contains("synthetic"));
        assert_eq!(&*input.saved_secret(id).unwrap(), bytes);
        assert!(CheckInput::from_saved(br#"[0,"sample_user","synthetic-test-only"]"#).is_err());
        assert!(CheckInput::from_saved(br#"[42,"sample_user",""]"#).is_err());
    }
    #[test]
    fn disabling_remember_never_requires_an_unlocked_wallet() {
        let root =
            std::env::temp_dir().join(format!("animewallpaper-login-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let persistence = LoginPersistence::new(root.clone());
        std::fs::write(&persistence.enabled, b"42").unwrap();
        persistence.disable().unwrap();
        persistence.disable().unwrap();
        assert!(!persistence.enabled.exists());
        std::fs::remove_dir(root).unwrap();
    }
}
