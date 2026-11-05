//! 平台启动策略；业务恢复只传入已校验的副本根目录。
use crate::core::AppError;

#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
pub(crate) fn recovery_launch_command(
    executable: &Path,
    read: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<std::process::Command, AppError> {
    // 恢复窗口拥有独立挂载；父窗口退出不会使子窗口的库和资源路径失效。
    let appdir = read("APPDIR").map(PathBuf::from);
    if appdir
        .as_ref()
        .is_some_and(|root| root.is_absolute() && executable.starts_with(root))
        && read("APPIMAGE").is_some()
    {
        let image = read("APPIMAGE")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
            .ok_or_else(|| {
                AppError::new("recovery_profile_launch", "恢复窗口启动失败，已有数据保留")
            })?;
        let mut command = std::process::Command::new(image);
        crate::platform::restore_desktop_environment(&mut command, &read);
        // 新挂载重建库路径，但系统处理器仍应回到最初桌面的 XDG 环境。
        // launch 随后会把子应用的 XDG 目录设为恢复副本，不能把它们当成桌面目录。
        if read("ANIMEWALLPAPER_DESKTOP_ENV_V1").as_deref() == Some(std::ffi::OsStr::new("1")) {
            command.env("ANIMEWALLPAPER_DESKTOP_ENV_V1", "1");
            for key in [
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
                "XDG_CACHE_HOME",
                "GDK_BACKEND",
                "WEBKIT_DISABLE_DMABUF_RENDERER",
            ] {
                let backup = format!("ANIMEWALLPAPER_DESKTOP_{key}");
                if let Some(value) = read(&backup) {
                    command.env(backup, value);
                }
            }
        }
        command.arg("--appimage-extract-and-run");
        Ok(command)
    } else {
        Ok(std::process::Command::new(executable))
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn configure_profile(command: &mut std::process::Command, outer: &Path) {
    command
        .env("XDG_DATA_HOME", outer.join("data"))
        .env("XDG_CONFIG_HOME", outer.join("config"))
        .env("XDG_CACHE_HOME", outer.join("cache"));
}
