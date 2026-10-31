pub(crate) mod credentials;
pub(crate) mod files;
pub(crate) mod startup;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCapabilities {
    pub directory_picker: bool,
    pub persistent_directory: bool,
    pub secure_storage: bool,
    pub recovery_selection: bool,
    pub system_open: bool,
}
pub fn capabilities() -> PlatformCapabilities {
    PlatformCapabilities {
        directory_picker: cfg!(target_os = "linux"),
        persistent_directory: cfg!(target_os = "linux"),
        secure_storage: cfg!(target_os = "linux"),
        recovery_selection: cfg!(target_os = "linux"),
        system_open: cfg!(any(target_os = "linux", target_os = "macos")),
    }
}
use crate::core::{AppError, Post, image::FileFormat, links::external_url};
use serde::Deserialize;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// 选择器返回本地路径只交给Rust；前端不能以字符串冒充一次用户选择。
pub async fn choose_download_directory(
    window: tauri::WebviewWindow,
) -> Result<Option<PathBuf>, AppError> {
    choose_local_directory(window, DirectoryPurpose::Download).await
}

#[derive(Clone, Copy)]
pub(crate) enum DirectoryPurpose {
    Download,
    FavoriteExport,
}

pub(crate) async fn choose_local_directory(
    window: tauri::WebviewWindow,
    purpose: DirectoryPurpose,
) -> Result<Option<PathBuf>, AppError> {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        use std::sync::{Arc, LazyLock};
        static SLOT: LazyLock<Arc<tokio::sync::Semaphore>> =
            LazyLock::new(|| Arc::new(tokio::sync::Semaphore::new(1)));
        let permit = SLOT
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::new("download_busy", "已有目录选择尚未结束"))?;
        let (mut sender, receiver) = tokio::sync::oneshot::channel();
        let parent = window.clone();
        window.run_on_main_thread(move || {
            gtk::glib::MainContext::default().spawn_local(async move {
                let _permit = permit;
                let Ok(parent) = parent.gtk_window() else {
                    let _ = sender.send(Err(AppError::new("download_directory_failed", "无法打开目录选择器")));
                    return;
                };
                let dialog = gtk::FileChooserNative::new(
                    Some(match purpose {
                        DirectoryPurpose::Download => "选择图片保存目录（本次运行有效）",
                        DirectoryPurpose::FavoriteExport => "选择收藏导出目录（本次运行有效）",
                    }), Some(&parent),
                    gtk::FileChooserAction::SelectFolder, Some("选择目录"), Some("取消"),
                );
                dialog.set_modal(true);
                dialog.set_local_only(true);
                dialog.set_create_folders(false);
                #[cfg(feature = "smoke-test")]
                if let Some((path, cancel)) = directory_smoke_selection(purpose) {
                    dialog.set_filename(&path);
                    let automated = dialog.clone();
                    gtk::glib::timeout_add_local_once(Duration::from_millis(750), move || {
                        // 只在显式smoke模式合成原生response；不将其称为实体输入验收。
                        let response = if cancel { gtk::ResponseType::Cancel }
                            else if automated.filename().as_ref() == Some(&path) { gtk::ResponseType::Accept }
                            else { gtk::ResponseType::Cancel };
                        use gtk::glib::translate::IntoGlib;
                        automated.emit_by_name::<()>("response", &[&response.into_glib()]);
                    });
                }
                let result = tokio::select! {
                    response = dialog.run_future() => {
                        if response == gtk::ResponseType::Accept {
                            dialog.filename().map(Some).ok_or_else(|| AppError::new("download_directory_failed", "未取得本地目录"))
                        } else { Ok(None) }
                    }
                    _ = sender.closed() => { dialog.destroy(); return; }
                };
                dialog.destroy();
                let _ = sender.send(result);
            });
        }).map_err(|_| AppError::new("download_directory_failed", "无法打开目录选择器"))?;
        receiver.await.map_err(|_| AppError::cancelled())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, purpose);
        Err(AppError::new(
            "platform_unavailable",
            "此平台尚未验证自选下载目录",
        ))
    }
}

#[cfg(all(target_os = "linux", feature = "smoke-test"))]
fn directory_smoke_selection(purpose: DirectoryPurpose) -> Option<(PathBuf, bool)> {
    let mode = std::env::var("ANIMEWALLPAPER_SMOKE").ok()?;
    if matches!(purpose, DirectoryPurpose::FavoriteExport) {
        if !matches!(
            mode.as_str(),
            "favorites-export-directory-save" | "favorites-export-directory-cancel"
        ) {
            return None;
        }
        let root = std::env::var_os("XDG_DATA_HOME")?;
        let path = PathBuf::from(root).join("favorite-export-selection-smoke");
        std::fs::create_dir_all(&path).ok()?;
        return Some((path, mode.ends_with("-cancel")));
    }
    if mode == "navigation-history" {
        use std::sync::atomic::{AtomicU8, Ordering};
        static PROMPTS: AtomicU8 = AtomicU8::new(0);
        let sequence = PROMPTS.fetch_add(1, Ordering::SeqCst);
        eprintln!("M0_DIRECTORY_PROMPT {}", sequence + 1);
        let path =
            PathBuf::from(std::env::var_os("XDG_DATA_HOME")?).join("directory-selection-smoke");
        std::fs::create_dir_all(&path).ok()?;
        return Some((path, sequence == 0));
    }
    if !matches!(
        mode.as_str(),
        "downloads-directory-save"
            | "downloads-permission-fail"
            | "downloads-directory-restore"
            | "downloads-directory-cancel"
            | "downloads-directory-remember-save"
            | "downloads-directory-remember-cancel"
            | "downloads-directory-remember-revoked"
    ) {
        return None;
    }
    // 只能选择本批XDG下的固定测试目录，不接受IPC或任意环境路径。
    let root = std::env::var_os("XDG_DATA_HOME")?;
    let path = PathBuf::from(root).join("directory-selection-smoke");
    std::fs::create_dir_all(&path).ok()?;
    Some((path, mode.ends_with("-cancel")))
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkTarget {
    Post,
    Source,
}

pub fn post_link(post: &Post, target: LinkTarget) -> Result<String, AppError> {
    match target {
        LinkTarget::Post if post.post_id > 0 && post.post_id <= 9_007_199_254_740_991 => {
            Ok(format!("{}/post/show/{}", post.site.origin(), post.post_id))
        }
        LinkTarget::Source => post
            .source_url
            .as_deref()
            .and_then(external_url)
            .ok_or_else(|| AppError::new("link_unavailable", "源站未提供可打开的网页来源")),
        _ => Err(AppError::new("link_unavailable", "帖子地址不可用")),
    }
}

pub fn open_browser(url: &str) -> Result<(), AppError> {
    let url =
        external_url(url).ok_or_else(|| AppError::new("resource_denied", "链接地址不可用"))?;
    #[cfg(target_os = "linux")]
    let command = Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let command = Command::new("/usr/bin/open");
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    return Err(AppError::new(
        "platform_unavailable",
        "此平台尚未支持打开网页",
    ));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        launch(
            command,
            OsStr::new(&url),
            "browser_open_failed",
            "未能交给系统浏览器，请检查默认浏览器设置",
        )
    }
}

#[derive(Clone, Copy)]
pub enum LocalTarget {
    File(FileFormat),
    Directory,
}

pub(crate) fn local_path(path: &Path, target: LocalTarget) -> Result<PathBuf, AppError> {
    let denied = || {
        AppError::new(
            "download_open_denied",
            "文件或保存目录不可用，未打开外部程序",
        )
    };
    if !path.is_absolute()
        || path
            .to_str()
            .is_none_or(|value| value.len() > 4096 || value.contains('\0'))
    {
        return Err(denied());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| denied())?;
    if metadata.file_type().is_symlink()
        || match target {
            LocalTarget::File(format) => {
                !metadata.is_file() || path.extension() != Some(OsStr::new(format.extension()))
            }
            LocalTarget::Directory => !metadata.is_dir(),
        }
    {
        return Err(denied());
    }
    if path.parent().is_some_and(|parent| {
        std::fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink())
    }) {
        return Err(denied());
    }
    std::fs::canonicalize(path).map_err(|_| denied())
}

/// 仅供Rust下载协调器传入已核验任务路径，IPC不接收自由路径或URL。
pub fn open_local(path: &Path, target: LocalTarget) -> Result<(), AppError> {
    let path = local_path(path, target)?;
    #[cfg(target_os = "linux")]
    let command = Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let command = Command::new("/usr/bin/open");
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    return Err(AppError::new(
        "platform_unavailable",
        "此平台尚未支持打开本地图片",
    ));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    launch(
        command,
        path.as_os_str(),
        "download_open_failed",
        "未能交给系统默认应用，请检查文件关联",
    )
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn launch(
    mut command: Command,
    argument: &OsStr,
    code: &'static str,
    message: &'static str,
) -> Result<(), AppError> {
    // 使用独立参数，不经shell，不向日志输出路径／地址。
    #[cfg(target_os = "linux")]
    restore_desktop_environment(&mut command, |key| std::env::var_os(key));
    let failed = || AppError::new(code, message);
    let mut child = command
        .arg(argument)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(failed())
                };
            }
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed());
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn restore_desktop_environment(
    command: &mut Command,
    read: impl Fn(&str) -> Option<std::ffi::OsString>,
) {
    if read("ANIMEWALLPAPER_DESKTOP_ENV_V1").as_deref() != Some(OsStr::new("1")) {
        return;
    }
    // 隔离目录和WebKit兼容选项只属于应用；系统处理器使用启动前的桌面环境。
    for key in [
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "GDK_BACKEND",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
    ] {
        let backup = format!("ANIMEWALLPAPER_DESKTOP_{key}");
        match read(&backup) {
            Some(value) => {
                command.env(key, value);
            }
            None => {
                command.env_remove(key);
            }
        }
        command.env_remove(backup);
    }
    // AppImage 的库、插件与数据搜索路径只用于本应用，不能传给系统处理器。
    if read("ANIMEWALLPAPER_APPIMAGE_ENV_V1").as_deref() == Some(OsStr::new("1")) {
        for key in [
            "PATH",
            "LD_LIBRARY_PATH",
            "LD_PRELOAD",
            "PYTHONPATH",
            "PYTHONHOME",
            "PERLLIB",
            "PYTHONDONTWRITEBYTECODE",
            "XDG_DATA_DIRS",
            "GI_TYPELIB_PATH",
            "GIO_MODULE_DIR",
            "GDK_PIXBUF_MODULE_FILE",
            "GTK_DATA_PREFIX",
            "GTK_EXE_PREFIX",
            "GTK_IM_MODULE_FILE",
            "GTK_PATH",
            "GTK_THEME",
            "GSETTINGS_SCHEMA_DIR",
            "QT_PLUGIN_PATH",
            "GST_PLUGIN_SYSTEM_PATH",
            "GST_PLUGIN_SYSTEM_PATH_1_0",
            "WEBKIT_EXEC_PATH",
            "WEBKIT_INJECTED_BUNDLE_PATH",
        ] {
            let backup = format!("ANIMEWALLPAPER_DESKTOP_{key}");
            match read(&backup) {
                Some(value) => {
                    command.env(key, value);
                }
                None => {
                    command.env_remove(key);
                }
            }
            command.env_remove(backup);
        }
        for key in [
            "APPDIR",
            "APPIMAGE",
            "ARGV0",
            "ANIMEWALLPAPER_APPIMAGE_ENV_V1",
        ] {
            command.env_remove(key);
        }
    }
    command.env_remove("ANIMEWALLPAPER_DESKTOP_ENV_V1");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn appimage_system_handler_restores_host_loader_and_drops_bundle_plugins() {
        use std::{collections::HashMap, ffi::OsString};
        let values = HashMap::from([
            ("ANIMEWALLPAPER_DESKTOP_ENV_V1", OsString::from("1")),
            ("ANIMEWALLPAPER_APPIMAGE_ENV_V1", OsString::from("1")),
            (
                "ANIMEWALLPAPER_DESKTOP_PATH",
                OsString::from("/usr/bin:/bin"),
            ),
            (
                "ANIMEWALLPAPER_DESKTOP_LD_LIBRARY_PATH",
                OsString::from("/host/lib"),
            ),
        ]);
        let mut command = Command::new("xdg-open");
        command.env("GTK_PATH", "/tmp/.mount_test/usr/lib/gtk-3.0");
        restore_desktop_environment(&mut command, |key| values.get(key).cloned());
        let environment: HashMap<_, _> = command.get_envs().collect();
        assert_eq!(
            environment.get(OsStr::new("PATH")),
            Some(&Some(OsStr::new("/usr/bin:/bin")))
        );
        assert_eq!(
            environment.get(OsStr::new("LD_LIBRARY_PATH")),
            Some(&Some(OsStr::new("/host/lib")))
        );
        for key in [
            "GTK_PATH",
            "GIO_MODULE_DIR",
            "LD_PRELOAD",
            "APPDIR",
            "APPIMAGE",
        ] {
            assert_eq!(environment.get(OsStr::new(key)), Some(&None));
        }
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn system_handler_restores_custom_unset_empty_and_non_utf8_desktop_values() {
        use std::{collections::HashMap, ffi::OsString, os::unix::ffi::OsStringExt};
        let config = OsString::from_vec(b"/desktop/config space-\xff".to_vec());
        let values = HashMap::from([
            ("ANIMEWALLPAPER_DESKTOP_ENV_V1", OsString::from("1")),
            ("ANIMEWALLPAPER_DESKTOP_XDG_CONFIG_HOME", config.clone()),
            ("ANIMEWALLPAPER_DESKTOP_XDG_CACHE_HOME", OsString::from("")),
            (
                "ANIMEWALLPAPER_DESKTOP_GDK_BACKEND",
                OsString::from("wayland"),
            ),
        ]);
        let mut command = Command::new("xdg-open");
        command.env("XDG_CONFIG_HOME", "/isolated/config");
        command.env("QT_QPA_PLATFORMTHEME", "desktop-theme");
        restore_desktop_environment(&mut command, |key| values.get(key).cloned());
        let environment: HashMap<_, _> = command.get_envs().collect();
        assert_eq!(
            environment.get(OsStr::new("XDG_CONFIG_HOME")),
            Some(&Some(config.as_os_str()))
        );
        assert_eq!(environment.get(OsStr::new("XDG_DATA_HOME")), Some(&None));
        assert_eq!(
            environment.get(OsStr::new("XDG_CACHE_HOME")),
            Some(&Some(OsStr::new("")))
        );
        assert_eq!(
            environment.get(OsStr::new("GDK_BACKEND")),
            Some(&Some(OsStr::new("wayland")))
        );
        assert_eq!(
            environment.get(OsStr::new("WEBKIT_DISABLE_DMABUF_RENDERER")),
            Some(&None)
        );
        assert_eq!(
            environment.get(OsStr::new("QT_QPA_PLATFORMTHEME")),
            Some(&Some(OsStr::new("desktop-theme")))
        );
        assert!(
            environment
                .iter()
                .filter(|(key, _)| key.to_string_lossy().starts_with("ANIMEWALLPAPER_DESKTOP_"))
                .all(|(_, value)| value.is_none())
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn direct_launch_without_valid_isolation_marker_preserves_desktop_environment() {
        for marker in [None, Some("unknown")] {
            let mut command = Command::new("xdg-open");
            command.env("XDG_CONFIG_HOME", "/custom/config");
            restore_desktop_environment(&mut command, |key| {
                (key == "ANIMEWALLPAPER_DESKTOP_ENV_V1")
                    .then_some(marker)
                    .flatten()
                    .map(Into::into)
            });
            assert_eq!(
                command.get_envs().collect::<Vec<_>>(),
                vec![(
                    OsStr::new("XDG_CONFIG_HOME"),
                    Some(OsStr::new("/custom/config"))
                )]
            );
        }
    }

    #[test]
    fn local_open_rejects_relative_missing_wrong_type_and_symlinks_without_launching() {
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-local-open-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        let jpg = path.join("preview $(literal).jpg");
        std::fs::write(&jpg, b"synthetic").unwrap();
        let png = path.join("preview.png");
        std::fs::write(&png, b"synthetic").unwrap();
        let jpeg = LocalTarget::File(FileFormat::Jpeg);
        let png_target = LocalTarget::File(FileFormat::Png);
        assert_eq!(local_path(&jpg, jpeg).unwrap(), jpg);
        assert_eq!(local_path(&png, png_target).unwrap(), png);
        assert_eq!(local_path(&path, LocalTarget::Directory).unwrap(), path);
        for (candidate, target) in [
            (PathBuf::from("relative.jpg"), jpeg),
            (path.join("missing.jpg"), jpeg),
            (png, jpeg),
            (jpg.clone(), png_target),
            (path.join("picture.svg"), png_target),
            (path.clone(), jpeg),
            (jpg.clone(), LocalTarget::Directory),
            (PathBuf::from("file:///tmp/file.jpg"), jpeg),
        ] {
            assert_eq!(
                local_path(&candidate, target).unwrap_err().code,
                "download_open_denied"
            );
        }
        #[cfg(unix)]
        {
            let link = path.join("linked.jpg");
            std::os::unix::fs::symlink(&jpg, &link).unwrap();
            assert_eq!(
                local_path(&link, jpeg).unwrap_err().code,
                "download_open_denied"
            );
            let directory_link = path.join("linked-directory");
            std::os::unix::fs::symlink(&path, &directory_link).unwrap();
            assert_eq!(
                local_path(&directory_link, LocalTarget::Directory)
                    .unwrap_err()
                    .code,
                "download_open_denied"
            );
            assert_eq!(
                local_path(&directory_link.join(jpg.file_name().unwrap()), jpeg)
                    .unwrap_err()
                    .code,
                "download_open_denied"
            );
        }
        std::fs::remove_dir_all(path).unwrap();
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn launcher_spawn_failure_is_redacted_and_never_invokes_shell() {
        let error = launch(
            Command::new("/nonexistent-animewallpaper-launcher"),
            OsStr::new("private local path"),
            "download_open_failed",
            "系统应用不可用",
        )
        .unwrap_err();
        assert_eq!(error.code, "download_open_failed");
        assert!(!error.message.contains("private"));
    }
    #[test]
    fn links_use_trusted_identity_and_revalidate_source() {
        let mut post = Post {
            site: crate::core::Site::Yandere,
            post_id: 1270237,
            width: 1,
            height: 1,
            uploader: String::new(),
            content_rating: crate::core::ContentRating::Safe,
            aggregate_score: 0,
            tags: vec![],
            preview_token: String::new(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: vec![],
        };
        assert_eq!(
            post_link(&post, LinkTarget::Post).unwrap(),
            "https://yande.re/post/show/1270237"
        );
        assert!(post_link(&post, LinkTarget::Source).is_err());
        post.source_url = Some("file:///tmp/a".into());
        assert!(post_link(&post, LinkTarget::Source).is_err());
        post.source_url = Some("https://www.pixiv.net/artworks/123".into());
        assert_eq!(
            post_link(&post, LinkTarget::Source).unwrap(),
            post.source_url.as_deref().unwrap()
        );
        post.post_id = 0;
        assert!(post_link(&post, LinkTarget::Post).is_err());
        assert!(serde_json::from_str::<LinkTarget>("\"shell\"").is_err());
        // 拒绝发生在创建子进程之前，测试不会打开浏览器。
        assert!(open_browser("file:///tmp/a").is_err());
        assert!(open_browser("javascript:alert(1)").is_err());
    }
}
