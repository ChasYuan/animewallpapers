//! 仅规范化服务替身；不请求源站，不接收凭据，不验证生产认证契约。
use anime_wallpaper::{
    accounts::{
        AccountCollections, CollectionPageEvidence, CollectionPostEvidence, CollectionScan,
    },
    auth::{AccountIdentity, IdentityEvidence, VoteEvidence, VoteObservation, VoteSemantics},
    core::{AppError, ContentRating, Rating, Site},
    storage::{
        Storage, ViewedPost,
        mirror::{MirrorQuery, ScanCoverage, ScanState},
    },
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::oneshot;

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-collections-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn manager(&self) -> Arc<AccountCollections> {
        Arc::new(AccountCollections::new(
            Storage::start(self.0.clone()).unwrap(),
        ))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn identity(site: Site, id: u64) -> AccountIdentity {
    AccountIdentity {
        site,
        remote_user_id: id,
    }
}
fn semantics(site: Site) -> VoteSemantics {
    // 只为故障模拟指定耦合，不把0..3当作两站实测契约。
    VoteSemantics::new(site, vec![0, 1, 2, 3], Some(3)).unwrap()
}
async fn login(manager: &AccountCollections, site: Site, id: u64) {
    let attempt = manager.begin_login(site, Some(id)).await.unwrap();
    manager
        .complete_login(attempt, IdentityEvidence::Authenticated(identity(site, id)))
        .await
        .unwrap();
}
fn query() -> MirrorQuery {
    MirrorQuery {
        rating: Rating::All,
        favorites_only: false,
        before: None,
        limit: 48,
    }
}
fn page(site: Site, id: u64, number: u32, has_next: bool, posts: &[u64]) -> CollectionPageEvidence {
    CollectionPageEvidence {
        account: identity(site, id),
        page: number,
        has_next,
        items: posts
            .iter()
            .map(|&post_id| CollectionPostEvidence {
                post: ViewedPost {
                    site,
                    post_id,
                    width: 800,
                    height: 600,
                    uploader: "模拟投稿者".into(),
                    content_rating: ContentRating::Safe,
                    aggregate_score: 123,
                    tags: vec!["landscape".into()],
                },
                vote: VoteObservation::Confirmed {
                    score: 3,
                    favorite: None,
                },
            })
            .collect(),
    }
}
async fn scan(manager: &AccountCollections, site: Site) -> CollectionScan {
    manager
        .begin_scan(site, ScanCoverage::Unfiltered)
        .await
        .unwrap()
}

async fn seed_verification(manager: &AccountCollections, site: Site) {
    login(manager, site, 101).await;
    let initial = scan(manager, site).await;
    manager
        .apply_page(
            &initial,
            page(site, 101, 1, false, &[42, 43]),
            &semantics(site),
        )
        .await
        .unwrap();
    let missing = scan(manager, site).await;
    manager
        .apply_page(&missing, page(site, 101, 1, false, &[43]), &semantics(site))
        .await
        .unwrap();
}

fn rejected() -> AppError {
    // 规范化Provider替身：只有明确的认证拒绝才使用此码，不模拟原始HTTP状态。
    AppError::new("credentials_rejected", "模拟会话已失效")
}

#[tokio::test]
async fn authentication_rejection_revokes_page_and_scan_permissions_but_preserves_data() {
    for whole_scan in [false, true] {
        let directory = Directory::new();
        let manager = directory.manager();
        login(&manager, Site::Yandere, 101).await;
        login(&manager, Site::Konachan, 101).await;
        let current = scan(&manager, Site::Yandere).await;
        let rules = semantics(Site::Yandere);
        manager
            .apply_page(&current, page(Site::Yandere, 101, 1, true, &[42]), &rules)
            .await
            .unwrap();
        let error = if whole_scan {
            manager
                .read_scan(&current, &rules, |_| async { Err(rejected()) })
                .await
                .unwrap_err()
        } else {
            manager
                .read_page(&current, &rules, async { Err(rejected()) })
                .await
                .unwrap_err()
        };
        assert_eq!(error.code, "credentials_rejected");
        {
            let db = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
            let revoked: bool = db
                .query_row(
                    "SELECT remote_user_id IS NULL FROM account_read_sessions WHERE site='yandere'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let paused: bool = db.query_row(
                "SELECT state='paused' FROM account_scans WHERE site='yandere' AND remote_user_id=101",
                [],
                |row| row.get(0),
            ).unwrap();
            assert!(revoked && paused);
        }
        assert_eq!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
        assert_eq!(
            manager
                .begin_scan(Site::Yandere, ScanCoverage::Unfiltered)
                .await
                .err()
                .unwrap()
                .code,
            "login_required"
        );
        assert_eq!(
            manager
                .begin_verification(Site::Yandere, 42)
                .await
                .err()
                .unwrap()
                .code,
            "login_required"
        );
        manager.mirror_page(Site::Konachan, query()).await.unwrap();

        login(&manager, Site::Yandere, 101).await;
        let progress = manager.progress(Site::Yandere).await.unwrap().unwrap();
        assert_eq!(
            (progress.state, progress.next_page, progress.seen),
            (ScanState::Paused, 2, 1)
        );
        assert_eq!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap()
                .items[0]
                .post_id,
            42
        );
        assert_eq!(
            manager
                .read_page(&current, &rules, async {
                    panic!("旧许可不得启动网络")
                })
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let fresh = scan(&manager, Site::Yandere).await;
        manager
            .read_scan(&fresh, &rules, |request| async move {
                assert_eq!(request.page, 1);
                Ok(page(Site::Yandere, 101, 1, false, &[42, 43]))
            })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn authentication_rejection_during_verification_requires_relogin_and_keeps_known_state() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    let rules = semantics(Site::Yandere);
    assert_eq!(
        manager
            .read_verification(&check, &rules, async { Err(rejected()) })
            .await
            .unwrap_err()
            .code,
        "credentials_rejected"
    );
    assert_eq!(
        manager.progress(Site::Yandere).await.unwrap_err().code,
        "login_required"
    );
    login(&manager, Site::Yandere, 101).await;
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    let item = mirror.items.iter().find(|item| item.post_id == 42).unwrap();
    assert_eq!(
        (item.my_vote, item.favorite, item.needs_verification),
        (Some(3), Some(true), true)
    );
    assert_eq!(
        manager
            .read_verification(&check, &rules, async {
                panic!("旧许可不得启动网络")
            })
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    let fresh = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    manager
        .read_verification(&fresh, &rules, async { Ok(vote(Site::Yandere, 0)) })
        .await
        .unwrap();
}

#[tokio::test]
async fn non_authentication_errors_never_revoke_account_or_infer_remote_removal() {
    for code in [
        "network",
        "access_restricted",
        "contract",
        "identity_mismatch",
        "rate_limited",
    ] {
        let directory = Directory::new();
        let manager = directory.manager();
        seed_verification(&manager, Site::Yandere).await;
        let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
        let rules = semantics(Site::Yandere);
        assert_eq!(
            manager
                .read_verification(&check, &rules, async {
                    Err(AppError::new(code, "模拟临时失败"))
                })
                .await
                .unwrap_err()
                .code,
            code
        );
        let current = scan(&manager, Site::Yandere).await;
        assert_eq!(
            manager
                .read_page(&current, &rules, async {
                    Err(AppError::new(code, "模拟临时失败"))
                })
                .await
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(
            manager
                .progress(Site::Yandere)
                .await
                .unwrap()
                .unwrap()
                .state,
            ScanState::Paused
        );
        let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
        assert_eq!(mirror.items.len(), 2);
        assert!(
            mirror
                .items
                .iter()
                .all(|item| item.my_vote == Some(3) && item.favorite == Some(true))
        );
    }
}

#[tokio::test]
async fn late_authentication_rejection_cannot_revoke_replacement_session_or_scan() {
    for replacement in 0..3 {
        for verification in [false, true] {
            let directory = Directory::new();
            let manager = directory.manager();
            seed_verification(&manager, Site::Yandere).await;
            let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
            let current = if verification {
                None
            } else {
                Some(scan(&manager, Site::Yandere).await)
            };
            let rules = semantics(Site::Yandere);
            let (entered_tx, entered_rx) = oneshot::channel();
            let (finish_tx, finish_rx) = oneshot::channel();
            let pending = async {
                if let Some(current) = current.as_ref() {
                    manager
                        .read_page(current, &rules, async {
                            entered_tx.send(()).unwrap();
                            finish_rx.await.unwrap();
                            Err(rejected())
                        })
                        .await
                        .map(|_| ())
                } else {
                    manager
                        .read_verification(&check, &rules, async {
                            entered_tx.send(()).unwrap();
                            finish_rx.await.unwrap();
                            Err(rejected())
                        })
                        .await
                }
            };
            tokio::pin!(pending);
            tokio::select! {
                result = &mut pending => panic!("应等待响应：{result:?}"),
                ready = entered_rx => ready.unwrap(),
            }
            if replacement != 2 {
                login(
                    &manager,
                    Site::Yandere,
                    if replacement == 0 { 202 } else { 101 },
                )
                .await;
            }
            let fresh = scan(&manager, Site::Yandere).await;
            finish_tx.send(()).unwrap();
            assert_eq!(pending.await.unwrap_err().code, "cancelled");
            assert_eq!(
                manager
                    .progress(Site::Yandere)
                    .await
                    .unwrap()
                    .unwrap()
                    .state,
                ScanState::Scanning
            );
            manager
                .read_scan(&fresh, &rules, |request| async move {
                    Ok(page(
                        Site::Yandere,
                        request.account.remote_user_id,
                        1,
                        false,
                        &[44],
                    ))
                })
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn scan_runner_uses_committed_cursor_and_stops_at_authoritative_end() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let current = scan(&manager, Site::Yandere).await;
    let mut requested = Vec::new();
    let progress = manager
        .read_scan(&current, &semantics(Site::Yandere), |request| {
            assert_eq!(request.account, identity(Site::Yandere, 101));
            assert_eq!(request.limit, 48);
            requested.push(request.page);
            let response = match request.page {
                1 => page(Site::Yandere, 101, 1, true, &[42, 43]),
                2 => page(Site::Yandere, 101, 2, true, &[43, 44]),
                3 => page(Site::Yandere, 101, 3, false, &[]),
                _ => panic!("结束后不能继续请求"),
            };
            async { Ok(response) }
        })
        .await
        .unwrap();
    assert_eq!(requested, [1, 2, 3]);
    assert_eq!(
        (progress.state, progress.next_page, progress.seen),
        (ScanState::Complete, 4, 3)
    );
    assert_eq!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .len(),
        3
    );
}

#[tokio::test]
async fn scan_runner_failure_preserves_committed_pages_and_does_not_retry_or_infer_missing() {
    for failure in 0..4 {
        let directory = Directory::new();
        let manager = directory.manager();
        seed_verification(&manager, Site::Yandere).await;
        let current = scan(&manager, Site::Yandere).await;
        let mut requested = Vec::new();
        let error = manager
            .read_scan(&current, &semantics(Site::Yandere), |request| {
                requested.push(request.page);
                let response = match request.page {
                    1 => Ok(page(Site::Yandere, 101, 1, true, &[42])),
                    2 => match failure {
                        0 => Err(AppError::network()),
                        1 => Ok(page(Site::Yandere, 202, 2, false, &[44])),
                        2 => Ok(page(Site::Yandere, 101, 3, false, &[44])),
                        _ => Ok(page(
                            Site::Yandere,
                            101,
                            2,
                            false,
                            &(50..99).collect::<Vec<_>>(),
                        )),
                    },
                    _ => panic!("失败后不得自动重试或继续分页"),
                };
                async { response }
            })
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            match failure {
                0 => "network",
                2 => "cancelled",
                _ => "identity_mismatch",
            }
        );
        assert_eq!(requested, [1, 2]);
        let progress = manager.progress(Site::Yandere).await.unwrap().unwrap();
        assert_eq!(
            (progress.state, progress.next_page, progress.seen),
            (ScanState::Paused, 2, 1)
        );
        let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
        assert_eq!(mirror.items.len(), 2);
        assert!(
            mirror
                .items
                .iter()
                .all(|item| item.favorite == Some(true) && !item.needs_verification)
        );
    }
}

#[tokio::test]
async fn scan_runner_rejects_competitors_before_creating_network_and_keeps_other_site_available() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    login(&manager, Site::Konachan, 101).await;
    let current = scan(&manager, Site::Yandere).await;
    let other = scan(&manager, Site::Konachan).await;
    let rules = semantics(Site::Yandere);
    let (entered_tx, entered_rx) = oneshot::channel();
    let (finish_tx, finish_rx) = oneshot::channel();
    let mut channels = Some((entered_tx, finish_rx));
    let pending = manager.read_scan(&current, &rules, |request| {
        let (entered, finish) = channels.take().unwrap();
        async move {
            entered.send(()).unwrap();
            finish.await.unwrap();
            Ok(page(
                request.account.site,
                request.account.remote_user_id,
                request.page,
                false,
                &[42],
            ))
        }
    });
    tokio::pin!(pending);
    tokio::select! {
        result = &mut pending => panic!("扫描应等待响应：{result:?}"),
        ready = entered_rx => ready.unwrap(),
    }
    assert_eq!(
        manager
            .read_scan(
                &current,
                &rules,
                |_| -> std::future::Ready<Result<CollectionPageEvidence, AppError>> {
                    panic!("竞争扫描不应调用Provider")
                }
            )
            .await
            .unwrap_err()
            .code,
        "collection_busy"
    );
    assert_eq!(
        manager
            .read_page(&current, &rules, async {
                panic!("竞争单页不应启动网络")
            })
            .await
            .unwrap_err()
            .code,
        "collection_busy"
    );
    manager
        .read_scan(&other, &semantics(Site::Konachan), |request| async move {
            Ok(page(
                request.account.site,
                request.account.remote_user_id,
                request.page,
                false,
                &[44],
            ))
        })
        .await
        .unwrap();
    assert_eq!(
        manager
            .progress(Site::Yandere)
            .await
            .unwrap()
            .unwrap()
            .state,
        ScanState::Scanning
    );
    finish_tx.send(()).unwrap();
    pending.await.unwrap();
}

#[tokio::test]
async fn scan_runner_pause_logout_and_replacement_drop_network_without_affecting_new_scan() {
    for action in 0..3 {
        let directory = Directory::new();
        let manager = directory.manager();
        login(&manager, Site::Yandere, 101).await;
        let current = scan(&manager, Site::Yandere).await;
        let rules = semantics(Site::Yandere);
        let (entered_tx, entered_rx) = oneshot::channel();
        let (dropped_tx, dropped_rx) = oneshot::channel();
        let mut channels = Some((entered_tx, dropped_tx));
        let pending = manager.read_scan(&current, &rules, |_| {
            let (entered, dropped) = channels.take().unwrap();
            async move {
                let _guard = Dropped(Some(dropped));
                entered.send(()).unwrap();
                std::future::pending().await
            }
        });
        tokio::pin!(pending);
        tokio::select! {
            result = &mut pending => panic!("扫描应等待响应：{result:?}"),
            ready = entered_rx => ready.unwrap(),
        }
        match action {
            0 => manager.pause_scan(&current).await.unwrap(),
            1 => {
                manager.logout(Site::Yandere).await.unwrap();
                login(&manager, Site::Yandere, 202).await;
            }
            _ => {}
        }
        let fresh = scan(&manager, Site::Yandere).await;
        assert_eq!(pending.await.unwrap_err().code, "cancelled");
        dropped_rx.await.unwrap();
        assert_eq!(
            manager
                .progress(Site::Yandere)
                .await
                .unwrap()
                .unwrap()
                .state,
            ScanState::Scanning
        );
        manager
            .read_scan(&fresh, &rules, |request| async move {
                Ok(page(
                    request.account.site,
                    request.account.remote_user_id,
                    request.page,
                    false,
                    &[44],
                ))
            })
            .await
            .unwrap();
        assert_eq!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap()
                .items[0]
                .post_id,
            44
        );
    }
}

#[tokio::test]
async fn scan_runner_rejects_stale_paused_completed_and_wrong_site_before_provider() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let stale = scan(&manager, Site::Yandere).await;
    let paused = scan(&manager, Site::Yandere).await;
    manager.pause_scan(&paused).await.unwrap();
    let complete = scan(&manager, Site::Yandere).await;
    manager
        .apply_page(
            &complete,
            page(Site::Yandere, 101, 1, false, &[]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    for token in [&stale, &paused, &complete] {
        assert_eq!(
            manager
                .read_scan(token, &semantics(Site::Yandere), |_| async {
                    panic!("失效扫描不得启动网络")
                })
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
    }
    let current = scan(&manager, Site::Yandere).await;
    assert_eq!(
        manager
            .read_scan(&current, &semantics(Site::Konachan), |_| async {
                panic!("异站语义不得启动网络")
            })
            .await
            .unwrap_err()
            .code,
        "contract"
    );
    assert_eq!(
        manager
            .progress(Site::Yandere)
            .await
            .unwrap()
            .unwrap()
            .state,
        ScanState::Scanning
    );
}

#[tokio::test]
async fn scan_runner_page_limit_stops_without_inferring_collection_end() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let current = scan(&manager, Site::Yandere).await;
    // 模拟已提交999页的合法持久游标，避免为边界测试发起999次等价读取。
    let conn = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
    conn.execute(
        "UPDATE account_scans SET next_page=1000 WHERE site='yandere' AND remote_user_id=101",
        [],
    )
    .unwrap();
    let mut calls = 0;
    let progress = manager
        .read_scan(&current, &semantics(Site::Yandere), |request| {
            calls += 1;
            assert_eq!(request.page, 1000);
            async { Ok(page(Site::Yandere, 101, 1000, true, &[42])) }
        })
        .await
        .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(
        (progress.state, progress.next_page),
        (ScanState::Limited, 1001)
    );
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    assert!(
        mirror
            .items
            .iter()
            .all(|item| item.favorite == Some(true) && !item.needs_verification)
    );
}

#[tokio::test]
async fn scan_runner_drop_releases_slot_and_next_call_uses_committed_cursor() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let current = scan(&manager, Site::Yandere).await;
    let rules = semantics(Site::Yandere);
    let (entered_tx, entered_rx) = oneshot::channel();
    let (dropped_tx, dropped_rx) = oneshot::channel();
    let mut channels = Some((entered_tx, dropped_tx));
    let mut pending = Box::pin(manager.read_scan(&current, &rules, |request| {
        let waiting = if request.page == 2 {
            channels.take()
        } else {
            None
        };
        async move {
            if let Some((entered, dropped)) = waiting {
                let _guard = Dropped(Some(dropped));
                entered.send(()).unwrap();
                return std::future::pending().await;
            }
            Ok(page(Site::Yandere, 101, 1, true, &[42]))
        }
    }));
    tokio::select! {
        result = &mut pending => panic!("第二页应等待响应：{result:?}"),
        ready = entered_rx => ready.unwrap(),
    }
    drop(pending);
    dropped_rx.await.unwrap();
    manager
        .read_scan(&current, &rules, |request| async move {
            assert_eq!(request.page, 2);
            Ok(page(Site::Yandere, 101, 2, false, &[43]))
        })
        .await
        .unwrap();
    assert_eq!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .len(),
        2
    );
}
fn vote(site: Site, score: i32) -> VoteEvidence {
    VoteEvidence {
        account: identity(site, 101),
        post_id: 42,
        observation: VoteObservation::Confirmed {
            score,
            favorite: None,
        },
    }
}

#[tokio::test]
async fn authoritative_zero_resolves_missing_without_deleting_metadata_or_local_favorites() {
    let directory = Directory::new();
    let storage = Storage::start(directory.0.clone()).unwrap();
    let manager = AccountCollections::new(storage.clone());
    seed_verification(&manager, Site::Yandere).await;
    let local = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
    local.execute_batch("INSERT INTO posts VALUES ('yandere',42,800,600,'模拟投稿者','safe',123); INSERT INTO local_favorites(site,post_id) VALUES ('yandere',42);").unwrap();
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    manager
        .read_verification(&check, &semantics(Site::Yandere), async {
            Ok(vote(Site::Yandere, 0))
        })
        .await
        .unwrap();
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    let item = mirror.items.iter().find(|i| i.post_id == 42).unwrap();
    assert_eq!(
        (item.my_vote, item.favorite, item.needs_verification),
        (Some(0), Some(false), false)
    );
    assert_eq!(item.post.as_ref().unwrap().aggregate_score, 123);
    let mut only_favorites = query();
    only_favorites.favorites_only = true;
    assert_eq!(
        manager
            .mirror_page(Site::Yandere, only_favorites)
            .await
            .unwrap()
            .items[0]
            .post_id,
        43
    );
    let conn = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM local_favorites", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        manager
            .read_verification(&check, &semantics(Site::Yandere), async {
                panic!("回放许可不能启动网络")
            })
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
}

#[tokio::test]
async fn hidden_unknown_network_failure_and_partial_state_never_cancel_favorite() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    assert_eq!(
        manager
            .read_verification(&check, &semantics(Site::Yandere), async {
                Err(AppError::network())
            })
            .await
            .unwrap_err()
            .code,
        "network"
    );
    manager
        .read_verification(&check, &semantics(Site::Yandere), async {
            Ok(VoteEvidence {
                account: identity(Site::Yandere, 101),
                post_id: 42,
                observation: VoteObservation::Unknown,
            })
        })
        .await
        .unwrap();
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    let independent = VoteSemantics::new(Site::Yandere, vec![0, 1, 2, 3], None).unwrap();
    manager
        .apply_verification(&check, vote(Site::Yandere, 0), &independent)
        .await
        .unwrap();
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    let item = mirror.items.iter().find(|i| i.post_id == 42).unwrap();
    assert_eq!(
        (item.my_vote, item.favorite, item.needs_verification),
        (Some(0), Some(true), true)
    );
}

#[tokio::test]
async fn wrong_verification_identity_post_and_semantics_leave_mirror_pending() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    for kind in 0..5 {
        let mut evidence = vote(Site::Yandere, 0);
        match kind {
            0 => evidence.account.remote_user_id = 202,
            1 => evidence.account.site = Site::Konachan,
            2 => evidence.post_id = 43,
            3 => {
                evidence.observation = VoteObservation::Confirmed {
                    score: 9,
                    favorite: None,
                }
            }
            _ => {}
        }
        let rules = if kind == 4 {
            semantics(Site::Konachan)
        } else {
            semantics(Site::Yandere)
        };
        assert!(
            manager
                .apply_verification(&check, evidence, &rules)
                .await
                .is_err()
        );
    }
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    let item = mirror.items.iter().find(|i| i.post_id == 42).unwrap();
    assert_eq!(
        (item.my_vote, item.favorite, item.needs_verification),
        (Some(3), Some(true), true)
    );
}

#[tokio::test]
async fn concurrent_checks_use_revision_and_new_scan_cannot_resurrect_missing_favorite() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let old = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    let new = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    manager
        .apply_verification(&new, vote(Site::Yandere, 0), &semantics(Site::Yandere))
        .await
        .unwrap();
    assert_eq!(
        manager
            .apply_verification(&old, vote(Site::Yandere, 3), &semantics(Site::Yandere))
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    let old = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    let refresh = scan(&manager, Site::Yandere).await;
    assert!(manager.begin_verification(Site::Yandere, 42).await.is_err());
    manager
        .apply_page(
            &refresh,
            page(Site::Yandere, 101, 1, false, &[43]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    assert_eq!(
        manager
            .read_verification(&old, &semantics(Site::Yandere), async {
                panic!("旧扫描许可不能启动网络")
            })
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    let item = mirror.items.iter().find(|i| i.post_id == 42).unwrap();
    assert_eq!(
        (item.favorite, item.needs_verification),
        (Some(false), true)
    );
}

#[tokio::test]
async fn pending_verification_is_dropped_on_switch_logout_or_scan_and_other_site_is_independent() {
    struct Dropped(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    for kind in 0..3 {
        let directory = Directory::new();
        let manager = directory.manager();
        seed_verification(&manager, Site::Yandere).await;
        seed_verification(&manager, Site::Konachan).await;
        let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
        let (entered_tx, entered_rx) = oneshot::channel();
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rules = semantics(Site::Yandere);
        let (result, ()) = tokio::join!(
            manager.read_verification(&check, &rules, async {
                let _flag = Dropped(dropped.clone());
                entered_tx.send(()).unwrap();
                std::future::pending().await
            }),
            async {
                entered_rx.await.unwrap();
                let other = manager
                    .begin_verification(Site::Konachan, 42)
                    .await
                    .unwrap();
                manager
                    .read_verification(&other, &semantics(Site::Konachan), async {
                        Ok(vote(Site::Konachan, 0))
                    })
                    .await
                    .unwrap();
                assert!(!dropped.load(Ordering::SeqCst));
                match kind {
                    0 => {
                        login(&manager, Site::Yandere, 202).await;
                    }
                    1 => {
                        manager.logout(Site::Yandere).await.unwrap();
                    }
                    _ => {
                        scan(&manager, Site::Yandere).await;
                    }
                }
            }
        );
        assert_eq!(result.unwrap_err().code, "cancelled");
        assert!(dropped.load(Ordering::SeqCst));
    }
}

#[tokio::test]
async fn per_site_verification_bound_rejects_parallel_network_without_polling() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    let second = manager.begin_verification(Site::Yandere, 43).await.unwrap();
    let (entered_tx, entered_rx) = oneshot::channel();
    let rules = semantics(Site::Yandere);
    let (first, ()) = tokio::join!(
        manager.read_verification(&check, &rules, async {
            entered_tx.send(()).unwrap();
            std::future::pending().await
        }),
        async {
            entered_rx.await.unwrap();
            assert_eq!(
                manager
                    .read_verification(&second, &semantics(Site::Yandere), async {
                        panic!("并发超限不能启动网络")
                    })
                    .await
                    .unwrap_err()
                    .code,
                "collection_busy"
            );
            manager.logout(Site::Yandere).await.unwrap();
        }
    );
    assert_eq!(first.unwrap_err().code, "cancelled");
}

#[tokio::test]
async fn verification_permission_cannot_cross_instances_sessions_or_restart() {
    let first = Directory::new();
    let second = Directory::new();
    let a = first.manager();
    let b = second.manager();
    seed_verification(&a, Site::Yandere).await;
    seed_verification(&b, Site::Yandere).await;
    let check = a.begin_verification(Site::Yandere, 42).await.unwrap();
    assert_eq!(
        b.read_verification(&check, &semantics(Site::Yandere), async {
            panic!("异实例不能启动网络")
        })
        .await
        .unwrap_err()
        .code,
        "cancelled"
    );
    login(&a, Site::Yandere, 101).await;
    assert!(
        a.apply_verification(&check, vote(Site::Yandere, 0), &semantics(Site::Yandere))
            .await
            .is_err()
    );
    let check = a.begin_verification(Site::Yandere, 42).await.unwrap();
    drop(a);
    let a = first.manager();
    assert_eq!(
        a.begin_verification(Site::Yandere, 42)
            .await
            .err()
            .unwrap()
            .code,
        "login_required"
    );
    login(&a, Site::Yandere, 101).await;
    assert!(
        a.apply_verification(&check, vote(Site::Yandere, 0), &semantics(Site::Yandere))
            .await
            .is_err()
    );
    let mirror = a.mirror_page(Site::Yandere, query()).await.unwrap();
    assert!(
        mirror
            .items
            .iter()
            .find(|i| i.post_id == 42)
            .unwrap()
            .needs_verification
    );
}

#[tokio::test]
async fn verification_timeout_drops_response_and_keeps_missing_state() {
    struct Dropped(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rules = semantics(Site::Yandere);
    let result = tokio::time::timeout(
        Duration::from_secs(25),
        manager.read_verification(&check, &rules, async {
            let _flag = Dropped(dropped.clone());
            std::future::pending().await
        }),
    )
    .await
    .expect("核验应在20秒预算内结束");
    assert_eq!(result.unwrap_err().code, "network");
    assert!(dropped.load(Ordering::SeqCst));
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    let item = mirror.items.iter().find(|i| i.post_id == 42).unwrap();
    assert_eq!(
        (item.my_vote, item.favorite, item.needs_verification),
        (Some(3), Some(true), true)
    );
    // 超时释放站点槽；随后只读核验可恢复，不能因超时推断取消收藏。
    manager
        .read_verification(&check, &rules, async { Ok(vote(Site::Yandere, 0)) })
        .await
        .unwrap();
}

#[tokio::test]
async fn public_rejected_missing_and_wrong_identity_never_open_private_reads() {
    let directory = Directory::new();
    let manager = directory.manager();
    for (evidence, code) in [
        (IdentityEvidence::Public, "identity_unverified"),
        (IdentityEvidence::Rejected, "credentials_rejected"),
        (IdentityEvidence::Unavailable, "network"),
        (
            IdentityEvidence::Authenticated(identity(Site::Yandere, 202)),
            "identity_mismatch",
        ),
        (
            IdentityEvidence::Authenticated(identity(Site::Konachan, 101)),
            "identity_mismatch",
        ),
        (
            IdentityEvidence::Authenticated(identity(Site::Yandere, 0)),
            "identity_mismatch",
        ),
    ] {
        let attempt = manager.begin_login(Site::Yandere, Some(101)).await.unwrap();
        assert_eq!(
            manager
                .complete_login(attempt, evidence)
                .await
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap_err()
                .code,
            "login_required"
        );
        assert!(
            manager
                .begin_scan(Site::Yandere, ScanCoverage::Unfiltered)
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn site_account_and_late_login_isolation_preserves_old_mirror() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    login(&manager, Site::Konachan, 101).await;
    let old = scan(&manager, Site::Yandere).await;
    manager
        .apply_page(
            &old,
            page(Site::Yandere, 101, 1, false, &[42]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    let other = scan(&manager, Site::Konachan).await;
    let attempt = manager.begin_login(Site::Yandere, Some(202)).await.unwrap();
    let newest = manager.begin_login(Site::Yandere, Some(303)).await.unwrap();
    assert_eq!(
        manager
            .complete_login(
                attempt,
                IdentityEvidence::Authenticated(identity(Site::Yandere, 202))
            )
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    manager
        .complete_login(
            newest,
            IdentityEvidence::Authenticated(identity(Site::Yandere, 303)),
        )
        .await
        .unwrap();
    assert!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        manager
            .apply_page(
                &old,
                page(Site::Yandere, 101, 2, false, &[43]),
                &semantics(Site::Yandere)
            )
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    manager
        .apply_page(
            &other,
            page(Site::Konachan, 101, 1, false, &[44]),
            &semantics(Site::Konachan),
        )
        .await
        .unwrap();
    manager.logout(Site::Yandere).await.unwrap();
    assert_eq!(
        manager
            .mirror_page(Site::Konachan, query())
            .await
            .unwrap()
            .items[0]
            .post_id,
        44
    );
    login(&manager, Site::Yandere, 101).await;
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    assert_eq!(mirror.items.len(), 1);
    assert_eq!(mirror.items[0].post_id, 42);
}

struct Dropped(Option<oneshot::Sender<()>>);
impl Drop for Dropped {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

#[tokio::test]
async fn parallel_pages_are_rejected_without_polling_or_pausing_and_sites_are_independent() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    login(&manager, Site::Konachan, 101).await;
    let current = scan(&manager, Site::Yandere).await;
    let other = scan(&manager, Site::Konachan).await;
    let (entered_tx, entered_rx) = oneshot::channel();
    let (finish_tx, finish_rx) = oneshot::channel();
    let rules = semantics(Site::Yandere);
    let pending = manager.read_page(&current, &rules, async {
        entered_tx.send(()).unwrap();
        finish_rx.await.unwrap();
        Ok(page(Site::Yandere, 101, 1, true, &[42]))
    });
    tokio::pin!(pending);
    tokio::select! {
        result = &mut pending => panic!("读取应等待模拟响应：{result:?}"),
        ready = entered_rx => ready.unwrap(),
    }
    assert_eq!(
        manager
            .read_page(&current, &rules, async {
                panic!("重复页请求不应启动网络")
            })
            .await
            .unwrap_err()
            .code,
        "collection_busy"
    );
    let progress = manager.progress(Site::Yandere).await.unwrap().unwrap();
    assert_eq!(
        (progress.state, progress.next_page, progress.seen),
        (ScanState::Scanning, 1, 0)
    );
    manager
        .read_page(&other, &semantics(Site::Konachan), async {
            Ok(page(Site::Konachan, 101, 1, false, &[44]))
        })
        .await
        .unwrap();
    finish_tx.send(()).unwrap();
    pending.await.unwrap();
    manager
        .read_page(&current, &rules, async {
            Ok(page(Site::Yandere, 101, 2, false, &[43]))
        })
        .await
        .unwrap();
    assert_eq!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .len(),
        2
    );
}

#[tokio::test]
async fn replacement_scan_waits_for_old_page_or_verification_to_release_site_slot() {
    for verification in [false, true] {
        let directory = Directory::new();
        let manager = directory.manager();
        seed_verification(&manager, Site::Yandere).await;
        let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
        let old = if verification {
            None
        } else {
            Some(scan(&manager, Site::Yandere).await)
        };
        let rules = semantics(Site::Yandere);
        let (entered_tx, entered_rx) = oneshot::channel();
        let (dropped_tx, dropped_rx) = oneshot::channel();
        let pending = async {
            if let Some(old) = &old {
                manager
                    .read_page(old, &rules, async {
                        let _guard = Dropped(Some(dropped_tx));
                        entered_tx.send(()).unwrap();
                        std::future::pending().await
                    })
                    .await
                    .map(|_| ())
            } else {
                manager
                    .read_verification(&check, &rules, async {
                        let _guard = Dropped(Some(dropped_tx));
                        entered_tx.send(()).unwrap();
                        std::future::pending().await
                    })
                    .await
            }
        };
        tokio::pin!(pending);
        tokio::select! {
            result = &mut pending => panic!("旧任务应等待响应：{result:?}"),
            ready = entered_rx => ready.unwrap(),
        }
        // 暂不poll旧Future，确定性覆盖已取消但尚未释放额度的窗口。
        let fresh = scan(&manager, Site::Yandere).await;
        assert_eq!(
            manager
                .read_page(&fresh, &rules, async {
                    panic!("旧任务未退出前不应启动新请求")
                })
                .await
                .unwrap_err()
                .code,
            "collection_busy"
        );
        assert_eq!(
            manager
                .progress(Site::Yandere)
                .await
                .unwrap()
                .unwrap()
                .state,
            ScanState::Scanning
        );
        assert_eq!(pending.await.unwrap_err().code, "cancelled");
        dropped_rx.await.unwrap();
        manager
            .read_page(&fresh, &rules, async {
                Ok(page(Site::Yandere, 101, 1, false, &[42, 43]))
            })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn paused_page_holds_site_slot_until_cancellation_before_verification() {
    let directory = Directory::new();
    let manager = directory.manager();
    seed_verification(&manager, Site::Yandere).await;
    let current = scan(&manager, Site::Yandere).await;
    let rules = semantics(Site::Yandere);
    let (entered_tx, entered_rx) = oneshot::channel();
    let pending = manager.read_page(&current, &rules, async {
        entered_tx.send(()).unwrap();
        std::future::pending().await
    });
    tokio::pin!(pending);
    tokio::select! {
        result = &mut pending => panic!("读取应等待响应：{result:?}"),
        ready = entered_rx => ready.unwrap(),
    }
    manager.pause_scan(&current).await.unwrap();
    let check = manager.begin_verification(Site::Yandere, 42).await.unwrap();
    assert_eq!(
        manager
            .read_verification(&check, &rules, async {
                panic!("分页未退出前不应启动核验")
            })
            .await
            .unwrap_err()
            .code,
        "collection_busy"
    );
    assert_eq!(pending.await.unwrap_err().code, "cancelled");
    manager
        .read_verification(&check, &rules, async { Ok(vote(Site::Yandere, 0)) })
        .await
        .unwrap();
}

#[tokio::test]
async fn dropping_page_caller_releases_network_future_and_slot_for_retry() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let current = scan(&manager, Site::Yandere).await;
    let rules = semantics(Site::Yandere);
    let (entered_tx, entered_rx) = oneshot::channel();
    let (dropped_tx, dropped_rx) = oneshot::channel();
    let mut pending = Box::pin(manager.read_page(&current, &rules, async {
        let _guard = Dropped(Some(dropped_tx));
        entered_tx.send(()).unwrap();
        std::future::pending().await
    }));
    tokio::select! {
        result = &mut pending => panic!("读取应等待响应：{result:?}"),
        ready = entered_rx => ready.unwrap(),
    }
    drop(pending);
    dropped_rx.await.unwrap();
    manager
        .read_page(&current, &rules, async {
            Ok(page(Site::Yandere, 101, 1, false, &[42]))
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn page_timeout_pauses_retains_prior_pages_and_releases_slot_for_refresh() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let initial = scan(&manager, Site::Yandere).await;
    let rules = semantics(Site::Yandere);
    manager
        .apply_page(
            &initial,
            page(Site::Yandere, 101, 1, false, &[42, 43]),
            &rules,
        )
        .await
        .unwrap();
    let current = scan(&manager, Site::Yandere).await;
    manager
        .read_page(&current, &rules, async {
            Ok(page(Site::Yandere, 101, 1, true, &[42]))
        })
        .await
        .unwrap();
    let (dropped_tx, dropped_rx) = oneshot::channel();
    let result = tokio::time::timeout(
        Duration::from_secs(25),
        manager.read_page(&current, &rules, async {
            let _guard = Dropped(Some(dropped_tx));
            std::future::pending().await
        }),
    )
    .await
    .expect("分页应在20秒网络预算内结束");
    assert_eq!(result.unwrap_err().code, "network");
    dropped_rx.await.unwrap();
    let progress = manager.progress(Site::Yandere).await.unwrap().unwrap();
    assert_eq!(
        (progress.state, progress.next_page, progress.seen),
        (ScanState::Paused, 2, 1)
    );
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    assert_eq!(mirror.items.len(), 2);
    assert!(
        mirror
            .items
            .iter()
            .all(|item| item.favorite == Some(true) && !item.needs_verification)
    );
    assert_eq!(
        manager
            .read_page(&current, &rules, async {
                panic!("超时暂停后的旧许可不应启动请求")
            })
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    let fresh = scan(&manager, Site::Yandere).await;
    manager
        .read_page(&fresh, &rules, async {
            Ok(page(Site::Yandere, 101, 1, false, &[43]))
        })
        .await
        .unwrap();
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    assert!(
        mirror
            .items
            .iter()
            .find(|item| item.post_id == 42)
            .unwrap()
            .needs_verification
    );
    assert!(
        !mirror
            .items
            .iter()
            .find(|item| item.post_id == 43)
            .unwrap()
            .needs_verification
    );
}

#[tokio::test]
async fn switch_logout_and_new_scan_drop_pending_network_future() {
    for action in 0..3 {
        let directory = Directory::new();
        let manager = directory.manager();
        login(&manager, Site::Yandere, 101).await;
        let old = scan(&manager, Site::Yandere).await;
        let (started, ready) = oneshot::channel();
        let (dropped, closed) = oneshot::channel();
        let cloned = manager.clone();
        let task = tokio::spawn(async move {
            cloned
                .read_page(&old, &semantics(Site::Yandere), async move {
                    let _guard = Dropped(Some(dropped));
                    started.send(()).unwrap();
                    std::future::pending::<Result<CollectionPageEvidence, AppError>>().await
                })
                .await
        });
        tokio::time::timeout(Duration::from_secs(2), ready)
            .await
            .unwrap()
            .unwrap();
        match action {
            0 => manager.logout(Site::Yandere).await.unwrap(),
            1 => login(&manager, Site::Yandere, 202).await,
            _ => {
                scan(&manager, Site::Yandere).await;
            }
        }
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap_err()
                .code,
            "cancelled"
        );
        tokio::time::timeout(Duration::from_secs(2), closed)
            .await
            .unwrap()
            .unwrap();
        if action == 2 {
            assert_eq!(
                manager
                    .progress(Site::Yandere)
                    .await
                    .unwrap()
                    .unwrap()
                    .state,
                ScanState::Scanning
            );
        }
    }
}

#[tokio::test]
async fn stale_scan_is_rejected_before_polling_network() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let old = scan(&manager, Site::Yandere).await;
    let new = scan(&manager, Site::Yandere).await;
    assert_eq!(
        manager
            .read_page(&old, &semantics(Site::Yandere), async {
                panic!("旧扫描不应启动网络请求");
            })
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
    manager
        .apply_page(
            &new,
            page(Site::Yandere, 101, 1, false, &[]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    assert_eq!(
        manager
            .read_page(&new, &semantics(Site::Yandere), async {
                panic!("已完成扫描不应启动网络请求");
            })
            .await
            .unwrap_err()
            .code,
        "cancelled"
    );
}

#[tokio::test]
async fn wrong_account_site_and_vote_semantics_pause_without_partial_commit() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    for kind in 0..5 {
        let scan = scan(&manager, Site::Yandere).await;
        let mut response = page(Site::Yandere, 101, 1, false, &[42, 43]);
        let rules = if kind == 2 {
            semantics(Site::Konachan)
        } else {
            semantics(Site::Yandere)
        };
        match kind {
            0 => response.account.remote_user_id = 202,
            1 => response.items[1].post.site = Site::Konachan,
            3 => {
                response.items[1].vote = VoteObservation::Confirmed {
                    score: -1,
                    favorite: None,
                }
            }
            4 => {
                response.items[1].vote = VoteObservation::Confirmed {
                    score: 3,
                    favorite: Some(false),
                }
            }
            _ => {}
        }
        assert!(
            manager
                .read_page(&scan, &rules, async { Ok(response) })
                .await
                .is_err()
        );
        let progress = manager.progress(Site::Yandere).await.unwrap().unwrap();
        assert_eq!(progress.state, ScanState::Paused);
        assert_eq!((progress.next_page, progress.seen), (1, 0));
        assert!(
            manager
                .mirror_page(Site::Yandere, query())
                .await
                .unwrap()
                .items
                .is_empty()
        );
    }
}

#[tokio::test]
async fn failed_page_retains_prior_pages_and_restart_requires_new_identity() {
    let directory = Directory::new();
    let manager = directory.manager();
    login(&manager, Site::Yandere, 101).await;
    let initial = scan(&manager, Site::Yandere).await;
    manager
        .apply_page(
            &initial,
            page(Site::Yandere, 101, 1, false, &[42, 43]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    let interrupted = scan(&manager, Site::Yandere).await;
    manager
        .apply_page(
            &interrupted,
            page(Site::Yandere, 101, 1, true, &[42]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    assert_eq!(
        manager
            .read_page(&interrupted, &semantics(Site::Yandere), async {
                Err(AppError::network())
            })
            .await
            .unwrap_err()
            .code,
        "network"
    );
    assert!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .iter()
            .all(|i| !i.needs_verification)
    );
    let running = scan(&manager, Site::Yandere).await;
    manager
        .apply_page(
            &running,
            page(Site::Yandere, 101, 1, true, &[42]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    drop(manager);
    let manager = directory.manager();
    assert_eq!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap_err()
            .code,
        "login_required"
    );
    login(&manager, Site::Yandere, 101).await;
    let p = manager.progress(Site::Yandere).await.unwrap().unwrap();
    assert_eq!((p.state, p.next_page, p.seen), (ScanState::Paused, 2, 1));
    assert_eq!(
        manager
            .mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .len(),
        2
    );
    let fresh = scan(&manager, Site::Yandere).await;
    manager
        .apply_page(
            &fresh,
            page(Site::Yandere, 101, 1, false, &[43]),
            &semantics(Site::Yandere),
        )
        .await
        .unwrap();
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    assert!(
        mirror
            .items
            .iter()
            .find(|i| i.post_id == 42)
            .unwrap()
            .needs_verification
    );
    assert!(
        !mirror
            .items
            .iter()
            .find(|i| i.post_id == 43)
            .unwrap()
            .needs_verification
    );
}

#[tokio::test]
async fn unknown_vote_is_not_zero_and_private_metadata_is_not_exported() {
    let directory = Directory::new();
    let storage = Storage::start(directory.0.clone()).unwrap();
    let manager = AccountCollections::new(storage.clone());
    login(&manager, Site::Yandere, 101).await;
    let scan = scan(&manager, Site::Yandere).await;
    let mut response = page(Site::Yandere, 101, 1, false, &[42]);
    response.items[0].vote = VoteObservation::Unknown;
    manager
        .apply_page(&scan, response, &semantics(Site::Yandere))
        .await
        .unwrap();
    let mirror = manager.mirror_page(Site::Yandere, query()).await.unwrap();
    assert_eq!(
        (mirror.items[0].my_vote, mirror.items[0].favorite),
        (None, None)
    );
    assert!(mirror.items[0].needs_verification);
    // 源站集合读取不会复制到本地收藏，公开导出保持为空。
    let out = directory.0.join("export");
    std::fs::create_dir(&out).unwrap();
    let receipt = storage.export_favorites(out).await.unwrap();
    assert_eq!(receipt.count, 0);
    let conn = rusqlite::Connection::open(directory.0.join("wallpaper.sqlite3")).unwrap();
    let json: String = conn
        .query_row("SELECT snapshot FROM account_mirror", [], |row| row.get(0))
        .unwrap();
    let fields = serde_json::from_str::<serde_json::Value>(&json).unwrap();
    assert_eq!(fields.as_object().unwrap().len(), 8);
    assert_eq!(fields["aggregateScore"], 123);
    assert_eq!(
        conn.query_row("SELECT count(*) FROM posts", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn scan_permission_cannot_cross_coordinator_instances() {
    let first = Directory::new();
    let second = Directory::new();
    let a = first.manager();
    let b = second.manager();
    login(&a, Site::Yandere, 101).await;
    login(&b, Site::Yandere, 101).await;
    let scan_a = scan(&a, Site::Yandere).await;
    let scan_b = scan(&b, Site::Yandere).await;
    assert_eq!(
        b.apply_page(
            &scan_a,
            page(Site::Yandere, 101, 1, false, &[42]),
            &semantics(Site::Yandere)
        )
        .await
        .unwrap_err()
        .code,
        "cancelled"
    );
    assert_eq!(
        b.read_page(&scan_a, &semantics(Site::Yandere), async {
            panic!("异实例许可不能启动网络");
        })
        .await
        .unwrap_err()
        .code,
        "cancelled"
    );
    assert!(b.pause_scan(&scan_a).await.is_err());
    b.apply_page(
        &scan_b,
        page(Site::Yandere, 101, 1, false, &[43]),
        &semantics(Site::Yandere),
    )
    .await
    .unwrap();
    assert!(
        a.mirror_page(Site::Yandere, query())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        b.mirror_page(Site::Yandere, query()).await.unwrap().items[0].post_id,
        43
    );
}
