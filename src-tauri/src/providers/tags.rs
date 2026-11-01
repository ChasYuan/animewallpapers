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

async fn route<A, H, AF, HF>(
    preference: ConnectionPreference,
    api: A,
    webpage: H,
) -> Result<SuggestionPage, AppError>
where
    A: FnOnce() -> AF,
    H: FnOnce() -> HF,
    AF: Future<Output = Result<Vec<Suggestion>, AppError>>,
    HF: Future<Output = Result<Vec<Suggestion>, AppError>>,
{
    if preference == ConnectionPreference::Webpage {
        return Ok(SuggestionPage {
            items: webpage().await?,
            connection: ConnectionPath::Webpage,
            fallback_reason: None,
        });
    }
    match api().await {
        Ok(items) => Ok(SuggestionPage {
            items,
            connection: ConnectionPath::Api,
            fallback_reason: None,
        }),
        Err(error)
            if preference == ConnectionPreference::Auto
                && (super::fallback_allowed(&error) || error.code == "tag_contract") =>
        {
            let items = webpage()
                .await
                .map_err(|cause| cause.with_api_error(error.code))?;
            Ok(SuggestionPage {
                items,
                connection: ConnectionPath::Webpage,
                fallback_reason: Some(error.code),
            })
        }
        Err(error) => Err(error),
    }
}

async fn read_path(
    client: &Client,
    prefix: &str,
    webpage: bool,
    parsers: Arc<Semaphore>,
) -> Result<Vec<Suggestion>, AppError> {
    let mut endpoint = url(prefix)?;
    if webpage {
        endpoint.set_path("/tag");
    }
    let response = client
        .get(endpoint)
        .send()
        .await
        .map_err(|_| AppError::network())?;
    super::check_challenge(response.headers())?;
    let content = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if webpage {
        super::check_http_status(response.status())?;
        if !response.status().is_success() || !content.starts_with("text/html") {
            return Err(contract());
        }
    } else {
        super::check_status(response.status(), content)?;
    }
    let body = super::bounded_body(
        response,
        if webpage {
            super::tags_webpage::MAX_BYTES
        } else {
            MAX_BYTES
        },
    )
    .await?;
    let permit = parsers
        .try_acquire_owned()
        .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
    let prefix = prefix.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        if webpage {
            super::tags_webpage::parse(&body, &prefix)
        } else {
            parse(&body, &prefix)
        }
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
    url(prefix)?;
    if body.len() > MAX_BYTES {
        return Err(contract());
    }
    let rows: Vec<RawTag> = serde_json::from_slice(body).map_err(|_| contract())?;
    if rows.len() > LIMIT {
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
                || !row.name.starts_with(prefix)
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
                tokio::time::timeout(Duration::from_secs(8), future).await.map_err(|_| AppError::network())?
            } => {
                if *self.generation.borrow() == generation { result } else { Err(AppError::cancelled()) }
            }
        }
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
        self.run(request.generation, async move {
            if request.mode == Mode::Offline {
                let permit = parsers
                    .try_acquire_owned()
                    .map_err(|_| AppError::new("busy", "解析任务已满，请稍后重试"))?;
                let items = tauri::async_runtime::spawn_blocking(move || {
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
            route(
                request.connection,
                || read_path(&client, &request.prefix, false, parsers.clone()),
                || read_path(&client, &request.prefix, true, parsers.clone()),
            )
            .await
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn route_preserves_explicit_preferences_and_valid_empty_results() {
        let page = route(
            ConnectionPreference::Auto,
            || async { Ok(vec![]) },
            || async { panic!("有效空结果不得回退") },
        )
        .await
        .unwrap();
        assert!(page.items.is_empty());
        assert_eq!(page.connection, ConnectionPath::Api);
        assert_eq!(page.fallback_reason, None);
        let page = route(
            ConnectionPreference::Webpage,
            || async { panic!("明确网页不请求API") },
            || async { Ok(vec![]) },
        )
        .await
        .unwrap();
        assert_eq!(page.connection, ConnectionPath::Webpage);
        assert_eq!(page.fallback_reason, None);
        let error = route(
            ConnectionPreference::Api,
            || async { Err(contract()) },
            || async { panic!("明确API不回退") },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "tag_contract");
    }
    #[tokio::test]
    async fn auto_route_falls_back_once_and_reports_actual_path_and_both_errors() {
        for code in [
            "access_restricted",
            "endpoint_unavailable",
            "unexpected_response",
            "contract",
            "tag_contract",
        ] {
            let page = route(
                ConnectionPreference::Auto,
                || async { Err(AppError::new(code, "模拟API错误")) },
                || async {
                    super::super::tags_webpage::parse(
                        include_bytes!("../../fixtures/yandere-tag-page.html"),
                        "tat",
                    )
                },
            )
            .await
            .unwrap();
            assert_eq!(page.items.len(), 8);
            assert_eq!(page.connection, ConnectionPath::Webpage);
            assert_eq!(page.fallback_reason, Some(code));
        }
        let page = route(
            ConnectionPreference::Auto,
            || async { Err(contract()) },
            || async { Ok(vec![]) },
        )
        .await
        .unwrap();
        assert_eq!(page.connection, ConnectionPath::Webpage);
        assert!(page.items.is_empty());
        let error = route(
            ConnectionPreference::Auto,
            || async { Err(contract()) },
            || async { Err(AppError::new("challenge", "模拟挑战页")) },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "challenge");
        assert_eq!(error.api_error, Some("tag_contract"));
    }
    #[tokio::test]
    async fn network_rate_cancel_and_capacity_errors_never_start_fallback() {
        for code in [
            "network",
            "rate_limited",
            "cancelled",
            "invalid_input",
            "busy",
            "response_too_large",
            "login_required",
            "challenge",
        ] {
            let error = route(
                ConnectionPreference::Auto,
                || async { Err(AppError::new(code, "模拟不回退错误")) },
                || async { panic!("此错误不得请求网页") },
            )
            .await
            .unwrap_err();
            assert_eq!(error.code, code);
            assert_eq!(error.api_error, None);
        }
    }
    #[tokio::test]
    async fn cancelling_during_fallback_releases_request_slot_and_discards_old_path() {
        let state = Suggestions::default();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let pending = state.run(
            1,
            route(
                ConnectionPreference::Auto,
                || async { Err(contract()) },
                || async {
                    started_tx.send(()).unwrap();
                    std::future::pending::<Result<Vec<Suggestion>, AppError>>().await
                },
            ),
        );
        tokio::pin!(pending);
        tokio::select! { biased; result = &mut pending => panic!("回退应等待取消：{result:?}"), _ = started_rx => {} }
        state.cancel(2).unwrap();
        assert_eq!(pending.await.unwrap_err().code, "cancelled");
        let slots = state.slots.try_acquire_many(2).unwrap();
        drop(slots);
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
        for input in ["t", "ta*", "-ta", "name:ta", "ta\\x", "ta x", "~ta"] {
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
        for (site, connection) in [
            (Site::Konachan, ConnectionPreference::Api),
            (Site::Konachan, ConnectionPreference::Webpage),
        ] {
            let request = Request {
                site,
                connection,
                prefix: "tat".into(),
                mode: Mode::Live,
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
