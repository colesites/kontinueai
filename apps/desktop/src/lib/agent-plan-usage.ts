// Plan usage of the coding agents Kode runs on the user's own plans, shared by
// Settings → Usage → Your own plans and the composer's context popover.
//
// Claude Code and Codex are asked on this Mac (agent_usage.rs: a local
// `claude -p /usage` / `codex app-server`, which uses none of the plan).
// Cursor keeps it on cursor.com; once you turn it on (status bar or Usage),
// that is asked with the sign-in the Cursor app saved on this Mac. OpenCode has
// no plan of its own, but counts what it used. Every other agent only shows its
// limits on its website, so for those Kontinue counts what it sent them itself
// (agent-ledger.ts).

import { deviceStore } from "@/lib/device-store";
import { useEffect, useState, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getSettings, type ProviderInstance } from "@/lib/app-settings";

export type UsageLimit = { label: string; percent: number; resetsAt: number | null };
/** What an agent used lately: today (0), the last 7 days, the last 30. */
export type Spent = { days: number; messages: number; tokens: number; cost: number };
type UsageKind = "claude" | "codex" | "cursor" | "opencode";
export type AgentUsage = {
  id: string;
  label: string;
  kind: UsageKind;
  plan: string | null;
  email: string | null;
  live: boolean;
  limits: UsageLimit[];
  spent: Spent[];
  asOf: number | null;
  note: string | null;
};

/** What agent_usage.rs needs to ask one account. */
export type UsageAccount = {
  id: string;
  label: string;
  kind: UsageKind;
  homeDir: string;
  binaryPath: string;
};

/** Agents that keep no usage on this Mac: where to check instead. */
export const AGENT_DASHBOARDS: Record<string, { name: string; url: string }> = {
  cursor: { name: "Cursor", url: "https://cursor.com/dashboard?tab=usage" },
  gemini: { name: "Gemini CLI", url: "https://aistudio.google.com/usage" },
  antigravity: { name: "Antigravity", url: "https://antigravity.google/docs/plans" },
  opencode: { name: "OpenCode", url: "https://opencode.ai/auth" },
  copilot: { name: "GitHub Copilot", url: "https://github.com/settings/copilot" },
  amp: { name: "Amp", url: "https://ampcode.com/settings" },
};

/** The account to ask for an instance, or null when it can't be asked here. */
export function usageAccount(instance: ProviderInstance): UsageAccount | null {
  if (instance.kind === "cursor" && !getSettings().cursorUsage) return null;
  if (instance.kind === "acp") {
    if (instance.preset !== "opencode") return null;
    // The program from its start command ("opencode acp"), if that's still it.
    const program = instance.config.command.trim().split(/\s+/)[0] ?? "";
    return { id: instance.id, label: instance.label, kind: "opencode", homeDir: instance.config.homeDir.trim(), binaryPath: /(^|\/)opencode$/.test(program) ? program : "" };
  }
  return {
    id: instance.id,
    label: instance.label,
    kind: instance.kind,
    homeDir: instance.config.homeDir.trim(),
    binaryPath: instance.config.binaryPath.trim(),
  };
}

/** Where an instance's usage lives online, if it keeps none on this Mac. */
export function usageDashboard(instance: ProviderInstance): { name: string; url: string } | null {
  const key = instance.kind === "cursor" ? "cursor" : instance.kind === "acp" ? instance.preset ?? "" : "";
  return AGENT_DASHBOARDS[key] ?? null;
}

// Last answer per account, kept for the session so both places show a number
// at once and hovering the context meter doesn't start a CLI every time.
const cache = new Map<string, { usage: AgentUsage | null; at: number }>();
const FRESH_MS = 60_000;

export function cachedAgentUsage(id: string): AgentUsage | null | undefined {
  return cache.get(id)?.usage;
}

// The status bar shows the last known numbers right after launch, so the
// percentages (never the account's email) are also kept on disk.
const SAVED_KEY = "kontinue.agent-usage";
export type SavedUsage = { id: string; label: string; kind: AgentUsage["kind"]; plan: string | null; limits: UsageLimit[]; spent?: Spent[]; at: number };

let saved: SavedUsage[] = (() => {
  try {
    const raw = JSON.parse(deviceStore.getItem(SAVED_KEY) ?? "[]") as SavedUsage[];
    return Array.isArray(raw) ? raw.filter((item) => Array.isArray(item?.limits)) : [];
  } catch {
    return [];
  }
})();
const savedListeners = new Set<() => void>();

function saveUsage(list: AgentUsage[], at: number) {
  const fresh = list
    .filter((item) => item.limits.length > 0 || item.spent.length > 0)
    .map(({ id, label, kind, plan, limits, spent }) => ({ id, label, kind, plan, limits, spent, at }));
  if (fresh.length === 0) return;
  saved = [...saved.filter((item) => !fresh.some((next) => next.id === item.id)), ...fresh];
  try {
    deviceStore.setItem(SAVED_KEY, JSON.stringify(saved));
  } catch {
    // Shown for this session only.
  }
  for (const listener of savedListeners) listener();
}

/** Last known plan usage of each agent account, updated whenever it is read. */
export function useSavedUsage(): SavedUsage[] {
  return useSyncExternalStore(
    (listener) => {
      savedListeners.add(listener);
      return () => {
        savedListeners.delete(listener);
      };
    },
    () => saved,
  );
}

/** Ask the given accounts for their usage and remember the answers. */
export async function readAgentUsage(accounts: UsageAccount[]): Promise<AgentUsage[]> {
  const usage = await invoke<AgentUsage[]>("settings_agent_usage", { accounts });
  const at = Date.now();
  for (const account of accounts) {
    cache.set(account.id, { usage: usage.find((u) => u.id === account.id) ?? null, at });
  }
  saveUsage(usage, at);
  return usage;
}

/**
 * One instance's usage while `active` (e.g. the popover is open). Shows the
 * last answer at once and asks again when it is more than a minute old.
 */
export function useInstancePlanUsage(instance: ProviderInstance | null, active: boolean) {
  const account = instance ? usageAccount(instance) : null;
  const key = account ? JSON.stringify(account) : "";
  const [usage, setUsage] = useState<AgentUsage | null | undefined>(() =>
    account ? cachedAgentUsage(account.id) : undefined,
  );
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!account) return;
    const hit = cache.get(account.id);
    setUsage(hit?.usage);
    if (!active || (hit && Date.now() - hit.at < FRESH_MS)) return;
    let cancelled = false;
    setLoading(true);
    readAgentUsage([account])
      .then((list) => !cancelled && setUsage(list.find((u) => u.id === account.id) ?? null))
      .catch(() => !cancelled && setUsage(null))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
    // The account is compared by value (key).
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, active]);

  return { usage, loading };
}
