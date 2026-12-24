//! 跨进程同步锁：Obsidian 插件与 ru41 notes job 可能同时触发，
//! 它们共用同一份 state/manifest，必须串行。
use anyhow::{bail, Result};
use std::fs::OpenOptions;
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;

pub struct SyncLock {
    _file: std::fs::File,
}

fn lock_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/state/chaoxing-notes/sync.lock")
}

/// 获取排他锁；忙则等待（最多 10 分钟），避免长时间同步被另一侧打断。
pub async fn acquire() -> Result<SyncLock> {
    let path = lock_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)?;
    let fd = file.as_raw_fd();
    for _ in 0..600 {
        let rc = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            return Ok(SyncLock { _file: file });
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    bail!("另一个同步进程持有锁超过 10 分钟（{}）", path.display())
}
