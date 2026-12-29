// "Use your own agent subscription" in Kode: Claude Code, Codex, Cursor and
// any Agent Client Protocol (ACP) agent such as Gemini CLI or OpenCode.
//
// Each provider is an *instance* in Settings → Providers (you can add a
// second Claude account with its own config folder, for example). Enabled
// instances add their models to Kode's picker with ids like
// "cli:<instance>:<model>". Turns run the official CLI on this machine
// (Rust: src-tauri/src/cli_agents.rs, cli_acp.rs), never go through the
// Kontinue server and never count against Kode usage. We never read or
// forward the CLIs' own credentials; secret variables the user adds are kept
// in the keychain and only read by Rust when starting the CLI.

import { deviceStore } from "@/lib/device-store";
import { recordAgentRun } from "@/lib/agent-ledger";
import { Channel, invoke } from "@tauri-apps/api/core";
import { isActiveAccount } from "./kode-accounts";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import catalog from "./agent-catalog.json";
import builtIn from "./agent-models.json";
import { KODE_MODELS } from "@repo/ai/lib/kode";
import type { ModelOption } from "@repo/ai/lib/models";
import {
  EMPTY_CLI_CONFIG,
  EMPTY_CLI_MODELS,
  getSettings,
  settingsSaved,
  updateSettings,
  type AcpPreset,
  type AppSettings,
  type ProviderInstance,
  type ProviderKind,
  type RegistryRef,
} from "./app-settings";
import type { KodeToolStep } from "./kode-agent";
import type { KodeTodo } from "./kode-tools";
import { isWindows } from "@/lib/platform";

export type { ProviderInstance, ProviderKind, AcpPreset };

export type CliStatus = {
  /** Provider instance id. */
  instance: string;
  provider: ProviderKind;
  installed: boolean;
  version: string | null;
  path: string | null;
  /** From the CLI's own status command; null when it could not tell. */
  loggedIn: boolean | null;
  installMethod: "homebrew" | "npm" | "native" | "unknown" | null;
  /** Homebrew's slower Claude Code cask: updating can't reach the newest version. */
  stableChannel?: boolean;
  /** What the Update button runs (null = no known update command). */
  updateCommand: string | null;
  /** Why the CLI could not be used. */
  error: string | null;
};

export type CliTaskResult = { success: boolean; stopped: boolean; output: string };

export type CliEvent =
  | { type: "session"; sessionId: string; model: string | null }
  | { type: "text"; delta: string }
  | { type: "reasoning"; delta: string }
  /** A tool it uses, sent again as its state changes. */
  | { type: "step"; step: KodeToolStep }
  | { type: "todos"; items: KodeTodo[] }
  | { type: "notice"; message: string }
  /** Context the agent reported: tokens in its window now, and the window size. */
  | { type: "usage"; used: number | null; window: number | null }
  /** Tokens an ACP agent says this message took. */
  | { type: "spent"; tokens: number }
  /** A message sent mid-turn was picked up; what follows answers it. */
  | { type: "steered"; id: string }
  /** Reasoning levels an ACP agent offers for this model ("low" … "max"). */
  | { type: "efforts"; levels: string[] };

type CliRunResult = {
  sessionId: string | null;
  text: string;
  stopped: boolean;
  error: string | null;
  /** Epoch ms when the usage limit that stopped this turn resets, if known. */
  limitResetsAt: number | null;
};

// ---------------------------------------------------------------------------
// Provider kinds and ACP presets
// ---------------------------------------------------------------------------

type KindInfo = {
  name: string;
  /** models.dev logo key. */
  logo: string;
  /** Whose plan pays ("Uses your … plan"); null when it depends on the agent. */
  plan: string | null;
  loginCommand: string | null;
  install: string;
};

const KIND_INFO: Record<Exclude<ProviderKind, "acp">, KindInfo> = catalog.kinds;

export type AcpPresetInfo = KindInfo & {
  command: string;
  description: string;
  /** Sign-in methods the agent offers through ACP `authenticate`. */
  authMethods?: { id: string; label: string; description: string }[];
  /** ACP Registry id when the app downloads and updates the agent itself. */
  registryId?: string;
};

/** Where managed registry downloads live (see acp_registry.rs). */
export const ACP_AGENTS_DIR = "~/.kontinue/acp-agents";

/** Shared with Rust, which starts them (src-tauri/src/providers). */
export const ACP_PRESETS = catalog.presets as Record<AcpPreset, AcpPresetInfo>;

type InstanceRef = Pick<ProviderInstance, "kind" | "preset" | "registry">;

function info(instance: InstanceRef): KindInfo {
  if (instance.kind === "acp" && instance.registry) {
    const { name, icon } = instance.registry;
    return { name, logo: icon ?? "", plan: null, loginCommand: null, install: "https://agentclientprotocol.com/registry" };
  }
  return instance.kind === "acp" ? ACP_PRESETS[instance.preset ?? "custom"] : KIND_INFO[instance.kind];
}

/** Registry id when the app installs this agent itself (a download, not a CLI on PATH). */
export function managedAgentId(instance: InstanceRef): string | null {
  if (instance.kind !== "acp") return null;
  if (instance.registry) return instance.registry.binary ? instance.registry.id : null;
  return ACP_PRESETS[instance.preset ?? "custom"].registryId ?? null;
}

/** "Claude Code", "Gemini CLI", … (the kind, not the user's label). */
export function kindName(instance: InstanceRef): string {
  return info(instance).name;
}

export function providerLogo(instance: InstanceRef): string {
  return info(instance).logo;
}

export function installUrl(instance: InstanceRef): string {
  return info(instance).install;
}

/** "Uses your Claude plan", or a neutral line for agents billed elsewhere. */
export function cliPlanLabel(instance: InstanceRef): string {
  const plan = info(instance).plan;
  return plan ? `Uses your ${plan} plan` : "Runs with your own account";
}

/** Terminal command that signs the CLI in, when it has one. */
export function cliLoginCommand(instance: InstanceRef & { config?: { homeDir?: string } }): string | null {
  const command = info(instance).loginCommand;
  // A second OpenCode account signs in into its own data folder.
  const dataDir = instance.config?.homeDir?.trim();
  if (command && instance.kind === "acp" && instance.preset === "opencode" && dataDir) {
    return withVariable("XDG_DATA_HOME", dataDir, command);
  }
  return command;
}

/** What to type in a terminal to start this agent's own interface; null when it only runs inside another app. */
export function terminalCommand(instance: ProviderInstance): string | null {
  const home = instance.config.homeDir.trim();
  const at = (name: string, command: string) => (home ? withVariable(name, home, command) : command);
  const custom = instance.config.binaryPath.trim();
  const binary = (name: string) => (custom ? `${isWindows ? "& " : ""}${shellPath(custom)}` : name);
  if (instance.kind === "claude") return at("CLAUDE_CONFIG_DIR", binary("claude"));
  if (instance.kind === "codex") return at("CODEX_HOME", binary("codex"));
  if (instance.kind === "cursor") return binary("cursor-agent");
  switch (instance.preset) {
    case "gemini":
      return at("GEMINI_CLI_HOME", "gemini");
    case "opencode":
      return at("XDG_DATA_HOME", "opencode");
    case "goose":
      return "goose session";
    case "copilot":
    case "amp":
    case "qwen":
    case "auggie":
    case "kimi":
      return instance.preset;
    default:
      return null;
  }
}

/** A command with one variable set for it, the way the terminal here writes that. */
export function withVariable(name: string, value: string, command: string, windows = isWindows): string {
  return windows ? `$env:${name}=${shellPath(value, true)}; ${command}` : `${name}=${shellPath(value, false)} ${command}`;
}

/** Quoted for the shell, except a leading ~/, which it has to expand. */
function shellPath(value: string, windows = isWindows): string {
  // The terminal on Windows is PowerShell.
  if (windows) return value.startsWith("~/") ? `"$HOME/${value.slice(2)}"` : `'${value.replaceAll("'", "''")}'`;
  if (/^[\w@%+=:,./~-]+$/.test(value)) return value;
  const tail = value.startsWith("~/") ? value.slice(2) : value;
  return `${value.startsWith("~/") ? "~/" : ""}'${tail.replaceAll("'", "'\\''")}'`;
}

/** Per-account config/data folder field for ACP agents that support one (see cli_agents.rs). */
export function dataFolderInfo(
  instance: { kind: string; preset?: string | null },
): { label: string; description: string; placeholder: string } | null {
  if (instance.kind !== "acp") return null;
  switch (instance.preset) {
    case "opencode":
      return {
        label: "Data folder (XDG_DATA_HOME)",
        description: "Where this account's OpenCode sign-ins and sessions live. Use a different folder for each account.",
        placeholder: "~/.local/share",
      };
    case "antigravity":
      return {
        label: "Config folder (GEMINI_HOME)",
        description: "Where this account's Antigravity sign-in and sessions live. Leave empty for ~/.gemini.",
        placeholder: "~/.gemini-work",
      };
    case "gemini":
      return {
        label: "Home folder (GEMINI_CLI_HOME)",
        description: "Parent folder for this account's .gemini settings and sessions. Leave empty for your home folder.",
        placeholder: "~/.gemini-work",
      };
    default:
      return null;
  }
}

export function usesDataFolder(instance: { kind: string; preset?: string | null }): boolean {
  return dataFolderInfo(instance) !== null;
}

export function cliNeedsLogin(statuses: CliStatus[] | null, instanceId: string): boolean {
  return !!statuses?.some((s) => s.instance === instanceId && s.loggedIn === false);
}

// ---------------------------------------------------------------------------
// Instances (Settings → Providers)
// ---------------------------------------------------------------------------

export function getProviders(settings: AppSettings = getSettings()): ProviderInstance[] {
  return settings.kodeProviders ?? [];
}

export function getProvider(id: string, settings: AppSettings = getSettings()): ProviderInstance | undefined {
  return getProviders(settings).find((p) => p.id === id);
}

/** Update one instance, reading the latest settings so quick edits stack. */
export function updateProvider(id: string, patch: Partial<ProviderInstance>) {
  updateSettings({
    kodeProviders: getProviders().map((p) => (p.id === id ? { ...p, ...patch } : p)),
  });
}

export function addProvider(instance: ProviderInstance) {
  updateSettings({ kodeProviders: [...getProviders().filter((p) => p.id !== instance.id), instance] });
  void refreshCliProviders();
}

export function removeProvider(id: string) {
  const instance = getProvider(id);
  if (!instance || instance.builtIn) return;
  for (const variable of instance.variables.filter((v) => v.secret)) {
    void removeSecret(id, variable.name);
  }
  updateSettings({
    kodeProviders: getProviders().filter((p) => p.id !== id),
    // Still installed, so the next look would bring it straight back.
    kodeAgentsSeen: [...new Set([...getSettings().kodeAgentsSeen, instance.preset ?? id])],
  });
}

export const INSTANCE_ID_PATTERN = /^[A-Za-z0-9_-]+$/;

/** A free id based on `base` ("claude-2", …). */
export function suggestInstanceId(base: string): string {
  const slug = base.toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "") || "agent";
  const taken = new Set(getProviders().map((p) => p.id));
  if (!taken.has(slug)) return slug;
  for (let n = 2; ; n++) if (!taken.has(`${slug}-${n}`)) return `${slug}-${n}`;
}

export function newInstance(
  kind: ProviderKind,
  preset: AcpPreset | undefined,
  id: string,
  label: string,
): ProviderInstance {
  return {
    id,
    kind,
    preset: kind === "acp" ? preset ?? "custom" : undefined,
    label,
    accent: null,
    enabled: true,
    builtIn: false,
    config: {
      ...EMPTY_CLI_CONFIG,
      command: kind === "acp" ? ACP_PRESETS[preset ?? "custom"].command : "",
    },
    variables: [],
    models: EMPTY_CLI_MODELS,
  };
}

// ---------------------------------------------------------------------------
// Model catalog
// ---------------------------------------------------------------------------

export type CliModelInfo = {
  id: string;
  name: string;
  /** Short capability notes shown in Settings ("Reasoning", "Fast mode"). */
  tags?: string[];
  custom?: boolean;
  /** Replaced by a newer one: folded away in the picker. */
  older?: boolean;
  /** Reasoning levels the agent itself offers for it. */
  efforts?: string[];
};

// Claude Code accepts these names with `--model`. Codex, Cursor and ACP agents
// list the account's models themselves; Codex's list here only fills in until
// it has answered. The native app reads the same file.
const BUILTIN_MODELS: Record<ProviderKind, CliModelInfo[]> = {
  claude: builtIn.claude,
  codex: [
    ...builtIn.codex,
    ...KODE_MODELS.filter((m) => m.provider === "openai").map((m) => ({
      id: m.gatewayId.replace(/^openai\//, ""),
      name: m.name,
      tags: ["Reasoning"],
    })),
  ],
  cursor: [],
  acp: [],
};

/** Agents with no model list get one entry that keeps the agent's default. */
const DEFAULT_MODEL: CliModelInfo = { id: "default", name: "Default model" };

const CLI_ID_PREFIX = "cli:";

export function cliModelId(instanceId: string, model: string): string {
  return `${CLI_ID_PREFIX}${instanceId}:${model}`;
}

/** "cli:claude:claude-opus-5-5" → { instanceId: "claude", model: "claude-opus-5-5" }. */
export function parseCliModelId(id: string | null | undefined): { instanceId: string; model: string } | null {
  if (!id?.startsWith(CLI_ID_PREFIX)) return null;
  const rest = id.slice(CLI_ID_PREFIX.length);
  const split = rest.indexOf(":");
  if (split <= 0) return null;
  return { instanceId: rest.slice(0, split), model: rest.slice(split + 1) };
}

/** Every model an instance offers: built in, from the account, and custom. */
export function cliModelCatalog(
  instance: ProviderInstance,
  accountModels: Record<string, CliModelInfo[]>,
): CliModelInfo[] {
  const seen = new Set<string>();
  const account = accountModels[instance.id] ?? [];
  // Codex said what this ChatGPT plan has. Of ours, only what a newer Codex
  // would add is still worth showing.
  const ours =
    instance.kind === "codex" && account.length > 0
      ? BUILTIN_MODELS.codex.filter((m) => cliVersionIssue(m.id, instance, store.statuses) !== null)
      : BUILTIN_MODELS[instance.kind];
  const listed = [
    ...ours,
    ...account,
    ...instance.models.custom.map((m) => ({ ...m, custom: true })),
  ].filter((m) => !seen.has(m.id) && seen.add(m.id));
  return listed.length > 0 || instance.kind !== "acp" ? listed : [DEFAULT_MODEL];
}

/** Picker entry type for CLI models (the provider is a logo key). */
export type CliModelOption = Omit<ModelOption, "provider"> & {
  provider: string;
  /** Instance accent color, shown as a marker in the picker. */
  accent?: string | null;
  /** Instance label, used as the picker group. */
  group?: string;
  older?: boolean;
};

/** Enabled models of every switched-on, installed instance, for the picker. */
export function cliPickerModels(settings: AppSettings, store: CliStore): CliModelOption[] {
  return getProviders(settings).flatMap((instance) => {
    const installed = store.statuses?.some((s) => s.instance === instance.id && s.installed);
    if (!instance.enabled || !installed) return [];
    // Several accounts of one provider: only the active one is in the picker.
    if (!isActiveAccount(instance, settings)) return [];
    const disabled = new Set(instance.models.disabled);
    return cliModelCatalog(instance, store.accountModels)
      .filter((m) => !disabled.has(m.id))
      .map((m) => ({
        id: cliModelId(instance.id, m.id),
        name: m.name,
        provider: providerLogo(instance),
        accent: instance.accent,
        group: instance.label,
        older: m.older,
        description: `${instance.label} on this computer. ${cliPlanLabel(instance)}, not counted in Kode usage.`,
      }));
  });
}

/** Display name for a CLI model id, from its catalog when known. */
export function cliModelDisplayName(id: string): string | null {
  const parsed = parseCliModelId(id);
  if (!parsed) return null;
  const instance = getProvider(parsed.instanceId);
  const known = instance
    ? cliModelCatalog(instance, store.accountModels).find((m) => m.id === parsed.model)
    : undefined;
  return known?.name ?? parsed.model;
}

// ---------------------------------------------------------------------------
// Secret variables (keychain; values are write-only from here)
// ---------------------------------------------------------------------------

export function saveSecret(instanceId: string, name: string, value: string): Promise<void> {
  return invoke("kode_cli_secret_set", { instance: instanceId, name, value });
}

export function removeSecret(instanceId: string, name: string): Promise<void> {
  return invoke<void>("kode_cli_secret_remove", { instance: instanceId, name }).catch(() => {});
}

export function secretStatus(instanceId: string, names: string[]): Promise<boolean[]> {
  return invoke<boolean[]>("kode_cli_secret_status", { instance: instanceId, names }).catch(() =>
    names.map(() => false),
  );
}

// ---------------------------------------------------------------------------
// What Rust found out about each instance (src-tauri/src/providers/health.rs):
// installed, version, sign-in and models, checked again every so often.
// ---------------------------------------------------------------------------

export type CliStore = {
  statuses: CliStatus[] | null;
  /** Models listed by the agent itself, per instance (Cursor, ACP). */
  accountModels: Record<string, CliModelInfo[]>;
  /** Why listing an instance's models failed, if it did. */
  modelErrors: Record<string, string>;
  checkedAt: number | null;
  checking: boolean;
};
let store: CliStore = { statuses: null, accountModels: {}, modelErrors: {}, checkedAt: null, checking: false };
const storeListeners = new Set<() => void>();
let following = false;

function follow() {
  if (following) return;
  following = true;
  const show = (next: CliStore) => {
    store = next;
    storeListeners.forEach((fn) => fn());
  };
  // The first question also starts the checks, so listen before asking.
  void listen<CliStore>("providers-changed", ({ payload }) => show(payload))
    .then(() => invoke<CliStore>("providers_state"))
    .then((now) => !store.statuses && show(now))
    .catch((error) => console.error("Could not check your agents", error));
}

/** Ask an instance for its model list (Cursor: `models`; ACP: a test session). */
export function loadInstanceModels(instance: ProviderInstance): Promise<void> {
  return invoke<void>("providers_load_models", { instance }).catch(() => {});
}

/** Re-check every instance (install, version, sign-in, models) now. */
export async function refreshCliProviders(): Promise<void> {
  follow();
  // With what was just changed in Settings.
  await settingsSaved();
  await invoke("providers_refresh").catch(() => {});
}

function subscribeStore(listener: () => void) {
  storeListeners.add(listener);
  follow();
  return () => storeListeners.delete(listener);
}

export function useCliStore(): CliStore {
  return useSyncExternalStore(subscribeStore, () => store, () => store);
}

export function useCliProviders(): CliStatus[] | null {
  return useCliStore().statuses;
}

// ---------------------------------------------------------------------------
// Version support per model
// ---------------------------------------------------------------------------

function compareVersions(a: string, b: string): number {
  const pa = a.split(/[.-]/).map((n) => parseInt(n, 10) || 0);
  const pb = b.split(/[.-]/).map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (diff) return diff;
  }
  return 0;
}

/** Oldest CLI version that knows a model (null = any version). */
function minCliVersion(model: string, kind: ProviderKind): string | null {
  if (kind === "claude" && /^claude-(opus|sonnet)-5-6/.test(model)) return "2.1.354";
  if (kind === "codex" && model === "gpt-6.3-astra") return "0.177.3";
  // Claude Code learned Opus/Sonnet/Haiku 5.5 and Fable 5.1 in 2.1.293.
  if (kind === "claude" && /^claude-((opus|sonnet|haiku)-5-5|fable-5-1)/.test(model)) return "2.1.293";
  return null;
}

/** "Update Claude Code to v2.1.293 or newer…" when the CLI is too old. */
export function cliVersionIssue(model: string, instance: ProviderInstance, statuses: CliStatus[] | null): string | null {
  const status = statuses?.find((s) => s.instance === instance.id);
  const min = minCliVersion(model, instance.kind);
  if (!status?.version || !min || compareVersions(status.version, min) >= 0) return null;
  return `Needs ${kindName(instance)} ${min} or newer. You have ${status.version}.`;
}

/** Moves Homebrew's slower Claude Code to the one that gets every release. */
export const CLAUDE_LATEST_COMMAND = "brew uninstall --cask claude-code && brew install --cask claude-code@latest";

/** How to get an agent's newer models: a command to run yourself, or our Update button. */
export function cliUpdateStep(instance: ProviderInstance, statuses: CliStatus[] | null): { title: string; command: string | null } | null {
  const status = statuses?.find((s) => s.instance === instance.id);
  if (!status?.installed) return null;
  // Replacing the program is yours to do: if the install failed you'd be left without one.
  if (status.stableChannel) return { title: "Switch to claude-code@latest", command: CLAUDE_LATEST_COMMAND };
  return status.updateCommand ? { title: `Update ${kindName(instance)}`, command: null } : null;
}

/** Reasoning levels the agent listed for a model, if it did. */
export function listedEfforts(instanceId: string, model: string): string[] {
  return store.accountModels[instanceId]?.find((m) => m.id === model)?.efforts ?? [];
}

// ---------------------------------------------------------------------------
// Update / sign in / sign out (the agents' own commands)
// ---------------------------------------------------------------------------

export type CliTask = { kind: "update" } | { kind: "login" } | { kind: "logout" } | { kind: "install"; agentId: string };

/** Start a maintenance task; streams output lines and can be cancelled. */
export function startCliTask(
  instance: ProviderInstance,
  task: CliTask,
  onLine: (line: string) => void,
): { done: Promise<CliTaskResult>; cancel: () => void } {
  let runId: number | null = null;
  let cancelled = false;
  const cancel = () => {
    cancelled = true;
    if (runId !== null) void invoke("kode_cli_stop", { runId }).catch(() => {});
  };
  const done = (async () => {
    runId = await invoke<number>("kode_cli_new_run");
    if (cancelled) await invoke("kode_cli_stop", { runId }).catch(() => {});
    const channel = new Channel<string>();
    channel.onmessage = onLine;
    try {
      if (task.kind === "install") {
        return await invoke<CliTaskResult>("kode_acp_install", { runId, agentId: task.agentId, onLine: channel });
      }
      return task.kind === "update"
        ? await invoke<CliTaskResult>("kode_cli_update", { runId, instance, onLine: channel })
        : await invoke<CliTaskResult>("kode_cli_auth", { runId, instance, action: task.kind, onLine: channel });
    } finally {
      void refreshCliProviders();
    }
  })();
  return { done, cancel };
}

// ---------------------------------------------------------------------------
// Per-chat CLI session (so follow-ups continue the same agent conversation)
// ---------------------------------------------------------------------------

const SESSION_KEY = (chatId: string) => `kode.cli-session.${chatId}`;

export function getCliSession(chatId: string, instanceId: string): string | null {
  try {
    const raw = deviceStore.getItem(SESSION_KEY(chatId));
    if (!raw) return null;
    const stored = JSON.parse(raw) as { provider?: string; sessionId?: string };
    return stored.provider === instanceId && stored.sessionId ? stored.sessionId : null;
  } catch {
    return null;
  }
}

const sessionListeners = new Set<(chatId: string, instanceId: string, sessionId: string) => void>();

/** Told about every newly saved session (kode-continuity.ts mirrors them). */
export function onCliSessionSaved(listener: (chatId: string, instanceId: string, sessionId: string) => void) {
  sessionListeners.add(listener);
  return () => sessionListeners.delete(listener);
}

export function saveCliSession(chatId: string, instanceId: string, sessionId: string, { silent = false } = {}) {
  if (getCliSession(chatId, instanceId) === sessionId) return;
  try {
    deviceStore.setItem(SESSION_KEY(chatId), JSON.stringify({ provider: instanceId, sessionId }));
  } catch {
    // Storage unavailable: follow-ups just start a fresh session.
  }
  // `silent`: restoring from the mirror, nothing new to send back.
  if (!silent) for (const listener of sessionListeners) listener(chatId, instanceId, sessionId);
}

// ---------------------------------------------------------------------------
// Running a turn
// ---------------------------------------------------------------------------

export type RunCliTurnParams = {
  instance: ProviderInstance;
  root: string;
  prompt: string;
  sessionId: string | null;
  /** With `sessionId`: branch a new session from it instead of continuing it. */
  fork?: boolean;
  /** Model for the agent; null (or "default") keeps its default. */
  model: string | null;
  mode: string;
  /** Reasoning effort for agents that take one (Claude Code, Codex, Cursor, ACP). */
  effort?: string | null;
  /** The Kontinue chat this turn belongs to. Set for a main agent: it gets
   *  Kontinue's MCP server (sub-agents, threads) tied to this chat. Left out
   *  for sub-agents, so they can't start sub-agents of their own. */
  parentChatId?: string | null;
  /** Ultra and Token saver (kode-ultra.ts). */
  ultra?: boolean;
  tokenSaver?: boolean;
  /** Personalization and memory (kode-personal.ts), added to the instructions. */
  personalContext?: string;
  /** "Always allow" command prefixes for this project (Claude Code honors them). */
  allowCommands?: string[];
  signal?: AbortSignal;
  onEvent: (event: CliEvent) => void;
  /** Called once the turn can take messages. The function it gets hands one
   *  over, and says whether this agent can read it mid-turn. */
  onReady?: (send: (id: string, text: string) => Promise<boolean>) => void;
};

export async function runCliTurn({ signal, onEvent, onReady, ...request }: RunCliTurnParams): Promise<CliRunResult> {
  const runId = await invoke<number>("kode_cli_new_run");
  const stop = () => void invoke("kode_cli_stop", { runId }).catch(() => {});
  if (signal?.aborted) stop();
  signal?.addEventListener("abort", stop, { once: true });

  const channel = new Channel<CliEvent>();
  let ready = false;
  let tokens = 0;
  channel.onmessage = (event) => {
    if (event.type === "spent") {
      tokens += event.tokens;
      return;
    }
    if (!ready) {
      ready = true;
      onReady?.((id, text) => invoke<boolean>("kode_cli_steer", { runId, id, text }).catch(() => false));
    }
    onEvent(event);
  };
  try {
    return await invoke<CliRunResult>("kode_cli_run", { runId, request, onEvent: channel });
  } finally {
    signal?.removeEventListener("abort", stop);
    // The token count can land just after the answer.
    if (ready && request.instance.kind === "acp") window.setTimeout(() => recordAgentRun(request.instance.id, tokens), 1000);
  }
}

// ---------------------------------------------------------------------------
// ACP Registry (agentclientprotocol.com/registry)
// ---------------------------------------------------------------------------

type RegistryPackage = { package: string; args?: string[] };

export type RegistryAgent = {
  id: string;
  name: string;
  version: string;
  description: string;
  website?: string;
  repository?: string;
  icon?: string;
  distribution: {
    npx?: RegistryPackage;
    uvx?: RegistryPackage;
    binary?: Record<string, { archive: string; cmd: string; args?: string[] }>;
  };
};

export type AcpRegistry = { agents: RegistryAgent[]; platform: string };

let registryRequest: Promise<AcpRegistry> | null = null;

/** The registry index (fetched by the app, cached for the session). */
export function loadAcpRegistry(): Promise<AcpRegistry> {
  registryRequest ??= invoke<AcpRegistry>("kode_acp_registry").catch((error: unknown) => {
    registryRequest = null;
    throw error;
  });
  return registryRequest;
}

const quoteArg = (arg: string) => (/[\s"']/.test(arg) ? JSON.stringify(arg) : arg);

/** How to start a registry agent here, or null when it has nothing for this computer.
 *  Prefers a download (the app manages it), then npx, then uvx. */
export function registryLaunch(agent: RegistryAgent, platform: string): { command: string; ref: RegistryRef } | null {
  const ref = (binary: boolean): RegistryRef => ({ id: agent.id, name: agent.name, icon: agent.icon ?? null, binary });
  const join = (words: string[]) => words.map(quoteArg).join(" ");
  const binary = agent.distribution.binary?.[platform];
  if (binary) {
    const cmd = binary.cmd.replace(/^\.\//, "");
    return { command: join([`${ACP_AGENTS_DIR}/${agent.id}/${cmd}`, ...(binary.args ?? [])]), ref: ref(true) };
  }
  const npx = agent.distribution.npx;
  if (npx) return { command: join(["npx", "-y", npx.package, ...(npx.args ?? [])]), ref: ref(false) };
  const uvx = agent.distribution.uvx;
  if (uvx) return { command: join(["uvx", uvx.package, ...(uvx.args ?? [])]), ref: ref(false) };
  return null;
}
