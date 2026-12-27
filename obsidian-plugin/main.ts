import { App, Notice, Plugin, PluginSettingTab, Setting } from "obsidian";
import { execFile } from "child_process";
import { promisify } from "util";
import * as path from "path";

const run = promisify(execFile);

interface Ru41NotesSettings {
  binary: string;
  cdp: string;
  vaultFolderCid: string;
  depth: number;
  debounceSecs: number;
  intervalMinutes: number;
  spawnBrowser: boolean;
  headless: boolean;
  autoSyncOnOpen: boolean;
  profileDir: string;
  cookiesPath: string;
}

const DEFAULT_SETTINGS: Ru41NotesSettings = {
  binary: "chaoxing-notes",
  cdp: "http://127.0.0.1:9222",
  vaultFolderCid: "",
  depth: 10,
  debounceSecs: 60,
  intervalMinutes: 0,
  spawnBrowser: true,
  headless: true,
  autoSyncOnOpen: true,
  profileDir: "",
  cookiesPath: "",
};

export default class Ru41NotesPlugin extends Plugin {
  settings!: Ru41NotesSettings;
  private statusEl!: HTMLElement;
  private dirty = false;
  private timer: number | null = null;

  async onload() {
    await this.loadSettings();

    this.statusEl = this.addStatusBarItem();
    this.setStatus("ru41: 未同步");

    this.addCommand({
      id: "sync-now",
      name: "立即同步（vault ↔ 学习通）",
      callback: () => this.syncNow(),
    });
    this.addCommand({
      id: "pull-vault",
      name: "同步 Vault",
      callback: () => this.pullVault(),
    });
    this.addCommand({
      id: "push-current",
      name: "推送当前文件到学习通",
      checkCallback: (checking) => {
        const file = this.app.workspace.getActiveFile();
        if (!file) return false;
        if (!checking) this.pushFile(file.path);
        return true;
      },
    });
    this.addCommand({
      id: "show-status",
      name: "查看引擎状态",
      callback: () => this.showStatus(),
    });

    this.addSettingTab(new Ru41NotesSettingTab(this.app, this));

    this.registerEvent(
      this.app.vault.on("modify", (f) => {
        if (!f.path.endsWith(".md")) return;
        this.dirty = true;
        this.setStatus("ru41: 有改动，待同步");
        if (this.timer) window.clearTimeout(this.timer);
        this.timer = window.setTimeout(
          () => this.setStatus("ru41: 有改动（推送请用命令）"),
          this.settings.debounceSecs * 1000
        );
      })
    );

    this.app.workspace.onLayoutReady(() => {
      if (this.settings.autoSyncOnOpen && this.settings.vaultFolderCid) {
        // 只在打开 Obsidian 时提示「正在同步 / 同步完成」
        window.setTimeout(() => this.syncNow(), 2000);
      }
    });

    if (this.settings.intervalMinutes > 0) {
      this.registerInterval(
        window.setInterval(
          () => this.syncNow(false),
          this.settings.intervalMinutes * 60 * 1000
        )
      );
    }
  }

  onunload() {
    if (this.timer) window.clearTimeout(this.timer);
  }

  async loadSettings() {
    this.settings = Object.assign({}, DEFAULT_SETTINGS, await this.loadData());
  }

  async saveSettings() {
    await this.saveData(this.settings);
  }

  private vaultPath(): string {
    const adapter: any = this.app.vault.adapter;
    if (typeof adapter.getBasePath === "function") return adapter.getBasePath();
    return (this.app.vault as any).adapter.basePath;
  }

  private setStatus(text: string) {
    this.statusEl.setText(text);
  }

  private expandHome(p: string): string {
    const v = p.trim();
    if (v.startsWith("~/")) {
      const home = (globalThis as any).process?.env?.HOME;
      if (home) return path.join(home, v.slice(2));
    }
    return v;
  }

  private async call(args: string[]): Promise<any> {
    const bin = this.expandHome(this.settings.binary);
    const full = ["--cdp", this.settings.cdp];
    const cookies = this.expandHome(this.settings.cookiesPath);
    if (cookies) {
      // 纯 HTTP：不启动浏览器（与 ru41 notes 后端一致）
      full.push("--cookies", cookies);
    } else if (this.settings.spawnBrowser) {
      full.push("--spawn-browser");
      if (this.settings.headless) full.push("--headless");
      const profile = this.expandHome(this.settings.profileDir);
      if (profile) full.push("--profile-dir", profile);
    }
    full.push(...args);
    this.setStatus("ru41: 同步中…");
    try {
      const { stdout } = await run(bin, full, {
        maxBuffer: 64 * 1024 * 1024,
        cwd: this.vaultPath(),
      });
      return JSON.parse(stdout);
    } catch (e: any) {
      this.setStatus("ru41: 失败");
      const detail = String(e?.stderr || e?.message || e).trim().slice(0, 300);
      new Notice(`学习通笔记同步失败：${detail}`, 10000);
      throw e;
    }
  }

  async syncNow(notify = true) {
    if (!this.settings.vaultFolderCid) {
      new Notice("请先在设置里填写学习通 Vault 文件夹 cid");
      return;
    }
    // 打开 Obsidian 时给一条常驻提示，同步结束再替换成结果
    const progress = notify ? new Notice("学习通笔记：正在同步…", 0) : null;
    try {
      const res = await this.call([
        "run",
        "--folder",
        this.settings.vaultFolderCid,
        "--vault",
        this.vaultPath(),
        "--depth",
        String(this.settings.depth),
      ]);
      this.dirty = false;
      const pulled = res.pulled ?? 0;
      const pushed = res.pushed ?? 0;
      this.setStatus(`ru41: 已同步（${pulled} 篇）`);
      if (notify) {
        progress?.hide();
        new Notice(`学习通笔记：同步完成（拉取 ${pulled} 篇，推送 ${pushed} 篇）`, 6000);
      }
    } catch {
      progress?.hide();
      /* call() 已提示失败 */
    }
  }

  async pullVault() {
    await this.syncNow();
  }

  async pushFile(filePath: string) {
    if (!this.settings.vaultFolderCid) {
      new Notice("请先填写 Vault 文件夹 cid");
      return;
    }
    try {
      const res = await this.call([
        "push",
        "--folder",
        this.settings.vaultFolderCid,
        "--file",
        path.join(this.vaultPath(), filePath),
      ]);
      this.setStatus(`ru41: 已推送（${res.parts ?? 1} 片）`);
      new Notice(`已推送 ${filePath}`);
    } catch {
      /* 已提示 */
    }
  }

  async showStatus() {
    try {
      const res = await this.call(["status"]);
      new Notice(
        res.folder
          ? `Vault: ${res.notes} 篇\ncid: ${res.cid}`
          : "云端没有 Vault 文件夹"
      );
      this.setStatus(
        res.folder ? `ru41: ${res.notes} 篇` : "ru41: 未找到 Vault"
      );
    } catch {
      /* 已提示 */
    }
  }
}

class Ru41NotesSettingTab extends PluginSettingTab {
  plugin: Ru41NotesPlugin;

  constructor(app: App, plugin: Ru41NotesPlugin) {
    super(app, plugin);
    this.plugin = plugin;
  }

  display(): void {
    const { containerEl } = this;
    containerEl.empty();
    containerEl.createEl("h2", { text: "ru41 Notes 设置" });

    new Setting(containerEl)
      .setName("ru41-notes 二进制")
      .setDesc("在 PATH 里或绝对路径")
      .addText((t) =>
        t
          .setValue(this.plugin.settings.binary)
          .onChange(async (v) => {
            this.plugin.settings.binary = v.trim();
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("CDP 端点")
      .setDesc("已登录学习通的 Chromium（--remote-debugging-port）")
      .addText((t) =>
        t
          .setValue(this.plugin.settings.cdp)
          .onChange(async (v) => {
            this.plugin.settings.cdp = v.trim();
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("Vault 文件夹 cid")
      .setDesc("学习通里 Vault 笔记本的 cid")
      .addText((t) =>
        t
          .setValue(this.plugin.settings.vaultFolderCid)
          .onChange(async (v) => {
            this.plugin.settings.vaultFolderCid = v.trim();
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("递归深度")
      .setDesc("拉取子文件夹的层数")
      .addText((t) =>
        t
          .setValue(String(this.plugin.settings.depth))
          .onChange(async (v) => {
            this.plugin.settings.depth = Number(v) || 0;
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("去抖（秒）")
      .setDesc("文件修改后的提示延迟")
      .addText((t) =>
        t
          .setValue(String(this.plugin.settings.debounceSecs))
          .onChange(async (v) => {
            this.plugin.settings.debounceSecs = Number(v) || 60;
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("定时同步（分钟，0 关闭）")
      .addText((t) =>
        t
          .setValue(String(this.plugin.settings.intervalMinutes))
          .onChange(async (v) => {
            this.plugin.settings.intervalMinutes = Number(v) || 0;
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("打开 Obsidian 自动同步")
      .addToggle((t) =>
        t.setValue(this.plugin.settings.autoSyncOnOpen).onChange(async (v) => {
          this.plugin.settings.autoSyncOnOpen = v;
          await this.plugin.saveSettings();
        })
      );

    new Setting(containerEl)
      .setName("cookies.json 路径（可空）")
      .setDesc("填了就走纯 HTTP（免浏览器）；优先于下面的浏览器设置")
      .addText((t) =>
        t
          .setValue(this.plugin.settings.cookiesPath)
          .onChange(async (v) => {
            this.plugin.settings.cookiesPath = v.trim();
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("自动拉起浏览器")
      .setDesc("仅未填 cookies 时生效；关闭则要求外部已有 Chromium CDP")
      .addToggle((t) =>
        t.setValue(this.plugin.settings.spawnBrowser).onChange(async (v) => {
          this.plugin.settings.spawnBrowser = v;
          await this.plugin.saveSettings();
        })
      );

    new Setting(containerEl)
      .setName("无头浏览器")
      .setDesc("首次登录请关闭，登录一次后再打开")
      .addToggle((t) =>
        t.setValue(this.plugin.settings.headless).onChange(async (v) => {
          this.plugin.settings.headless = v;
          await this.plugin.saveSettings();
        })
      );

    new Setting(containerEl)
      .setName("浏览器 profile 目录（可空）")
      .addText((t) =>
        t.setValue(this.plugin.settings.profileDir).onChange(async (v) => {
          this.plugin.settings.profileDir = v.trim();
          await this.plugin.saveSettings();
        })
      );
  }
}
