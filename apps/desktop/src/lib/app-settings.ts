// Device-local app preferences, kept by Rust (src-tauri/src/device/settings.rs). Read anywhere with useAppSettings(); every
// value here is applied somewhere in the app (see the comment on each field).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { openedSettings } from "@/lib/device-store";
import defaults from "./settings-defaults.json";
import type { KodeAgentMode } from "@/lib/kode-tools";
import type { KodeEffort } from "@repo/ai/lib/kode";

export type TextSize = "small" | "default" | "large";
export type InterfaceFont = "system" | "figtree";

export type AppSettings = {
  /** ChatInput: Enter sends (true) or ⌘/Ctrl+Enter sends (false). */
  sendOnEnter: boolean;
  /** Home + Kode chats: show the floating message navigator. */
  showTurnNavigator: boolean;
  /** PlanView: model a new Kode session starts with. */
  defaultKodeModel: string | null;
  /** PlanView: permission mode a new Kode session starts with. */
  defaultKodeMode: KodeAgentMode;
  /** Root zoom level for all UI text. */
  textSize: TextSize;
  /** Turns off animations and transitions app-wide. */
  reduceMotion: boolean;
  /** Kode: use the model's fast variant when available (Pro/Max). */
  kodeFastMode: boolean;
  /** Kode reasoning effort ("off" where the model allows it). */
  kodeReasoning: KodeEffort | "off";
  /** Kode context budget in tokens (null = default). Drives the meter + compaction. */
  kodeContextWindow: number | null;
  /** Token saver (kode-ultra.ts): trims old tool output, asks agents to be brief. */
  kodeTokenSaver: boolean;
  /** Settings → Personalization (kode-personal.ts): sent to every model and agent. */
  personalName: string;
  personalAbout: string;
  personalInstructions: string;
  responseStyle: "default" | "concise" | "explanatory" | "learning" | "formal";
  /** When personalization last changed here or on the server (kode-personal-sync.tsx). */
  personalUpdatedAt: number;
  /** Kode's own models read KODE.md / AGENTS.md / CLAUDE.md. */
  kodeProjectInstructions: boolean;
  /** Memory across chats (kode-memory.ts): use saved memories / let Kode save new ones. */
  kodeMemory: boolean;
  kodeMemorySave: boolean;
  /** Commands allowed without asking, per project (kode-permissions.ts). */
  kodeAllowRules: { root: string; tool: string; pattern: string; createdAt: number }[];
  /** Settings → Providers: the user's own CLI agents (Claude Code, Codex,
   *  Cursor, ACP agents). Enabled ones add their models to the Kode picker. */
  kodeProviders: ProviderInstance[];
  /** Agents already found on this computer once, so one you turned off or removed stays that way. */
  kodeAgentsSeen: string[];
  /** Re-check CLI install / version / sign-in every N seconds (0 = off). */
  kodeCliHealthInterval: number;
  /** Active account per provider ("claude", "codex", "acp:<preset>") when
   *  there are several accounts of it (kode-accounts.ts). */
  kodeActiveAccounts: Record<string, string>;
  /** Rail: screens hidden from it (its ⋯ menu), and whether it hides until you reach for it. */
  railHidden: string[];
  railAutoHide: boolean;
  /** Status bar: keep this computer awake while the app is open. */
  keepAwake: boolean;
  /** Status bar and Usage: also ask cursor.com, with the sign-in Cursor saved on this Mac. */
  cursorUsage: boolean;
  /** Status bar: agents taken out of "Used" (instance ids, "kontinue" for Kontinue's plan). */
  usageHidden: string[];
  /** Getting started: put away. */
  gettingStartedHidden: boolean;
  /** Tips beside the thread list, in the native app. */
  showTips: boolean;
  /** Sidebar: no Bots section while you have none. */
  botsHidden: boolean;
  /** First-run questions answered or skipped. */
  onboarded: boolean;
  /** Sidebar: threads under their projects, or one list by last use. */
  sidebarGroup: "project" | "recent";
  /** Sidebar: the list of threads nothing has happened in for a while is open. */
  settledOpen: boolean;
  /** Root font family for the whole UI. */
  interfaceFont: InterfaceFont;
  /** kode-workspace deleteChat: ask before deleting a chat. */
  confirmDelete: boolean;
  /** KodeView / session import: the snapshot shortcut and menu entry. */
  snapshotsEnabled: boolean;
  /** SnapshotDialog: seconds to switch apps before capturing. */
  snapshotDelay: number;
  /** SnapshotDialog: send the front app's accessibility tree as text. */
  snapshotIncludeTree: boolean;
  /** SnapshotDialog: also save the screenshot into the project. */
  snapshotSaveImage: boolean;
  /** SnapshotDialog: model and mode the snapshot thread runs on (null = Kode default). */
  snapshotModel: string | null;
  snapshotMode: KodeAgentMode;
  /** kode-pr-watch: Auto-fix starts on for PRs a chat opens. */
  prAutoFixDefault: boolean;
  /** kode-pr-watcher: seconds between PR checks (0 = paused). */
  prPollSeconds: number;
  /** PR tab: merge method preselected when merging. */
  prMergeMethod: "squash" | "merge" | "rebase";
  /** task-reminders: macOS notification when a task's reminder is due. */
  taskReminders: boolean;
  /** kode-notify: macOS notifications for Kode threads. */
  threadNotifications: "off" | "background" | "always";
  /** kode-notify: toast when another thread finishes while the app has focus. */
  inAppNotifications: boolean;
  /** PlanView: queue a limited prompt for the reset time automatically. */
  autoResumeLimited: boolean;
  /** Only the Rust app (apps/desktop-native) reads it: the icon in the menu bar or tray. */
  trayIcon: boolean;
  /** KodeComposerBar: where new threads start ("worktree" = a new git worktree). */
  newThreadWorkspace: "local" | "worktree";
  /** kode-remote-host: let your phone and the web app run Kode on this computer. */
  remoteControl: boolean;
  /** kode-remote-host: how this computer is named on your other devices ("" = default). */
  remoteDeviceName: string;
  /** Prefix for branches Kode names (new worktrees, sub-agents). "" = none. */
  branchPrefix: string;
  /** kode-review: the model that reviews ("" = the one new threads use). */
  reviewModelId: string;
  /** useAutoReview: review a project's changes when a thread that made them finishes. */
  autoReview: boolean;
  /** useAutoReview: review each new commit. */
  autoReviewCommits: boolean;
  /** useAutoReview: hand critical findings of those reviews to an agent. */
  autoFixCritical: boolean;
  /** kode-review: a second reader tries to refute each finding. */
  reviewDoubleCheck: boolean;
  /** kode-review: who that is ("" = the reviewer itself). */
  reviewSecondModelId: string;
  /** Whether an agent opens as a chat or in its own terminal interface (kode-open-agent.ts). */
  openAgentsAs: "chat" | "terminal";
  /** Settings → Terminal and editor. The editor's own live in monaco/prefs.ts. */
  terminalFontSize: number;
  terminalCursor: "block" | "bar" | "underline";
  terminalCopyOnSelect: boolean;
  terminalScrollback: number;
  /** Source control and diffs. */
  diffLayout: "stacked" | "split";
  diffHideWhitespace: boolean;
  diffDefaultCollapsed: boolean;
  /** kode-notify: play a sound with thread notifications. */
  notificationSound: boolean;
  /** Alert sound by name (settings_info::list_sounds). One this computer lacks plays its default. */
  notificationSoundName: string;
  /** Sidebar + command palette project order. */
  projectOrder: "recent" | "added" | "name";
  /** importFolder: folder the Add project dialog opens in ("" = ~/). */
  addProjectDir: string;
  /** addWorktree: base new branches on origin/<current branch>. */
  worktreeFromOrigin: boolean;
  /** kode-workspace togglePinChat: ask before unpinning. */
  confirmUnpin: boolean;
  /** kode-pr-watcher: archive a Kode chat when its PR merges. */
  autoArchiveMerged: boolean;
  /** AutoArchive: archive Kode chats idle this many days (0 = off). */
  autoArchiveInactiveDays: number;
  /** addWorktree: folder for new worktrees ("" = ~/.kontinue/worktrees). */
  worktreeLocation: string;
  /** kode-cleanup rules (Settings → Storage). */
  cleanupDeletedThreads: boolean;
  cleanupInactiveDays: number;
  cleanupMerged: boolean;
  cleanupUnchanged: boolean;
  /** Worktrees kept even when a rule matches. */
  cleanupKeep: "uncommitted" | "unpushed" | "none";
  /** Delete .kode/attachments files older than this many days (0 = off). */
  cleanupAttachmentsDays: number;
};

/** "acp" = any agent started with an Agent Client Protocol command. */
export type ProviderKind = "claude" | "codex" | "cursor" | "acp";
/** Known ACP agents (sets the default command, logo and update method). */
export type AcpPreset =
  | "gemini"
  | "antigravity"
  | "opencode"
  | "copilot"
  | "amp"
  | "qwen"
  | "goose"
  | "auggie"
  | "kimi"
  | "claude-acp"
  | "codex-acp"
  | "custom";

/** ACP Registry agent an instance came from. `binary` agents are downloaded
 *  and updated by the app (~/.kontinue/acp-agents/<id>). */
export type RegistryRef = { id: string; name: string; icon: string | null; binary: boolean };

export type CliConfigSetting = {
  /** Command name or full path to the binary. */
  binaryPath: string;
  /** Config folder (CLAUDE_CONFIG_DIR / CODEX_HOME). */
  homeDir: string;
  /** Extra arguments added to every turn, as typed. */
  launchArgs: string;
  /** ACP: command that starts the agent, as typed. */
  command: string;
  /** ACP: sign-in method id used by Sign in. */
  authMethod: string;
};

export type CliModelSetting = {
  /** Model ids turned off in Settings → Providers. */
  disabled: string[];
  /** Models the user added by id. */
  custom: { id: string; name: string }[];
};

/** Environment variable for an instance. Secret values live in the keychain
 *  (value is "" here); plain ones are stored with the setting. */
export type ProviderVariable = { name: string; value: string; secret: boolean };

export type ProviderInstance = {
  /** Unique id (letters, digits, "-" or "_"). Used in model ids and the keychain. */
  id: string;
  kind: ProviderKind;
  preset?: AcpPreset;
  /** Added from the ACP Registry: the registry entry it came from. */
  registry?: RegistryRef;
  label: string;
  /** Optional marker color shown in the picker. */
  accent: string | null;
  /** This agent's own answer to `openAgentsAs`. */
  openAs?: "chat" | "terminal";
  enabled: boolean;
  /** Claude Code, Codex and Cursor are always listed and cannot be removed. */
  builtIn: boolean;
  config: CliConfigSetting;
  variables: ProviderVariable[];
  models: CliModelSetting;
};

export const EMPTY_CLI_MODELS: CliModelSetting = { disabled: [], custom: [] };

export const EMPTY_CLI_CONFIG: CliConfigSetting = {
  binaryPath: "",
  homeDir: "",
  launchArgs: "",
  command: "",
  authMethod: "",
};

/** Shared with Rust, which also fills in and checks what was saved (src-tauri/src/device/settings.rs). */
export const DEFAULT_SETTINGS = defaults as unknown as AppSettings;
export const DEFAULT_PROVIDERS = DEFAULT_SETTINGS.kodeProviders;

const TEXT_SCALE: Record<TextSize, number> = { small: 0.92, default: 1, large: 1.08 };
const IN_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
let appliedScale: number | null = null;

/**
 * Text size is native page zoom in the app (Rust `ui_set_text_scale`), never
 * CSS `zoom` on the root: WebKit hit-tests CSS-zoomed scroll containers at the
 * wrong spot (a click picks another row) and Radix popovers measure in the
 * wrong space, so layouts built for the default size broke. Page zoom scales
 * every pixel the same way, exactly like ⌘+.
 */
function applyTextScale(scale: number) {
  if (appliedScale === scale) return;
  appliedScale = scale;
  const root = document.documentElement;
  if (!IN_TAURI) {
    // Plain browser (vite preview): nothing native to call.
    root.style.setProperty("zoom", scale === 1 ? "" : String(scale));
    return;
  }
  root.style.removeProperty("zoom");
  void invoke("ui_set_text_scale", { scale }).catch(() => {});
}

let current = (openedSettings() ?? DEFAULT_SETTINGS) as AppSettings;
const listeners = new Set<() => void>();
/** Changes on their way to Rust: what it answers only counts once they all arrived. */
let saving: Promise<unknown> = Promise.resolve();
let pending = 0;

function show(settings: AppSettings) {
  current = settings;
  apply(current);
  for (const listener of listeners) listener();
}

function apply(settings: AppSettings) {
  // No DOM in tests (bun) or workers: nothing to apply.
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  applyTextScale(TEXT_SCALE[settings.textSize] ?? 1);
  root.classList.toggle("reduce-motion", settings.reduceMotion);
  root.classList.toggle("font-figtree", settings.interfaceFont === "figtree");
}

export function getSettings(): AppSettings {
  return current;
}

export function updateSettings(patch: Partial<AppSettings>) {
  show({ ...current, ...patch });
  if (!openedSettings()) return;
  pending += 1;
  // One at a time, so a later change never lands before an earlier one.
  saving = saving
    .then(() => invoke<AppSettings>("settings_update", { patch }))
    .catch((error) => console.error("Could not save the settings", error))
    .then((saved) => {
      pending -= 1;
      if (saved && pending === 0 && JSON.stringify(saved) !== JSON.stringify(current)) show(saved);
    });
}

/** Once Rust has every change made so far. */
export const settingsSaved = () => saving;

export function resetSettings() {
  updateSettings(DEFAULT_SETTINGS);
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useAppSettings(): AppSettings {
  return useSyncExternalStore(subscribe, getSettings, getSettings);
}

/** Call once at startup so saved text size / motion apply before first paint. */
export function installAppSettings() {
  apply(current);
  // Rust changes some itself (agents it finds on this computer).
  if (openedSettings()) void listen<AppSettings>("settings-changed", ({ payload }) => pending === 0 && show(payload));
}
