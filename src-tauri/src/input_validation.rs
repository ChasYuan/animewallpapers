//! 组合输入原生冒烟只记录调用数量，不记录标签、账号或请求正文。
use crate::{
    core::{AppError, ConnectionPath, Mode, Site},
    providers::tags::{Request, Suggestion, SuggestionPage},
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static SUGGESTIONS: AtomicU64 = AtomicU64::new(0);
static LISTS: AtomicU64 = AtomicU64::new(0);
static CANCELS: AtomicU64 = AtomicU64::new(0);
static EXPANDED: AtomicBool = AtomicBool::new(false);

#[derive(serde::Serialize)]
pub struct Stats {
    suggestions: u64,
    lists: u64,
    cancels: u64,
}

fn enabled() -> bool {
    matches!(
        std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
        Ok("composition-input" | "composition-popup")
    )
}

pub fn suggestion() {
    if enabled() {
        SUGGESTIONS.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn list() {
    if enabled() {
        LISTS.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn cancel() {
    if enabled() {
        CANCELS.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn expanded_candidates(query: &Request) -> Option<SuggestionPage> {
    if !enabled()
        || !EXPANDED.load(Ordering::SeqCst)
        || query.site != Site::Yandere
        || query.mode != Mode::Offline
        || query.prefix != "tat"
    {
        return None;
    }
    Some(SuggestionPage {
        items: (0..8)
            .map(|id| Suggestion {
                name: format!("tattoo_fixture_{id}"),
                post_count: None,
                tag_type: None,
            })
            .collect(),
        connection: ConnectionPath::Offline,
        fallback_reason: None,
    })
}

pub fn stats(expanded: Option<bool>) -> Result<Stats, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供组合输入测试"));
    }
    if let Some(expanded) = expanded {
        EXPANDED.store(expanded, Ordering::SeqCst);
    }
    Ok(Stats {
        suggestions: SUGGESTIONS.load(Ordering::SeqCst),
        lists: LISTS.load(Ordering::SeqCst),
        cancels: CANCELS.load(Ordering::SeqCst),
    })
}
