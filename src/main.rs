use chaoxing_notes::{Command, browser, cli};
use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "chaoxing-notes",
    version,
    about = "学习通笔记同步（加密/分片/附件）"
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
    cmd: Command,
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
