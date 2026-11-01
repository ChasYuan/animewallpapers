//! 自有helper取消通道的私有临时目录，不存网页正文。
use crate::core::AppError;
use std::{os::unix::fs::DirBuilderExt, path::PathBuf};
fn failure(_: &'static str) -> AppError {
    AppError::new("native_scratch", "无法创建网页会话临时目录")
}
pub(crate) struct Scratch(pub(crate) PathBuf);
impl Scratch {
    pub(crate) fn new() -> Result<Self, AppError> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| failure("native_scratch"))?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "animewallpaper-konachan-bounded-{}-{nonce}",
            std::process::id()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|_| failure("native_scratch"))?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
