//! Konachan网页查询与预览地址契约；无API探测或Cookie迁移。
use crate::core::AppError;
use reqwest::Url;

pub(crate) mod preview;

// JSON与旧网页查询共用本站SearchSpec编码；不复制Y的查询适配或HTTP传输。
pub(crate) fn api_list_url(spec: &crate::core::SearchSpec) -> Result<Url, AppError> {
    let mut target = list_url(spec)?;
    target.set_path("/post.json");
    Ok(super::typed_api_url(target))
}
pub(crate) fn api_detail_url(key: crate::storage::FavoriteKey) -> Result<Url, AppError> {
    key.validate()?;
    if key.site != crate::core::Site::Konachan {
        return Err(AppError::contract());
    }
    let mut target = Url::parse("https://konachan.com/post.json").expect("固定源站");
    target
        .query_pairs_mut()
        .append_pair("page", "1")
        .append_pair("limit", "1")
        .append_pair("tags", &format!("id:{}", key.post_id));
    Ok(super::typed_api_url(target))
}
pub(crate) fn api_tags_url(prefix: &str) -> Result<Url, AppError> {
    let mut target = super::tags::url(prefix)?;
    target
        .set_host(Some("konachan.com"))
        .map_err(|_| AppError::contract())?;
    Ok(target)
}
pub(crate) fn api_tag_url(name: &str) -> Result<Url, AppError> {
    let mut target = super::tags::exact_url(name)?;
    // 目标部署的字面name也可能返回其他名称；有界取候选后由Rust唯一精确匹配。
    target
        .query_pairs_mut()
        .clear()
        .append_pair("name", name)
        .append_pair("limit", "100")
        .append_pair("order", "count");
    target
        .set_host(Some("konachan.com"))
        .map_err(|_| AppError::contract())?;
    Ok(target)
}

pub(crate) fn list_url(spec: &crate::core::SearchSpec) -> Result<Url, AppError> {
    use crate::core::{
        Site,
        query::{Direction, Discovery, Sort, calendar_date_range, civil_date, epoch_day},
    };
    let spec = spec.clone().normalized()?;
    if spec.site != Site::Konachan
        || spec.tags.len() + spec.excluded_tags.len() > 2
        || (spec.sort == Sort::Random && spec.page != 1)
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
        // 与 yande.re 一致：宽高只设上限时仍固定正下界 1..，排除 null/0 占位尺寸。
        for (name, range) in [("width", &spec.width), ("height", &spec.height)] {
            let value = match range {
                Some(range) if range.min.is_some() && range.min == range.max => {
                    range.min.unwrap().to_string()
                }
                Some(range) => format!(
                    "{}..{}",
                    range.min.unwrap_or(1),
                    range.max.map(|v| v.to_string()).unwrap_or_default()
                ),
                None => "1..".into(),
            };
            tags.push(format!("{name}:{value}"));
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
        (Sort::Random, Direction::Desc) => Some("random"),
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

// 仅接受DOM声明的本站图片路径；不从缩略图推导高清地址，不跟随重定向。
pub(crate) fn validate_image(
    raw: &str,
    post_id: u64,
    kind: crate::core::image::VariantKind,
    format: crate::core::image::FileFormat,
) -> Result<Url, AppError> {
    use crate::core::image::{FileFormat, VariantKind};
    let denied = || AppError::new("resource_denied", "Konachan图片地址与所选版本不符");
    let route = match kind {
        VariantKind::Sample => "sample",
        VariantKind::Jpeg => "jpeg",
        VariantKind::Original => "image",
        VariantKind::Preview => return Err(denied()),
    };
    let url = Url::parse(raw).map_err(|_| denied())?;
    let parts: Vec<_> = url.path().split('/').collect();
    if raw.len() > 4096
        || post_id == 0
        || post_id > 9_007_199_254_740_991
        || url.scheme() != "https"
        || url.host_str() != Some("konachan.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || parts.len() != 4
        || parts[1] != route
        || parts[2].len() != 32
        || !parts[2]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || !parts[3].starts_with(&format!("Konachan.com%20-%20{post_id}%20"))
        || !parts[3].ends_with(&format!(".{}", format.extension()))
        || (kind != VariantKind::Original && format != FileFormat::Jpeg)
        || ["%2f", "%5c", "%00", "%0d", "%0a"]
            .iter()
            .any(|s| parts[3].to_ascii_lowercase().contains(s))
    {
        return Err(denied());
    }
    Ok(url)
}

#[cfg(all(test, target_os = "linux"))]
mod api_tests;
