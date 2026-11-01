use super::*;
use crate::core::{
    Rating,
    query::{
        CalendarDate, CalendarPeriod, Direction, Discovery, Sort, calendar_date_range,
        ranking_bounds,
    },
};
use serde_json::{Value, json};

fn spec(period: CalendarPeriod) -> SearchSpec {
    let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 2, 24);
    spec.sort = Sort::Score;
    spec.discovery = Discovery::RankedPeriod {
        period,
        date: CalendarDate {
            year: 2026,
            month: 10,
            day: 10,
        },
    };
    spec
}

fn body() -> Value {
    let mut body: Value =
        serde_json::from_slice(include_bytes!("../../fixtures/yandere-api-v2.json")).unwrap();
    let start = ranking_bounds(
        CalendarPeriod::Day,
        CalendarDate {
            year: 2026,
            month: 10,
            day: 10,
        },
    )
    .0;
    for (index, post) in body["posts"].as_array_mut().unwrap().iter_mut().enumerate() {
        post["created_at"] = json!(start + index as i64);
        post["score"] = json!(1000 - index as i64);
    }
    body
}

#[test]
fn ranked_period_routes_use_date_score_and_real_paging() {
    for (period, range) in [
        (CalendarPeriod::Day, "2026-10-10..2026-10-10"),
        (CalendarPeriod::Week, "2026-10-05..2026-10-11"),
        (CalendarPeriod::Month, "2026-10-01..2026-10-31"),
    ] {
        let spec = spec(period);
        let url = list_url(&spec).unwrap();
        let pairs: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(url.path(), "/post.json");
        assert_eq!(pairs["tags"], format!("date:{range} order:score"));
        assert_eq!(pairs["page"], "2");
        assert!(!spec.is_popular());
        assert_eq!(
            webpage::list_url(&spec).err().unwrap().code,
            "webpage_unverified"
        );
        let restored: SearchSpec =
            serde_json::from_value(serde_json::to_value(&spec).unwrap()).unwrap();
        assert_eq!(restored, spec);
    }
    let mut invalid = spec(CalendarPeriod::Day);
    invalid.sort = Sort::Latest;
    assert!(invalid.validate().is_err());
    invalid.sort = Sort::Score;
    invalid.direction = Direction::Asc;
    assert!(invalid.validate().is_err());
    invalid.direction = Direction::Desc;
    invalid.site = Site::Konachan;
    assert_eq!(
        crate::sites::validate_query(&invalid).is_ok(),
        cfg!(target_os = "linux")
    );
}

#[test]
fn ranked_calendar_handles_leap_days_week_year_edges_and_utc_boundary() {
    let date = CalendarDate {
        year: 2024,
        month: 2,
        day: 29,
    };
    assert_eq!(
        calendar_date_range(CalendarPeriod::Month, date),
        "2024-02-01..2024-02-29"
    );
    assert_eq!(
        calendar_date_range(
            CalendarPeriod::Week,
            CalendarDate {
                year: 2026,
                month: 1,
                day: 1
            }
        ),
        "2025-12-29..2026-01-04"
    );
    assert_eq!(
        calendar_date_range(
            CalendarPeriod::Month,
            CalendarDate {
                year: 9999,
                month: 12,
                day: 31
            }
        ),
        "9999-12-01..9999-12-31"
    );
    assert_eq!(
        ranking_bounds(
            CalendarPeriod::Day,
            CalendarDate {
                year: 1970,
                month: 1,
                day: 1
            }
        ),
        (0, 86400)
    );
}

#[test]
fn ranked_response_checks_all_dates_and_order_before_rating_filter() {
    let spec = spec(CalendarPeriod::Day);
    let body = body();
    assert!(
        !parse_api_list(&serde_json::to_vec(&body).unwrap(), &spec)
            .unwrap()
            .is_empty()
    );
    let (start, end) = ranking_bounds(
        CalendarPeriod::Day,
        CalendarDate {
            year: 2026,
            month: 10,
            day: 10,
        },
    );
    for timestamp in [start - 1, end] {
        let mut bad = body.clone();
        bad["posts"][0]["created_at"] = json!(timestamp);
        assert_eq!(
            parse_api_list(&serde_json::to_vec(&bad).unwrap(), &spec)
                .err()
                .unwrap()
                .code,
            "ranking_contract"
        );
    }
    let mut missing = body.clone();
    missing["posts"][0]
        .as_object_mut()
        .unwrap()
        .remove("created_at");
    assert_eq!(
        parse_api_list(&serde_json::to_vec(&missing).unwrap(), &spec)
            .err()
            .unwrap()
            .code,
        "ranking_contract"
    );
    let mut bad_order = body.clone();
    // 第二个样本高分，即使分级隐藏也不能放过错误响应。
    let second = bad_order["posts"][0].clone();
    bad_order["posts"].as_array_mut().unwrap().push(second);
    let last = bad_order["posts"].as_array().unwrap().len() - 1;
    bad_order["posts"][last]["score"] = json!(2000);
    bad_order["posts"][last]["rating"] = json!("e");
    let mut safe = spec.clone();
    safe.rating = Rating::Safe;
    assert_eq!(
        parse_api_list(&serde_json::to_vec(&bad_order).unwrap(), &safe)
            .err()
            .unwrap()
            .code,
        "ranking_contract"
    );
}

#[tokio::test]
async fn ranked_api_failure_never_falls_back_and_offline_never_fakes_ranking() {
    let spec = spec(CalendarPeriod::Day);
    let error = route_list(
        &spec,
        ConnectionPreference::Auto,
        || async { Err(AppError::network()) },
        || async { panic!("不能回退未验的网页日期契约") },
    )
    .await
    .err()
    .unwrap();
    assert_eq!(error.code, "network");
    let error = route_list(
        &spec,
        ConnectionPreference::Webpage,
        || async { panic!("显式网页偏好不应请求API") },
        || async { panic!("不能请求未验网页") },
    )
    .await
    .err()
    .unwrap();
    assert_eq!(error.code, "webpage_unverified");
    let error = parse_body(
        serde_json::to_vec(&body()).unwrap(),
        spec,
        ConnectionPath::Offline,
        Arc::new(Semaphore::new(1)),
    )
    .await
    .err()
    .unwrap();
    assert_eq!(error.code, "discovery_unavailable");
}

#[test]
fn year_custom_dates_and_random_preserve_query_constraints() {
    use crate::core::query::Range;
    let leap = CalendarDate {
        year: 2024,
        month: 2,
        day: 29,
    };
    assert_eq!(
        calendar_date_range(CalendarPeriod::Year, leap),
        "2024-01-01..2024-12-31"
    );
    let bounds = ranking_bounds(CalendarPeriod::Year, leap);
    assert_eq!(bounds.1 - bounds.0, 366 * 86400);
    let mut request = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
    request.tags = vec!["landscape".into()];
    request.sort = Sort::Random;
    request.date_range = Some(Range {
        min: Some(CalendarDate {
            year: 2026,
            month: 10,
            day: 10,
        }),
        max: Some(CalendarDate {
            year: 2026,
            month: 10,
            day: 10,
        }),
    });
    let url = list_url(&request).unwrap();
    let tags = url
        .query_pairs()
        .find(|(key, _)| key == "tags")
        .unwrap()
        .1
        .into_owned();
    assert_eq!(tags, "landscape date:2026-10-10..2026-10-10 order:random");
    assert!(webpage::list_url(&request).is_err());
    let mut sample = body();
    assert!(parse_api_list(&serde_json::to_vec(&sample).unwrap(), &request).is_ok());
    sample["posts"][0]["created_at"] = json!(0);
    assert_eq!(
        parse_api_list(&serde_json::to_vec(&sample).unwrap(), &request)
            .err()
            .unwrap()
            .code,
        "date_contract"
    );
    request.date_range.as_mut().unwrap().min = Some(CalendarDate {
        year: 2026,
        month: 10,
        day: 11,
    });
    assert!(request.validate().is_err());
    request.date_range = None;
    request.direction = Direction::Asc;
    assert!(request.validate().is_err());
}
