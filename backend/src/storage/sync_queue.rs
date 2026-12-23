//! 同步队列的离线持久层，不包含HTTP、IPC或生产写回入口。
//! 会话许可仅用于隔离本地记录，不授予源站写权限；评分范围由未来Provider核验。
use super::{
    Database, Storage,
    mirror::{self, MirrorSession},
    storage_error,
};
use crate::{
    auth::RemoteVoteState,
    core::{AppError, Site},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

const MAX_ID: u64 = 9_007_199_254_740_991;
const MAX_ACCOUNT_OPERATIONS: i64 = 1000;
const MAX_OPERATIONS: i64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncState {
    Pending,
    Submitting,
    Unknown,
    Confirmed,
    Failed,
    Conflict,
    Paused,
}
impl SyncState {
    fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "pending" => Ok(Self::Pending),
            "submitting" => Ok(Self::Submitting),
            "unknown" => Ok(Self::Unknown),
            "confirmed" => Ok(Self::Confirmed),
            "failed" => Ok(Self::Failed),
            "conflict" => Ok(Self::Conflict),
            "paused" => Ok(Self::Paused),
            _ => Err(corrupt()),
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOperation {
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub operation_id: i64,
    pub post_id: u64,
    pub target_vote: i32,
    pub base_vote: Option<i32>,
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub revision: i64,
    pub state: SyncState,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPage {
    pub items: Vec<SyncOperation>,
    #[serde(serialize_with = "super::ipc_integer::serialize_option")]
    pub next_after: Option<i64>,
}

/// 只审阅当前账号已确认的历史；私有令牌不可由IPC声明或序列化数据构造。
#[derive(Debug)]
pub struct SyncHistoryReview {
    session: MirrorSession,
    page: SyncPage,
}
impl SyncHistoryReview {
    pub fn page(&self) -> &SyncPage {
        &self.page
    }
    pub fn site(&self) -> Site {
        self.session.account.site
    }
}

/// 读回前生成的不可反序列化令牌；目标合并、切账号或另一回执使它失效。
#[derive(Clone, Debug)]
pub struct SyncProbe {
    session: MirrorSession,
    operation: SyncOperation,
    mirror: mirror::MirrorVerification,
}
impl SyncProbe {
    pub fn operation(&self) -> &SyncOperation {
        &self.operation
    }
}
/// 先持久化submitting才返回；丢失此回执也必须在重启后按未知结果恢复。
#[derive(Debug)]
pub struct SyncSubmission {
    session: MirrorSession,
    operation: SyncOperation,
}
impl SyncSubmission {
    pub fn operation(&self) -> &SyncOperation {
        &self.operation
    }
}
#[derive(Debug)]
pub enum SyncDecision {
    Submit(SyncSubmission),
    Confirmed,
    Conflict,
    Unknown,
    RetryRequired,
}

pub(crate) enum Action {
    Enqueue(MirrorSession, u64, i32, i32),
    Page(MirrorSession, Option<i64>, u32),
    UnresolvedPage(MirrorSession, Option<i64>, u32),
    PostPage(MirrorSession, u64, Option<i64>, u32, bool),
    ReadbackRequired(MirrorSession, u64),
    ReviewHistory(MirrorSession, Option<i64>, u32),
    ClearHistory(SyncHistoryReview),
    Probe(MirrorSession, i64),
    Reconcile(SyncProbe, RemoteVoteState),
    Inspect(SyncProbe, RemoteVoteState),
    Abandon(SyncProbe),
    Submitted(SyncSubmission),
}
#[derive(Debug)]
pub(crate) enum Response {
    Operation(SyncOperation),
    Page(SyncPage),
    ReadbackRequired(bool),
    History(SyncHistoryReview),
    Cleared(u32),
    Probe(SyncProbe),
    Decision(SyncDecision),
    Saved,
}

fn invalid() -> AppError {
    AppError::new("invalid_input", "同步队列参数无效")
}
fn corrupt() -> AppError {
    AppError::new("storage_contract", "同步队列结构无效，原记录已保留")
}
fn busy() -> AppError {
    AppError::new("sync_unresolved", "此图提交结果尚未核验，请先读取源站状态")
}
fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, i64, i32, Option<i32>, i64, String)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}
fn decode(raw: (i64, i64, i32, Option<i32>, i64, String)) -> Result<SyncOperation, AppError> {
    let (operation_id, post_id, target_vote, base_vote, revision, state) = raw;
    if operation_id <= 0 || !(1..=MAX_ID as i64).contains(&post_id) || revision < 0 {
        return Err(corrupt());
    }
    Ok(SyncOperation {
        operation_id,
        post_id: post_id as u64,
        target_vote,
        base_vote,
        revision,
        state: SyncState::parse(&state)?,
    })
}
fn get(
    connection: &Connection,
    session: &MirrorSession,
    id: i64,
) -> Result<SyncOperation, AppError> {
    mirror::current(connection, session)?;
    if id <= 0 {
        return Err(invalid());
    }
    let raw = connection.query_row(
        "SELECT operation_id,post_id,target_vote,base_vote,revision,state FROM sync_operations WHERE operation_id=?1 AND site=?2 AND remote_user_id=?3",
        params![id, session.account.site.name(), session.account.remote_user_id as i64], row,
    ).optional().map_err(storage_error)?.ok_or_else(AppError::cancelled)?;
    decode(raw)
}
fn matches(
    connection: &Connection,
    session: &MirrorSession,
    old: &SyncOperation,
) -> Result<(), AppError> {
    let found = get(connection, session, old.operation_id)?;
    if found.revision != old.revision || found.state != old.state {
        return Err(AppError::cancelled());
    }
    Ok(())
}
fn transition(connection: &Connection, old: &SyncOperation, state: &str) -> Result<(), AppError> {
    let revision = old.revision.checked_add(1).ok_or_else(corrupt)?;
    let changed = connection
        .execute(
            "UPDATE sync_operations SET state=?1,revision=?2 WHERE operation_id=?3 AND revision=?4",
            params![state, revision, old.operation_id, old.revision],
        )
        .map_err(storage_error)?;
    if changed != 1 {
        return Err(AppError::cancelled());
    }
    Ok(())
}

/// 退出／换账号与启动都暂停未发送记录；可能发送过的记录永不降为pending。
pub(super) fn recover(connection: &Connection, site: Option<Site>) -> Result<(), AppError> {
    if connection.is_autocommit() {
        let tx = connection.unchecked_transaction().map_err(storage_error)?;
        recover_with(&tx, site)?;
        tx.commit().map_err(storage_error)
    } else {
        // 认证／退出已持有镜像事务，错误由其调用者统一回滚。
        recover_with(connection, site)
    }
}

fn recover_with(connection: &Connection, site: Option<Site>) -> Result<(), AppError> {
    // 兼容旧程序留下的未知写入；只标记既有同账号／同图镜像，不创建或删除收藏。
    // 按是否指定站点拆分 SQL，让 SQLite 稳定命中 sync_operations_state_site 索引。
    match site {
        Some(site) => {
            connection
                .execute(
                    "UPDATE account_mirror SET needs_verification=1,observation_revision=observation_revision+1
                     WHERE needs_verification=0 AND site=?1 AND EXISTS (
                       SELECT 1 FROM sync_operations AS operation
                       WHERE operation.site=account_mirror.site AND operation.remote_user_id=account_mirror.remote_user_id
                         AND operation.post_id=account_mirror.post_id AND operation.state IN ('submitting','unknown'))",
                    [site.name()],
                )
                .map_err(storage_error)?;
            connection
                .execute(
                    "UPDATE sync_operations SET state=CASE state WHEN 'submitting' THEN 'unknown' ELSE 'paused' END,revision=revision+1
                     WHERE state IN ('pending','submitting') AND site=?1",
                    [site.name()],
                )
                .map_err(storage_error)?;
        }
        None => {
            connection
                .execute(
                    "UPDATE account_mirror SET needs_verification=1,observation_revision=observation_revision+1
                     WHERE needs_verification=0 AND EXISTS (
                       SELECT 1 FROM sync_operations AS operation
                       WHERE operation.site=account_mirror.site AND operation.remote_user_id=account_mirror.remote_user_id
                         AND operation.post_id=account_mirror.post_id AND operation.state IN ('submitting','unknown'))",
                    [],
                )
                .map_err(storage_error)?;
            connection
                .execute(
                    "UPDATE sync_operations SET state=CASE state WHEN 'submitting' THEN 'unknown' ELSE 'paused' END,revision=revision+1
                     WHERE state IN ('pending','submitting')",
                    [],
                )
                .map_err(storage_error)?;
        }
    }
    Ok(())
}

impl Database {
    fn enqueue_sync(
        &mut self,
        session: MirrorSession,
        post_id: u64,
        target: i32,
        base: i32,
    ) -> Result<SyncOperation, AppError> {
        mirror::current(&self.connection, &session)?;
        if !(1..=MAX_ID).contains(&post_id) {
            return Err(invalid());
        }
        let tx = self.connection.transaction().map_err(storage_error)?;
        let active: Vec<_> = {
            let mut statement = tx.prepare("SELECT operation_id,post_id,target_vote,base_vote,revision,state FROM sync_operations WHERE site=?1 AND remote_user_id=?2 AND post_id=?3 AND state IN ('pending','paused','submitting','unknown') ORDER BY operation_id LIMIT 2").map_err(storage_error)?;
            statement
                .query_map(
                    params![
                        session.account.site.name(),
                        session.account.remote_user_id as i64,
                        post_id as i64
                    ],
                    row,
                )
                .map_err(storage_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(storage_error)?
        };
        // 历史库可能包含多个未决同图操作，不猜哪条可删除或重放。
        if active.len() > 1 {
            return Err(corrupt());
        }
        let id = if let Some(raw) = active.into_iter().next() {
            let old = decode(raw)?;
            if matches!(old.state, SyncState::Submitting | SyncState::Unknown) {
                return Err(busy());
            }
            if old.base_vote != Some(base) {
                return Err(AppError::new(
                    "sync_base_changed",
                    "原操作基准已变化，请先核验并处理冲突",
                ));
            }
            let revision = old.revision.checked_add(1).ok_or_else(corrupt)?;
            tx.execute("UPDATE sync_operations SET target_vote=?1,state='pending',revision=?2 WHERE operation_id=?3", params![target, revision, old.operation_id]).map_err(storage_error)?;
            old.operation_id
        } else {
            let (mut total, mut account): (i64, i64) = tx.query_row("SELECT count(*),coalesce(sum(site=?1 AND remote_user_id=?2),0) FROM sync_operations", params![session.account.site.name(),session.account.remote_user_id as i64], |row| Ok((row.get(0)?,row.get(1)?))).map_err(storage_error)?;
            if account >= 800 || total >= 9000 {
                // 常规保留先维护当前许可账号的已确认记录；冲突／失败历史优先保留。
                let removed = tx.execute("DELETE FROM sync_operations WHERE operation_id IN (SELECT operation_id FROM sync_operations WHERE site=?1 AND remote_user_id=?2 AND state='confirmed' ORDER BY operation_id DESC LIMIT 1000 OFFSET 200)", params![session.account.site.name(),session.account.remote_user_id as i64]).map_err(storage_error)? as i64;
                total -= removed;
                account -= removed;
            }
            if total >= MAX_OPERATIONS || account >= MAX_ACCOUNT_OPERATIONS {
                // 满容兜底：同步历史面板下线后，淘汰当前账号最旧的终态（已确认／冲突／失败）记录，
                // 避免长期积累冲突或失败记录永久锁死评分；未决活动态与其他账号记录绝不删除。
                let removed = tx.execute("DELETE FROM sync_operations WHERE operation_id IN (SELECT operation_id FROM sync_operations WHERE site=?1 AND remote_user_id=?2 AND state IN ('confirmed','conflict','failed') ORDER BY operation_id DESC LIMIT 1000 OFFSET 200)", params![session.account.site.name(),session.account.remote_user_id as i64]).map_err(storage_error)? as i64;
                total -= removed;
                account -= removed;
            }
            if total >= MAX_OPERATIONS || account >= MAX_ACCOUNT_OPERATIONS {
                return Err(AppError::new(
                    "sync_capacity",
                    "同步队列达到本地容量上限，未决记录不会自动删除，请先核验处理；其他账号记录保持原样",
                ));
            }
            tx.execute("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES (?1,?2,?3,?4,?5,'pending')", params![session.account.site.name(),session.account.remote_user_id as i64,post_id as i64,target,base]).map_err(storage_error)?;
            tx.last_insert_rowid()
        };
        tx.commit().map_err(storage_error)?;
        get(&self.connection, &session, id)
    }
    fn sync_page(
        &self,
        session: MirrorSession,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncPage, AppError> {
        self.sync_page_with(session, after, limit, false, false, None)
    }
    fn sync_page_with(
        &self,
        session: MirrorSession,
        after: Option<i64>,
        limit: u32,
        confirmed_only: bool,
        unresolved_only: bool,
        post_id: Option<u64>,
    ) -> Result<SyncPage, AppError> {
        mirror::current(&self.connection, &session)?;
        if !(1..=48).contains(&limit)
            || after.is_some_and(|id| id <= 0)
            || post_id.is_some_and(|id| !(1..=MAX_ID).contains(&id))
        {
            return Err(invalid());
        }
        let mut statement = self.connection.prepare("SELECT operation_id,post_id,target_vote,base_vote,revision,state FROM sync_operations WHERE site=?1 AND remote_user_id=?2 AND operation_id>?3 AND (?5=0 OR state='confirmed') AND (?6=0 OR state IN ('pending','submitting','unknown','paused','conflict')) AND (?7 IS NULL OR post_id=?7) ORDER BY operation_id LIMIT ?4").map_err(storage_error)?;
        let mut items = statement
            .query_map(
                params![
                    session.account.site.name(),
                    session.account.remote_user_id as i64,
                    after.unwrap_or(0),
                    limit + 1,
                    confirmed_only,
                    unresolved_only,
                    post_id.map(|id| id as i64)
                ],
                row,
            )
            .map_err(storage_error)?
            .map(|raw| decode(raw.map_err(storage_error)?))
            .collect::<Result<Vec<_>, _>>()?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next_after = if more {
            items.last().map(|item| item.operation_id)
        } else {
            None
        };
        Ok(SyncPage { items, next_after })
    }
    fn review_sync_history(
        &self,
        session: MirrorSession,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncHistoryReview, AppError> {
        let page = self.sync_page_with(session.clone(), after, limit, true, false, None)?;
        Ok(SyncHistoryReview { session, page })
    }
    fn clear_sync_history(&mut self, review: SyncHistoryReview) -> Result<u32, AppError> {
        let tx = self.connection.transaction().map_err(storage_error)?;
        mirror::current(&tx, &review.session)?;
        // 仅删除用户审阅的原修订；新确认记录不进入本批，任一过期则整批回滚。
        for operation in &review.page.items {
            let changed = tx.execute(
                "DELETE FROM sync_operations WHERE operation_id=?1 AND site=?2 AND remote_user_id=?3 AND revision=?4 AND state='confirmed'",
                params![operation.operation_id, review.session.account.site.name(), review.session.account.remote_user_id as i64, operation.revision],
            ).map_err(storage_error)?;
            if changed != 1 {
                return Err(AppError::cancelled());
            }
        }
        tx.commit().map_err(storage_error)?;
        Ok(review.page.items.len() as u32)
    }
    fn sync_probe(&self, session: MirrorSession, id: i64) -> Result<SyncProbe, AppError> {
        let operation = get(&self.connection, &session, id)?;
        if !matches!(
            operation.state,
            SyncState::Pending | SyncState::Paused | SyncState::Unknown | SyncState::Conflict
        ) {
            return Err(busy());
        }
        let mirror =
            mirror::capture_verification(&self.connection, session.clone(), operation.post_id)?;
        Ok(SyncProbe {
            session,
            operation,
            mirror,
        })
    }
    fn reconcile_sync(
        &mut self,
        probe: SyncProbe,
        found: RemoteVoteState,
    ) -> Result<SyncDecision, AppError> {
        self.reconcile_sync_with(probe, found, true)
    }
    fn reconcile_sync_with(
        &mut self,
        probe: SyncProbe,
        found: RemoteVoteState,
        allow_submit: bool,
    ) -> Result<SyncDecision, AppError> {
        let tx = self.connection.transaction().map_err(storage_error)?;
        matches(&tx, &probe.session, &probe.operation)?;
        if found.account != probe.session.account || found.post_id != probe.operation.post_id {
            return Err(AppError::new(
                "identity_mismatch",
                "核验账号或图片与同步操作不符",
            ));
        }
        let old = &probe.operation;
        let (state, decision) = match found.my_vote {
            None => ("unknown", SyncDecision::Unknown),
            Some(score) if score == old.target_vote => ("confirmed", SyncDecision::Confirmed),
            Some(score) if Some(score) == old.base_vote => {
                if allow_submit && old.state == SyncState::Pending {
                    let mut operation = old.clone();
                    operation.revision = old.revision.checked_add(1).ok_or_else(corrupt)?;
                    operation.state = SyncState::Submitting;
                    (
                        "submitting",
                        SyncDecision::Submit(SyncSubmission {
                            session: probe.session.clone(),
                            operation,
                        }),
                    )
                } else {
                    // 未知结果或旧会话只能建议重试，必须有新明确操作再做一次前置读回。
                    ("paused", SyncDecision::RetryRequired)
                }
            }
            Some(_) if old.base_vote.is_none() => ("unknown", SyncDecision::Unknown),
            Some(_) => ("conflict", SyncDecision::Conflict),
        };
        if matches!(&decision, SyncDecision::Submit(_)) {
            mirror::apply_verification_before_write(&tx, &probe.mirror, &found)?;
        } else {
            mirror::apply_verification(&tx, &probe.mirror, &found)?;
        }
        transition(&tx, old, state)?;
        tx.commit().map_err(storage_error)?;
        Ok(decision)
    }
    pub(super) fn sync_action(&mut self, action: Action) -> Result<Response, AppError> {
        match action {
            Action::Enqueue(session, post, target, base) => self
                .enqueue_sync(session, post, target, base)
                .map(Response::Operation),
            Action::Page(session, after, limit) => {
                self.sync_page(session, after, limit).map(Response::Page)
            }
            Action::UnresolvedPage(session, after, limit) => self
                .sync_page_with(session, after, limit, false, true, None)
                .map(Response::Page),
            Action::PostPage(session, post, after, limit, unresolved) => self
                .sync_page_with(session, after, limit, false, unresolved, Some(post))
                .map(Response::Page),
            Action::ReadbackRequired(session, post) => {
                mirror::current(&self.connection, &session)?;
                if !(1..=MAX_ID).contains(&post) {
                    return Err(invalid());
                }
                let required = self.connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sync_operations WHERE site=?1 AND remote_user_id=?2 AND post_id=?3 AND state IN ('submitting','unknown'))",
                    params![session.account.site.name(), session.account.remote_user_id as i64, post as i64],
                    |row| row.get(0),
                ).map_err(storage_error)?;
                Ok(Response::ReadbackRequired(required))
            }
            Action::ReviewHistory(session, after, limit) => self
                .review_sync_history(session, after, limit)
                .map(Response::History),
            Action::ClearHistory(review) => self.clear_sync_history(review).map(Response::Cleared),
            Action::Probe(session, id) => self.sync_probe(session, id).map(Response::Probe),
            Action::Reconcile(probe, found) => {
                self.reconcile_sync(probe, found).map(Response::Decision)
            }
            Action::Inspect(probe, found) => self
                .reconcile_sync_with(probe, found, false)
                .map(Response::Decision),
            Action::Abandon(probe) => {
                let found = get(
                    &self.connection,
                    &probe.session,
                    probe.operation.operation_id,
                )?;
                if !matches!(found.state, SyncState::Pending | SyncState::Submitting) {
                    return Ok(Response::Saved);
                }
                if found.target_vote != probe.operation.target_vote
                    || found.base_vote != probe.operation.base_vote
                    || !(found.revision == probe.operation.revision
                        || (found.state == SyncState::Submitting
                            && probe.operation.revision.checked_add(1) == Some(found.revision)))
                {
                    return Err(AppError::cancelled());
                }
                transition(
                    &self.connection,
                    &found,
                    if found.state == SyncState::Submitting {
                        "unknown"
                    } else {
                        "paused"
                    },
                )?;
                Ok(Response::Saved)
            }
            Action::Submitted(ticket) => {
                matches(&self.connection, &ticket.session, &ticket.operation)?;
                // HTTP成功／失败／超时本身都不是权威个人评分，统一等待读回。
                transition(&self.connection, &ticket.operation, "unknown")?;
                Ok(Response::Saved)
            }
        }
    }
}

impl Storage {
    pub(crate) async fn sync_readback_required(
        &self,
        session: MirrorSession,
        post_id: u64,
    ) -> Result<bool, AppError> {
        match self
            .sync_request(Action::ReadbackRequired(session, post_id))
            .await?
        {
            Response::ReadbackRequired(required) => Ok(required),
            _ => Err(corrupt()),
        }
    }
    async fn sync_request(&self, action: Action) -> Result<Response, AppError> {
        match self.request(super::Action::Sync(action)).await? {
            super::Response::Sync(result) => Ok(result),
            _ => Err(corrupt()),
        }
    }
    /// 仅本地准备；调用者须提供已核验的评分语义和基准，不接收IPC登录声明。
    pub async fn enqueue_sync_vote(
        &self,
        session: MirrorSession,
        post_id: u64,
        target: i32,
        base: i32,
    ) -> Result<SyncOperation, AppError> {
        match self
            .sync_request(Action::Enqueue(session, post_id, target, base))
            .await?
        {
            Response::Operation(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    pub async fn sync_operations(
        &self,
        session: MirrorSession,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncPage, AppError> {
        match self
            .sync_request(Action::Page(session, after, limit))
            .await?
        {
            Response::Page(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    pub async fn unresolved_sync_operations(
        &self,
        session: MirrorSession,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncPage, AppError> {
        match self
            .sync_request(Action::UnresolvedPage(session, after, limit))
            .await?
        {
            Response::Page(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    pub async fn post_sync_operations(
        &self,
        session: MirrorSession,
        post_id: u64,
        after: Option<i64>,
        limit: u32,
        unresolved_only: bool,
    ) -> Result<SyncPage, AppError> {
        match self
            .sync_request(Action::PostPage(
                session,
                post_id,
                after,
                limit,
                unresolved_only,
            ))
            .await?
        {
            Response::Page(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    pub async fn review_confirmed_sync_history(
        &self,
        session: MirrorSession,
        after: Option<i64>,
        limit: u32,
    ) -> Result<SyncHistoryReview, AppError> {
        match self
            .sync_request(Action::ReviewHistory(session, after, limit))
            .await?
        {
            Response::History(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    /// 后续UI须明确审阅／确认后调用；容量不足、启动与清缓存均不得自动调用。
    pub async fn clear_confirmed_sync_history(
        &self,
        review: SyncHistoryReview,
    ) -> Result<u32, AppError> {
        match self.sync_request(Action::ClearHistory(review)).await? {
            Response::Cleared(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    pub async fn begin_sync_probe(
        &self,
        session: MirrorSession,
        id: i64,
    ) -> Result<SyncProbe, AppError> {
        match self.sync_request(Action::Probe(session, id)).await? {
            Response::Probe(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    /// 规范化权威读回；空映射须为None，不得推断为0或未收藏。
    pub async fn reconcile_sync_vote(
        &self,
        probe: SyncProbe,
        found: RemoteVoteState,
    ) -> Result<SyncDecision, AppError> {
        match self.sync_request(Action::Reconcile(probe, found)).await? {
            Response::Decision(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    pub async fn sync_submission_finished(&self, ticket: SyncSubmission) -> Result<(), AppError> {
        match self.sync_request(Action::Submitted(ticket)).await? {
            Response::Saved => Ok(()),
            _ => Err(corrupt()),
        }
    }
    /// 只读核验永不返回发送许可，pending也只会建议重新确认操作。
    pub async fn inspect_sync_vote(
        &self,
        probe: SyncProbe,
        found: RemoteVoteState,
    ) -> Result<SyncDecision, AppError> {
        match self.sync_request(Action::Inspect(probe, found)).await? {
            Response::Decision(value) => Ok(value),
            _ => Err(corrupt()),
        }
    }
    /// 包括submitting已落库、但令牌回执尚未返回时的调用中断。
    pub async fn abandon_sync_probe(&self, probe: SyncProbe) -> Result<(), AppError> {
        match self.sync_request(Action::Abandon(probe)).await? {
            Response::Saved => Ok(()),
            _ => Err(corrupt()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::AccountIdentity,
        storage::{MIGRATIONS, migrate},
    };
    fn database() -> Database {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn login(db: &mut Database, site: Site, user: u64) -> MirrorSession {
        match db
            .mirror_action(mirror::Action::Attach(AccountIdentity {
                site,
                remote_user_id: user,
            }))
            .unwrap()
        {
            mirror::Response::Session(session) => session,
            _ => panic!("未取得会话"),
        }
    }
    fn found(session: &MirrorSession, post_id: u64, score: Option<i32>) -> RemoteVoteState {
        RemoteVoteState {
            account: session.account.clone(),
            post_id,
            my_vote: score,
            favorite: None,
        }
    }
    fn probe(db: &Database, session: &MirrorSession, id: i64) -> SyncProbe {
        db.sync_probe(session.clone(), id).unwrap()
    }
    fn read(db: &Database, session: &MirrorSession, id: i64) -> SyncOperation {
        get(&db.connection, session, id).unwrap()
    }

    #[test]
    fn readback_gate_finds_hidden_unknown_and_isolates_site_account_and_post() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let other_site = login(&mut db, Site::Konachan, 101);
        for _ in 0..30 {
            db.connection.execute("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',101,42,3,0,'conflict')",[]).unwrap();
        }
        let operation = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let required = |db: &mut Database, session: &MirrorSession, post| match db
            .sync_action(Action::ReadbackRequired(session.clone(), post))
            .unwrap()
        {
            Response::ReadbackRequired(value) => value,
            _ => panic!("未取得只读能力状态"),
        };
        for state in [
            "pending",
            "paused",
            "confirmed",
            "failed",
            "conflict",
            "submitting",
            "unknown",
        ] {
            db.connection
                .execute(
                    "UPDATE sync_operations SET state=?1 WHERE operation_id=?2",
                    params![state, operation.operation_id],
                )
                .unwrap();
            assert_eq!(
                required(&mut db, &session, 42),
                matches!(state, "submitting" | "unknown")
            );
            assert!(!required(&mut db, &session, 43));
            assert!(!required(&mut db, &other_site, 42));
        }
        assert!(
            db.sync_page_with(session.clone(), None, 24, false, true, Some(42))
                .unwrap()
                .items
                .iter()
                .all(|op| op.state == SyncState::Conflict)
        );
        assert!(required(&mut db, &session, 42));
        assert_eq!(
            read(&db, &session, operation.operation_id).state,
            SyncState::Unknown
        );
        assert!(
            db.sync_action(Action::ReadbackRequired(session.clone(), 0))
                .is_err()
        );
        let replacement = login(&mut db, Site::Yandere, 102);
        assert!(!required(&mut db, &replacement, 42));
        assert!(
            db.sync_action(Action::ReadbackRequired(session, 42))
                .is_err()
        );
    }
    fn submission(
        db: &mut Database,
        session: &MirrorSession,
        id: i64,
        base: i32,
    ) -> SyncSubmission {
        let token = probe(db, session, id);
        let post = token.operation.post_id;
        match db
            .reconcile_sync(token, found(session, post, Some(base)))
            .unwrap()
        {
            SyncDecision::Submit(ticket) => ticket,
            _ => panic!("未生成提交令牌"),
        }
    }

    fn seed_mirror(db: &Database, session: &MirrorSession) {
        db.connection.execute(
            "INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite,needs_verification) VALUES (?1,?2,42,0,0,0)",
            params![session.account.site.name(), session.account.remote_user_id as i64],
        ).unwrap();
    }
    fn mirror_state(
        db: &Database,
        session: &MirrorSession,
    ) -> (Option<i32>, Option<bool>, bool, i64) {
        db.connection.query_row(
            "SELECT my_vote,favorite,needs_verification,observation_revision FROM account_mirror WHERE site=?1 AND remote_user_id=?2 AND post_id=42",
            params![session.account.site.name(), session.account.remote_user_id as i64],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).unwrap()
    }

    #[test]
    fn authoritative_readback_commits_queue_and_mirror_without_touching_other_accounts() {
        let mut db = database();
        let other = login(&mut db, Site::Konachan, 101);
        seed_mirror(&db, &other);
        let old_user = login(&mut db, Site::Yandere, 102);
        seed_mirror(&db, &old_user);
        let session = login(&mut db, Site::Yandere, 101);
        seed_mirror(&db, &session);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let token = probe(&db, &session, op.operation_id);
        let mut observed = found(&session, 42, Some(3));
        observed.favorite = Some(true);
        assert!(matches!(
            db.reconcile_sync(token, observed).unwrap(),
            SyncDecision::Confirmed
        ));
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Confirmed
        );
        assert_eq!(mirror_state(&db, &session), (Some(3), Some(true), false, 1));
        for untouched in [&other, &old_user] {
            assert_eq!(
                mirror_state(&db, untouched),
                (Some(0), Some(false), false, 0)
            );
        }
    }

    #[test]
    fn partial_unknown_and_conflict_observations_preserve_uncertain_fields() {
        for (score, favorite, expected_state, expected_mirror) in [
            (
                None,
                None,
                SyncState::Unknown,
                (Some(0), Some(false), true, 1),
            ),
            (
                Some(3),
                None,
                SyncState::Confirmed,
                (Some(3), Some(false), true, 1),
            ),
            (
                Some(2),
                Some(true),
                SyncState::Conflict,
                (Some(2), Some(true), false, 1),
            ),
            (
                Some(0),
                Some(false),
                SyncState::Paused,
                (Some(0), Some(false), false, 1),
            ),
        ] {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            seed_mirror(&db, &session);
            let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
            let token = probe(&db, &session, op.operation_id);
            let mut observed = found(&session, 42, score);
            observed.favorite = favorite;
            db.reconcile_sync_with(token, observed, false).unwrap();
            assert_eq!(read(&db, &session, op.operation_id).state, expected_state);
            assert_eq!(mirror_state(&db, &session), expected_mirror);
        }
    }

    #[test]
    fn submission_invalidates_existing_mirror_until_authoritative_readback_without_creating_rows() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_mirror(&db, &session);
        let operation = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let mut observed = found(&session, 42, Some(0));
        observed.favorite = Some(false);
        let token = probe(&db, &session, operation.operation_id);
        let ticket = match db.reconcile_sync(token, observed).unwrap() {
            SyncDecision::Submit(submission) => submission,
            _ => panic!("应先提交本地提交许可"),
        };
        assert_eq!(mirror_state(&db, &session), (Some(0), Some(false), true, 1));
        db.sync_action(Action::Submitted(ticket)).unwrap();
        assert_eq!(
            read(&db, &session, operation.operation_id).state,
            SyncState::Unknown
        );
        assert_eq!(mirror_state(&db, &session), (Some(0), Some(false), true, 1));
        let token = probe(&db, &session, operation.operation_id);
        let mut observed = found(&session, 42, Some(3));
        observed.favorite = Some(true);
        assert!(matches!(
            db.reconcile_sync_with(token, observed, false).unwrap(),
            SyncDecision::Confirmed
        ));
        assert_eq!(mirror_state(&db, &session), (Some(3), Some(true), false, 2));

        let missing = db.enqueue_sync(session.clone(), 43, 3, 0).unwrap();
        let _ticket = submission(&mut db, &session, missing.operation_id, 0);
        assert_eq!(
            db.connection
                .query_row(
                    "SELECT count(*) FROM account_mirror WHERE post_id=43",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn recovery_repairs_legacy_unknown_mirrors_per_site_without_changing_values_or_churning_revisions()
     {
        let mut db = database();
        let other = login(&mut db, Site::Konachan, 101);
        seed_mirror(&db, &other);
        let first = login(&mut db, Site::Yandere, 101);
        seed_mirror(&db, &first);
        let second = login(&mut db, Site::Yandere, 202);
        seed_mirror(&db, &second);
        db.connection.execute_batch("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',101,42,3,0,'unknown'),('yandere',202,42,3,0,'submitting'),('konachan',101,42,3,0,'unknown');").unwrap();
        recover(&db.connection, Some(Site::Yandere)).unwrap();
        for session in [&first, &second] {
            assert_eq!(mirror_state(&db, session), (Some(0), Some(false), true, 1));
        }
        assert_eq!(mirror_state(&db, &other), (Some(0), Some(false), false, 0));
        recover(&db.connection, Some(Site::Yandere)).unwrap();
        assert_eq!(mirror_state(&db, &first), (Some(0), Some(false), true, 1));
        recover(&db.connection, None).unwrap();
        assert_eq!(mirror_state(&db, &other), (Some(0), Some(false), true, 1));
    }

    #[test]
    fn recovery_rolls_back_mirror_mark_when_queue_recovery_fails() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_mirror(&db, &session);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        db.connection.execute_batch("UPDATE sync_operations SET state='submitting'; CREATE TRIGGER fail_recover BEFORE UPDATE ON sync_operations BEGIN SELECT RAISE(ABORT,'mock failure'); END;").unwrap();
        assert!(recover(&db.connection, None).is_err());
        assert_eq!(
            mirror_state(&db, &session),
            (Some(0), Some(false), false, 0)
        );
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Submitting
        );
    }

    #[test]
    fn either_storage_failure_rolls_back_both_sides_and_same_probe_can_retry() {
        for table in ["account_mirror", "sync_operations"] {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            seed_mirror(&db, &session);
            let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
            let token = probe(&db, &session, op.operation_id);
            db.connection.execute_batch(&format!("CREATE TRIGGER fail_joint BEFORE UPDATE ON {table} BEGIN SELECT RAISE(ABORT,'mock failure'); END;")).unwrap();
            assert!(
                db.reconcile_sync(token.clone(), found(&session, 42, Some(3)))
                    .is_err()
            );
            let saved = read(&db, &session, op.operation_id);
            assert_eq!(
                (saved.state, saved.revision),
                (SyncState::Pending, op.revision)
            );
            assert_eq!(
                mirror_state(&db, &session),
                (Some(0), Some(false), false, 0)
            );
            db.connection
                .execute_batch("DROP TRIGGER fail_joint")
                .unwrap();
            assert!(matches!(
                db.reconcile_sync(token, found(&session, 42, Some(3)))
                    .unwrap(),
                SyncDecision::Confirmed
            ));
        }
    }

    #[test]
    fn changed_mirror_or_late_creation_rejects_readback_before_submission() {
        for existed in [false, true] {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            if existed {
                seed_mirror(&db, &session);
            }
            let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
            let token = probe(&db, &session, op.operation_id);
            if existed {
                db.connection.execute("UPDATE account_mirror SET my_vote=2,observation_revision=observation_revision+1", []).unwrap();
            } else {
                seed_mirror(&db, &session);
            }
            let before = mirror_state(&db, &session);
            assert_eq!(
                db.reconcile_sync(token, found(&session, 42, Some(0)))
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            assert_eq!(mirror_state(&db, &session), before);
            assert_eq!(
                read(&db, &session, op.operation_id).state,
                SyncState::Pending
            );
        }
    }

    #[test]
    fn scanning_and_replaced_scan_block_joint_commit_even_without_a_mirror() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let token = probe(&db, &session, op.operation_id);
        db.connection.execute_batch("INSERT INTO account_scans(site,remote_user_id,generation,coverage,state) VALUES ('yandere',101,1,'unfiltered','scanning')").unwrap();
        assert_eq!(
            db.sync_probe(session.clone(), op.operation_id)
                .unwrap_err()
                .code,
            "collection_busy"
        );
        assert_eq!(
            db.reconcile_sync(token.clone(), found(&session, 42, Some(3)))
                .unwrap_err()
                .code,
            "collection_busy"
        );
        db.connection
            .execute_batch("UPDATE account_scans SET state='paused'")
            .unwrap();
        assert_eq!(
            db.reconcile_sync(token, found(&session, 42, Some(3)))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Pending
        );
    }

    #[test]
    fn stale_queue_token_does_not_change_mirror_and_missing_mirror_stays_missing() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_mirror(&db, &session);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let token = probe(&db, &session, op.operation_id);
        db.enqueue_sync(session.clone(), 42, 1, 0).unwrap();
        assert_eq!(
            db.reconcile_sync(token, found(&session, 42, Some(3)))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            mirror_state(&db, &session),
            (Some(0), Some(false), false, 0)
        );
        let missing = db.enqueue_sync(session.clone(), 43, 3, 0).unwrap();
        let token = probe(&db, &session, missing.operation_id);
        db.reconcile_sync(token, found(&session, 43, Some(3)))
            .unwrap();
        assert_eq!(
            db.connection
                .query_row(
                    "SELECT COUNT(*) FROM account_mirror WHERE post_id=43",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn unsent_targets_merge_keep_original_base_and_invalidate_old_readback() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let first = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let old = probe(&db, &session, first.operation_id);
        let latest = db.enqueue_sync(session.clone(), 42, 1, 0).unwrap();
        assert_eq!(latest.operation_id, first.operation_id);
        assert_eq!(latest.base_vote, Some(0));
        assert_eq!(latest.target_vote, 1);
        assert!(latest.revision > first.revision);
        assert_eq!(
            db.enqueue_sync(session.clone(), 42, 2, 1).unwrap_err().code,
            "sync_base_changed"
        );
        assert_eq!(
            db.reconcile_sync(old, found(&session, 42, Some(0)))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(db.sync_page(session, None, 48).unwrap().items.len(), 1);
    }
    #[test]
    fn already_target_is_confirmed_without_submission_and_zero_is_a_real_vote() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 0, 3).unwrap();
        let token = probe(&db, &session, op.operation_id);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, Some(0)))
                .unwrap(),
            SyncDecision::Confirmed
        ));
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Confirmed
        );
    }
    #[test]
    fn submission_is_durable_and_serial_and_every_network_receipt_still_requires_readback() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let duplicate = probe(&db, &session, op.operation_id);
        let ticket = submission(&mut db, &session, op.operation_id, 0);
        assert_eq!(ticket.operation().state, SyncState::Submitting);
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Submitting
        );
        assert_eq!(
            db.reconcile_sync(duplicate, found(&session, 42, Some(0)))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            db.sync_probe(session.clone(), op.operation_id)
                .unwrap_err()
                .code,
            "sync_unresolved"
        );
        assert_eq!(
            db.enqueue_sync(session.clone(), 42, 1, 0).unwrap_err().code,
            "sync_unresolved"
        );
        db.sync_action(Action::Submitted(ticket)).unwrap();
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Unknown
        );
        assert_eq!(
            db.enqueue_sync(session.clone(), 42, 1, 0).unwrap_err().code,
            "sync_unresolved"
        );
        let token = probe(&db, &session, op.operation_id);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, Some(3)))
                .unwrap(),
            SyncDecision::Confirmed
        ));
    }
    #[test]
    fn unknown_result_at_original_base_requires_explicit_retry_and_a_second_readback() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let ticket = submission(&mut db, &session, op.operation_id, 0);
        db.sync_action(Action::Submitted(ticket)).unwrap();
        let token = probe(&db, &session, op.operation_id);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, Some(0)))
                .unwrap(),
            SyncDecision::RetryRequired
        ));
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Paused
        );
        let token = probe(&db, &session, op.operation_id);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, Some(0)))
                .unwrap(),
            SyncDecision::RetryRequired
        ));
        let retry = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        assert_eq!(retry.operation_id, op.operation_id);
        let token = probe(&db, &session, op.operation_id);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, Some(2)))
                .unwrap(),
            SyncDecision::Conflict
        ));
        let next = db.enqueue_sync(session.clone(), 42, 3, 2).unwrap();
        assert_ne!(next.operation_id, op.operation_id);
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Conflict
        );
    }
    #[test]
    fn conflict_reinspection_never_submits_and_keeps_the_original_intent() {
        for (score, expected) in [
            (Some(0), SyncState::Paused),
            (Some(3), SyncState::Confirmed),
            (Some(2), SyncState::Conflict),
            (None, SyncState::Unknown),
        ] {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
            let token = probe(&db, &session, op.operation_id);
            assert!(matches!(
                db.reconcile_sync(token, found(&session, 42, Some(2)))
                    .unwrap(),
                SyncDecision::Conflict
            ));
            let stale = probe(&db, &session, op.operation_id);
            let token = probe(&db, &session, op.operation_id);
            let result = db
                .sync_action(Action::Inspect(token, found(&session, 42, score)))
                .unwrap();
            assert!(!matches!(
                result,
                Response::Decision(SyncDecision::Submit(_))
            ));
            let kept = read(&db, &session, op.operation_id);
            assert_eq!(kept.state, expected);
            assert_eq!((kept.base_vote, kept.target_vote), (Some(0), 3));
            assert!(kept.revision > op.revision);
            assert_eq!(
                db.sync_action(Action::Inspect(stale, found(&session, 42, Some(3))))
                    .unwrap_err()
                    .code,
                "cancelled"
            );
            if score == Some(0) {
                let fresh = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
                assert_eq!(fresh.operation_id, op.operation_id);
                assert_eq!(fresh.state, SyncState::Pending);
            }
        }
    }

    #[test]
    fn absent_evidence_never_becomes_zero_and_wrong_account_or_post_cannot_change_state() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 0, 3).unwrap();
        for (user, post) in [(202, 42), (101, 43)] {
            let token = probe(&db, &session, op.operation_id);
            let mut observation = found(&session, post, Some(0));
            observation.account.remote_user_id = user;
            assert_eq!(
                db.reconcile_sync(token, observation).unwrap_err().code,
                "identity_mismatch"
            );
            assert_eq!(
                read(&db, &session, op.operation_id).state,
                SyncState::Pending
            );
        }
        let token = probe(&db, &session, op.operation_id);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, None)).unwrap(),
            SyncDecision::Unknown
        ));
        assert_eq!(
            read(&db, &session, op.operation_id).state,
            SyncState::Unknown
        );
    }
    #[test]
    fn account_switch_logout_and_late_receipt_never_replay_or_touch_other_site() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let other_site = login(&mut db, Site::Konachan, 101);
        let separate = db.enqueue_sync(other_site.clone(), 42, -1, 1).unwrap();
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let pending = db.enqueue_sync(session.clone(), 43, 3, 0).unwrap();
        let ticket = submission(&mut db, &session, op.operation_id, 0);
        let other = login(&mut db, Site::Yandere, 202);
        assert!(db.sync_page(other, None, 48).unwrap().items.is_empty());
        assert_eq!(
            db.sync_action(Action::Submitted(ticket)).unwrap_err().code,
            "cancelled"
        );
        assert_eq!(
            db.sync_page(session, None, 48).unwrap_err().code,
            "cancelled"
        );
        assert_eq!(
            read(&db, &other_site, separate.operation_id).state,
            SyncState::Pending
        );
        let restored = login(&mut db, Site::Yandere, 101);
        assert_eq!(
            read(&db, &restored, op.operation_id).state,
            SyncState::Unknown
        );
        assert_eq!(
            read(&db, &restored, pending.operation_id).state,
            SyncState::Paused
        );
        let old = probe(&db, &restored, op.operation_id);
        db.mirror_action(mirror::Action::Pause(Site::Yandere))
            .unwrap();
        assert_eq!(
            db.reconcile_sync(old, found(&restored, 42, Some(3)))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            read(&db, &other_site, separate.operation_id).state,
            SyncState::Pending
        );
    }
    #[test]
    fn migration_and_restart_preserve_legacy_unknown_bases_and_duplicate_records() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..11]).unwrap();
        connection.execute_batch("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',101,42,3,NULL,'submitting'),('yandere',101,43,3,0,'pending'),('yandere',101,44,3,0,'confirmed'),('yandere',101,45,3,0,'pending'),('yandere',101,45,1,0,'pending'); INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite) VALUES ('yandere',101,42,3,1);").unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        recover(&connection, None).unwrap();
        let mut db = Database { connection };
        let session = login(&mut db, Site::Yandere, 101);
        assert_eq!(read(&db, &session, 1).state, SyncState::Unknown);
        assert_eq!(read(&db, &session, 2).state, SyncState::Paused);
        assert_eq!(read(&db, &session, 3).state, SyncState::Confirmed);
        assert_eq!(mirror_state(&db, &session), (Some(3), Some(true), true, 0));
        let token = probe(&db, &session, 1);
        assert!(matches!(
            db.reconcile_sync(token, found(&session, 42, Some(0)))
                .unwrap(),
            SyncDecision::Unknown
        ));
        assert_eq!(
            db.enqueue_sync(session.clone(), 45, 2, 0).unwrap_err().code,
            "storage_contract"
        );
        assert_eq!(db.sync_page(session, None, 48).unwrap().items.len(), 5);
        let mirror: (i32, bool) = db
            .connection
            .query_row("SELECT my_vote,favorite FROM account_mirror", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(mirror, (0, true));
    }
    #[test]
    fn transaction_failure_preserves_target_base_and_does_not_return_submission() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        db.connection.execute_batch("CREATE TRIGGER fail_sync BEFORE UPDATE ON sync_operations BEGIN SELECT RAISE(ABORT,'synthetic private error'); END;").unwrap();
        assert_eq!(
            db.enqueue_sync(session.clone(), 42, 1, 0).unwrap_err().code,
            "storage"
        );
        let token = probe(&db, &session, op.operation_id);
        let error = db
            .reconcile_sync(token, found(&session, 42, Some(0)))
            .unwrap_err();
        assert_eq!(error.code, "storage");
        assert!(!error.message.contains("synthetic"));
        let kept = read(&db, &session, op.operation_id);
        assert_eq!(kept.target_vote, 3);
        assert_eq!(kept.base_vote, Some(0));
        assert_eq!(kept.state, SyncState::Pending);
        assert_eq!(kept.revision, op.revision);
    }
    #[test]
    fn unresolved_pages_include_conflicts_before_limit_and_never_cross_accounts() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        db.connection.execute_batch("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<70) INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) SELECT 'yandere',101,x,3,0,CASE x%7 WHEN 0 THEN 'pending' WHEN 1 THEN 'submitting' WHEN 2 THEN 'unknown' WHEN 3 THEN 'paused' WHEN 4 THEN 'confirmed' WHEN 5 THEN 'failed' ELSE 'conflict' END FROM n;
            INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',102,1000,3,0,'unknown'),('konachan',101,1000,3,0,'unknown');").unwrap();
        let before: i64 = db
            .connection
            .query_row("SELECT total_changes()", [], |row| row.get(0))
            .unwrap();
        let first = db
            .sync_page_with(session.clone(), None, 24, false, true, None)
            .unwrap();
        assert_eq!(first.items.len(), 24);
        let second = db
            .sync_page_with(session.clone(), first.next_after, 24, false, true, None)
            .unwrap();
        let third = db
            .sync_page_with(session.clone(), second.next_after, 24, false, true, None)
            .unwrap();
        assert!(third.next_after.is_none());
        assert_eq!(third.items.len(), 2);
        let found: Vec<_> = first
            .items
            .iter()
            .chain(&second.items)
            .chain(&third.items)
            .map(|item| item.post_id)
            .collect();
        assert_eq!(
            found,
            (1..=70)
                .filter(|id| id % 7 <= 3 || id % 7 == 6)
                .collect::<Vec<_>>()
        );
        assert!(
            first
                .items
                .iter()
                .chain(&second.items)
                .chain(&third.items)
                .all(|item| matches!(
                    item.state,
                    SyncState::Pending
                        | SyncState::Submitting
                        | SyncState::Unknown
                        | SyncState::Paused
                        | SyncState::Conflict
                ))
        );
        assert_eq!(
            db.connection
                .query_row("SELECT total_changes()", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            before
        );
        for (after, limit) in [(None, 0), (None, 49), (Some(0), 1)] {
            assert_eq!(
                db.sync_page_with(session.clone(), after, limit, false, true, None)
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        let other = login(&mut db, Site::Yandere, 102);
        assert_eq!(
            db.sync_page_with(other, None, 24, false, true, None)
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(
            db.sync_page_with(session, None, 24, false, true, None)
                .unwrap_err()
                .code,
            "cancelled"
        );
    }

    #[test]
    fn pagination_capacity_and_invalid_ids_are_bounded_without_overwriting_existing_operations() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        db.connection.execute_batch("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000) INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) SELECT 'yandere',101,x,3,0,'pending' FROM n;").unwrap();
        assert_eq!(
            db.enqueue_sync(session.clone(), 1001, 3, 0)
                .unwrap_err()
                .code,
            "sync_capacity"
        );
        db.enqueue_sync(session.clone(), 1, 1, 0).unwrap();
        let page = db.sync_page(session.clone(), None, 48).unwrap();
        assert_eq!(page.items.len(), 48);
        assert_eq!(page.next_after, Some(48));
        let second = db.sync_page(session.clone(), page.next_after, 48).unwrap();
        assert_eq!(second.items[0].operation_id, 49);
        for (after, limit) in [(None, 0), (None, 49), (Some(0), 1), (Some(-1), 1)] {
            assert_eq!(
                db.sync_page(session.clone(), after, limit)
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
        for id in [0, MAX_ID + 1, u64::MAX] {
            assert_eq!(
                db.enqueue_sync(session.clone(), id, 3, 0).unwrap_err().code,
                "invalid_input"
            );
        }
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM sync_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1000
        );
    }
    #[tokio::test]
    async fn worker_reopen_revokes_tokens_and_preserves_unacknowledged_submission() {
        let directory =
            std::env::temp_dir().join(format!("animewallpaper-sync-worker-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let storage = Storage::start(directory.clone()).unwrap();
        let account = AccountIdentity {
            site: Site::Yandere,
            remote_user_id: 101,
        };
        let session = storage.attach_mirror(account.clone()).await.unwrap();
        let op = storage
            .enqueue_sync_vote(session.clone(), 42, 3, 0)
            .await
            .unwrap();
        let pending = storage
            .enqueue_sync_vote(session.clone(), 43, 1, 0)
            .await
            .unwrap();
        let token = storage
            .begin_sync_probe(session.clone(), op.operation_id)
            .await
            .unwrap();
        let ticket = match storage
            .reconcile_sync_vote(token, found(&session, 42, Some(0)))
            .await
            .unwrap()
        {
            SyncDecision::Submit(ticket) => ticket,
            _ => panic!("未提交"),
        };
        // 同步重新打开真实临时SQLite，模拟回执未送达后的新进程启动恢复。
        let db = Database::open(&directory.join("wallpaper.sqlite3")).unwrap();
        drop(db);
        assert_eq!(
            storage
                .sync_submission_finished(ticket)
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            storage
                .sync_operations(session.clone(), None, 48)
                .await
                .unwrap_err()
                .code,
            "cancelled"
        );
        let restored = storage.attach_mirror(account).await.unwrap();
        let page = storage
            .sync_operations(restored.clone(), None, 48)
            .await
            .unwrap();
        assert_eq!(page.items[0].operation_id, op.operation_id);
        assert_eq!(page.items[0].state, SyncState::Unknown);
        assert_eq!(page.items[1].operation_id, pending.operation_id);
        assert_eq!(page.items[1].state, SyncState::Paused);
        let token = storage
            .begin_sync_probe(restored.clone(), op.operation_id)
            .await
            .unwrap();
        assert!(matches!(
            storage
                .reconcile_sync_vote(token, found(&restored, 42, Some(3)))
                .await
                .unwrap(),
            SyncDecision::Confirmed
        ));
        // 存储工作线程退出由sender释放驱动；临时目录只包含本测试创建的数据。
        drop(storage);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn global_capacity_and_public_export_keep_all_private_queue_records_local() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let archive = db.favorite_archive().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&archive.bytes).unwrap();
        assert_eq!(json["items"], serde_json::json!([]));
        assert_eq!(json.as_object().unwrap().len(), 3);
        assert_eq!(db.sync_page(session, None, 48).unwrap().items.len(), 1);
        // 用另一个账号填满全局上限，当前账号自身仍未达到1000条。
        db.connection.execute_batch("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<9999) INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) SELECT 'konachan',202,x,1,0,'confirmed' FROM n;").unwrap();
        let other = login(&mut db, Site::Yandere, 303);
        assert_eq!(
            db.enqueue_sync(other, 43, 3, 0).unwrap_err().code,
            "sync_capacity"
        );
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM sync_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            10_000
        );
    }

    #[test]
    fn abandoned_probe_cannot_pause_a_newer_merged_target_even_when_vote_is_unchanged() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        let op = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let old = probe(&db, &session, op.operation_id);
        let new = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        assert_eq!(
            db.sync_action(Action::Abandon(old)).unwrap_err().code,
            "cancelled"
        );
        let kept = read(&db, &session, op.operation_id);
        assert_eq!(kept.state, SyncState::Pending);
        assert_eq!(kept.revision, new.revision);
    }

    fn seed_history(db: &Database, session: &MirrorSession, count: i64, state: &str) {
        db.connection.execute(
            "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<?1) INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) SELECT ?2,?3,x,3,0,?4 FROM n",
            params![count, session.account.site.name(), session.account.remote_user_id as i64, state],
        ).unwrap();
    }

    #[test]
    fn history_review_is_bounded_and_cleanup_preserves_unresolved_and_other_accounts() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_mirror(&db, &session);
        seed_history(&db, &session, 50, "confirmed");
        db.connection.execute_batch("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',101,51,3,0,'pending'),('yandere',101,52,3,0,'paused'),('yandere',101,53,3,0,'submitting'),('yandere',101,54,3,0,'unknown'),('yandere',101,55,3,0,'conflict'),('yandere',101,56,3,0,'failed'),('yandere',202,42,3,0,'confirmed'),('konachan',101,42,3,0,'confirmed')").unwrap();
        let review = db.review_sync_history(session.clone(), None, 48).unwrap();
        assert_eq!(review.page().items.len(), 48);
        let cursor = review.page().next_after;
        assert_eq!(cursor, Some(48));
        assert!(
            review
                .page()
                .items
                .iter()
                .all(|op| op.state == SyncState::Confirmed)
        );
        assert_eq!(db.clear_sync_history(review).unwrap(), 48);
        let tail = db.review_sync_history(session.clone(), cursor, 48).unwrap();
        assert_eq!(tail.page().items.len(), 2);
        assert_eq!(tail.page().next_after, None);
        assert_eq!(db.clear_sync_history(tail).unwrap(), 2);
        assert_eq!(
            db.sync_page(session.clone(), None, 48).unwrap().items.len(),
            6
        );
        assert_eq!(
            db.connection
                .query_row("SELECT count(*) FROM sync_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            8
        );
        assert_eq!(
            mirror_state(&db, &session),
            (Some(0), Some(false), false, 0)
        );
        let empty = db.review_sync_history(session.clone(), None, 48).unwrap();
        assert_eq!(db.clear_sync_history(empty).unwrap(), 0);
        for (after, limit) in [(None, 0), (None, 49), (Some(0), 1), (Some(-1), 1)] {
            assert_eq!(
                db.review_sync_history(session.clone(), after, limit)
                    .unwrap_err()
                    .code,
                "invalid_input"
            );
        }
    }

    #[test]
    fn history_cleanup_never_includes_records_confirmed_after_review() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_history(&db, &session, 1, "confirmed");
        let review = db.review_sync_history(session.clone(), None, 48).unwrap();
        let later = db.enqueue_sync(session.clone(), 42, 3, 0).unwrap();
        let token = probe(&db, &session, later.operation_id);
        db.reconcile_sync(token, found(&session, 42, Some(3)))
            .unwrap();
        assert_eq!(db.clear_sync_history(review).unwrap(), 1);
        assert_eq!(
            read(&db, &session, later.operation_id).state,
            SyncState::Confirmed
        );
    }

    #[test]
    fn history_cleanup_rolls_back_entire_batch_when_any_reviewed_revision_is_stale() {
        for changed_state in [false, true] {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            seed_history(&db, &session, 2, "confirmed");
            let review = db.review_sync_history(session.clone(), None, 48).unwrap();
            db.connection.execute("UPDATE sync_operations SET revision=revision+1,state=CASE WHEN ?1 THEN 'unknown' ELSE state END WHERE operation_id=2", [changed_state]).unwrap();
            assert_eq!(db.clear_sync_history(review).unwrap_err().code, "cancelled");
            assert_eq!(db.sync_page(session, None, 48).unwrap().items.len(), 2);
        }
    }

    #[test]
    fn history_cleanup_failure_is_atomic_and_retry_requires_a_new_review() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_history(&db, &session, 2, "confirmed");
        let review = db.review_sync_history(session.clone(), None, 48).unwrap();
        db.connection.execute_batch("CREATE TRIGGER fail_history BEFORE DELETE ON sync_operations WHEN OLD.operation_id=2 BEGIN SELECT RAISE(ABORT,'synthetic private history error'); END;").unwrap();
        let error = db.clear_sync_history(review).unwrap_err();
        assert_eq!(error.code, "storage");
        assert!(!error.message.contains("synthetic"));
        assert_eq!(
            db.sync_page(session.clone(), None, 48).unwrap().items.len(),
            2
        );
        db.connection
            .execute_batch("DROP TRIGGER fail_history")
            .unwrap();
        let review = db.review_sync_history(session, None, 48).unwrap();
        assert_eq!(db.clear_sync_history(review).unwrap(), 2);
    }

    #[test]
    fn history_reviews_are_revoked_on_account_switch_logout_and_restart() {
        for mode in 0..3 {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            seed_history(&db, &session, 2, "confirmed");
            let review = db.review_sync_history(session, None, 48).unwrap();
            match mode {
                0 => {
                    login(&mut db, Site::Yandere, 202);
                }
                1 => {
                    db.mirror_action(mirror::Action::Pause(Site::Yandere))
                        .unwrap();
                }
                _ => {
                    mirror::recover(&mut db.connection).unwrap();
                }
            }
            assert_eq!(db.clear_sync_history(review).unwrap_err().code, "cancelled");
            let restored = login(&mut db, Site::Yandere, 101);
            assert_eq!(db.sync_page(restored, None, 48).unwrap().items.len(), 2);
        }
    }

    #[test]
    fn reviewed_history_cleanup_recovers_account_and_global_capacity_without_id_reuse() {
        for global in [false, true] {
            let mut db = database();
            let session = login(&mut db, Site::Yandere, 101);
            seed_history(&db, &session, if global { 1 } else { 1000 }, "confirmed");
            if global {
                let other = login(&mut db, Site::Konachan, 202);
                seed_history(&db, &other, 9999, "confirmed");
            }
            if global {
                assert_eq!(
                    db.enqueue_sync(session.clone(), 1001, 3, 0)
                        .unwrap_err()
                        .code,
                    "sync_capacity"
                );
            } else {
                let operation = db.enqueue_sync(session.clone(), 1001, 3, 0).unwrap();
                assert_eq!(operation.operation_id, 1001);
                let kept: i64 = db
                    .connection
                    .query_row(
                        "SELECT count(*) FROM sync_operations WHERE state='confirmed'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(kept, 200);
            }
            let review = db.review_sync_history(session.clone(), None, 48).unwrap();
            let last_id = db
                .connection
                .query_row("SELECT max(operation_id) FROM sync_operations", [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap();
            let removed = review.page().items.len() as u32;
            assert_eq!(db.clear_sync_history(review).unwrap(), removed);
            let next = db.enqueue_sync(session, 1002, 3, 0).unwrap();
            assert!(next.operation_id > last_id);
            assert_eq!(next.state, SyncState::Pending);
        }
    }

    #[test]
    fn automatic_retention_is_account_scoped_and_preserves_all_unresolved_states() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_history(&db, &session, 800, "confirmed");
        db.connection.execute_batch("UPDATE sync_operations SET state=CASE operation_id WHEN 1 THEN 'unknown' WHEN 2 THEN 'failed' WHEN 3 THEN 'conflict' WHEN 4 THEN 'submitting' WHEN 5 THEN 'paused' WHEN 6 THEN 'pending' END WHERE operation_id<=6;").unwrap();
        let other = login(&mut db, Site::Konachan, 202);
        seed_history(&db, &other, 10, "confirmed");
        db.connection.execute_batch("CREATE TRIGGER refuse_auto_history BEFORE DELETE ON sync_operations WHEN OLD.operation_id=8 BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
        assert!(db.enqueue_sync(session.clone(), 1001, 3, 0).is_err());
        let count = || {
            db.connection
                .query_row("SELECT count(*) FROM sync_operations", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap()
        };
        assert_eq!(count(), 810);
        db.connection
            .execute_batch("DROP TRIGGER refuse_auto_history;")
            .unwrap();
        let op = db.enqueue_sync(session.clone(), 1001, 3, 0).unwrap();
        assert_eq!(op.operation_id, 811);
        let count: i64 = db
            .connection
            .query_row("SELECT count(*) FROM sync_operations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 217);
        for id in 1..=6 {
            assert!(get(&db.connection, &session, id).is_ok());
        }
        assert_eq!(db.sync_page(other, None, 48).unwrap().items.len(), 10);
        assert!(get(&db.connection, &session, 600).is_err());
        assert!(get(&db.connection, &session, 601).is_ok());
    }

    #[test]
    fn capacity_cap_evicts_oldest_terminal_conflict_and_failed_rows_without_touching_active_rows() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        seed_history(&db, &session, 500, "conflict");
        seed_history(&db, &session, 498, "failed");
        db.connection
            .execute_batch("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state) VALUES ('yandere',101,5001,3,0,'unknown'),('yandere',101,5002,3,0,'paused');")
            .unwrap();
        let next = db.enqueue_sync(session.clone(), 6000, 3, 0).unwrap();
        assert_eq!(next.state, SyncState::Pending);
        let (terminal, active): (i64, i64) = db
            .connection
            .query_row(
                "SELECT sum(state IN ('confirmed','conflict','failed')), sum(state IN ('pending','paused','submitting','unknown')) FROM sync_operations WHERE site='yandere' AND remote_user_id=101",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(terminal, 200);
        assert_eq!(active, 3);
    }

    #[test]
    fn repeated_confirmed_operations_stay_bounded_and_keep_newest_ids() {
        let mut db = database();
        let session = login(&mut db, Site::Yandere, 101);
        for post in 1..=2400 {
            let op = db.enqueue_sync(session.clone(), post, 3, 0).unwrap();
            assert_eq!(op.operation_id, post as i64);
            db.connection
                .execute(
                    "UPDATE sync_operations SET state='confirmed' WHERE operation_id=?1",
                    [op.operation_id],
                )
                .unwrap();
        }
        let count: i64 = db
            .connection
            .query_row("SELECT count(*) FROM sync_operations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 600);
        assert!(get(&db.connection, &session, 1800).is_err());
        assert_eq!(
            get(&db.connection, &session, 2400).unwrap().state,
            SyncState::Confirmed
        );
    }
}
