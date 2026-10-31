//! 私有镜像与扫描日志。没有认证／网络／源站写入；调用者必须持有账号会话许可。
use super::{Database, Storage, storage_error, viewed::ViewedPost};
use crate::auth::{AccountIdentity, RemoteVoteState};
use crate::core::{AppError, ContentRating, Rating, Site};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashSet;

// 与现有1000页×24条生产读取窗口匹配；保持逐页事务和分页有界。
pub const MAX_MIRROR_ITEMS: usize = 24_000;
pub const MAX_SCAN_PAGES: u32 = 1000;
const MAX_ACCOUNTS: i64 = 20;
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ID: u64 = 9_007_199_254_740_991;

#[derive(Clone, Debug)]
pub struct MirrorSession {
    pub(super) account: AccountIdentity,
    generation: i64,
}
#[derive(Clone, Debug)]
pub struct MirrorScan {
    session: MirrorSession,
    id: i64,
}
#[derive(Clone, Debug)]
pub struct MirrorVerification {
    session: MirrorSession,
    post_id: u64,
    revision: Option<i64>,
    scan_id: Option<i64>,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScanCoverage {
    Unfiltered,
    Filtered,
}
impl ScanCoverage {
    fn name(self) -> &'static str {
        match self {
            Self::Unfiltered => "unfiltered",
            Self::Filtered => "filtered",
        }
    }
}
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScanState {
    Scanning,
    Paused,
    Complete,
    Limited,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub scan_id: i64,
    pub state: ScanState,
    pub coverage: ScanCoverage,
    pub next_page: u32,
    pub seen: usize,
}
pub struct MirrorItem {
    pub post: ViewedPost,
    pub state: RemoteVoteState,
}
pub struct MirrorBatch {
    pub scan: MirrorScan,
    pub page: u32,
    pub has_next: bool,
    pub items: Vec<MirrorItem>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorEntry {
    pub post_id: u64,
    pub my_vote: Option<i32>,
    pub favorite: Option<bool>,
    pub needs_verification: bool,
    pub seen_in_current_scan: bool,
    pub post: Option<ViewedPost>,
}
pub struct MirrorQuery {
    pub rating: Rating,
    pub favorites_only: bool,
    pub before: Option<u64>,
    pub limit: u32,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorPage {
    pub items: Vec<MirrorEntry>,
    pub next_before: Option<u64>,
}

pub(crate) enum Action {
    Attach(AccountIdentity),
    Pause(Site),
    Begin(MirrorSession, ScanCoverage),
    Apply(MirrorBatch),
    Read(MirrorSession, MirrorQuery),
    Progress(MirrorSession),
    PauseScan(MirrorScan),
    LimitScan(MirrorScan),
    ResumeScan(MirrorScan),
    CheckScan(MirrorScan),
    BeginVerification(MirrorSession, u64),
    Verify(MirrorVerification, RemoteVoteState),
    CheckVerification(MirrorVerification),
}
#[derive(Debug)]
pub(crate) enum Response {
    Session(MirrorSession),
    Paused,
    Scan(MirrorScan),
    Progress(Option<ScanProgress>),
    Page(MirrorPage),
    Verification(MirrorVerification),
}

fn invalid() -> AppError {
    AppError::new(
        "collection_contract",
        "集合身份、元数据、分页或资源范围不符合扫描契约",
    )
}
fn corrupt() -> AppError {
    AppError::new(
        "storage_contract",
        "账号镜像或扫描记录结构无效，原数据已保留",
    )
}
fn validate_account(account: &AccountIdentity) -> Result<(), AppError> {
    if !(1..=MAX_ID).contains(&account.remote_user_id) {
        return Err(invalid());
    }
    Ok(())
}
impl MirrorBatch {
    fn validate(&self) -> Result<(), AppError> {
        validate_account(&self.scan.session.account)?;
        if self.page == 0 || self.page > MAX_SCAN_PAGES || self.items.len() > 48 {
            return Err(invalid());
        }
        let mut ids = HashSet::new();
        let mut bytes = 0usize;
        for item in &self.items {
            item.post.validate().map_err(|_| invalid())?;
            if item.state.account != self.scan.session.account
                || item.post.site != item.state.account.site
                || item.post.post_id != item.state.post_id
                || item.post.post_id > MAX_ID
                || !ids.insert(item.post.post_id)
            {
                return Err(invalid());
            }
            let json = serde_json::to_string(&item.post).map_err(|_| invalid())?;
            if json.len() > 131072 {
                return Err(invalid());
            }
            bytes = bytes.saturating_add(json.len());
        }
        if bytes > MAX_PAGE_BYTES {
            return Err(invalid());
        }
        Ok(())
    }
}
impl MirrorQuery {
    fn validate(&self) -> Result<(), AppError> {
        if !(1..=48).contains(&self.limit)
            || self.before.is_some_and(|id| !(1..=MAX_ID).contains(&id))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

pub(super) fn recover(connection: &mut Connection) -> Result<(), AppError> {
    let tx = connection.transaction().map_err(storage_error)?;
    tx.execute(
        "UPDATE account_scans SET state='paused' WHERE state='scanning'",
        [],
    )
    .map_err(storage_error)?;
    // 每次打开都撤销持久许可；库中的账号ID不代表仍已认证，不从断点自动重放动态页。
    tx.execute("UPDATE account_read_sessions SET remote_user_id=NULL", [])
        .map_err(storage_error)?;
    tx.commit().map_err(storage_error)
}

pub(super) fn current(connection: &Connection, session: &MirrorSession) -> Result<(), AppError> {
    let active: (Option<i64>, i64) = connection
        .query_row(
            "SELECT remote_user_id,generation FROM account_read_sessions WHERE site=?1",
            [session.account.site.name()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(storage_error)?;
    if active
        != (
            Some(session.account.remote_user_id as i64),
            session.generation,
        )
    {
        return Err(AppError::cancelled());
    }
    Ok(())
}
fn progress(connection: &Connection, id: i64) -> Result<ScanProgress, AppError> {
    let (state,coverage,next_page,seen): (String,String,u32,i64) = connection.query_row(
        "SELECT state,coverage,next_page,(SELECT count(*) FROM account_scan_seen WHERE scan_id=?1) FROM account_scans WHERE scan_id=?1",
        [id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
    ).map_err(storage_error)?;
    let state = match state.as_str() {
        "scanning" => ScanState::Scanning,
        "paused" => ScanState::Paused,
        "complete" => ScanState::Complete,
        "limited" => ScanState::Limited,
        _ => return Err(corrupt()),
    };
    let coverage = match coverage.as_str() {
        "unfiltered" => ScanCoverage::Unfiltered,
        "filtered" => ScanCoverage::Filtered,
        _ => return Err(corrupt()),
    };
    if !(0..=MAX_MIRROR_ITEMS as i64).contains(&seen)
        || !(1..=MAX_SCAN_PAGES + 1).contains(&next_page)
    {
        return Err(corrupt());
    }
    Ok(ScanProgress {
        scan_id: id,
        state,
        coverage,
        next_page,
        seen: seen as usize,
    })
}
fn check_scan(connection: &Connection, scan: &MirrorScan) -> Result<(), AppError> {
    current(connection, &scan.session)?;
    let valid: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM account_scans WHERE scan_id=?1 AND site=?2 AND remote_user_id=?3 AND generation=?4 AND state='scanning')",
        params![scan.id,scan.session.account.site.name(),scan.session.account.remote_user_id as i64,scan.session.generation],
        |row| row.get(0),
    ).map_err(storage_error)?;
    if !valid {
        return Err(AppError::cancelled());
    }
    Ok(())
}
fn rating_name(rating: ContentRating) -> &'static str {
    match rating {
        ContentRating::Safe => "safe",
        ContentRating::Questionable => "questionable",
        ContentRating::Explicit => "explicit",
        ContentRating::Unknown => "unknown",
    }
}

fn verification_scan(
    connection: &Connection,
    session: &MirrorSession,
) -> Result<Option<i64>, AppError> {
    let scan: Option<(i64, String)> = connection
        .query_row(
            "SELECT scan_id,state FROM account_scans WHERE site=?1 AND remote_user_id=?2",
            params![
                session.account.site.name(),
                session.account.remote_user_id as i64
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage_error)?;
    if scan.as_ref().is_some_and(|(_, state)| state == "scanning") {
        return Err(AppError::new(
            "collection_busy",
            "请等待集合扫描完成或暂停后再核验单图",
        ));
    }
    Ok(scan.map(|(id, _)| id))
}

fn check_verification(connection: &Connection, token: &MirrorVerification) -> Result<(), AppError> {
    current(connection, &token.session)?;
    if verification_scan(connection, &token.session)? != token.scan_id {
        return Err(AppError::cancelled());
    }
    let revision = mirror_revision(connection, &token.session, token.post_id)?;
    if revision != token.revision {
        return Err(AppError::cancelled());
    }
    Ok(())
}

fn mirror_revision(
    connection: &Connection,
    session: &MirrorSession,
    post_id: u64,
) -> Result<Option<i64>, AppError> {
    let revision = connection.query_row(
        "SELECT observation_revision FROM account_mirror WHERE site=?1 AND remote_user_id=?2 AND post_id=?3",
        params![session.account.site.name(), session.account.remote_user_id as i64, post_id as i64],
        |row| row.get::<_, i64>(0),
    ).optional().map_err(storage_error)?;
    if revision.is_some_and(|value| value < 0) {
        return Err(corrupt());
    }
    Ok(revision)
}

/// 同步读回也记录“尚无镜像”，防止迟到响应覆盖后来创建的记录。
pub(super) fn capture_verification(
    connection: &Connection,
    session: MirrorSession,
    post_id: u64,
) -> Result<MirrorVerification, AppError> {
    if !(1..=MAX_ID).contains(&post_id) {
        return Err(invalid());
    }
    current(connection, &session)?;
    let scan_id = verification_scan(connection, &session)?;
    let revision = mirror_revision(connection, &session, post_id)?;
    Ok(MirrorVerification {
        session,
        post_id,
        revision,
        scan_id,
    })
}

/// 调用者可在队列事务中复用；未知字段保留旧值，缺记录时不凭空创建收藏。
pub(super) fn apply_verification(
    connection: &Connection,
    token: &MirrorVerification,
    state: &RemoteVoteState,
) -> Result<(), AppError> {
    apply_verification_with(connection, token, state, false)
}

/// 前置读回只能证明写入前的基准；提交许可发布时，旧镜像同步转为待核验。
pub(super) fn apply_verification_before_write(
    connection: &Connection,
    token: &MirrorVerification,
    state: &RemoteVoteState,
) -> Result<(), AppError> {
    apply_verification_with(connection, token, state, true)
}

fn apply_verification_with(
    connection: &Connection,
    token: &MirrorVerification,
    state: &RemoteVoteState,
    pending_write: bool,
) -> Result<(), AppError> {
    check_verification(connection, token)?;
    if state.account != token.session.account || state.post_id != token.post_id {
        return Err(invalid());
    }
    let Some(revision) = token.revision else {
        return Ok(());
    };
    let next_revision = revision.checked_add(1).ok_or_else(corrupt)?;
    let changed = connection.execute(
        "UPDATE account_mirror SET my_vote=COALESCE(?4,my_vote),favorite=COALESCE(?5,favorite),needs_verification=?6,observation_revision=?7
         WHERE site=?1 AND remote_user_id=?2 AND post_id=?3 AND observation_revision=?8",
        params![state.account.site.name(), state.account.remote_user_id as i64, state.post_id as i64,
            state.my_vote, state.favorite, pending_write || state.my_vote.is_none() || state.favorite.is_none(), next_revision, revision],
    ).map_err(storage_error)?;
    if changed != 1 {
        return Err(AppError::cancelled());
    }
    Ok(())
}

impl Database {
    fn attach_mirror(&mut self, account: AccountIdentity) -> Result<MirrorSession, AppError> {
        validate_account(&account)?;
        let tx = self.connection.transaction().map_err(storage_error)?;
        let generation: i64 = tx
            .query_row(
                "SELECT generation FROM account_read_sessions WHERE site=?1",
                [account.site.name()],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        let generation = generation.checked_add(1).ok_or_else(corrupt)?;
        super::sync_queue::recover(&tx, Some(account.site))?;
        tx.execute(
            "UPDATE account_scans SET state='paused' WHERE site=?1 AND state='scanning'",
            [account.site.name()],
        )
        .map_err(storage_error)?;
        tx.execute(
            "UPDATE account_read_sessions SET remote_user_id=?2,generation=?3 WHERE site=?1",
            params![
                account.site.name(),
                account.remote_user_id as i64,
                generation
            ],
        )
        .map_err(storage_error)?;
        tx.commit().map_err(storage_error)?;
        Ok(MirrorSession {
            account,
            generation,
        })
    }
    fn pause_mirror(&mut self, site: Site) -> Result<(), AppError> {
        let tx = self.connection.transaction().map_err(storage_error)?;
        super::sync_queue::recover(&tx, Some(site))?;
        tx.execute(
            "UPDATE account_read_sessions SET remote_user_id=NULL WHERE site=?1",
            [site.name()],
        )
        .map_err(storage_error)?;
        tx.execute(
            "UPDATE account_scans SET state='paused' WHERE site=?1 AND state='scanning'",
            [site.name()],
        )
        .map_err(storage_error)?;
        tx.commit().map_err(storage_error)
    }
    fn begin_mirror_scan(
        &mut self,
        session: MirrorSession,
        coverage: ScanCoverage,
    ) -> Result<MirrorScan, AppError> {
        current(&self.connection, &session)?;
        let tx = self.connection.transaction().map_err(storage_error)?;
        let known: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM account_scans WHERE site=?1 AND remote_user_id=?2 UNION SELECT 1 FROM account_mirror WHERE site=?1 AND remote_user_id=?2)",params![session.account.site.name(),session.account.remote_user_id as i64],|row|row.get(0)).map_err(storage_error)?;
        let accounts: i64 = tx.query_row("SELECT count(*) FROM (SELECT site,remote_user_id FROM account_scans UNION SELECT site,remote_user_id FROM account_mirror)",[],|row|row.get(0)).map_err(storage_error)?;
        if !known && accounts >= MAX_ACCOUNTS {
            return Err(AppError::new(
                "mirror_capacity",
                "账号镜像已达本地20账号范围上限，原镜像保留",
            ));
        }
        tx.execute(
            "DELETE FROM account_scans WHERE site=?1 AND remote_user_id=?2",
            params![
                session.account.site.name(),
                session.account.remote_user_id as i64
            ],
        )
        .map_err(storage_error)?;
        tx.execute("INSERT INTO account_scans(site,remote_user_id,generation,coverage,state) VALUES (?1,?2,?3,?4,'scanning')",params![session.account.site.name(),session.account.remote_user_id as i64,session.generation,coverage.name()]).map_err(storage_error)?;
        let id = tx.last_insert_rowid();
        tx.commit().map_err(storage_error)?;
        Ok(MirrorScan { session, id })
    }
    fn apply_mirror_batch(&mut self, batch: MirrorBatch) -> Result<ScanProgress, AppError> {
        batch.validate()?;
        current(&self.connection, &batch.scan.session)?;
        let tx = self.connection.transaction().map_err(storage_error)?;
        let account = &batch.scan.session.account;
        let valid: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM account_scans WHERE scan_id=?1 AND site=?2 AND remote_user_id=?3 AND generation=?4 AND next_page=?5 AND state='scanning')",params![batch.scan.id,account.site.name(),account.remote_user_id as i64,batch.scan.session.generation,batch.page],|row|row.get(0)).map_err(storage_error)?;
        if !valid {
            return Err(AppError::cancelled());
        }
        let mut size: i64 = tx
            .query_row(
                "SELECT count(*) FROM account_mirror WHERE site=?1 AND remote_user_id=?2",
                params![account.site.name(), account.remote_user_id as i64],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        for item in &batch.items {
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM account_mirror WHERE site=?1 AND remote_user_id=?2 AND post_id=?3)",params![account.site.name(),account.remote_user_id as i64,item.post.post_id as i64],|row|row.get(0)).map_err(storage_error)?;
            size += i64::from(!exists);
        }
        if size > MAX_MIRROR_ITEMS as i64 {
            return Err(AppError::new(
                "mirror_capacity",
                "此账号镜像超过24000条上限，本页未提交，原镜像保留",
            ));
        }
        for item in batch.items {
            let json = serde_json::to_string(&item.post).map_err(|_| invalid())?;
            tx.execute("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite,snapshot,snapshot_rating,last_scan_id,needs_verification)
                VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(site,remote_user_id,post_id) DO UPDATE SET
                my_vote=COALESCE(excluded.my_vote,account_mirror.my_vote),favorite=COALESCE(excluded.favorite,account_mirror.favorite),
                snapshot=excluded.snapshot,snapshot_rating=excluded.snapshot_rating,last_scan_id=excluded.last_scan_id,needs_verification=excluded.needs_verification,
                observation_revision=account_mirror.observation_revision+1",
                params![account.site.name(),account.remote_user_id as i64,item.post.post_id as i64,item.state.my_vote,item.state.favorite,json,rating_name(item.post.content_rating),batch.scan.id,item.state.my_vote.is_none() || item.state.favorite.is_none()]).map_err(storage_error)?;
            tx.execute(
                "INSERT OR IGNORE INTO account_scan_seen(scan_id,post_id) VALUES (?1,?2)",
                params![batch.scan.id, item.post.post_id as i64],
            )
            .map_err(storage_error)?;
        }
        let state = if !batch.has_next {
            "complete"
        } else if batch.page == MAX_SCAN_PAGES {
            "limited"
        } else {
            "scanning"
        };
        tx.execute(
            "UPDATE account_scans SET next_page=?2,state=?3 WHERE scan_id=?1",
            params![batch.scan.id, batch.page + 1, state],
        )
        .map_err(storage_error)?;
        // 只有明确无过滤、读完的扫描标记缺项；动态分页漏项也只进入待核验，不删除。
        let status = progress(&tx, batch.scan.id)?;
        if status.state == ScanState::Complete && status.coverage == ScanCoverage::Unfiltered {
            tx.execute("UPDATE account_mirror SET needs_verification=1,observation_revision=observation_revision+1 WHERE site=?1 AND remote_user_id=?2 AND (last_scan_id IS NULL OR last_scan_id<>?3)",params![account.site.name(),account.remote_user_id as i64,batch.scan.id]).map_err(storage_error)?;
        }
        tx.commit().map_err(storage_error)?;
        Ok(status)
    }
    fn begin_mirror_verification(
        &self,
        session: MirrorSession,
        post_id: u64,
    ) -> Result<MirrorVerification, AppError> {
        let token = capture_verification(&self.connection, session, post_id)?;
        if token.revision.is_none() {
            return Err(AppError::new(
                "mirror_item_missing",
                "该图片尚无此账号的镜像记录",
            ));
        }
        Ok(token)
    }
    fn verify_mirror(
        &mut self,
        token: MirrorVerification,
        state: RemoteVoteState,
    ) -> Result<(), AppError> {
        apply_verification(&self.connection, &token, &state)
    }
    fn read_mirror(
        &self,
        session: MirrorSession,
        query: MirrorQuery,
    ) -> Result<MirrorPage, AppError> {
        query.validate()?;
        current(&self.connection, &session)?;
        let filter = match query.rating {
            Rating::Safe => "safe",
            Rating::Questionable => "questionable",
            Rating::Explicit => "explicit",
            Rating::All => "all",
        };
        let mut statement = self.connection.prepare("SELECT post_id,my_vote,favorite,needs_verification,snapshot,snapshot_rating,
            EXISTS(SELECT 1 FROM account_scans s JOIN account_scan_seen seen ON seen.scan_id=s.scan_id
                WHERE s.site=?1 AND s.remote_user_id=?2 AND s.generation=?7 AND seen.post_id=account_mirror.post_id)
            FROM account_mirror WHERE site=?1 AND remote_user_id=?2 AND post_id<?3 AND (?4=0 OR favorite=1) AND (?5='all' OR snapshot_rating=?5) ORDER BY post_id DESC LIMIT ?6").map_err(storage_error)?;
        let rows = statement
            .query_map(
                params![
                    session.account.site.name(),
                    session.account.remote_user_id as i64,
                    query.before.unwrap_or(MAX_ID + 1) as i64,
                    query.favorites_only,
                    filter,
                    query.limit + 1,
                    session.generation
                ],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<i32>>(1)?,
                        row.get::<_, Option<bool>>(2)?,
                        row.get::<_, bool>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, bool>(6)?,
                    ))
                },
            )
            .map_err(storage_error)?;
        let mut items = Vec::new();
        for row in rows {
            let (
                post_id,
                my_vote,
                favorite,
                needs_verification,
                json,
                rating,
                seen_in_current_scan,
            ) = row.map_err(storage_error)?;
            if !(1..=MAX_ID as i64).contains(&post_id) {
                return Err(corrupt());
            }
            let post = json
                .map(|json| {
                    if json.len() > 131072 {
                        return Err(corrupt());
                    }
                    let post: ViewedPost = serde_json::from_str(&json).map_err(|_| corrupt())?;
                    post.validate().map_err(|_| corrupt())?;
                    if post.site != session.account.site
                        || post.post_id != post_id as u64
                        || rating_name(post.content_rating) != rating
                    {
                        return Err(corrupt());
                    }
                    Ok(post)
                })
                .transpose()?;
            if post.is_none() && rating != "unknown" {
                return Err(corrupt());
            }
            items.push(MirrorEntry {
                post_id: post_id as u64,
                my_vote,
                favorite,
                needs_verification,
                seen_in_current_scan,
                post,
            });
        }
        let more = items.len() > query.limit as usize;
        items.truncate(query.limit as usize);
        let next_before = if more {
            items.last().map(|item| item.post_id)
        } else {
            None
        };
        Ok(MirrorPage { items, next_before })
    }
    pub(super) fn mirror_action(&mut self, action: Action) -> Result<Response, AppError> {
        match action {
            Action::BeginVerification(session, post_id) => self
                .begin_mirror_verification(session, post_id)
                .map(Response::Verification),
            Action::Verify(token, state) => {
                self.verify_mirror(token, state).map(|()| Response::Paused)
            }
            Action::CheckVerification(token) => {
                check_verification(&self.connection, &token).map(|()| Response::Paused)
            }
            Action::Attach(account) => self.attach_mirror(account).map(Response::Session),
            Action::Pause(site) => self.pause_mirror(site).map(|()| Response::Paused),
            Action::Begin(session, coverage) => self
                .begin_mirror_scan(session, coverage)
                .map(Response::Scan),
            Action::Apply(batch) => self
                .apply_mirror_batch(batch)
                .map(|p| Response::Progress(Some(p))),
            Action::LimitScan(scan) => {
                check_scan(&self.connection, &scan)?;
                self.connection.execute("UPDATE account_scans SET state='limited' WHERE scan_id=?1 AND state='scanning'", [scan.id]).map_err(storage_error)?;
                progress(&self.connection, scan.id).map(|p| Response::Progress(Some(p)))
            }
            Action::ResumeScan(scan) => {
                current(&self.connection, &scan.session)?;
                // 只接受同一内存许可的有限窗口，不能恢复重启／失败暂停或越过硬上限。
                let changed = self.connection.execute(
                    "UPDATE account_scans SET state='scanning' WHERE scan_id=?1 AND site=?2 AND remote_user_id=?3 AND generation=?4 AND state='limited' AND next_page<=?5 AND (SELECT count(*) FROM account_scan_seen WHERE scan_id=?1)<?6",
                    params![scan.id,scan.session.account.site.name(),scan.session.account.remote_user_id as i64,scan.session.generation,MAX_SCAN_PAGES,MAX_MIRROR_ITEMS as i64],
                ).map_err(storage_error)?;
                if changed != 1 {
                    return Err(AppError::cancelled());
                }
                progress(&self.connection, scan.id).map(|p| Response::Progress(Some(p)))
            }
            Action::PauseScan(scan) => {
                current(&self.connection, &scan.session)?;
                let count=self.connection.execute("UPDATE account_scans SET state='paused' WHERE scan_id=?1 AND state='scanning'",[scan.id]).map_err(storage_error)?;
                if count != 1 {
                    return Err(AppError::cancelled());
                }
                Ok(Response::Paused)
            }
            Action::CheckScan(scan) => {
                check_scan(&self.connection, &scan)?;
                Ok(Response::Progress(Some(progress(
                    &self.connection,
                    scan.id,
                )?)))
            }
            Action::Read(session, query) => self.read_mirror(session, query).map(Response::Page),
            Action::Progress(session) => {
                current(&self.connection, &session)?;
                let id = self
                    .connection
                    .query_row(
                        "SELECT scan_id FROM account_scans WHERE site=?1 AND remote_user_id=?2",
                        params![
                            session.account.site.name(),
                            session.account.remote_user_id as i64
                        ],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(storage_error)?;
                Ok(Response::Progress(
                    id.map(|id| progress(&self.connection, id)).transpose()?,
                ))
            }
        }
    }
}

impl Storage {
    pub(crate) async fn check_mirror_verification(
        &self,
        token: MirrorVerification,
    ) -> Result<(), AppError> {
        match self
            .mirror_request(Action::CheckVerification(token))
            .await?
        {
            Response::Paused => Ok(()),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn begin_mirror_verification(
        &self,
        session: MirrorSession,
        post_id: u64,
    ) -> Result<MirrorVerification, AppError> {
        match self
            .mirror_request(Action::BeginVerification(session, post_id))
            .await?
        {
            Response::Verification(token) => Ok(token),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn verify_mirror(
        &self,
        token: MirrorVerification,
        state: RemoteVoteState,
    ) -> Result<(), AppError> {
        match self.mirror_request(Action::Verify(token, state)).await? {
            Response::Paused => Ok(()),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn check_mirror_scan(
        &self,
        scan: MirrorScan,
    ) -> Result<ScanProgress, AppError> {
        match self.mirror_request(Action::CheckScan(scan)).await? {
            Response::Progress(Some(progress)) => Ok(progress),
            _ => Err(corrupt()),
        }
    }
    async fn mirror_request(&self, action: Action) -> Result<Response, AppError> {
        match self.request(super::Action::Mirror(action)).await? {
            super::Response::Mirror(result) => Ok(result),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn attach_mirror(
        &self,
        account: AccountIdentity,
    ) -> Result<MirrorSession, AppError> {
        validate_account(&account)?;
        match self.mirror_request(Action::Attach(account)).await? {
            Response::Session(session) => Ok(session),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn pause_mirror(&self, site: Site) -> Result<(), AppError> {
        match self.mirror_request(Action::Pause(site)).await? {
            Response::Paused => Ok(()),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn begin_mirror_scan(
        &self,
        session: MirrorSession,
        coverage: ScanCoverage,
    ) -> Result<MirrorScan, AppError> {
        match self
            .mirror_request(Action::Begin(session, coverage))
            .await?
        {
            Response::Scan(scan) => Ok(scan),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn apply_mirror_batch(
        &self,
        batch: MirrorBatch,
    ) -> Result<ScanProgress, AppError> {
        batch.validate()?;
        match self.mirror_request(Action::Apply(batch)).await? {
            Response::Progress(Some(progress)) => Ok(progress),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn read_mirror(
        &self,
        session: MirrorSession,
        query: MirrorQuery,
    ) -> Result<MirrorPage, AppError> {
        query.validate()?;
        match self.mirror_request(Action::Read(session, query)).await? {
            Response::Page(page) => Ok(page),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn mirror_progress(
        &self,
        session: MirrorSession,
    ) -> Result<Option<ScanProgress>, AppError> {
        match self.mirror_request(Action::Progress(session)).await? {
            Response::Progress(progress) => Ok(progress),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn limit_mirror_scan(
        &self,
        scan: MirrorScan,
    ) -> Result<ScanProgress, AppError> {
        match self.mirror_request(Action::LimitScan(scan)).await? {
            Response::Progress(Some(progress)) => Ok(progress),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn pause_mirror_scan(&self, scan: MirrorScan) -> Result<(), AppError> {
        match self.mirror_request(Action::PauseScan(scan)).await? {
            Response::Paused => Ok(()),
            _ => Err(corrupt()),
        }
    }
    pub(crate) async fn resume_mirror_scan(
        &self,
        scan: MirrorScan,
    ) -> Result<ScanProgress, AppError> {
        match self.mirror_request(Action::ResumeScan(scan)).await? {
            Response::Progress(Some(progress)) => Ok(progress),
            _ => Err(corrupt()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MIGRATIONS, migrate};

    fn db() -> Database {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn account(site: Site, id: u64) -> AccountIdentity {
        AccountIdentity {
            site,
            remote_user_id: id,
        }
    }
    fn item(owner: &AccountIdentity, id: u64, rating: ContentRating) -> MirrorItem {
        MirrorItem {
            post: ViewedPost {
                site: owner.site,
                post_id: id,
                width: 800,
                height: 600,
                uploader: "投稿者".into(),
                content_rating: rating,
                aggregate_score: 81,
                tags: vec!["landscape".into()],
            },
            state: RemoteVoteState {
                account: owner.clone(),
                post_id: id,
                my_vote: Some(3),
                favorite: Some(true),
            },
        }
    }
    fn apply(
        db: &mut Database,
        scan: &MirrorScan,
        page: u32,
        has_next: bool,
        ids: &[u64],
    ) -> ScanProgress {
        db.apply_mirror_batch(MirrorBatch {
            scan: scan.clone(),
            page,
            has_next,
            items: ids
                .iter()
                .map(|&id| item(&scan.session.account, id, ContentRating::Safe))
                .collect(),
        })
        .unwrap()
    }
    fn read(db: &Database, session: &MirrorSession) -> MirrorPage {
        db.read_mirror(
            session.clone(),
            MirrorQuery {
                rating: Rating::All,
                favorites_only: false,
                before: None,
                limit: 48,
            },
        )
        .unwrap()
    }
    fn seed(db: &mut Database) -> (MirrorSession, MirrorScan) {
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(db, &scan, 1, false, &[1, 2, 3]);
        (session, scan)
    }

    #[test]
    fn single_post_verification_keeps_metadata_and_rejects_replayed_revision() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(&mut db, &scan, 1, false, &[2, 3]);
        let token = db.begin_mirror_verification(session.clone(), 1).unwrap();
        let mut state = item(&session.account, 1, ContentRating::Safe).state;
        state.my_vote = Some(0);
        state.favorite = Some(false);
        db.verify_mirror(token.clone(), state).unwrap();
        let page = read(&db, &session);
        let entry = page.items.iter().find(|i| i.post_id == 1).unwrap();
        assert_eq!(
            (entry.my_vote, entry.favorite, entry.needs_verification),
            (Some(0), Some(false), false)
        );
        assert_eq!(entry.post.as_ref().unwrap().aggregate_score, 81);
        assert_eq!(page.items.len(), 3);
        assert_eq!(
            db.verify_mirror(token, item(&session.account, 1, ContentRating::Safe).state)
                .unwrap_err()
                .code,
            "cancelled"
        );
    }

    #[test]
    fn current_scan_seen_membership_preserves_old_rows_across_partial_complete_and_new_session() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|item| item.seen_in_current_scan)
        );
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
            .unwrap();
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|item| !item.seen_in_current_scan)
        );
        apply(&mut db, &scan, 1, true, &[3]);
        db.mirror_action(Action::LimitScan(scan.clone())).unwrap();
        let rows = read(&db, &session).items;
        assert_eq!(
            rows.iter()
                .map(|item| (item.post_id, item.seen_in_current_scan))
                .collect::<Vec<_>>(),
            [(3, true), (2, false), (1, false)]
        );
        assert!(rows.iter().all(|item| item.my_vote == Some(3)
            && item.favorite == Some(true)
            && !item.needs_verification
            && item.post.is_some()));
        db.mirror_action(Action::ResumeScan(scan.clone())).unwrap();
        apply(&mut db, &scan, 2, false, &[2]);
        assert_eq!(
            read(&db, &session)
                .items
                .iter()
                .map(|item| (item.post_id, item.seen_in_current_scan))
                .collect::<Vec<_>>(),
            [(3, true), (2, true), (1, false)]
        );
        let new_session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let rows = read(&db, &new_session).items;
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|item| !item.seen_in_current_scan));
        assert!(
            db.read_mirror(
                session,
                MirrorQuery {
                    rating: Rating::All,
                    favorites_only: false,
                    before: None,
                    limit: 24
                }
            )
            .is_err()
        );
    }

    #[test]
    fn current_scan_seen_cannot_borrow_same_id_from_other_site_account_or_generation() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
            .unwrap();
        apply(&mut db, &scan, 1, true, &[3]);
        let other = db.attach_mirror(account(Site::Konachan, 101)).unwrap();
        let other_scan = db
            .begin_mirror_scan(other.clone(), ScanCoverage::Filtered)
            .unwrap();
        apply(&mut db, &other_scan, 1, false, &[2]);
        // 持久数据可有不同账号的相同代次；不能借用它的seen关系。
        db.connection.execute("INSERT INTO account_scans(site,remote_user_id,generation,coverage,state) VALUES ('yandere',202,?1,'filtered','complete')",[session.generation]).unwrap();
        let foreign = db.connection.last_insert_rowid();
        db.connection
            .execute(
                "INSERT INTO account_scan_seen(scan_id,post_id) VALUES (?1,1)",
                [foreign],
            )
            .unwrap();
        let rows = read(&db, &session).items;
        assert_eq!(
            rows.iter()
                .map(|item| (item.post_id, item.seen_in_current_scan))
                .collect::<Vec<_>>(),
            [(3, true), (2, false), (1, false)]
        );
        assert!(
            read(&db, &other)
                .items
                .iter()
                .all(|item| item.seen_in_current_scan)
        );
        db.connection
            .execute(
                "UPDATE account_scans SET generation=generation+1 WHERE scan_id=?1",
                [scan.id],
            )
            .unwrap();
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|item| !item.seen_in_current_scan)
        );
    }

    #[test]
    fn unknown_and_partial_verification_preserve_values_and_remain_pending() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        for score in [None, Some(0)] {
            let token = db.begin_mirror_verification(session.clone(), 1).unwrap();
            let mut state = item(&session.account, 1, ContentRating::Safe).state;
            state.my_vote = score;
            state.favorite = None;
            db.verify_mirror(token, state).unwrap();
            let page = read(&db, &session);
            let entry = page.items.iter().find(|i| i.post_id == 1).unwrap();
            assert_eq!(entry.my_vote, Some(score.unwrap_or(3)));
            assert_eq!(entry.favorite, Some(true));
            assert!(entry.needs_verification);
        }
    }

    #[test]
    fn scanning_and_new_scan_invalidate_single_post_permissions() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let token = db.begin_mirror_verification(session.clone(), 1).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        assert_eq!(
            db.begin_mirror_verification(session.clone(), 1)
                .unwrap_err()
                .code,
            "collection_busy"
        );
        assert!(
            db.verify_mirror(
                token.clone(),
                item(&session.account, 1, ContentRating::Safe).state
            )
            .is_err()
        );
        apply(&mut db, &scan, 1, false, &[2]);
        // 即使新扫描未返回此图，扫描ID和缺项修订也令旧许可失效。
        assert_eq!(
            db.verify_mirror(token, item(&session.account, 1, ContentRating::Safe).state)
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert!(
            read(&db, &session)
                .items
                .iter()
                .find(|i| i.post_id == 1)
                .unwrap()
                .needs_verification
        );
    }

    #[test]
    fn verification_identity_missing_items_and_restart_fail_without_changes() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        for id in [0, MAX_ID + 1, 99] {
            assert!(db.begin_mirror_verification(session.clone(), id).is_err());
        }
        let token = db.begin_mirror_verification(session.clone(), 1).unwrap();
        for owner in [account(Site::Konachan, 101), account(Site::Yandere, 202)] {
            assert!(
                db.verify_mirror(token.clone(), item(&owner, 1, ContentRating::Safe).state)
                    .is_err()
            );
        }
        assert!(
            db.verify_mirror(
                token.clone(),
                item(&session.account, 2, ContentRating::Safe).state
            )
            .is_err()
        );
        recover(&mut db.connection).unwrap();
        let new = db.attach_mirror(session.account.clone()).unwrap();
        assert_eq!(
            db.verify_mirror(token, item(&session.account, 1, ContentRating::Safe).state)
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert!(
            read(&db, &new)
                .items
                .iter()
                .all(|i| i.my_vote == Some(3) && !i.needs_verification)
        );
    }

    #[test]
    fn revision_migration_preserves_existing_mirror_and_known_state() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..10]).unwrap();
        connection.execute("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',101,1,3,1)", []).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut db = Database { connection };
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let token = db.begin_mirror_verification(session.clone(), 1).unwrap();
        assert_eq!(token.revision, Some(0));
        let page = read(&db, &session);
        assert_eq!(
            (page.items[0].my_vote, page.items[0].favorite),
            (Some(3), Some(true))
        );
        assert!(page.items[0].needs_verification);
        assert!(page.items[0].post.is_none());
        db.verify_mirror(token, item(&session.account, 1, ContentRating::Safe).state)
            .unwrap();
        assert!(!read(&db, &session).items[0].needs_verification);
    }

    #[test]
    fn pages_are_ordered_atomic_and_deduplicate_across_pages() {
        let mut db = db();
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(&mut db, &scan, 1, true, &[1, 2]);
        for page in [1, 3] {
            assert_eq!(
                db.apply_mirror_batch(MirrorBatch {
                    scan: scan.clone(),
                    page,
                    has_next: false,
                    items: vec![item(&session.account, 4, ContentRating::Safe)]
                })
                .unwrap_err()
                .code,
                "cancelled"
            );
        }
        let progress = apply(&mut db, &scan, 2, false, &[2, 3]);
        assert_eq!(progress.seen, 3);
        assert_eq!(progress.next_page, 3);
        assert_eq!(progress.state, ScanState::Complete);
        assert_eq!(
            read(&db, &session)
                .items
                .iter()
                .map(|i| i.post_id)
                .collect::<Vec<_>>(),
            vec![3, 2, 1]
        );
        assert!(
            db.apply_mirror_batch(MirrorBatch {
                scan,
                page: 3,
                has_next: false,
                items: vec![]
            })
            .is_err()
        );
    }

    #[test]
    fn only_complete_unfiltered_scan_marks_missing_and_never_deletes() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let filtered = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
            .unwrap();
        apply(&mut db, &filtered, 1, false, &[1]);
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|i| !i.needs_verification)
        );
        let interrupted = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(&mut db, &interrupted, 1, true, &[1]);
        db.mirror_action(Action::PauseScan(interrupted)).unwrap();
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|i| !i.needs_verification)
        );
        let full = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(&mut db, &full, 1, false, &[1]);
        let page = read(&db, &session);
        assert_eq!(page.items.len(), 3);
        assert!(
            page.items
                .iter()
                .filter(|i| i.post_id != 1)
                .all(|i| i.needs_verification && i.favorite == Some(true))
        );
        let next = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(&mut db, &next, 1, false, &[2]);
        assert!(
            !read(&db, &session)
                .items
                .iter()
                .find(|i| i.post_id == 2)
                .unwrap()
                .needs_verification
        );
    }

    #[test]
    fn unknown_observation_preserves_known_vote_but_confirmed_zero_updates() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
            .unwrap();
        let mut unknown = item(&session.account, 1, ContentRating::Unknown);
        unknown.state.my_vote = None;
        unknown.state.favorite = None;
        let mut zero = item(&session.account, 2, ContentRating::Safe);
        zero.state.my_vote = Some(0);
        zero.state.favorite = Some(false);
        db.apply_mirror_batch(MirrorBatch {
            scan,
            page: 1,
            has_next: false,
            items: vec![unknown, zero],
        })
        .unwrap();
        let page = read(&db, &session);
        let unknown = page.items.iter().find(|i| i.post_id == 1).unwrap();
        assert_eq!((unknown.my_vote, unknown.favorite), (Some(3), Some(true)));
        assert!(unknown.needs_verification);
        let zero = page.items.iter().find(|i| i.post_id == 2).unwrap();
        assert_eq!((zero.my_vote, zero.favorite), (Some(0), Some(false)));
        assert!(!zero.needs_verification);
    }

    #[test]
    fn accounts_sites_and_generations_are_isolated() {
        let mut db = db();
        let (old, old_scan) = seed(&mut db);
        let other = db.attach_mirror(account(Site::Yandere, 202)).unwrap();
        let other_site = db.attach_mirror(account(Site::Konachan, 101)).unwrap();
        assert!(read(&db, &other).items.is_empty());
        assert!(read(&db, &other_site).items.is_empty());
        assert!(
            db.read_mirror(
                old.clone(),
                MirrorQuery {
                    rating: Rating::All,
                    favorites_only: false,
                    before: None,
                    limit: 1
                }
            )
            .is_err()
        );
        assert!(
            db.apply_mirror_batch(MirrorBatch {
                scan: old_scan,
                page: 2,
                has_next: false,
                items: vec![]
            })
            .is_err()
        );
        let restored = db.attach_mirror(old.account).unwrap();
        assert_eq!(read(&db, &restored).items.len(), 3);
        db.pause_mirror(Site::Yandere).unwrap();
        assert!(read(&db, &other_site).items.is_empty());
    }

    #[test]
    fn new_scan_invalidates_old_scan_without_erasing_mirror() {
        let mut db = db();
        let (session, old) = seed(&mut db);
        let new = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        assert_ne!(old.id, new.id);
        assert!(db.mirror_action(Action::CheckScan(old.clone())).is_err());
        assert!(db.mirror_action(Action::PauseScan(old)).is_err());
        assert!(db.mirror_action(Action::CheckScan(new)).is_ok());
        assert_eq!(read(&db, &session).items.len(), 3);
    }

    #[test]
    fn restart_revokes_permission_pauses_scan_and_restarts_from_page_one() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        apply(&mut db, &scan, 1, true, &[1]);
        recover(&mut db.connection).unwrap();
        assert!(db.mirror_action(Action::CheckScan(scan.clone())).is_err());
        assert_eq!(
            progress(&db.connection, scan.id).unwrap().state,
            ScanState::Paused
        );
        let fresh = db.attach_mirror(session.account).unwrap();
        assert_eq!(read(&db, &fresh).items.len(), 3);
        let restarted = db
            .begin_mirror_scan(fresh, ScanCoverage::Unfiltered)
            .unwrap();
        assert_eq!(progress(&db.connection, restarted.id).unwrap().next_page, 1);
        assert_eq!(progress(&db.connection, restarted.id).unwrap().seen, 0);
    }

    #[test]
    fn rating_keyset_and_favorite_filters_keep_unknown_out_of_safe() {
        let mut db = db();
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        let mut items = vec![
            item(&session.account, 1, ContentRating::Safe),
            item(&session.account, 2, ContentRating::Unknown),
            item(&session.account, 3, ContentRating::Questionable),
            item(&session.account, 4, ContentRating::Explicit),
        ];
        items[3].state.favorite = Some(false);
        db.apply_mirror_batch(MirrorBatch {
            scan,
            page: 1,
            has_next: false,
            items,
        })
        .unwrap();
        let page = db
            .read_mirror(
                session.clone(),
                MirrorQuery {
                    rating: Rating::All,
                    favorites_only: true,
                    before: None,
                    limit: 2,
                },
            )
            .unwrap();
        assert_eq!(
            page.items.iter().map(|i| i.post_id).collect::<Vec<_>>(),
            vec![3, 2]
        );
        assert_eq!(page.next_before, Some(2));
        let page = db
            .read_mirror(
                session.clone(),
                MirrorQuery {
                    rating: Rating::All,
                    favorites_only: true,
                    before: page.next_before,
                    limit: 2,
                },
            )
            .unwrap();
        assert_eq!(page.items[0].post_id, 1);
        assert_eq!(page.next_before, None);
        for (rating, id) in [
            (Rating::Safe, 1),
            (Rating::Questionable, 3),
            (Rating::Explicit, 4),
        ] {
            let page = db
                .read_mirror(
                    session.clone(),
                    MirrorQuery {
                        rating,
                        favorites_only: false,
                        before: None,
                        limit: 48,
                    },
                )
                .unwrap();
            assert_eq!(page.items.len(), 1);
            assert_eq!(page.items[0].post_id, id);
        }
    }

    #[test]
    fn legacy_migration_preserves_private_records_and_unknown_snapshot() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..9]).unwrap();
        connection.execute_batch("INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',101,1,3,1);
            INSERT INTO downloads(site,post_id,destination,state) VALUES ('yandere',1,'local-file','completed');
            INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,state) VALUES ('yandere',101,1,0,'pending');").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut db = Database { connection };
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let entry = read(&db, &session).items.remove(0);
        assert_eq!((entry.my_vote, entry.favorite), (Some(3), Some(true)));
        assert!(entry.post.is_none() && entry.needs_verification);
        for table in ["downloads", "sync_operations"] {
            let count: i64 = db
                .connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, 1);
        }
        assert!(
            db.read_mirror(
                session,
                MirrorQuery {
                    rating: Rating::Safe,
                    favorites_only: true,
                    before: None,
                    limit: 48
                }
            )
            .unwrap()
            .items
            .is_empty()
        );
    }

    #[test]
    fn invalid_page_identity_duplicates_and_metadata_do_not_commit() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        let mut invalid_item = item(&session.account, 4, ContentRating::Safe);
        invalid_item.state.account.remote_user_id = 202;
        let mut wrong_site = item(&session.account, 4, ContentRating::Safe);
        wrong_site.post.site = Site::Konachan;
        let mut wrong_id = item(&session.account, 4, ContentRating::Safe);
        wrong_id.state.post_id = 5;
        let mut wrong_metadata = item(&session.account, 4, ContentRating::Safe);
        wrong_metadata.post.width = 0;
        let mut oversized = item(&session.account, 4, ContentRating::Safe);
        oversized.post.uploader = "x".repeat(131073);
        for items in [
            vec![invalid_item],
            vec![wrong_site],
            vec![wrong_id],
            vec![wrong_metadata],
            vec![oversized],
            vec![
                item(&session.account, 4, ContentRating::Safe),
                item(&session.account, 4, ContentRating::Safe),
            ],
            (4..53)
                .map(|id| item(&session.account, id, ContentRating::Safe))
                .collect(),
            (4..52)
                .map(|id| {
                    let mut entry = item(&session.account, id, ContentRating::Safe);
                    entry.post.tags = vec!["\\".repeat(32768)];
                    entry
                })
                .collect(),
        ] {
            assert_eq!(
                db.apply_mirror_batch(MirrorBatch {
                    scan: scan.clone(),
                    page: 1,
                    has_next: false,
                    items
                })
                .unwrap_err()
                .code,
                "collection_contract"
            );
            assert_eq!(progress(&db.connection, scan.id).unwrap().next_page, 1);
            assert_eq!(read(&db, &session).items.len(), 3);
        }
        for page in [0, 1001] {
            assert!(
                db.apply_mirror_batch(MirrorBatch {
                    scan: scan.clone(),
                    page,
                    has_next: false,
                    items: vec![]
                })
                .is_err()
            );
        }
    }

    #[test]
    fn storage_failure_rolls_back_entire_page_and_scan_cursor() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        db.connection.execute_batch("CREATE TRIGGER fail_second BEFORE INSERT ON account_mirror WHEN NEW.post_id=5 BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(
            db.apply_mirror_batch(MirrorBatch {
                scan: scan.clone(),
                page: 1,
                has_next: false,
                items: vec![
                    item(&session.account, 4, ContentRating::Safe),
                    item(&session.account, 5, ContentRating::Safe)
                ]
            })
            .is_err()
        );
        let p = progress(&db.connection, scan.id).unwrap();
        assert_eq!((p.next_page, p.seen), (1, 0));
        assert_eq!(p.state, ScanState::Scanning);
        assert_eq!(read(&db, &session).items.len(), 3);
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|i| !i.needs_verification)
        );
    }

    #[test]
    fn item_and_account_capacity_reject_whole_changes_and_preserve_records() {
        let mut db = db();
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        db.connection.execute("WITH RECURSIVE ids(id) AS (VALUES(1) UNION ALL SELECT id+1 FROM ids WHERE id<?1)
            INSERT INTO account_mirror(site,remote_user_id,post_id,favorite) SELECT 'yandere',101,id,1 FROM ids", [MAX_MIRROR_ITEMS as i64]).unwrap();
        assert_eq!(
            db.apply_mirror_batch(MirrorBatch {
                scan: scan.clone(),
                page: 1,
                has_next: false,
                items: vec![
                    item(&session.account, 1, ContentRating::Safe),
                    item(
                        &session.account,
                        MAX_MIRROR_ITEMS as u64 + 1,
                        ContentRating::Safe
                    )
                ]
            })
            .unwrap_err()
            .code,
            "mirror_capacity"
        );
        assert_eq!(progress(&db.connection, scan.id).unwrap().seen, 0);
        assert!(read(&db, &session).items.iter().all(|i| i.post.is_none()));
        for id in 1..20 {
            let other = db.attach_mirror(account(Site::Konachan, id)).unwrap();
            db.begin_mirror_scan(other, ScanCoverage::Unfiltered)
                .unwrap();
        }
        let extra = db.attach_mirror(account(Site::Konachan, 20)).unwrap();
        assert_eq!(
            db.begin_mirror_scan(extra, ScanCoverage::Unfiltered)
                .unwrap_err()
                .code,
            "mirror_capacity"
        );
        // 已存在账号仍可重扫，不会为了容量删除其他账号。
        db.begin_mirror_scan(session, ScanCoverage::Unfiltered)
            .unwrap();
    }

    #[test]
    fn reading_past_previous_9984_boundary_commits_whole_page_without_dropping_old_records() {
        let mut db = db();
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
            .unwrap();
        db.connection.execute_batch("WITH RECURSIVE ids(id) AS (VALUES(1) UNION ALL SELECT id+1 FROM ids WHERE id<9984)
            INSERT INTO account_mirror(site,remote_user_id,post_id,favorite) SELECT 'yandere',101,id,1 FROM ids;").unwrap();
        db.connection.execute("INSERT INTO account_scan_seen(scan_id,post_id) SELECT ?1,post_id FROM account_mirror", [scan.id]).unwrap();
        db.connection
            .execute(
                "UPDATE account_scans SET next_page=417 WHERE scan_id=?1",
                [scan.id],
            )
            .unwrap();
        let items = (9985..=10008)
            .rev()
            .map(|id| item(&session.account, id, ContentRating::Safe))
            .collect();
        let result = db
            .apply_mirror_batch(MirrorBatch {
                scan: scan.clone(),
                page: 417,
                has_next: true,
                items,
            })
            .unwrap();
        assert_eq!((result.seen, result.next_page), (10008, 418));
        assert_eq!(result.state, ScanState::Scanning);
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM account_mirror", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            10008
        );
        assert_eq!(
            db.connection
                .query_row(
                    "SELECT count(*) FROM account_mirror WHERE post_id<=9984 AND snapshot IS NULL",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            9984
        );
        assert_eq!(
            db.connection
                .query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }

    #[test]
    fn page_limit_is_not_completion_or_missing_verification() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Unfiltered)
            .unwrap();
        db.connection
            .execute(
                "UPDATE account_scans SET next_page=1000 WHERE scan_id=?1",
                [scan.id],
            )
            .unwrap();
        let p = apply(&mut db, &scan, 1000, true, &[1]);
        assert_eq!(p.state, ScanState::Limited);
        assert_eq!(p.next_page, 1001);
        assert!(
            read(&db, &session)
                .items
                .iter()
                .all(|i| !i.needs_verification)
        );
    }

    #[test]
    fn resume_only_same_live_limited_scan_preserves_cursor_and_seen_without_replay() {
        let mut db = db();
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let scan = db
            .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
            .unwrap();
        apply(&mut db, &scan, 1, true, &[10, 9]);
        db.mirror_action(Action::LimitScan(scan.clone())).unwrap();
        let resumed = db.mirror_action(Action::ResumeScan(scan.clone())).unwrap();
        let Response::Progress(Some(resumed)) = resumed else {
            panic!("缺少扫描进度")
        };
        assert_eq!((resumed.next_page, resumed.seen), (2, 2));
        assert_eq!(resumed.state, ScanState::Scanning);
        assert_eq!(resumed.coverage, ScanCoverage::Filtered);
        assert!(db.mirror_action(Action::ResumeScan(scan.clone())).is_err());
        let done = apply(&mut db, &scan, 2, false, &[8]);
        assert_eq!((done.next_page, done.seen), (3, 3));
        assert_eq!(done.state, ScanState::Complete);
        assert!(db.mirror_action(Action::ResumeScan(scan)).is_err());
        assert_eq!(read(&db, &session).items.len(), 3);
    }

    #[test]
    fn resume_rejects_paused_replaced_restarted_and_hard_page_limit() {
        for kind in ["paused", "replaced", "restarted", "page_limit"] {
            let mut db = db();
            let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
            let scan = db
                .begin_mirror_scan(session.clone(), ScanCoverage::Filtered)
                .unwrap();
            apply(&mut db, &scan, 1, true, &[10]);
            db.mirror_action(Action::LimitScan(scan.clone())).unwrap();
            match kind {
                "paused" => {
                    db.connection
                        .execute("UPDATE account_scans SET state='paused'", [])
                        .unwrap();
                }
                "replaced" => {
                    db.begin_mirror_scan(session, ScanCoverage::Filtered)
                        .unwrap();
                }
                "restarted" => {
                    db.attach_mirror(account(Site::Yandere, 101)).unwrap();
                }
                "page_limit" => {
                    db.connection
                        .execute("UPDATE account_scans SET next_page=1001", [])
                        .unwrap();
                }
                _ => unreachable!(),
            }
            assert!(
                db.mirror_action(Action::ResumeScan(scan)).is_err(),
                "{kind}"
            );
            assert_eq!(
                db.connection
                    .query_row("SELECT count(*) FROM account_mirror", [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                1
            );
        }
    }

    #[test]
    fn corrupt_snapshot_errors_preserve_rows_and_query_bounds_are_checked() {
        let mut db = db();
        let (session, _) = seed(&mut db);
        db.connection
            .execute(
                "UPDATE account_mirror SET snapshot='broken' WHERE post_id=1",
                [],
            )
            .unwrap();
        assert_eq!(
            db.read_mirror(
                session.clone(),
                MirrorQuery {
                    rating: Rating::All,
                    favorites_only: false,
                    before: None,
                    limit: 48
                }
            )
            .unwrap_err()
            .code,
            "storage_contract"
        );
        for (before, limit) in [(None, 0), (None, 49), (Some(0), 1), (Some(MAX_ID + 1), 1)] {
            assert_eq!(
                db.read_mirror(
                    session.clone(),
                    MirrorQuery {
                        rating: Rating::All,
                        favorites_only: false,
                        before,
                        limit
                    }
                )
                .unwrap_err()
                .code,
                "collection_contract"
            );
        }
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM account_mirror", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert!(
            db.attach_mirror(account(Site::Yandere, MAX_ID + 1))
                .is_err()
        );
    }
}
