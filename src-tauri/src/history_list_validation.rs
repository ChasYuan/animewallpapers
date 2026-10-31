//! 独立历史列表冒烟：固定本地夹具及读取故障，不访问源站。
use crate::{
    core::{AppError, ContentRating, Post, Rating, SearchSpec, Site},
    storage::Storage,
};
use std::sync::atomic::{AtomicU8, Ordering};

static CONTROL: AtomicU8 = AtomicU8::new(0);
static WRITE_CONTROL: AtomicU8 = AtomicU8::new(0);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Pass,
    SlowFailure,
    Failure,
    Seed,
    RejectClear,
    LoseClearReceipt,
    LoseClearAndRead,
}

fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("history-list-states" | "download-history" | "history-integer-seed")
    )
}

pub async fn control(control: Control, storage: &Storage) -> Result<(), AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供历史列表测试"));
    }
    WRITE_CONTROL.store(0, Ordering::SeqCst);
    let value = match control {
        Control::Pass => 0,
        Control::SlowFailure => 1,
        Control::Failure => 2,
        Control::RejectClear => {
            WRITE_CONTROL.store(1, Ordering::SeqCst);
            0
        }
        Control::LoseClearReceipt => {
            WRITE_CONTROL.store(2, Ordering::SeqCst);
            0
        }
        Control::LoseClearAndRead => {
            WRITE_CONTROL.store(3, Ordering::SeqCst);
            0
        }
        Control::Seed => {
            if !matches!(
                std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
                Ok("history-list-states" | "history-integer-seed")
            ) {
                return Err(AppError::new(
                    "invalid_input",
                    "下载历史测试不允许历史夹具写入",
                ));
            }
            storage.clear_search_history().await?;
            storage.clear_view_history().await?;
            for id in 1..=25 {
                let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
                spec.tags = vec![format!("history_fixture_{id}")];
                storage.save_search(spec).await?;
                storage
                    .record_view(Post {
                        site: Site::Yandere,
                        post_id: id,
                        width: 100,
                        height: 200,
                        uploader: "历史列表夹具".into(),
                        content_rating: ContentRating::Safe,
                        aggregate_score: 5,
                        tags: vec!["history_fixture".into()],
                        preview_token: String::new(),
                        source_url: None,
                        tag_types: Default::default(),
                        image_variants: Vec::new(),
                    })
                    .await?;
            }
            0
        }
    };
    CONTROL.store(value, Ordering::SeqCst);
    Ok(())
}

pub fn before_clear() -> Result<(), AppError> {
    if enabled() && WRITE_CONTROL.load(Ordering::SeqCst) == 1 {
        return Err(AppError::new("storage", "合成清空提交前失败"));
    }
    Ok(())
}

pub fn after_clear() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    match WRITE_CONTROL.swap(0, Ordering::SeqCst) {
        2 => Err(AppError::new("storage", "合成清空提交后回执丢失")),
        3 => {
            CONTROL.store(2, Ordering::SeqCst);
            Err(AppError::new("storage", "合成清空提交后回执及读取失败"))
        }
        _ => Ok(()),
    }
}

pub async fn before_read() -> Result<(), AppError> {
    if !enabled() {
        return Ok(());
    }
    let control = CONTROL.load(Ordering::SeqCst);
    if control == 1 {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    if control != 0 {
        return Err(AppError::new("storage", "合成历史读取失败"));
    }
    Ok(())
}
