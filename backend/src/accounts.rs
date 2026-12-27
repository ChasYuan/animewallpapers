//! 账号只读与同步协调基础：复用 AuthSessions，给同步与存储提交施加相同会话边界。
//! 有界源站接入由 providers/account_read 提供；这里不处理凭据或直接网络请求。
pub mod sync;
use crate::auth::{AccountIdentity, AuthSessions, IdentityEvidence, LoginAttempt};
use crate::core::{AppError, Site};
use crate::storage::{
    Storage,
    mirror::{MirrorSession, ScanProgress},
};
use std::{sync::Arc, time::Duration};
use tokio::sync::{Mutex, Semaphore, SemaphorePermit, watch};

const READ_TIMEOUT: Duration = Duration::from_secs(20);

fn index(site: Site) -> usize {
    match site {
        Site::Yandere => 0,
        Site::Konachan => 1,
    }
}

struct Sessions {
    auth: AuthSessions,
    mirrors: [Option<MirrorSession>; 2],
}

pub struct AccountCollections {
    sync_active: Mutex<[Option<sync::ActiveSync>; 2]>,
    owner: Arc<()>,
    sessions: Mutex<Sessions>,
    storage: Storage,
    cancellations: [watch::Sender<()>; 2],
    read_slots: [Semaphore; 2],
}

impl AccountCollections {
    pub fn new(storage: Storage) -> Self {
        Self {
            sync_active: Mutex::new([None, None]),
            owner: Arc::new(()),
            sessions: Mutex::new(Sessions {
                auth: AuthSessions::default(),
                mirrors: [None, None],
            }),
            storage,
            cancellations: [watch::channel(()).0, watch::channel(()).0],
            read_slots: [Semaphore::new(1), Semaphore::new(1)],
        }
    }

    fn read_slot(&self, site: Site) -> Result<SemaphorePermit<'_>, AppError> {
        self.read_slots[index(site)]
            .try_acquire()
            .map_err(|_| AppError::new("collection_busy", "此站点上次账号读取尚未退出，请稍后重试"))
    }

    pub async fn begin_login(
        &self,
        site: Site,
        expected_user_id: Option<u64>,
    ) -> Result<LoginAttempt, AppError> {
        let mut sessions = self.sessions.lock().await;
        let attempt = sessions.auth.begin_login(site, expected_user_id)?;
        sessions.mirrors[index(site)] = None;
        self.cancellations[index(site)].send_replace(());
        self.storage.pause_mirror(site).await?;
        Ok(attempt)
    }

    pub async fn complete_login(
        &self,
        attempt: LoginAttempt,
        evidence: IdentityEvidence,
    ) -> Result<AccountIdentity, AppError> {
        let mut sessions = self.sessions.lock().await;
        let account = sessions.auth.complete_login(attempt, evidence)?;
        match self.storage.attach_mirror(account.clone()).await {
            Ok(session) => sessions.mirrors[index(account.site)] = Some(session),
            Err(error) => {
                sessions.auth.logout(account.site)?;
                self.cancellations[index(account.site)].send_replace(());
                return Err(error);
            }
        }
        Ok(account)
    }

    pub async fn logout(&self, site: Site) -> Result<(), AppError> {
        let mut sessions = self.sessions.lock().await;
        self.logout_session(&mut sessions, site).await
    }

    async fn logout_session(&self, sessions: &mut Sessions, site: Site) -> Result<(), AppError> {
        sessions.auth.logout(site)?;
        sessions.mirrors[index(site)] = None;
        self.cancellations[index(site)].send_replace(());
        self.storage.pause_mirror(site).await
    }

    fn mirror_session(sessions: &Sessions, site: Site) -> Result<MirrorSession, AppError> {
        sessions.auth.account_read(site)?;
        sessions.mirrors[index(site)]
            .clone()
            .ok_or_else(|| AppError::new("login_required", "请先重新确认源站账号身份"))
    }

    pub async fn progress(&self, site: Site) -> Result<Option<ScanProgress>, AppError> {
        let sessions = self.sessions.lock().await;
        self.storage
            .mirror_progress(Self::mirror_session(&sessions, site)?)
            .await
    }
}
