//! 仅独立smoke场景替换三张离线夹具的后续租约来源，已有网格租约保持。
use crate::{
    core::AppError,
    resources::{Entry, Resources, Source},
};
use std::sync::Arc;
use tauri::State;
use tokio::sync::{Mutex as AsyncMutex, oneshot};

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Network,
    Response,
    InvalidImage,
    Pass,
    SlowPass,
}

#[tauri::command]
pub async fn configure_viewer_preview_smoke(
    post_id: u64,
    outcome: Outcome,
    state: State<'_, Arc<Resources>>,
) -> Result<(), AppError> {
    let denied = || AppError::new("invalid_input", "仅供离线预览重试夹具");
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("viewer-preview-retry")
        || !matches!(post_id, 1270237 | 1270235 | 1270233)
    {
        return Err(denied());
    }
    let entry = {
        let mut entries = state.entries.lock().expect("资源表锁");
        let suffix = format!("-yandere-{post_id}");
        let keys: Vec<_> = entries
            .keys()
            .filter(|key| key.ends_with(&suffix))
            .cloned()
            .collect();
        if keys.len() != 1 {
            return Err(denied());
        }
        let previous = entries.get(&keys[0]).ok_or_else(denied)?;
        if previous.authority.is_some()
            || !state.current(previous.generation)
            || !matches!(&previous.source, Source::Offline(_) | Source::Failure(_))
        {
            return Err(denied());
        }
        let source = match outcome {
            Outcome::Network => Source::Failure(AppError::network()),
            Outcome::Response => {
                Source::Failure(AppError::new("preview_failed", "合成预览响应失败"))
            }
            Outcome::InvalidImage => Source::Offline(b"invalid-svg".to_vec()),
            Outcome::Pass | Outcome::SlowPass => {
                Source::Offline(crate::resources::placeholder(post_id))
            }
        };
        let entry = Arc::new(Entry {
            authority: None,
            generation: previous.generation,
            source,
            read_lock: AsyncMutex::new(()),
        });
        entries.insert(keys[0].clone(), entry.clone());
        entry
    };
    if matches!(outcome, Outcome::SlowPass) {
        let (sender, receiver) = oneshot::channel();
        tauri::async_runtime::spawn(async move {
            let _guard = entry.read_lock.lock().await;
            let _ = sender.send(());
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        });
        receiver.await.map_err(|_| denied())?;
    }
    Ok(())
}
