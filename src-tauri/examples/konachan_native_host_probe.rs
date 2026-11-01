//! 原生宿主→已有HTML解析器的最小实验；无独立HTTP、数据库或Cookie路径。
use anime_wallpaper::{
    core::{Rating, SearchSpec, Site},
    providers,
};
use serde::Deserialize;
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
};

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    id: u64,
    bytes: usize,
    error: Option<String>,
}
fn run() -> Result<(), &'static str> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(3..=4).contains(&args.len())
        || !matches!(
            args[2].to_str(),
            Some("local" | "site" | "search" | "calendar")
        )
    {
        return Err("arguments");
    }
    let hold = args
        .get(3)
        .map(|value| value.to_str().and_then(|s| s.parse::<u64>().ok()))
        .unwrap_or(Some(0))
        .filter(|seconds| *seconds <= 60)
        .ok_or("hold_seconds")?;
    let electron = PathBuf::from(&args[0]);
    let scratch = PathBuf::from(&args[1]);
    if !electron.is_absolute() || !scratch.is_absolute() || !scratch.is_dir() {
        return Err("paths");
    }
    let local = args[2] == "local";
    let script =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/site_access/electron_host.cjs");
    let child = Command::new(electron)
        .arg(script)
        .arg(scratch)
        .arg(if local { "local" } else { "site" })
        .env_remove("ELECTRON_RUN_AS_NODE")
        .env_remove("NODE_OPTIONS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(
            if local || std::env::var("ANIMEWALLPAPER_KONACHAN_TRACE").as_deref() == Ok("1") {
                Stdio::inherit()
            } else {
                Stdio::null()
            },
        )
        .spawn()
        .map_err(|_| "host_spawn")?;
    let mut host = Host(child);
    let mut input = host.0.stdin.take().ok_or("stdin")?;
    let mut output = host.0.stdout.take().ok_or("stdout")?;
    println!(
        "NATIVE_HOST_STARTED mode={}",
        if local { "local" } else { "site" }
    );
    let steps = if args[2] == "calendar" {
        vec!["date", "day", "week", "month", "year", "ranking_page"]
    } else if args[2] == "search" {
        vec![
            "width",
            "height",
            "ratio",
            "score",
            "score_asc",
            "area",
            "area_asc",
            "ratio_desc",
            "oldest",
            "combined",
            "combined_page",
        ]
    } else {
        vec!["list", "page", "tag"]
    };
    for (index, step) in steps.iter().enumerate() {
        if local && index > 0 {
            break;
        }
        let id = index as u64 + 1;
        let mut spec = SearchSpec::new(Site::Konachan, Rating::All, 1, if local { 1 } else { 24 });
        if *step == "page" {
            spec.page = 2;
        }
        if *step == "tag" {
            spec.tags.push("landscape".into());
        }
        if args[2] == "calendar" {
            use anime_wallpaper::core::query::{
                CalendarDate, CalendarPeriod, Discovery, Range, Sort,
            };
            let date = CalendarDate {
                year: 2024,
                month: 2,
                day: 29,
            };
            if *step == "date" {
                spec.date_range = Some(Range {
                    min: Some(date),
                    max: Some(date),
                });
            } else {
                let period = match *step {
                    "day" => CalendarPeriod::Day,
                    "week" => CalendarPeriod::Week,
                    "month" => CalendarPeriod::Month,
                    _ => CalendarPeriod::Year,
                };
                spec.discovery = Discovery::RankedPeriod { period, date };
                spec.sort = Sort::Score;
                if *step == "ranking_page" {
                    spec.page = 2;
                }
            }
        }
        if args[2] == "search" {
            use anime_wallpaper::core::query::{Direction, Range, Sort};
            match *step {
                "width" => {
                    spec.width = Some(Range {
                        min: Some(1900),
                        max: Some(2000),
                    })
                }
                "height" => {
                    spec.height = Some(Range {
                        min: Some(1080),
                        max: Some(1200),
                    })
                }
                "ratio" => {
                    spec.aspect_ratio = Some(Range {
                        min: Some(1.7),
                        max: Some(1.8),
                    })
                }
                "score" | "score_asc" => {
                    spec.sort = Sort::Score;
                    spec.aggregate_score = Some(Range {
                        min: Some(10),
                        max: Some(100),
                    });
                }
                "area" | "area_asc" => spec.sort = Sort::Area,
                "ratio_desc" => spec.sort = Sort::Ratio,
                "oldest" => spec.direction = Direction::Asc,
                "combined" | "combined_page" => {
                    spec.tags = vec!["landscape".into()];
                    spec.excluded_tags = vec!["chibi".into()];
                    spec.width = Some(Range {
                        min: Some(1900),
                        max: None,
                    });
                    spec.aggregate_score = Some(Range {
                        min: Some(10),
                        max: None,
                    });
                    spec.sort = Sort::Score;
                    if *step == "combined_page" {
                        spec.page = 2;
                    }
                }
                _ => return Err("search_step"),
            }
            if step.ends_with("_asc") {
                spec.direction = Direction::Asc;
            }
        }
        if !local {
            let url = providers::webpage::list_url(&spec).map_err(|_| "query")?;
            let request = serde_json::to_vec(&serde_json::json!({"id": id, "url":url.as_str()}))
                .map_err(|_| "request")?;
            input
                .write_all(&(request.len() as u32).to_be_bytes())
                .map_err(|_| "write")?;
            input.write_all(&request).map_err(|_| "write")?;
            input.flush().map_err(|_| "write")?;
        }
        let mut prefix = [0; 4];
        output.read_exact(&mut prefix).map_err(|_| "header")?;
        let length = u32::from_be_bytes(prefix) as usize;
        if length == 0 || length > 512 {
            return Err("header_limit");
        }
        let mut bytes = vec![0; length];
        output.read_exact(&mut bytes).map_err(|_| "header")?;
        let reply: Reply = serde_json::from_slice(&bytes).map_err(|_| "reply")?;
        if let Some(error) = reply.error.as_deref() {
            if [
                "cancelled",
                "challenge",
                "network",
                "load_timeout",
                "file_limit",
                "html",
                "protocol",
            ]
            .contains(&error)
            {
                eprintln!("NATIVE_QUERY_FAILED step={step} code={error}");
            }
            return Err("host_reply");
        }
        if reply.id != id || reply.bytes > providers::MAX_METADATA_BYTES {
            return Err("host_reply");
        }
        let mut html = vec![0; reply.bytes];
        output.read_exact(&mut html).map_err(|_| "body")?;
        let page = providers::webpage::parse_list_html(&html, &spec).map_err(|error| {
            eprintln!("NATIVE_QUERY_FAILED step={step} code={}", error.code);
            "parse"
        })?;
        if matches!(args[2].to_str(), Some("search" | "calendar")) && page.posts.is_empty() {
            return Err("empty_contract_sample");
        }
        println!(
            "NATIVE_HOST_PARSED step={step} posts={} next={:?}",
            page.posts.len(),
            page.has_next
        );
    }
    if hold > 0 {
        println!("NATIVE_HOST_IDLE_START seconds={hold}");
        std::thread::sleep(std::time::Duration::from_secs(hold));
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(code) => {
            eprintln!("NATIVE_HOST_FAILED code={code}");
            std::process::ExitCode::FAILURE
        }
    }
}
