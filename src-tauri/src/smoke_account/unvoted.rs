//! 仅合成未评分查询DTO，不发网络、不读取账号秘密或业务存储。
use crate::{
    core::{AppError, Site},
    providers::{
        account_read::{ReadUnvoted, VerifyQuery},
        collection_check::UnvotedReport,
    },
};
use std::sync::Mutex;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Consistent,
    WrongSession,
    WrongPost,
    WrongQuery,
    InvalidReport,
    Failure,
    Delayed,
}
static CONTROL: Mutex<Control> = Mutex::new(Control::Consistent);

#[tauri::command]
pub fn configure_unvoted_smoke(control: Control) -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("account-samples") {
        return Err(AppError::contract());
    }
    *CONTROL.lock().expect("未评分测试锁") = control;
    Ok(())
}

pub async fn probe(query: VerifyQuery) -> Result<ReadUnvoted, AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("account-samples")
        || query.site != Site::Yandere
        || query.session_generation != 1
        || !super::FIXTURE.lock().expect("测试夹具锁").connected
    {
        return Err(AppError::contract());
    }
    let control = *CONTROL.lock().expect("未评分测试锁");
    if matches!(control, Control::Delayed) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    if matches!(control, Control::Failure) {
        return Err(AppError::new(
            "collection_unvoted_unverified",
            "synthetic_private_unvoted_body",
        ));
    }
    Ok(ReadUnvoted {
        session_generation: if matches!(control, Control::WrongSession) {
            2
        } else {
            1
        },
        post_id: query.post_id + u64::from(matches!(control, Control::WrongPost)),
        report: UnvotedReport {
            query_kind: if matches!(control, Control::WrongQuery) {
                "legacyFav"
            } else {
                "unvotedPost"
            },
            target_matched: true,
            scored_control_excluded: true,
            target_rechecked: true,
            session_reconfirmed: !matches!(control, Control::InvalidReport),
        },
    })
}
