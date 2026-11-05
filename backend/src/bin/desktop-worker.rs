fn main() -> std::process::ExitCode {
    match anime_wallpaper::desktop::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => {
            // 不回显畸形请求中的字段、路径或正文。
            eprintln!("桌面业务进程启动或协议检查失败，已停止接单");
            std::process::ExitCode::FAILURE
        }
    }
}
