//! 账号验证核心：只接收 provider 的规范化证据，不接收 IPC 提供的登录声明。
//! 有界只读Provider提供认证证据；此模块不保存凭据，也不发起写入。

use crate::core::{AppError, Site};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountIdentity {
    pub site: Site,
    pub remote_user_id: u64,
}

/// 公开用户资料或匿名请求成功必须标记为 Public，不能升级为已登录。
pub enum IdentityEvidence {
    Authenticated(AccountIdentity),
    Public,
    Rejected,
    Unavailable,
}

#[derive(Clone)]
pub struct LoginAttempt {
    site: Site,
    epoch: u64,
    expected_user_id: Option<u64>,
}

/// 仅由已确认会话生成，不接受IPC反序列化的账号声明。
#[derive(Clone)]
pub struct AccountRead {
    account: AccountIdentity,
    epoch: u64,
}
impl AccountRead {
    pub fn account(&self) -> &AccountIdentity {
        &self.account
    }
}

#[derive(Default)]
struct SiteSession {
    epoch: u64,
    pending: bool,
    identity: Option<AccountIdentity>,
}

#[derive(Default)]
pub struct AuthSessions {
    sites: [SiteSession; 2],
}

fn index(site: Site) -> usize {
    match site {
        Site::Yandere => 0,
        Site::Konachan => 1,
    }
}

impl SiteSession {
    fn invalidate(&mut self) -> Result<(), AppError> {
        self.pending = false;
        self.identity = None;
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or_else(|| AppError::new("session_exhausted", "会话代次已耗尽，请重启应用"))?;
        Ok(())
    }
}

impl AuthSessions {
    pub fn account_read(&self, site: Site) -> Result<AccountRead, AppError> {
        let session = &self.sites[index(site)];
        let account = session
            .identity
            .clone()
            .ok_or_else(|| AppError::new("login_required", "请先确认源站账号身份"))?;
        Ok(AccountRead {
            account,
            epoch: session.epoch,
        })
    }

    pub fn validate_account_read(&self, read: &AccountRead) -> Result<(), AppError> {
        let session = &self.sites[index(read.account.site)];
        if session.epoch != read.epoch || session.identity.as_ref() != Some(&read.account) {
            return Err(AppError::cancelled());
        }
        Ok(())
    }

    pub fn identity(&self, site: Site) -> Option<&AccountIdentity> {
        self.sites[index(site)].identity.as_ref()
    }

    /// 重新登录立即使旧账号读取失效；取消实际网络任务由调度层负责。
    pub fn begin_login(
        &mut self,
        site: Site,
        expected_user_id: Option<u64>,
    ) -> Result<LoginAttempt, AppError> {
        if expected_user_id == Some(0) {
            return Err(AppError::new("invalid_input", "账号标识无效"));
        }
        let session = &mut self.sites[index(site)];
        session.invalidate()?;
        session.pending = true;
        Ok(LoginAttempt {
            site,
            epoch: session.epoch,
            expected_user_id,
        })
    }

    pub fn complete_login(
        &mut self,
        attempt: LoginAttempt,
        evidence: IdentityEvidence,
    ) -> Result<AccountIdentity, AppError> {
        let session = &mut self.sites[index(attempt.site)];
        if !session.pending || session.epoch != attempt.epoch {
            return Err(AppError::cancelled());
        }
        session.pending = false;
        let identity = match evidence {
            IdentityEvidence::Authenticated(identity) => identity,
            IdentityEvidence::Public => {
                return Err(AppError::new(
                    "identity_unverified",
                    "公开响应不能确认登录身份",
                ));
            }
            IdentityEvidence::Rejected => {
                return Err(AppError::new("credentials_rejected", "源站拒绝了登录凭据"));
            }
            IdentityEvidence::Unavailable => return Err(AppError::network()),
        };
        if identity.remote_user_id == 0
            || identity.site != attempt.site
            || attempt
                .expected_user_id
                .is_some_and(|expected| expected != identity.remote_user_id)
        {
            return Err(AppError::new(
                "identity_mismatch",
                "源站账号身份与本次登录不符",
            ));
        }
        session.identity = Some(identity.clone());
        Ok(identity)
    }

    pub fn logout(&mut self, site: Site) -> Result<(), AppError> {
        self.sites[index(site)].invalidate()
    }

    pub fn vote_read(&self, site: Site, post_id: u64) -> Result<VoteRead, AppError> {
        if post_id == 0 {
            return Err(AppError::new("invalid_input", "图片标识无效"));
        }
        let session = &self.sites[index(site)];
        let account = session
            .identity
            .clone()
            .ok_or_else(|| AppError::new("login_required", "请先确认源站账号身份"))?;
        Ok(VoteRead {
            account,
            epoch: session.epoch,
            post_id,
        })
    }

    pub fn complete_vote_read(
        &self,
        read: VoteRead,
        evidence: VoteEvidence,
        semantics: &VoteSemantics,
    ) -> Result<RemoteVoteState, AppError> {
        let session = &self.sites[index(read.account.site)];
        if session.epoch != read.epoch || session.identity.as_ref() != Some(&read.account) {
            return Err(AppError::cancelled());
        }
        if evidence.account != read.account || evidence.post_id != read.post_id {
            return Err(AppError::new(
                "identity_mismatch",
                "个人评分响应的账号或图片不符",
            ));
        }
        if semantics.site != read.account.site {
            return Err(AppError::contract());
        }
        let (my_vote, favorite) = match evidence.observation {
            VoteObservation::Unknown => (None, None),
            VoteObservation::Confirmed { score, favorite } => {
                if !semantics.scores.contains(&score) {
                    return Err(AppError::contract());
                }
                let favorite = match semantics.favorite_score {
                    Some(value) => {
                        let coupled = score == value;
                        if favorite.is_some_and(|reported| reported != coupled) {
                            return Err(AppError::contract());
                        }
                        Some(coupled)
                    }
                    None => favorite,
                };
                (Some(score), favorite)
            }
        };
        Ok(RemoteVoteState {
            account: read.account,
            post_id: read.post_id,
            my_vote,
            favorite,
        })
    }
}

#[derive(Clone)]
pub struct VoteRead {
    account: AccountIdentity,
    epoch: u64,
    post_id: u64,
}

pub struct VoteEvidence {
    pub account: AccountIdentity,
    pub post_id: u64,
    pub observation: VoteObservation,
}

pub enum VoteObservation {
    /// 缺字段、分级隐藏或未取得权威状态，不能推断为未评分／未收藏。
    Unknown,
    Confirmed {
        score: i32,
        favorite: Option<bool>,
    },
}

/// 由已验证的站点契约提供；不内置两站统一的评分范围或收藏关系。
pub struct VoteSemantics {
    site: Site,
    scores: Vec<i32>,
    favorite_score: Option<i32>,
}

impl VoteSemantics {
    pub fn site(&self) -> Site {
        self.site
    }
    pub fn new(
        site: Site,
        scores: Vec<i32>,
        favorite_score: Option<i32>,
    ) -> Result<Self, AppError> {
        if scores.is_empty()
            || scores.len() > 32
            || scores
                .iter()
                .enumerate()
                .any(|(i, score)| scores[..i].contains(score))
            || favorite_score.is_some_and(|score| !scores.contains(&score))
        {
            return Err(AppError::contract());
        }
        Ok(Self {
            site,
            scores,
            favorite_score,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct RemoteVoteState {
    pub account: AccountIdentity,
    pub post_id: u64,
    pub my_vote: Option<i32>,
    pub favorite: Option<bool>,
}
