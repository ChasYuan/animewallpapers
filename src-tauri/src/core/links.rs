use reqwest::Url;

// 来源只是远端声明；不解析 DNS、不预取，也不允许本地或自定义协议。
pub fn external_url(raw: &str) -> Option<String> {
    if raw.len() > 2048 || raw.trim() != raw || raw.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let host = url.domain()?;
    if !host.contains('.')
        || host.ends_with('.')
        || [
            ".local",
            ".localhost",
            ".internal",
            ".test",
            ".invalid",
            ".example",
            ".home",
            ".lan",
        ]
        .iter()
        .any(|suffix| host.ends_with(suffix))
        || host.split('.').any(|label| {
            label.is_empty()
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return None;
    }
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_links_allow_only_bounded_web_addresses() {
        for raw in [
            "https://www.pixiv.net/artworks/123",
            "http://artist.net/work?q=1#image",
            "https://例子.cn/图",
        ] {
            assert!(external_url(raw).is_some(), "{raw}");
        }
        for raw in [
            "",
            "javascript:alert(1)",
            "file:///tmp/a",
            "https://localhost/a",
            "https://127.0.0.1/a",
            "https://[::1]/a",
            "https://2130706433/a",
            "https://host.local/a",
            "https://artist.net:8443/a",
            "https://name:secret@artist.net/a",
            "https://artist.net/a\n",
            " https://artist.net/a",
            "https://artist.net./a",
            "https://-bad.net/a",
        ] {
            assert!(external_url(raw).is_none(), "{raw}");
        }
        assert!(external_url(&format!("https://artist.net/{}", "x".repeat(2048))).is_none());
    }
}
