use crate::core::query::{CalendarDate, CalendarPeriod, Discovery, Range, Sort, ranking_bounds};
use crate::core::{Rating, SearchSpec, Site};
use serde_json::{Value, json};

fn date() -> CalendarDate {
    CalendarDate {
        year: 2024,
        month: 2,
        day: 29,
    }
}
fn row(id: u64, time: i64, score: i64) -> Value {
    json!({"id":id,"created_at":time,"width":1920,"height":1080,"author":"synthetic","score":score,"rating":"s","tags":"landscape","preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"})
}
fn page_html(rows: &[Value], spec: &SearchSpec, next: bool) -> String {
    let ids: String = rows
        .iter()
        .map(|row| format!("<li id=\"p{}\"></li>", row["id"]))
        .collect();
    let scripts: String = rows
        .iter()
        .map(|row| format!("<script>Post.register({row});</script>"))
        .collect();
    let link = if next {
        let mut spec = spec.clone();
        spec.page += 1;
        format!(
            "<a class=\"next_page\" rel=\"next\" href=\"{}\">Next</a>",
            super::list_url(&spec)
                .unwrap()
                .as_str()
                .replace('&', "&amp;")
        )
    } else {
        String::new()
    };
    format!(
        "<div id=\"post-list\"><div class=\"content\"><ul id=\"post-list-posts\">{ids}</ul><div id=\"paginator\"><div class=\"pagination\">{link}</div></div></div></div>{scripts}"
    )
}

#[test]
fn period_ranking_encodes_leap_calendar_and_keeps_paging_rating_and_score_order() {
    for (period, range) in [
        (CalendarPeriod::Day, "2024-02-29..2024-02-29"),
        (CalendarPeriod::Week, "2024-02-26..2024-03-03"),
        (CalendarPeriod::Month, "2024-02-01..2024-02-29"),
        (CalendarPeriod::Year, "2024-01-01..2024-12-31"),
    ] {
        let mut spec = SearchSpec::new(Site::Konachan, Rating::Safe, 2, 24);
        spec.discovery = Discovery::RankedPeriod {
            period,
            date: date(),
        };
        spec.sort = Sort::Score;
        let url = crate::providers::webpage::list_url(&spec).unwrap();
        assert_eq!(url.path(), "/post");
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
            format!("date:{range} rating:safe order:score")
        );
        let (start, end) = ranking_bounds(period, date());
        let rows = vec![row(410001, start, 100), row(410002, end - 1, 100)];
        let page = crate::providers::webpage::parse_list_html(
            page_html(&rows, &spec, true).as_bytes(),
            &spec,
        )
        .unwrap();
        assert_eq!(page.posts.len(), 2);
        assert_eq!(page.has_next, Some(true));
        for (time, score) in [(start - 1, 100), (end, 100), (start, 101)] {
            let bad = vec![row(410001, start, 100), row(410002, time, score)];
            assert_eq!(
                crate::providers::webpage::parse_list_html(
                    page_html(&bad, &spec, false).as_bytes(),
                    &spec
                )
                .err()
                .unwrap()
                .code,
                "ranking_contract"
            );
        }
        let mut missing = rows;
        missing[0].as_object_mut().unwrap().remove("created_at");
        assert_eq!(
            crate::providers::webpage::parse_list_html(
                page_html(&missing, &spec, false).as_bytes(),
                &spec
            )
            .err()
            .unwrap()
            .code,
            "ranking_contract"
        );
    }
}

#[test]
fn date_and_uploader_filters_reject_missing_dates_outliers_wrong_author_and_changed_next_query() {
    let mut spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
    spec.uploader = Some("synthetic".into());
    spec.tags = vec!["landscape".into()];
    let day = crate::core::query::epoch_day(date()) * 86400;
    for range in [
        Range {
            min: Some(date()),
            max: Some(date()),
        },
        Range {
            min: None,
            max: Some(date()),
        },
        Range {
            min: Some(date()),
            max: None,
        },
    ] {
        spec.date_range = Some(range);
        let rows = vec![row(410001, day, 10), row(410002, day + 86399, 9)];
        let body = page_html(&rows, &spec, true);
        assert!(crate::providers::webpage::parse_list_html(body.as_bytes(), &spec).is_ok());
        let changed = body.replace("user%3Asynthetic", "user%3Aother");
        assert_ne!(changed, body);
        assert_eq!(
            crate::providers::webpage::parse_list_html(changed.as_bytes(), &spec)
                .err()
                .unwrap()
                .code,
            "html_pagination_changed"
        );
        let mut bad = rows.clone();
        bad[0]["author"] = json!("other");
        assert_eq!(
            crate::providers::webpage::parse_list_html(
                page_html(&bad, &spec, false).as_bytes(),
                &spec
            )
            .err()
            .unwrap()
            .code,
            "contract"
        );
        bad = rows.clone();
        bad[0].as_object_mut().unwrap().remove("created_at");
        assert_eq!(
            crate::providers::webpage::parse_list_html(
                page_html(&bad, &spec, false).as_bytes(),
                &spec
            )
            .err()
            .unwrap()
            .code,
            "date_contract"
        );
        bad = rows;
        bad[0]["created_at"] = json!(if spec.date_range.as_ref().unwrap().max.is_some() {
            day + 86400
        } else {
            day - 1
        });
        assert_eq!(
            crate::providers::webpage::parse_list_html(
                page_html(&bad, &spec, false).as_bytes(),
                &spec
            )
            .err()
            .unwrap()
            .code,
            "date_contract"
        );
    }
    spec.uploader = Some("synthetic rating:e".into());
    assert_eq!(super::list_url(&spec).unwrap_err().code, "invalid_input");
}

#[tokio::test]
async fn advanced_queries_stay_in_web_session_and_reject_api_and_offline_simulation() {
    use crate::core::{ConnectionPath, ConnectionPreference};
    let mut spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
    spec.date_range = Some(Range {
        min: Some(date()),
        max: None,
    });
    for preference in [ConnectionPreference::Auto, ConnectionPreference::Webpage] {
        let result = crate::providers::route_list(
            &spec,
            preference,
            || async { panic!("Konachan不能请求API") },
            || async {
                Ok(crate::providers::ProviderPage {
                    posts: vec![],
                    connection: ConnectionPath::Webpage,
                    fallback_reason: None,
                    has_next: Some(false),
                })
            },
        )
        .await
        .unwrap();
        assert_eq!(result.connection, ConnectionPath::Webpage);
    }
    let result = crate::providers::route_list(
        &spec,
        ConnectionPreference::Api,
        || async { panic!("不能请求API") },
        || async { panic!("明确API不能回退") },
    )
    .await;
    assert_eq!(result.err().unwrap().code, "api_unavailable");
    for kind in ["date", "uploader", "ranking"] {
        spec.date_range = None;
        spec.uploader = None;
        spec.discovery = Discovery::Latest {};
        spec.sort = Sort::Latest;
        match kind {
            "date" => {
                spec.date_range = Some(Range {
                    min: Some(date()),
                    max: None,
                })
            }
            "uploader" => spec.uploader = Some("synthetic".into()),
            _ => {
                spec.discovery = Discovery::RankedPeriod {
                    period: CalendarPeriod::Day,
                    date: date(),
                };
                spec.sort = Sort::Score;
            }
        }
        let result = crate::providers::parse_body(
            b"[]".to_vec(),
            spec.clone(),
            ConnectionPath::Offline,
            std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
        )
        .await;
        assert_eq!(result.err().unwrap().code, "discovery_unavailable");
    }
}
fn html(id: u64, next: bool) -> String {
    let post = serde_json::json!({"id":id,"width":1920,"height":1080,"author":"synthetic","score":1,"rating":"e","tags":"landscape","preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"});
    format!(
        "<html><title>Posts</title><div id=\"post-list\"><div class=\"content\"><ul id=\"post-list-posts\"><li id=\"p{id}\"></li></ul><div id=\"paginator\"><div class=\"pagination\">{}</div></div></div></div><script>\nPost.register({post});\n</script></html>",
        if next {
            "<a class=\"next_page\" rel=\"next\" href=\"/post?page=2&amp;limit=24\">Next</a>"
        } else {
            ""
        }
    )
}
#[test]
fn html_parser_reuses_all_rating_mapping_and_pagination() {
    let spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
    let parsed =
        crate::providers::webpage::parse_list_html(html(410001, true).as_bytes(), &spec).unwrap();
    assert_eq!(parsed.posts[0].post.post_id, 410001);
    assert_eq!(parsed.has_next, Some(true));
    assert!(
        crate::providers::webpage::parse_list_html(
            b"<html><title>Just a moment...</title></html>",
            &spec
        )
        .is_err()
    );
    assert!(
        crate::providers::webpage::parse_list_html(b"<div id=post-list></div>", &spec).is_err()
    );
}
#[test]
fn normal_empty_html_is_explicit_and_not_a_missing_list() {
    let spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
    let body=b"<div id=post-list><div class=content><div><p>Nobody here but us chickens!</p></div><div id=paginator><div class=pagination></div></div></div></div>";
    let page = crate::providers::webpage::parse_list_html(body, &spec).unwrap();
    assert!(page.posts.is_empty());
    assert_eq!(page.has_next, Some(false));
}

#[test]
fn advanced_query_keeps_site_rating_ranges_and_paging_without_api() {
    use crate::core::query::{Direction, Range, Sort};
    let mut spec = SearchSpec::new(Site::Konachan, Rating::Safe, 2, 24);
    spec.tags = vec!["landscape".into()];
    spec.excluded_tags = vec!["chibi".into()];
    spec.width = Some(Range {
        min: Some(1920),
        max: None,
    });
    spec.height = Some(Range {
        min: None,
        max: Some(1200),
    });
    spec.aspect_ratio = Some(Range {
        min: Some(1.7),
        max: Some(1.8),
    });
    spec.aggregate_score = Some(Range {
        min: Some(10),
        max: Some(100),
    });
    spec.sort = Sort::Score;
    spec.direction = Direction::Asc;
    let url = super::list_url(&spec).unwrap();
    assert_eq!(url.host_str(), Some("konachan.com"));
    assert_eq!(url.path(), "/post");
    assert!(
        url.query_pairs()
            .any(|(key, value)| key == "page" && value == "2")
    );
    assert_eq!(
        url.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
        "landscape -chibi rating:safe width:1920.. height:..1200 ratio:1.7..1.8 score:10..100 -flash order:score_asc"
    );
    spec.tags = vec!["order:random".into()];
    assert_eq!(super::list_url(&spec).unwrap_err().code, "invalid_input");
}

#[test]
fn webpage_rejects_outside_geometry_score_and_wrong_order_without_resorting() {
    use crate::core::query::{Range, Sort};
    let mut spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
    spec.width = Some(Range {
        min: Some(2000),
        max: None,
    });
    assert_eq!(
        crate::providers::webpage::parse_list_html(html(410001, false).as_bytes(), &spec)
            .err()
            .unwrap()
            .code,
        "dimensions_contract"
    );
    spec.width = None;
    spec.aggregate_score = Some(Range {
        min: Some(10),
        max: None,
    });
    assert_eq!(
        crate::providers::webpage::parse_list_html(html(410001, false).as_bytes(), &spec)
            .err()
            .unwrap()
            .code,
        "score_contract"
    );
    spec.aggregate_score = None;
    spec.sort = Sort::Score;
    let body = html(410001, false)
        .replace("</ul>", "<li id=\"p410002\"></li></ul>")
        .replace("</html>", &format!("<script>Post.register({});</script></html>",
            serde_json::json!({"id":410002,"width":1920,"height":1080,"author":"synthetic","score":100,"rating":"e","tags":"landscape","preview_url":"https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg"})));
    assert_eq!(
        crate::providers::webpage::parse_list_html(body.as_bytes(), &spec)
            .err()
            .unwrap()
            .code,
        "order_contract"
    );
}
