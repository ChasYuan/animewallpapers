//! Konachan网页会话：远端页面无Tauri／业务IPC权限。
#[cfg(target_os = "linux")]
pub(crate) mod cancel_slot;
#[cfg(target_os = "linux")]
pub(crate) mod scratch;
#[tauri::command]
pub fn clear_konachan_access(window: tauri::WebviewWindow) -> Result<(), crate::core::AppError> {
    let url = window
        .url()
        .map_err(|_| crate::core::AppError::contract())?;
    let local = url.username().is_empty()
        && url.password().is_none()
        && ((url.port().is_none()
            && matches!(
                (url.scheme(), url.host_str()),
                ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
            ))
            || (cfg!(debug_assertions)
                && url.scheme() == "http"
                && url.host_str() == Some("127.0.0.1")
                && url.port() == Some(1420)));
    if window.label() != "main" || !local {
        return Err(crate::core::AppError::new(
            "access_denied",
            "仅本地主窗口可结束网页会话",
        ));
    }
    #[cfg(target_os = "linux")]
    crate::providers::konachan::native::close();
    Ok(())
}
