use super::tag_types::TagTypes;
use super::{MAX_METADATA_BYTES, ParsedPost, bounded_body, parse_list};
use crate::core::{AppError, SearchSpec, Site};
use dom_query::Document;
use reqwest::{Client, Url};
use serde_json::Value;
use std::collections::HashSet;

pub fn verified(site: Site) -> bool {
    crate::sites::capabilities(site).webpage
}

pub fn list_url(spec: &SearchSpec) -> Result<Url, AppError> {
    if crate::sites::api_only(spec) {
        return Err(AppError::new(
            "webpage_unverified",
            "当前查询请使用自动或API连接",
        ));
    }
    let mut url = super::list_url(spec)?;
    url.set_path("/post");
    Ok(url)
}

pub async fn list_body(client: &Client, spec: &SearchSpec) -> Result<Vec<u8>, AppError> {
    if !verified(spec.site) {
        return Err(AppError::new(
            "webpage_unverified",
            "该站网页读取契约尚未验证，暂不可启用",
        ));
    }
    #[cfg(target_os = "linux")]
    if spec.site == Site::Konachan {
        return super::konachan::native::read(spec).await;
    }
    body_for_url(client, list_url(spec)?).await
}

pub(super) async fn body_for_url(client: &Client, url: Url) -> Result<Vec<u8>, AppError> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| AppError::network())?;
    super::check_challenge(response.headers())?;
    super::check_http_status(response.status())?;
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if !mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("text/html")
    {
        return Err(AppError::new(
            "unexpected_response",
            "网页读取未返回 HTML 内容",
        ));
    }
    bounded_body(response, MAX_METADATA_BYTES).await
}

pub struct WebpageList {
    pub posts: Vec<ParsedPost>,
    pub has_next: Option<bool>,
}

pub fn parse_list_html(body: &[u8], spec: &SearchSpec) -> Result<WebpageList, AppError> {
    crate::sites::validate_query(spec)?;
    if !verified(spec.site) {
        return Err(AppError::new(
            "webpage_unverified",
            "该站网页读取契约尚未验证，暂不可启用",
        ));
    }
    if body.len() > MAX_METADATA_BYTES {
        return Err(AppError::new("response_too_large", "网页超过解析上限"));
    }
    let html = std::str::from_utf8(body).map_err(|_| AppError::contract())?;
    let document = Document::from(html);
    let title = document.select("title").text().to_ascii_lowercase();
    if title.contains("just a moment")
        || document
            .select("#challenge-form, #cf-challenge-running")
            .exists()
    {
        return Err(AppError::new(
            "challenge",
            "网页包含访问挑战，无法作为图片列表读取",
        ));
    }
    let list = document.select("#post-list #post-list-posts");
    if list.length() != 1 {
        let content = document.select("#post-list > .content");
        let empty_marker = content
            .select("div > p")
            .iter()
            .filter(|node| node.text().trim() == "Nobody here but us chickens!")
            .count();
        // 正常空页面带公共登录弹窗；只接受已实测的空结果结构，不能凭缺列表判空。
        if list.length() == 0
            && document.select("#post-list").length() == 1
            && content.length() == 1
            && empty_marker == 1
            && content.select("#paginator").length() == 1
            && !content.select("li[id^=p], a.next_page").exists()
            && !document
                .select("script:not([src])")
                .iter()
                .any(|node| node.text().contains("Post.register("))
        {
            return Ok(WebpageList {
                posts: Vec::new(),
                has_next: Some(false),
            });
        }
        if document
            .select("form:not(#login-popup) input[type=password]")
            .exists()
        {
            return Err(AppError::new(
                "login_required",
                "返回了登录页面，不能视为空列表",
            ));
        }
        return Err(AppError::new(
            "html_layout_changed",
            "网页列表结构缺失或变化，已停止解析",
        ));
    }
    let mut ids = Vec::new();
    for item in list.select("li").iter() {
        let id = item
            .attr("id")
            .and_then(|id| id.strip_prefix('p').and_then(|v| v.parse::<u64>().ok()))
            .ok_or_else(AppError::contract)?;
        if id == 0 || ids.contains(&id) || ids.len() >= spec.limit as usize {
            return Err(AppError::contract());
        }
        ids.push(id);
    }
    let wanted: HashSet<u64> = ids.iter().copied().collect();
    let mut raw = Vec::new();
    let mut seen = HashSet::new();
    let mut tag_types = None;
    // 只解码独立注册语句中的 JSON 参数，不解释 JavaScript 表达式或执行脚本。
    for script in document.select("script:not([src])").iter() {
        for line in script.text().lines() {
            if let Some(argument) = line.trim().strip_prefix("Post.register_tags(") {
                if tag_types.is_some() {
                    return Err(AppError::contract());
                }
                let mut stream =
                    serde_json::Deserializer::from_str(argument).into_iter::<TagTypes>();
                let types = stream
                    .next()
                    .ok_or_else(AppError::contract)?
                    .map_err(|_| AppError::contract())?;
                if !matches!(argument[stream.byte_offset()..].trim(), ")" | ");") {
                    return Err(AppError::contract());
                }
                tag_types = Some(types.0);
                continue;
            }
            let Some(argument) = line.trim().strip_prefix("Post.register(") else {
                continue;
            };
            let mut stream = serde_json::Deserializer::from_str(argument).into_iter::<Value>();
            let value = stream
                .next()
                .ok_or_else(AppError::contract)?
                .map_err(|_| AppError::contract())?;
            if !matches!(argument[stream.byte_offset()..].trim(), ")" | ");") {
                return Err(AppError::contract());
            }
            let id = value
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(AppError::contract)?;
            if wanted.contains(&id) {
                if !seen.insert(id) {
                    return Err(AppError::contract());
                }
                raw.push(value);
            }
        }
    }
    if seen.len() != ids.len() {
        return Err(AppError::new(
            "html_data_missing",
            "网页图片元数据不完整，不能返回部分列表",
        ));
    }
    raw.sort_by_key(|post| {
        ids.iter()
            .position(|id| Some(*id) == post.get("id").and_then(Value::as_u64))
    });
    let mut posts = parse_list(
        &serde_json::to_vec(&raw).map_err(|_| AppError::contract())?,
        spec,
    )?;
    if let Some(types) = tag_types {
        for item in &mut posts {
            item.post.tag_types = item
                .post
                .tags
                .iter()
                .filter_map(|tag| types.get(tag).map(|kind| (tag.clone(), kind.clone())))
                .collect();
        }
    }
    super::validate_order(&posts, spec)?;
    let next = document.select(".pagination a.next_page[rel=next]");
    if next.length() > 1 {
        return Err(AppError::contract());
    }
    if next.exists() {
        let href = next.attr("href").ok_or_else(AppError::contract)?;
        let next_url = list_url(spec)?
            .join(&href)
            .map_err(|_| AppError::contract())?;
        let mut next_spec = spec.clone();
        next_spec.page += 1;
        let expected = list_url(&next_spec)?;
        let mut actual_params: Vec<_> = next_url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        // 正常 All 页面可能保留空 tags 参数，与未指定 tags 等价。
        actual_params
            .retain(|(k, v)| !(k == "tags" && v.is_empty() && spec.rating.tag().is_none()));
        let mut expected_params: Vec<_> = expected
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        actual_params.sort();
        expected_params.sort();
        if next_url.origin() != expected.origin()
            || next_url.path() != "/post"
            || next_url.fragment().is_some()
            || !next_url.username().is_empty()
            || next_url.password().is_some()
            || actual_params != expected_params
        {
            return Err(AppError::new(
                "html_pagination_changed",
                "网页下一页链接与当前查询不一致",
            ));
        }
    }
    Ok(WebpageList {
        posts,
        // 没有分页容器时无法确认结束，避免把结构变化误判成最后一页。
        has_next: document
            .select(".pagination")
            .exists()
            .then(|| next.exists()),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    #[test]
    fn real_tag_types_keep_artist_separate_from_uploader() {
        let spec = crate::core::SearchSpec::new(Site::Yandere, crate::core::Rating::Safe, 1, 1);
        let page = parse_list_html(
            include_bytes!("../../fixtures/yandere-tag-types.html"),
            &spec,
        )
        .unwrap();
        let post = &page.posts[0].post;
        assert_eq!(post.post_id, 1262252);
        assert_eq!(post.uploader, "moonian");
        assert_eq!(
            post.tag_types.get("tatekawa_mako").map(String::as_str),
            Some("artist")
        );
        assert_eq!(
            post.tag_types.get("palette_qualia").map(String::as_str),
            Some("circle")
        );
        assert_eq!(post.tag_types.len(), post.tags.len());
        assert!(!post.tag_types.contains_key(&post.uploader));
    }
    #[test]
    fn tag_types_are_optional_and_only_apply_to_current_post_tags() {
        let spec = crate::core::SearchSpec::new(Site::Yandere, crate::core::Rating::All, 1, 1);
        let html = include_str!("../../fixtures/yandere-variants.html");
        assert!(
            parse_list_html(html.as_bytes(), &spec).unwrap().posts[0]
                .post
                .tag_types
                .is_empty()
        );
        let html = html.replace("</script>", "Post.register_tags({\"tattoo\":\"general\",\"charunetra\":\"artist\",\"unrelated\":\"artist\"});\n</script>");
        let post = &parse_list_html(html.as_bytes(), &spec).unwrap().posts[0].post;
        assert_eq!(post.tag_types.len(), 1);
        assert_eq!(
            post.tag_types.get("tattoo").map(String::as_str),
            Some("general")
        );
    }
    #[test]
    fn malformed_type_maps_are_contract_errors_not_unknown_or_empty() {
        let spec = crate::core::SearchSpec::new(Site::Yandere, crate::core::Rating::All, 1, 1);
        let base = include_str!("../../fixtures/yandere-variants.html");
        for statement in [
            "Post.register_tags({\"tattoo\":1});",
            "Post.register_tags({\"tattoo\":null});",
            "Post.register_tags({\"tattoo\":\"general\",\"tattoo\":\"artist\"});",
            "Post.register_tags({\"tattoo\":\"\"});",
            "Post.register_tags({\"bad name\":\"general\"});",
            "Post.register_tags({\"tattoo\":\"general\"});alert(1);",
            "Post.register_tags(buildTypes());",
            "Post.register_tags({});\nPost.register_tags({});",
        ] {
            let html = base.replace("</script>", &format!("{statement}\n</script>"));
            assert!(
                parse_list_html(html.as_bytes(), &spec).is_err(),
                "{statement}"
            );
        }
        let oversized = (0..4097)
            .map(|i| (format!("tag_{i}"), "general"))
            .collect::<BTreeMap<_, _>>();
        let html = base.replace(
            "</script>",
            &format!(
                "Post.register_tags({});\n</script>",
                serde_json::to_string(&oversized).unwrap()
            ),
        );
        assert!(parse_list_html(html.as_bytes(), &spec).is_err());
    }
    use super::*;
    use crate::core::Rating;
    fn spec() -> SearchSpec {
        SearchSpec::new(Site::Yandere, Rating::Safe, 1, 3)
    }
    #[test]
    fn sanitized_real_html_preserves_identity_rating_and_next_page() {
        let result =
            parse_list_html(include_bytes!("../../fixtures/yandere-list.html"), &spec()).unwrap();
        assert_eq!(result.posts.len(), 3);
        assert_eq!(result.has_next, Some(true));
        assert_eq!(result.posts[0].post.post_id, 1270237);
    }
    #[test]
    fn challenge_login_and_changed_layout_are_not_empty_lists() {
        for (html, code) in [
            ("<title>Just a moment...</title>", "challenge"),
            ("<form><input type=password></form>", "login_required"),
            ("<ul id=new-list></ul>", "html_layout_changed"),
        ] {
            assert_eq!(
                parse_list_html(html.as_bytes(), &spec())
                    .err()
                    .unwrap()
                    .code,
                code
            );
        }
        let result = parse_list_html(
            b"<div id=post-list><ul id=post-list-posts></ul></div>",
            &spec(),
        )
        .unwrap();
        assert!(result.posts.is_empty());
        assert_eq!(result.has_next, None);
    }

    #[test]
    fn verified_empty_structure_is_not_the_public_login_popup() {
        let html = include_str!("../../fixtures/yandere-search-empty.html");
        let page = parse_list_html(html.as_bytes(), &spec()).unwrap();
        assert!(page.posts.is_empty());
        assert_eq!(page.has_next, Some(false));
        assert_eq!(
            parse_list_html(
                html.replace("Nobody here but us chickens!", "Changed response")
                    .as_bytes(),
                &spec()
            )
            .err()
            .unwrap()
            .code,
            "html_layout_changed"
        );
        for changed in [
            html.replace("Nobody here but us chickens!", "Unknown response"),
            html.replace("id=\"paginator\"", "id=\"changed\""),
            html.replace(
                "</body>",
                "<script>Post.register({\"id\":1});</script></body>",
            ),
            html.replace("<body>", "<body><form id=\"challenge-form\"></form>"),
        ] {
            assert!(parse_list_html(changed.as_bytes(), &spec()).is_err());
        }
    }

    #[test]
    fn tagged_pagination_cannot_drop_or_replace_exclusions() {
        let mut spec = spec();
        spec.tags = vec!["tattoo".into()];
        spec.excluded_tags = vec!["genshin_impact".into()];
        // 合成查询链接；原图片元数据来自已有脱敏夹具，不作为新源站样本。
        let html = include_str!("../../fixtures/yandere-list.html").replace(
            "tags=rating%3Asafe",
            "tags=tattoo+-genshin_impact+rating%3Asafe",
        );
        assert_eq!(
            parse_list_html(html.as_bytes(), &spec).unwrap().has_next,
            Some(true)
        );
        for altered in [
            html.replace("-genshin_impact+", ""),
            html.replace("-genshin_impact+", "-scenic+"),
        ] {
            assert_eq!(
                parse_list_html(altered.as_bytes(), &spec)
                    .err()
                    .unwrap()
                    .code,
                "html_pagination_changed"
            );
        }
    }
    #[test]
    fn incomplete_metadata_and_script_expressions_are_rejected() {
        let html = include_str!("../../fixtures/yandere-list.html");
        assert!(
            parse_list_html(
                html.replacen("Post.register(", "Other.register(", 1)
                    .as_bytes(),
                &spec()
            )
            .is_err()
        );
        assert!(
            parse_list_html(
                html.replacen("Post.register({", "Post.register(window.compute({", 1)
                    .as_bytes(),
                &spec()
            )
            .is_err()
        );
    }
    #[test]
    fn next_link_cannot_escape_origin_or_change_query() {
        let html = include_str!("../../fixtures/yandere-list.html");
        for replacement in [
            "https://evil.test/post?limit=3&amp;page=2&amp;tags=rating%3Asafe",
            "/post?limit=3&amp;page=3&amp;tags=rating%3Asafe",
        ] {
            let bad = html.replace(
                "/post?limit=3&amp;page=2&amp;tags=rating%3Asafe",
                replacement,
            );
            assert_eq!(
                parse_list_html(bad.as_bytes(), &spec()).err().unwrap().code,
                "html_pagination_changed"
            );
        }
    }
}
