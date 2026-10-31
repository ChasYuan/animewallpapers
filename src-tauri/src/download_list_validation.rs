//! 独立下载列表状态冒烟：故障和行数据均为合成，不保存文件或任务。
use crate::{
    core::{AppError, Site, image::FileFormat},
    storage::download_tasks::{DownloadPage, DownloadTask},
};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

static CONTROL: AtomicU8 = AtomicU8::new(1);
static SLOW_STARTED: AtomicUsize = AtomicUsize::new(0);
static SLOW_FINISHED: AtomicUsize = AtomicUsize::new(0);

#[derive(serde::Serialize)]
pub struct ReadStats {
    started: usize,
    finished: usize,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Pass,
    SlowFailure,
    Failure,
    Records,
    SlowRecords,
    Pages,
    LargeIntegers,
    UnsafeIds,
    DuplicateIds,
    InvalidCursor,
    UnorderedRecords,
    Stats,
}

fn enabled() -> bool {
    std::env::var("ANIMEWALLPAPER_SMOKE").as_deref() == Ok("download-list-states")
}

pub fn control(control: Control) -> Result<ReadStats, AppError> {
    if !enabled() {
        return Err(AppError::new("invalid_input", "仅供下载列表状态测试"));
    }
    let value = match control {
        Control::Pass => 0,
        Control::SlowFailure => 1,
        Control::Failure => 2,
        Control::Records => 3,
        Control::SlowRecords => 4,
        Control::Pages => 5,
        Control::LargeIntegers => 10,
        Control::UnsafeIds => 6,
        Control::DuplicateIds => 7,
        Control::InvalidCursor => 8,
        Control::UnorderedRecords => 9,
        Control::Stats => CONTROL.load(Ordering::SeqCst),
    };
    if !matches!(control, Control::Stats) {
        CONTROL.store(value, Ordering::SeqCst);
    }
    Ok(ReadStats {
        started: SLOW_STARTED.load(Ordering::SeqCst),
        finished: SLOW_FINISHED.load(Ordering::SeqCst),
    })
}

pub async fn page(before: Option<i64>) -> Result<Option<DownloadPage>, AppError> {
    if !enabled() {
        return Ok(None);
    }
    let control = CONTROL.load(Ordering::SeqCst);
    if control == 4 {
        SLOW_STARTED.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        SLOW_FINISHED.fetch_add(1, Ordering::SeqCst);
    }
    match control {
        1 => {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            Err(AppError::new("storage", "合成读取故障"))
        }
        2 => Err(AppError::new("storage", "合成读取故障")),
        3 | 4 => Ok(Some(DownloadPage {
            items: if before.is_some() {
                Vec::new()
            } else {
                vec![task(1)]
            },
            next_before: before.is_none().then_some(1),
        })),
        5 => Ok(Some(DownloadPage {
            items: if before.is_some() {
                (973..=976).rev().map(task).collect()
            } else {
                (977..=1000).rev().map(task).collect()
            },
            next_before: before.is_none().then_some(977),
        })),
        6..=9 => Ok(Some(DownloadPage {
            items: match control {
                6 => vec![task(0)],
                7 => vec![task(1), task(1)],
                8 => vec![task(1)],
                _ => vec![task(1), task(2)],
            },
            next_before: (control == 8).then_some(2),
        })),
        10 => {
            let offset = 9_007_199_254_741_000_i64;
            let range = if before.is_some() { 1..=4 } else { 5..=28 };
            Ok(Some(DownloadPage {
                items: range
                    .rev()
                    .map(|id| {
                        let mut row = task(id);
                        row.task_id = if id == 28 {
                            i64::MAX
                        } else {
                            row.task_id + offset
                        };
                        row.revision = offset;
                        row
                    })
                    .collect(),
                next_before: before.is_none().then_some(offset + 5),
            }))
        }
        _ => Ok(None),
    }
}

fn task(task_id: i64) -> DownloadTask {
    DownloadTask {
        task_id,
        site: Site::Yandere,
        post_id: task_id as u64,
        destination: if task_id == 1000 {
            format!(
                "/合成长路径/含  空格\n和换行\t目录/{}/图片.jpg",
                "很长的本地目录/".repeat(80)
            )
        } else {
            "合成状态记录（没有文件）".into()
        },
        variant: "preview".into(),
        format: FileFormat::Jpeg,
        state: "paused".into(),
        revision: 0,
        expected_bytes: 1024,
        committed_bytes: 0,
        sha256: None,
        width: Some(10),
        height: Some(10),
        needs_verification: true,
        error_code: Some("interrupted".into()),
    }
}
