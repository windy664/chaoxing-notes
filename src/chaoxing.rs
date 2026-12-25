//! 学习通云笔记（noteyd）读写：列表/详情/编辑器驱动。
use crate::cdp::Cdp;
use crate::crypto;
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use serde_json::Value;
use tokio::time::{sleep, Duration};

pub const NOTE_BASE: &str = "https://noteyd.chaoxing.com/pc/note_notebook/myNotebooksLatest";

pub struct Chaoxing {
    /// 浏览器模式（编辑器回退、云盘 token 抓取仍可用）。
    pub cdp: Option<Cdp>,
    /// Cookie 模式：纯 HTTP，服务器无需 Chromium。
    http: Option<HttpSession>,
    /// 从云盘首页解析出的会话信息（两种模式都会缓存）。
    pub cldisk: Option<crate::cldisk::CldiskInfo>,
}

pub struct HttpSession {
    client: reqwest::Client,
    cookie: String,
}

impl HttpSession {
    fn cookies(&self) -> std::collections::HashMap<String, String> {
        self.cookie
            .split(';')
            .filter_map(|kv| kv.trim().split_once('='))
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct Folder {
    pub cid: String,
    pub name: String,
    pub pid: i64,
    pub count: i64,
}

#[derive(Debug, Clone)]
pub struct NoteItem {
    pub cid: String,
    pub title: String,
    pub content: String,
    /// 平台侧的更新时间（毫秒）；用于增量同步跳过未变化的笔记。
    pub update_time: i64,
}

#[derive(Debug, serde::Deserialize)]
struct PersistedCookie {
    domain: String,
    name: String,
    value: String,
}

impl Chaoxing {
    pub async fn open(cdp_base: &str) -> Result<Self> {
        let mut cdp = Cdp::connect(cdp_base).await?;
        cdp.nav(NOTE_BASE, 6000).await?;
        let title = cdp.eval_str("document.title").await?;
        if title.contains("登录") {
            bail!("学习通会话无效，请在浏览器里登录后再试");
        }
        Ok(Self {
            cdp: Some(cdp),
            http: None,
            cldisk: None,
        })
    }

    /// Cookie 模式：读 ru41/chaoxing 插件的 cookies.json，纯 HTTP 跑全部笔记操作。
    pub async fn open_cookies(path: &std::path::Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| anyhow!("读取 cookie 文件失败 {}: {e}", path.display()))?;
        let list: Vec<PersistedCookie> =
            serde_json::from_str(&raw).map_err(|e| anyhow!("cookie 文件不是 JSON 数组: {e}"))?;
        let mut parts = Vec::new();
        for c in list {
            if c.domain.ends_with("chaoxing.com") || c.domain.ends_with("cldisk.com") {
                parts.push(format!("{}={}", c.name, c.value));
            }
        }
        if parts.is_empty() {
            bail!("cookie 文件里没有 chaoxing/cldisk 的 Cookie");
        }
        let session = HttpSession {
            client: reqwest::Client::builder()
                .user_agent("Mozilla/5.0")
                .build()?,
            cookie: parts.join("; "),
        };
        let cx = Self {
            cdp: None,
            http: Some(session),
            cldisk: None,
        };
        Ok(cx)
    }

    pub fn has_browser(&self) -> bool {
        self.cdp.is_some()
    }

    async fn api_get(&mut self, path: &str) -> Result<Value> {
        if let Some(http) = &self.http {
            let raw = http
                .client
                .get(format!("https://noteyd.chaoxing.com{path}"))
                .header("Cookie", &http.cookie)
                .header("X-Requested-With", "XMLHttpRequest")
                .send()
                .await?
                .text()
                .await?;
            return Ok(
                serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({"__raw": raw}))
            );
        }
        let cdp = self.cdp.as_mut().ok_or_else(|| anyhow!("没有可用会话"))?;
        let p = serde_json::to_string(path)?;
        let js = format!(
            "fetch({p},{{credentials:'include',headers:{{'X-Requested-With':'XMLHttpRequest'}}}}).then(async r=>{{const t=await r.text();try{{return JSON.parse(t)}}catch{{return {{__raw:t}}}}}})"
        );
        cdp.eval(&js).await
    }

    async fn api_post(&mut self, path: &str, params: &[(&str, String)]) -> Result<Value> {
        if let Some(http) = &self.http {
            let raw = http
                .client
                .post(format!("https://noteyd.chaoxing.com{path}"))
                .header("Cookie", &http.cookie)
                .header("X-Requested-With", "XMLHttpRequest")
                .form(params)
                .send()
                .await?
                .text()
                .await?;
            return Ok(
                serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({"__raw": raw}))
            );
        }
        let cdp = self.cdp.as_mut().ok_or_else(|| anyhow!("没有可用会话"))?;
        let p = serde_json::to_string(path)?;
        let obj: serde_json::Map<String, Value> = params
            .iter()
            .map(|(k, v)| (k.to_string(), Value::String(v.clone())))
            .collect();
        let body = serde_json::to_string(&obj)?;
        let js = format!(
            "fetch({p},{{method:'POST',credentials:'include',headers:{{'X-Requested-With':'XMLHttpRequest','Content-Type':'application/x-www-form-urlencoded; charset=UTF-8'}},body:new URLSearchParams({body})}}).then(async r=>{{const t=await r.text();try{{return JSON.parse(t)}}catch{{return {{__raw:t}}}}}})"
        );
        cdp.eval(&js).await
    }

    /// 建立云盘会话：浏览器模式走页面导航；Cookie 模式直接抓云盘首页变量。
    pub async fn ensure_cldisk(&mut self) -> Result<()> {
        if self.cldisk.is_some() {
            return Ok(());
        }
        if let Some(http) = &self.http {
            let html = http
                .client
                .get("https://pan-yz.cldisk.com/pcuserpan/index")
                .header("Cookie", &http.cookie)
                .send()
                .await?
                .text()
                .await?;
            let pick = |key: &str| -> Option<String> {
                let re = regex::Regex::new(&format!(r#"{key}\s*=\s*"([^"]*)""#)).ok()?;
                re.captures(&html).map(|c| c[1].to_string())
            };
            let cookies = http.cookies();
            let info = crate::cldisk::CldiskInfo {
                root_id: pick("rootdir").ok_or_else(|| anyhow!("云盘首页缺少 rootdir"))?,
                root_enc: pick("encstr").ok_or_else(|| anyhow!("云盘首页缺少 encstr"))?,
                pan_token: pick("_token").ok_or_else(|| anyhow!("云盘首页缺少 _token"))?,
                puid: cookies.get("_uid").cloned().unwrap_or_default(),
                fid: cookies.get("fid").cloned().unwrap_or_default(),
                p_token: cookies.get("p_auth_token").cloned().unwrap_or_default(),
                cx_token: cookies.get("cx_p_token").cloned().unwrap_or_default(),
            };
            self.cldisk = Some(info);
            return Ok(());
        }
        let cdp = self.cdp.as_mut().ok_or_else(|| anyhow!("没有可用会话"))?;
        cdp.nav("https://i.chaoxing.com/base?ws=1", 5000).await?;
        let pan = cdp
            .eval_str(
                r"(()=>{const e=[...document.querySelectorAll('[onclick*=setUrl]')].find(x=>/云盘/.test(x.getAttribute('name')||x.innerText));if(!e)return '';const m=(e.getAttribute('onclick')||'').match(/setUrl\('[^']*','([^']+)'/);return m?m[1]:''})()",
            )
            .await?;
        if pan.starts_with("http") {
            cdp.nav(&pan, 6000).await?;
        }
        Ok(())
    }

    pub async fn list_folders(&mut self, parent: &str) -> Result<Vec<Folder>> {
        let path = if parent == "root" {
            "/pc/note_notebook/getNotebooksLatest?querySubFolder=0&pageSize=1000".to_string()
        } else {
            format!(
                "/pc/note_notebook/getNotebooksLatest?querySubFolder=1&notebookCid={parent}&pageSize=1000"
            )
        };
        let v = self.api_get(&path).await?;
        let key = crypto::load_key().ok();
        let mut out = Vec::new();
        for b in v["msg"]["list"].as_array().cloned().unwrap_or_default() {
            let raw_name = b["name"].as_str().unwrap_or("").to_string();
            let name = match (&key, crypto::is_encoded_name(&raw_name)) {
                (Some(k), true) => crypto::decode_name(&raw_name, k).unwrap_or(raw_name.clone()),
                _ => raw_name.clone(),
            };
            out.push(Folder {
                cid: b["cid"].as_str().unwrap_or("").to_string(),
                name,
                pid: b["pid"].as_i64().unwrap_or(0),
                count: b["count"].as_i64().unwrap_or(0),
            });
        }
        Ok(out)
    }

    pub async fn find_folder(&mut self, name: &str) -> Result<Option<Folder>> {
        Ok(self
            .list_folders("root")
            .await?
            .into_iter()
            .find(|f| f.name == name))
    }

    pub async fn notebook_count(&mut self, cid: &str) -> Result<i64> {
        let v = self
            .api_get(&format!("/pc/note_notebook/getNotebook?cid={cid}"))
            .await?;
        Ok(v["msg"]["notebook"]["note_count"].as_i64().unwrap_or(0))
    }

    pub async fn list_notes(&mut self, folder_cid: &str) -> Result<Vec<NoteItem>> {
        let path = format!(
            "/pc/note_note/myNotesLatest?notebookCid={folder_cid}&kw=&offsetValue=&top=0&maxW=80&pageSize=1000&showCollection=0&searchType=0&_t=1"
        );
        let v = self.api_get(&path).await?;
        let key = crypto::load_key().ok();
        let mut out = Vec::new();
        for n in v["msg"]["list"].as_array().cloned().unwrap_or_default() {
            let raw = n["title"].as_str().unwrap_or("").to_string();
            let title = match (&key, crypto::is_encoded_name(&raw)) {
                (Some(k), true) => crypto::decode_name(&raw, k).unwrap_or(raw.clone()),
                _ => raw.clone(),
            };
            out.push(NoteItem {
                cid: n["cid"].as_str().unwrap_or("").to_string(),
                title,
                content: n["content"].as_str().unwrap_or("").to_string(),
                update_time: n["updateTime"].as_i64().unwrap_or(0),
            });
        }
        Ok(out)
    }

    pub async fn note_content(&mut self, cid: &str) -> Result<String> {
        let v = self
            .api_get(&format!(
                "/pc/note_note/getNoteDetail?cid={cid}&needCoopResource=0"
            ))
            .await?;
        Ok(v["msg"]["note"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string())
    }

    pub async fn create_folder(&mut self, parent: &str, name: &str) -> Result<String> {
        let cid = uuid();
        let v = self
            .api_post(
                "/pc/note_notebook/createNotebookLatest",
                &[
                    ("name", encode_component(name)),
                    ("notebookPCid", parent.to_string()),
                    ("cid", cid.clone()),
                    ("sort", "1".into()),
                    ("_t", now_ms().to_string()),
                ],
            )
            .await?;
        if v["result"].as_i64() != Some(1) {
            bail!("建文件夹失败: {v}");
        }
        // 服务端可能换 cid，重新查
        sleep(Duration::from_millis(800)).await;
        if let Some(f) = self
            .list_folders(parent)
            .await?
            .into_iter()
            .find(|f| f.name == name)
        {
            return Ok(f.cid);
        }
        Ok(cid)
    }

    pub async fn delete_notes(&mut self, cids: &[String]) -> Result<()> {
        if cids.is_empty() {
            return Ok(());
        }
        let v = self
            .api_post(
                "/pc/note_note/deleteNoteInBulk",
                &[("noteCids", cids.join(",")), ("_t", now_ms().to_string())],
            )
            .await?;
        let ok = v["result"].as_i64() == Some(1)
            || v["msg"].as_str().unwrap_or("").contains("不存在或已删除");
        if !ok {
            bail!("删除笔记失败: {v}");
        }
        Ok(())
    }

    pub async fn delete_folder(&mut self, cid: &str) -> Result<()> {
        let v = self
            .api_post(
                "/pc/note_notebook/deleteNotebookInBulk",
                &[
                    ("notebookCids", cid.to_string()),
                    ("_t", now_ms().to_string()),
                ],
            )
            .await?;
        if v["result"].as_i64() != Some(1) {
            bail!("删文件夹失败: {v}");
        }
        Ok(())
    }

    pub async fn update_note_editor(&mut self, cid: &str, title: &str, body: &str) -> Result<()> {
        let cdp = self
            .cdp
            .as_mut()
            .ok_or_else(|| anyhow!("Cookie 模式没有可用的编辑器回退"))?;
        let url = format!("https://noteyd.chaoxing.com/pc/{cid}?isEdit=1&type=1");
        let mut ready = false;
        for _ in 0..3 {
            cdp.nav(&url, 5000).await?;
            for _ in 0..20 {
                let has = cdp.eval("!!document.querySelector('.ProseMirror')").await?;
                if has.as_bool() == Some(true) {
                    ready = true;
                    break;
                }
                sleep(Duration::from_millis(500)).await;
            }
            if ready {
                break;
            }
        }
        if !ready {
            bail!("编辑页没有加载");
        }
        let t = serde_json::to_string(title)?;
        cdp
            .eval(&format!(
                "(()=>{{const t=document.querySelector('textarea.noteTitle');if(t){{t.focus();t.value={t};t.dispatchEvent(new Event('input',{{bubbles:true}}));t.dispatchEvent(new Event('change',{{bubbles:true}}));}}}})()"
            ))
            .await?;
        cdp.eval("document.querySelector('.ProseMirror').focus()")
            .await?;
        cdp.eval("document.execCommand('selectAll')").await?;
        let chars: Vec<char> = body.chars().collect();
        for chunk in chars.chunks(3000) {
            let s: String = chunk.iter().collect();
            cdp.insert_text(&s).await?;
            sleep(Duration::from_millis(120)).await;
        }
        sleep(Duration::from_millis(2500)).await;
        cdp.click_js("document.querySelector('#y-finish')").await?;
        sleep(Duration::from_millis(6000)).await;
        Ok(())
    }

    /// 学习通会话 Cookie 头（noteyd / 云盘共用）。
    pub(crate) async fn cookie_header(&mut self) -> Result<String> {
        if let Some(http) = &self.http {
            return Ok(http.cookie.clone());
        }
        let cdp = self.cdp.as_mut().ok_or_else(|| anyhow!("没有可用会话"))?;
        let mut parts = Vec::new();
        for (name, value, domain) in cdp.cookies().await? {
            if domain.ends_with("chaoxing.com") || domain.ends_with("cldisk.com") {
                parts.push(format!("{name}={value}"));
            }
        }
        Ok(parts.join("; "))
    }

    /// 纯 HTTP 新建笔记：正文放进 Yjs 的 `coopResource`，不再驱动编辑器。
    pub async fn create_note(&mut self, folder: &str, title: &str, body: &str) -> Result<String> {
        match self.create_note_http(folder, title, body).await {
            Ok(cid) => Ok(cid),
            Err(error) => {
                eprintln!("[notes] HTTP 建笔记失败，回退编辑器：{error:#}");
                self.create_note_editor(folder, title, body).await
            }
        }
    }

    /// 纯 HTTP 更新笔记（全量快照覆盖）。
    pub async fn update_note(&mut self, cid: &str, title: &str, body: &str) -> Result<()> {
        match self.update_note_http(cid, title, body).await {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!("[notes] HTTP 更新笔记失败，回退编辑器：{error:#}");
                self.update_note_editor(cid, title, body).await
            }
        }
    }

    async fn create_note_http(&mut self, folder: &str, title: &str, body: &str) -> Result<String> {
        let cid = uuid();
        let coop = base64::engine::general_purpose::STANDARD
            .encode(crate::ydoc::build_update(title, body));
        let params = note_params(folder, &coop, r#"{"cooperateVersion":1}"#);
        let resp = self
            .note_post(&format!("/pc/note_note/createNote?cid={cid}"), &params)
            .await?;
        ensure_note_ok(&resp, "建笔记")?;
        Ok(cid)
    }

    async fn update_note_http(&mut self, cid: &str, title: &str, body: &str) -> Result<()> {
        let detail = self
            .note_get_http(&format!(
                "/pc/note_note/getNoteDetail?cid={cid}&needCoopResource=0"
            ))
            .await?;
        let folder = detail["msg"]["note"]["notebookCid"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let coop = base64::engine::general_purpose::STANDARD
            .encode(crate::ydoc::build_update(title, body));
        // 更新接口的 extension 带上存储标记（与编辑器一致）
        let params = note_params(
            &folder,
            &coop,
            r#"{"cooperateVersion":1,"storeType":"2","useMySQL":true}"#,
        );
        let resp = self
            .note_post(&format!("/pc/note_note/{cid}/noteEditLatest"), &params)
            .await?;
        ensure_note_ok(&resp, "更新笔记")
    }

    async fn note_get_http(&mut self, path: &str) -> Result<Value> {
        let cookie = self.cookie_header().await?;
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0")
            .build()?;
        let raw = client
            .get(format!("https://noteyd.chaoxing.com{path}"))
            .header("Cookie", cookie)
            .header("X-Requested-With", "XMLHttpRequest")
            .send()
            .await?
            .text()
            .await?;
        serde_json::from_str(&raw).map_err(|_| {
            anyhow!(
                "笔记接口返回非 JSON: {}",
                raw.chars().take(200).collect::<String>()
            )
        })
    }

    async fn note_post(&mut self, path: &str, params: &[(&str, String)]) -> Result<Value> {
        let cookie = self.cookie_header().await?;
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0")
            .build()?;
        let resp = client
            .post(format!("https://noteyd.chaoxing.com{path}"))
            .header("Cookie", cookie)
            .header("X-Requested-With", "XMLHttpRequest")
            .form(params)
            .send()
            .await?;
        let raw = resp.text().await?;
        serde_json::from_str(&raw).map_err(|_| {
            anyhow::anyhow!(
                "笔记接口返回非 JSON: {}",
                raw.chars().take(200).collect::<String>()
            )
        })
    }

    pub async fn create_note_editor(
        &mut self,
        folder: &str,
        title: &str,
        body: &str,
    ) -> Result<String> {
        anyhow::ensure!(
            self.cdp.is_some(),
            "Cookie 模式没有可用的编辑器回退（HTTP 写入失败时无法兜底）"
        );
        let key = crate::crypto::load_key().ok();
        let wanted = key
            .as_ref()
            .and_then(|k| crate::crypto::decode_name(title, k).ok())
            .unwrap_or_else(|| title.to_string());
        let existing = self.list_notes(folder).await?;
        // 上次中断可能已创建成功但没拿到 cid：同名（名称确定性加密）直接认领
        if let Some(n) = existing.iter().find(|n| n.title == wanted) {
            return Ok(n.cid.clone());
        }
        let before: std::collections::HashSet<String> =
            existing.iter().map(|n| n.cid.clone()).collect();
        {
            let cdp = self.cdp.as_mut().expect("cdp checked");
            let url = format!(
                "https://noteyd.chaoxing.com/pc/note_notebook/jumpToAddNote?notebookCid={folder}&showRichTextEidtor=1"
            );
            let mut ready = false;
            for _ in 0..3 {
                cdp.nav(&url, 5000).await?;
                for _ in 0..20 {
                    let has = cdp
                        .eval("!!document.querySelector('textarea.noteTitle')")
                        .await?;
                    if has.as_bool() == Some(true) {
                        ready = true;
                        break;
                    }
                    sleep(Duration::from_millis(500)).await;
                }
                if ready {
                    break;
                }
            }
            if !ready {
                bail!("编辑器没有标题输入框（页面未加载）");
            }
            sleep(Duration::from_millis(600)).await;
            let t = serde_json::to_string(title)?;
            let ok = cdp
                .eval(&format!(
                    "(()=>{{const t=document.querySelector('textarea.noteTitle');if(!t)return false;t.focus();t.value={t};t.dispatchEvent(new Event('input',{{bubbles:true}}));t.dispatchEvent(new Event('change',{{bubbles:true}}));return true;}})()"
                ))
                .await?;
            if ok.as_bool() != Some(true) {
                bail!("编辑器没有标题输入框");
            }
            cdp.eval("document.querySelector('.ProseMirror')&&document.querySelector('.ProseMirror').focus()").await?;
            // 必须按字符切，按字节切会把多字节汉字的边界劈开
            let chars: Vec<char> = body.chars().collect();
            for chunk in chars.chunks(3000) {
                let s: String = chunk.iter().collect();
                cdp.insert_text(&s).await?;
                sleep(Duration::from_millis(120)).await;
            }
            sleep(Duration::from_millis(700)).await;
            cdp.click_js("document.querySelector('#y-finish')").await?;
        }
        // 编辑器的「完成」可能回到笔记本列表，也可能停在编辑页：以服务端新增的笔记为准
        for _ in 0..40 {
            sleep(Duration::from_millis(500)).await;
            if let Ok(notes) = self.list_notes(folder).await {
                if let Some(n) = notes.iter().find(|n| !before.contains(&n.cid)) {
                    return Ok(n.cid.clone());
                }
            }
        }
        let (url, body) = match self.cdp.as_mut() {
            Some(cdp) => (
                cdp.url().await.unwrap_or_default(),
                cdp.eval_str("document.body.innerText")
                    .await
                    .unwrap_or_default(),
            ),
            None => (String::new(), String::new()),
        };
        bail!(
            "创建笔记超时 url={} body={}",
            url,
            body.chars().take(120).collect::<String>()
        );
    }
}

pub fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn note_params(notebook: &str, coop: &str, extension: &str) -> Vec<(&'static str, String)> {
    vec![
        ("title", String::new()),
        ("encode", "0".into()),
        ("content", String::new()),
        ("files_url", String::new()),
        ("attachment", String::new()),
        ("rtf_content", String::new()),
        ("_t", now_ms().to_string()),
        ("isRichText", "1".into()),
        ("isCooperate", "1".into()),
        ("notebookCid", notebook.to_string()),
        ("extension", extension.to_string()),
        ("isNewNote", "1".into()),
        ("coopResource", coop.to_string()),
        ("sort", String::new()),
        ("cooperatorPuids", String::new()),
        ("openInviteSign", "0".into()),
    ]
}

fn ensure_note_ok(v: &Value, what: &str) -> Result<()> {
    if v["result"].as_i64() == Some(1) {
        Ok(())
    } else {
        bail!("{what}失败: {v}")
    }
}

pub fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

pub fn uuid() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],
        b[1],
        b[2],
        b[3],
        b[4],
        b[5],
        b[6],
        b[7],
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15]
    )
}

pub fn strip_frontmatter(s: &str) -> String {
    if s.starts_with("---") {
        if let Some(i) = s[3..].find("\n---") {
            let start = 3 + i;
            if let Some(j) = s[start + 4..].find('\n') {
                return s[start + 4 + j + 1..].to_string();
            }
            return s[start + 4..].to_string();
        }
    }
    s.to_string()
}

pub fn sanitize_title(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let t = t.trim();
    if t.is_empty() {
        "untitled".into()
    } else {
        t.chars().take(80).collect()
    }
}

pub fn decode_note_text(raw: &str) -> Result<String> {
    if crypto::is_encrypted(raw) {
        crypto::decrypt_text(raw)
    } else {
        Ok(html_unescape(raw))
    }
}

fn html_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}
