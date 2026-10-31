//! 只读分页入口的合成DTO与迟到／错误；不发网络、不读取真实身份或业务存储。
use crate::{
    core::{AppError, Site},
    providers::{
        account_read::{PaginationQuery, ReadPagination},
        collection_check::PaginationReport,
    },
};
use std::sync::Mutex;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    FullWindow,
    ShortPage,
    Empty,
    UnknownVotes,
    Failure,
    WrongSession,
    WrongQuery,
    InvalidReport,
    Delayed,
}
static CONTROL: Mutex<Control> = Mutex::new(Control::FullWindow);

#[tauri::command]
pub fn configure_pagination_smoke(control: Control) -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("account-samples") {
        return Err(AppError::contract());
    }
    *CONTROL.lock().expect("分页测试锁") = control;
    Ok(())
}

pub async fn probe_pagination(query: PaginationQuery) -> Result<ReadPagination, AppError> {
    if !super::enabled()
        || query.site != Site::Yandere
        || query.session_generation != 1
        || !super::FIXTURE.lock().expect("测试夹具锁").connected
    {
        return Err(AppError::contract());
    }
    let control = *CONTROL.lock().expect("分页测试锁");
    if matches!(control, Control::Delayed) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    if matches!(control, Control::Failure) {
        return Err(AppError::new(
            "collection_contract",
            "synthetic_private_pagination_body",
        ));
    }
    let sizes = match control {
        Control::ShortPage => vec![24, 2],
        Control::Empty => vec![0],
        Control::UnknownVotes => vec![2],
        _ => vec![24, 24, 24],
    };
    let sampled = sizes.iter().sum();
    Ok(ReadPagination {
        session_generation: if matches!(control, Control::WrongSession) {
            2
        } else {
            1
        },
        report: PaginationReport {
            query_kind: if matches!(control, Control::WrongQuery) {
                "legacyFav"
            } else {
                "score3"
            },
            reached_short_page: sizes.last().is_some_and(|size| *size < 24),
            page_sizes: sizes,
            sampled_posts: if matches!(control, Control::InvalidReport) {
                73
            } else {
                sampled
            },
            scores_observed: if matches!(control, Control::Empty | Control::UnknownVotes) {
                vec![]
            } else {
                vec![3]
            },
            unmapped_posts: if matches!(control, Control::UnknownVotes) {
                2
            } else {
                0
            },
            first_page_rechecked: true,
        },
    })
}
