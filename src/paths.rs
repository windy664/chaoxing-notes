//! 各平台的状态/配置目录（原本散在 5 个文件里的 `std::env::var("HOME")`）。
//!
//! unix 路径与历史完全一致（`~/.local/state/...`、`~/.config/...`），
//! 不能改——生产机的 manifest / state / 密钥都在那儿。
//! Windows 没有 `HOME`（老代码会退化成当前目录 `.`，等于状态和锁到处乱飞）：
//! 改用 `LOCALAPPDATA`（状态）与 `APPDATA`（配置）。
use std::path::PathBuf;

/// 可变状态根：manifest / state / 锁 / 浏览器 profile。
pub fn state_base() -> PathBuf {
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local);
        }
    } else {
        if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
            return PathBuf::from(xdg);
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local/state");
        }
    }
    std::env::temp_dir().join("chaoxing-notes-state")
}

/// 配置根：加密密钥。
pub fn config_base() -> PathBuf {
    if cfg!(windows) {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata);
        }
    } else {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg);
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".config");
        }
    }
    std::env::temp_dir().join("chaoxing-notes-config")
}
