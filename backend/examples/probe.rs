use anime_wallpaper::{
    core::{Rating, SearchSpec, Site},
    providers,
};
use serde_json::json;

// 少量匿名读取；不接受任意 URL，也不涉及登录或写入。
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let client = providers::client().expect("HTTP 客户端");
    let mut results = Vec::new();
    for site in [Site::Yandere, Site::Konachan] {
        let spec = SearchSpec::new(site, Rating::Safe, 1, 3);
        let response = match client
            .get(providers::list_url(&spec).expect("已验证的查询"))
            .send()
            .await
        {
            Ok(response) => response,
            Err(_) => {
                results.push(json!({"site":site,"error":"network"}));
                continue;
            }
        };
        let status = response.status();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        if let Err(error) = providers::check_status(status, &content_type) {
            results.push(json!({"site":site,"httpStatus":status.as_u16(),"contentType":content_type,"error":error.code}));
            continue;
        }
        let posts = match providers::bounded_body(response, providers::MAX_METADATA_BYTES)
            .await
            .and_then(|body| providers::parse_list(&body, &spec))
        {
            Ok(posts) => posts,
            Err(error) => {
                results.push(json!({"site":site,"httpStatus":status.as_u16(),"error":error.code}));
                continue;
            }
        };
        let preview = match posts.first() {
            Some(post) => match providers::preview(&client, post.preview_url.clone()).await {
                Ok(bytes) => json!({"status":"jpeg_verified", "bytes":bytes.len()}),
                Err(error) => json!({"error":error.code}),
            },
            None => json!({"status":"not_tested"}),
        };
        results.push(json!({"site":site,"httpStatus":status.as_u16(),"contentType":content_type,"posts":posts.len(),"preview":preview}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"results":results})).unwrap()
    );
}
