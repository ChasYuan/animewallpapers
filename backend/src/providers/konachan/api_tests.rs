use crate::core::query::{Range, Sort};
use crate::core::{Rating, SearchSpec, Site};
use serde_json::{Value, json};

fn row(id: u64, time: i64, score: i64) -> Value {
    json!({"id":id,"created_at":time,"width":1920,"height":1080,"author":"synthetic","score":score,"rating":"s","tags":"landscape","preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"})
}

#[tokio::test]
async fn session_api_checks_hidden_query_results_before_rating_filter() {
    use crate::core::query::Direction;
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    let base = SearchSpec::new(Site::Konachan, Rating::Safe, 1, 2);
    for hidden_rating in ["e", "unknown"] {
        for (field, value, code) in [
            ("width", json!(100), "dimensions_contract"),
            ("height", json!(100), "dimensions_contract"),
            ("width", json!(1080), "aspect_contract"),
            ("score", json!(0), "score_contract"),
            ("tags", json!("flash"), "dimensions_contract"),
        ] {
            let mut spec = base.clone();
            match code {
                "aspect_contract" => {
                    spec.aspect_ratio = Some(Range {
                        min: Some(1.7),
                        max: None,
                    })
                }
                "score_contract" => {
                    spec.aggregate_score = Some(Range {
                        min: Some(1),
                        max: None,
                    })
                }
                _ if field == "height" => {
                    spec.height = Some(Range {
                        min: Some(1000),
                        max: None,
                    })
                }
                _ => {
                    spec.width = Some(Range {
                        min: Some(1800),
                        max: None,
                    })
                }
            }
            let mut hidden = row(2, 0, 10);
            hidden["rating"] = json!(hidden_rating);
            hidden[field] = value;
            let body =
                serde_json::to_vec(&json!({"posts":[row(3, 0, 10), hidden],"tags":{}})).unwrap();
            let result =
                crate::providers::parse_session_api_body(body, spec, Arc::new(Semaphore::new(1)))
                    .await;
            assert_eq!(result.err().expect("隐藏记录也须满足查询").code, code);
        }
        for sort in [Sort::Score, Sort::Area, Sort::Ratio, Sort::Latest] {
            let mut spec = base.clone();
            spec.sort = sort;
            if sort == Sort::Latest {
                spec.direction = Direction::Asc;
            }
            let mut hidden = row(2, 0, 20);
            hidden["rating"] = json!(hidden_rating);
            hidden["width"] = json!(3840);
            let body =
                serde_json::to_vec(&json!({"posts":[row(3, 0, 10), hidden],"tags":{}})).unwrap();
            let result =
                crate::providers::parse_session_api_body(body, spec, Arc::new(Semaphore::new(1)))
                    .await;
            assert_eq!(
                result.err().expect("隐藏记录也须保持源站排序").code,
                "order_contract"
            );
        }
    }
    let mut hidden = row(2, 0, 10);
    hidden["rating"] = json!("unknown");
    let body = serde_json::to_vec(&json!({"posts":[row(3, 0, 10), hidden],"tags":{}})).unwrap();
    let page = crate::providers::parse_session_api_body(body, base, Arc::new(Semaphore::new(1)))
        .await
        .unwrap();
    assert_eq!(page.posts.len(), 1);
    assert_eq!(page.posts[0].post.post_id, 3);
}
