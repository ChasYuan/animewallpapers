//! 同一进程内，下一存储线程须等旧连接真正析构后才做私有预检。
use crate::core::AppError;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock, Weak},
    time::Duration,
};

#[derive(Default)]
struct Gate {
    active: Mutex<bool>,
    wake: Condvar,
}
static GATES: OnceLock<Mutex<HashMap<PathBuf, Weak<Gate>>>> = OnceLock::new();

pub(super) struct Lease {
    gate: Arc<Gate>,
    directory: PathBuf,
}

fn failure() -> AppError {
    AppError::new(
        "storage_busy",
        "本地数据线程仍在使用或关闭此数据库；请稍后重试，原数据与快照保留",
    )
}

impl Lease {
    pub(super) fn acquire(directory: &Path) -> Result<Self, AppError> {
        Self::acquire_with_timeout(directory, Duration::from_secs(1))
    }
    fn acquire_with_timeout(directory: &Path, timeout: Duration) -> Result<Self, AppError> {
        let directory = crate::platform::files::canonical_path(directory).map_err(|_| failure())?;
        let gate = {
            let mut gates = GATES
                .get_or_init(Default::default)
                .lock()
                .map_err(|_| failure())?;
            gates.retain(|_, gate| gate.strong_count() > 0);
            match gates.get(&directory).and_then(Weak::upgrade) {
                Some(gate) => gate,
                None => {
                    let gate = Arc::new(Gate::default());
                    gates.insert(directory.clone(), Arc::downgrade(&gate));
                    gate
                }
            }
        };
        let active = gate.active.lock().map_err(|_| failure())?;
        let (mut active, _) = gate
            .wake
            .wait_timeout_while(active, timeout, |active| *active)
            .map_err(|_| failure())?;
        if *active {
            return Err(failure());
        }
        *active = true;
        drop(active);
        Ok(Self { gate, directory })
    }
    pub(super) fn directory(&self) -> &Path {
        &self.directory
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut active) = self.gate.active.lock() {
            *active = false;
            self.gate.wake.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busy_aliases_wait_and_different_directories_remain_independent() {
        let root = std::env::temp_dir().join(format!(
            "animewallpaper-lifecycle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let other = root.join("other");
        std::fs::create_dir(&other).unwrap();
        let first = Lease::acquire(&root).unwrap();
        let separate = Lease::acquire(&other).unwrap();
        assert_eq!(
            Lease::acquire_with_timeout(&root.join("other/.."), Duration::from_millis(5))
                .err()
                .unwrap()
                .code,
            "storage_busy"
        );
        drop(first);
        let reopened = Lease::acquire(&root).unwrap();
        drop(reopened);
        drop(separate);
        std::fs::remove_dir_all(root).unwrap();
    }
}
