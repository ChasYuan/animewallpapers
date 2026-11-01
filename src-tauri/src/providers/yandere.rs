//! yande.re已验证查询与CDN契约；其他站点不得借用其域名或路由。
use crate::core::{AppError, SearchSpec, Site};
use reqwest::Url;
pub fn list_url(spec: &SearchSpec) -> Result<Url, AppError> {
    crate::sites::validate_query(spec)?;
    if spec.is_popular() {
        return Err(AppError::new("query_unverified", "热门使用独立读取接口"));
    }
    let mut url = Url::parse(&format!("{}/post.json", spec.site.origin())).expect("固定源站 URL");
    url.query_pairs_mut()
        .append_pair("page", &spec.page.to_string())
        .append_pair("limit", &spec.limit.to_string());
    let spec = spec.normalized()?;
    let period_range = match spec.discovery {
        crate::core::query::Discovery::RankedPeriod { period, date } => {
            Some(crate::core::query::calendar_date_range(period, date))
        }
        _ => None,
    };
    let mut tags = spec.tags;
    if let Some(name) = spec.uploader {
        tags.push(format!("user:{name}"));
    }
    if let Some(range) = &spec.date_range {
        use crate::core::query::{civil_date, epoch_day};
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
    if let Some(range) = period_range {
        tags.push(format!("date:{range}"));
    }
    tags.extend(spec.excluded_tags.iter().map(|tag| format!("-{tag}")));
    if let Some(tag) = spec.rating.tag() {
        tags.push(tag.to_owned());
    }
    if let Some(range) = spec.aggregate_score {
        let value = match (range.min, range.max) {
            (Some(min), Some(max)) if min == max => min.to_string(),
            (min, max) => format!(
                "{}..{}",
                min.map(|v| v.to_string()).unwrap_or_default(),
                max.map(|v| v.to_string()).unwrap_or_default()
            ),
        };
        tags.push(format!("score:{value}"));
    }
    if let Some(range) = &spec.aspect_ratio {
        let value = match (range.min, range.max) {
            (Some(min), Some(max)) if min == max => min.to_string(),
            (min, max) => format!(
                "{}..{}",
                min.map(|v| v.to_string()).unwrap_or_default(),
                max.map(|v| v.to_string()).unwrap_or_default()
            ),
        };
        tags.push(format!("ratio:{value}"));
    }
    if spec.aspect_ratio.is_some()
        || spec.width.is_some()
        || spec.height.is_some()
        || matches!(
            spec.sort,
            crate::core::query::Sort::Area | crate::core::query::Sort::Ratio
        )
    {
        // 未指定的轴仍限定正尺寸；与几何排序共用一组条件，避免重复范围词。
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
    if spec.sort == crate::core::query::Sort::Random
        || spec.discovery == (crate::core::query::Discovery::Random {})
    {
        tags.push("order:random".into());
    } else if spec.sort == crate::core::query::Sort::Score {
        tags.push(
            if spec.direction == crate::core::query::Direction::Asc {
                "order:score_asc"
            } else {
                "order:score"
            }
            .into(),
        );
    } else if matches!(
        spec.sort,
        crate::core::query::Sort::Area | crate::core::query::Sort::Ratio
    ) {
        // 部署中存在 null／负尺寸与Flash占位图；几何排序采用明确的有效尺寸范围。
        tags.push(
            match (spec.sort, spec.direction) {
                (crate::core::query::Sort::Ratio, _) => "order:landscape",
                (_, crate::core::query::Direction::Asc) => "order:mpixels_asc",
                (_, crate::core::query::Direction::Desc) => "order:mpixels",
            }
            .into(),
        );
    } else if spec.direction == crate::core::query::Direction::Asc {
        tags.push("order:id".into());
    }
    if !tags.is_empty() {
        url.query_pairs_mut().append_pair("tags", &tags.join(" "));
    }
    Ok(url)
}

pub fn validate_preview(site: Site, raw: &str) -> Result<Url, AppError> {
    let url = Url::parse(raw).map_err(|_| AppError::contract())?;
    let host_ok = match site {
        Site::Yandere => url.host_str() == Some("assets.yande.re"),
        // Konachan CDN 契约尚未通过，不开放未经验证的图片域名。
        Site::Konachan => false,
    };
    if !host_ok
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::new(
            "resource_denied",
            "预览地址不在已验证的资源范围内",
        ));
    }
    let path = url.path();
    if !path.starts_with("/data/preview/")
        || !path.ends_with(".jpg")
        || path.contains('%')
        || path.contains("..")
    {
        return Err(AppError::new(
            "resource_denied",
            "预览路径不在已验证的资源范围内",
        ));
    }
    Ok(url)
}
