var __create = Object.create;
var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __getProtoOf = Object.getPrototypeOf;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __defNormalProp = (obj, key, value) => key in obj ? __defProp(obj, key, { enumerable: true, configurable: true, writable: true, value }) : obj[key] = value;
var __export = (target, all) => {
  for (var name in all)
    __defProp(target, name, { get: all[name], enumerable: true });
};
var __copyProps = (to, from, except, desc) => {
  if (from && typeof from === "object" || typeof from === "function") {
    for (let key of __getOwnPropNames(from))
      if (!__hasOwnProp.call(to, key) && key !== except)
        __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
  }
  return to;
};
var __toESM = (mod, isNodeMode, target) => (target = mod != null ? __create(__getProtoOf(mod)) : {}, __copyProps(
  // If the importer is in node compatibility mode or this is not an ESM
  // file that has been converted to a CommonJS file using a Babel-
  // compatible transform (i.e. "__esModule" has not been set), then set
  // "default" to the CommonJS "module.exports" for node compatibility.
  isNodeMode || !mod || !mod.__esModule ? __defProp(target, "default", { value: mod, enumerable: true }) : target,
  mod
));
var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);
var __publicField = (obj, key, value) => __defNormalProp(obj, typeof key !== "symbol" ? key + "" : key, value);

// main.ts
var main_exports = {};
__export(main_exports, {
  default: () => Ru41NotesPlugin
});
module.exports = __toCommonJS(main_exports);
var import_obsidian = require("obsidian");
var import_child_process = require("child_process");
var import_util = require("util");
var path = __toESM(require("path"));
var run = (0, import_util.promisify)(import_child_process.execFile);
var DEFAULT_SETTINGS = {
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
  cookiesPath: ""
};
var Ru41NotesPlugin = class extends import_obsidian.Plugin {
  constructor() {
    super(...arguments);
    __publicField(this, "settings");
    __publicField(this, "statusEl");
    __publicField(this, "dirty", false);
    __publicField(this, "timer", null);
  }
  async onload() {
    await this.loadSettings();
    this.statusEl = this.addStatusBarItem();
    this.setStatus("ru41: \u672A\u540C\u6B65");
    this.addCommand({
      id: "sync-now",
      name: "\u7ACB\u5373\u540C\u6B65\uFF08vault \u2194 \u5B66\u4E60\u901A\uFF09",
      callback: () => this.syncNow()
    });
    this.addCommand({
      id: "pull-vault",
      name: "\u540C\u6B65 Vault",
      callback: () => this.pullVault()
    });
    this.addCommand({
      id: "push-current",
      name: "\u63A8\u9001\u5F53\u524D\u6587\u4EF6\u5230\u5B66\u4E60\u901A",
      checkCallback: (checking) => {
        const file = this.app.workspace.getActiveFile();
        if (!file) return false;
        if (!checking) this.pushFile(file.path);
        return true;
      }
    });
    this.addCommand({
      id: "show-status",
      name: "\u67E5\u770B\u5F15\u64CE\u72B6\u6001",
      callback: () => this.showStatus()
    });
    this.addSettingTab(new Ru41NotesSettingTab(this.app, this));
    this.registerEvent(
      this.app.vault.on("modify", (f) => {
        if (!f.path.endsWith(".md")) return;
        this.dirty = true;
        this.setStatus("ru41: \u6709\u6539\u52A8\uFF0C\u5F85\u540C\u6B65");
        if (this.timer) window.clearTimeout(this.timer);
        this.timer = window.setTimeout(
          () => this.setStatus("ru41: \u6709\u6539\u52A8\uFF08\u63A8\u9001\u8BF7\u7528\u547D\u4EE4\uFF09"),
          this.settings.debounceSecs * 1e3
        );
      })
    );
    this.app.workspace.onLayoutReady(() => {
      if (this.settings.autoSyncOnOpen && this.settings.vaultFolderCid) {
        window.setTimeout(() => this.syncNow(), 2e3);
      }
    });
    if (this.settings.intervalMinutes > 0) {
      this.registerInterval(
        window.setInterval(
          () => this.syncNow(false),
          this.settings.intervalMinutes * 60 * 1e3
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
  vaultPath() {
    const adapter = this.app.vault.adapter;
    if (typeof adapter.getBasePath === "function") return adapter.getBasePath();
    return this.app.vault.adapter.basePath;
  }
  setStatus(text) {
    this.statusEl.setText(text);
  }
  expandHome(p) {
    const v = p.trim();
    if (v.startsWith("~/")) {
      const home = globalThis.process?.env?.HOME;
      if (home) return path.join(home, v.slice(2));
    }
    return v;
  }
  async call(args) {
    const bin = this.expandHome(this.settings.binary);
    const full = ["--cdp", this.settings.cdp];
    const cookies = this.expandHome(this.settings.cookiesPath);
    if (cookies) {
      full.push("--cookies", cookies);
    } else if (this.settings.spawnBrowser) {
      full.push("--spawn-browser");
      if (this.settings.headless) full.push("--headless");
      const profile = this.expandHome(this.settings.profileDir);
      if (profile) full.push("--profile-dir", profile);
    }
    full.push(...args);
    this.setStatus("ru41: \u540C\u6B65\u4E2D\u2026");
    try {
      const { stdout } = await run(bin, full, {
        maxBuffer: 64 * 1024 * 1024,
        cwd: this.vaultPath()
      });
      return JSON.parse(stdout);
    } catch (e) {
      this.setStatus("ru41: \u5931\u8D25");
      const detail = String(e?.stderr || e?.message || e).trim().slice(0, 300);
      new import_obsidian.Notice(`\u5B66\u4E60\u901A\u7B14\u8BB0\u540C\u6B65\u5931\u8D25\uFF1A${detail}`, 1e4);
      throw e;
    }
  }
  async syncNow(notify = true) {
    if (!this.settings.vaultFolderCid) {
      new import_obsidian.Notice("\u8BF7\u5148\u5728\u8BBE\u7F6E\u91CC\u586B\u5199\u5B66\u4E60\u901A Vault \u6587\u4EF6\u5939 cid");
      return;
    }
    const progress = notify ? new import_obsidian.Notice("\u5B66\u4E60\u901A\u7B14\u8BB0\uFF1A\u6B63\u5728\u540C\u6B65\u2026", 0) : null;
    try {
      const res = await this.call([
        "run",
        "--folder",
        this.settings.vaultFolderCid,
        "--vault",
        this.vaultPath(),
        "--depth",
        String(this.settings.depth)
      ]);
      this.dirty = false;
      const pulled = res.pulled ?? 0;
      const pushed = res.pushed ?? 0;
      this.setStatus(`ru41: \u5DF2\u540C\u6B65\uFF08${pulled} \u7BC7\uFF09`);
      if (notify) {
        progress?.hide();
        new import_obsidian.Notice(`\u5B66\u4E60\u901A\u7B14\u8BB0\uFF1A\u540C\u6B65\u5B8C\u6210\uFF08\u62C9\u53D6 ${pulled} \u7BC7\uFF0C\u63A8\u9001 ${pushed} \u7BC7\uFF09`, 6e3);
      }
    } catch {
      progress?.hide();
    }
  }
  async pullVault() {
    await this.syncNow();
  }
  async pushFile(filePath) {
    if (!this.settings.vaultFolderCid) {
      new import_obsidian.Notice("\u8BF7\u5148\u586B\u5199 Vault \u6587\u4EF6\u5939 cid");
      return;
    }
    try {
      const res = await this.call([
        "push",
        "--folder",
        this.settings.vaultFolderCid,
        "--file",
        path.join(this.vaultPath(), filePath)
      ]);
      this.setStatus(`ru41: \u5DF2\u63A8\u9001\uFF08${res.parts ?? 1} \u7247\uFF09`);
      new import_obsidian.Notice(`\u5DF2\u63A8\u9001 ${filePath}`);
    } catch {
    }
  }
  async showStatus() {
    try {
      const res = await this.call(["status"]);
      new import_obsidian.Notice(
        res.folder ? `Vault: ${res.notes} \u7BC7
cid: ${res.cid}` : "\u4E91\u7AEF\u6CA1\u6709 Vault \u6587\u4EF6\u5939"
      );
      this.setStatus(
        res.folder ? `ru41: ${res.notes} \u7BC7` : "ru41: \u672A\u627E\u5230 Vault"
      );
    } catch {
    }
  }
};
var Ru41NotesSettingTab = class extends import_obsidian.PluginSettingTab {
  constructor(app, plugin) {
    super(app, plugin);
    __publicField(this, "plugin");
    this.plugin = plugin;
  }
  display() {
    const { containerEl } = this;
    containerEl.empty();
    containerEl.createEl("h2", { text: "ru41 Notes \u8BBE\u7F6E" });
    new import_obsidian.Setting(containerEl).setName("ru41-notes \u4E8C\u8FDB\u5236").setDesc("\u5728 PATH \u91CC\u6216\u7EDD\u5BF9\u8DEF\u5F84").addText(
      (t) => t.setValue(this.plugin.settings.binary).onChange(async (v) => {
        this.plugin.settings.binary = v.trim();
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("CDP \u7AEF\u70B9").setDesc("\u5DF2\u767B\u5F55\u5B66\u4E60\u901A\u7684 Chromium\uFF08--remote-debugging-port\uFF09").addText(
      (t) => t.setValue(this.plugin.settings.cdp).onChange(async (v) => {
        this.plugin.settings.cdp = v.trim();
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("Vault \u6587\u4EF6\u5939 cid").setDesc("\u5B66\u4E60\u901A\u91CC Vault \u7B14\u8BB0\u672C\u7684 cid").addText(
      (t) => t.setValue(this.plugin.settings.vaultFolderCid).onChange(async (v) => {
        this.plugin.settings.vaultFolderCid = v.trim();
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u9012\u5F52\u6DF1\u5EA6").setDesc("\u62C9\u53D6\u5B50\u6587\u4EF6\u5939\u7684\u5C42\u6570").addText(
      (t) => t.setValue(String(this.plugin.settings.depth)).onChange(async (v) => {
        this.plugin.settings.depth = Number(v) || 0;
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u53BB\u6296\uFF08\u79D2\uFF09").setDesc("\u6587\u4EF6\u4FEE\u6539\u540E\u7684\u63D0\u793A\u5EF6\u8FDF").addText(
      (t) => t.setValue(String(this.plugin.settings.debounceSecs)).onChange(async (v) => {
        this.plugin.settings.debounceSecs = Number(v) || 60;
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u5B9A\u65F6\u540C\u6B65\uFF08\u5206\u949F\uFF0C0 \u5173\u95ED\uFF09").addText(
      (t) => t.setValue(String(this.plugin.settings.intervalMinutes)).onChange(async (v) => {
        this.plugin.settings.intervalMinutes = Number(v) || 0;
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u6253\u5F00 Obsidian \u81EA\u52A8\u540C\u6B65").addToggle(
      (t) => t.setValue(this.plugin.settings.autoSyncOnOpen).onChange(async (v) => {
        this.plugin.settings.autoSyncOnOpen = v;
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("cookies.json \u8DEF\u5F84\uFF08\u53EF\u7A7A\uFF09").setDesc("\u586B\u4E86\u5C31\u8D70\u7EAF HTTP\uFF08\u514D\u6D4F\u89C8\u5668\uFF09\uFF1B\u4F18\u5148\u4E8E\u4E0B\u9762\u7684\u6D4F\u89C8\u5668\u8BBE\u7F6E").addText(
      (t) => t.setValue(this.plugin.settings.cookiesPath).onChange(async (v) => {
        this.plugin.settings.cookiesPath = v.trim();
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u81EA\u52A8\u62C9\u8D77\u6D4F\u89C8\u5668").setDesc("\u4EC5\u672A\u586B cookies \u65F6\u751F\u6548\uFF1B\u5173\u95ED\u5219\u8981\u6C42\u5916\u90E8\u5DF2\u6709 Chromium CDP").addToggle(
      (t) => t.setValue(this.plugin.settings.spawnBrowser).onChange(async (v) => {
        this.plugin.settings.spawnBrowser = v;
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u65E0\u5934\u6D4F\u89C8\u5668").setDesc("\u9996\u6B21\u767B\u5F55\u8BF7\u5173\u95ED\uFF0C\u767B\u5F55\u4E00\u6B21\u540E\u518D\u6253\u5F00").addToggle(
      (t) => t.setValue(this.plugin.settings.headless).onChange(async (v) => {
        this.plugin.settings.headless = v;
        await this.plugin.saveSettings();
      })
    );
    new import_obsidian.Setting(containerEl).setName("\u6D4F\u89C8\u5668 profile \u76EE\u5F55\uFF08\u53EF\u7A7A\uFF09").addText(
      (t) => t.setValue(this.plugin.settings.profileDir).onChange(async (v) => {
        this.plugin.settings.profileDir = v.trim();
        await this.plugin.saveSettings();
      })
    );
  }
};
