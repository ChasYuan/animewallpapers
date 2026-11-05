use super::{MAX_METADATA_BYTES, ProviderPage, RawPost, parse_posts};
use crate::core::query::{CalendarPeriod, Direction, Discovery, Sort, calendar_bounds};
use crate::core::{AppError, ConnectionPath, Rating, SearchSpec};
use reqwest::Url;
use serde::Deserialize;

pub fn url(spec: &SearchSpec) -> Result<Url, AppError> {
    crate::sites::validate_query(spec)?;
    let mut url = Url::parse(spec.site.origin()).expect("固定源站 URL");
    match spec.discovery {
        Discovery::Recent { hours: 24 } => {
            url.set_path("/post/popular_recent.json");
            url.query_pairs_mut().append_pair("period", "1d");
        }
        Discovery::Calendar { period, date } => {
            url.set_path(match period {
                CalendarPeriod::Day => "/post/popular_by_day.json",
                CalendarPeriod::Week => "/post/popular_by_week.json",
                CalendarPeriod::Month => "/post/popular_by_month.json",
                CalendarPeriod::Year => {
                    return Err(AppError::new("query_unverified", "旧热门不支持年度"));
                }
            });
            url.query_pairs_mut()
                .append_pair("year", &date.year.to_string())
                .append_pair("month", &date.month.to_string())
                .append_pair("day", &date.day.to_string());
        }
        _ => {
            return Err(AppError::new(
                "query_unverified",
                "此查询不是已验证的热门周期",
            ));
        }
    }
    // 部署忽略 tags、rating、limit 和 page；只请求明确周期，返回后在 Rust 执行分级。
    Ok(url)
}

#[derive(Deserialize)]
struct PopularPost {
    #[serde(flatten)]
    post: RawPost,
    created_at: i64,
}

pub fn parse(body: &[u8], spec: &SearchSpec) -> Result<ProviderPage, AppError> {
    url(spec)?;
    let invalid = || {
        AppError::new(
            "popular_contract",
            "热门响应的结构、上限、日期或总分顺序不符合已验证契约",
        )
    };
    if body.len() > MAX_METADATA_BYTES {
        return Err(invalid());
    }
    let raw: Vec<PopularPost> = serde_json::from_slice(body).map_err(|_| invalid())?;
    if raw.len() > 40
        || raw
            .windows(2)
            .any(|pair| pair[0].post.score < pair[1].post.score)
    {
        return Err(invalid());
    }
    if let Discovery::Calendar { period, date } = spec.discovery {
        let (start, end) = calendar_bounds(period, date);
        if raw
            .iter()
            .any(|p| p.created_at < start || p.created_at >= end)
        {
            return Err(invalid());
        }
    }
    let mut all = spec.clone();
    all.rating = Rating::All;
    all.sort = Sort::Score;
    all.direction = Direction::Desc;
    // 先核验全部记录，再过滤分级，避免被隐藏记录的契约错误伪装成正常空结果。
    let mut posts = parse_posts(raw.into_iter().map(|p| p.post).collect(), &all)?;
    posts.retain(|item| spec.rating.allows(item.post.content_rating));
    Ok(ProviderPage {
        posts,
        connection: ConnectionPath::Api,
        fallback_reason: None,
        has_next: Some(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::query::{CalendarDate, epoch_day};
    use crate::core::{ConnectionPreference, Site};
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    fn spec(discovery: Discovery) -> SearchSpec {
        let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 40);
        spec.discovery = discovery;
        spec
    }
    fn date() -> CalendarDate {
        CalendarDate {
            year: 2026,
            month: 10,
            day: 10,
        }
    }
    fn recent() -> SearchSpec {
        spec(Discovery::Recent { hours: 24 })
    }
    fn sample() -> serde_json::Value {
        serde_json::from_slice(include_bytes!("../../fixtures/yandere-popular-recent.json"))
            .unwrap()
    }
    fn code(body: &serde_json::Value, spec: &SearchSpec) -> &'static str {
        parse(&serde_json::to_vec(body).unwrap(), spec)
            .err()
            .unwrap()
            .code
    }

    #[test]
    fn routes_only_encode_verified_period_without_ignored_filter_or_paging_parameters() {
        assert_eq!(
            url(&recent()).unwrap().as_str(),
            "https://yande.re/post/popular_recent.json?period=1d"
        );
        for (period, path) in [
            (CalendarPeriod::Day, "day"),
            (CalendarPeriod::Week, "week"),
            (CalendarPeriod::Month, "month"),
        ] {
            let request = spec(Discovery::Calendar {
                period,
                date: date(),
            });
            assert_eq!(
                url(&request).unwrap().as_str(),
                format!("https://yande.re/post/popular_by_{path}.json?year=2026&month=10&day=10")
            );
        }
        let baseline = recent();
        for invalid in [
            SearchSpec {
                page: 2,
                ..baseline.clone()
            },
            SearchSpec {
                limit: 24,
                ..baseline.clone()
            },
            SearchSpec {
                site: Site::Konachan,
                ..baseline.clone()
            },
            SearchSpec {
                tags: vec!["tattoo".into()],
                ..baseline.clone()
            },
            SearchSpec {
                excluded_tags: vec!["tattoo".into()],
                ..baseline.clone()
            },
            SearchSpec {
                width: Some(crate::core::query::Range {
                    min: Some(1),
                    max: None,
                }),
                ..baseline.clone()
            },
            SearchSpec {
                sort: Sort::Score,
                ..baseline.clone()
            },
            SearchSpec {
                direction: Direction::Asc,
                ..baseline.clone()
            },
        ] {
            assert!(url(&invalid).is_err());
        }
        assert!(super::super::list_url(&recent()).is_err());
    }

    #[test]
    fn all_four_deployment_samples_are_bounded_sorted_and_end_after_one_batch() {
        for (discovery, body, expected) in [
            (
                Discovery::Recent { hours: 24 },
                include_bytes!("../../fixtures/yandere-popular-recent.json").as_slice(),
                40,
            ),
            (
                Discovery::Calendar {
                    period: CalendarPeriod::Day,
                    date: date(),
                },
                include_bytes!("../../fixtures/yandere-popular-day.json").as_slice(),
                38,
            ),
            (
                Discovery::Calendar {
                    period: CalendarPeriod::Week,
                    date: date(),
                },
                include_bytes!("../../fixtures/yandere-popular-week.json").as_slice(),
                40,
            ),
            (
                Discovery::Calendar {
                    period: CalendarPeriod::Month,
                    date: date(),
                },
                include_bytes!("../../fixtures/yandere-popular-month.json").as_slice(),
                40,
            ),
        ] {
            let page = parse(body, &spec(discovery)).unwrap();
            assert_eq!(page.posts.len(), expected);
            assert_eq!(page.connection, ConnectionPath::Api);
            assert_eq!(page.has_next, Some(false));
            assert!(page.fallback_reason.is_none());
        }
    }

    #[test]
    fn rating_is_applied_locally_including_unknown_without_refilling_the_top_batch() {
        let mut body = sample();
        body[0]["rating"] = serde_json::json!("unknown");
        let bytes = serde_json::to_vec(&body).unwrap();
        assert_eq!(parse(&bytes, &recent()).unwrap().posts.len(), 40);
        for rating in [Rating::Safe, Rating::Questionable, Rating::Explicit] {
            let request = SearchSpec { rating, ..recent() };
            let page = parse(&bytes, &request).unwrap();
            assert!(
                page.posts
                    .iter()
                    .all(|p| rating.allows(p.post.content_rating))
            );
            assert_eq!(
                page.posts.len(),
                body.as_array()
                    .unwrap()
                    .iter()
                    .filter(|p| p["rating"].as_str()
                        == rating.tag().map(|s| match s {
                            "rating:safe" => "s",
                            "rating:questionable" => "q",
                            _ => "e",
                        }))
                    .count()
            );
            assert_eq!(page.has_next, Some(false));
        }
        for post in body.as_array_mut().unwrap() {
            post["rating"] = serde_json::json!("unknown");
        }
        let page = parse(
            &serde_json::to_vec(&body).unwrap(),
            &SearchSpec {
                rating: Rating::Safe,
                ..recent()
            },
        )
        .unwrap();
        assert!(page.posts.is_empty());
        assert_eq!(page.has_next, Some(false));
    }

    #[test]
    fn empty_is_valid_but_wrong_shape_missing_fields_hidden_bad_records_and_overflow_are_errors() {
        let empty = parse(b"[]", &recent()).unwrap();
        assert!(empty.posts.is_empty());
        assert_eq!(empty.has_next, Some(false));
        for body in [
            b"{}".as_slice(),
            b"<html>Just a moment</html>",
            b"{\"success\":false}",
        ] {
            assert_eq!(
                parse(body, &recent()).err().unwrap().code,
                "popular_contract"
            );
        }
        let mut body = sample();
        body[0].as_object_mut().unwrap().remove("created_at");
        assert_eq!(code(&body, &recent()), "popular_contract");
        let mut body = sample();
        let extra = body[39].clone();
        body.as_array_mut().unwrap().push(extra);
        assert_eq!(code(&body, &recent()), "popular_contract");
        let mut body = sample();
        body[1]["score"] = serde_json::json!(9999);
        assert_eq!(
            code(
                &body,
                &SearchSpec {
                    rating: Rating::Safe,
                    ..recent()
                }
            ),
            "popular_contract"
        );
        let mut body = sample();
        body[0]["width"] = serde_json::json!(0);
        assert_eq!(
            code(
                &body,
                &SearchSpec {
                    rating: Rating::Safe,
                    ..recent()
                }
            ),
            "contract"
        );
        assert_eq!(
            parse(&vec![b' '; MAX_METADATA_BYTES + 1], &recent())
                .err()
                .unwrap()
                .code,
            "popular_contract"
        );
    }

    #[test]
    fn calendar_timezone_leap_month_week_and_exclusive_end_are_enforced() {
        assert_eq!(
            epoch_day(CalendarDate {
                year: 1970,
                month: 1,
                day: 1
            }),
            0
        );
        assert_eq!(
            epoch_day(CalendarDate {
                year: 2000,
                month: 3,
                day: 1
            }) - epoch_day(CalendarDate {
                year: 2000,
                month: 2,
                day: 1
            }),
            29
        );
        assert_eq!(
            calendar_bounds(CalendarPeriod::Day, date()),
            (1791558000, 1791644400)
        );
        let week = calendar_bounds(CalendarPeriod::Week, date());
        assert_eq!(
            week,
            calendar_bounds(CalendarPeriod::Week, CalendarDate { day: 11, ..date() })
        );
        assert_eq!(week.1 - week.0, 7 * 86400);
        let month = calendar_bounds(
            CalendarPeriod::Month,
            CalendarDate {
                year: 2024,
                month: 2,
                day: 29,
            },
        );
        assert_eq!(month.1 - month.0, 29 * 86400);
        let last = calendar_bounds(
            CalendarPeriod::Month,
            CalendarDate {
                year: 9999,
                month: 12,
                day: 31,
            },
        );
        assert_eq!(last.1 - last.0, 31 * 86400);
        let request = spec(Discovery::Calendar {
            period: CalendarPeriod::Day,
            date: date(),
        });
        let (start, end) = calendar_bounds(CalendarPeriod::Day, date());
        for timestamp in [start, start + 1, end - 1] {
            let mut post = sample()[0].clone();
            post["created_at"] = serde_json::json!(timestamp);
            assert!(parse(&serde_json::to_vec(&vec![post]).unwrap(), &request).is_ok());
        }
        for timestamp in [start - 1, end] {
            let mut post = sample()[0].clone();
            post["created_at"] = serde_json::json!(timestamp);
            assert_eq!(
                code(&serde_json::json!([post]), &request),
                "popular_contract"
            );
        }
    }

    #[test]
    fn offline_and_webpage_do_not_fake_popular_or_use_regular_search_fallback() {
        crate::runtime::block_on(async {
            let parsers = Arc::new(Semaphore::new(1));
            for path in [ConnectionPath::Offline, ConnectionPath::Webpage] {
                let error =
                    super::super::parse_body(b"[]".to_vec(), recent(), path, parsers.clone())
                        .await
                        .err()
                        .unwrap();
                assert_eq!(error.code, "discovery_unavailable");
            }
            let client = reqwest::Client::builder()
                .no_proxy()
                .proxy(reqwest::Proxy::all("http://127.0.0.1:0").unwrap())
                .timeout(std::time::Duration::from_millis(20))
                .build()
                .unwrap();
            let error = super::super::fetch_list(
                &client,
                &recent(),
                ConnectionPreference::Webpage,
                parsers,
            )
            .await
            .err()
            .unwrap();
            assert_eq!(error.code, "network");
        });
    }

    #[test]
    #[ignore = "显式有界匿名源站复验，不在离线或CI测试中请求网络"]
    fn live_read_popular_through_rust_provider() {
        crate::runtime::block_on(async {
            let client = super::super::client().unwrap();
            for discovery in [
                Discovery::Recent { hours: 24 },
                Discovery::Calendar {
                    period: CalendarPeriod::Day,
                    date: date(),
                },
                Discovery::Calendar {
                    period: CalendarPeriod::Week,
                    date: date(),
                },
                Discovery::Calendar {
                    period: CalendarPeriod::Month,
                    date: date(),
                },
            ] {
                let request = spec(discovery);
                let page = super::super::fetch_list(
                    &client,
                    &request,
                    ConnectionPreference::Auto,
                    Arc::new(Semaphore::new(1)),
                )
                .await
                .unwrap();
                assert!(!page.posts.is_empty());
                assert!(page.posts.len() <= 40);
                assert_eq!(page.has_next, Some(false));
                println!(
                    "POPULAR_LIVE {:?} count={} connection={:?} has_next={:?}",
                    discovery,
                    page.posts.len(),
                    page.connection,
                    page.has_next
                );
            }
        });
    }
}
