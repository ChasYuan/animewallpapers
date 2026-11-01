//! 自有父子进程间的固定8字节取消代次。不传Cookie／URL／正文。
use crate::core::AppError;
use std::{
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::Path,
    ptr::NonNull,
    sync::atomic::{AtomicU64, Ordering},
};
#[repr(C)]
struct Signals {
    cancel: AtomicU64,
}
const BYTES: usize = std::mem::size_of::<Signals>();
pub(crate) struct CancelSlot(NonNull<Signals>);
// SAFETY: 映射页始终有效，每个8字节存储仅通过对齐的AtomicU64访问，Drop在最后一个Arc后发生。
unsafe impl Send for CancelSlot {}
// SAFETY: 同上；MAP_SHARED将该原子存储映射到自有父子进程的同一页。
unsafe impl Sync for CancelSlot {}
impl CancelSlot {
    pub(crate) fn create(root: &Path) -> Result<Self, AppError> {
        let fail = || AppError::new("native_cancel_slot", "无法建立原生请求取消通道");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join("cancel-id"))
            .map_err(|_| fail())?;
        file.set_len(BYTES as u64).map_err(|_| fail())?;
        let metadata = file.metadata().map_err(|_| fail())?;
        if !metadata.is_file() || metadata.len() != BYTES as u64 {
            return Err(fail());
        }
        // SAFETY: 普通文件长度匹配Signals；mmap按页对齐，初始零值是有效AtomicU64表示。
        let pointer = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                BYTES,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if pointer == libc::MAP_FAILED {
            return Err(fail());
        }
        NonNull::new(pointer.cast()).map(Self).ok_or_else(fail)
    }
    pub(crate) fn cancel(&self, id: u64) {
        // SAFETY: 对齐的共享原子；单调代次避免迟到的旧取消覆盖较新的请求。
        unsafe { self.0.as_ref() }
            .cancel
            .fetch_max(id, Ordering::Release);
    }
}
impl Drop for CancelSlot {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.0.as_ptr().cast(), BYTES);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapped_signals_are_shared_monotonic_and_reject_wrong_files() {
        let root = crate::site_access::scratch::Scratch::new().unwrap();
        {
            let parent = CancelSlot::create(&root.0).unwrap();
            parent.cancel(5);
            parent.cancel(3);
            let bytes: [u8; 8] = std::fs::read(root.0.join("cancel-id"))
                .unwrap()
                .try_into()
                .unwrap();
            assert_eq!(u64::from_ne_bytes(bytes), 5);
        }
        std::fs::write(root.0.join("cancel-id"), [0; 7]).unwrap();
        assert!(CancelSlot::create(&root.0).is_err());
        std::fs::remove_file(root.0.join("cancel-id")).unwrap();
        std::fs::write(root.0.join("other"), [0; 16]).unwrap();
        std::os::unix::fs::symlink(root.0.join("other"), root.0.join("cancel-id")).unwrap();
        assert!(CancelSlot::create(&root.0).is_err());
    }
}
