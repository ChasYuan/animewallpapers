//! 同一内存会话内的显式续读；每批前复核首页及最后已提交页，不跨重启恢复页码。
use super::*;
use std::collections::BTreeMap;

type Snapshot = (Vec<u64>, BTreeMap<u64, i32>);
#[derive(Default)]
pub(super) struct Boundary {
    first: Option<Snapshot>,
    last: Option<(u32, Snapshot)>,
    recheck: bool,
}
pub(super) struct Continuation {
    pub scan: CollectionScan,
    pub boundary: Arc<Mutex<Boundary>>,
}
#[derive(Default)]
pub(super) struct ChunkSource {
    pub resume: Option<Continuation>,
    pub boundary: Option<Arc<Mutex<Boundary>>>,
}
impl Boundary {
    async fn confirm_short_with<F, R>(
        &self,
        page: u32,
        found: &collection_check::Page,
        mut read: F,
    ) -> Result<(), AppError>
    where
        F: FnMut(u32) -> R,
        R: Future<Output = Result<collection_check::Page, AppError>>,
    {
        // 短页尚未提交。重新核对已提交边界和当前短页，失败时不能结束扫描。
        // 这仍只是局部边界观测，不能证明中间动态页无漏项。
        let mut expected = Vec::new();
        if let Some(first) = &self.first {
            expected.push((1, first));
        }
        if let Some((number, last)) = &self.last
            && *number != 1
        {
            expected.push((*number, last));
        }
        let terminal = (found.ids.clone(), found.votes.clone());
        expected.push((page, &terminal));
        for (number, snapshot) in expected {
            let checked = read(number).await?;
            if snapshot != &(checked.ids, checked.votes) {
                return Err(AppError::new(
                    "collection_changed",
                    "短页复核时收藏边界或评分发生变化，请从首页重新读取；已有镜像保留",
                ));
            }
        }
        Ok(())
    }

    fn validate(&self, first: &Snapshot, last: &Snapshot) -> Result<(), AppError> {
        if self.first.as_ref() != Some(first)
            || self.last.as_ref().map(|(_, value)| value) != Some(last)
        {
            return Err(AppError::new(
                "collection_changed",
                "收藏分页边界发生变化，请从首页重新读取；已有镜像保留",
            ));
        }
        Ok(())
    }
}

impl AccountReader {
    pub async fn continue_read(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
    ) -> Result<ReadStatus, AppError> {
        self.read_source_chunk(checks, site, session_generation, generation, true)
            .await
    }

    pub(super) async fn read_source_chunk(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
        resume: bool,
    ) -> Result<ReadStatus, AppError> {
        self.read_chunk_source(checks, site, session_generation, generation, resume, None)
            .await
    }

    pub(crate) async fn read_webpage_chunk(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
        resume: bool,
        source: &dyn super::super::webpage_account::AccountWebpage,
    ) -> Result<ReadStatus, AppError> {
        self.read_chunk_source(
            checks,
            site,
            session_generation,
            generation,
            resume,
            Some(source),
        )
        .await
    }

    async fn read_chunk_source(
        &self,
        checks: &IdentityChecks,
        site: Site,
        session_generation: u64,
        generation: u64,
        resume: bool,
        webpage: Option<&dyn super::super::webpage_account::AccountWebpage>,
    ) -> Result<ReadStatus, AppError> {
        supported(site)?;
        let (session, continuation) = {
            let mut state = self.state[site.index()].lock().await;
            self.recover_abandoned(&mut state).await?;
            let session = current(&state, session_generation)?;
            if webpage.is_some() && session.api.is_some() {
                return Err(AppError::new("webpage_only", "此入口只接受当前网页账号"));
            }
            validate_revision(&state, generation)?;
            if state.pending {
                return Err(AppError::new("busy", "上次账号操作仍在退出"));
            }
            let continuation = if resume {
                Some(state.continuation.take().ok_or_else(|| {
                    AppError::new(
                        "collection_restart_required",
                        "此次读取无法继续，请从首页重新读取；已有镜像保留",
                    )
                })?)
            } else {
                None
            };
            (session, continuation)
        };
        let boundary = continuation
            .as_ref()
            .map(|value| value.boundary.clone())
            .unwrap_or_default();
        boundary.lock().await.recheck = resume;
        let source = ChunkSource {
            resume: continuation,
            boundary: Some(boundary.clone()),
        };
        self.read_chunk_with(
            checks,
            site,
            session_generation,
            generation,
            source,
            |request| {
                let session = &session;
                let boundary = &boundary;
                async move {
                    if request.account != account(session) || request.limit != PAGE_LIMIT {
                        return Err(AppError::contract());
                    }
                    let mut boundary = boundary.lock().await;
                    if boundary.recheck {
                        let first = read_page(checks, session, 1, None, webpage).await?;
                        let (last_number, _) =
                            boundary.last.as_ref().ok_or_else(AppError::contract)?;
                        let last = read_page(checks, session, *last_number, None, webpage).await?;
                        boundary.validate(&(first.ids, first.votes), &(last.ids, last.votes))?;
                        anchor(checks, session, webpage).await?;
                        boundary.recheck = false;
                    }
                    let previous = boundary
                        .last
                        .as_ref()
                        .and_then(|(_, value)| value.0.last().copied());
                    if request.page != boundary.last.as_ref().map_or(1, |(page, _)| page + 1) {
                        return Err(AppError::contract());
                    }
                    let found = read_page(checks, session, request.page, previous, webpage).await?;
                    anchor(checks, session, webpage).await?;
                    if found.ids.len() < request.limit as usize {
                        boundary
                            .confirm_short_with(request.page, &found, |page| {
                                read_page(checks, session, page, None, webpage)
                            })
                            .await?;
                        anchor(checks, session, webpage).await?;
                    }
                    let snapshot = (found.ids.clone(), found.votes);
                    if boundary.first.is_none() {
                        boundary.first = Some(snapshot.clone());
                    }
                    boundary.last = Some((request.page, snapshot));
                    Ok(CollectionPageEvidence {
                        account: request.account,
                        page: request.page,
                        has_next: found.ids.len() == request.limit as usize,
                        items: found
                            .posts
                            .into_iter()
                            .map(|post| CollectionPostEvidence {
                                post,
                                vote: VoteObservation::Confirmed {
                                    score: 3,
                                    favorite: Some(true),
                                },
                            })
                            .collect(),
                    })
                }
            },
        )
        .await
    }
}

async fn read_page(
    checks: &IdentityChecks,
    session: &Session,
    page: u32,
    previous: Option<u64>,
    webpage: Option<&dyn super::super::webpage_account::AccountWebpage>,
) -> Result<collection_check::Page, AppError> {
    if let Some(source) = webpage {
        return super::super::webpage_account::read_page(
            source,
            &session.identity,
            page,
            previous,
            PAGE_LIMIT,
        )
        .await;
    }
    collection_check::read_mirror_page(
        &checks.client,
        &session.identity,
        session.legacy_transport()?,
        page,
        previous,
    )
    .await
}
async fn anchor(
    checks: &IdentityChecks,
    session: &Session,
    webpage: Option<&dyn super::super::webpage_account::AccountWebpage>,
) -> Result<(), AppError> {
    if webpage.is_some() {
        // 网页read_page已在列表／首尾评分前后核对同一身份；调用点紧随其后，
        // 不再追加相同的主页导航。旧API读取仍须保留下面的评分锚点证明。
        return Ok(());
    }
    collection_check::read_page_with_limit(
        &checks.client,
        &session.identity,
        session.legacy_transport()?,
        Query::Anchor {
            id: session.anchor,
            score: 3,
        },
        1,
        None,
        3,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    fn snapshot(id: u64) -> Snapshot {
        (vec![id], BTreeMap::from([(id, 3)]))
    }
    fn page(id: u64) -> collection_check::Page {
        let (ids, votes) = snapshot(id);
        collection_check::Page {
            ids,
            votes,
            posts: vec![],
        }
    }

    #[tokio::test]
    async fn short_page_rechecks_first_previous_and_terminal_before_completion() {
        let boundary = Boundary {
            first: Some(snapshot(100)),
            last: Some((4, snapshot(50))),
            recheck: false,
        };
        for empty in [false, true] {
            let mut terminal = page(40);
            if empty {
                terminal.ids.clear();
                terminal.votes.clear();
            }
            let mut calls = Vec::new();
            boundary
                .confirm_short_with(5, &terminal, |number| {
                    calls.push(number);
                    ready(Ok(match number {
                        1 => page(100),
                        4 => page(50),
                        5 if empty => collection_check::Page {
                            ids: vec![],
                            votes: BTreeMap::new(),
                            posts: vec![],
                        },
                        5 => page(40),
                        _ => panic!("不得读取其他分页"),
                    }))
                })
                .await
                .unwrap();
            assert_eq!(calls, [1, 4, 5]);
            assert_eq!(boundary.last.as_ref().unwrap().0, 4);
        }
    }

    #[tokio::test]
    async fn initial_short_page_and_second_page_do_not_duplicate_first_recheck() {
        let mut calls = Vec::new();
        Boundary::default()
            .confirm_short_with(1, &page(100), |number| {
                calls.push(number);
                ready(Ok(page(100)))
            })
            .await
            .unwrap();
        assert_eq!(calls, [1]);
        calls.clear();
        let boundary = Boundary {
            first: Some(snapshot(100)),
            last: Some((1, snapshot(100))),
            recheck: false,
        };
        boundary
            .confirm_short_with(2, &page(50), |number| {
                calls.push(number);
                ready(Ok(page(if number == 1 { 100 } else { 50 })))
            })
            .await
            .unwrap();
        assert_eq!(calls, [1, 2]);
    }

    #[tokio::test]
    async fn each_changed_or_failed_short_boundary_stops_without_advancing_snapshot() {
        for failed_page in [1, 4, 5] {
            for mode in ["ids", "votes", "network", "credentials_rejected"] {
                let boundary = Boundary {
                    first: Some(snapshot(100)),
                    last: Some((4, snapshot(50))),
                    recheck: false,
                };
                let mut calls = Vec::new();
                let error = boundary
                    .confirm_short_with(5, &page(40), |number| {
                        calls.push(number);
                        let mut found = page(match number {
                            1 => 100,
                            4 => 50,
                            _ => 40,
                        });
                        ready(if number != failed_page {
                            Ok(found)
                        } else {
                            match mode {
                                "ids" => {
                                    found.ids.clear();
                                    Ok(found)
                                }
                                "votes" => {
                                    found.votes.clear();
                                    Ok(found)
                                }
                                "network" => Err(AppError::network()),
                                _ => Err(AppError::new("credentials_rejected", "合成拒绝")),
                            }
                        })
                    })
                    .await
                    .unwrap_err();
                assert_eq!(calls.last(), Some(&failed_page));
                assert_eq!(
                    error.code,
                    match mode {
                        "network" => "network",
                        "credentials_rejected" => "credentials_rejected",
                        _ => "collection_changed",
                    }
                );
                assert_eq!(boundary.first, Some(snapshot(100)));
                assert_eq!(boundary.last, Some((4, snapshot(50))));
            }
        }
    }

    #[tokio::test]
    async fn rejected_terminal_recheck_preserves_committed_page_and_pauses_scan() {
        use super::super::tests::{Directory, login};
        use crate::core::ContentRating;
        use crate::storage::{ViewedPost, mirror::ScanState};
        for failure in ["collection_changed", "network", "credentials_rejected"] {
            let directory = Directory::new();
            let reader = directory.reader();
            let checks = IdentityChecks::new().unwrap();
            login(&reader, &checks, 7, 1).await;
            let boundary = Arc::new(Mutex::new(Boundary::default()));
            let error = reader
                .read_chunk_with(
                    &checks,
                    Site::Yandere,
                    1,
                    2,
                    ChunkSource {
                        resume: None,
                        boundary: Some(boundary.clone()),
                    },
                    |request| {
                        let boundary = boundary.clone();
                        async move {
                            if request.page == 2 {
                                let boundary = boundary.lock().await;
                                boundary
                                    .confirm_short_with(2, &page(976), |_| {
                                        ready(if failure == "collection_changed" {
                                            Ok(page(999))
                                        } else {
                                            Err(AppError::new(failure, "合成末页复核失败"))
                                        })
                                    })
                                    .await?;
                                panic!("失败末页不得生成可提交响应");
                            }
                            let ids: Vec<u64> = (977..=1000).rev().collect();
                            let snapshot = (ids.clone(), ids.iter().map(|id| (*id, 3)).collect());
                            let mut boundary = boundary.lock().await;
                            boundary.first = Some(snapshot.clone());
                            boundary.last = Some((1, snapshot));
                            Ok(CollectionPageEvidence {
                                account: request.account,
                                page: 1,
                                has_next: true,
                                items: ids
                                    .into_iter()
                                    .map(|id| CollectionPostEvidence {
                                        post: ViewedPost {
                                            site: Site::Yandere,
                                            post_id: id,
                                            width: 10,
                                            height: 10,
                                            uploader: "synthetic".into(),
                                            content_rating: ContentRating::Safe,
                                            aggregate_score: 0,
                                            tags: vec![],
                                        },
                                        vote: VoteObservation::Confirmed {
                                            score: 3,
                                            favorite: Some(true),
                                        },
                                    })
                                    .collect(),
                            })
                        }
                    },
                )
                .await
                .unwrap_err();
            assert_eq!(error.code, failure);
            let status = reader.status(Site::Yandere).await.unwrap();
            assert!(!status.pending && !status.can_continue);
            if failure == "credentials_rejected" {
                assert!(status.identity.is_none());
                // 明确拒绝撤销身份；重新认证后仅恢复原来的24行。
                login(&reader, &checks, 7, 3).await;
            } else {
                let progress = status.progress.unwrap();
                assert_eq!(progress.state, ScanState::Paused);
                assert_eq!((progress.next_page, progress.seen), (2, 24));
                assert_eq!(progress.coverage, ScanCoverage::Filtered);
            }
            let mirror = reader
                .page(ReadQuery {
                    site: Site::Yandere,
                    session_generation: if failure == "credentials_rejected" {
                        3
                    } else {
                        1
                    },
                    rating: Rating::All,
                    before: None,
                })
                .await
                .unwrap()
                .page;
            assert_eq!(mirror.items.len(), 24);
            assert!(mirror.items.iter().all(|entry| {
                entry.post.as_ref().is_some_and(|post| post.post_id >= 977)
                    && !entry.needs_verification
            }));
        }
    }
    #[test]
    fn continuation_requires_both_first_and_last_ids_and_personal_votes() {
        let boundary = Boundary {
            first: Some(snapshot(100)),
            last: Some((2, snapshot(50))),
            recheck: true,
        };
        assert!(boundary.validate(&snapshot(100), &snapshot(50)).is_ok());
        for changed_first in [false, true] {
            for changed_score in [false, true] {
                let mut first = snapshot(100);
                let mut last = snapshot(50);
                let changed = if changed_first { &mut first } else { &mut last };
                if changed_score {
                    changed.1.clear();
                } else {
                    changed.0.clear();
                }
                assert_eq!(
                    boundary.validate(&first, &last).unwrap_err().code,
                    "collection_changed"
                );
            }
        }
        assert!(
            Boundary::default()
                .validate(&snapshot(100), &snapshot(50))
                .is_err()
        );
    }
}
