use crate::core::{AppError, Post, links::external_url};
use serde::Deserialize;
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkTarget {
    Post,
    Source,
}

pub fn post_link(post: &Post, target: LinkTarget) -> Result<String, AppError> {
    match target {
        LinkTarget::Post if post.post_id > 0 && post.post_id <= 9_007_199_254_740_991 => {
            Ok(format!("{}/post/show/{}", post.site.origin(), post.post_id))
        }
        LinkTarget::Source => post
            .source_url
            .as_deref()
            .and_then(external_url)
            .ok_or_else(|| AppError::new("link_unavailable", "源站未提供可打开的网页来源")),
        _ => Err(AppError::new("link_unavailable", "帖子地址不可用")),
    }
}

pub fn open_browser(url: &str) -> Result<(), AppError> {
    let url =
        external_url(url).ok_or_else(|| AppError::new("resource_denied", "链接地址不可用"))?;
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/open");
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    return Err(AppError::new(
        "platform_unavailable",
        "此平台尚未支持打开网页",
    ));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        // URL 已固定为 http(s) 开头，单独传参；不经 shell、不输出远端地址。
        let failed = || {
            AppError::new(
                "browser_open_failed",
                "未能交给系统浏览器，请检查默认浏览器设置",
            )
        };
        let mut child = command
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| failed())?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(failed())
                    };
                }
                Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(failed());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_use_trusted_identity_and_revalidate_source() {
        let mut post = Post {
            site: crate::core::Site::Yandere,
            post_id: 1270237,
            width: 1,
            height: 1,
            uploader: String::new(),
            content_rating: crate::core::ContentRating::Safe,
            aggregate_score: 0,
            tags: vec![],
            preview_token: String::new(),
            source_url: None,
            tag_types: Default::default(),
            image_variants: vec![],
        };
        assert_eq!(
            post_link(&post, LinkTarget::Post).unwrap(),
            "https://yande.re/post/show/1270237"
        );
        assert!(post_link(&post, LinkTarget::Source).is_err());
        post.source_url = Some("file:///tmp/a".into());
        assert!(post_link(&post, LinkTarget::Source).is_err());
        post.source_url = Some("https://www.pixiv.net/artworks/123".into());
        assert_eq!(
            post_link(&post, LinkTarget::Source).unwrap(),
            post.source_url.as_deref().unwrap()
        );
        post.post_id = 0;
        assert!(post_link(&post, LinkTarget::Post).is_err());
        assert!(serde_json::from_str::<LinkTarget>("\"shell\"").is_err());
        // 拒绝发生在创建子进程之前，测试不会打开浏览器。
        assert!(open_browser("file:///tmp/a").is_err());
        assert!(open_browser("javascript:alert(1)").is_err());
    }
}
