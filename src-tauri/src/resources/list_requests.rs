//! 列表读取的取消独立于图片租约、账号和下载；迟到的旧取消不影响新代次。
use crate::core::AppError;
use tokio::sync::watch;

pub(super) struct ListRequests {
    cancelled: watch::Sender<u64>,
}

impl Default for ListRequests {
    fn default() -> Self {
        let (cancelled, _) = watch::channel(0);
        Self { cancelled }
    }
}

impl ListRequests {
    pub fn cancel(&self, generation: u64) -> Result<(), AppError> {
        if !(1..=9_007_199_254_740_991).contains(&generation) {
            return Err(AppError::new("invalid_input", "列表请求代次无效"));
        }
        self.cancelled.send_if_modified(|current| {
            if generation > *current {
                *current = generation;
                true
            } else {
                false
            }
        });
        Ok(())
    }

    pub fn is_cancelled(&self, generation: u64) -> bool {
        generation <= *self.cancelled.borrow()
    }

    pub async fn cancelled(&self, generation: u64) {
        let mut receiver = self.cancelled.subscribe();
        let _ = receiver.wait_for(|current| generation <= *current).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn cancellation_before_subscription_is_not_lost_and_is_idempotent() {
        let requests = ListRequests::default();
        requests.cancel(7).unwrap();
        requests.cancel(7).unwrap();
        requests.cancel(3).unwrap();
        assert!(requests.is_cancelled(7));
        assert!(!requests.is_cancelled(8));
        tokio::time::timeout(Duration::from_secs(1), requests.cancelled(7))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn stale_cancel_does_not_stop_new_request_and_current_cancel_wakes_it() {
        let requests = ListRequests::default();
        let waiting = requests.cancelled(8);
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(Duration::from_millis(5), &mut waiting)
                .await
                .is_err()
        );
        requests.cancel(7).unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(5), &mut waiting)
                .await
                .is_err()
        );
        requests.cancel(8).unwrap();
        tokio::time::timeout(Duration::from_secs(1), &mut waiting)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn cancellation_drops_pending_work_and_releases_its_permit() {
        let requests = ListRequests::default();
        let slots = tokio::sync::Semaphore::new(1);
        let permit = slots.try_acquire().unwrap();
        let work = async move {
            let _permit = permit;
            std::future::pending::<()>().await;
        };
        requests.cancel(1).unwrap();
        tokio::select! {
            _ = requests.cancelled(1) => {},
            _ = work => panic!("取消前不应完成"),
        }
        assert_eq!(slots.available_permits(), 1);
    }

    #[test]
    fn invalid_ipc_generation_does_not_change_cancellation_state() {
        let requests = ListRequests::default();
        for generation in [0, 9_007_199_254_740_992, u64::MAX] {
            assert_eq!(
                requests.cancel(generation).unwrap_err().code,
                "invalid_input"
            );
        }
        assert!(!requests.is_cancelled(1));
        requests.cancel(9_007_199_254_740_991).unwrap();
        assert!(requests.is_cancelled(9_007_199_254_740_991));
    }
}
