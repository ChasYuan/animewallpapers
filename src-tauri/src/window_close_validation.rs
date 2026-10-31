//! 程序化GTK关闭请求，观测真实Tauri CloseRequested；只供独立下载夹具使用。
use crate::{core::AppError, downloads::manager::Downloads};
use std::sync::Arc;
use tauri::State;

fn phase() -> Option<&'static str> {
    match std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() {
        Ok("window-close-active") => Some("active"),
        Ok("window-close-recover") => Some("recover"),
        _ => None,
    }
}
fn error() -> AppError {
    AppError::new("native_close_probe", "窗口关闭夹具状态未就绪")
}

pub fn requested(label: &str, event: &tauri::WindowEvent) {
    if phase().is_some()
        && label == "main"
        && matches!(event, tauri::WindowEvent::CloseRequested { .. })
    {
        eprintln!("ANIMEWALLPAPER_NATIVE_CLOSE_REQUESTED_V1");
    }
}

#[tauri::command]
pub async fn request_native_window_close(
    window: tauri::WebviewWindow,
    downloads: State<'_, Arc<Downloads>>,
) -> Result<(), AppError> {
    let phase = phase().ok_or_else(error)?;
    if window.label() != "main" {
        return Err(error());
    }
    let page = downloads.page(None).await?;
    let activity = downloads.activity();
    let completed: Vec<_> = page
        .items
        .iter()
        .filter(|t| t.state == "completed" && !t.needs_verification)
        .map(|t| t.task_id)
        .collect();
    let transferring: Vec<_> = page
        .items
        .iter()
        .filter(|t| t.state == "transferring")
        .map(|t| t.task_id)
        .collect();
    let paused: Vec<_> = page
        .items
        .iter()
        .filter(|t| t.state == "paused")
        .map(|t| t.task_id)
        .collect();
    if page.items.len() != 2
        || completed.len() != 1
        || page.items.iter().any(|t| {
            t.site != crate::core::Site::Yandere || ![8_000_001, 8_000_002].contains(&t.post_id)
        })
        || (phase == "active"
            && (transferring.len() != 1
                || activity.len() != 1
                || !activity.iter().any(|a| {
                    a.received_bytes >= 8192 && a.total_bytes.is_some_and(|n| a.received_bytes < n)
                })))
        || (phase == "recover"
            && (paused.len() != 1 || !activity.is_empty() || downloads.recovery_status().running))
    {
        return Err(error());
    }
    eprintln!(
        "NATIVE_CLOSE_PROOF {}",
        serde_json::json!({"phase":phase,"completed":completed,"transferring":transferring,"paused":paused,"activity":activity})
    );
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        let parent = window.clone();
        window
            .run_on_main_thread(move || {
                if let Ok(native) = parent.gtk_window()
                    && native.is_visible()
                    && native.is_mapped()
                {
                    eprintln!("ANIMEWALLPAPER_NATIVE_CLOSE_MAPPED_V1");
                    native.close();
                } else {
                    eprintln!("NATIVE_CLOSE_UNAVAILABLE");
                }
            })
            .map_err(|_| error())?;
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    Err(AppError::new(
        "platform_unavailable",
        "原生关闭测试仅支持Linux",
    ))
}
