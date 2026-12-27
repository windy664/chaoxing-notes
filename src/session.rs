//! 会话选择：cookies（纯 HTTP）/ 自拉 Chromium / 外部 CDP。
//!
//! 宿主（ru41、Obsidian 插件）不该各自复制这套判断：插件把配置变参数，
//! ru41 直接构造 [`Session`] 调 [`Session::run`]，二进制 `main` 也走这里。
use crate::{browser, cli_run, cli_run_with_cookies, Command};
use anyhow::Result;
use std::path::PathBuf;

pub const DEFAULT_CDP: &str = "http://127.0.0.1:9222";

#[derive(Debug, Clone)]
pub struct Session {
    /// 外部已登录学习通的 Chromium CDP 端点。
    pub cdp: String,
    /// 没有 cookies 时是否自己拉起 Chromium（持久 profile）。
    pub spawn_browser: bool,
    pub headless: bool,
    pub profile_dir: Option<PathBuf>,
    /// cookies.json（ru41 / chaoxing 插件格式）：给了就走纯 HTTP，不启动浏览器。
    pub cookies: Option<PathBuf>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            cdp: DEFAULT_CDP.to_string(),
            spawn_browser: false,
            headless: true,
            profile_dir: None,
            cookies: None,
        }
    }
}

impl Session {
    pub fn new(cdp: impl Into<String>) -> Self {
        Self {
            cdp: cdp.into(),
            ..Self::default()
        }
    }

    /// 执行一条引擎命令。cookies 优先；否则按 `spawn_browser` 决定是否拉起浏览器，
    /// 没拉起来就用 `cdp` 连外部浏览器。
    pub async fn run(&self, cmd: &Command) -> Result<serde_json::Value> {
        let guard = if self.cookies.is_none() && self.spawn_browser {
            Some(browser::spawn(self.headless, self.profile_dir.clone())?)
        } else {
            None
        };
        let cdp = match &guard {
            Some(s) => s.cdp.as_str(),
            None => self.cdp.as_str(),
        };
        let out = match self.cookies.as_deref() {
            Some(path) => cli_run_with_cookies(cdp, path, cmd).await,
            None => cli_run(cdp, cmd).await,
        };
        drop(guard);
        out
    }
}
