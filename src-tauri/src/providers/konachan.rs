//! Konachan网页查询与预览地址契约；无API探测或Cookie迁移。
use crate::core::AppError;
use reqwest::Url;
#[cfg(target_os = "linux")]
pub(crate) mod native;
pub(crate) mod preview;

pub(crate) fn list_url(spec: &crate::core::SearchSpec) -> Result<Url, AppError> {
    use crate::core::{
        Site,
        query::{Direction, Discovery, Sort, calendar_date_range, civil_date, epoch_day},
    };
    let spec = spec.clone().normalized()?;
    if spec.site != Site::Konachan
        || spec.tags.len() + spec.excluded_tags.len() > 2
        || spec.sort == Sort::Random
        || (spec.sort == Sort::Ratio && spec.direction == Direction::Asc)
        || !(spec.discovery == (Discovery::Latest {}) || spec.is_period_ranking())
    {
        return Err(AppError::new(
            "query_unverified",
            "Konachan所选网页查询条件尚未验证",
        ));
    }
    let mut url = Url::parse("https://konachan.com/post").expect("固定源站");
    url.query_pairs_mut()
        .append_pair("page", &spec.page.to_string())
        .append_pair("limit", &spec.limit.to_string());
    let mut tags = spec.tags;
    if let Some(name) = spec.uploader {
        tags.push(format!("user:{name}"));
    }
    if let Some(range) = &spec.date_range {
        tags.push(format!(
            "date:{}..{}",
            range
                .min
                .map(|d| civil_date(epoch_day(d)))
                .unwrap_or_default(),
            range
                .max
                .map(|d| civil_date(epoch_day(d)))
                .unwrap_or_default()
        ));
    }
    if let Discovery::RankedPeriod { period, date } = spec.discovery {
        tags.push(format!("date:{}", calendar_date_range(period, date)));
    }
    tags.extend(spec.excluded_tags.into_iter().map(|tag| format!("-{tag}")));
    if let Some(rating) = spec.rating.tag() {
        tags.push(rating.into());
    }
    for (name, value) in [
        ("width", spec.width.as_ref().map(range_text)),
        ("height", spec.height.as_ref().map(range_text)),
        ("ratio", spec.aspect_ratio.as_ref().map(range_text)),
        ("score", spec.aggregate_score.as_ref().map(range_text)),
    ] {
        if let Some(value) = value {
            tags.push(format!("{name}:{value}"));
        }
    }
    if spec.width.is_some()
        || spec.height.is_some()
        || spec.aspect_ratio.is_some()
        || matches!(spec.sort, Sort::Area | Sort::Ratio)
    {
        if spec.width.is_none() {
            tags.push("width:1..".into());
        }
        if spec.height.is_none() {
            tags.push("height:1..".into());
        }
        tags.push("-flash".into());
    }
    let order = match (spec.sort, spec.direction) {
        (Sort::Latest, Direction::Desc) => None,
        (Sort::Latest, Direction::Asc) => Some("id"),
        (Sort::Score, Direction::Desc) => Some("score"),
        (Sort::Score, Direction::Asc) => Some("score_asc"),
        (Sort::Area, Direction::Desc) => Some("mpixels"),
        (Sort::Area, Direction::Asc) => Some("mpixels_asc"),
        (Sort::Ratio, Direction::Desc) => Some("landscape"),
        _ => return Err(AppError::contract()),
    };
    if let Some(order) = order {
        tags.push(format!("order:{order}"));
    }
    if !tags.is_empty() {
        url.query_pairs_mut().append_pair("tags", &tags.join(" "));
    }
    Ok(url)
}

fn range_text<T: std::fmt::Display + PartialEq>(range: &crate::core::query::Range<T>) -> String {
    match (&range.min, &range.max) {
        (Some(min), Some(max)) if min == max => min.to_string(),
        (min, max) => format!(
            "{}..{}",
            min.as_ref().map(ToString::to_string).unwrap_or_default(),
            max.as_ref().map(ToString::to_string).unwrap_or_default()
        ),
    }
}

pub(crate) fn validate_preview(raw: &str) -> Result<Url, AppError> {
    let url = Url::parse(raw).map_err(|_| AppError::contract())?;
    let parts: Vec<_> = url
        .path()
        .strip_prefix("/data/preview/")
        .unwrap_or("")
        .split('/')
        .collect();
    let valid = parts.len() == 3
        && parts[..2]
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
        && parts[2]
            .strip_suffix(".jpg")
            .is_some_and(|p| p.len() == 32 && p.bytes().all(|b| b.is_ascii_hexdigit()));
    if raw.len() > 2048
        || url.scheme() != "https"
        || url.host_str() != Some("konachan.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !valid
    {
        return Err(AppError::new(
            "resource_denied",
            "Konachan预览地址不在已验证范围内",
        ));
    }
    Ok(url)
}

#[cfg(all(test, target_os = "linux"))]
mod webpage_tests;
