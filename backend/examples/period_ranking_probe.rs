//! 固定日历评分查询的匿名元数据核验，复用生产URL、HTTP限制和解析器。
use anime_wallpaper::{
    core::{
        Rating, SearchSpec, Site,
        query::{CalendarDate, CalendarPeriod, Direction, Discovery, Sort},
    },
    providers,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let output = root.join(".tools/runtime/period-ranking-utc-2026-10-31");
    fs::create_dir(&output)?;
    let client = providers::client()?;
    let mut results = Vec::new();
    let mut passed = true;
    for period in [
        CalendarPeriod::Day,
        CalendarPeriod::Week,
        CalendarPeriod::Month,
    ] {
        for page in [1, 2] {
            let mut spec = SearchSpec::new(Site::Yandere, Rating::All, page, 24);
            spec.sort = Sort::Score;
            spec.direction = Direction::Desc;
            spec.discovery = Discovery::RankedPeriod {
                period,
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 10,
                },
            };
            let url =
                providers::typed_api_url(providers::list_url(&spec).map_err(|error| error.code)?);
            let mut receipt = json!({"spec":spec,"url":url.as_str(),"passed":false});
            let result = async {
                let body = providers::list_body(&client, &spec).await?;
                receipt["bodyBytes"] = json!(body.len());
                receipt["bodySha256"] = json!(format!("{:x}", Sha256::digest(&body)));
                let raw: serde_json::Value = serde_json::from_slice(&body)
                    .map_err(|_| anime_wallpaper::core::AppError::contract())?;
                receipt["posts"] = json!(raw["posts"].as_array().map(|posts| posts.iter().map(|p| json!({
                    "id":p["id"],"created_at":p["created_at"],"score":p["score"],"rating":p["rating"]
                })).collect::<Vec<_>>()));
                let posts = providers::parse_api_list(&body, &spec)?;
                receipt["passed"] = json!(!posts.is_empty());
                Ok::<_, anime_wallpaper::core::AppError>(())
            }.await;
            if let Err(error) = result {
                receipt["error"] = json!(error.code);
            }
            passed &= receipt["passed"] == true;
            results.push(receipt);
            if !passed {
                break;
            }
        }
        if !passed {
            break;
        }
    }
    let report = json!({"passed":passed,"results":results,
        "method":"固定日/周/月各两页；生产结构查询、限流外的顺序匿名GET、禁重定向、2MiB及20s上限；首错即停，无重试/账号/图片/数据库/写回。",
        "limits":"仅当前部署与指定日期；不证明动态分页稳定或全量快照，也不证明实体GUI。"});
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join("report.json"))?;
    file.write_all((serde_json::to_string_pretty(&report)? + "\n").as_bytes())?;
    println!(
        "{}",
        json!({"passed":passed,"requests":results.len(),"report":output.join("report.json")})
    );
    if !passed {
        std::process::exit(1);
    }
    Ok(())
}
