//! 统计文件的跨进程锁。

use std::fs::{File, OpenOptions};
use std::path::Path;

pub(crate) struct FileLock {
    file: File,
}

impl FileLock {
    pub(crate) fn acquire(path: &Path) -> Option<Self> {
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .open(path)
            .ok()?;
        file.lock().ok()?;
        Some(Self { file })
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}
