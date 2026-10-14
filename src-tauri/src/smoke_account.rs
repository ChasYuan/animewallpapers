//! 仅smoke-test的合成账号IPC夹具；普通Release不编译，不认证／访问源站／写库。
use crate::{
    core::{AppError, ContentRating, Site},
    providers::{
        account_read::{
            ClearHistoryQuery, ReadPage, ReadQuery, ReadStatus, ReadVerification, SyncHistoryPage,
            SyncHistoryQuery, SyncInspection, SyncInspectionQuery, VerifyQuery,
        },
        collection_check::{PostObservation, PostOutcome},
        identity::CheckReport,
    },
    storage::{
        ViewedPost,
        mirror::{MirrorEntry, MirrorPage},
        sync_queue::{SyncOperation, SyncPage, SyncState},
    },
};
use std::sync::Mutex;

struct Fixture {
    outcome: PostOutcome,
    failure: bool,
    delayed: bool,
    connected: bool,
    needs_verification: bool,
    reject_inspection: bool,
}
static FIXTURE: Mutex<Fixture> = Mutex::new(Fixture {
    outcome: PostOutcome::HighestScoreConfirmed,
    failure: false,
    delayed: false,
    connected: true,
    needs_verification: false,
    reject_inspection: false,
});

pub fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("account-verification" | "account-sync-history")
    )
}

struct HistoryFixture {
    operations: Vec<SyncOperation>,
    review_revision: u64,
    review: Option<(u64, Vec<i64>)>,
    failure: bool,
    delayed: bool,
}
static HISTORY: Mutex<Option<HistoryFixture>> = Mutex::new(None);
fn history_fixture() -> HistoryFixture {
    let operations = (1..=31)
        .map(|id| SyncOperation {
            operation_id: id,
            post_id: id as u64 + 1000,
            target_vote: 3,
            base_vote: Some(0),
            revision: 0,
            state: match id {
                27 => SyncState::Pending,
                28 => SyncState::Unknown,
                29 => SyncState::Conflict,
                30 => SyncState::Failed,
                31 => SyncState::Paused,
                _ => SyncState::Confirmed,
            },
        })
        .collect();
    HistoryFixture {
        operations,
        review_revision: 0,
        review: None,
        failure: false,
        delayed: false,
    }
}
#[tauri::command]
pub fn configure_sync_history_smoke(failure: bool, delayed: bool) -> Result<(), AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let mut fixture = HISTORY.lock().expect("测试夹具锁");
    let fixture = fixture.get_or_insert_with(history_fixture);
    fixture.failure = failure;
    fixture.delayed = delayed;
    Ok(())
}
pub async fn sync_history(query: SyncHistoryQuery) -> Result<SyncHistoryPage, AppError> {
    if !FIXTURE.lock().expect("测试夹具锁").connected
        || query.site != Site::Yandere
        || query.session_generation != 1
    {
        return Err(AppError::cancelled());
    }
    let (page, review_id, delayed) = {
        let mut fixture = HISTORY.lock().expect("测试夹具锁");
        let fixture = fixture.get_or_insert_with(history_fixture);
        let mut items: Vec<_> = fixture
            .operations
            .iter()
            .filter(|op| {
                op.operation_id > query.after.unwrap_or(0)
                    && (!query.confirmed_only || op.state == SyncState::Confirmed)
            })
            .take(25)
            .cloned()
            .collect();
        let more = items.len() > 24;
        items.truncate(24);
        let next_after = if more {
            items.last().map(|op| op.operation_id)
        } else {
            None
        };
        fixture.review = None;
        let review_id = if query.confirmed_only && !items.is_empty() {
            fixture.review_revision += 1;
            let id = fixture.review_revision;
            fixture.review = Some((id, items.iter().map(|op| op.operation_id).collect()));
            Some(id)
        } else {
            None
        };
        (SyncPage { items, next_after }, review_id, fixture.delayed)
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    Ok(SyncHistoryPage {
        session_generation: 1,
        page,
        review_id,
    })
}
pub fn clear_sync_history(query: ClearHistoryQuery) -> Result<u32, AppError> {
    if !FIXTURE.lock().expect("测试夹具锁").connected
        || query.site != Site::Yandere
        || query.session_generation != 1
    {
        return Err(AppError::cancelled());
    }
    let mut fixture = HISTORY.lock().expect("测试夹具锁");
    let fixture = fixture.get_or_insert_with(history_fixture);
    if fixture.failure {
        fixture.review = None;
        return Err(AppError::new(
            "cancelled",
            "synthetic_private_history_response",
        ));
    }
    let (id, operations) = fixture.review.take().ok_or_else(AppError::cancelled)?;
    if id != query.review_id {
        return Err(AppError::cancelled());
    }
    fixture
        .operations
        .retain(|op| !operations.contains(&op.operation_id));
    Ok(operations.len() as u32)
}
pub async fn inspect_sync(query: SyncInspectionQuery) -> Result<SyncInspection, AppError> {
    use crate::accounts::sync::SyncOutcome;
    let (outcome, failure, delayed) = {
        let mut fixture = FIXTURE.lock().expect("测试夹具锁");
        if fixture.reject_inspection {
            fixture.connected = false;
            return Err(AppError::new(
                "credentials_rejected",
                "synthetic_private_rejection",
            ));
        }
        if !fixture.connected || query.site != Site::Yandere || query.session_generation != 1 {
            return Err(AppError::cancelled());
        }
        (fixture.outcome, fixture.failure, fixture.delayed)
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    if failure {
        return Err(AppError::new(
            "collection_session_unverified",
            "synthetic_private_inspection_response",
        ));
    }
    let mut fixture = HISTORY.lock().expect("测试夹具锁");
    let fixture = fixture.get_or_insert_with(history_fixture);
    let operation = fixture
        .operations
        .iter_mut()
        .find(|op| op.operation_id == query.operation_id)
        .ok_or_else(AppError::cancelled)?;
    if !matches!(
        operation.state,
        SyncState::Unknown | SyncState::Paused | SyncState::Pending
    ) {
        return Err(AppError::cancelled());
    }
    let confirmed = outcome == PostOutcome::HighestScoreConfirmed;
    operation.state = if confirmed {
        SyncState::Confirmed
    } else {
        SyncState::Unknown
    };
    operation.revision += 1;
    fixture.review = None;
    Ok(SyncInspection {
        session_generation: 1,
        operation_id: query.operation_id,
        observation: PostObservation {
            outcome,
            score: match outcome {
                PostOutcome::HighestScoreConfirmed => Some(3),
                PostOutcome::LowerScoreObserved => Some(2),
                _ => None,
            },
        },
        outcome: if confirmed {
            SyncOutcome::Confirmed
        } else {
            SyncOutcome::Unknown
        },
    })
}
#[tauri::command]
pub fn configure_sync_rejection_smoke(rejected: bool) -> Result<(), AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    FIXTURE.lock().expect("测试夹具锁").reject_inspection = rejected;
    Ok(())
}
#[tauri::command]
pub fn configure_verification_smoke(
    outcome: String,
    failure: bool,
    delayed: bool,
) -> Result<(), AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let outcome = match outcome.as_str() {
        "highestScoreConfirmed" => PostOutcome::HighestScoreConfirmed,
        "lowerScoreObserved" => PostOutcome::LowerScoreObserved,
        "noVoteEvidence" => PostOutcome::NoVoteEvidence,
        "postUnavailable" => PostOutcome::PostUnavailable,
        _ => return Err(AppError::contract()),
    };
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    fixture.outcome = outcome;
    fixture.failure = failure;
    fixture.delayed = delayed;
    Ok(())
}
pub fn status(site: Site) -> Result<ReadStatus, AppError> {
    if site != Site::Yandere {
        return Err(AppError::contract());
    }
    let connected = FIXTURE.lock().expect("测试夹具锁").connected;
    Ok(ReadStatus {
        identity: connected.then(|| CheckReport {
            site,
            remote_user_id: 7,
            username: "synthetic_user".into(),
            application_login: true,
        }),
        session_generation: connected.then_some(1),
        pending: false,
        progress: None,
    })
}
pub fn page(query: ReadQuery) -> Result<ReadPage, AppError> {
    let fixture = FIXTURE.lock().expect("测试夹具锁");
    if !fixture.connected || query.site != Site::Yandere || query.session_generation != 1 {
        return Err(AppError::contract());
    }
    Ok(ReadPage {
        session_generation: 1,
        page: MirrorPage {
            items: vec![MirrorEntry {
                post_id: 1000,
                my_vote: Some(3),
                favorite: Some(true),
                needs_verification: fixture.needs_verification,
                post: Some(ViewedPost {
                    site: Site::Yandere,
                    post_id: 1000,
                    width: 800,
                    height: 600,
                    uploader: "synthetic_uploader".into(),
                    content_rating: ContentRating::Safe,
                    aggregate_score: 21,
                    tags: vec!["synthetic_tag".into()],
                }),
            }],
            next_before: None,
        },
    })
}
pub async fn verify(query: VerifyQuery) -> Result<ReadVerification, AppError> {
    let (outcome, delayed) = {
        let mut fixture = FIXTURE.lock().expect("测试夹具锁");
        if !fixture.connected
            || query.site != Site::Yandere
            || query.session_generation != 1
            || query.post_id != 1000
        {
            return Err(AppError::contract());
        }
        if fixture.failure {
            return Err(AppError::new(
                "collection_session_unverified",
                "synthetic_remote_content",
            ));
        }
        if !fixture.delayed {
            fixture.needs_verification = fixture.outcome != PostOutcome::HighestScoreConfirmed;
        }
        (fixture.outcome, fixture.delayed)
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let score = match outcome {
        PostOutcome::HighestScoreConfirmed => Some(3),
        PostOutcome::LowerScoreObserved => Some(2),
        _ => None,
    };
    Ok(ReadVerification {
        session_generation: 1,
        post_id: 1000,
        observation: PostObservation { outcome, score },
    })
}
pub fn logout() -> Result<(), AppError> {
    FIXTURE.lock().expect("测试夹具锁").connected = false;
    Ok(())
}
