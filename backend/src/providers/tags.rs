use crate::core::{AppError, ConnectionPath, ConnectionPreference, Mode, Rating, SearchSpec, Site};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, future::Future, sync::Arc, time::Duration};
use tokio::sync::{Semaphore, watch};

const LIMIT: usize = 8;
const MAX_BYTES: usize = 65536;
const MAX_GENERATION: u64 = 9_007_199_254_740_991;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub site: Site,
    pub prefix: String,
    pub mode: Mode,
    pub connection: ConnectionPreference,
    pub generation: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub name: String,
    pub post_count: Option<u64>,
    pub tag_type: Option<u32>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionPage {
    pub items: Vec<Suggestion>,
    pub connection: ConnectionPath,
    pub fallback_reason: Option<&'static str>,
}

async fn read_path(
    client: &Client,
    prefix: &str,
    parsers: Arc<Semaphore>,
) -> Result<Vec<Suggestion>, AppError> {
    let response = client
        .get(url(prefix)?)
        .send()
        .await
        .map_err(|_| AppError::network())?;
    super::check_challenge(response.headers())?;
    let content = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    super::check_status(response.status(), content)?;
    let body = super::bounded_body(response, MAX_BYTES).await?;
    let permit = parsers
        .try_acquire_owned()
        .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
    let prefix = prefix.to_owned();
    crate::runtime::spawn_blocking(move || {
        let _permit = permit;
        parse(&body, &prefix)
    })
    .await
    .map_err(|_| contract())?
}

#[derive(Deserialize)]
struct RawTag {
    id: u64,
    name: String,
    count: u64,
    #[serde(rename = "type")]
    kind: u32,
}
fn contract() -> AppError {
    AppError::new("tag_contract", "标签响应不符合已验证的前缀契约")
}
pub(super) fn literal(value: &str) -> Result<(), AppError> {
    let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 1);
    spec.tags.push(value.into());
    spec.validate()
}
pub fn url(prefix: &str) -> Result<Url, AppError> {
    literal(prefix)?;
    if prefix.chars().count() < 2 {
        return Err(AppError::new("invalid_input", "至少输入两个字符后补全"));
    }
    let mut url = Url::parse("https://yande.re/tag.json").expect("固定源站URL");
    url.query_pairs_mut()
        .append_pair("name", &format!("{prefix}*"))
        .append_pair("limit", "8")
        .append_pair("order", "count");
    Ok(url)
}
pub fn parse(body: &[u8], prefix: &str) -> Result<Vec<Suggestion>, AppError> {
    parse_matching(body, prefix, false)
}
pub(crate) fn exact_url(name: &str) -> Result<Url, AppError> {
    literal(name)?;
    let mut url = Url::parse("https://yande.re/tag.json").expect("固定源站URL");
    url.query_pairs_mut()
        .append_pair("name", name)
        .append_pair("limit", "1")
        .append_pair("order", "count");
    Ok(url)
}
pub(crate) fn parse_exact(body: &[u8], name: &str) -> Result<Suggestion, AppError> {
    parse_matching(body, name, true)?
        .into_iter()
        .next()
        .ok_or_else(contract)
}
pub(crate) fn parse_exact_candidates(body: &[u8], name: &str) -> Result<Suggestion, AppError> {
    exact_url(name)?;
    if body.len() > MAX_BYTES {
        return Err(contract());
    }
    let rows: Vec<RawTag> = serde_json::from_slice(body).map_err(|_| contract())?;
    if rows.len() > 100 {
        return Err(contract());
    }
    if rows.len() <= 1 {
        return parse_exact(body, name);
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut found = None;
    for row in rows {
        if row.id == 0
            || row.id > MAX_GENERATION
            || row.count > 1_000_000_000
            || literal(&row.name).is_err()
            || !ids.insert(row.id)
            || !names.insert(row.name.clone())
        {
            return Err(contract());
        }
        if row.name == name {
            found = Some(Suggestion {
                name: row.name,
                post_count: Some(row.count),
                tag_type: Some(row.kind),
            });
        }
    }
    found.ok_or_else(|| AppError::new("tag_contract", "精确标签查询未返回记录"))
}
fn parse_matching(body: &[u8], prefix: &str, exact: bool) -> Result<Vec<Suggestion>, AppError> {
    if exact {
        exact_url(prefix)?;
    } else {
        url(prefix)?;
    }
    if body.len() > MAX_BYTES {
        return Err(contract());
    }
    let rows: Vec<RawTag> = serde_json::from_slice(body).map_err(|_| contract())?;
    if exact && rows.is_empty() {
        return Err(AppError::new("tag_contract", "精确标签查询未返回记录"));
    }
    if exact && rows.len() == 1 && rows[0].name != prefix {
        return Err(AppError::new("tag_contract", "精确标签查询返回了其他名称"));
    }
    if rows.len() > if exact { 1 } else { LIMIT } {
        return Err(contract());
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut previous = u64::MAX;
    rows.into_iter()
        .map(|row| {
            if row.id == 0
                || row.id > MAX_GENERATION
                || row.count > 1_000_000_000
                || literal(&row.name).is_err()
                || if exact {
                    row.name != prefix
                } else {
                    !row.name.starts_with(prefix)
                }
                || !ids.insert(row.id)
                || !names.insert(row.name.clone())
                || row.count > previous
            {
                return Err(contract());
            }
            previous = row.count;
            Ok(Suggestion {
                name: row.name,
                post_count: Some(row.count),
                tag_type: Some(row.kind),
            })
        })
        .collect()
}
fn offline(prefix: &str) -> Result<Vec<Suggestion>, AppError> {
    let spec = SearchSpec::new(Site::Yandere, Rating::All, 1, 24);
    let posts = super::parse_list(include_bytes!("../../fixtures/yandere-safe.json"), &spec)?;
    let mut names: Vec<_> = posts
        .into_iter()
        .flat_map(|p| p.post.tags)
        .filter(|name| name.starts_with(prefix) && literal(name).is_ok())
        .collect();
    names.sort();
    names.dedup();
    names.truncate(LIMIT);
    Ok(names
        .into_iter()
        .map(|name| Suggestion {
            name,
            post_count: None,
            tag_type: None,
        })
        .collect())
}

// 独立代次不撤销图片预览；迟到的IPC请求不能替代较新的补全。
pub struct Suggestions {
    generation: watch::Sender<u64>,
    slots: Semaphore,
}
impl Default for Suggestions {
    fn default() -> Self {
        Self {
            generation: watch::channel(0).0,
            slots: Semaphore::new(2),
        }
    }
}
impl Suggestions {
    pub fn cancel(&self, value: u64) -> Result<(), AppError> {
        if value == 0 || value > MAX_GENERATION {
            return Err(AppError::cancelled());
        }
        let mut accepted = false;
        self.generation.send_if_modified(|current| {
            if value > *current {
                *current = value;
                accepted = true;
                true
            } else {
                false
            }
        });
        if accepted {
            Ok(())
        } else {
            Err(AppError::cancelled())
        }
    }
    async fn run<T>(
        &self,
        generation: u64,
        future: impl Future<Output = Result<T, AppError>>,
    ) -> Result<T, AppError> {
        self.run_with_timeout(generation, Duration::from_secs(8), future)
            .await
    }
    async fn run_with_timeout<T>(
        &self,
        generation: u64,
        timeout: Duration,
        future: impl Future<Output = Result<T, AppError>>,
    ) -> Result<T, AppError> {
        self.cancel(generation)?;
        let mut cancelled = self.generation.subscribe();
        if *cancelled.borrow() != generation {
            return Err(AppError::cancelled());
        }
        tokio::select! {
            biased;
            _ = cancelled.changed() => Err(AppError::cancelled()),
            result = async {
                let _slot = self.slots.try_acquire().map_err(|_| AppError::new("busy", "标签请求已满，请稍后重试"))?;
                tokio::time::timeout(timeout, future).await.map_err(|_| AppError::network())?
            } => {
                if *self.generation.borrow() == generation { result } else { Err(AppError::cancelled()) }
            }
        }
    }
    // 统一桌面注入同站网页读取，复用代次／取消与解析器，不进入旧API路由。

    pub(crate) async fn read_api<F>(
        &self,
        request: Request,
        parsers: Arc<Semaphore>,
        read: impl FnOnce(Site, String) -> F,
    ) -> Result<SuggestionPage, AppError>
    where
        F: Future<Output = Result<Vec<u8>, AppError>>,
    {
        self.read_session(request, parsers, read).await
    }
    async fn read_session<F>(
        &self,
        request: Request,
        parsers: Arc<Semaphore>,
        read: impl FnOnce(Site, String) -> F,
    ) -> Result<SuggestionPage, AppError>
    where
        F: Future<Output = Result<Vec<u8>, AppError>>,
    {
        url(&request.prefix)?;
        if request.mode != Mode::Live {
            return Err(AppError::new(
                "webpage_only",
                "标签补全需要本站实时网页会话",
            ));
        }
        self.run_with_timeout(request.generation, Duration::from_secs(25), async move {
            let body = read(request.site, request.prefix.clone()).await?;
            let permit = parsers
                .try_acquire_owned()
                .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
            let items = crate::runtime::spawn_blocking(move || {
                let _permit = permit;
                parse(&body, &request.prefix)
            })
            .await
            .map_err(|_| contract())??;
            Ok(SuggestionPage {
                items,
                connection: ConnectionPath::Api,
                fallback_reason: None,
            })
        })
        .await
    }
    pub async fn read(
        &self,
        request: Request,
        client: Client,
        parsers: Arc<Semaphore>,
    ) -> Result<SuggestionPage, AppError> {
        url(&request.prefix)?;
        if !crate::sites::capabilities(request.site).tags {
            return Err(AppError::new(
                "tag_unverified",
                "此站标签补全尚未验证，可手动输入",
            ));
        }
        if request.site == Site::Konachan
            && (request.mode == Mode::Offline || request.connection == ConnectionPreference::Api)
        {
            return Err(AppError::new(
                "tag_unverified",
                "Konachan标签补全需要实时网页会话，请先完成浏览验证",
            ));
        }
        self.run(request.generation, async move {
            if request.site == Site::Konachan {
                return Err(AppError::new(
                    "tag_unverified",
                    "Konachan补全已迁移至统一Electron的同Session API入口",
                ));
            }
            if request.mode == Mode::Offline {
                let permit = parsers
                    .try_acquire_owned()
                    .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
                let items = crate::runtime::spawn_blocking(move || {
                    let _permit = permit;
                    offline(&request.prefix)
                })
                .await
                .map_err(|_| contract())??;
                return Ok(SuggestionPage {
                    items,
                    connection: ConnectionPath::Offline,
                    fallback_reason: None,
                });
            }
            Ok(SuggestionPage {
                items: read_path(&client, &request.prefix, parsers).await?,
                connection: ConnectionPath::Api,
                fallback_reason: None,
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exact_tag_requires_one_literal_match_and_preserves_unknown_type() {
        let target = exact_url("x").unwrap();
        assert_eq!(target.path(), "/tag.json");
        assert!(target.query_pairs().any(|(k, v)| k == "name" && v == "x"));
        assert!(target.query_pairs().any(|(k, v)| k == "limit" && v == "1"));
        for kind in [0, 1, 3, 4, 99] {
            let body = format!(r#"[{{"id":7,"name":"x","count":10,"type":{kind}}}]"#);
            let item = parse_exact(body.as_bytes(), "x").unwrap();
            assert_eq!(item.tag_type, Some(kind));
            assert_eq!(item.name, "x");
        }
        assert_eq!(
            parse_exact(b"[]", "x").unwrap_err().message,
            "精确标签查询未返回记录"
        );
        assert_eq!(
            parse_exact(br#"[{"id":7,"name":"xy","count":10,"type":0}]"#, "x")
                .unwrap_err()
                .message,
            "精确标签查询返回了其他名称"
        );
        for body in [
            "[]",
            r#"[{"id":7,"name":"xy","count":10,"type":0}]"#,
            r#"[{"id":0,"name":"x","count":10,"type":0}]"#,
            r#"[{"id":7,"name":"x","count":10}]"#,
            r#"[{"id":7,"name":"x","count":10,"type":0},{"id":8,"name":"x","count":10,"type":0}]"#,
        ] {
            assert!(parse_exact(body.as_bytes(), "x").is_err());
        }
        for name in ["", "x*", "~x", "x y", "rating:s"] {
            assert!(exact_url(name).is_err());
        }
        assert!(parse_exact(&vec![b' '; MAX_BYTES + 1], "x").is_err());
        assert!(parse(b"[]", "x").is_err());
    }
    #[test]
    fn exact_candidates_select_unique_name_and_validate_all_records() {
        let body = br#"[{"id":8,"name":"xy","count":11,"type":1},{"id":7,"name":"x","count":10,"type":99}]"#;
        assert_eq!(
            parse_exact_candidates(body, "x").unwrap().tag_type,
            Some(99)
        );
        assert!(parse_exact_candidates(body, "absent").is_err());
        for invalid in [
            r#"[{"id":7,"name":"x","count":10,"type":0},{"id":8,"name":"x","count":1,"type":1}]"#,
            r#"[{"id":7,"name":"x","count":10,"type":0},{"id":0,"name":"xy","count":1,"type":1}]"#,
            r#"[{"id":7,"name":"x","count":10,"type":0},{"id":8,"name":"xy","count":1}]"#,
        ] {
            assert!(parse_exact_candidates(invalid.as_bytes(), "x").is_err());
        }
        assert!(parse_exact_candidates(&vec![b' '; MAX_BYTES + 1], "x").is_err());
        let too_many = format!(
            "[{}]",
            vec![r#"{"id":7,"name":"x","count":1,"type":0}"#; 101].join(",")
        );
        assert!(parse_exact_candidates(too_many.as_bytes(), "x").is_err());
    }
    #[tokio::test]
    async fn cancelling_api_read_releases_slot_and_discards_late_result() {
        let state = Suggestions::default();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let pending = state.run(1, async {
            started_tx.send(()).unwrap();
            std::future::pending::<Result<Vec<Suggestion>, AppError>>().await
        });
        tokio::pin!(pending);
        tokio::select! { biased; result = &mut pending => panic!("API应等待取消：{result:?}"), _ = started_rx => {} }
        state.cancel(2).unwrap();
        assert_eq!(pending.await.unwrap_err().code, "cancelled");
        drop(state.slots.try_acquire_many(2).unwrap());
        assert!(state.run(3, async { Ok(()) }).await.is_ok());
    }
    use super::*;
    #[test]
    fn literal_prefix_url_and_verified_contract() {
        let value = url("fortune×").unwrap();
        assert_eq!(value.origin().ascii_serialization(), "https://yande.re");
        assert_eq!(
            value.query_pairs().find(|(k, _)| k == "name").unwrap().1,
            "fortune×*"
        );
        for input in ["t", "ta*", "-ta", "rating:ta", "ta\\x", "ta x", "~ta"] {
            assert!(url(input).is_err());
        }
        let rows = parse(
            include_bytes!("../../fixtures/yandere-tag-completion.json"),
            "tat",
        )
        .unwrap();
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[0].name, "tattoo");
        assert_eq!(rows[0].post_count, Some(25269));
        assert!(parse(b"[]", "tat").unwrap().is_empty());
        assert!(parse(b"<html>challenge</html>", "tat").is_err());
    }
    #[test]
    fn ignored_prefix_duplicates_order_and_invalid_names_are_errors() {
        let base = serde_json::json!({"id":1,"name":"tattoo","count":5,"type":99});
        assert_eq!(
            parse(&serde_json::to_vec(&vec![base.clone()]).unwrap(), "tat").unwrap()[0].tag_type,
            Some(99)
        );
        for (field, value) in [
            ("name", serde_json::json!("unrelated")),
            ("name", serde_json::json!("tat*")),
            ("id", serde_json::json!(0)),
            ("count", serde_json::json!(-1)),
        ] {
            let mut row = base.clone();
            row[field] = value;
            assert!(parse(&serde_json::to_vec(&vec![row]).unwrap(), "tat").is_err());
        }
        assert!(
            parse(
                &serde_json::to_vec(&vec![base.clone(), base.clone()]).unwrap(),
                "tat"
            )
            .is_err()
        );
        let mut second = base.clone();
        second["id"] = serde_json::json!(2);
        second["name"] = serde_json::json!("tateha");
        second["count"] = serde_json::json!(6);
        assert!(parse(&serde_json::to_vec(&vec![base, second]).unwrap(), "tat").is_err());
        assert!(parse(&vec![b' '; MAX_BYTES + 1], "tat").is_err());
    }
    #[test]
    fn offline_metadata_is_unknown_and_only_uses_sample_tags() {
        let rows = offline("tat").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "tattoo");
        assert!(rows[0].post_count.is_none());
        assert!(rows[0].tag_type.is_none());
        assert!(offline("zzzz").unwrap().is_empty());
    }
    #[tokio::test]
    async fn newer_generation_cancels_pending_and_rejects_late_ipc() {
        let state = Suggestions::default();
        let pending = state.run(1, std::future::pending::<Result<(), AppError>>());
        tokio::pin!(pending);
        tokio::select! { _ = &mut pending => panic!("不应完成"), _ = tokio::task::yield_now() => {} }
        state.cancel(2).unwrap();
        assert_eq!(pending.await.unwrap_err().code, "cancelled");
        assert_eq!(
            state.run(1, async { Ok(()) }).await.unwrap_err().code,
            "cancelled"
        );
        assert!(state.run(3, async { Ok(()) }).await.is_ok());
        assert!(state.cancel(MAX_GENERATION + 1).is_err());
    }
    #[tokio::test]
    async fn bounded_slots_and_unverified_requests_never_read_network() {
        let state = Suggestions::default();
        let slots = state.slots.acquire_many(2).await.unwrap();
        assert_eq!(
            state.run(1, async { Ok(()) }).await.unwrap_err().code,
            "busy"
        );
        drop(slots);
        for (site, connection, mode) in [
            (Site::Konachan, ConnectionPreference::Api, Mode::Live),
            (Site::Konachan, ConnectionPreference::Webpage, Mode::Offline),
        ] {
            let request = Request {
                site,
                connection,
                prefix: "tat".into(),
                mode,
                generation: 2,
            };
            assert_eq!(
                state
                    .read(
                        request,
                        super::super::client().unwrap(),
                        Arc::new(Semaphore::new(2))
                    )
                    .await
                    .unwrap_err()
                    .code,
                "tag_unverified"
            );
        }
        assert_eq!(*state.generation.borrow(), 1);
        let mut body: serde_json::Value =
            serde_json::from_slice(include_bytes!("../../fixtures/yandere-tag-completion.json"))
                .unwrap();
        body[0].as_object_mut().unwrap().remove("count");
        assert!(parse(&serde_json::to_vec(&body).unwrap(), "tat").is_err());
        assert!(serde_json::from_str::<Request>(r#"{"site":"yandere","prefix":"tat","mode":"offline","connection":"auto","generation":2,"url":"https://localhost"}"#).is_err());
    }
}
