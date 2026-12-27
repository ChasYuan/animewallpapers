#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]
//! Windows 单文件免安装便携启动器：校验自身附带运行时负载，首次流式释放到独立缓存目录，二次启动直接秒开。

use anime_wallpaper::portable::{PreparedRuntime, default_runtime_base, extract_or_reuse};
use std::{
    ffi::OsString,
    fs,
    path::PathBuf,
    process::{Command, ExitCode},
};

fn show_error(message: &str) {
    eprintln!("animewallpapers portable error: {message}");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let title: Vec<u16> = std::ffi::OsStr::new("animewallpapers")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let body: Vec<u16> = std::ffi::OsStr::new(message)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: 传入有效 NUL 结尾 UTF-16 指针，无父窗口句柄。
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn parse_verify_arg(args: &[OsString]) -> Option<Option<PathBuf>> {
    for arg in args {
        let Some(text) = arg.to_str() else {
            continue;
        };
        if text == "--portable-verify-only" {
            return Some(None);
        }
        if let Some(rest) = text.strip_prefix("--portable-verify-only=") {
            return Some(Some(PathBuf::from(rest)));
        }
    }
    None
}

fn run(verify_report: Option<&Option<PathBuf>>, args: &[OsString]) -> Result<i32, String> {
    let exe_path =
        std::env::current_exe().map_err(|_| "无法定位当前便携可执行文件路径".to_string())?;
    let runtime_base = default_runtime_base();
    let prepared: PreparedRuntime =
        extract_or_reuse(&exe_path, &runtime_base, env!("CARGO_PKG_VERSION"))?;

    if let Some(report_target) = verify_report {
        let report = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "runtimeDir": prepared.runtime_dir.to_string_lossy(),
            "appExe": prepared.app_exe.to_string_lossy(),
            "workerExe": prepared.worker_exe.to_string_lossy(),
            "payloadSha256": prepared.payload_sha256,
            "unpackedBytes": prepared.unpacked_bytes,
            "extracted": prepared.extracted,
        });
        let encoded = serde_json::to_string_pretty(&report)
            .map_err(|_| "无法序列化便携自检报告".to_string())?;
        if let Some(path) = report_target {
            fs::write(path, format!("{encoded}\n"))
                .map_err(|_| "无法写入便携自检报告文件".to_string())?;
        }
        println!("{encoded}");
        return Ok(0);
    }

    let status = Command::new(&prepared.app_exe)
        .args(args)
        .env("ANIMEWALLPAPER_PORTABLE_EXE", &exe_path)
        .status()
        .map_err(|_| "无法启动内嵌的 animewallpapers 主程序，请确认未被安全软件拦截".to_string())?;
    Ok(status.code().unwrap_or(1))
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let verify_mode = parse_verify_arg(&args);
    match run(verify_mode.as_ref(), &args) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(message) => {
            if verify_mode.is_none() {
                show_error(&message);
            } else {
                eprintln!("{message}");
            }
            ExitCode::FAILURE
        }
    }
}
