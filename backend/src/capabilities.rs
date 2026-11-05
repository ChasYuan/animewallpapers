//! 给本地UI的静态能力说明；运行时授权与故障仍由各命令核验。
use crate::{core::Site, sites::SiteCapabilities};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationCapabilities {
    pub version: u8,
    pub sites: Vec<SiteCapabilities>,
    pub platform: crate::platform::PlatformCapabilities,
}
pub fn current() -> ApplicationCapabilities {
    ApplicationCapabilities {
        version: 1,
        sites: Site::ALL
            .into_iter()
            .map(crate::sites::capabilities)
            .collect(),
        platform: crate::platform::capabilities(),
    }
}
