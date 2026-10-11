use anime_wallpaper::{
    core::{ConnectionPath, Rating, SearchSpec, Site},
    providers,
};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Semaphore;

// 少量匿名元数据 GET；不请求图片，不执行HTML，不登录或写入。
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let client = providers::client().unwrap();
    let parsers = Arc::new(Semaphore::new(2));
    let mut results = Vec::new();
    for (name, tags, excluded, page) in [
        ("include", vec!["landscape"], vec![], 1),
        ("combined", vec!["landscape", "genshin_impact"], vec![], 1),
        ("exclude", vec!["landscape"], vec!["genshin_impact"], 1),
        ("page-two", vec!["landscape"], vec!["genshin_impact"], 2),
        (
            "empty",
            vec!["animewallpaper_contract_nonexistent_20261011"],
            vec![],
            1,
        ),
    ] {
        let mut spec = SearchSpec::new(Site::Yandere, Rating::Safe, page, 3);
        spec.tags = tags.into_iter().map(str::to_owned).collect();
        spec.excluded_tags = excluded.into_iter().map(str::to_owned).collect();
        for path in [ConnectionPath::Api, ConnectionPath::Webpage] {
            let url = if path == ConnectionPath::Api {
                providers::list_url(&spec)
            } else {
                providers::webpage::list_url(&spec)
            }
            .unwrap();
            let result = async {
                let response = client.get(url).send().await.map_err(|_| anime_wallpaper::core::AppError::network())?;
                let status = response.status();
                let mime = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
                if path == ConnectionPath::Api { providers::check_status(status, &mime)?; } else { providers::check_http_status(status)?; }
                let body = providers::bounded_body(response, providers::MAX_METADATA_BYTES).await?;
                let parsed = providers::parse_body(body, spec.clone(), path, parsers.clone()).await?;
                let matches = parsed.posts.iter().all(|item| spec.tags.iter().all(|tag| item.post.tags.contains(tag))
                    && spec.excluded_tags.iter().all(|tag| !item.post.tags.contains(tag)) && item.post.content_rating == anime_wallpaper::core::ContentRating::Safe);
                Ok::<_, anime_wallpaper::core::AppError>(json!({"status":status.as_u16(),"mime":mime,"matchesLiteralTagsAndRating":matches,"posts":parsed.posts.iter().map(|item| json!({"id":item.post.post_id,"rating":item.post.content_rating,"requestedTagsPresent":spec.tags.iter().filter(|tag|item.post.tags.contains(tag)).collect::<Vec<_>>()})).collect::<Vec<_>>(),"hasNext":parsed.has_next}))
            }.await;
            results.push(match result {
                Ok(result) => json!({"case":name,"path":path,"spec":spec,"result":result}),
                Err(error) => json!({"case":name,"path":path,"spec":spec,"error":error.code}),
            });
        }
    }
    let report = json!({"capturedAt":"2026-10-11","method":"Rust anonymous GET; no redirects, credentials, image bodies or writes","results":results});
    std::fs::write(
        "docs/validation/tag-search-source-2026-10-11.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
