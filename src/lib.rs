//! 学习通云笔记/云盘同步引擎。
//!
//! 独立二进制是 `chaoxing-notes`；宿主（如 ru41）把本 crate 当库用：
//! `chaoxing_notes::Session { .. }.run(&Command::Run { .. })`。
//! cookies / 自拉浏览器 / 外部 CDP 的选择在 [`Session`] 里，宿主不要各自复制。
//! 上层如果需要更抽象的笔记后端，可在自己的 `NotesBackend` 里调用这里。
pub mod browser;
pub mod cdp;
pub mod chaoxing;
pub mod cldisk;
pub mod cli;
pub mod crypto;
pub mod files;
pub mod lock;
pub mod paths;
pub mod session;
pub mod sync;

pub use session::Session;
pub mod ydoc;

use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand, Debug, Clone)]
pub enum Command {
    /// 从云端现有笔记重建 path↔cid state（不上传、不改云端）
    Bootstrap {
        #[arg(long)]
        folder: String,
        #[arg(long)]
        vault: PathBuf,
        #[arg(long, default_value_t = 10)]
        depth: u32,
    },
    /// 同步一轮：先推本地改动，再拉远端
    Run {
        #[arg(long)]
        folder: String,
        #[arg(long)]
        vault: PathBuf,
        #[arg(long, default_value_t = 10)]
        depth: u32,
        /// 只处理带附件引用的笔记
        #[arg(long)]
        images_only: bool,
        /// 全量：上传全部非 md 文件，并完整重传正文（含 frontmatter）
        #[arg(long)]
        full: bool,
    },
    /// 拉取一个文件夹（递归）
    Pull {
        #[arg(long)]
        folder: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        depth: u32,
    },
    /// 上传一个 Markdown 文件
    Push {
        #[arg(long)]
        folder: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        title: Option<String>,
    },
    /// 列出文件夹
    Folders {
        #[arg(long, default_value = "root")]
        parent: String,
    },
    /// 查看 Vault 状态
    Status,
    /// 建文件夹
    Mkfolder {
        #[arg(long, default_value = "root")]
        parent: String,
        #[arg(long)]
        name: String,
    },
    /// 删文件夹
    Rmfolder {
        #[arg(long)]
        cid: String,
    },
}

/// 执行一条引擎命令；返回结构化 JSON（与 CLI 输出一致）。
pub async fn cli_run(cdp: &str, cmd: &Command) -> anyhow::Result<serde_json::Value> {
    cli::run(cdp, cmd).await
}

/// 同上，但可以走 cookie 文件（纯 HTTP，服务器无需 Chromium）。
pub async fn cli_run_with_cookies(
    cdp: &str,
    cookies: &std::path::Path,
    cmd: &Command,
) -> anyhow::Result<serde_json::Value> {
    cli::run_opts(cdp, Some(cookies), cmd).await
}
