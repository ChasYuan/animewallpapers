//! 模拟源站仅回应固定账号API；登录、解析、分页、持久队列与读回均走生产分发。
use super::*;
use std::{
    collections::BTreeMap,
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::Receiver,
    },
    time::Duration,
};

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "desktop-account-api-{}-{}",
            std::process::id(),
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

struct State {
    user: u64,
    votes: BTreeMap<u64, i32>,
    writes: usize,
    submissions: usize,
    reads: usize,
    fault: Option<&'static str>,
    write_fault: Option<&'static str>,
    lose_reply: bool,
    unvoted_mismatch: bool,
}
struct Api {
    endpoint: reqwest::Url,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Api {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint =
            reqwest::Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let state = Arc::new(Mutex::new(State {
            user: 7,
            votes: (950..=1000).map(|id| (id, 3)).collect(),
            writes: 0,
            submissions: 0,
            reads: 0,
            fault: None,
            write_fault: None,
            lose_reply: false,
            unvoted_mismatch: false,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let s = state.clone();
        let ending = stop.clone();
        let thread = std::thread::spawn(move || {
            while !ending.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => serve(stream, &s),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
        });
        Self {
            endpoint,
            state,
            stop,
            thread: Some(thread),
        }
    }
}
impl Drop for Api {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) {
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read_exact(&mut byte).is_err() {
            return;
        }
        header.push(byte[0]);
        assert!(header.len() < 8192);
    }
    let header = String::from_utf8(header).unwrap();
    let lower = header.to_lowercase();
    assert!(!lower.contains("cookie:") && !lower.contains("authorization:"));
    let mut first = header.lines().next().unwrap().split_whitespace();
    let method = first.next().unwrap();
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{}", first.next().unwrap())).unwrap();
    let length: usize = lower
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .unwrap_or("0")
        .trim()
        .parse()
        .unwrap();
    assert!(length <= 16384);
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    let form: BTreeMap<_, _> = reqwest::Url::parse(&format!(
        "http://127.0.0.1/?{}",
        std::str::from_utf8(&body).unwrap()
    ))
    .unwrap()
    .query_pairs()
    .map(|(k, v)| (k.into_owned(), v.into_owned()))
    .collect();
    let query: BTreeMap<_, _> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert!(
        !query.contains_key("login")
            && !query.contains_key("password_hash")
            && !query.contains_key("password")
    );
    let mut state = state.lock().unwrap();
    if state.fault == Some("network") {
        return;
    }
    let mut status = "200 OK";
    let mut extra = "";
    let reply = if url.path() == "/user/check.json" {
        assert_eq!(method, "POST");
        assert_eq!(form.get("username").unwrap(), "synthetic");
        assert_eq!(form.get("password").unwrap(), "synthetic_not_a_secret");
        json!({"success":true,"response":"success","exists":true,"id":state.user,"name":"synthetic","pass_hash":"a".repeat(40)})
    } else {
        assert_eq!(form.get("login").unwrap(), "synthetic");
        assert_eq!(form.get("password_hash").unwrap(), &"a".repeat(40));
        let fault = if url.path() == "/post/vote.json" {
            state.submissions += 1;
            state.write_fault.or(state.fault)
        } else {
            state.fault
        };
        if let Some(fault) = fault {
            match fault {
                "challenge" => {
                    status = "401 Unauthorized";
                    extra = "cf-mitigated: challenge\r\n";
                }
                "expired" => status = "401 Unauthorized",
                "rate_limited" => status = "429 Too Many Requests",
                _ => panic!("unknown fixture fault"),
            }
            json!({"success":false})
        } else if url.path() == "/post/vote.json" {
            assert_eq!(method, "POST");
            let id = form["id"].parse::<u64>().unwrap();
            let score = form["score"].parse::<i32>().unwrap();
            assert!((0..=3).contains(&score));
            state.votes.insert(id, score);
            state.writes += 1;
            if std::mem::take(&mut state.lose_reply) {
                return;
            }
            json!({"success":true})
        } else {
            assert_eq!(method, "GET");
            assert_eq!(url.path(), "/post.json");
            state.reads += 1;
            assert_eq!(query["api_version"], "2");
            assert_eq!(query["include_votes"], "1");
            let tags = &query["tags"];
            let id = tags
                .split_whitespace()
                .find_map(|s| s.strip_prefix("id:"))
                .map(|id| id.parse::<u64>().unwrap());
            let score = tags
                .split_whitespace()
                .find_map(|s| s.strip_prefix("vote:"))
                .map(|s| s.split(':').next().unwrap().parse::<i32>().unwrap());
            let unvoted = tags.contains("-vote:synthetic");
            let limit = query["limit"].parse::<usize>().unwrap();
            let page = query["page"].parse::<usize>().unwrap();
            let ids: Vec<_> = (900..=1000)
                .rev()
                .filter(|key| {
                    id.is_none_or(|id| id == *key)
                        && score.is_none_or(|score| state.votes.get(key) == Some(&score))
                        && (!unvoted
                            || (!state.unvoted_mismatch
                                && state.votes.get(key).copied().unwrap_or(0) == 0))
                })
                .skip((page - 1) * limit)
                .take(limit)
                .collect();
            let mut votes = serde_json::Map::new();
            for id in &ids {
                if let Some(score @ 1..=3) = state.votes.get(id) {
                    votes.insert(id.to_string(), json!(score));
                }
            }
            json!({"posts":ids.iter().map(|id|json!({"id":id,"width":1200,"height":900,"author":"synthetic", "score":5,"rating":"s","tags":"blue",
                "preview_url":"https://assets.yande.re/data/preview/aa/bb/aabbccddeeff00112233445566778899.jpg"})).collect::<Vec<_>>(),"tags":{},"votes":votes})
        }
    };
    let bytes = serde_json::to_vec(&reply).unwrap();
    drop(state);
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(&bytes);
}

struct Fixture {
    worker: Worker,
    events: Receiver<webpages::Event>,
    api: Api,
    generation: AtomicU64,
    cleanups: AtomicU64,
}
impl Fixture {
    fn restart_account(
        &mut self,
        directory: &Directory,
        wallet: Arc<crate::login_persistence::TestWallet>,
    ) {
        self.worker.identity_checks = crate::providers::identity::IdentityChecks::with_test_client(
            reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap(),
        );
        self.worker.accounts =
            crate::providers::account_read::AccountReader::new(self.worker.storage.clone());
        self.worker.persistence =
            crate::login_persistence::LoginPersistence::electron(directory.0.clone())
                .with_wallet(wallet);
    }
    fn new(directory: &Directory) -> Self {
        let mut worker = super::download_tests::worker(&directory.0);
        worker.identity_checks = crate::providers::identity::IdentityChecks::with_test_client(
            reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap(),
        );
        let (tx, events) = std::sync::mpsc::sync_channel(8);
        worker.webpages = webpages::Webpages::new(true, tx);
        Self {
            worker,
            events,
            api: Api::new(),
            generation: AtomicU64::new(0),
            cleanups: AtomicU64::new(0),
        }
    }
    async fn call(&self, command: &str, mut args: Value) -> Result<Value, AppError> {
        if args.get("generation") == Some(&Value::Null) {
            args["generation"] = json!(self.generation.fetch_add(1, Ordering::Relaxed) + 1);
        }
        let command = serde_json::from_value(json!({"command":command,"args":args})).unwrap();
        let work = async {
            let pending = self.worker.dispatch(command);
            tokio::pin!(pending);
            loop {
                tokio::select! {
                    result=&mut pending=>return result.map(|(value,body)|{assert!(body.is_empty());value}),
                    _=tokio::time::sleep(Duration::from_millis(1))=>{
                        while let Ok(event)=self.events.try_recv() {
                            assert_eq!(event.name,"webpage_read"); assert_eq!(event.request.site,Site::Yandere);
                            assert_eq!(event.request.url,"https://yande.re/user/logout");
                            self.cleanups.fetch_add(1,Ordering::Relaxed);
                            let mut reply=serde_json::to_value(event.request).unwrap();
                            reply["kind"]=json!("ready"); reply["html"]=json!("");
                            self.worker.webpages.resolve(serde_json::from_value(reply).unwrap()).unwrap();
                        }
                    }
                }
            }
        };
        crate::providers::account_api_test_endpoint::scope(
            self.api.endpoint.clone(),
            tokio::time::timeout(Duration::from_secs(5), work),
        )
        .await
        .unwrap()
    }
    async fn login(&self) -> u64 {
        let status=self.call("connect_account_read",json!({"input":{"site":"yandere","username":"synthetic","password":"synthetic_not_a_secret"},"generation":null,"remember":false})).await.unwrap();
        assert_eq!(status["identity"]["applicationLogin"], true);
        status["sessionGeneration"].as_u64().unwrap()
    }
    async fn review(&self, session: u64, target: i32) -> Value {
        self.call("review_account_vote",json!({"query":{"site":"yandere","sessionGeneration":session,"postId":999,"targetVote":target},"generation":null})).await.unwrap()
    }
    async fn confirm(&self, session: u64, review: &Value) -> Result<Value, AppError> {
        self.call("confirm_account_vote",json!({"query":{"site":"yandere","sessionGeneration":session,"reviewId":review["reviewId"],"confirmedPostId":999},"generation":null})).await
    }
    async fn mirror(&self, session: u64) -> Value {
        self.call("get_account_mirror",json!({"query":{"site":"yandere","sessionGeneration":session,"rating":"all","before":null}})).await.unwrap()
    }

    async fn availability(&self, session: u64, post: u64) -> String {
        self.call(
            "get_account_vote_availability",
            json!({"query":{"site":"yandere","sessionGeneration":session,"postId":post}}),
        )
        .await
        .unwrap()["availability"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

#[tokio::test]
async fn api_wallet_remember_restart_offline_logout_and_memory_fallback() {
    let directory = Directory::new();
    let wallet = Arc::new(crate::login_persistence::TestWallet::default());
    let mut f = Fixture::new(&directory);
    f.restart_account(&directory, wallet.clone());
    // 旧凭据标记既不读取也不转换／清理。
    let legacy = directory.0.join("remember-login.enabled");
    std::fs::write(&legacy, b"123").unwrap();
    let marker = directory.0.join("electron-api-login-v1.enabled");
    let login = json!({"input":{"site":"yandere","username":"synthetic","password":"synthetic_not_a_secret"},"generation":10,"remember":true});
    let status = f.call("connect_account_read", login.clone()).await.unwrap();
    assert_eq!(status["identity"]["remoteUserId"], 7);
    assert_eq!(std::fs::read(&marker).unwrap(), b"7");
    for _ in 0..2 {
        // 丢弃全部内存许可，复用持久钱包和非秘密标记。
        f.restart_account(&directory, wallet.clone());
        let status = f
            .call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap();
        assert_eq!(status["identity"]["remoteUserId"], 7);
        assert_eq!(status["sessionGeneration"], 1);
    }
    f.restart_account(&directory, wallet.clone());
    wallet.unavailable.store(true, Ordering::Relaxed);
    assert!(
        f.call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap()["identity"]
            .is_null()
    );
    assert!(marker.exists());
    wallet.unavailable.store(false, Ordering::Relaxed);
    for fault in ["network", "challenge"] {
        f.restart_account(&directory, wallet.clone());
        f.api.state.lock().unwrap().fault = Some(fault);
        assert!(
            f.call("get_account_read_status", json!({"site":"yandere"}))
                .await
                .unwrap()["identity"]
                .is_null()
        );
        assert!(marker.exists());
        let reads = f.api.state.lock().unwrap().reads;
        f.api.state.lock().unwrap().fault = None;
        assert!(
            f.call("get_account_read_status", json!({"site":"yandere"}))
                .await
                .unwrap()["identity"]
                .is_null()
        );
        assert_eq!(f.api.state.lock().unwrap().reads, reads); // 同次运行不自动重试。
        let retried = f
            .call(
                "restore_account_login",
                json!({"site":"yandere","generation":12}),
            )
            .await
            .unwrap();
        assert_eq!(retried["identity"]["remoteUserId"], 7);
        f.call(
            "cancel_account_read",
            json!({"site":"yandere","generation":12}),
        )
        .await
        .unwrap();
        assert!(marker.exists());
        assert!(
            f.call("get_account_read_status", json!({"site":"yandere"}))
                .await
                .unwrap()["identity"]
                .is_null()
        );
    }
    f.restart_account(&directory, wallet.clone());
    assert_eq!(
        f.call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap()["identity"]["remoteUserId"],
        7
    );
    wallet.unavailable.store(true, Ordering::Relaxed);
    assert_eq!(
        f.call(
            "disconnect_account_read",
            json!({"site":"yandere","generation":20})
        )
        .await
        .unwrap_err()
        .code,
        "secure_storage_unavailable"
    );
    assert!(!marker.exists());
    f.restart_account(&directory, wallet.clone());
    assert!(
        f.call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap()["identity"]
            .is_null()
    );
    // 钱包不可用时认证仍能成功，但不会留下恢复标记。
    assert_eq!(
        f.call("connect_account_read", login.clone()).await.unwrap()["identity"]["remoteUserId"],
        7
    );
    assert!(!marker.exists());
    assert!(
        !f.call("get_login_persistence_notice", json!({"site":"yandere"}))
            .await
            .unwrap()
            .as_str()
            .unwrap()
            .is_empty()
    );
    wallet.unavailable.store(false, Ordering::Relaxed);
    f.restart_account(&directory, wallet.clone());
    let mut memory = login.clone();
    memory["remember"] = json!(false);
    f.call("connect_account_read", memory).await.unwrap();
    assert!(!marker.exists());
    f.restart_account(&directory, wallet.clone());
    assert!(
        f.call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap()["identity"]
            .is_null()
    );
    assert_eq!(std::fs::read(legacy).unwrap(), b"123");
    f.call("connect_account_read", login.clone()).await.unwrap();
    f.call(
        "cancel_account_read",
        json!({"site":"yandere","generation":10}),
    )
    .await
    .unwrap();
    assert!(!marker.exists());
    f.restart_account(&directory, wallet.clone());
    f.call("connect_account_read", login).await.unwrap();
    f.restart_account(&directory, wallet);
    f.api.state.lock().unwrap().user = 8;
    assert!(
        f.call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap()["identity"]
            .is_null()
    );
    assert!(!marker.exists());
    assert_eq!(f.api.state.lock().unwrap().writes, 0);
}

#[tokio::test]
async fn yandere_api_login_collection_continuation_and_all_scores_use_production_dispatch() {
    let directory = Directory::new();
    let f = Fixture::new(&directory);
    let session = f.login().await;
    assert_eq!(f.cleanups.load(Ordering::Relaxed), 1);
    let first = f
        .call(
            "refresh_account_mirror",
            json!({"site":"yandere","sessionGeneration":session,"generation":null}),
        )
        .await
        .unwrap();
    assert_eq!(first["progress"]["seen"], 48);
    assert_eq!(first["canContinue"], true);
    let rest = f
        .call(
            "continue_account_mirror",
            json!({"site":"yandere","sessionGeneration":session,"generation":null}),
        )
        .await
        .unwrap();
    assert_eq!(rest["progress"]["seen"], 51);
    assert_eq!(rest["progress"]["state"], "complete");
    for target in [0, 1, 2, 3] {
        #[cfg(feature = "account-write")]
        if target == 1 || target == 2 {
            continue;
        }
        let review = f.review(session, target).await;
        let receipt = f.confirm(session, &review).await.unwrap();
        assert_eq!(receipt["outcome"], "confirmed");
        let vote=f.call("probe_account_post",json!({"query":{"site":"yandere","sessionGeneration":session,"postId":999},"generation":null})).await.unwrap();
        assert_eq!(vote["observation"]["score"], target);
        if target == 0 {
            assert_eq!(vote["observation"]["outcome"], "unvotedConfirmed");
        }
        let mirror = f.mirror(session).await;
        let item = mirror["page"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["postId"] == 999);
        if target == 3 {
            assert!(item.is_some());
        } else {
            assert!(item.is_none());
        }
        assert!(f.confirm(session, &review).await.is_err());
    }
    assert_eq!(
        f.api.state.lock().unwrap().writes,
        if cfg!(feature = "account-write") {
            2
        } else {
            4
        }
    );
    assert_eq!(f.cleanups.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn yandere_api_lost_write_receipt_recovers_read_only_and_account_switch_never_replays() {
    let directory = Directory::new();
    let f = Fixture::new(&directory);
    let session = f.login().await;
    let review = f.review(session, 0).await;
    f.api.state.lock().unwrap().lose_reply = true;
    let receipt = f.confirm(session, &review).await;
    assert!(
        receipt.is_err()
            || receipt
                .as_ref()
                .is_ok_and(|value| value["outcome"] != "confirmed")
    );
    assert_eq!(f.api.state.lock().unwrap().writes, 1);
    let history=f.call("get_account_sync_history",json!({"query":{"site":"yandere","sessionGeneration":session,"after":null,"confirmedOnly":false}})).await.unwrap();
    let id = history["page"]["items"][0]["operationId"].clone();
    let remote_votes = f.api.state.lock().unwrap().votes.clone();
    drop(f);
    let f = Fixture::new(&directory);
    f.api.state.lock().unwrap().votes = remote_votes;
    let session = f.login().await;
    let pending=f.call("get_account_sync_history",json!({"query":{"site":"yandere","sessionGeneration":session,"after":null,"confirmedOnly":false}})).await.unwrap();
    assert_eq!(pending["page"]["items"][0]["operationId"], id);
    assert_eq!(pending["page"]["items"][0]["state"], "unknown");
    if !cfg!(feature = "account-write") {
        assert_eq!(f.availability(session, 999).await, "readbackRequired");
        assert_eq!(f.availability(session, 998).await, "ready");
    }
    let reads = f.api.state.lock().unwrap().reads;
    assert_eq!(f.call("review_account_vote",json!({"query":{"site":"yandere","sessionGeneration":session,"postId":999,"targetVote":3},"generation":null})).await.unwrap_err().code,"sync_unresolved");
    assert_eq!(f.api.state.lock().unwrap().reads, reads);
    assert_eq!(f.api.state.lock().unwrap().submissions, 0);
    let checked=f.call("inspect_account_sync",json!({"query":{"site":"yandere","sessionGeneration":session,"operationId":id},"generation":null})).await.unwrap();
    assert_eq!(checked["outcome"], "confirmed");
    if !cfg!(feature = "account-write") {
        assert_eq!(f.availability(session, 999).await, "ready");
    }
    assert_eq!(f.api.state.lock().unwrap().submissions, 0);
    f.api.state.lock().unwrap().user = 8;
    let other = f.login().await;
    if !cfg!(feature = "account-write") {
        assert_eq!(f.availability(other, 999).await, "ready");
    }
    assert!(f.call("inspect_account_sync",json!({"query":{"site":"yandere","sessionGeneration":other,"operationId":id},"generation":null})).await.is_err());
    assert!(f.confirm(session, &review).await.is_err());
    assert_eq!(f.api.state.lock().unwrap().submissions, 0);
}

#[tokio::test]
async fn yandere_api_write_challenge_keeps_unknown_and_read_only_recovery_never_resubmits() {
    let directory = Directory::new();
    let f = Fixture::new(&directory);
    let session = f.login().await;
    let review = f.review(session, 0).await;
    f.api.state.lock().unwrap().write_fault = Some("challenge");
    assert_eq!(
        f.confirm(session, &review).await.unwrap_err().code,
        "challenge"
    );
    assert_eq!(f.api.state.lock().unwrap().submissions, 1);
    assert_eq!(f.api.state.lock().unwrap().writes, 0);
    let status = f
        .call("get_account_read_status", json!({"site":"yandere"}))
        .await
        .unwrap();
    assert!(!status["identity"].is_null());
    f.api.state.lock().unwrap().write_fault = None;
    let history=f.call("get_account_sync_history",json!({"query":{"site":"yandere","sessionGeneration":session,"after":null,"confirmedOnly":false}})).await.unwrap();
    assert_eq!(history["page"]["items"][0]["state"], "unknown");
    let id = &history["page"]["items"][0]["operationId"];
    let checked=f.call("inspect_account_sync",json!({"query":{"site":"yandere","sessionGeneration":session,"operationId":id},"generation":null})).await.unwrap();
    assert_eq!(checked["outcome"], "retryRequired");
    if !cfg!(feature = "account-write") {
        assert_eq!(f.availability(session, 999).await, "ready");
    }
    assert_eq!(f.api.state.lock().unwrap().submissions, 1);
}

#[tokio::test]
async fn yandere_api_changed_collection_boundary_preserves_mirror_and_requires_explicit_restart() {
    let directory = Directory::new();
    let f = Fixture::new(&directory);
    let session = f.login().await;
    f.call(
        "refresh_account_mirror",
        json!({"site":"yandere","sessionGeneration":session,"generation":null}),
    )
    .await
    .unwrap();
    let before = f.mirror(session).await;
    f.api.state.lock().unwrap().votes.insert(999, 0);
    let error = f
        .call(
            "continue_account_mirror",
            json!({"site":"yandere","sessionGeneration":session,"generation":null}),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, "collection_changed");
    let after = f.mirror(session).await;
    assert_eq!(before["page"]["items"], after["page"]["items"]);
    let status = f
        .call("get_account_read_status", json!({"site":"yandere"}))
        .await
        .unwrap();
    assert_eq!(status["canContinue"], false);
    assert!(!status["identity"].is_null());
    assert_eq!(f.api.state.lock().unwrap().submissions, 0);
}

#[tokio::test]
async fn yandere_api_challenge_preserves_identity_expiry_revokes_and_unvoted_requires_full_proof() {
    let directory = Directory::new();
    let f = Fixture::new(&directory);
    let session = f.login().await;
    f.api.state.lock().unwrap().votes.insert(999, 0);
    f.api.state.lock().unwrap().unvoted_mismatch = true;
    assert!(f.call("probe_account_post",json!({"query":{"site":"yandere","sessionGeneration":session,"postId":999},"generation":null})).await.is_err());
    f.api.state.lock().unwrap().unvoted_mismatch = false;
    for fault in ["challenge", "rate_limited", "expired"] {
        f.api.state.lock().unwrap().fault = Some(fault);
        let error = f
            .call(
                "refresh_account_mirror",
                json!({"site":"yandere","sessionGeneration":session,"generation":null}),
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            if fault == "expired" {
                "credentials_rejected"
            } else {
                fault
            }
        );
        let status = f
            .call("get_account_read_status", json!({"site":"yandere"}))
            .await
            .unwrap();
        assert_eq!(status["identity"].is_null(), fault == "expired");
    }
    assert_eq!(f.api.state.lock().unwrap().writes, 0);
}
