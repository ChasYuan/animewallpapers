//! 只在独立场景持久创建合成任务并篡改／丢弃回执，不启动正文传输或创建图片。
use super::{DownloadTask, Downloads};
use crate::{core::AppError, resources::Resources};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
static OUTCOME: AtomicU8 = AtomicU8::new(0);
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static PREFERENCE: AtomicU8 = AtomicU8::new(0);

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Success,
    Lost,
    WrongPost,
    WrongVariant,
    InvalidId,
    SlowLost,
    PreferenceSlow,
    PreferenceFailure,
}

#[tauri::command]
pub fn configure_download_submission_smoke(outcome: Outcome) -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("download-submission") {
        return Err(AppError::new("invalid_input", "仅供保存回执夹具"));
    }
    OUTCOME.store(
        match outcome {
            Outcome::Success => 0,
            Outcome::Lost => 1,
            Outcome::WrongPost => 2,
            Outcome::WrongVariant => 3,
            Outcome::InvalidId => 4,
            Outcome::SlowLost => 5,
            Outcome::PreferenceSlow => {
                PREFERENCE.store(1, Ordering::SeqCst);
                return Ok(());
            }
            Outcome::PreferenceFailure => {
                PREFERENCE.store(2, Ordering::SeqCst);
                return Ok(());
            }
        },
        Ordering::SeqCst,
    );
    Ok(())
}

pub async fn before_preference_read() -> Result<(), AppError> {
    if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("download-submission") {
        return Ok(());
    }
    match PREFERENCE.swap(0, Ordering::SeqCst) {
        1 => tokio::time::sleep(std::time::Duration::from_millis(400)).await,
        2 => return Err(AppError::new("storage", "合成快捷保存设置读取失败")),
        _ => {}
    }
    Ok(())
}

impl Downloads {
    pub(crate) async fn submission_smoke(
        &self,
        resources: &Resources,
        token: &str,
        variant: &str,
    ) -> Option<Result<DownloadTask, AppError>> {
        if std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() != Ok("download-submission") {
            return None;
        }
        Some(self.synthetic_submission(resources, token, variant).await)
    }
    async fn synthetic_submission(
        &self,
        resources: &Resources,
        token: &str,
        variant: &str,
    ) -> Result<DownloadTask, AppError> {
        let denied = || AppError::new("invalid_input", "保存回执夹具不可用");
        if !resources
            .entries
            .lock()
            .expect("资源表锁")
            .get(token)
            .is_some_and(|entry| {
                entry.authority.is_none()
                    && resources.current(entry.generation)
                    && matches!(&entry.source, crate::resources::Source::Offline(_))
            })
        {
            return Err(denied());
        }
        let post = resources
            .posts
            .lock()
            .expect("图片元数据锁")
            .get(token)
            .cloned()
            .ok_or_else(denied)?;
        if !matches!(post.post_id, 1270237 | 1270235 | 1270233)
            || post.site != crate::core::Site::Yandere
        {
            return Err(denied());
        }
        let sequence = SEQUENCE.fetch_add(1, Ordering::SeqCst);
        if sequence >= 16 {
            return Err(denied());
        }
        let path = self
            .directory
            .join(format!("receipt-{sequence}-{variant}.jpg"))
            .to_str()
            .ok_or_else(denied)?
            .to_owned();
        let mut task = match variant {
            "preview" => {
                self.storage
                    .create_download(post.site, post.post_id, path)
                    .await?
            }
            "sample" => {
                self.storage
                    .create_sample_download(post.site, post.post_id, path)
                    .await?
            }
            "jpeg" => {
                self.storage
                    .create_jpeg_download(post.site, post.post_id, path)
                    .await?
            }
            _ => return Err(denied()),
        };
        match OUTCOME.swap(0, Ordering::SeqCst) {
            1 => return Err(AppError::new("storage", "合成任务已持久创建但回执丢失")),
            2 => task.post_id = 1270233,
            3 => task.variant = "original".into(),
            4 => task.task_id = 9_007_199_254_740_992,
            5 => {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                return Err(AppError::new("storage", "合成迟到回执丢失"));
            }
            _ => {}
        }
        Ok(task)
    }
}
