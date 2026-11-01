//! 有限站点分发；未实现站点在网络／资源签发前拒绝。
use crate::core::{AppError, SearchSpec, Site};
use reqwest::Url;
pub fn list_url(spec: &SearchSpec) -> Result<Url, AppError> {
    crate::sites::require_browsing(spec.site)?;
    match spec.site {
        Site::Yandere => super::yandere::list_url(spec),
        Site::Konachan => super::konachan::list_url(spec),
    }
}
pub fn validate_preview(site: Site, raw: &str) -> Result<Url, AppError> {
    match site {
        Site::Yandere => super::yandere::validate_preview(site, raw),
        Site::Konachan if crate::sites::capabilities(site).images => {
            super::konachan::validate_preview(raw)
        }
        Site::Konachan => Err(AppError::new(
            "resource_denied",
            "此平台尚未开放Konachan图片资源",
        )),
    }
}
// 缓存重建只接受目录中已开放站点的合法预览键，不能反向赋予网络或账号许可。
pub(crate) fn valid_cached_preview(raw: &str) -> bool {
    Site::ALL
        .into_iter()
        .any(|site| crate::sites::capabilities(site).images && validate_preview(site, raw).is_ok())
}
