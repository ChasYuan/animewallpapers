//! 固定组合的匿名部署核验；仅元数据，不取图片、不登录、不写源站、不覆盖旧证据。
use anime_wallpaper::{
    core::{
        AppError, ConnectionPath, Rating, SearchSpec, Site,
        query::{Direction, Range, Sort},
    },
    providers,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;

fn specification(rating: Rating, page: u32) -> SearchSpec {
    let mut spec = SearchSpec::new(Site::Yandere, rating, page, 3);
    spec.tags = vec!["thighhighs".into()];
    spec.excluded_tags = vec!["monochrome".into()];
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
    spec.aggregate_score = Some(Range {
        min: Some(10),
        max: Some(300),
    });
    spec.sort = Sort::Score;
    spec.direction = Direction::Desc;
    spec
}

async fn probe(client: &reqwest::Client, spec: &SearchSpec, path: ConnectionPath) -> Value {
    let mut receipt = json!({"spec":spec,"path":path,"passed":false});
    let result = async {
        let url = if path == ConnectionPath::Api {
            providers::typed_api_url(providers::list_url(spec)?)
        } else {
            providers::webpage::list_url(spec)?
        };
        receipt["url"] = json!(url.as_str());
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|_| AppError::network())?;
        let status = response.status();
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_owned();
        receipt["httpStatus"] = json!(status.as_u16());
        receipt["mime"] = json!(mime);
        if path == ConnectionPath::Api {
            providers::check_status(status, &mime)?;
        } else {
            providers::check_http_status(status)?;
        }
        let body = providers::bounded_body(response, providers::MAX_METADATA_BYTES).await?;
        receipt["bodyBytes"] = json!(body.len());
        receipt["bodySha256"] = json!(format!("{:x}", Sha256::digest(&body)));
        let found =
            providers::parse_body(body, spec.clone(), path, Arc::new(Semaphore::new(1))).await?;
        let matches = found.posts.iter().all(|item| {
            let post = &item.post;
            spec.rating.allows(post.content_rating)
                && post.tags.iter().any(|tag| tag == "thighhighs")
                && !post
                    .tags
                    .iter()
                    .any(|tag| tag == "monochrome" || tag == "flash")
                && (1200..=6000).contains(&post.width)
                && (1000..=6000).contains(&post.height)
                && (10..=300).contains(&post.aggregate_score)
                && (500.0..=2000.0)
                    .contains(&(f64::from(post.width) * 1000.0 / f64::from(post.height)).round())
        });
        let ordered = found
            .posts
            .windows(2)
            .all(|pair| pair[0].post.aggregate_score >= pair[1].post.aggregate_score);
        receipt["matchesAllConditions"] = json!(matches);
        receipt["scoreDescending"] = json!(ordered);
        receipt["hasNext"] = json!(found.has_next);
        receipt["posts"] = json!(found.posts.iter().map(|item| json!({
            "id":item.post.post_id,"rating":item.post.content_rating,
            "width":item.post.width,"height":item.post.height,"score":item.post.aggregate_score,
        })).collect::<Vec<_>>());
        // 空结果不能证明组合生效；本批要求每页有3个正向样本。
        receipt["passed"] = json!(matches && ordered && found.posts.len() == 3);
        Ok::<_, AppError>(())
    }
    .await;
    if let Err(error) = result {
        receipt["error"] = json!(error.code);
    }
    receipt
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let output = root.join(".tools/runtime/query-combinations-2026-10-29");
    // 批次固定、路径固定；拒绝重复运行覆盖或借此任意写文件。
    fs::create_dir(&output)?;
    let client = providers::client()?;
    let mut results = Vec::new();
    let mut blocked = [false; 2];
    // 首先只跑两路径的首页短验；通过后才继续其余分级／第二页。
    for rating in [
        Rating::Questionable,
        Rating::Explicit,
        Rating::Safe,
        Rating::All,
    ] {
        for page in [1, 2] {
            for (index, path) in [ConnectionPath::Api, ConnectionPath::Webpage]
                .into_iter()
                .enumerate()
            {
                if blocked[index] {
                    continue;
                }
                let result = probe(&client, &specification(rating, page), path).await;
                blocked[index] = result["passed"] != true;
                results.push(result);
            }
        }
    }
    let report = json!({
        "capturedAtUnix":SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        "method":"Fixed SearchSpec, production URL builders/parsers, sequential anonymous HTTPS GET; at most16 metadata requests, 2MiB/body and20s/request; no redirects, credentials, images, database or writes. First failure stops that path; no retries or challenge bypass.",
        "passed":!blocked.iter().any(|value|*value),"blockedPaths":blocked,"results":results,
        "limitations":"Two pages per rating, current deployment and one combination only; does not prove a stable snapshot, all queries, GUI behavior or Konachan. API/webpage equality is not assumed under remote changes."
    });
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join("report.json"))?;
    file.write_all((serde_json::to_string_pretty(&report)? + "\n").as_bytes())?;
    file.sync_all()?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if blocked.iter().any(|value| *value) {
        std::process::exit(1);
    }
    Ok(())
}
