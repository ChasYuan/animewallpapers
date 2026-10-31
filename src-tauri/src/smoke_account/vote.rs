//! 仅显式account-samples的写回UI替身；不认证、不联网、不写业务数据库。
use crate::{
    accounts::sync::SyncOutcome,
    core::{AppError, Site},
    providers::account_read::{
        VoteConfirmation, VoteReceipt, VoteReviewQuery, VoteReviewReport, VoteReviewScope,
        VoteWriteScope,
    },
};
use std::sync::Mutex;
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Reset,
    Normal,
    WrongReview,
    UnknownRead,
    WrongReceipt,
    LostReceipt,
    Delayed,
    WrongScope,
    ScopeUnavailable,
    WrongHistory,
    MissingHistory,
    DelayedReview,
    DelayedReviewCancelReceipt,
    BaseTwo,
    WrongBaseReview,
}
struct Fixture {
    control: Control,
    review: Option<(u64, u64, i32)>,
    score: i32,
    mirror_vote: i32,
    mirror_unknown: bool,
    sent: usize,
    epoch: u64,
}
static STATE: Mutex<Fixture> = Mutex::new(Fixture {
    control: Control::Normal,
    review: None,
    score: 0,
    mirror_vote: 0,
    mirror_unknown: false,
    sent: 0,
    epoch: 0,
});
fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("account-samples" | "account-viewer-selection")
    )
}
fn post_id() -> u64 {
    if super::viewer_enabled() {
        1_270_237
    } else {
        1000
    }
}
#[derive(serde::Serialize)]
pub struct Stats {
    pub sent: usize,
    pub score: i32,
}
pub(super) fn viewer_mirror(post: u64) -> Option<(i32, bool)> {
    if !super::viewer_enabled() || post != post_id() {
        return None;
    }
    let state = STATE.lock().expect("写回UI夹具锁");
    Some((state.mirror_vote, state.mirror_unknown))
}
pub fn scope() -> Result<VoteWriteScope, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let s = STATE.lock().expect("写回UI夹具锁");
    if matches!(s.control, Control::ScopeUnavailable) {
        return Err(AppError::new("network", "synthetic_private_write_scope"));
    }
    Ok(VoteWriteScope {
        post_id: if matches!(s.control, Control::WrongScope) {
            0
        } else {
            post_id()
        },
        targets: vec![0, 3],
    })
}
pub fn configure(control: Control) -> Result<Stats, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let mut s = STATE.lock().expect("写回UI夹具锁");
    s.control = control;
    if matches!(control, Control::BaseTwo) {
        s.score = 2;
    }
    if matches!(control, Control::Reset) {
        s.review = None;
        s.score = 0;
        s.mirror_vote = 0;
        s.mirror_unknown = false;
        s.sent = 0;
        s.epoch += 1;
        super::record_vote_history(post_id(), 0, 3, None);
    }
    Ok(Stats {
        sent: s.sent,
        score: s.score,
    })
}
pub async fn review(query: VoteReviewQuery, generation: u64) -> Result<VoteReviewReport, AppError> {
    if !enabled() {
        return Err(AppError::contract());
    }
    let (delayed, epoch) = {
        let s = STATE.lock().expect("写回UI夹具锁");
        (
            matches!(
                s.control,
                Control::DelayedReview | Control::DelayedReviewCancelReceipt
            ),
            s.epoch,
        )
    };
    if delayed {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if STATE.lock().expect("写回UI夹具锁").epoch != epoch {
            return Err(AppError::cancelled());
        }
    }
    review_current(query, generation)
}
fn review_current(query: VoteReviewQuery, generation: u64) -> Result<VoteReviewReport, AppError> {
    if !enabled()
        || query.site != Site::Yandere
        || query.session_generation != 1
        || query.post_id != post_id()
        || ![0, 2, 3].contains(&query.target_vote)
    {
        return Err(AppError::contract());
    }
    let mut s = STATE.lock().expect("写回UI夹具锁");
    if matches!(s.control, Control::UnknownRead) {
        return Err(AppError::new(
            "vote_state_unknown",
            "synthetic_private_write_body",
        ));
    }
    if s.score == query.target_vote {
        return Err(AppError::new(
            "vote_target_unchanged",
            "synthetic_private_write_body",
        ));
    }
    crate::providers::account_read::require_controlled_transition(s.score, query.target_vote)?;
    s.review = Some((generation, query.post_id, query.target_vote));
    Ok(VoteReviewReport {
        session_generation: if matches!(s.control, Control::WrongReview) {
            2
        } else {
            1
        },
        review_id: generation,
        post_id: query.post_id,
        base_vote: if matches!(s.control, Control::WrongBaseReview) {
            2
        } else {
            s.score
        },
        target_vote: query.target_vote,
        username: "synthetic_user".into(),
    })
}
pub fn discard(query: VoteReviewScope) -> Result<(), AppError> {
    if !enabled() || query.site != Site::Yandere || query.session_generation != 1 {
        return Err(AppError::contract());
    }
    let mut s = STATE.lock().expect("写回UI夹具锁");
    if s.review.is_some_and(|r| r.0 == query.review_id) {
        s.review = None;
    }
    Ok(())
}
pub fn cancel() -> Result<(), AppError> {
    let mut s = STATE.lock().expect("写回UI夹具锁");
    s.review = None;
    s.epoch += 1;
    if matches!(s.control, Control::DelayedReviewCancelReceipt) {
        return Err(AppError::new(
            "storage",
            "synthetic_private_vote_review_cancel",
        ));
    }
    Ok(())
}
pub async fn confirm(query: VoteConfirmation) -> Result<VoteReceipt, AppError> {
    if !enabled() || query.site != Site::Yandere || query.session_generation != 1 {
        return Err(AppError::contract());
    }
    let (control, epoch, base_vote, target_vote) = {
        let mut s = STATE.lock().expect("写回UI夹具锁");
        let r = s.review.take().ok_or_else(AppError::cancelled)?;
        if r.0 != query.review_id || r.1 != query.confirmed_post_id {
            return Err(AppError::cancelled());
        }
        let base_vote = s.score;
        s.score = r.2;
        s.mirror_unknown = true;
        s.sent += 1;
        (s.control, s.epoch, base_vote, r.2)
    };
    super::record_vote_history(
        query.confirmed_post_id,
        base_vote,
        target_vote,
        Some(crate::storage::sync_queue::SyncState::Unknown),
    );
    if matches!(control, Control::Delayed) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if STATE.lock().expect("写回UI夹具锁").epoch != epoch {
            return Err(AppError::cancelled());
        }
    }
    if matches!(control, Control::LostReceipt) {
        return Err(AppError::network());
    }
    super::record_vote_history(
        if matches!(control, Control::WrongHistory) {
            999
        } else {
            query.confirmed_post_id
        },
        base_vote,
        target_vote,
        if matches!(control, Control::MissingHistory) {
            None
        } else {
            Some(crate::storage::sync_queue::SyncState::Confirmed)
        },
    );
    {
        let mut s = STATE.lock().expect("写回UI夹具锁");
        s.mirror_vote = target_vote;
        s.mirror_unknown = false;
    }
    Ok(VoteReceipt {
        session_generation: 1,
        post_id: if matches!(control, Control::WrongReceipt) {
            999
        } else {
            query.confirmed_post_id
        },
        operation_id: 77,
        outcome: SyncOutcome::Confirmed,
    })
}
