//! 单次有界收藏文件传输；只接收文本，不接收任意路径或源站操作。
use crate::core::AppError;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
const MAX_BYTES: usize = 16 * 1024 * 1024;
#[derive(Default)]
pub(super) struct Imports(Mutex<State>);
#[derive(Default)]
struct State {
    next: u64,
    pending: Option<Pending>,
}
struct Pending {
    id: u64,
    json: String,
    touched: Instant,
}
impl Imports {
    pub fn begin(&self) -> Result<u64, AppError> {
        let mut state = self.0.lock().expect("收藏导入锁");
        if state
            .pending
            .as_ref()
            .is_some_and(|value| value.touched.elapsed() < Duration::from_secs(30))
        {
            return Err(AppError::new("import_busy", "已有收藏导入尚未结束"));
        }
        state.next = state
            .next
            .checked_add(1)
            .filter(|id| *id <= 9_007_199_254_740_991)
            .ok_or_else(AppError::cancelled)?;
        let id = state.next;
        state.pending = Some(Pending {
            id,
            json: String::new(),
            touched: Instant::now(),
        });
        Ok(id)
    }
    pub fn append(&self, id: u64, chunk: &str) -> Result<(), AppError> {
        let mut state = self.0.lock().expect("收藏导入锁");
        let pending = state
            .pending
            .as_mut()
            .filter(|value| value.id == id)
            .ok_or_else(AppError::cancelled)?;
        if pending.touched.elapsed() >= Duration::from_secs(30)
            || chunk.len() > 8192
            || pending.json.len() + chunk.len() > MAX_BYTES
        {
            state.pending = None;
            return Err(AppError::new(
                "import_format",
                "收藏文件超出传输边界或已过期",
            ));
        }
        pending.json.push_str(chunk);
        pending.touched = Instant::now();
        Ok(())
    }
    pub fn take(&self, id: u64) -> Result<String, AppError> {
        let mut state = self.0.lock().expect("收藏导入锁");
        if !state.pending.as_ref().is_some_and(|value| value.id == id) {
            return Err(AppError::cancelled());
        }
        let pending = state.pending.take().expect("已核对传输");
        if pending.touched.elapsed() >= Duration::from_secs(30) {
            return Err(AppError::cancelled());
        }
        Ok(pending.json)
    }
    pub fn cancel(&self, id: u64) {
        let mut state = self.0.lock().expect("收藏导入锁");
        if state.pending.as_ref().is_some_and(|value| value.id == id) {
            state.pending = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_transfer_rejects_overlap_stale_ids_expiry_and_overflow() {
        let imports = Imports::default();
        let id = imports.begin().unwrap();
        assert!(imports.begin().is_err());
        imports.append(id, "中文🌸").unwrap();
        assert!(imports.append(id + 1, "x").is_err());
        imports.cancel(id + 1);
        assert_eq!(imports.take(id).unwrap(), "中文🌸");
        assert!(imports.take(id).is_err());
        let id = imports.begin().unwrap();
        for _ in 0..2048 {
            imports.append(id, &"x".repeat(8192)).unwrap();
        }
        assert!(imports.append(id, "x").is_err());
        assert!(imports.take(id).is_err());
        let id = imports.begin().unwrap();
        imports.0.lock().unwrap().pending.as_mut().unwrap().touched =
            Instant::now() - Duration::from_secs(31);
        assert!(imports.take(id).is_err());
        let id = imports.begin().unwrap();
        imports.cancel(id);
        assert!(imports.take(id).is_err());
    }
}
