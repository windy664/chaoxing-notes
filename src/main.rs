mod browser;
mod cdp;
mod chaoxing;
mod cldisk;
mod cli;
mod crypto;
mod files;
mod sync;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "chaoxing-notes",
    version,
    about = "学习通笔记同步（加密/分片/图片）"
)]
struct Cli {
    /// 已登录学习通的 Chromium CDP 端点
    #[arg(long, default_value = "http://127.0.0.1:9222")]
    cdp: String,
    /// 自己拉起 Chromium（持久 profile），不用手动开浏览器
    #[arg(long)]
    spawn_browser: bool,
    /// 拉起的 Chromium 用 headless（首次登录时不要加）
    #[arg(long)]
    headless: bool,
    /// 拉起的 Chromium profile 目录（默认 ~/.local/state/chaoxing-notes/browser-profile）
    #[arg(long)]
    profile_dir: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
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
        /// 只处理含图片引用的笔记（用于把已有图片迁移到学习通）
        #[arg(long)]
        images_only: bool,
        /// 全量重写：把 frontmatter 与原始路径一起加密上传（迁移用）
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

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let guard = if cli.spawn_browser {
        match browser::spawn(cli.headless, cli.profile_dir.clone()) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let cdp = match &guard {
        Some(s) => s.cdp.clone(),
        None => cli.cdp.clone(),
    };
    match cli::run(&cdp, &cli.cmd).await {
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap()),
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }
}
