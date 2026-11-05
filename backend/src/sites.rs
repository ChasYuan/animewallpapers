//! 已验证能力目录与查询策略：无HTTP／数据库依赖；未接入站点保持关闭。
use crate::core::{
    AppError, SearchSpec, Site,
    query::{Direction, Discovery, Sort},
};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCapabilities {
    pub site: Site,
    pub browsing: bool,
    pub api: bool,
    pub webpage: bool,
    pub tags: bool,
    pub uploader: bool,
    pub account_read: bool,
    pub account_write: bool,
    pub query: QueryCapabilities,
    pub images: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryCapabilities {
    pub max_tags: usize,
    pub geometry: bool,
    pub score: bool,
    pub dates: bool,
    pub ranking: bool,
    pub random: bool,
    pub ascending: bool,
    pub ratio_ascending: bool,
}
pub fn capabilities(site: Site) -> SiteCapabilities {
    let verified = site == Site::Yandere;
    let native = cfg!(target_os = "linux") && site == Site::Konachan;
    SiteCapabilities {
        site,
        browsing: verified || native,
        api: verified,
        webpage: native,
        tags: verified || native,
        uploader: verified || native,
        account_read: verified || native,
        account_write: verified || native,
        images: verified || native,
        query: QueryCapabilities {
            max_tags: if verified || native { 2 } else { 0 },
            geometry: verified || native,
            score: verified || native,
            dates: verified || native,
            ranking: verified || native,
            random: verified || native,
            ascending: verified || native,
            ratio_ascending: false,
        },
    }
}
pub fn require_browsing(site: Site) -> Result<(), AppError> {
    if capabilities(site).browsing {
        Ok(())
    } else {
        Err(AppError::new("query_unverified", "此站点尚未开放浏览"))
    }
}
pub fn require_account(site: Site) -> Result<(), AppError> {
    if capabilities(site).account_read {
        Ok(())
    } else {
        Err(AppError::new("auth_unverified", "此站账号读取尚未验证"))
    }
}
pub fn require_write(site: Site) -> Result<(), AppError> {
    require_account(site)?;
    if capabilities(site).account_write {
        Ok(())
    } else {
        Err(AppError::new("vote_unverified", "此站点评分写回尚未开放"))
    }
}

// 持久查询也使用同一策略；保留旧版最简Konachan查询的本地可读性，不赋予网络能力。
pub fn validate_query(spec: &SearchSpec) -> Result<(), AppError> {
    spec.validate()?;
    let capabilities = capabilities(spec.site);
    let query = &capabilities.query;
    if spec.site == Site::Konachan && spec.sort == Sort::Random && spec.page != 1 {
        return Err(AppError::new(
            "invalid_input",
            "随机搜索仅返回一批，请使用换一批",
        ));
    }
    if spec.uploader.is_some() && !capabilities.uploader {
        return Err(AppError::new("invalid_input", "此站点尚未开放投稿者查询"));
    }
    if spec.is_popular() {
        if spec.site == Site::Yandere
            && query.ranking
            && spec.limit == 40
            && spec.tags.is_empty()
            && spec.excluded_tags.is_empty()
            && spec.width.is_none()
            && spec.height.is_none()
            && spec.aspect_ratio.is_none()
            && spec.aggregate_score.is_none()
            && spec.date_range.is_none()
        {
            return Ok(());
        }
        return Err(AppError::new(
            "query_unverified",
            "热门仅支持 yande.re 的单批最多40张与本地分级过滤，不支持标签或其他筛选",
        ));
    }
    if spec.sort == Sort::Ratio && spec.direction == Direction::Asc && !query.ratio_ascending {
        return Err(AppError::new(
            "query_unverified",
            "宽高比升序尚未通过源站精确顺序核验，暂不可执行",
        ));
    }
    if ((!spec.tags.is_empty() || !spec.excluded_tags.is_empty())
        && (spec.tags.len() + spec.excluded_tags.len() > query.max_tags))
        || ((spec.width.is_some() || spec.height.is_some()) && !query.geometry)
        || (spec.aspect_ratio.is_some() && !query.geometry)
        || (spec.aggregate_score.is_some() && !query.score)
        || (spec.date_range.is_some() && !query.dates)
        || !match spec.sort {
            Sort::Latest => true,
            Sort::Score => query.score,
            Sort::Area | Sort::Ratio => query.geometry,
            Sort::Random => query.random,
        }
        || (spec.direction == Direction::Asc && !query.ascending)
        || !(spec.discovery == (Discovery::Latest {})
            || (query.ranking && spec.is_period_ranking()))
    {
        return Err(AppError::new(
            "query_unverified",
            "所选查询条件的源站契约尚未验证，暂不可执行",
        ));
    }
    Ok(())
}

pub fn api_only(spec: &SearchSpec) -> bool {
    spec.site == Site::Yandere
        && (spec.uploader.is_some()
            || spec.is_period_ranking()
            || spec.date_range.is_some()
            || spec.sort == Sort::Random)
}
