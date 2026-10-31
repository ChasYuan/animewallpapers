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
pub(super) mod continuation;
pub(super) mod pagination;
pub(super) mod unvoted;
#[cfg(feature = "account-write")]
pub(super) mod vote;
pub use pagination::probe_pagination;

struct Fixture {
    outcome: PostOutcome,
    lower_score: i32,
    nonfavorite: bool,
    failure: bool,
    delayed: bool,
    connected: bool,
    needs_verification: bool,
    reject_inspection: bool,
    transition_fault: u8,
    reject_status: bool,
    delay_status: bool,
    wrong_page_session: bool,
    old_mirror_scan: bool,
    pending_status: bool,
    accept_login: bool,
    synthetic_refresh: bool,
    verification_fault: Option<VerificationFault>,
    probe_completed: bool,
}
static FIXTURE: Mutex<Fixture> = Mutex::new(Fixture {
    outcome: PostOutcome::HighestScoreConfirmed,
    lower_score: 1,
    nonfavorite: false,
    failure: false,
    delayed: false,
    connected: true,
    needs_verification: false,
    reject_inspection: false,
    transition_fault: 0,
    reject_status: false,
    delay_status: false,
    wrong_page_session: false,
    old_mirror_scan: false,
    pending_status: false,
    accept_login: false,
    synthetic_refresh: false,
    verification_fault: None,
    probe_completed: false,
});

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VerificationFault {
    WrongSession,
    WrongPost,
    InvalidObservation,
    LostReceipt,
    LostReceiptAndRead,
    CancelReceipt,
    CancelReceiptAndRead,
    CancelBeforeProcessing,
    DisconnectedStatus,
    BusyStatus,
    ChangedStatusAfterProbe,
    WrongAvailabilitySession,
    FailedAvailability,
    DelayedAvailability,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionControl {
    Reset,
    RejectCancel,
    LostCancel,
    RejectLogout,
    LostLogout,
    RejectStatus,
    DelayStatus,
    WrongMirrorSession,
    OldMirrorScan,
    PendingStatus,
    AcceptLogin,
}

#[tauri::command]
pub fn configure_account_transition_smoke(control: TransitionControl) -> Result<(), AppError> {
    if !list_enabled() {
        return Err(AppError::contract());
    }
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    fixture.transition_fault = match control {
        TransitionControl::Reset => {
            fixture.connected = true;
            fixture.reject_status = false;
            fixture.delay_status = false;
            fixture.wrong_page_session = false;
            fixture.old_mirror_scan = false;
            fixture.pending_status = false;
            fixture.accept_login = false;
            fixture.synthetic_refresh = false;
            0
        }
        TransitionControl::RejectCancel => 1,
        TransitionControl::AcceptLogin => {
            fixture.accept_login = true;
            return Ok(());
        }
        TransitionControl::LostCancel => 2,
        TransitionControl::RejectLogout => 3,
        TransitionControl::LostLogout => 4,
        TransitionControl::RejectStatus => {
            fixture.reject_status = true;
            return Ok(());
        }
        TransitionControl::DelayStatus => {
            fixture.delay_status = true;
            return Ok(());
        }
        TransitionControl::WrongMirrorSession => {
            fixture.wrong_page_session = true;
            return Ok(());
        }
        TransitionControl::OldMirrorScan => {
            fixture.old_mirror_scan = true;
            return Ok(());
        }
        TransitionControl::PendingStatus => {
            fixture.pending_status = true;
            return Ok(());
        }
    };
    Ok(())
}

pub fn cancel() -> Result<(), AppError> {
    continuation::cancel();
    #[cfg(feature = "account-write")]
    vote::cancel()?;
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    let fault = fixture.verification_fault;
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("account-sync-history")
        && matches!(
            fault,
            Some(
                VerificationFault::CancelReceipt
                    | VerificationFault::CancelReceiptAndRead
                    | VerificationFault::CancelBeforeProcessing
            )
        )
    {
        if matches!(fault, Some(VerificationFault::CancelBeforeProcessing)) {
            fixture.pending_status = true;
        } else {
            drop(fixture);
            let mut history = HISTORY.lock().expect("测试历史锁");
            let history = history.get_or_insert_with(history_fixture);
            // 只用于固定的合成未决记录，模拟核验已提交而取消回执丢失。
            let operation = history
                .operations
                .iter_mut()
                .find(|item| item.operation_id == 28)
                .ok_or_else(AppError::contract)?;
            operation.state = SyncState::Confirmed;
            operation.revision += 1;
            history.review = None;
            history.read_failure = matches!(fault, Some(VerificationFault::CancelReceiptAndRead));
        }
        return Err(AppError::new(
            "storage",
            "synthetic_private_cancel_inspection_receipt",
        ));
    }
    if matches!(fixture.transition_fault, 1 | 2) {
        if fixture.transition_fault == 2 {
            fixture.connected = false;
        }
        fixture.transition_fault = 0;
        return Err(AppError::new("storage", "合成取消回执失败"));
    }
    // 默认合成迟到回执不撤销，用于前端代次保护。
    Ok(())
}

pub fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("account-verification"
            | "account-sync-history"
            | "account-viewer-selection"
            | "account-list-states"
            | "image-tag-search"
            | "account-samples")
    )
}

pub fn viewer_enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("account-viewer-selection" | "image-tag-search")
    )
}

pub fn viewer_failure() -> bool {
    viewer_enabled() && FIXTURE.lock().expect("测试夹具锁").failure
}

fn list_enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("account-list-states")
}

// 只供列表过渡故障：明确启用一次合成成功，不读取或记录输入材料，不发认证请求。
pub fn take_login() -> bool {
    if !list_enabled() {
        return false;
    }
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    let accepted = fixture.accept_login;
    fixture.accept_login = false;
    if accepted {
        fixture.connected = true;
        fixture.synthetic_refresh = true;
    }
    accepted
}
pub fn take_refresh() -> bool {
    if !list_enabled() {
        return false;
    }
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    let accepted = fixture.synthetic_refresh;
    fixture.synthetic_refresh = false;
    accepted
}

pub async fn before_page() -> Result<(), AppError> {
    if !list_enabled() {
        return Ok(());
    }
    let (failure, delayed) = {
        let fixture = FIXTURE.lock().expect("测试夹具锁");
        (fixture.failure, fixture.delayed)
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    if failure {
        return Err(AppError::new("storage", "合成账号镜像读取失败"));
    }
    Ok(())
}

struct HistoryFixture {
    operations: Vec<SyncOperation>,
    review_revision: u64,
    review: Option<(u64, Vec<i64>)>,
    failure: bool,
    delayed: bool,
    lose_receipt: u8,
    read_failure: bool,
    reads: u32,
    clears: u32,
    wrong_session: bool,
}
static HISTORY: Mutex<Option<HistoryFixture>> = Mutex::new(None);
#[cfg(feature = "account-write")]
pub fn record_vote_history(
    post_id: u64,
    base_vote: i32,
    target_vote: i32,
    state: Option<SyncState>,
) {
    let mut fixture = HISTORY.lock().expect("同步历史夹具锁");
    let fixture = fixture.get_or_insert_with(history_fixture);
    fixture.operations.retain(|item| item.operation_id != 77);
    if let Some(state) = state {
        fixture.operations.push(SyncOperation {
            operation_id: 77,
            post_id,
            base_vote: Some(base_vote),
            target_vote,
            revision: 0,
            state,
        });
    }
}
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
        lose_receipt: 0,
        read_failure: false,
        reads: 0,
        clears: 0,
        wrong_session: false,
    }
}
#[tauri::command]
pub fn configure_sync_history_smoke(
    failure: bool,
    delayed: bool,
    control: Option<HistoryControl>,
) -> Result<HistoryStats, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let mut fixture = HISTORY.lock().expect("测试夹具锁");
    let fixture = fixture.get_or_insert_with(history_fixture);
    match control {
        Some(HistoryControl::Reset) => *fixture = history_fixture(),
        Some(HistoryControl::LargeIntegers) => {
            *fixture = history_fixture();
            for operation in &mut fixture.operations {
                operation.operation_id += 9_007_199_254_741_000;
                operation.revision = 9_007_199_254_741_000;
            }
        }
        Some(HistoryControl::LoseReceipt) => fixture.lose_receipt = 1,
        Some(HistoryControl::LoseReceiptAndRead) => fixture.lose_receipt = 2,
        Some(HistoryControl::WrongClearCount) => fixture.lose_receipt = 3,
        Some(HistoryControl::ResumeRead) => {
            fixture.read_failure = false;
            fixture.wrong_session = false;
        }
        Some(HistoryControl::WrongSession) => fixture.wrong_session = true,
        Some(HistoryControl::UnresolvedEmpty) => {
            for operation in &mut fixture.operations {
                operation.state = SyncState::Confirmed;
            }
        }
        None => {}
    }
    fixture.failure = failure;
    fixture.delayed = delayed;
    Ok(HistoryStats {
        reads: fixture.reads,
        clears: fixture.clears,
        remaining: fixture.operations.len(),
    })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryControl {
    Reset,
    LargeIntegers,
    LoseReceipt,
    LoseReceiptAndRead,
    ResumeRead,
    WrongSession,
    UnresolvedEmpty,
    WrongClearCount,
}
#[derive(serde::Serialize)]
pub struct HistoryStats {
    reads: u32,
    clears: u32,
    remaining: usize,
}
pub async fn sync_history(query: SyncHistoryQuery) -> Result<SyncHistoryPage, AppError> {
    if !FIXTURE.lock().expect("测试夹具锁").connected
        || query.site != Site::Yandere
        || query.session_generation != 1
    {
        return Err(AppError::cancelled());
    }
    let (page, review_id, delayed, wrong_session) = {
        let mut fixture = HISTORY.lock().expect("测试夹具锁");
        let fixture = fixture.get_or_insert_with(history_fixture);
        fixture.reads += 1;
        if fixture.read_failure {
            return Err(AppError::new("storage", "synthetic_private_history_read"));
        }
        let mut items: Vec<_> = fixture
            .operations
            .iter()
            .filter(|op| {
                op.operation_id > query.after.unwrap_or(0)
                    && query.post_id.is_none_or(|post| op.post_id == post)
                    && (!query.confirmed_only || op.state == SyncState::Confirmed)
                    && (!query.unresolved_only
                        || matches!(
                            op.state,
                            SyncState::Pending
                                | SyncState::Submitting
                                | SyncState::Unknown
                                | SyncState::Paused
                                | SyncState::Conflict
                        ))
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
        (
            SyncPage { items, next_after },
            review_id,
            fixture.delayed,
            fixture.wrong_session,
        )
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    Ok(SyncHistoryPage {
        session_generation: if wrong_session { 2 } else { 1 },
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
    fixture.clears += 1;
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
    let loss = std::mem::take(&mut fixture.lose_receipt);
    if loss == 3 {
        return Ok(25);
    }
    if loss != 0 {
        fixture.read_failure = loss == 2;
        return Err(AppError::new("storage", "synthetic_private_clear_receipt"));
    }
    Ok(operations.len() as u32)
}
pub async fn inspect_sync(query: SyncInspectionQuery) -> Result<SyncInspection, AppError> {
    use crate::accounts::sync::SyncOutcome;
    let (outcome, score, failure, delayed, fault) = {
        let mut fixture = FIXTURE.lock().expect("测试夹具锁");
        if matches!(
            fixture.verification_fault,
            Some(
                VerificationFault::CancelReceipt
                    | VerificationFault::CancelReceiptAndRead
                    | VerificationFault::CancelBeforeProcessing
            )
        ) && query.operation_id != 28
        {
            return Err(AppError::contract());
        }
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
        (
            fixture.outcome,
            fixture.lower_score,
            fixture.failure,
            fixture.delayed,
            fixture.verification_fault,
        )
    };
    if delayed {
        let millis = if matches!(fault, Some(VerificationFault::CancelBeforeProcessing)) {
            1800
        } else {
            500
        };
        tokio::time::sleep(std::time::Duration::from_millis(millis)).await;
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
        SyncState::Unknown | SyncState::Paused | SyncState::Pending | SyncState::Conflict
    ) {
        return Err(AppError::cancelled());
    }
    let observed = match outcome {
        PostOutcome::HighestScoreConfirmed => Some(3),
        PostOutcome::LowerScoreObserved if score == 2 => Some(2),
        _ => None,
    };
    let (state, result) = match observed {
        Some(score) if score == operation.target_vote => {
            (SyncState::Confirmed, SyncOutcome::Confirmed)
        }
        Some(score) if Some(score) == operation.base_vote => {
            (SyncState::Paused, SyncOutcome::RetryRequired)
        }
        Some(_) => (SyncState::Conflict, SyncOutcome::Conflict),
        None => (SyncState::Unknown, SyncOutcome::Unknown),
    };
    operation.state = state;
    operation.revision += 1;
    fixture.review = None;
    if matches!(fault, Some(VerificationFault::CancelBeforeProcessing)) {
        FIXTURE.lock().expect("测试夹具锁").pending_status = false;
    }
    if matches!(
        fault,
        Some(VerificationFault::LostReceipt | VerificationFault::LostReceiptAndRead)
    ) {
        fixture.read_failure = matches!(fault, Some(VerificationFault::LostReceiptAndRead));
        return Err(AppError::new(
            "storage",
            "synthetic_private_inspection_receipt",
        ));
    }
    Ok(SyncInspection {
        session_generation: if matches!(fault, Some(VerificationFault::WrongSession)) {
            2
        } else {
            1
        },
        operation_id: if matches!(fault, Some(VerificationFault::WrongPost)) {
            query.operation_id + 1
        } else {
            query.operation_id
        },
        observation: PostObservation {
            outcome,
            score: match outcome {
                PostOutcome::HighestScoreConfirmed => Some(3),
                PostOutcome::LowerScoreObserved => Some(score),
                _ => None,
            },
        },
        outcome: result,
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
    fault: Option<VerificationFault>,
    score: Option<i32>,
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
    if score.is_some_and(|score| !matches!(score, 1 | 2)) {
        return Err(AppError::contract());
    }
    fixture.outcome = outcome;
    fixture.lower_score = score.unwrap_or(1);
    fixture.failure = failure;
    fixture.delayed = delayed;
    fixture.verification_fault = fault;
    fixture.probe_completed = false;
    Ok(())
}
pub async fn before_status() {
    let delayed = {
        let mut fixture = FIXTURE.lock().expect("测试夹具锁");
        std::mem::take(&mut fixture.delay_status)
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

pub fn status(site: Site) -> Result<ReadStatus, AppError> {
    if site != Site::Yandere {
        return Err(AppError::contract());
    }
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    if std::mem::take(&mut fixture.reject_status) {
        return Err(AppError::new("storage", "合成权威状态读取失败"));
    }
    let connected = fixture.connected
        && !(viewer_enabled()
            && matches!(
                fixture.verification_fault,
                Some(VerificationFault::DisconnectedStatus)
            ));
    let changed = viewer_enabled()
        && fixture.probe_completed
        && matches!(
            fixture.verification_fault,
            Some(VerificationFault::ChangedStatusAfterProbe)
        );
    let (can_continue, progress) = continuation::progress(connected);
    Ok(ReadStatus {
        limits: Default::default(),
        can_continue,
        identity: connected.then(|| CheckReport {
            site,
            remote_user_id: 7,
            username: "synthetic_user".into(),
            application_login: true,
        }),
        session_generation: connected.then_some(if changed { 2 } else { 1 }),
        pending: fixture.pending_status
            || (viewer_enabled()
                && matches!(
                    fixture.verification_fault,
                    Some(VerificationFault::BusyStatus)
                )),
        progress,
    })
}
pub async fn vote_availability(
    query: VerifyQuery,
) -> Result<crate::providers::account_read::VoteAvailability, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let fault = FIXTURE.lock().expect("测试夹具锁").verification_fault;
    if matches!(fault, Some(VerificationFault::FailedAvailability)) {
        return Err(AppError::new("storage", "synthetic_private_availability"));
    }
    if matches!(fault, Some(VerificationFault::DelayedAvailability)) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let current = status(query.site)?;
    if current.identity.is_none() || current.session_generation != Some(query.session_generation) {
        return Err(AppError::cancelled());
    }
    if current.pending {
        return Err(AppError::new("busy", "合成账号正在读取"));
    }
    #[cfg(feature = "account-write")]
    let scope = Some(vote::scope().map(|scope| scope.post_id));
    #[cfg(not(feature = "account-write"))]
    let scope = None;
    // 仅UI替身；不创建真实会话、审阅或队列。
    let mut result =
        crate::providers::account_read::VoteAvailability::for_session(&query, 0, scope)?;
    if matches!(fault, Some(VerificationFault::WrongAvailabilitySession)) {
        result.session_generation += 1;
    }
    Ok(result)
}
pub fn page(query: ReadQuery) -> Result<ReadPage, AppError> {
    let fixture = FIXTURE.lock().expect("测试夹具锁");
    if !fixture.connected || query.site != Site::Yandere || query.session_generation != 1 {
        return Err(AppError::contract());
    }
    let list_ids: Vec<u64> = if list_enabled() && query.rating != crate::core::Rating::Explicit {
        if query.before.is_none() {
            (3..=26).rev().collect()
        } else {
            vec![2, 1]
        }
    } else {
        Vec::new()
    };
    let ids: &[u64] = if fixture.nonfavorite {
        &[]
    } else if list_enabled() {
        &list_ids
    } else if viewer_enabled() {
        &[1270237, 1270235]
    } else {
        &[1000]
    };
    Ok(ReadPage {
        session_generation: if fixture.wrong_page_session { 2 } else { 1 },
        page: MirrorPage {
            items: ids
                .iter()
                .map(|&post_id| {
                    #[cfg(feature = "account-write")]
                    let (score, unknown) = vote::viewer_mirror(post_id).unwrap_or((3, false));
                    #[cfg(not(feature = "account-write"))]
                    let (score, unknown) = (3, false);
                    MirrorEntry {
                        post_id,
                        my_vote: Some(score),
                        favorite: Some(score == 3),
                        needs_verification: fixture.needs_verification || unknown,
                        seen_in_current_scan: !fixture.old_mirror_scan,
                        post: Some(ViewedPost {
                            site: Site::Yandere,
                            post_id,
                            width: 800,
                            height: 600,
                            uploader: "synthetic_uploader".into(),
                            content_rating: ContentRating::Safe,
                            aggregate_score: 21,
                            tags: vec!["synthetic_tag".into()],
                        }),
                    }
                })
                .collect(),
            next_before: (list_enabled() && query.before.is_none() && !list_ids.is_empty())
                .then_some(3),
        },
    })
}
pub async fn probe(query: VerifyQuery) -> Result<ReadVerification, AppError> {
    let (outcome, failure, delayed, fault) = {
        let fixture = FIXTURE.lock().expect("测试夹具锁");
        if !fixture.connected
            || query.site != Site::Yandere
            || query.session_generation != 1
            || !(1..=9_007_199_254_740_991).contains(&query.post_id)
        {
            return Err(AppError::contract());
        }
        (
            fixture.outcome,
            fixture.failure,
            fixture.delayed,
            fixture.verification_fault,
        )
    };
    eprintln!("SMOKE_ACCOUNT_SAMPLE_POST {}", query.post_id);
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    if failure {
        return Err(AppError::new(
            "collection_session_unverified",
            "synthetic_private_sample_body",
        ));
    }
    FIXTURE.lock().expect("测试夹具锁").probe_completed = true;
    Ok(ReadVerification {
        session_generation: query.session_generation
            + u64::from(matches!(fault, Some(VerificationFault::WrongSession))),
        post_id: query.post_id + u64::from(matches!(fault, Some(VerificationFault::WrongPost))),
        observation: PostObservation {
            outcome,
            score: match outcome {
                PostOutcome::HighestScoreConfirmed => Some(3),
                PostOutcome::LowerScoreObserved => Some(if query.post_id == 1001 { 1 } else { 2 }),
                _ => None,
            },
        },
    })
}
pub async fn verify(query: VerifyQuery) -> Result<ReadVerification, AppError> {
    let (outcome, lower_score, delayed, fault) = {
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
            match (fixture.outcome, fixture.lower_score) {
                (PostOutcome::HighestScoreConfirmed, _) => {
                    fixture.nonfavorite = false;
                    fixture.needs_verification = false;
                }
                (PostOutcome::LowerScoreObserved, 2) => {
                    fixture.nonfavorite = true;
                    fixture.needs_verification = false;
                }
                _ => fixture.needs_verification = true,
            }
        }
        (
            fixture.outcome,
            fixture.lower_score,
            fixture.delayed,
            fixture.verification_fault,
        )
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let score = match outcome {
        PostOutcome::HighestScoreConfirmed => Some(3),
        PostOutcome::LowerScoreObserved => Some(lower_score),
        _ => None,
    };
    Ok(ReadVerification {
        session_generation: if matches!(fault, Some(VerificationFault::WrongSession)) {
            2
        } else {
            1
        },
        post_id: if matches!(fault, Some(VerificationFault::WrongPost)) {
            1001
        } else {
            1000
        },
        observation: PostObservation {
            outcome,
            score: if matches!(fault, Some(VerificationFault::InvalidObservation)) {
                Some(0)
            } else {
                score
            },
        },
    })
}
pub fn logout() -> Result<(), AppError> {
    let mut fixture = FIXTURE.lock().expect("测试夹具锁");
    let fault = std::mem::take(&mut fixture.transition_fault);
    if fault != 3 {
        fixture.connected = false;
    }
    if matches!(fault, 3 | 4) {
        return Err(AppError::new("storage", "合成退出回执失败"));
    }
    Ok(())
}
