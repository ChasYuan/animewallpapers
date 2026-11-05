//! 固定日历评分查询的匿名元数据核验，复用生产URL、HTTP限制和解析器。
use anime_wallpaper::{
    core::{
        Rating, SearchSpec, Site,
        query::{CalendarDate, CalendarPeriod, Direction, Discovery, Range, Sort},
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
    let output = root.join(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| ".tools/runtime/filter-polish-live-2026-10-31".into()),
    );
    fs::create_dir(&output)?;
    let client = providers::client()?;
    let mut results = Vec::new();
    let mut passed = true;
    for period in [
        CalendarPeriod::Year,
        CalendarPeriod::Month,
        CalendarPeriod::Day,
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
            if period == CalendarPeriod::Month {
                spec.discovery = Discovery::Latest {};
                spec.sort = if page == 1 {
                    Sort::Latest
                } else {
                    Sort::Random
                };
                spec.page = 1;
                spec.tags = vec!["thighhighs".into()];
                spec.width = Some(Range {
                    min: Some(1200),
                    max: Some(6000),
                });
                spec.height = Some(Range {
                    min: Some(1000),
                    max: Some(6000),
                });
                spec.aspect_ratio = Some(Range {
                    min: Some(0.5),
                    max: Some(2.0),
                });
                spec.date_range = Some(Range {
                    min: Some(CalendarDate {
                        year: 2026,
                        month: 1,
                        day: 1,
                    }),
                    max: Some(CalendarDate {
                        year: 2026,
                        month: 10,
                        day: 30,
                    }),
                });
            }
            if period == CalendarPeriod::Day {
                spec.discovery = Discovery::Latest {};
                spec.sort = Sort::Random;
                spec.page = 1;
                spec.rating = Rating::Safe;
            }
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
                receipt["passed"] = json!(true);
                receipt["parsedCount"] = json!(posts.len());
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
        "method":"年度两页；标签、宽高、比例与自选日期组合按发布顺序和随机各一批；生产结构查询、限流外的顺序匿名GET、禁重定向、2MiB及20s上限；首错即停，无重试/账号/图片/数据库/写回。",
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
