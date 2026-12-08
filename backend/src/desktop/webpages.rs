//! Rust签发固定同Session API与退出清理请求，宿主回传有界正文。
use crate::core::{AppError, SearchSpec, Site};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::SyncSender,
    },
};
use tokio::sync::oneshot;

pub(super) const MAX_REPLY: u64 = 4 * 1024 * 1024;
#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct VoteAction {
    post_id: u64,
    base_vote: i32,
    target_vote: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    account_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_generation: Option<u64>,
}
#[derive(Clone, Serialize)]
pub(super) struct Request {
    pub rid: u64,
    pub site: Site,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vote: Option<VoteAction>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Response {
    rid: u64,
    site: Site,
    url: String,
    generation: Option<u64>,
    kind: String,
    html: String,
    purpose: Option<String>,
    vote: Option<VoteAction>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ApiResponse {
    generation: Option<u64>,
    vote: Option<VoteAction>,
    purpose: Option<String>,
    rid: u64,
    site: Site,
    url: String,
    kind: String,
    body: String,
}
impl Request {
    fn api(&self) -> bool {
        reqwest::Url::parse(&self.url).is_ok_and(|url| url.path().ends_with(".json"))
    }
}
pub(super) struct Event {
    pub login_body: Option<zeroize::Zeroizing<Vec<u8>>>,
    pub name: &'static str,
    pub request: Request,
    pub jpeg_bytes: Option<u64>,
}
struct Pending {
    request: Request,
    sender: oneshot::Sender<Result<Vec<u8>, AppError>>,
}
struct AccountProof {
    identity: crate::providers::identity::CheckReport,
    generation: u64,
}
#[derive(Clone)]
pub(super) enum EventSink {
    Outbound(super::Outbound),
    Sync(SyncSender<Event>),
}
impl EventSink {
    pub(super) fn send_event(
        &self,
        event: Event,
        busy_message: &'static str,
    ) -> Result<(), AppError> {
        match self {
            Self::Outbound(outbound) => outbound
                .send_event(event)
                .map_err(|_| AppError::new("busy", busy_message)),
            Self::Sync(sender) => sender
                .try_send(event)
                .map_err(|_| AppError::new("busy", busy_message)),
        }
    }
    pub(super) fn send_cancel(&self, event: Event) -> bool {
        match self {
            Self::Outbound(outbound) => outbound.send_cancel(event),
            Self::Sync(sender) => sender.try_send(event).is_ok(),
        }
    }
}
impl From<super::Outbound> for EventSink {
    fn from(value: super::Outbound) -> Self {
        Self::Outbound(value)
    }
}
impl From<SyncSender<Event>> for EventSink {
    fn from(value: SyncSender<Event>) -> Self {
        Self::Sync(value)
    }
}

pub(super) struct Webpages {
    account_proof: Mutex<Option<AccountProof>>,
    pub enabled: bool,
    pub api_reads: bool,
    pub api_votes: bool,
    next: std::sync::Arc<AtomicU64>,
    pub jpeg: std::sync::Arc<super::jpeg::Broker>,
    pending: Mutex<HashMap<u64, Pending>>,
    events: EventSink,
}
struct Reading<'a> {
    owner: &'a Webpages,
    rid: u64,
    sent: bool,
}
impl crate::providers::webpage_account::AccountWebpage for Webpages {
    fn session_api(&self, site: Site) -> bool {
        self.api_reads && site == Site::Konachan
    }
    fn session_votes(&self, site: Site) -> bool {
        self.api_votes && self.session_api(site)
    }
    fn submit_session_vote<'a>(
        &'a self,
        identity: &'a crate::providers::identity::CheckReport,
        generation: u64,
        post_id: u64,
        base_vote: i32,
        target_vote: i32,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), AppError>> + Send + 'a>>
    {
        Box::pin(async move {
            if !self.api_votes || identity.site != Site::Konachan {
                return Err(AppError::new("vote_unverified", "K API写回未开放"));
            }
            {
                let proof = self
                    .account_proof
                    .lock()
                    .map_err(|_| AppError::contract())?;
                if !proof.as_ref().is_some_and(|proof| {
                    proof.identity.remote_user_id == identity.remote_user_id
                        && proof.identity.username == identity.username
                        && proof.generation == generation
                }) {
                    return Err(AppError::cancelled());
                }
            }
            if !(1..=9_007_199_254_740_991).contains(&post_id)
                || !(0..=3).contains(&base_vote)
                || !(0..=3).contains(&target_vote)
                || base_vote == target_vote
            {
                return Err(AppError::contract());
            }
            #[cfg(all(feature = "account-write", not(test)))]
            {
                let scope = crate::providers::account_read::controlled_vote_scope()?;
                if scope.post_id != post_id
                    || !scope.targets.contains(&base_vote)
                    || !scope.targets.contains(&target_vote)
                {
                    return Err(AppError::new(
                        "vote_scope_denied",
                        "图片或评分不在本次受控范围",
                    ));
                }
                crate::providers::account_read::require_controlled_transition(
                    base_vote,
                    target_vote,
                )?;
            }
            let body = self
                .exchange(
                    identity.site,
                    reqwest::Url::parse("https://konachan.com/post/vote.json")
                        .map_err(|_| AppError::contract())?,
                    Some("account_vote"),
                    Some(generation),
                    Some(VoteAction {
                        post_id,
                        base_vote,
                        target_vote,
                        account_id: Some(identity.remote_user_id),
                        session_generation: Some(generation),
                    }),
                )
                .await?;
            if body.len() > 16384 {
                return Err(AppError::contract());
            }
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Receipt {
                success: bool,
            }
            let value: Receipt = serde_json::from_slice(&body).map_err(|_| AppError::contract())?;
            if value.success {
                Ok(())
            } else {
                Err(AppError::new(
                    "vote_not_acknowledged",
                    "源站未确认提交，请先只读核验",
                ))
            }
        })
    }
    fn reconfirm_session<'a>(
        &'a self,
        identity: &'a crate::providers::identity::CheckReport,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), AppError>> + Send + 'a>>
    {
        Box::pin(async move {
            {
                let proof = self
                    .account_proof
                    .lock()
                    .map_err(|_| AppError::contract())?;
                if !proof.as_ref().is_some_and(|bound| {
                    bound.identity.site == identity.site
                        && bound.identity.remote_user_id == identity.remote_user_id
                        && bound.identity.username == identity.username
                }) {
                    return Err(AppError::new("credentials_rejected", "只读账号绑定已失效"));
                }
            }
            // 这里只核对已认证账号的名称仍对应同一ID，不以公开资料建立登录许可。
            let body = self
                .read_target_for(
                    identity.site,
                    crate::providers::uploader::api_url(identity.site, &identity.username)?,
                    Some("account_read"),
                )
                .await
                .map_err(session_error)?;
            let found = crate::providers::uploader::parse(&body, &identity.username)?;
            if found.id != identity.remote_user_id || found.name != identity.username {
                return Err(AppError::new(
                    "credentials_rejected",
                    "账号名称对应的身份已变化",
                ));
            }
            Ok(())
        })
    }

    fn read(
        &self,
        site: Site,
        target: reqwest::Url,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>, AppError>> + Send + '_>>
    {
        Box::pin(async move {
            if !self.session_api(site) {
                return Err(AppError::contract());
            }
            self.read_target_for(site, target, Some("account_read"))
                .await
                .map_err(session_error)
        })
    }
}
fn session_error(error: AppError) -> AppError {
    if error.code == "login_required" {
        AppError::new("credentials_rejected", "账号会话已失效，请重新登录")
    } else {
        error
    }
}
impl Drop for Reading<'_> {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.owner.pending.lock()
            && let Some(value) = pending.remove(&self.rid)
            && self.sent
        {
            let _ = self.owner.events.send_cancel(Event {
                login_body: None,
                jpeg_bytes: None,
                name: if value.request.api() {
                    "api_cancel"
                } else {
                    "webpage_cancel"
                },
                request: value.request,
            });
        }
    }
}

impl Webpages {
    pub async fn login_session(
        &self,
        input: crate::providers::identity::CheckInput,
        generation: u64,
    ) -> Result<crate::providers::identity::CheckReport, AppError> {
        if !self.api_reads {
            return Err(AppError::new("api_contract_pending", "会话API尚未开放"));
        }
        let (name, body) = input.session_credentials()?;
        drop(input);
        *self
            .account_proof
            .lock()
            .map_err(|_| AppError::contract())? = None;
        let target = reqwest::Url::parse("https://konachan.com/user/check.json")
            .map_err(|_| AppError::contract())?;
        let result = zeroize::Zeroizing::new(
            self.exchange_inner(
                Site::Konachan,
                target,
                None,
                Some(generation),
                None,
                Some(body),
            )
            .await?,
        );
        let identity = crate::providers::session_account::identity(&result, &name)?;
        *self
            .account_proof
            .lock()
            .map_err(|_| AppError::contract())? = Some(AccountProof {
            generation,
            identity: crate::providers::identity::CheckReport {
                site: identity.site,
                remote_user_id: identity.remote_user_id,
                username: identity.username.clone(),
                application_login: true,
            },
        });
        Ok(identity)
    }
    pub async fn probe_account_identity(&self, site: Site, name: &str) -> Result<(), AppError> {
        if !self.api_reads
            || site != Site::Konachan
            || name.is_empty()
            || name.len() > 128
            || name.trim() != name
            || name.chars().any(char::is_control)
        {
            return Err(AppError::new("api_contract_pending", "此认证仅供K会话诊断"));
        }
        let target = reqwest::Url::parse("https://konachan.com/user/check.json")
            .map_err(|_| AppError::contract())?;
        let body = zeroize::Zeroizing::new(self.read_target(site, target).await?);
        if body.len() > 16384 {
            return Err(AppError::contract());
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Identity {
            success: bool,
            response: String,
            exists: Option<bool>,
            id: Option<u64>,
            name: Option<String>,
        }
        let raw: Identity = serde_json::from_slice(&body).map_err(|_| AppError::contract())?;
        if !raw.success && raw.response == "credentials_rejected" {
            return Err(AppError::new("credentials_rejected", "源站拒绝账号或密码"));
        }
        if !raw.success
            || raw.response != "success"
            || raw.exists != Some(true)
            || !raw
                .id
                .is_some_and(|id| id > 0 && id <= 9_007_199_254_740_991)
            || raw.name.as_deref() != Some(name)
        {
            return Err(AppError::new("identity_unverified", "未能确认稳定账号身份"));
        }
        Ok(())
    }
    pub async fn probe_account_negative(&self, site: Site) -> Result<(), AppError> {
        if !self.api_reads || site != Site::Konachan {
            return Err(AppError::new(
                "api_contract_pending",
                "此认证负例仅供K会话诊断",
            ));
        }
        let target = reqwest::Url::parse("https://konachan.com/user/check.json")
            .map_err(|_| AppError::contract())?;
        let body = zeroize::Zeroizing::new(self.read_target(site, target).await?);
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Negative {
            success: bool,
            response: String,
            exists: bool,
            name: String,
        }
        if body.len() > 16384 {
            return Err(AppError::contract());
        }
        let raw: Negative = serde_json::from_slice(&body).map_err(|_| AppError::contract())?;
        if !raw.success
            || raw.response != "unknown-user"
            || raw.exists
            || raw.name != "__animewallpaper_missing_account_probe_20261104__"
        {
            return Err(AppError::contract());
        }
        Ok(())
    }
    // 最小探测复用原有取消／事件管道，不接受渲染器指定URL或认证参数。
    pub async fn probe_api(&self, site: Site) -> Result<usize, AppError> {
        if site != Site::Konachan {
            return Err(AppError::new(
                "api_contract_pending",
                "当前同Session探测仅核验Konachan",
            ));
        }
        let target = reqwest::Url::parse("https://konachan.com/post.json?page=1&limit=1")
            .map_err(|_| AppError::contract())?;
        let body = self.read_target(site, target).await?;
        // 只核验公开列表结构；不签发图片／账号许可，不把JSON成功当作身份认证。
        let spec = SearchSpec::new(site, crate::core::Rating::All, 1, 1);
        tokio::task::spawn_blocking(move || {
            crate::providers::parse_list(&body, &spec).map(|posts| posts.len())
        })
        .await
        .map_err(|_| AppError::contract())?
    }
    pub async fn probe_typed_api(
        &self,
        site: Site,
        parsers: std::sync::Arc<tokio::sync::Semaphore>,
    ) -> Result<(usize, usize, usize), AppError> {
        if !self.api_reads || site != Site::Konachan {
            return Err(AppError::new(
                "api_contract_pending",
                "此标签元数据API尚待会话契约核验",
            ));
        }
        let spec = SearchSpec::new(site, crate::core::Rating::Safe, 1, 1);
        let target = crate::providers::konachan::api_list_url(&spec)?;
        let body = self.read_target(site, target).await?;
        let permit = parsers
            .try_acquire_owned()
            .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
        crate::runtime::spawn_blocking(move || {
            let _permit = permit;
            let posts = crate::providers::parse_session_typed_metadata(&body, &spec)?;
            let tags = posts.iter().map(|p| p.post.tags.len()).sum::<usize>();
            let classified = posts.iter().map(|p| p.post.tag_types.len()).sum::<usize>();
            if posts.len() != 1 || tags == 0 || tags != classified {
                return Err(AppError::contract());
            }
            Ok((posts.len(), tags, classified))
        })
        .await
        .map_err(|_| AppError::contract())?
    }
    pub fn new(enabled: bool, events: impl Into<EventSink>) -> Self {
        let events = events.into();
        let next = std::sync::Arc::new(AtomicU64::new(0));
        Self {
            account_proof: Mutex::new(None),
            enabled,
            api_reads: false,
            api_votes: false,
            jpeg: std::sync::Arc::new(super::jpeg::Broker::new(next.clone(), events.clone())),
            next,
            pending: Mutex::new(HashMap::new()),
            events,
        }
    }
    // 由已接通隔离API的宿主显式选择；旧宿主保留原兼容路径，失败不切换适配器。
    pub fn with_api_reads(mut self, enabled: bool) -> Self {
        self.api_reads = self.enabled && enabled;
        self
    }
    pub fn with_api_votes(mut self, enabled: bool) -> Self {
        // 普通入口与受控构建分别由调用方选择；受控构建仍在发送前强制核对范围。
        self.api_votes = self.api_reads && enabled;
        self
    }
    pub async fn read(&self, spec: &SearchSpec) -> Result<Vec<u8>, AppError> {
        if self.api_reads && spec.site == Site::Konachan {
            return self
                .read_target(spec.site, crate::providers::konachan::api_list_url(spec)?)
                .await;
        }
        Err(AppError::new("api_unavailable", "本站会话API未连接"))
    }
    pub async fn read_detail(&self, key: crate::storage::FavoriteKey) -> Result<Vec<u8>, AppError> {
        if self.api_reads && key.site == Site::Konachan {
            return self
                .read_target(key.site, crate::providers::konachan::api_detail_url(key)?)
                .await;
        }
        Err(AppError::new("api_unavailable", "本站会话API未连接"))
    }
    pub async fn account(
        &self,
        site: Site,
        generation: u64,
        clear: bool,
    ) -> Result<Vec<u8>, AppError> {
        if !clear {
            return Err(AppError::contract());
        }
        let path = "/user/logout";
        self.exchange(
            site,
            reqwest::Url::parse(&format!("{}{path}", site.origin()))
                .map_err(|_| AppError::contract())?,
            None,
            Some(generation),
            None,
        )
        .await
    }

    pub async fn read_tags(&self, site: Site, prefix: &str) -> Result<Vec<u8>, AppError> {
        if self.api_reads && site == Site::Konachan {
            return self
                .read_target(site, crate::providers::konachan::api_tags_url(prefix)?)
                .await;
        }
        Err(AppError::new("api_unavailable", "本站会话API未连接"))
    }
    pub async fn uploader(
        &self,
        site: Site,
        name: &str,
        parsers: std::sync::Arc<tokio::sync::Semaphore>,
    ) -> Result<crate::providers::uploader::Profile, AppError> {
        self.read_uploader(
            site,
            name,
            parsers,
            self.api_reads && site == Site::Konachan,
        )
        .await
    }
    // 有界候选内唯一精确匹配已验证，仍只供宿主诊断，不为单图逐标签发出请求。
    pub async fn probe_tag_api(
        &self,
        site: Site,
        name: &str,
        parsers: std::sync::Arc<tokio::sync::Semaphore>,
    ) -> Result<crate::providers::tags::Suggestion, AppError> {
        if !self.api_reads || site != Site::Konachan {
            return Err(AppError::new(
                "api_contract_pending",
                "此精确标签API尚待会话契约核验",
            ));
        }
        let body = self
            .read_target(site, crate::providers::konachan::api_tag_url(name)?)
            .await?;
        let name = name.to_owned();
        let permit = parsers
            .try_acquire_owned()
            .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            crate::providers::tags::parse_exact_candidates(&body, &name)
        })
        .await
        .map_err(|_| AppError::contract())?
    }
    // 目标Session契约待验，只供宿主诊断；不改普通入口，不以失败切回DOM。
    pub async fn probe_uploader_api(
        &self,
        site: Site,
        name: &str,
        parsers: std::sync::Arc<tokio::sync::Semaphore>,
    ) -> Result<crate::providers::uploader::Profile, AppError> {
        if !self.api_reads || site != Site::Konachan {
            return Err(AppError::new(
                "api_contract_pending",
                "此公开资料API尚待会话契约核验",
            ));
        }
        self.read_uploader(site, name, parsers, true).await
    }
    async fn read_uploader(
        &self,
        site: Site,
        name: &str,
        parsers: std::sync::Arc<tokio::sync::Semaphore>,
        api: bool,
    ) -> Result<crate::providers::uploader::Profile, AppError> {
        if !api {
            return Err(AppError::new("api_unavailable", "本站会话API未连接"));
        }
        let target = crate::providers::uploader::api_url(site, name)?;
        let body = self.read_target(site, target).await?;
        let name = name.to_owned();
        let permit = parsers
            .try_acquire_owned()
            .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            crate::providers::uploader::parse(&body, &name)
        })
        .await
        .map_err(|_| AppError::contract())?
    }
    async fn read_target(&self, site: Site, target: reqwest::Url) -> Result<Vec<u8>, AppError> {
        self.read_target_for(site, target, None).await
    }
    async fn read_target_for(
        &self,
        site: Site,
        target: reqwest::Url,
        purpose: Option<&'static str>,
    ) -> Result<Vec<u8>, AppError> {
        self.exchange(site, target, purpose, None, None).await
    }
    async fn exchange(
        &self,
        site: Site,
        target: reqwest::Url,
        purpose: Option<&'static str>,
        generation: Option<u64>,
        vote: Option<VoteAction>,
    ) -> Result<Vec<u8>, AppError> {
        self.exchange_inner(site, target, purpose, generation, vote, None)
            .await
    }
    async fn exchange_inner(
        &self,
        site: Site,
        target: reqwest::Url,
        purpose: Option<&'static str>,
        generation: Option<u64>,
        vote: Option<VoteAction>,
        login_body: Option<zeroize::Zeroizing<Vec<u8>>>,
    ) -> Result<Vec<u8>, AppError> {
        if !self.enabled {
            return Err(AppError::new("migration_pending", "此入口尚未连接网页宿主"));
        }
        if generation.is_some_and(|value| value == 0 || value > 9_007_199_254_740_991) {
            return Err(AppError::contract());
        }
        let rid = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        if rid > 9_007_199_254_740_991 {
            return Err(AppError::contract());
        }
        let request = Request {
            rid,
            site,
            url: target.to_string(),
            generation,
            purpose,
            vote,
        };
        let api = request.api();
        if !api
            && !(request.url == format!("{}/user/logout", site.origin())
                && request.generation.is_some()
                && request.purpose.is_none()
                && request.vote.is_none())
        {
            return Err(AppError::contract());
        }
        let (sender, receiver) = oneshot::channel();
        {
            let mut pending = self.pending.lock().map_err(|_| AppError::contract())?;
            if pending.len() >= 2 {
                return Err(AppError::new("busy", "网页读取正在取消，请稍后重试"));
            }
            pending.insert(
                rid,
                Pending {
                    request: request.clone(),
                    sender,
                },
            );
        }
        let mut reading = Reading {
            owner: self,
            rid,
            sent: false,
        };
        let name = if login_body.is_some() {
            "api_login"
        } else if api && request.vote.is_some() {
            "api_vote"
        } else if api {
            "api_read"
        } else {
            "webpage_read"
        };
        self.events.send_event(
            Event {
                login_body,
                jpeg_bytes: None,
                name,
                request,
            },
            "网页通信繁忙",
        )?;
        reading.sent = true;
        tokio::time::timeout(
            std::time::Duration::from_secs(if api { 25 } else { 305 }),
            receiver,
        )
        .await
        .map_err(|_| AppError::new("load_timeout", "网页读取超时，请显式重试"))?
        .map_err(|_| AppError::cancelled())?
    }
    pub fn resolve(&self, response: Response) -> Result<(), AppError> {
        if reqwest::Url::parse(&response.url).is_ok_and(|url| url.path().ends_with(".json")) {
            return Err(AppError::contract());
        }
        self.resolve_payload(response, false)
    }
    pub fn resolve_api(&self, response: ApiResponse) -> Result<(), AppError> {
        let target = reqwest::Url::parse(&response.url).map_err(|_| AppError::contract())?;
        if target.origin().ascii_serialization() != response.site.origin()
            || !(matches!(target.path(), "/post.json" | "/tag.json" | "/user.json")
                || response.site == Site::Konachan
                    && matches!(target.path(), "/user/check.json" | "/post/vote.json")
                    && (target.path() != "/user/check.json" || target.query().is_none()))
        {
            return Err(AppError::contract());
        }
        self.resolve_payload(
            Response {
                rid: response.rid,
                site: response.site,
                url: response.url,
                kind: response.kind,
                html: response.body,
                generation: response.generation,
                purpose: response.purpose,
                vote: response.vote,
            },
            true,
        )
    }
    fn resolve_payload(&self, response: Response, api: bool) -> Result<(), AppError> {
        if response.kind != "ready" && !response.html.is_empty() {
            return Err(AppError::contract());
        }
        if !api && response.vote.is_some() && !response.html.is_empty() {
            return Err(AppError::contract());
        }
        if response.rid == 0
            || response.rid > self.next.load(Ordering::Relaxed)
            || response.url.len() > 4096
            || response.html.len() > crate::providers::MAX_METADATA_BYTES
        {
            return Err(AppError::contract());
        }
        let mut pending = self.pending.lock().map_err(|_| AppError::contract())?;
        let Some(value) = pending.get(&response.rid) else {
            return Ok(());
        }; // 已取消的迟到回复不复活许可。
        if value.request.site != response.site
            || value.request.url != response.url
            || value.request.purpose != response.purpose.as_deref()
            || value.request.vote != response.vote
            || value.request.generation != response.generation
        {
            return Err(AppError::contract());
        }
        let result = match response.kind.as_str() {
            "ready" => Ok(response.html.into_bytes()),
            "challenge" => Err(AppError::new(
                "challenge",
                "源站需要人工验证；已停止重复请求，请在本站验证窗口处理后重试",
            )),
            "login" => Err(AppError::new(
                "login_required",
                "源站要求登录，此结果不是空列表",
            )),
            "network" => Err(AppError::network()),
            "restricted" if api => Err(AppError::new(
                "access_restricted",
                "源站拒绝API请求，请完成验证后显式重试",
            )),
            "rate_limited" if api => Err(AppError::new(
                "rate_limited",
                "源站API请求受限，已暂停本站请求",
            )),
            "unexpected_response" if api => Err(AppError::new(
                "unexpected_response",
                "API返回非JSON，已暂停本站请求",
            )),
            "redirect" | "http" if api => Err(AppError::new(
                "http_error",
                "API返回非成功状态或重定向，未继续请求",
            )),
            "contract" if api => Err(AppError::contract()),
            "busy" => Err(AppError::new("busy", "本站网页仍有任务退出，请稍后重试")),
            "timeout" => Err(AppError::new(
                "load_timeout",
                "网页加载或验证超时，请显式重试",
            )),
            "limit" => Err(AppError::new("response_too_large", "网页超过提取上限")),
            "layout" => Err(AppError::new(
                "html_layout_changed",
                "官网页面结构变化，已停止解析",
            )),
            "cancelled" => Err(AppError::cancelled()),
            "closed" => Err(AppError::new(
                "access_session_closed",
                "本站验证窗口已关闭，请重新搜索",
            )),
            "protocol" => Err(AppError::contract()),
            _ => return Err(AppError::contract()),
        };
        if let Some(value) = pending.remove(&response.rid) {
            let _ = value.sender.send(result);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn api_replies_are_scoped_and_cannot_complete_through_dom_channel() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        let pages = std::sync::Arc::new(Webpages::new(true, sender));
        let owned = pages.clone();
        let task = tokio::spawn(async move { owned.probe_api(Site::Konachan).await });
        let read = tokio::task::spawn_blocking(move || {
            receiver
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .await
        .unwrap();
        assert_eq!(read.name, "api_read");
        let response = |site, kind: &str, body: &str| ApiResponse {
            generation: None,
            vote: None,
            purpose: None,
            rid: read.request.rid,
            site,
            url: read.request.url.clone(),
            kind: kind.into(),
            body: body.into(),
        };
        assert!(
            pages
                .resolve_api(response(Site::Yandere, "ready", "[]"))
                .is_err()
        );
        assert!(
            pages
                .resolve_api(response(Site::Konachan, "challenge", "not empty"))
                .is_err()
        );
        assert!(
            pages
                .resolve(Response {
                    rid: read.request.rid,
                    site: Site::Konachan,
                    url: read.request.url.clone(),
                    kind: "ready".into(),
                    html: "[]".into(),
                    generation: None,
                    purpose: None,
                    vote: None,
                })
                .is_err()
        );
        assert_eq!(pages.pending.lock().unwrap().len(), 1);
        pages
            .resolve_api(response(Site::Konachan, "ready", "[]"))
            .unwrap();
        assert_eq!(task.await.unwrap().unwrap(), 0);
        assert!(pages.probe_api(Site::Yandere).await.is_err());
    }
    #[tokio::test]
    async fn cancelled_api_emits_api_cancel_and_late_json_does_not_restore_request() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        let pages = Webpages::new(true, sender);
        {
            let reading = pages.probe_api(Site::Konachan);
            tokio::pin!(reading);
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(1), &mut reading)
                    .await
                    .is_err()
            );
        }
        let read = receiver.try_recv().unwrap();
        let cancel = receiver.try_recv().unwrap();
        assert_eq!(read.name, "api_read");
        assert_eq!(cancel.name, "api_cancel");
        assert_eq!(read.request.rid, cancel.request.rid);
        pages
            .resolve_api(ApiResponse {
                generation: None,
                vote: None,
                purpose: None,
                rid: read.request.rid,
                site: read.request.site,
                url: read.request.url,
                kind: "ready".into(),
                body: "[]".into(),
            })
            .unwrap();
        assert!(pages.pending.lock().unwrap().is_empty());
    }
    #[tokio::test]
    async fn account_reply_must_match_generation_before_session_switch_can_complete() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        let pages = std::sync::Arc::new(Webpages::new(true, sender));
        let owned = pages.clone();
        let task = tokio::spawn(async move { owned.account(Site::Yandere, 7, true).await });
        let request = tokio::task::spawn_blocking(move || {
            receiver
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
                .request
        })
        .await
        .unwrap();
        assert_eq!(request.generation, Some(7));
        assert_eq!(request.url, "https://yande.re/user/logout");
        let response = |generation| Response {
            rid: request.rid,
            site: request.site,
            url: request.url.clone(),
            generation,
            kind: "ready".into(),
            html: String::new(),
            purpose: None,
            vote: None,
        };
        assert!(pages.resolve(response(None)).is_err());
        assert!(pages.resolve(response(Some(8))).is_err());
        pages.resolve(response(Some(7))).unwrap();
        assert!(task.await.unwrap().is_ok());
        assert!(pages.account(Site::Yandere, 0, true).await.is_err());
    }
}
