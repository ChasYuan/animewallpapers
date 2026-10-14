fn main() -> std::process::ExitCode {
    match anime_wallpaper::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("应用启动失败：{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
