import { chromium } from "playwright-core";
import fs from "node:fs";
const which = process.argv.slice(2);
const now = Date.now(), m = 6e4;
const settings = JSON.parse(fs.readFileSync(new URL("../src/lib/settings-defaults.json", import.meta.url)));
settings.kodeProviders = settings.kodeProviders.map((p) => ({ ...p, enabled: true }));
settings.kodeAgentsSeen = settings.kodeProviders.map((p) => p.id);
const root = "/Users/ada/code/acme-store", api = "/Users/ada/code/acme-api", mob = "/Users/ada/code/acme-mobile";
const step = (id, name, description, state = "done", args = {}) => ({ id, name, description, state, args });
const run = (id, modelName, provider, status, preview, files, additions, deletions, steps) => ({ id, modelId: id, modelName, provider, status, chatId: null, worktree: `${root}-${id}`, branch: `kode/${id}`, preview, reply: "", steps, error: null, files, additions, deletions, startedAt: now - 4 * m, finishedAt: status === "done" ? now - m : null });
const S = (provider, title, projectPath, ago, extra = {}) => ({ provider, sessionId: title, title, projectPath, projectRoot: projectPath, projectExists: true, gitBranch: "main", model: null, lastActivity: now - ago * m, sourcePath: "/x/" + title, sizeBytes: 240000, ...extra });
const bot = (id, name, face, job, webhooks = []) => ({ id, name, face, job, projectPath: root, modelId: "cli:claude:claude-opus-5-6", mode: "auto", webhooks, chatId: id, createdAt: now - 9e8 });
const bots = [bot("b3", "Relay", 2, "Look into production errors and prepare a fix", ["sentry"]), bot("b2", "Iris", 4, "Review yesterday's commits"), bot("b1", "Patch", 1, "Keep dependencies up to date")];
const auto = (id, name, prompt, repeat, time, day, botId, projectPath, next, last, enabled = true) => ({ id, name, prompt, projectPath, modelId: "cli:claude:claude-opus-5-6", mode: "auto", botId, repeat, time, day, enabled, createdAt: now - 9e8, lastRunAt: last ? now - last * m : null, lastChatId: last ? (botId ?? "k5") : null, nextRunAt: now + next * m });
const automations = [
  auto("a1", "Review yesterday's commits", "Read every commit from yesterday and flag anything risky.", "weekdays", "08:30", 1, "b2", root, 430, 1010),
  auto("a2", "Update dependencies", "Update minor versions, run the tests and open a pull request.", "weekly", "09:00", 1, "b1", root, 460, 9620),
  auto("a3", "Fix failing checks", "Look at open pull requests and fix checks that fail.", "daily", "13:00", 1, null, api, 700, 740),
  auto("a4", "Check checkout errors", "Look for new checkout errors and explain the cause.", "hourly", "00:00", 1, "b3", root, 28, 32),
  auto("a5", "Draft release notes", "Summarise merged work since the last release in plain words.", "weekly", "16:00", 5, null, mob, 6900, 3180),
];
const finding = (id, file, line, severity, category, title, body, why, fix, extra = {}) => ({ id, file, line, severity, category, title, body, why, fix, state: "open", ...extra });
const review = { id: "rv1", root, scope: { kind: "uncommitted" }, modelId: "cli:codex:gpt-6.3-astra", against: "the last commit", startedAt: now - 3 * m, finishedAt: now - m, state: "done", activity: "", error: null, summary: "Apple Pay works end to end. One bug can charge the wrong total, so fix that before merging.", files: 6, skipped: [], skills: ["bug-hunt", "security"], tools: ["TypeScript", "Biome"], rejected: 2, findings: [
  finding("f1", "src/checkout/ApplePayButton.tsx", 48, "high", "bug", "Total ignores the discount code", "The sheet uses `cart.subtotal`, but the order charges `cart.total`.", "Someone with a discount sees a higher price in Apple Pay.", "Pass `cart.total` to the payment sheet.", { original: "amount: cart.subtotal,", replacement: "amount: cart.total," }),
  finding("f2", "src/server/payments.ts", 91, "medium", "security", "Merchant domain isn't checked", "The session route accepts any `Origin`.", "Another site could start a payment session in your name.", "Compare it with the allowed domains."),
  finding("f3", "src/checkout/PaymentStep.tsx", 27, "low", "quality", "Loading state never clears on cancel", "Closing the sheet leaves the button spinning.", "The customer has to reload the page.", "Reset it in `oncancel`.", { state: "fixed" }),
] };
const boot = {
  entries: {
    "vite-ui-theme": "light", "kontinue.bots": JSON.stringify(bots), "kontinue.automations": JSON.stringify(automations), "kontinue.reviews": JSON.stringify({ [root]: review }), "kontinue.last-tab": "kode", "kontinue.panel.open": (which[0] === "import") ? "0" : "1", "kontinue.last-project": "f1",
    "kontinue.getting-started": JSON.stringify(["agent","project","thread","phone","setup","parallel","browser","pr","automation","design"]), "kontinue.getting-started.hidden": "1",
    "kontinue:kode-folders:v1": JSON.stringify([{ id: "f1", name: "acme-store", path: root }, { id: "f2", name: "acme-api", path: api }, { id: "f3", name: "acme-mobile", path: mob }]),
    "kontinue:kode-chat-folder:v1": JSON.stringify({ k1: "f1", k2: "f1", k3: "f1", k4: "f1", k5: "f2", k6: "f2", k7: "f3", k8: "f3", b1: "f1", b2: "f1", b3: "f1" }),
    "kontinue.kode.chat-prefs": JSON.stringify([["k1","cli:claude:claude-opus-5-6"],["k2","cli:codex:gpt-6.3-astra"],["k3","cli:codex:gpt-6.3-astra"],["k4","cli:claude:claude-sonnet-5-6"],["k5","cli:claude:claude-opus-5-6"],["k6","cli:cursor:auto"],["k7","cli:cursor:auto"],["b1","cli:claude:claude-opus-5-6"],["b2","cli:claude:claude-opus-5-6"],["b3","cli:claude:claude-opus-5-6"]].map(([k, modelId]) => [k, { modelId }])),
    "kontinue.kode.panes": JSON.stringify({ layout: "p1", panes: { p1: { tabs: ["thread:k1", "thread:k2"], active: (which[0] === "import" || which[0] === "resume") ? "thread:k2" : "thread:k1", chat: (which[0] === "import" || which[0] === "resume") ? "thread:k2" : "thread:k1" } }, focused: "p1", tabs: { "thread:k1": { kind: "thread", chatId: "k1", kept: true }, "thread:k2": { kind: "thread", chatId: "k2", kept: true } }, closed: [] }),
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
    kode_codex_threads: [], kode_model_context_windows: {}, pr_watch_check: [], kode_cli_threads: [], kode_import_events: [], kode_sync_hooks_status: { claude: false, codex: false, codexNotifyTaken: false }, open_in_apps: [], kode_path_exists: true, kode_device_name: "Ada's MacBook", kode_computer_name: "Ada's MacBook", panel_git_branches: { current: "feat/apple-pay", branches: [] },
  },
};
const b = await chromium.launch({ channel: "chrome" });
const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, colorScheme: "light" });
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
  if (!["import", "resume", "bots", "schedule", "design"].includes(w)) {
    const { TASK } = await import("/.shots/data.ts");
    rs.sendingSlot.set({ k1: true, k5: true });
    rs.pendingSlot.set({ k1: [{ id: "live", role: "assistant", modelId: "cli:claude:claude-opus-5-6", status: "thinking", content: "The API branch is in and its tests pass. I'm reviewing the button while the tests finish.", createdAt: Date.now(), toolSteps: [{ id: "z", name: "run_subagents", description: "Started 3 agents", state: "running", args: { task: TASK } }] }] });
    for (const f of (window.__run ?? [])) f();
  }
  if (w === "import") (await import("/src/lib/import-dialog.ts")).openImport("computer");
  if (w === "link") (await import("/src/lib/import-dialog.ts")).openImport("link");
}, which[0]);
await p.waitForTimeout(1800);
const rail = async (l) => { await p.getByRole("button", { name: l, exact: true }).first().click(); await p.waitForTimeout(900); };
if (which[0] === "review") { await rail("Review"); await p.getByText("Total ignores the discount code").first().click(); await p.waitForTimeout(900); }
if (which[0] === "schedule") await rail("Automations");
if (which[0] === "bots") { await p.getByText("Relay", { exact: true }).first().click(); await p.waitForTimeout(1200); }
if (which[0] === "design") {
  const { screens } = await import("./screens.mjs");
  await p.evaluate((d) => new Promise((ok, no) => { const r = indexedDB.open("kontinue-designs", 1); r.onupgradeneeded = () => r.result.createObjectStore("designs", { keyPath: "id" }); r.onerror = no; r.onsuccess = () => { const t = r.result.transaction("designs", "readwrite"); t.objectStore("designs").put(d); t.oncomplete = () => { r.result.close(); ok(); }; }; }),
    { id: "d1", name: "Apple Pay checkout", projectPath: root, createdAt: now - 9e6, updatedAt: now - 6e4, screens, messages: [
      { id: "1", role: "user", text: "Design the Apple Pay checkout for phones. Match the store.", at: now - 9 * m },
      { id: "2", role: "assistant", text: "Here are three screens: the cart, the payment step and the confirmation. They use the store's green and its type.", at: now - 8 * m },
      { id: "3", role: "user", text: "Show the discount before they pay.", at: now - 3 * m },
      { id: "4", role: "assistant", text: "Done. The discount now sits above the total on the payment screen.", at: now - 2 * m } ] });
  await p.reload(); await p.waitForTimeout(5000);
  await rail("Design"); await p.waitForTimeout(1500); await p.screenshot({ path: "/tmp/shot-design0.png" }); await p.getByText("Apple Pay checkout").first().click({ timeout: 5000 }); await p.waitForTimeout(1800);
}
await p.mouse.move(720, 890); await p.evaluate(() => document.activeElement?.blur()); await p.waitForTimeout(500);
if (which[0] === "import" || which[0] === "link") { await p.addStyleTag({ content: "[role=dialog]{box-shadow:none!important}" }); await p.evaluate(() => document.activeElement?.blur()); await p.waitForTimeout(300); await p.locator("[role=dialog]").first().screenshot({ path: `/tmp/dialog-${which[0]}.png` }); }
if (which[0] === "models") { await p.getByRole("button", { name: /Opus 5.6/ }).last().click(); await p.waitForTimeout(1200); }
await p.screenshot({ path: `/tmp/shot-${which[0]}.png` });
console.log([...seen.keys()].join(" "));
await b.close();
