use anime_wallpaper::{
    core::{ConnectionPath, Rating, SearchSpec, Site},
    providers,
};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Semaphore;

// 仅少量匿名 GET：分别验证 API 和正常网页，不执行网页脚本或登录／写入。
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let client = providers::client().expect("HTTP 客户端");
    let parsers = Arc::new(Semaphore::new(2));
    let mut results = Vec::new();
    for site in [Site::Yandere, Site::Konachan] {
        let spec = SearchSpec::new(site, Rating::Safe, 1, 3);
        for path in [ConnectionPath::Api, ConnectionPath::Webpage] {
            let url = if path == ConnectionPath::Api {
                providers::list_url(&spec).expect("已验证的查询")
            } else {
                providers::webpage::list_url(&spec).expect("已验证的查询")
            };
            let response = match client.get(url).send().await {
                Ok(response) => response,
                Err(_) => {
                    results.push(json!({"site":site,"connection":path,"error":"network"}));
                    continue;
                }
            };
            let status = response.status();
            let mime = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned();
            let validation = if path == ConnectionPath::Api {
                providers::check_status(status, &mime)
            } else {
                providers::check_http_status(status)
            };
            if let Err(error) = validation {
                results.push(json!({"site":site,"connection":path,"httpStatus":status.as_u16(),"contentType":mime,"error":error.code}));
                continue;
            }
            let body = match providers::bounded_body(response, providers::MAX_METADATA_BYTES).await
            {
                Ok(body) => body,
                Err(error) => {
                    results.push(json!({"site":site,"connection":path,"error":error.code}));
                    continue;
                }
            };
            match providers::parse_body(body,spec.clone(),path,parsers.clone()).await {
                Ok(page) => results.push(json!({"site":site,"connection":path,"httpStatus":status.as_u16(),"contentType":mime,"posts":page.posts.len(),"postIds":page.posts.iter().map(|post| post.post.post_id).collect::<Vec<_>>(),"hasNext":page.has_next})),
                Err(error) => results.push(json!({"site":site,"connection":path,"httpStatus":status.as_u16(),"error":error.code})),
            }
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"results":results})).unwrap()
    );
}
