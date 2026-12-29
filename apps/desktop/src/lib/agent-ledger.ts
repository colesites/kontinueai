// What each connected agent did in Kontinue, by day. Agents like Antigravity
// and Gemini CLI don't say how much of a plan is used, so this is what the
// status bar and Usage can honestly show for them. Kept on this computer.

import { deviceStore } from "@/lib/device-store";
import { useSyncExternalStore } from "react";
import type { Spent } from "@/lib/agent-plan-usage";

type Day = { day: string; messages: number; tokens: number };
export type Ledger = Record<string, { since: number; days: Day[] }>;

const KEY = "kontinue.agent-ledger";
/** Today, the last 7 days and the last 30, as `opencode stats` counts them. */
export const WINDOWS = [0, 7, 30] as const;

const dayOf = (at: number) => {
  const date = new Date(at);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
};
/** The local day `back` days before now. */
const dayBefore = (now: number, back: number) => {
  const date = new Date(now);
  date.setHours(12, 0, 0, 0);
  date.setDate(date.getDate() - back);
  return dayOf(date.getTime());
};

export function addRun(ledger: Ledger, id: string, tokens: number, now: number): Ledger {
  const today = dayOf(now);
  const oldest = dayBefore(now, 30);
  const entry = ledger[id] ?? { since: now, days: [] };
  const last = entry.days.find((day) => day.day === today) ?? { day: today, messages: 0, tokens: 0 };
  const next = { day: today, messages: last.messages + 1, tokens: last.tokens + Math.max(0, tokens) };
  return { ...ledger, [id]: { ...entry, days: [...entry.days.filter((day) => day.day !== today && day.day >= oldest), next] } };
}

export function spentFrom(ledger: Ledger, id: string, now: number): Spent[] {
  const days = ledger[id]?.days;
  if (!days?.length) return [];
  return WINDOWS.map((window) => {
    const from = dayBefore(now, Math.max(0, window - 1));
    const inside = days.filter((day) => day.day >= from);
    const sum = (key: "messages" | "tokens") => inside.reduce((total, day) => total + day[key], 0);
    return { days: window, messages: sum("messages"), tokens: sum("tokens"), cost: 0 };
  });
}

let ledger: Ledger = (() => {
  try {
    const raw: unknown = JSON.parse(deviceStore.getItem(KEY) ?? "{}");
    if (!raw || typeof raw !== "object") return {};
    return Object.fromEntries(Object.entries(raw as Ledger).filter(([, entry]) => Array.isArray(entry?.days)));
  } catch {
    return {};
  }
})();
const listeners = new Set<() => void>();

/** One finished message to an agent, with the tokens it reported (0 if none). */
export function recordAgentRun(id: string, tokens: number) {
  ledger = addRun(ledger, id, tokens, Date.now());
  try {
    deviceStore.setItem(KEY, JSON.stringify(ledger));
  } catch {
    // Counted until the app closes.
  }
  for (const listener of listeners) listener();
}

export function useAgentLedger(): Ledger {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => ledger,
  );
}
