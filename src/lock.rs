//! 跨进程同步锁：Obsidian 插件与 ru41 notes job 可能同时触发，
//! 它们共用同一份 state/manifest，必须串行。
//!
//! 用 `fs4` 的跨平台文件锁：unix 走 `flock(2)`，Windows 走 `LockFileEx`，
//! 同一份代码两个平台，不用各写一套。
use anyhow::{bail, Context, Result};
use fs4::fs_std::FileExt;
use std::fs::OpenOptions;
use std::path::PathBuf;

pub struct SyncLock {
    _file: std::fs::File,
}

fn lock_path() -> PathBuf {
    crate::paths::state_base().join("chaoxing-notes/sync.lock")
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
    for _ in 0..600 {
        // ⚠️ fs4 的语义是 `Ok(false)` = 别人持锁（不是 Err），`Ok(true)` 才是拿到。
        match file.try_lock_exclusive() {
            Ok(true) => return Ok(SyncLock { _file: file }),
            Ok(false) => {}
            Err(e) => return Err(e).context(format!("加锁失败（{}）", path.display())),
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    bail!("另一个同步进程持有锁超过 10 分钟（{}）", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同一进程里第二次抢锁必须失败（证明锁真的生效，不是空实现）。
    #[test]
    fn second_acquire_blocks_while_held() {
        let dir = std::env::temp_dir().join("cxnotes-lock-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sync.lock");
        let a = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert!(a.try_lock_exclusive().unwrap(), "第一次加锁应该成功");
        let b = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        // fs4 语义：Ok(false) = 拿不到（别人持锁），不是 Err。
        assert!(
            !b.try_lock_exclusive().unwrap(),
            "持锁期间第二次加锁必须被拒绝"
        );
        fs4::fs_std::FileExt::unlock(&a).unwrap();
        let _ = std::fs::remove_file(&path);
    }
}
