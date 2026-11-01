use anime_wallpaper::{
    core::{
        ConnectionPath, Rating, SearchSpec, Site,
        query::{CalendarDate, CalendarPeriod, Direction, Discovery, Range, Sort},
    },
    providers,
};
use std::sync::Arc;
use tokio::sync::Semaphore;

// 历史夹具是v1数组；测试API路径时包装为当前v2响应，不放宽生产解析。
async fn parse_body(
    body: Vec<u8>,
    spec: SearchSpec,
    path: ConnectionPath,
    parsers: Arc<Semaphore>,
) -> Result<providers::ProviderPage, anime_wallpaper::core::AppError> {
    let body = if path == ConnectionPath::Api {
        match serde_json::from_slice::<serde_json::Value>(&body) {
            Ok(posts) if posts.is_array() => {
                serde_json::to_vec(&serde_json::json!({"posts":posts,"tags":{}})).unwrap()
            }
            _ => body,
        }
    } else {
        body
    };
    providers::parse_body(body, spec, path, parsers).await
}

fn spec() -> SearchSpec {
    SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24)
}

#[test]
fn ratio_sort_preserves_query_scope_and_rejects_unverified_direction_and_site() {
    let mut input = spec();
    input.sort = Sort::Ratio;
    input.page = 2;
    input.tags = vec!["seifuku".into()];
    input.excluded_tags = vec!["chibi".into()];
    let api = providers::list_url(&input).unwrap();
    let html = providers::webpage::list_url(&input).unwrap();
    assert_eq!(api.query(), html.query());
    assert!(
        api.query_pairs()
            .any(|(key, value)| key == "page" && value == "2")
    );
    assert_eq!(
        api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
        "seifuku -chibi rating:safe width:1.. height:1.. -flash order:landscape"
    );
    input.direction = Direction::Asc;
    assert_eq!(
        providers::list_url(&input).unwrap_err().code,
        "query_unverified"
    );
    assert_eq!(
        providers::webpage::list_url(&input).unwrap_err().code,
        "query_unverified"
    );
    input.direction = Direction::Desc;
    input.site = Site::Konachan;
    input.tags.clear();
    input.excluded_tags.clear();
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
}

#[tokio::test]
async fn ratio_sort_validates_source_order_and_only_sorts_offline_samples() {
    let mut input = spec();
    input.sort = Sort::Ratio;
    let parsers = Arc::new(Semaphore::new(2));
    assert_eq!(
        parse_body(
            include_bytes!("../fixtures/yandere-ratio-desc.json").to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    assert_eq!(
        parse_body(
            include_bytes!("../fixtures/yandere-ratio-asc.json").to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    let result = parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        input.clone(),
        ConnectionPath::Offline,
        parsers.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        result
            .posts
            .iter()
            .map(|item| item.post.post_id)
            .collect::<Vec<_>>(),
        [1270237, 1270235, 1270233]
    );
    input.direction = Direction::Asc;
    for path in [
        ConnectionPath::Api,
        ConnectionPath::Webpage,
        ConnectionPath::Offline,
    ] {
        assert_eq!(
            parse_body(
                include_bytes!("../fixtures/yandere-safe.json").to_vec(),
                input.clone(),
                path,
                parsers.clone()
            )
            .await
            .err()
            .unwrap()
            .code,
            "query_unverified"
        );
    }
}

#[tokio::test]
async fn ratio_sort_is_exact_at_large_sizes_allows_ties_and_enforces_scope() {
    let mut input = spec();
    input.sort = Sort::Ratio;
    let parsers = Arc::new(Semaphore::new(2));
    let mut rows: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/yandere-safe.json")).unwrap();
    // 两个比例在f64中相等，但精确交叉乘积差1；前两条同宽高比。
    for (index, row) in rows.as_array_mut().unwrap().iter_mut().enumerate() {
        row["width"] = serde_json::json!(if index == 2 {
            u32::MAX - 2
        } else {
            u32::MAX - 1
        });
        row["height"] = serde_json::json!(if index == 2 { u32::MAX - 1 } else { u32::MAX });
    }
    assert!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .is_ok()
    );
    rows.as_array_mut().unwrap().swap(1, 2);
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    rows.as_array_mut().unwrap().swap(1, 2);
    rows[0]["tags"] = serde_json::json!("flash");
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Offline,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        2
    );
    rows[0]["tags"] = serde_json::json!("tattoo");
    for size in [
        serde_json::Value::Null,
        serde_json::json!(-1),
        serde_json::json!(0),
    ] {
        rows[0]["height"] = size;
        assert_eq!(
            parse_body(
                serde_json::to_vec(&rows).unwrap(),
                input.clone(),
                ConnectionPath::Api,
                parsers.clone()
            )
            .await
            .err()
            .unwrap()
            .code,
            "contract"
        );
    }
}

#[test]
fn area_sort_encodes_valid_sizes_and_preserves_tag_rating_and_page() {
    let mut input = spec();
    input.sort = Sort::Area;
    input.page = 2;
    input.tags = vec!["seifuku".into()];
    input.excluded_tags = vec!["chibi".into()];
    for (direction, token) in [
        (Direction::Asc, "order:mpixels_asc"),
        (Direction::Desc, "order:mpixels"),
    ] {
        input.direction = direction;
        let api = providers::list_url(&input).unwrap();
        let html = providers::webpage::list_url(&input).unwrap();
        assert_eq!(api.query(), html.query());
        assert!(
            api.query_pairs()
                .any(|(key, value)| key == "page" && value == "2")
        );
        assert_eq!(
            api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
            format!("seifuku -chibi rating:safe width:1.. height:1.. -flash {token}")
        );
    }
    input.site = Site::Konachan;
    input.tags.clear();
    input.excluded_tags.clear();
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
}

#[tokio::test]
async fn area_sort_checks_real_order_and_only_sorts_offline_samples() {
    let mut input = spec();
    input.sort = Sort::Area;
    let parsers = Arc::new(Semaphore::new(2));
    for (direction, fixture) in [
        (
            Direction::Desc,
            include_bytes!("../fixtures/yandere-area-desc.json").as_slice(),
        ),
        (
            Direction::Asc,
            include_bytes!("../fixtures/yandere-area-asc.json").as_slice(),
        ),
    ] {
        input.direction = direction;
        assert_eq!(
            parse_body(
                fixture.to_vec(),
                input.clone(),
                ConnectionPath::Api,
                parsers.clone()
            )
            .await
            .unwrap()
            .posts
            .len(),
            3
        );
        input.direction = if direction == Direction::Asc {
            Direction::Desc
        } else {
            Direction::Asc
        };
        assert_eq!(
            parse_body(
                fixture.to_vec(),
                input.clone(),
                ConnectionPath::Api,
                parsers.clone()
            )
            .await
            .err()
            .unwrap()
            .code,
            "order_contract"
        );
    }
    for (direction, expected) in [
        (Direction::Asc, [1270237, 1270233, 1270235]),
        (Direction::Desc, [1270235, 1270233, 1270237]),
    ] {
        input.direction = direction;
        let result = parse_body(
            include_bytes!("../fixtures/yandere-safe.json").to_vec(),
            input.clone(),
            ConnectionPath::Offline,
            parsers.clone(),
        )
        .await
        .unwrap();
        assert_eq!(
            result
                .posts
                .iter()
                .map(|item| item.post.post_id)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[tokio::test]
async fn area_sort_uses_full_integer_product_accepts_ties_and_rejects_invalid_sizes() {
    let mut input = spec();
    input.sort = Sort::Area;
    input.direction = Direction::Asc;
    let parsers = Arc::new(Semaphore::new(2));
    let mut rows: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/yandere-safe.json")).unwrap();
    // 反向ID、相同面积和大于u32的面积不能破坏方向校验。
    for (index, row) in rows.as_array_mut().unwrap().iter_mut().enumerate() {
        row["width"] = serde_json::json!(u32::MAX);
        row["height"] = serde_json::json!(if index == 2 { u32::MAX } else { 2 });
    }
    assert!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .is_ok()
    );
    input.direction = Direction::Desc;
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    rows[0]["tags"] = serde_json::json!("flash");
    input.direction = Direction::Asc;
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Offline,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        2
    );
    rows[0]["tags"] = serde_json::json!("tattoo");
    for size in [
        serde_json::Value::Null,
        serde_json::json!(-582),
        serde_json::json!(0),
    ] {
        rows[0]["height"] = size;
        assert_eq!(
            parse_body(
                serde_json::to_vec(&rows).unwrap(),
                input.clone(),
                ConnectionPath::Api,
                parsers.clone()
            )
            .await
            .err()
            .unwrap()
            .code,
            "contract"
        );
    }
}

#[test]
fn score_sort_is_structured_and_shared_by_both_paths() {
    let mut input = spec();
    input.sort = Sort::Score;
    for (direction, token) in [
        (Direction::Desc, "order:score"),
        (Direction::Asc, "order:score_asc"),
    ] {
        input.direction = direction;
        let api = providers::list_url(&input).unwrap();
        let html = providers::webpage::list_url(&input).unwrap();
        assert_eq!(api.query(), html.query());
        assert_eq!(
            api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
            format!("rating:safe {token}")
        );
    }
    input.site = Site::Konachan;
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
}

#[tokio::test]
async fn score_sort_allows_ties_rejects_wrong_order_and_sorts_only_offline() {
    let mut input = spec();
    input.sort = Sort::Score;
    let parsers = Arc::new(Semaphore::new(2));
    for (direction, fixture) in [
        (
            Direction::Desc,
            include_bytes!("../fixtures/yandere-score-desc.json").as_slice(),
        ),
        (
            Direction::Asc,
            include_bytes!("../fixtures/yandere-score-asc.json").as_slice(),
        ),
    ] {
        input.direction = direction;
        let result = parse_body(
            fixture.to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone(),
        )
        .await
        .unwrap();
        assert_eq!(result.posts.len(), 3);
    }
    assert_eq!(
        parse_body(
            include_bytes!("../fixtures/yandere-score-desc.json").to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    let result = parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        input,
        ConnectionPath::Offline,
        parsers,
    )
    .await
    .unwrap();
    assert_eq!(
        result
            .posts
            .iter()
            .map(|item| item.post.aggregate_score)
            .collect::<Vec<_>>(),
        [3, 6, 11]
    );
}

#[test]
fn oldest_order_uses_verified_moebooru_token_and_rejects_other_site() {
    let mut input = spec();
    input.direction = Direction::Asc;
    input.tags = vec!["seifuku".into()];
    input.excluded_tags = vec!["chibi".into()];
    input.page = 2;
    let api = providers::list_url(&input).unwrap();
    let html = providers::webpage::list_url(&input).unwrap();
    assert_eq!(api.query(), html.query());
    assert_eq!(
        api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
        "seifuku -chibi rating:safe order:id"
    );
    input.site = Site::Konachan;
    input.tags.clear();
    input.excluded_tags.clear();
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
}

#[tokio::test]
async fn oldest_order_validates_live_results_and_only_sorts_offline_samples() {
    let mut input = spec();
    input.direction = Direction::Asc;
    let parsers = Arc::new(Semaphore::new(2));
    let result = parse_body(
        include_bytes!("../fixtures/yandere-oldest.json").to_vec(),
        input.clone(),
        ConnectionPath::Api,
        parsers.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        result
            .posts
            .iter()
            .map(|item| item.post.post_id)
            .collect::<Vec<_>>(),
        [3, 5, 7]
    );
    let mut reversed: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/yandere-oldest.json")).unwrap();
    reversed.as_array_mut().unwrap().reverse();
    assert_eq!(
        parse_body(
            serde_json::to_vec(&reversed).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "order_contract"
    );
    let offline = parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        input,
        ConnectionPath::Offline,
        parsers,
    )
    .await
    .unwrap();
    assert_eq!(
        offline
            .posts
            .iter()
            .map(|item| item.post.post_id)
            .collect::<Vec<_>>(),
        [1270233, 1270235, 1270237]
    );
}

#[test]
fn legacy_input_defaults_and_roundtrip_preserve_the_structured_contract() {
    let legacy: SearchSpec =
        serde_json::from_str(r#"{"site":"yandere","rating":"safe","page":1,"limit":24}"#).unwrap();
    assert_eq!(legacy, spec());
    let mut structured = spec();
    structured.tags = vec!["landscape".into()];
    structured.excluded_tags = vec!["text".into()];
    structured.width = Some(Range {
        min: Some(1920),
        max: None,
    });
    structured.aspect_ratio = Some(Range {
        min: Some(1.5),
        max: Some(2.0),
    });
    structured.aggregate_score = Some(Range {
        min: Some(10),
        max: None,
    });
    structured.sort = Sort::Score;
    structured.direction = Direction::Asc;
    structured.validate().unwrap();
    let wire = serde_json::to_value(&structured).unwrap();
    assert_eq!(wire["excludedTags"][0], "text");
    assert_eq!(wire["aggregateScore"]["min"], 10);
    assert_eq!(
        serde_json::from_value::<SearchSpec>(wire).unwrap(),
        structured
    );
}

#[test]
fn normalization_is_stable_and_preserves_site_rating_page_and_case() {
    let mut input = spec();
    input.tags = vec![
        "中文".into(),
        "Alice".into(),
        "alice".into(),
        "Alice".into(),
    ];
    input.excluded_tags = vec!["text".into(), "logo".into(), "text".into()];
    let normalized = input.normalized().unwrap();
    assert_eq!(normalized.tags, ["Alice", "alice", "中文"]);
    assert_eq!(normalized.excluded_tags, ["logo", "text"]);
    assert_eq!(normalized.normalized().unwrap(), normalized);
    assert_eq!(normalized.site, input.site);
    assert_eq!(normalized.rating, Rating::Safe);
    assert_eq!(normalized.page, 1);
}

#[test]
fn tags_cannot_override_rating_or_smuggle_query_operators() {
    for tag in [
        "",
        "rating:explicit",
        "order:score",
        "a b",
        "a\nb",
        "a\u{a0}b",
        "-tag",
        "~tag",
        "tag*",
        "a\\b",
        "\"tag\"",
        "a\0b",
    ] {
        let mut input = spec();
        input.tags = vec![tag.into()];
        assert_eq!(input.validate().unwrap_err().code, "invalid_input");
        input.tags.clear();
        input.excluded_tags = vec![tag.into()];
        assert!(input.validate().is_err());
    }
    let mut input = spec();
    input.tags = vec!["x".repeat(129)];
    assert!(input.validate().is_err());
    input.tags = (0..21).map(|i| format!("tag{i}")).collect();
    assert!(input.validate().is_err());
    input.tags = vec!["tag".into()];
    input.excluded_tags = vec!["tag".into()];
    assert!(input.validate().is_err());
}

#[test]
fn ranges_reject_empty_reversed_zero_nonfinite_and_out_of_budget_values() {
    for range in [
        Range {
            min: None,
            max: None,
        },
        Range {
            min: Some(0),
            max: None,
        },
        Range {
            min: Some(200),
            max: Some(100),
        },
        Range {
            min: None,
            max: Some(100001),
        },
    ] {
        let mut input = spec();
        input.width = Some(range.clone());
        assert!(input.validate().is_err());
        input.width = None;
        input.height = Some(range);
        assert!(input.validate().is_err());
    }
    for value in [0.0, -1.0, f64::NAN, f64::INFINITY, 101.0] {
        let mut input = spec();
        input.aspect_ratio = Some(Range {
            min: Some(value),
            max: None,
        });
        assert!(input.validate().is_err());
    }
    let mut input = spec();
    input.aspect_ratio = Some(Range {
        min: Some(2.0),
        max: Some(1.0),
    });
    assert!(input.validate().is_err());
    input.aspect_ratio = None;
    input.aggregate_score = Some(Range {
        min: Some(1_000_000_001),
        max: None,
    });
    assert!(input.validate().is_err());
    input.aggregate_score = Some(Range {
        min: Some(-10),
        max: Some(100),
    });
    assert!(input.validate().is_ok());
}

#[test]
fn calendar_validation_handles_leap_days_and_rejects_impossible_dates() {
    for (date, valid) in [
        (
            CalendarDate {
                year: 2000,
                month: 2,
                day: 29,
            },
            true,
        ),
        (
            CalendarDate {
                year: 2024,
                month: 2,
                day: 29,
            },
            true,
        ),
        (
            CalendarDate {
                year: 2100,
                month: 2,
                day: 29,
            },
            false,
        ),
        (
            CalendarDate {
                year: 2026,
                month: 2,
                day: 29,
            },
            false,
        ),
        (
            CalendarDate {
                year: 2026,
                month: 4,
                day: 31,
            },
            false,
        ),
        (
            CalendarDate {
                year: 2026,
                month: 0,
                day: 1,
            },
            false,
        ),
        (
            CalendarDate {
                year: 2026,
                month: 13,
                day: 1,
            },
            false,
        ),
        (
            CalendarDate {
                year: 2026,
                month: 1,
                day: 0,
            },
            false,
        ),
    ] {
        let mut input = spec();
        input.discovery = Discovery::Calendar {
            period: CalendarPeriod::Day,
            date,
        };
        assert_eq!(input.validate().is_ok(), valid);
    }
}

#[test]
fn random_and_popular_are_single_batch_modes_not_regular_pagination() {
    for discovery in [
        Discovery::Random {},
        Discovery::Recent { hours: 24 },
        Discovery::Calendar {
            period: CalendarPeriod::Week,
            date: CalendarDate {
                year: 2026,
                month: 10,
                day: 10,
            },
        },
    ] {
        let mut input = spec();
        input.discovery = discovery;
        assert!(input.validate().is_ok());
        input.page = 2;
        assert!(input.validate().is_err());
        input.page = 1;
        input.sort = Sort::Score;
        assert!(input.validate().is_err());
    }
    let mut input = spec();
    input.discovery = Discovery::Recent { hours: 0 };
    assert!(input.validate().is_err());
    input.discovery = Discovery::Recent { hours: 12 };
    assert!(input.validate().is_err());
}

#[test]
fn unknown_fields_are_rejected_in_nested_objects_and_enums() {
    let base = serde_json::to_value(spec()).unwrap();
    for (field, value) in [
        (
            "width",
            serde_json::json!({"min":1,"max":2,"url":"https://example.test"}),
        ),
        (
            "discovery",
            serde_json::json!({"kind":"random","cursor":"x"}),
        ),
        (
            "discovery",
            serde_json::json!({"kind":"calendar","period":"day","date":{"year":2026,"month":10,"day":10,"timezone":"UTC"}}),
        ),
        ("sort", serde_json::json!("vote")),
        ("direction", serde_json::json!("reverse")),
    ] {
        let mut wire = base.clone();
        wire[field] = value;
        assert!(
            serde_json::from_value::<SearchSpec>(wire).is_err(),
            "未拒绝字段：{field}"
        );
    }
}

#[tokio::test]
async fn unverified_filters_never_reach_api_webpage_or_offline_parser() {
    let mut advanced = Vec::new();
    for field in [
        "tags",
        "excludedTags",
        "width",
        "height",
        "aspectRatio",
        "aggregateScore",
        "sort",
        "direction",
        "discovery",
    ] {
        let mut wire = serde_json::to_value(spec()).unwrap();
        wire[field] = match field {
            "tags" | "excludedTags" => serde_json::json!(["landscape", "scenic", "tattoo"]),
            "sort" => serde_json::json!("ratio"),
            "direction" => serde_json::json!("asc"),
            "discovery" => serde_json::json!({"kind":"random"}),
            _ => serde_json::json!({"min":1,"max":2}),
        };
        if field == "sort" {
            wire["direction"] = serde_json::json!("asc");
        }
        advanced.push(serde_json::from_value::<SearchSpec>(wire).unwrap());
    }
    for site in [Site::Yandere, Site::Konachan] {
        for input in &advanced {
            if (site == Site::Yandere || cfg!(target_os = "linux"))
                && ((input.direction == Direction::Asc && input.sort != Sort::Ratio)
                    || input.aggregate_score.is_some()
                    || input.width.is_some()
                    || input.height.is_some()
                    || input.aspect_ratio.is_some())
            {
                continue;
            }
            let mut input = input.clone();
            input.site = site;
            input.validate().unwrap();
            assert_eq!(
                providers::list_url(&input).unwrap_err().code,
                "query_unverified"
            );
            assert_eq!(
                providers::webpage::list_url(&input).unwrap_err().code,
                "query_unverified"
            );
            assert_eq!(
                providers::parse_list(b"[]", &input).err().unwrap().code,
                "query_unverified"
            );
            for preference in [
                anime_wallpaper::core::ConnectionPreference::Auto,
                anime_wallpaper::core::ConnectionPreference::Api,
                anime_wallpaper::core::ConnectionPreference::Webpage,
            ] {
                let result = providers::route_list(
                    &input,
                    preference,
                    || async { panic!("不能发出未验证 API 查询") },
                    || async { panic!("不能发出未验证网页查询") },
                )
                .await;
                assert_eq!(result.err().unwrap().code, "query_unverified");
            }
        }
    }
    let url = providers::list_url(&spec()).unwrap();
    assert_eq!(
        url.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
        "rating:safe"
    );
}

#[test]
fn verified_tag_query_preserves_rating_url_encoding_and_paging() {
    let mut input = spec();
    input.tags = vec!["fortune×world".into()];
    input.excluded_tags = vec!["tattoo".into()];
    input.page = 2;
    let api = providers::list_url(&input).unwrap();
    let html = providers::webpage::list_url(&input).unwrap();
    assert_eq!(api.query(), html.query());
    assert_eq!(
        api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
        "fortune×world -tattoo rating:safe"
    );
    assert_eq!(
        api.query_pairs().find(|(key, _)| key == "page").unwrap().1,
        "2"
    );
    input.site = Site::Konachan;
    if cfg!(target_os = "linux") {
        let native = providers::list_url(&input).unwrap();
        assert_eq!(native.host_str(), Some("konachan.com"));
        assert_eq!(native.query(), api.query());
    } else {
        assert!(providers::list_url(&input).is_err());
    }
}

#[tokio::test]
async fn offline_tag_search_is_literal_and_cannot_override_rating() {
    let mut input = spec();
    input.tags = vec!["tattoo".into()];
    input.excluded_tags = vec!["genshin_impact".into()];
    let page = parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        input.clone(),
        ConnectionPath::Offline,
        Arc::new(Semaphore::new(2)),
    )
    .await
    .unwrap();
    assert_eq!(page.posts.len(), 1);
    assert_eq!(page.posts[0].post.post_id, 1270237);
    input.rating = Rating::Explicit;
    let page = parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        input,
        ConnectionPath::Offline,
        Arc::new(Semaphore::new(2)),
    )
    .await
    .unwrap();
    assert!(page.posts.is_empty());
}

#[test]
fn score_range_tokens_preserve_scope_and_reject_other_site() {
    let mut input = spec();
    input.tags = vec!["tattoo".into()];
    input.page = 2;
    for (min, max, token) in [
        (Some(10), Some(20), "10..20"),
        (Some(100), None, "100.."),
        (None, Some(5), "..5"),
        (Some(0), Some(0), "0"),
        (Some(-5), Some(-1), "-5..-1"),
    ] {
        input.aggregate_score = Some(Range { min, max });
        let api = providers::list_url(&input).unwrap();
        assert_eq!(
            api.query(),
            providers::webpage::list_url(&input).unwrap().query()
        );
        assert_eq!(
            api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
            format!("tattoo rating:safe score:{token}")
        );
        assert!(
            api.query_pairs()
                .any(|(key, value)| key == "page" && value == "2")
        );
    }
    input.site = Site::Konachan;
    input.tags.clear();
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
}
#[tokio::test]
async fn score_range_live_contract_rejects_outliers_and_accepts_empty() {
    let mut input = spec();
    input.aggregate_score = Some(Range {
        min: Some(10),
        max: Some(20),
    });
    let fixture = include_bytes!("../fixtures/yandere-score-range.json");
    let parsers = Arc::new(Semaphore::new(2));
    assert_eq!(
        parse_body(
            fixture.to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    let mut rows: serde_json::Value = serde_json::from_slice(fixture).unwrap();
    for value in [9, 21] {
        rows[0]["score"] = serde_json::json!(value);
        assert_eq!(
            parse_body(
                serde_json::to_vec(&rows).unwrap(),
                input.clone(),
                ConnectionPath::Api,
                parsers.clone()
            )
            .await
            .err()
            .unwrap()
            .code,
            "score_contract"
        );
    }
    rows[0]["score"] = serde_json::json!(10);
    rows[1]["score"] = serde_json::json!(20);
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    assert!(
        parse_body(b"[]".to_vec(), input, ConnectionPath::Api, parsers)
            .await
            .unwrap()
            .posts
            .is_empty()
    );
}
#[tokio::test]
async fn score_range_offline_filters_inclusively_before_ordering() {
    let mut input = spec();
    for (min, max, expected) in [
        (Some(6), Some(11), vec![6, 11]),
        (None, Some(5), vec![3]),
        (Some(10), None, vec![11]),
        (Some(6), Some(6), vec![6]),
        (Some(-5), Some(-1), vec![]),
    ] {
        input.aggregate_score = Some(Range { min, max });
        let result = parse_body(
            include_bytes!("../fixtures/yandere-safe.json").to_vec(),
            input.clone(),
            ConnectionPath::Offline,
            Arc::new(Semaphore::new(2)),
        )
        .await
        .unwrap();
        assert_eq!(
            result
                .posts
                .iter()
                .map(|item| item.post.aggregate_score)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn dimension_ranges_share_urls_and_do_not_duplicate_geometric_constraints() {
    let mut input = spec();
    input.page = 2;
    input.tags = vec!["tattoo".into()];
    input.excluded_tags = vec!["scenic".into()];
    input.width = Some(Range {
        min: Some(2400),
        max: Some(4000),
    });
    input.height = Some(Range {
        min: None,
        max: Some(4100),
    });
    input.aggregate_score = Some(Range {
        min: Some(3),
        max: Some(11),
    });
    for (sort, direction, order) in [
        (Sort::Latest, Direction::Desc, ""),
        (Sort::Latest, Direction::Asc, " order:id"),
        (Sort::Score, Direction::Asc, " order:score_asc"),
        (Sort::Area, Direction::Desc, " order:mpixels"),
        (Sort::Ratio, Direction::Desc, " order:landscape"),
    ] {
        input.sort = sort;
        input.direction = direction;
        let api = providers::list_url(&input).unwrap();
        assert_eq!(
            api.query(),
            providers::webpage::list_url(&input).unwrap().query()
        );
        assert_eq!(
            api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
            format!(
                "tattoo -scenic rating:safe score:3..11 width:2400..4000 height:1..4100 -flash{order}"
            )
        );
        assert!(
            api.query_pairs()
                .any(|(key, value)| key == "page" && value == "2")
        );
    }
    input.site = Site::Konachan;
    input.tags.clear();
    input.excluded_tags.clear();
    input.sort = Sort::Latest;
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
    input.site = Site::Yandere;
    input.height = None;
    input.aggregate_score = None;
    for (min, max, token) in [
        (Some(4000), None, "4000.."),
        (None, Some(4000), "1..4000"),
        (Some(4000), Some(4000), "4000"),
    ] {
        input.width = Some(Range { min, max });
        assert_eq!(
            providers::list_url(&input)
                .unwrap()
                .query_pairs()
                .find(|(key, _)| key == "tags")
                .unwrap()
                .1,
            format!("rating:safe width:{token} height:1.. -flash")
        );
    }
}
#[tokio::test]
async fn dimensions_validate_live_boundaries_and_flash_and_accept_empty() {
    let mut input = spec();
    input.width = Some(Range {
        min: Some(2400),
        max: Some(4000),
    });
    input.height = Some(Range {
        min: Some(2000),
        max: Some(4100),
    });
    let fixture = include_bytes!("../fixtures/yandere-dimensions.json");
    let parsers = Arc::new(Semaphore::new(2));
    assert_eq!(
        parse_body(
            fixture.to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    let original: serde_json::Value = serde_json::from_slice(fixture).unwrap();
    for (field, value) in [
        ("width", 2399),
        ("width", 4001),
        ("height", 1999),
        ("height", 4101),
    ] {
        let mut rows = original.clone();
        rows[0][field] = serde_json::json!(value);
        assert_eq!(
            parse_body(
                serde_json::to_vec(&rows).unwrap(),
                input.clone(),
                ConnectionPath::Api,
                parsers.clone()
            )
            .await
            .err()
            .unwrap()
            .code,
            "dimensions_contract"
        );
    }
    let mut rows = original.clone();
    rows[0]["width"] = serde_json::json!(2400);
    rows[0]["height"] = serde_json::json!(2000);
    rows[1]["width"] = serde_json::json!(4000);
    rows[1]["height"] = serde_json::json!(4100);
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    rows[0]["tags"] = serde_json::json!("flash");
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "dimensions_contract"
    );
    assert!(
        parse_body(b"[]".to_vec(), input, ConnectionPath::Api, parsers)
            .await
            .unwrap()
            .posts
            .is_empty()
    );
}
#[tokio::test]
async fn dimensions_offline_filters_combined_conditions_without_source_simulation() {
    let mut input = spec();
    input.width = Some(Range {
        min: Some(2400),
        max: Some(4000),
    });
    input.height = Some(Range {
        min: Some(2000),
        max: Some(4100),
    });
    input.aggregate_score = Some(Range {
        min: Some(6),
        max: Some(11),
    });
    input.tags = vec!["tattoo".into()];
    let fixture = include_bytes!("../fixtures/yandere-safe.json");
    let parsers = Arc::new(Semaphore::new(2));
    let result = parse_body(
        fixture.to_vec(),
        input.clone(),
        ConnectionPath::Offline,
        parsers.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        result
            .posts
            .iter()
            .map(|p| p.post.post_id)
            .collect::<Vec<_>>(),
        [1270233]
    );
    input.tags.clear();
    input.aggregate_score = None;
    input.height = None;
    input.width = Some(Range {
        min: Some(4000),
        max: Some(4000),
    });
    assert_eq!(
        parse_body(
            fixture.to_vec(),
            input.clone(),
            ConnectionPath::Offline,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        1
    );
    let mut rows: serde_json::Value = serde_json::from_slice(fixture).unwrap();
    rows[0]["tags"] = serde_json::json!("flash");
    assert!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input,
            ConnectionPath::Offline,
            parsers
        )
        .await
        .unwrap()
        .posts
        .is_empty()
    );
}

#[test]
fn aspect_query_precision_is_validated_before_execution_and_persistence() {
    use anime_wallpaper::core::query::aspect_units;
    for (value, units) in [
        (0.01, 10),
        (0.029, 29),
        (0.5, 500),
        (1.778, 1778),
        (100.0, 100000),
    ] {
        assert_eq!(aspect_units(value), Some(units));
    }
    for value in [0.001, 0.0, -1.0, 1.7778, 100.001, f64::NAN, f64::INFINITY] {
        let mut input = spec();
        input.aspect_ratio = Some(Range {
            min: Some(value),
            max: None,
        });
        assert!(input.validate().is_err());
        assert!(providers::list_url(&input).is_err());
        assert_eq!(aspect_units(value), None);
    }
}
#[test]
fn aspect_range_urls_preserve_other_filters_and_geometric_order() {
    let mut input = spec();
    input.aspect_ratio = Some(Range {
        min: Some(0.5),
        max: Some(2.0),
    });
    input.tags = vec!["tattoo".into()];
    input.excluded_tags = vec!["scenic".into()];
    input.aggregate_score = Some(Range {
        min: Some(3),
        max: Some(11),
    });
    input.width = Some(Range {
        min: Some(2400),
        max: Some(4000),
    });
    input.page = 2;
    input.sort = Sort::Ratio;
    let api = providers::list_url(&input).unwrap();
    assert_eq!(
        api.query(),
        providers::webpage::list_url(&input).unwrap().query()
    );
    assert_eq!(
        api.query_pairs().find(|(key, _)| key == "tags").unwrap().1,
        "tattoo -scenic rating:safe score:3..11 ratio:0.5..2 width:2400..4000 height:1.. -flash order:landscape"
    );
    assert!(
        api.query_pairs()
            .any(|(key, value)| key == "page" && value == "2")
    );
    input.site = Site::Konachan;
    input.tags.clear();
    input.excluded_tags.clear();
    input.width = None;
    input.aggregate_score = None;
    input.sort = Sort::Latest;
    assert_eq!(
        providers::list_url(&input).is_ok(),
        cfg!(target_os = "linux")
    );
    input.site = Site::Yandere;
    for (min, max, token) in [
        (Some(1.5), None, "1.5.."),
        (None, Some(0.7), "..0.7"),
        (Some(1.778), Some(1.778), "1.778"),
    ] {
        input.aspect_ratio = Some(Range { min, max });
        assert_eq!(
            providers::list_url(&input)
                .unwrap()
                .query_pairs()
                .find(|(key, _)| key == "tags")
                .unwrap()
                .1,
            format!("rating:safe ratio:{token} width:1.. height:1.. -flash")
        );
    }
    input.sort = Sort::Ratio;
    input.direction = Direction::Asc;
    assert_eq!(
        providers::list_url(&input).unwrap_err().code,
        "query_unverified"
    );
}
#[tokio::test]
async fn aspect_contract_checks_source_units_and_exact_integer_rounding() {
    let mut input = spec();
    input.aspect_ratio = Some(Range {
        min: Some(0.5),
        max: Some(2.0),
    });
    let fixture = include_bytes!("../fixtures/yandere-aspect-range.json");
    let parsers = Arc::new(Semaphore::new(2));
    assert_eq!(
        parse_body(
            fixture.to_vec(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    let original: serde_json::Value = serde_json::from_slice(fixture).unwrap();
    for (width, height, allowed) in [
        (999, 2000, true),
        (998, 2000, false),
        (4001, 2000, false),
        (4000, 2000, true),
        (u32::MAX, u32::MAX, true),
    ] {
        let mut rows = original.clone();
        rows[0]["width"] = serde_json::json!(width);
        rows[0]["height"] = serde_json::json!(height);
        let result = parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone(),
        )
        .await;
        if allowed {
            assert!(result.is_ok());
        } else {
            assert_eq!(result.err().unwrap().code, "aspect_contract");
        }
    }
    let mut rows = original.clone();
    for row in rows.as_array_mut().unwrap() {
        row["width"] = serde_json::json!(4000);
        row["height"] = serde_json::json!(2250);
    }
    input.aspect_ratio = Some(Range {
        min: Some(1.778),
        max: Some(1.778),
    });
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        3
    );
    rows[0]["width"] = serde_json::json!(3999);
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "aspect_contract"
    );
    assert!(
        parse_body(b"[]".to_vec(), input, ConnectionPath::Api, parsers)
            .await
            .unwrap()
            .posts
            .is_empty()
    );
}
#[tokio::test]
async fn aspect_offline_combines_ranges_tags_scores_and_flash_scope() {
    let mut input = spec();
    input.aspect_ratio = Some(Range {
        min: Some(0.5),
        max: Some(0.7),
    });
    input.width = Some(Range {
        min: Some(2400),
        max: Some(4000),
    });
    input.aggregate_score = Some(Range {
        min: Some(6),
        max: Some(11),
    });
    input.tags = vec!["tattoo".into()];
    let fixture = include_bytes!("../fixtures/yandere-safe.json");
    let parsers = Arc::new(Semaphore::new(2));
    let result = parse_body(
        fixture.to_vec(),
        input.clone(),
        ConnectionPath::Offline,
        parsers.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        result
            .posts
            .iter()
            .map(|p| p.post.post_id)
            .collect::<Vec<_>>(),
        [1270233]
    );
    input.width = None;
    input.aggregate_score = None;
    input.tags.clear();
    input.aspect_ratio = Some(Range {
        min: Some(1.778),
        max: Some(1.778),
    });
    assert_eq!(
        parse_body(
            fixture.to_vec(),
            input.clone(),
            ConnectionPath::Offline,
            parsers.clone()
        )
        .await
        .unwrap()
        .posts
        .len(),
        1
    );
    let mut rows: serde_json::Value = serde_json::from_slice(fixture).unwrap();
    rows[0]["tags"] = serde_json::json!("flash");
    rows.as_array_mut().unwrap().truncate(1);
    assert_eq!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input.clone(),
            ConnectionPath::Api,
            parsers.clone()
        )
        .await
        .err()
        .unwrap()
        .code,
        "dimensions_contract"
    );
    assert!(
        parse_body(
            serde_json::to_vec(&rows).unwrap(),
            input,
            ConnectionPath::Offline,
            parsers
        )
        .await
        .unwrap()
        .posts
        .is_empty()
    );
}
