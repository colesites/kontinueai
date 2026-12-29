import { chromium } from "playwright-core";
import fs from "node:fs";
const which = ["x", process.argv[2] || "dark"];
const now = Date.now(), m = 6e4;
const settings = JSON.parse(fs.readFileSync(new URL("../src/lib/settings-defaults.json", import.meta.url)));
settings.kodeProviders = settings.kodeProviders.map((p) => ({ ...p, enabled: true }));
settings.kodeAgentsSeen = settings.kodeProviders.map((p) => p.id);
const root = "/Users/ada/code/acme-store", api = "/Users/ada/code/acme-api", mob = "/Users/ada/code/acme-mobile";
const step = (id, name, description, state = "done", args = {}) => ({ id, name, description, state, args });
const run = (id, modelName, provider, status, preview, files, additions, deletions, steps) => ({ id, modelId: id, modelName, provider, status, chatId: null, worktree: `${root}-${id}`, branch: `kode/${id}`, preview, reply: "", steps, error: null, files, additions, deletions, startedAt: now - 4 * m, finishedAt: status === "done" ? now - m : null });
const S = (provider, title, projectPath, ago, extra = {}) => ({ provider, sessionId: title, title, projectPath, projectRoot: projectPath, projectExists: true, gitBranch: "main", model: null, lastActivity: now - ago * m, sourcePath: "/x/" + title, sizeBytes: 240000, ...extra });
const boot = {
  entries: {
    "vite-ui-theme": which[1] || "dark", "kontinue.last-tab": "kode", "kontinue.panel.open": (false) ? "0" : "1", "kontinue.last-project": "f1",
    "kontinue.getting-started": JSON.stringify(["agent","project","thread","phone","setup","parallel","browser","pr","automation","design"]), "kontinue.getting-started.hidden": "1",
    "kontinue:kode-folders:v1": JSON.stringify([{ id: "f1", name: "acme-store", path: root }, { id: "f2", name: "acme-api", path: api }, { id: "f3", name: "acme-mobile", path: mob }]),
    "kontinue:kode-chat-folder:v1": JSON.stringify({ k1: "f1", k2: "f1", k3: "f1", k4: "f1", k5: "f2", k6: "f2", k7: "f3", k8: "f3" }),
    "kontinue.kode.chat-prefs": JSON.stringify([["k1","cli:claude:claude-opus-5-6"],["k2","cli:codex:gpt-6.3-astra"],["k3","cli:codex:gpt-6.3-astra"],["k4","cli:claude:claude-sonnet-5-6"],["k5","cli:claude:claude-opus-5-6"],["k6","cli:cursor:auto"],["k7","cli:cursor:auto"]].map(([k, modelId]) => [k, { modelId }])),
    "kontinue.kode.panes": JSON.stringify({ layout: "p1", panes: { p1: { tabs: ["thread:k1", "thread:k2"], active: (false || which[0] === "resume") ? "thread:k2" : "thread:k1", chat: (false || which[0] === "resume") ? "thread:k2" : "thread:k1" } }, focused: "p1", tabs: { "thread:k1": { kind: "thread", chatId: "k1", kept: true }, "thread:k2": { kind: "thread", chatId: "k2", kept: true } }, closed: [] }),
  },
  settings,
  cmds: {
    providers_state: { statuses: settings.kodeProviders.map((p) => ({ instance: p.id, provider: p.kind, installed: true, version: "2.4.0", path: "/usr/local/bin/x", loggedIn: true, installMethod: "native", updateCommand: null, error: null })), accountModels: {}, modelErrors: {}, checkedAt: now, checking: false },
    panel_git_status: { isRepo: true, branch: "feat/apple-pay", upstream: "origin/feat/apple-pay", ahead: 2, behind: 0, files: [{ path: "src/checkout/ApplePayButton.tsx", status: "A", staged: false }, { path: "src/server/payments.ts", status: "M", staged: false }], additions: 214, deletions: 38, remoteUrl: "https://github.com/acme/acme-store.git" },
    subagents_state: [{ id: "g1", parentChatId: "k1", prompt: "Review the Apple Pay plan and build each part", mode: "auto", createdAt: now - 4 * m, runs: [
      run("apple-pay-api", "Codex", "openai", "done", "Payment intent API is ready", 4, 128, 22, [step("1", "edit_file", "Edited src/server/payments.ts")]),
      run("apple-pay-button", "Cursor", "cursor", "running", "Building the button and its loading state", 2, 86, 16, [step("1", "edit_file", "Edited src/checkout/ApplePayButton.tsx")]),
      run("apple-pay-tests", "Antigravity", "antigravity", "running", "Writing checkout tests", null, 0, 0, [step("1", "read_file", "Read src/checkout/PaymentStep.test.tsx")]),
    ] }],
    kode_scan_coding_sessions: [
      S("claude_code", "Fix double charge on retry", root, 4, { limitHitAt: now - 4 * m, limitResetsAt: now + 160 * m }),
      S("codex", "Speed up product search", root, 22, { limitHitAt: now - 22 * m, limitResetsAt: now + 300 * m }),
      S("cursor", "Redesign the empty cart page", root, 65),
      S("antigravity", "Move image uploads to the edge", root, 190),
      S("gemini_cli", "Explain the tax rules module", root, 400),
      S("opencode", "Clean up unused feature flags", root, 1500),
    ],
    kode_detect_session_sources: [["claude_code","Claude Code"],["codex","Codex"],["cursor","Cursor"],["gemini_cli","Gemini CLI"],["opencode","OpenCode"],["antigravity","Antigravity"]].map(([provider, label]) => ({ provider, label, detected: true, readable: true, note: null })),
    kode_codex_threads: [], kode_model_context_windows: {}, pr_watch_check: [], kode_cli_threads: [], kode_import_events: [], kode_sync_hooks_status: { claude: false, codex: false, codexNotifyTaken: false }, open_in_apps: [], kode_path_exists: true, settings_tool_status: [{ id: "git", available: true, version: "2.50.1", detail: null, signedIn: null }, { id: "gh", available: true, version: "2.83.0", detail: "ada", signedIn: true }], list_sounds: ["Glass", "Ping", "Pop"], settings_list_worktrees: [{ path: "/Users/ada/.kontinue/worktrees/acme-store/kode-apple-pay", repo: "acme-store", branch: "kode/apple-pay", bytes: 184000000, changes: 3, modified: Math.floor(now / 1000) - 90000, ahead: 2, unpushed: 1 }], settings_storage_usage: [{ id: "worktrees", path: "/Users/ada/.kontinue/worktrees", bytes: 184000000 }, { id: "plugins", path: "/Users/ada/.kontinue/plugins", bytes: 2300000 }], settings_agent_storage: [{ id: "claude", name: "Claude Code", bytes: 940000000, folders: [{ path: "/Users/ada/.claude", bytes: 940000000, children: [{ id: "projects", path: "/Users/ada/.claude/projects", bytes: 800000000 }] }] }], kode_device_name: "Ada's MacBook", kode_computer_name: "Ada's MacBook", panel_git_branches: { current: "feat/apple-pay", branches: [] },
  },
};
const b = await chromium.launch({ channel: "chrome" });
const p = await b.newPage({ viewport: { width: 1360, height: 860 }, deviceScaleFactor: 1, colorScheme: which[1] || "dark" });
const seen = new Map(); 
p.on("pageerror", (e) => console.log("ERR", e.message.slice(0, 300)));
p.on("console", (c) => { const t = c.text(); if (t.startsWith("CMD ")) seen.set(t, 1); else if (c.type() === "error") console.log("LOG", t.slice(0, 260)); });
await p.addInitScript(({ entries, settings, cmds }) => {
  Object.defineProperty(navigator, "platform", { get: () => "MacIntel" });
  let id = 0;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = { metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } }, transformCallback: () => ++id, unregisterCallback() {}, convertFileSrc: (s) => s,
    invoke: async (cmd) => { if (cmd === "device_open") return { entries, imported: true, settings }; if (cmd in cmds) return cmds[cmd]; if (cmd.startsWith("plugin:event")) return 1; if (cmd === "plugin:path|resolve_directory") return "/Users/ada"; console.log("CMD " + cmd); if (/list|detect|changes|discover|branches|scan/.test(cmd)) return []; return null; } };
}, boot);
await p.goto("http://localhost:1425/"); await p.waitForTimeout(6000);
await p.evaluate(async (w) => {
  const rs = await import("/src/components/view/plan/run-state.ts");
  if (w !== "import" && w !== "resume") {
    const { TASK } = await import("/.shots/data.ts");
    rs.sendingSlot.set({ k1: true, k5: true });
    rs.pendingSlot.set({ k1: [{ id: "live", role: "assistant", modelId: "cli:claude:claude-opus-5-6", status: "thinking", content: "The API branch is in and its tests pass. I'm reviewing the button while the tests finish.", createdAt: Date.now(), toolSteps: [{ id: "z", name: "run_subagents", description: "Started 3 agents", state: "running", args: { task: TASK } }] }] });
    for (const f of (window.__run ?? [])) f();
  }
  if (w === "import") (await import("/src/lib/import-dialog.ts")).openImport("computer");
  if (w === "link") (await import("/src/lib/import-dialog.ts")).openImport("link");
}, which[0]);
await p.waitForTimeout(1500);

const out = "/tmp/kref/shots"; fs.mkdirSync(out, { recursive: true }); const T = which[1] || "dark";
const shot = (n) => p.screenshot({ path: `${out}/${T}-${n}.png` });
const measure = async (n) => fs.writeFileSync(`${out}/${T}-${n}.json`, JSON.stringify(await p.evaluate(() => [...document.querySelectorAll("body *")].map((e) => { const r = e.getBoundingClientRect(), c = getComputedStyle(e); const own = [...e.childNodes].filter((x) => x.nodeType === 3).map((x) => x.textContent.trim()).join(" ").trim(); if (!r.width || !r.height || r.x < 0) return null; const painted = own || e.tagName === "svg" || e.tagName === "IMG" || c.backgroundColor !== "rgba(0, 0, 0, 0)" || parseFloat(c.borderTopWidth) || parseFloat(c.borderLeftWidth) || parseFloat(c.borderBottomWidth); if (!painted) return null; return { t: e.tagName.toLowerCase(), x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1), text: own.slice(0, 60) || undefined, cls: e.tagName === "svg" ? (e.getAttribute("class") || "").slice(0, 60) : undefined, c: c.color, bg: c.backgroundColor === "rgba(0, 0, 0, 0)" ? undefined : c.backgroundColor, b: parseFloat(c.borderTopWidth) || parseFloat(c.borderLeftWidth) || parseFloat(c.borderBottomWidth) ? c.borderTopWidth + "/" + c.borderLeftWidth + "/" + c.borderBottomWidth + " " + c.borderTopColor : undefined, r: c.borderTopLeftRadius === "0px" ? undefined : c.borderTopLeftRadius, f: own ? `${c.fontSize}/${c.fontWeight}/${c.lineHeight}/${c.letterSpacing}` : undefined }; }).filter(Boolean))));
const click = async (name, exact = true) => { const l = p.getByRole("button", { name, exact }).first(); try { await l.click({ timeout: 1500 }); await p.waitForTimeout(700); return true; } catch (e) { console.log("no button", name); return false; } };

await p.keyboard.press("Meta+,"); await p.waitForTimeout(900);
for (const [n, label] of [["general","General"],["agents","Agents"],["personalization","Personalization"],["chat-agents","Chat agents"],["remote","Remote control"],["git","Git and review"],["terminal","Terminal and editor"],["storage","Worktrees and storage"],["snapshots","Snapshots"],["appearance","Appearance"],["notifications","Notifications"],["shortcuts","Keyboard shortcuts"],["data","Data"],["usage","Usage"],["account","Account"]]) {
  const nav = p.locator('section[aria-label="Settings"] button', { hasText: label }).first();
  try { await nav.click({ timeout: 1500 }); } catch { console.log("no", label); continue; }
  await p.waitForTimeout(700); await p.mouse.move(700, 858);
  await p.evaluate(() => { const m = document.querySelector("section[aria-label=Settings] main"); if (m) m.scrollTop = 0; });
  await shot("set-" + n); await measure("set-" + n);
  const more = await p.evaluate(() => { const m = document.querySelector("section[aria-label=Settings] main"); if (!m || m.scrollHeight <= m.clientHeight + 40) return false; m.scrollTop = m.scrollHeight; return true; });
  if (more) { await p.waitForTimeout(200); await shot("set-" + n + "-end"); await measure("set-" + n + "-end"); }
}
await b.close();
