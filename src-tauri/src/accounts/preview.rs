//! 账号缩略图只持有本地读取许可，不接收或向图片通道转交认证材料。
use super::*;
use crate::{core::Rating, storage::FavoriteKey};

pub(crate) struct AccountPreviewScope {
    session: MirrorSession,
    site: Site,
    changed: watch::Receiver<()>,
}

impl AccountPreviewScope {
    pub fn site(&self) -> Site {
        self.site
    }
    pub fn is_current(&self) -> bool {
        matches!(self.changed.has_changed(), Ok(false))
    }
    pub async fn cancelled(&self) {
        let mut changed = self.changed.clone();
        if !self.is_current() {
            return;
        }
        let _ = changed.changed().await;
    }
    pub async fn check_key(
        &self,
        storage: &Storage,
        key: FavoriteKey,
        rating: Rating,
    ) -> Result<(), AppError> {
        key.validate()?;
        if !self.is_current() || key.site != self.site || key.post_id > 9_007_199_254_740_991 {
            return Err(AppError::cancelled());
        }
        let page = storage
            .read_mirror(
                self.session.clone(),
                MirrorQuery {
                    rating,
                    favorites_only: true,
                    before: if key.post_id == 9_007_199_254_740_991 {
                        None
                    } else {
                        Some(key.post_id as u64 + 1)
                    },
                    limit: 1,
                },
            )
            .await?;
        if !self.is_current()
            || !page
                .items
                .iter()
                .any(|item| item.post_id == key.post_id as u64 && item.post.is_some())
        {
            return Err(AppError::cancelled());
        }
        Ok(())
    }
}

impl AccountCollections {
    pub(crate) async fn preview_page(
        &self,
        site: Site,
        query: MirrorQuery,
    ) -> Result<(MirrorPage, Arc<AccountPreviewScope>), AppError> {
        if query.limit > 24 || !query.favorites_only {
            return Err(AppError::new("invalid_input", "账号缩略图每页最多24条收藏"));
        }
        let sessions = self.sessions.lock().await;
        sessions.auth.account_read(site)?;
        let session = Self::mirror_session(&sessions, site)?;
        let scope = Arc::new(AccountPreviewScope {
            session: session.clone(),
            site,
            changed: self.cancellations[index(site)].subscribe(),
        });
        let page = self.storage.read_mirror(session, query).await?;
        if !scope.is_current() {
            return Err(AppError::cancelled());
        }
        Ok((page, scope))
    }
}
