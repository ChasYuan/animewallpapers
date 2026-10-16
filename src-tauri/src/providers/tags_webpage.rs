use super::tags::{Suggestion, literal};
use crate::core::AppError;
use dom_query::Document;

pub const MAX_BYTES: usize = 256 * 1024;
fn contract() -> AppError {
    AppError::new("tag_contract", "网页标签结构或前缀契约变化，不能作为空候选")
}

pub fn parse(body: &[u8], prefix: &str) -> Result<Vec<Suggestion>, AppError> {
    super::tags::url(prefix)?;
    if body.len() > MAX_BYTES {
        return Err(contract());
    }
    let html = std::str::from_utf8(body).map_err(|_| contract())?;
    let document = Document::from(html);
    if document
        .select("title")
        .text()
        .to_ascii_lowercase()
        .contains("just a moment")
        || document
            .select("#challenge-form, #cf-challenge-running")
            .exists()
    {
        return Err(AppError::new("challenge", "网页标签包含访问挑战，无法补全"));
    }
    if document
        .select("form:not(#login-popup) input[type=password]")
        .exists()
    {
        return Err(AppError::new(
            "login_required",
            "返回登录页面，不能作为空标签候选",
        ));
    }
    let table = document.select("#content table.highlightable");
    let headers: Vec<_> = table
        .select("thead th")
        .iter()
        .map(|node| node.text().trim().to_owned())
        .collect();
    if table.length() != 1
        || table.select("tbody").length() != 1
        || headers != ["Posts", "Name", "Type", "Action"]
    {
        return Err(contract());
    }
    let rows = table.select("tbody > tr");
    if rows.length() > 8 {
        return Err(contract());
    }
    let mut result = Vec::new();
    let mut names = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    let mut previous = u64::MAX;
    for row in rows.iter() {
        let cells: Vec<_> = row.select("td").iter().collect();
        if cells.len() != 5 {
            return Err(contract());
        }
        let count = cells[0]
            .text()
            .trim()
            .parse::<u64>()
            .map_err(|_| contract())?;
        let link = cells[1].select("a[href^='/post?']");
        if link.length() != 1 {
            return Err(contract());
        }
        let name = link.text().trim().to_owned();
        literal(&name).map_err(|_| contract())?;
        let url = reqwest::Url::parse("https://yande.re")
            .unwrap()
            .join(&link.attr("href").ok_or_else(contract)?)
            .map_err(|_| contract())?;
        let pairs: Vec<_> = url.query_pairs().collect();
        let kind = cells[2].text().trim().to_owned();
        let edit = cells[3].select("a[href^='/tag/edit/']");
        let id = edit
            .attr("href")
            .and_then(|href| {
                href.strip_prefix("/tag/edit/")
                    .and_then(|id| id.parse::<u64>().ok())
            })
            .ok_or_else(contract)?;
        if !name.starts_with(prefix)
            || count > 1_000_000_000
            || count > previous
            || id == 0
            || id > 9_007_199_254_740_991
            || edit.length() != 1
            || !names.insert(name.clone())
            || !ids.insert(id)
            || pairs.len() != 1
            || pairs[0].0 != "tags"
            || pairs[0].1 != name
            || url.fragment().is_some()
            || kind.is_empty()
            || kind.len() > 32
            || !kind.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
            || cells[1].attr("class").as_deref() != Some(format!("tag-type-{kind}").as_str())
        {
            return Err(contract());
        }
        previous = count;
        result.push(Suggestion {
            name,
            post_count: Some(count),
            tag_type: match kind.as_str() {
                "general" => Some(0),
                "artist" => Some(1),
                "copyright" => Some(3),
                "character" => Some(4),
                _ => None,
            },
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_webpage_prefix_unicode_and_empty_contracts() {
        let rows = parse(
            include_bytes!("../../fixtures/yandere-tag-page.html"),
            "tat",
        )
        .unwrap();
        let unknown = include_str!("../../fixtures/yandere-tag-page.html")
            .replace("tag-type-general", "tag-type-circle")
            .replace("<td>general</td>", "<td>circle</td>");
        assert_eq!(parse(unknown.as_bytes(), "tat").unwrap()[0].tag_type, None);
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[0].name, "tattoo");
        assert_eq!(rows[1].tag_type, Some(1));
        assert_eq!(
            parse(
                include_bytes!("../../fixtures/yandere-tag-page-unicode.html"),
                "fortune×"
            )
            .unwrap()[0]
                .name,
            "fortune×world"
        );
        assert!(
            parse(
                include_bytes!("../../fixtures/yandere-tag-page-empty.html"),
                "zzzz_contract_no_tag"
            )
            .unwrap()
            .is_empty()
        );
    }
    #[test]
    fn malformed_and_restricted_pages_do_not_become_empty_candidates() {
        let fixture = include_str!("../../fixtures/yandere-tag-page.html");
        for html in [
            fixture.replace("25270", "0"),
            fixture.replace("tags=tattoo", "tags=wrong"),
            fixture.replace("tag-type-general", "tag-type-artist"),
            fixture.replace("111550", "0"),
            fixture.replace("<th>Name</th>", "<th>Changed</th>"),
            "<html><title>Just a moment...</title></html>".into(),
            "<form><input type=password></form>".into(),
            "<html></html>".into(),
        ] {
            assert!(parse(html.as_bytes(), "tat").is_err());
        }
        assert!(parse(&vec![b' '; MAX_BYTES + 1], "tat").is_err());
        assert!(parse(fixture.as_bytes(), "wrong").is_err());
    }
}
