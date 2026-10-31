fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let first = arguments.next();
    #[cfg(feature = "account-write")]
    if first.as_deref() == Some(std::ffi::OsStr::new("--account-write-preflight-v2")) {
        if arguments.next().is_some() {
            eprintln!("写回启动检查不接受其他参数");
            return std::process::ExitCode::FAILURE;
        }
        println!(
            "{}",
            serde_json::json!({
                "protocol": "ANIMEWALLPAPER_ACCOUNT_WRITE_PREFLIGHT_V2",
                "version": env!("CARGO_PKG_VERSION"),
                "smoke": cfg!(feature = "smoke-test"),
                "writeUi": option_env!("VITE_ACCOUNT_WRITE") == Some("1"),
                "targets": [0, 3],
                "transitions": [[0, 3], [3, 0]],
            })
        );
        return std::process::ExitCode::SUCCESS;
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--build-info")) {
        if arguments.next().is_some() {
            eprintln!("--build-info 不接受其他参数");
            return std::process::ExitCode::FAILURE;
        }
        return match anime_wallpaper::running_build_info() {
            Ok(info) => {
                println!("{info}");
                std::process::ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("无法读取程序标识：{}", error.message);
                std::process::ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "account-write")]
    {
        let synthetic = cfg!(feature = "smoke-test")
            && matches!(
                std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
                Ok("account-samples" | "account-viewer-selection")
            );
        let scoped_post = std::env::var("ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .is_some_and(|id| (1..=9_007_199_254_740_991).contains(&id));
        if !synthetic
            && (option_env!("VITE_ACCOUNT_WRITE") != Some("1")
                || std::env::var("ANIMEWALLPAPER_ACCOUNT_WRITE_OPT_IN").as_deref() != Ok("1")
                || !scoped_post)
        {
            eprintln!(
                "ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1：受控写回程序只允许专用启动器运行，未启动业务数据"
            );
            return std::process::ExitCode::FAILURE;
        }
    }
    match anime_wallpaper::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("应用启动失败：{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
