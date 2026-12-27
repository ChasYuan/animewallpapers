//! 私有账号会话与镜像核验支撑。没有认证／网络／源站写入；保留表结构与同步队列核验钩子。
use super::{Database, Storage, storage_error};
use crate::auth::{AccountIdentity, RemoteVoteState};
use crate::core::{AppError, Site};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;

// 与现有1000页×24条生产读取窗口匹配；保留 ReadStatus 限额字段兼容。
pub const MAX_MIRROR_ITEMS: usize = 24_000;
pub const MAX_SCAN_PAGES: u32 = 1000;
const MAX_ID: u64 = 9_007_199_254_740_991;

#[derive(Clone, Debug)]
pub struct MirrorSession {
    pub(super) account: AccountIdentity,
    generation: i64,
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

pub(crate) enum Action {
    Attach(AccountIdentity),
    Pause(Site),
    Progress(MirrorSession),
}
#[derive(Debug)]
pub(crate) enum Response {
    Session(MirrorSession),
    Paused,
    Progress(Option<ScanProgress>),
}

fn invalid() -> AppError {
    AppError::new(
        "collection_contract",
        "集合身份、元数据、分页或资源范围不符合契约",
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

pub(super) fn recover(connection: &mut Connection) -> Result<(), AppError> {
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage_error)?;
    tx.execute(
        "UPDATE account_scans SET state='paused' WHERE state='scanning'",
        [],
    )
    .map_err(storage_error)?;
    // 每次打开都撤销持久许可；库中的账号ID不代表仍已认证。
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
    let (state, coverage, next_page, seen): (String, String, u32, i64) = connection
        .query_row(
            "SELECT state,coverage,next_page,(SELECT count(*) FROM account_scan_seen WHERE scan_id=?1) FROM account_scans WHERE scan_id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(storage_error)?;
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
    let revision = connection
        .query_row(
            "SELECT observation_revision FROM account_mirror WHERE site=?1 AND remote_user_id=?2 AND post_id=?3",
            params![
                session.account.site.name(),
                session.account.remote_user_id as i64,
                post_id as i64
            ],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(storage_error)?;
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
        params![
            state.account.site.name(),
            state.account.remote_user_id as i64,
            state.post_id as i64,
            state.my_vote,
            state.favorite,
            pending_write || state.my_vote.is_none() || state.favorite.is_none(),
            next_revision,
            revision
        ],
    ).map_err(storage_error)?;
    if changed != 1 {
        return Err(AppError::cancelled());
    }
    Ok(())
}

impl Database {
    fn attach_mirror(&mut self, account: AccountIdentity) -> Result<MirrorSession, AppError> {
        validate_account(&account)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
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
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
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

    pub(super) fn mirror_action(&mut self, action: Action) -> Result<Response, AppError> {
        match action {
            Action::Attach(account) => self.attach_mirror(account).map(Response::Session),
            Action::Pause(site) => self.pause_mirror(site).map(|()| Response::Paused),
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

    pub(crate) async fn mirror_progress(
        &self,
        session: MirrorSession,
    ) -> Result<Option<ScanProgress>, AppError> {
        match self.mirror_request(Action::Progress(session)).await? {
            Response::Progress(progress) => Ok(progress),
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

    #[test]
    fn attach_pause_and_recover_revoke_old_sessions_and_pause_legacy_scans() {
        let mut db = db();
        let yandere = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let konachan = db.attach_mirror(account(Site::Konachan, 202)).unwrap();
        db.connection
            .execute(
                "INSERT INTO account_scans(site,remote_user_id,generation,coverage,state) VALUES ('yandere',101,?1,'filtered','scanning')",
                [yandere.generation],
            )
            .unwrap();
        db.pause_mirror(Site::Yandere).unwrap();
        assert!(current(&db.connection, &yandere).is_err());
        assert!(current(&db.connection, &konachan).is_ok());
        let state: String = db
            .connection
            .query_row(
                "SELECT state FROM account_scans WHERE site='yandere' AND remote_user_id=101",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "paused");
        recover(&mut db.connection).unwrap();
        assert!(current(&db.connection, &konachan).is_err());
    }

    #[test]
    fn verification_hooks_update_existing_mirror_row_and_ignore_missing_row() {
        let mut db = db();
        let session = db.attach_mirror(account(Site::Yandere, 101)).unwrap();
        let missing = capture_verification(&db.connection, session.clone(), 99).unwrap();
        apply_verification(
            &db.connection,
            &missing,
            &RemoteVoteState {
                account: account(Site::Yandere, 101),
                post_id: 99,
                my_vote: Some(3),
                favorite: Some(true),
            },
        )
        .unwrap();
        let count: i64 = db
            .connection
            .query_row("SELECT count(*) FROM account_mirror", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);

        db.connection
            .execute(
                "INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite,needs_verification) VALUES ('yandere',101,42,0,0,0)",
                [],
            )
            .unwrap();
        let before_write = capture_verification(&db.connection, session.clone(), 42).unwrap();
        apply_verification_before_write(
            &db.connection,
            &before_write,
            &RemoteVoteState {
                account: account(Site::Yandere, 101),
                post_id: 42,
                my_vote: Some(0),
                favorite: Some(false),
            },
        )
        .unwrap();
        // 同 token 不可二次复用（observation_revision 已递增）。
        assert_eq!(
            apply_verification(
                &db.connection,
                &before_write,
                &RemoteVoteState {
                    account: account(Site::Yandere, 101),
                    post_id: 42,
                    my_vote: Some(3),
                    favorite: Some(true),
                },
            )
            .unwrap_err()
            .code,
            "cancelled"
        );
        let after = capture_verification(&db.connection, session, 42).unwrap();
        apply_verification(
            &db.connection,
            &after,
            &RemoteVoteState {
                account: account(Site::Yandere, 101),
                post_id: 42,
                my_vote: Some(3),
                favorite: Some(true),
            },
        )
        .unwrap();
        let row: (Option<i32>, Option<bool>, bool) = db
            .connection
            .query_row(
                "SELECT my_vote,favorite,needs_verification FROM account_mirror WHERE post_id=42",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, (Some(3), Some(true), false));
    }
}
