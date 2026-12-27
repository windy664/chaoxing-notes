# chaoxing-notes

学习通（超星）笔记同步：**Rust 引擎 + Obsidian 薄插件**。学习通当云存储，Obsidian 当本地工作区；
加密、分片、图片、限流都在引擎里，插件只负责触发。

## 组成

| 部分 | 位置 | 说明 |
|---|---|---|
| 引擎 | `src/` | Rust CLI：`chaoxing-notes run/pull/push/bootstrap/status/folders` |
| 插件 | `obsidian-plugin/` | Obsidian 薄壳：spawn 引擎、解析 JSON、状态栏/命令 |

插件不碰浏览器、cookie、密钥；这些都在引擎进程里。

## 依赖

- Rust 1.85+；
- 一个已登录学习通的 Chromium，开启 `--remote-debugging-port=9222`；
- Node 18+（只用于构建插件）。

## 引擎

```bash
cargo build --release
./target/release/chaoxing-notes status
./target/release/chaoxing-notes bootstrap --folder <Vault cid> --vault "$VAULT" --depth 20
./target/release/chaoxing-notes run       --folder <Vault cid> --vault "$VAULT" --depth 20
./target/release/chaoxing-notes pull      --folder <cid> --out ./export --depth 2
./target/release/chaoxing-notes push      --folder <cid> --file note.md
```

`--cdp` 默认 `http://127.0.0.1:9222`。

## 插件

```bash
cd obsidian-plugin && npm i && npm run build
mkdir -p "$VAULT/.obsidian/plugins/chaoxing-notes"
cp main.js manifest.json "$VAULT/.obsidian/plugins/chaoxing-notes/"
```

在 Obsidian 设置里填引擎路径、CDP 端点、Vault 文件夹 cid；命令面板：
「立即同步 / 同步 Vault / 推送当前文件 / 查看状态」。

会话三选一（与引擎 `Session` 一致）：填 **cookies.json 路径** → 纯 HTTP 免浏览器；
否则开 **自动拉起浏览器** → 引擎用 `--spawn-browser`（可选无头 / 持久 profile）；
都不填则连设置里的 CDP 端点（外部需已开 `--remote-debugging-port` 的 Chromium）。

## 能力

- 正文 AES-256-GCM + gzip + GBK 乱码；名称确定性加密（`锟名`）；
- 正文内含 YAML frontmatter 与原始相对路径头（`<!--ru41-path:<base64url>-->`），
  长标题/换设备不丢元数据；
- 写入走**纯 HTTP**：标题与正文编码进 Yjs 快照 `coopResource`（`createNote` /
  `noteEditLatest`），不逐篇驱动编辑器；编辑器只作失败回退；
- **Cookie 模式**：`--cookies <cookies.json>`（ru41/chaoxing 插件格式）即可完全
  不启动浏览器——笔记读写与云盘（rootdir/encstr/_token 从云盘首页解析）全走 HTTP；
- 20000 字符上限自动分片，`pull` 自动合并；
- **附件走云盘真·同路径目录**：图片、PDF、DOC、ZIP、音视频等所有非 md 文件都按
  原相对路径建文件夹、内容加密上传；笔记里的 `![[x.png]]`、`[PDF](x.pdf)` 等
  引用改写成 `![[ru41-file:<id>|x:<base64>]]` 占位，拉取时下载解密还原原写法；
- 云盘不认的扩展名（如 `.canvas`）自动以 `<原名>.bin` 上传，还原仍用原名；
- 云端加密 `_manifest` 同时记录文件映射与目录 id；新设备首次拉取会补齐缺失附件；
- 删除/重命名 tombstone；分片数变化自动重建；
- `bootstrap` 从云端现有笔记重建 state，避免重复上传；带 `<!--ru41-path:...-->`
  路径头的笔记按路径认领（hash 会因占位符不同，不参与判定）。
- `run --full` 全量模式：上传全部非 md 文件（含未被引用的），并把完整正文
  （含 frontmatter）重新加密上传；
- 冲突写 `*.conflict-<ts>.md`。

## 测试

```bash
cargo test
```
