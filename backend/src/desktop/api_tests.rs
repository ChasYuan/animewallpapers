use super::*;
use std::time::Duration;

#[tokio::test]
async fn konachan_prepared_api_votes_reuse_queue_readback_and_unknown_recovery_without_dom() {
    struct Remote {
        score: i32,
        writes: usize,
        lose_receipt: bool,
    }
    let root = std::env::temp_dir().join(format!(
        "desktop-k-vote-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let mut worker = super::download_tests::worker(&root);
    let (sender, incoming) = std::sync::mpsc::sync_channel(8);
    worker.webpages = webpages::Webpages::new(true, sender)
        .with_api_reads(true)
        .with_api_votes(true);
    let remote = Mutex::new(Remote {
        score: 0,
        writes: 0,
        lose_receipt: false,
    });
    async fn call(
        worker: &Worker,
        incoming: &std::sync::mpsc::Receiver<webpages::Event>,
        remote: &Mutex<Remote>,
        command: &str,
        args: Value,
    ) -> Result<Value, AppError> {
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        let request = async {
            let result = worker
                .dispatch(serde_json::from_value(json!({"command":command,"args":args})).unwrap())
                .await;
            let _ = stop.send(());
            result.map(|(value, body)| {
                assert!(body.is_empty());
                value
            })
        };
        let serve = async {
            loop {
                tokio::select! {biased; _=&mut stopped=>break, _=tokio::time::sleep(Duration::from_millis(1))=>{
                    while let Ok(event)=incoming.try_recv(){
                        if event.name=="api_cancel"{continue;}
                        assert!(matches!(event.name,"api_login"|"api_read"|"api_vote"),"业务不能进入DOM");
                        let mut state=remote.lock().unwrap();
                        let url=reqwest::Url::parse(&event.request.url).unwrap();
                        let mut kind="ready";
                        let body=if event.name=="api_vote" {
                            let vote=serde_json::to_value(&event.request.vote).unwrap();
                            assert_eq!(vote["accountId"],7);assert_eq!(vote["sessionGeneration"],10);
                            assert_eq!(vote["postId"],8);assert_eq!(vote["baseVote"],state.score);
                            state.score=vote["targetVote"].as_i64().unwrap() as i32;state.writes+=1;
                            if state.lose_receipt{state.lose_receipt=false;kind="network";Value::Null}else{json!({"success":true})}
                        } else if url.path()=="/user/check.json" {
                            json!({"success":true,"response":"success","exists":true,"id":7,"name":"fixture"})
                        } else if url.path()=="/user.json" {json!([{"id":7,"name":"fixture"}])}
                        else {
                            assert_eq!(url.path(),"/post.json");
                            let tags=url.query_pairs().find(|(key,_)|key=="tags").unwrap().1.into_owned();
                            let include=if tags.contains("-vote:"){state.score==0}
                                else if let Some(score)=tags.split("vote:").nth(1).and_then(|value|value.split(':').next()).and_then(|value|value.parse::<i32>().ok()){score==state.score}
                                else{true};
                            json!({"posts":if include {vec![json!({"id":8,"width":800,"height":600,"author":"fixture","score":9,"rating":"s","tags":"landscape",
                                "preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"})]}else{vec![]},"tags":{"landscape":"general"}})
                        };
                        let mut response=serde_json::to_value(&event.request).unwrap();
                        response["kind"]=json!(kind);response["body"]=json!(if kind=="ready"{body.to_string()}else{String::new()});
                        worker.webpages.resolve_api(serde_json::from_value(response).unwrap()).unwrap();
                    }
                }}
            }
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            let (result, ()) = tokio::join!(request, serve);
            result
        })
        .await
        .unwrap()
    }
    call(&worker,&incoming,&remote,"connect_account_read",json!({"input":{"site":"konachan","username":"fixture","password":"synthetic"},"generation":10,"remember":false})).await.unwrap();
    let mut generation = 11;
    let targets = vec![3, 2, 1, 0];
    for target in targets {
        let review=call(&worker,&incoming,&remote,"review_account_vote",json!({"query":{"site":"konachan","sessionGeneration":10,"postId":8,"targetVote":target},"generation":generation})).await.unwrap();
        generation += 1;
        let receipt=call(&worker,&incoming,&remote,"confirm_account_vote",json!({"query":{"site":"konachan","sessionGeneration":10,"reviewId":review["reviewId"],"confirmedPostId":8},"generation":generation})).await.unwrap();
        generation += 1;
        assert_eq!(receipt["outcome"], "confirmed");
        assert_eq!(remote.lock().unwrap().score, target);
    }
    let review=call(&worker,&incoming,&remote,"review_account_vote",json!({"query":{"site":"konachan","sessionGeneration":10,"postId":8,"targetVote":3},"generation":generation})).await.unwrap();
    generation += 1;
    remote.lock().unwrap().lose_receipt = true;
    let result=call(&worker,&incoming,&remote,"confirm_account_vote",json!({"query":{"site":"konachan","sessionGeneration":10,"reviewId":review["reviewId"],"confirmedPostId":8},"generation":generation})).await;
    generation += 1;
    assert!(result.is_err() || result.unwrap()["outcome"] != "confirmed");
    let history=call(&worker,&incoming,&remote,"get_account_sync_history",json!({"query":{"site":"konachan","sessionGeneration":10,"after":null,"confirmedOnly":false}})).await.unwrap();
    let item = history["page"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["state"] == "unknown")
        .unwrap();
    assert_eq!(item["state"], "unknown");
    let writes = remote.lock().unwrap().writes;
    let checked=call(&worker,&incoming,&remote,"inspect_account_sync",json!({"query":{"site":"konachan","sessionGeneration":10,"operationId":item["operationId"]},"generation":generation})).await.unwrap();
    assert_eq!(checked["outcome"], "confirmed");
    assert_eq!(
        remote.lock().unwrap().writes,
        writes,
        "未知回执只读恢复不得重发"
    );
    drop(worker);
    crate::platform::files::remove_test_dir(&root);
}

#[tokio::test]
async fn konachan_wallet_dispatch_restores_only_through_session_api_and_rechecks_saved_id() {
    let root = std::env::temp_dir().join(format!(
        "desktop-k-wallet-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let mut worker = super::download_tests::worker(&root);
    let wallet = Arc::new(crate::login_persistence::TestWallet::default());
    let (events, incoming) = std::sync::mpsc::sync_channel(8);
    worker.webpages = webpages::Webpages::new(true, events).with_api_reads(true);
    worker.persistence = crate::login_persistence::LoginPersistence::electron(root.clone())
        .with_wallet(wallet.clone());
    async fn authenticate(
        worker: &Worker,
        incoming: &std::sync::mpsc::Receiver<webpages::Event>,
        command: Value,
        id: u64,
    ) -> Result<Value, AppError> {
        let request = worker.dispatch(serde_json::from_value(command).unwrap());
        let reply = async {
            let event = tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    if let Ok(event) = incoming.try_recv() {
                        break event;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert_eq!(event.name, "api_login");
            assert_eq!(event.request.site, Site::Konachan);
            assert_eq!(event.request.url, "https://konachan.com/user/check.json");
            let input: Value = serde_json::from_slice(event.login_body.as_ref().unwrap()).unwrap();
            assert_eq!(input["username"], "synthetic");
            worker.webpages.resolve_api(serde_json::from_value(json!({"rid":event.request.rid,"site":"konachan","url":event.request.url,"generation":event.request.generation,
                "kind":"ready","body":json!({"success":true,"response":"success","exists":true,"id":id,"name":"synthetic"}).to_string()})).unwrap()).unwrap();
        };
        let (result, ()) = tokio::join!(request, reply);
        result.map(|(value, body)| {
            assert!(body.is_empty());
            value
        })
    }
    let result=authenticate(&worker,&incoming,json!({"command":"connect_account_read","args":{"input":{"site":"konachan","username":"synthetic","password":"synthetic-test-only"},"generation":10,"remember":true}}),7).await.unwrap();
    assert_eq!(result["identity"]["remoteUserId"], 7);
    for id in [7, 8] {
        worker.accounts =
            crate::providers::account_read::AccountReader::new(worker.storage.clone());
        worker.identity_checks = crate::providers::identity::IdentityChecks::new().unwrap();
        worker.persistence = crate::login_persistence::LoginPersistence::electron(root.clone())
            .with_wallet(wallet.clone());
        let status = authenticate(
            &worker,
            &incoming,
            json!({"command":"get_account_read_status","args":{"site":"konachan"}}),
            id,
        )
        .await
        .unwrap();
        if id == 7 {
            assert_eq!(status["identity"]["remoteUserId"], 7);
        } else {
            assert!(status["identity"].is_null());
        }
    }
    assert!(!worker.persistence.remembered(Site::Konachan));
    assert!(incoming.try_recv().is_err());
    crate::platform::files::remove_test_dir(&root);
}

fn fixture() -> Vec<u8> {
    include_bytes!("../../fixtures/yandere-api-v2-page1.json").to_vec()
}

#[tokio::test]
async fn yandere_api_pages_keep_tag_types_pagination_and_cancelled_resource_permissions() {
    let resources = Arc::new(Resources::new().unwrap());
    let spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
    let fetch = |spec| {
        crate::providers::parse_body(
            fixture(),
            spec,
            ConnectionPath::Api,
            resources.parsers.clone(),
        )
    };
    let first =
        crate::read_list_posts_using(spec.clone(), Mode::Live, 1, None, None, &resources, fetch)
            .await
            .unwrap();
    assert_eq!(first.connection, ConnectionPath::Api);
    assert_eq!(first.fallback_reason, None);
    assert!(!first.posts[0].tag_types.is_empty());
    let token = first.posts[0].preview_token.clone();
    let mut next_spec = spec.clone();
    next_spec.page = 2;
    let next = crate::read_list_posts_using(
        next_spec.clone(),
        Mode::Live,
        1,
        Some(2),
        Some(vec![token.clone()]),
        &resources,
        |spec| {
            crate::providers::parse_body(
                include_bytes!("../../fixtures/yandere-api-v2-page2.json").to_vec(),
                spec,
                ConnectionPath::Api,
                resources.parsers.clone(),
            )
        },
    )
    .await
    .unwrap();
    assert_eq!(next.connection, ConnectionPath::Api);
    assert_ne!(next.posts[0].post_id, first.posts[0].post_id);
    assert!(resources.trusted_post(&token).is_ok());
    // 取消某次续页请求代次(3)不能把原资源代次(1)永久封杀，后续新请求代次(4)仍可继续加载。
    resources.cancel_list_request(3).unwrap();
    assert_eq!(
        crate::read_list_posts_using(
            next_spec.clone(),
            Mode::Live,
            1,
            Some(3),
            Some(vec![token.clone()]),
            &resources,
            |_| async { panic!("取消的请求代次不能发起API请求") },
        )
        .await
        .err()
        .unwrap()
        .code,
        "cancelled"
    );
    let retried = crate::read_list_posts_using(
        next_spec,
        Mode::Live,
        1,
        Some(4),
        Some(vec![token.clone()]),
        &resources,
        |spec| {
            crate::providers::parse_body(
                include_bytes!("../../fixtures/yandere-api-v2-page2.json").to_vec(),
                spec,
                ConnectionPath::Api,
                resources.parsers.clone(),
            )
        },
    )
    .await
    .unwrap();
    assert!(!retried.posts.is_empty());
    assert!(resources.trusted_post(&token).is_ok());
    let (finish, pending) = tokio::sync::oneshot::channel::<()>();
    let reading =
        crate::read_list_posts_using(spec, Mode::Live, 5, Some(5), None, &resources, |_| async {
            let _ = pending.await;
            Err(AppError::network())
        });
    let cancelled = async {
        tokio::task::yield_now().await;
        resources.cancel_list_request(5).unwrap();
        drop(finish);
    };
    let (result, _) = tokio::join!(reading, cancelled);
    assert_eq!(result.err().unwrap().code, "cancelled");
}

#[test]
fn api_queries_preserve_legacy_random_and_popular_without_webpage_routes() {
    use crate::core::query::{Discovery, Sort};
    let mut spec = SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24);
    spec.discovery = Discovery::Random {};
    let random = crate::providers::live_spec(&spec).unwrap();
    assert_eq!(random.sort, Sort::Random);
    let url = crate::providers::typed_api_url(crate::providers::list_url(&random).unwrap());
    assert_eq!(url.path(), "/post.json");
    assert!(
        url.query_pairs()
            .any(|(k, v)| k == "tags" && v.contains("order:random"))
    );
    assert!(
        url.query_pairs()
            .any(|(k, v)| k == "include_tags" && v == "1")
    );
    spec.page = 2;
    assert!(crate::providers::live_spec(&spec).is_err());
    spec.page = 1;
    spec.limit = 40;
    spec.discovery = Discovery::Recent { hours: 24 };
    let popular = crate::providers::live_spec(&spec).unwrap();
    assert_eq!(
        crate::providers::popular::url(&popular).unwrap().as_str(),
        "https://yande.re/post/popular_recent.json?period=1d"
    );
    let page = crate::providers::popular::parse(
        include_bytes!("../../fixtures/yandere-popular-recent.json"),
        &popular,
    )
    .unwrap();
    assert_eq!(page.connection, ConnectionPath::Api);
    assert_eq!(page.has_next, Some(false));
    assert!(
        page.posts
            .iter()
            .all(|p| p.post.content_rating == ContentRating::Safe)
    );
}

#[tokio::test]
async fn yandere_http_failures_never_start_dom_requests_or_grant_account_permission() {
    let root = std::env::temp_dir().join(format!(
        "desktop-api-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let storage = Storage::start(root.clone()).unwrap();
    let (events, incoming) = std::sync::mpsc::sync_channel(8);
    // 指向不能监听的零端口代理，不解析或连接源站，也不依赖本机监听权限。
    let mut resources = Resources::new().unwrap();
    resources.client = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all("http://127.0.0.1:0").unwrap())
        .timeout(Duration::from_millis(30))
        .build()
        .unwrap();
    let worker = Worker {
        bootstrap: root.clone(),
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        selection: None,
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        _profile_guard: None,
        webpages: webpages::Webpages::new(true, events),
        accounts: crate::providers::account_read::AccountReader::new(storage.clone()),
        identity_checks: crate::providers::identity::IdentityChecks::new().unwrap(),
        persistence: crate::login_persistence::LoginPersistence::electron(root.clone()),
        directory: root.clone(),
        export_directory: crate::favorite_export::FavoriteExportDirectory::default(),
        imports: favorites::Imports::default(),
        downloads: Arc::new(crate::downloads::manager::Downloads::new(
            storage.clone(),
            root.join("saved-previews"),
        )),
        storage,
        resources: Arc::new(resources),
        streams: Mutex::new(Streams {
            next: 0,
            entries: HashMap::new(),
        }),
    };
    let mut commands = Vec::new();
    for (i, connection) in ["auto", "api", "webpage"].into_iter().enumerate() {
        commands.push(json!({"command":"list_posts","args":{
            "spec":{"site":"yandere","rating":"all","page":1,"limit":24},
            "mode":"live","connection":connection,"generation":i+1
        }}));
        commands.push(json!({"command":"reopen_saved_post","args":{
            "key":{"site":"yandere","postId":1270288},
            "mode":"live","connection":connection,"generation":i+1
        }}));
        commands.push(json!({"command":"suggest_tags","args":{"query":{
            "site":"yandere","prefix":"tat","mode":"live","connection":connection,"generation":i+1
        }}}));
    }
    commands.push(json!({"command":"list_posts","args":{
        "spec":{"site":"yandere","rating":"all","page":1,"limit":40,"discovery":{"kind":"recent","hours":24}},
        "mode":"live","generation":4
    }}));
    commands
        .push(json!({"command":"get_uploader_profile","args":{"site":"yandere","name":"fixture"}}));
    for command in commands {
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            worker.dispatch(serde_json::from_value(command).unwrap()),
        )
        .await
        .unwrap();
        assert_eq!(result.err().unwrap().code, "network");
        assert!(matches!(
            incoming.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
    }
    assert!(
        worker
            .accounts
            .status(Site::Yandere)
            .await
            .unwrap()
            .identity
            .is_none()
    );
    drop(worker);
    crate::platform::files::remove_test_dir(&root);
}
