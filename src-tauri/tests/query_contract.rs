use anime_wallpaper::{
    core::{
        ConnectionPath, Rating, SearchSpec, Site,
        query::{CalendarDate, CalendarPeriod, Direction, Discovery, Range, Sort},
    },
    providers,
};
use std::sync::Arc;
use tokio::sync::Semaphore;

fn spec() -> SearchSpec {
    SearchSpec::new(Site::Yandere, Rating::Safe, 1, 24)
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
            "sort" => serde_json::json!("score"),
            "direction" => serde_json::json!("asc"),
            "discovery" => serde_json::json!({"kind":"random"}),
            _ => serde_json::json!({"min":1,"max":2}),
        };
        advanced.push(serde_json::from_value::<SearchSpec>(wire).unwrap());
    }
    for site in [Site::Yandere, Site::Konachan] {
        for input in &advanced {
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
    assert_eq!(
        providers::list_url(&input).unwrap_err().code,
        "query_unverified"
    );
}

#[tokio::test]
async fn offline_tag_search_is_literal_and_cannot_override_rating() {
    let mut input = spec();
    input.tags = vec!["tattoo".into()];
    input.excluded_tags = vec!["genshin_impact".into()];
    let page = providers::parse_body(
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
    let page = providers::parse_body(
        include_bytes!("../fixtures/yandere-safe.json").to_vec(),
        input,
        ConnectionPath::Offline,
        Arc::new(Semaphore::new(2)),
    )
    .await
    .unwrap();
    assert!(page.posts.is_empty());
}
