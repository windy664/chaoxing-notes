//! 需要时自己拉起一个 Chromium（持久 profile），省去手动起浏览器。
use anyhow::{anyhow, bail, Context, Result};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Spawned {
    child: Child,
    pub cdp: String,
}

impl Drop for Spawned {
    fn drop(&mut self) {
        // unix：杀整个进程组，避免 Chromium 子进程残留。
        // Windows：没有进程组语义，只杀直接子进程（Chrome 退出时自己的 renderer 会跟着退）。
        #[cfg(unix)]
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
fn find_chromium() -> Result<String> {
    if let Ok(p) = std::env::var("CHROME_BIN") {
        return Ok(p);
    }
    for name in [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "chrome",
    ] {
        if Command::new("sh")
            .arg("-c")
            .arg(format!("command -v {name}"))
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Ok(name.to_string());
        }
    }
    bail!("找不到 Chromium；设置 CHROME_BIN 或安装 chromium")
}

/// Windows 没有 `command -v`：按安装目录找 Chrome / Edge。
#[cfg(windows)]
fn find_chromium() -> Result<String> {
    if let Ok(p) = std::env::var("CHROME_BIN") {
        return Ok(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        let Ok(base) = std::env::var(var) else {
            continue;
        };
        let base = PathBuf::from(base);
        candidates.push(base.join("Google/Chrome/Application/chrome.exe"));
        candidates.push(base.join("Microsoft/Edge/Application/msedge.exe"));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
        .ok_or_else(|| anyhow!("找不到 Chrome/Edge；设置 CHROME_BIN 指向 chrome.exe"))
}

pub fn profile_dir() -> PathBuf {
    crate::paths::state_base().join("chaoxing-notes/browser-profile")
}

pub fn spawn(headless: bool, profile: Option<PathBuf>) -> Result<Spawned> {
    let bin = find_chromium()?;
    let profile = profile.unwrap_or_else(profile_dir);
    std::fs::create_dir_all(&profile)
        .with_context(|| format!("创建 profile 目录失败: {}", profile.display()))?;
    // 清掉旧的端口文件，避免读到上一次的
    let port_file = profile.join("DevToolsActivePort");
    let _ = std::fs::remove_file(&port_file);
    let mut cmd = Command::new(&bin);
    cmd.arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-gpu")
        .arg("--disable-dev-shm-usage")
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if headless {
        cmd.arg("--headless=new");
    }
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn().with_context(|| format!("启动 {bin} 失败"))?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if let Ok(text) = std::fs::read_to_string(&port_file) {
            if let Some(port) = text
                .lines()
                .next()
                .and_then(|s| s.trim().parse::<u16>().ok())
            {
                let cdp = format!("http://127.0.0.1:{port}");
                return Ok(Spawned { child, cdp });
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = child.kill();
    Err(anyhow!("Chromium 启动超时（没有 DevToolsActivePort）"))
}
