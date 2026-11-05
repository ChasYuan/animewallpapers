//! 身份与有限收藏只读检查：不生成应用登录许可，不持久保存认证材料或写入源站。
use crate::core::{AppError, Site};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::{fmt, future::Future, time::Duration};
use tokio::sync::{Mutex, Semaphore, watch};
use zeroize::{Zeroize, Zeroizing};

const MAX_BODY: usize = 16 * 1024;

// 不实现Serialize／Clone，Debug不能输出密码、派生哈希或输入账号。
pub struct Secret(pub(super) Zeroizing<String>);
impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|value| Self(Zeroizing::new(value)))
    }
}
impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckInput {
    pub(super) site: Site,
    username: String,
    password: Secret,
}
impl fmt::Debug for CheckInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CheckInput([redacted])")
    }
}
impl CheckInput {
    pub(crate) fn session_credentials(&self) -> Result<(String, Zeroizing<Vec<u8>>), AppError> {
        if self.site != Site::Konachan
            || self.username.is_empty()
            || self.username.len() > 128
            || self.username.trim() != self.username
            || self.username.chars().any(char::is_control)
            || self.password.0.is_empty()
            || self.password.0.len() > 1024
            || self.password.0.contains('\0')
        {
            return Err(AppError::new(
                "invalid_credentials_input",
                "请输入有效的K账号与密码",
            ));
        }
        #[derive(Serialize)]
        struct Credential<'a> {
            username: &'a str,
            password: &'a str,
        }
        let body = serde_json::to_vec(&Credential {
            username: &self.username,
            password: self.password.0.as_str(),
        })
        .map_err(|_| AppError::contract())?;
        Ok((self.username.clone(), Zeroizing::new(body)))
    }
    pub(crate) fn site(&self) -> Site {
        self.site
    }
    pub(crate) fn saved_secret(&self, user_id: u64) -> Result<Zeroizing<Vec<u8>>, AppError> {
        // v2显式绑定站点；旧v1元组只允许按yande.re恢复。
        serde_json::to_vec(&(
            2u8,
            self.site,
            user_id,
            &self.username,
            self.password.0.as_str(),
        ))
        .map(Zeroizing::new)
        .map_err(|_| AppError::contract())
    }
    pub(crate) fn from_saved(bytes: &[u8], expected_site: Site) -> Result<(u64, Self), AppError> {
        // 直接反序列化Secret，避免untagged的通用中间值额外保存明文密码副本。
        let current: Result<(u8, Site, u64, String, Secret), _> = serde_json::from_slice(bytes);
        let (site, id, username, password) = match current {
            Ok((2, site, id, username, password)) => (site, id, username, password),
            Err(_) if expected_site == Site::Yandere => {
                let (id, username, password): (u64, String, Secret) =
                    serde_json::from_slice(bytes).map_err(|_| AppError::contract())?;
                (Site::Yandere, id, username, password)
            }
            _ => return Err(AppError::contract()),
        };
        if site != expected_site {
            return Err(AppError::contract());
        }
        let input = Self {
            site,
            username,
            password,
        };
        if expected_site == Site::Konachan {
            input.session_credentials()?;
        } else {
            input.validate()?;
        }
        if id == 0 || id > 9_007_199_254_740_991 {
            return Err(AppError::contract());
        }
        Ok((id, input))
    }
    pub(crate) fn validate(&self) -> Result<(), AppError> {
        if self.site != Site::Yandere {
            return Err(AppError::new(
                "auth_unverified",
                "Konachan请在隔离官网窗口登录，不接受API账号密码",
            ));
        }
        crate::sites::require_account(self.site)?;
        if self.username.is_empty()
            || self.username.len() > 128
            || self.username.trim() != self.username
            || self.username.chars().any(char::is_control)
            || self.password.0.is_empty()
            || self.password.0.len() > 1024
            || self.password.0.contains('\0')
        {
            return Err(AppError::new(
                "invalid_credentials_input",
                "请输入有效账号与密码（账号≤128字节、密码≤1024字节）",
            ));
        }
        Ok(())
    }
    fn request(&self, client: &Client) -> Result<reqwest::Request, AppError> {
        self.validate()?;
        // URL完全固定；表单编码防止输入注入参数。没有Cookie jar、凭据查询参数或重定向。
        client
            .post(endpoint())
            .header(reqwest::header::ACCEPT, "application/json")
            .header(reqwest::header::CACHE_CONTROL, "no-store")
            .form(&[
                ("username", self.username.as_str()),
                ("password", self.password.0.as_str()),
            ])
            .build()
            .map_err(|_| AppError::network())
    }
}

fn endpoint() -> Url {
    Url::parse("https://yande.re/user/check.json").expect("固定身份检查URL")
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub site: Site,
    pub remote_user_id: u64,
    pub username: String,
    pub application_login: bool,
}

#[derive(Deserialize)]
struct RawCheck {
    success: bool,
    response: String,
    exists: Option<bool>,
    id: Option<u64>,
    name: Option<String>,
    pass_hash: Option<Secret>,
}

#[cfg(test)]
fn parse(body: &[u8], input: &CheckInput) -> Result<CheckReport, AppError> {
    parse_authenticated(body, input).map(|(report, _)| report)
}

fn parse_authenticated(body: &[u8], input: &CheckInput) -> Result<(CheckReport, Secret), AppError> {
    if body.len() > MAX_BODY {
        return Err(AppError::new("response_too_large", "身份响应超过资源上限"));
    }
    let raw: RawCheck = serde_json::from_slice(body).map_err(|_| AppError::contract())?;
    // success是通用响应状态：unknown-user／wrong-password也可能为true。
    match raw.response.as_str() {
        "unknown-user" | "wrong-password" => {
            return Err(AppError::new(
                "credentials_rejected",
                "源站拒绝了账号或密码",
            ));
        }
        "success" if raw.success => {}
        _ => return Err(AppError::new("identity_unverified", "响应未能确认账号身份")),
    }
    let (Some(id), Some(name), Some(hash)) = (raw.id, raw.name, raw.pass_hash) else {
        return Err(AppError::new(
            "identity_unverified",
            "身份成功响应缺少必要证据",
        ));
    };
    if raw.exists != Some(true)
        || id == 0
        || id > 9_007_199_254_740_991
        || name.len() > 128
        || name != input.username
        || hash.0.len() != 40
        || !hash.0.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(AppError::new(
            "identity_mismatch",
            "身份响应与输入账号或预期结构不符",
        ));
    }
    // 仅用于有限检查；不升级AuthSessions或镜像许可，认证材料不能进入DTO。
    Ok((
        CheckReport {
            site: input.site,
            remote_user_id: id,
            username: name,
            application_login: false,
        },
        hash,
    ))
}

#[derive(Default)]
struct Attempt {
    generation: u64,
    pending: bool,
}
pub struct IdentityChecks {
    pub(super) client: Client,
    attempts: Mutex<[Attempt; 2]>,
    changes: [watch::Sender<()>; 2],
    slots: [Semaphore; 2],
}
fn index(site: Site) -> usize {
    match site {
        Site::Yandere => 0,
        Site::Konachan => 1,
    }
}
impl IdentityChecks {
    #[cfg(test)]
    pub(crate) fn with_test_client(client: Client) -> Self {
        let mut checks = Self::new().unwrap();
        checks.client = client;
        checks
    }
    pub fn new() -> Result<Self, AppError> {
        Ok(Self {
            client: super::client().map_err(|_| AppError::network())?,
            attempts: Mutex::new(Default::default()),
            changes: [watch::channel(()).0, watch::channel(()).0],
            slots: [Semaphore::new(1), Semaphore::new(1)],
        })
    }
    pub async fn cancel(&self, site: Site, generation: u64) -> Result<(), AppError> {
        if generation == 0 {
            return Err(AppError::new("invalid_input", "身份检查代次无效"));
        }
        let mut attempts = self.attempts.lock().await;
        let attempt = &mut attempts[index(site)];
        if generation >= attempt.generation {
            attempt.generation = generation;
            attempt.pending = false;
            self.changes[index(site)].send_replace(());
        }
        Ok(())
    }
    pub(super) async fn run<F, T>(
        &self,
        site: Site,
        generation: u64,
        response: F,
    ) -> Result<T, AppError>
    where
        F: Future<Output = Result<T, AppError>>,
    {
        self.run_bounded(
            site,
            generation,
            response,
            if site == Site::Konachan { 300 } else { 20 },
        )
        .await
    }
    pub(super) async fn run_bounded<F, T>(
        &self,
        site: Site,
        generation: u64,
        response: F,
        seconds: u64,
    ) -> Result<T, AppError>
    where
        F: Future<Output = Result<T, AppError>>,
    {
        let mut changes = {
            let mut attempts = self.attempts.lock().await;
            let attempt = &mut attempts[index(site)];
            if generation == 0 || generation <= attempt.generation {
                return Err(AppError::cancelled());
            }
            attempt.generation = generation;
            attempt.pending = true;
            self.changes[index(site)].send_replace(());
            self.changes[index(site)].subscribe()
        };
        let result = match self.slots[index(site)].try_acquire() {
            Ok(_permit) => tokio::select! {
                biased;
                _=changes.changed()=>Err(AppError::cancelled()),
                result=tokio::time::timeout(Duration::from_secs(seconds), response)=>result.unwrap_or_else(|_|Err(AppError::network())),
            },
            Err(_) => Err(AppError::new("busy", "上次身份检查正在退出，请稍后重试")),
        };
        let mut attempts = self.attempts.lock().await;
        let attempt = &mut attempts[index(site)];
        if attempt.generation != generation || !attempt.pending {
            return Err(AppError::cancelled());
        }
        attempt.pending = false;
        result
    }
    pub async fn check(
        &self,
        mut input: CheckInput,
        generation: u64,
    ) -> Result<CheckReport, AppError> {
        input.validate()?;
        self.run(input.site, generation, async {
            self.authenticate(&mut input)
                .await
                .map(|(report, _)| report)
        })
        .await
    }
    pub async fn check_collection(
        &self,
        mut input: CheckInput,
        generation: u64,
        extended: bool,
    ) -> Result<super::collection_check::CollectionReport, AppError> {
        input.validate()?;
        self.run(input.site, generation, async {
            let (report, hash) = self.authenticate(&mut input).await?;
            super::collection_check::inspect(
                &self.client,
                &report,
                super::collection_check::ApiSession::new(&report, hash),
                extended,
            )
            .await
        })
        .await
    }
    pub(super) async fn authenticate(
        &self,
        input: &mut CheckInput,
    ) -> Result<(CheckReport, Secret), AppError> {
        let request = input.request(&self.client)?;
        input.password.0.zeroize();
        let mut response = super::execute_account_request(&self.client, request)
            .await
            .map_err(|_| AppError::network())?;
        super::check_challenge(response.headers())?;
        super::check_status(
            response.status(),
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or(""),
        )?;
        if response
            .content_length()
            .is_some_and(|size| size > MAX_BODY as u64)
        {
            return Err(AppError::new("response_too_large", "身份响应超过资源上限"));
        }
        let mut body = Zeroizing::new(Vec::with_capacity(MAX_BODY));
        while let Some(chunk) = response.chunk().await.map_err(|_| AppError::network())? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(AppError::new("response_too_large", "身份响应超过资源上限"));
            }
            body.extend_from_slice(&chunk);
        }
        parse_authenticated(&body, input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::sync::Notify;

    // 全部是人工构造的占位输入，不是真实密码或派生哈希。
    fn input() -> CheckInput {
        serde_json::from_value(serde_json::json!({"site":"yandere","username":"synthetic_user","password":"synthetic_not_a_secret"})).unwrap()
    }
    fn success() -> serde_json::Value {
        serde_json::json!({"success":true,"response":"success","exists":true,"id":7,"name":"synthetic_user","pass_hash":"0000000000000000000000000000000000000000"})
    }
    fn parse_value(value: serde_json::Value) -> Result<CheckReport, AppError> {
        parse(&serde_json::to_vec(&value).unwrap(), &input())
    }
    fn report(site: Site) -> CheckReport {
        CheckReport {
            site,
            remote_user_id: 7,
            username: "synthetic_user".into(),
            application_login: false,
        }
    }
    #[test]
    fn generic_success_and_public_identity_never_mean_authenticated() {
        for response in ["unknown-user", "wrong-password"] {
            let mut value = success();
            value["response"] = response.into();
            assert_eq!(parse_value(value).unwrap_err().code, "credentials_rejected");
        }
        for response in ["", "ok", "error"] {
            let mut value = success();
            value["response"] = response.into();
            assert_eq!(parse_value(value).unwrap_err().code, "identity_unverified");
        }
        let mut value = success();
        value.as_object_mut().unwrap().remove("response");
        assert_eq!(parse_value(value).unwrap_err().code, "contract");
    }
    #[test]
    fn accepted_probe_does_not_create_application_login_or_return_secrets() {
        let result = parse_value(success()).unwrap();
        assert_eq!(result, report(Site::Yandere));
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 4);
        assert_eq!(json["applicationLogin"], false);
        assert!(json.get("pass_hash").is_none());
    }
    #[test]
    fn success_requires_matching_identity_and_credential_evidence() {
        for (field, value) in [
            ("success", false.into()),
            ("exists", false.into()),
            ("exists", serde_json::Value::Null),
            ("id", 0.into()),
            ("id", 9_007_199_254_740_992_u64.into()),
            ("name", "another_user".into()),
            ("pass_hash", "bad".into()),
            ("pass_hash", "z".repeat(40).into()),
            ("pass_hash", serde_json::Value::Null),
        ] {
            let mut raw = success();
            raw[field] = value;
            assert!(parse_value(raw).is_err(), "field {field}");
        }
        for field in ["exists", "id", "name", "pass_hash"] {
            let mut raw = success();
            raw.as_object_mut().unwrap().remove(field);
            assert!(parse_value(raw).is_err());
        }
    }
    #[test]
    fn malformed_html_duplicate_fields_and_oversize_fail_closed() {
        for body in [
            b"<html>challenge</html>".as_slice(),
            b"{}",
            b"[]",
            b"null",
            b"{\"success\":true,\"success\":true,\"response\":\"success\"}",
        ] {
            assert_eq!(parse(body, &input()).unwrap_err().code, "contract");
        }
        assert_eq!(
            parse(&vec![b' '; MAX_BODY + 1], &input()).unwrap_err().code,
            "response_too_large"
        );
        let mut raw = success();
        raw["id"] = "7".into();
        assert!(parse_value(raw).is_err());
    }
    #[test]
    fn input_is_bounded_and_other_site_is_denied_before_network() {
        for username in [
            "",
            " user",
            "user ",
            "x\ny",
            &"a".repeat(129),
            &"图".repeat(43),
        ] {
            let mut raw = input();
            raw.username = username.into();
            assert!(raw.validate().is_err());
        }
        for password in ["", "bad\0value", &"x".repeat(1025)] {
            let mut raw = input();
            raw.password = Secret(Zeroizing::new(password.into()));
            assert!(raw.validate().is_err());
        }
        let mut raw = input();
        raw.site = Site::Konachan;
        assert_eq!(raw.validate().unwrap_err().code, "auth_unverified");
        let mut raw = input();
        raw.password = Secret(Zeroizing::new(" ".into()));
        assert!(raw.validate().is_ok());
    }
    #[test]
    fn debug_and_validation_errors_are_redacted() {
        let mut raw = input();
        assert_eq!(format!("{raw:?}"), "CheckInput([redacted])");
        assert_eq!(format!("{:?}", raw.password), "[redacted]");
        raw.username = "private_input\n".into();
        assert!(
            !serde_json::to_string(&raw.validate().unwrap_err())
                .unwrap()
                .contains("private_input")
        );
    }
    #[test]
    fn request_has_fixed_origin_form_encoding_and_no_credential_query() {
        let mut raw = input();
        raw.username = "name&password=injected".into();
        raw.password = Secret(Zeroizing::new("synthetic&+% value".into()));
        let request = raw.request(&super::super::client().unwrap()).unwrap();
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(request.url(), &endpoint());
        assert!(request.url().query().is_none());
        assert!(request.headers().get(reqwest::header::COOKIE).is_none());
        assert!(
            request
                .headers()
                .get(reqwest::header::AUTHORIZATION)
                .is_none()
        );
        let body = std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(
            body,
            "username=name%26password%3Dinjected&password=synthetic%26%2B%25+value"
        );
        assert_eq!(
            request.headers()[reqwest::header::CACHE_CONTROL],
            "no-store"
        );
    }
    #[test]
    fn unknown_input_fields_cannot_supply_endpoints_or_expected_identity() {
        for field in ["url", "remoteUserId", "remember", "cookie"] {
            let mut value = serde_json::json!({"site":"yandere","username":"synthetic_user","password":"synthetic_not_a_secret"});
            value[field] = "synthetic".into();
            assert!(serde_json::from_value::<CheckInput>(value).is_err());
        }
    }
    #[tokio::test]
    async fn cancel_before_start_rejects_without_polling_and_old_cancel_is_harmless() {
        let checks = IdentityChecks::new().unwrap();
        checks.cancel(Site::Yandere, 2).await.unwrap();
        let polled = AtomicBool::new(false);
        let result = checks
            .run(Site::Yandere, 2, async {
                polled.store(true, Ordering::SeqCst);
                Ok(report(Site::Yandere))
            })
            .await;
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert!(!polled.load(Ordering::SeqCst));
        checks.cancel(Site::Yandere, 1).await.unwrap();
        assert!(
            checks
                .run(Site::Yandere, 3, async { Ok(report(Site::Yandere)) })
                .await
                .is_ok()
        );
        assert_eq!(
            checks
                .run(Site::Yandere, 3, async { Ok(report(Site::Yandere)) })
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
    }
    #[tokio::test]
    async fn pending_request_is_dropped_on_cancel_and_other_site_stays_independent() {
        struct DropFlag(Arc<AtomicBool>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let checks = IdentityChecks::new().unwrap();
        let entered = Notify::new();
        let dropped = Arc::new(AtomicBool::new(false));
        let (result, ()) = tokio::join!(
            checks.run(Site::Yandere, 1, async {
                let _flag = DropFlag(dropped.clone());
                entered.notify_one();
                std::future::pending::<Result<CheckReport, AppError>>().await
            }),
            async {
                entered.notified().await;
                checks.cancel(Site::Konachan, 1).await.unwrap();
                assert!(!dropped.load(Ordering::SeqCst));
                checks.cancel(Site::Yandere, 1).await.unwrap();
            }
        );
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert!(dropped.load(Ordering::SeqCst));
        assert!(
            checks
                .run(Site::Yandere, 2, async { Ok(report(Site::Yandere)) })
                .await
                .is_ok()
        );
    }
    #[tokio::test]
    async fn newer_attempt_invalidates_pending_old_request_without_parallel_network() {
        let checks = IdentityChecks::new().unwrap();
        let entered = Notify::new();
        let polled = AtomicBool::new(false);
        let (old, new) = tokio::join!(
            checks.run(Site::Yandere, 1, async {
                entered.notify_one();
                std::future::pending::<Result<CheckReport, AppError>>().await
            }),
            async {
                entered.notified().await;
                checks
                    .run(Site::Yandere, 2, async {
                        polled.store(true, Ordering::SeqCst);
                        Ok(report(Site::Yandere))
                    })
                    .await
            }
        );
        assert_eq!(old.unwrap_err().code, "cancelled");
        assert_eq!(new.unwrap_err().code, "busy");
        assert!(!polled.load(Ordering::SeqCst));
        assert!(
            checks
                .run(Site::Yandere, 3, async { Ok(report(Site::Yandere)) })
                .await
                .is_ok()
        );
    }
    #[tokio::test]
    #[ignore = "需要显式联网，只使用不存在账号和人工占位密码验证拒绝契约"]
    async fn deployed_missing_user_is_rejected_by_rust_transport() {
        let mut raw = input();
        raw.username = "codex_contract_missing_7b82_20261012".into();
        let result = IdentityChecks::new().unwrap().check(raw, 1).await;
        assert_eq!(result.unwrap_err().code, "credentials_rejected");
    }
}
