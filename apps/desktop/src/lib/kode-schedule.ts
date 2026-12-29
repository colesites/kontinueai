// Prompts queued to send later, mostly "send when my limit resets".
//
// Rust keeps the queue and says when a prompt is due (src-tauri/src/schedule.rs);
// it is mirrored to Convex (kode-continuity.ts) for other computers. A thread's own view (PlanView)
// sends its due prompts: the one in a pane, or a hidden one for a thread that
// isn't open (view/kode/BackgroundRuns.tsx).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { deviceStore, onDeviceChange } from "@/lib/device-store";
import { useEffect, useSyncExternalStore } from "react";
import type { StagedAttachment } from "@/components/chat/ChatInput";
import type { KodeAgentMode } from "./kode-tools";

export type ScheduledPrompt = {
  id: string;
  chatId: string;
  chatTitle: string | null;
  text: string;
  modelId: string;
  mode: KodeAgentMode;
  attachments?: StagedAttachment[];
  /** Epoch ms to send at. */
  fireAt: number;
  createdAt: number;
  /** Why it was queued: a limit hit, picked by hand, or a PR event (Auto-fix). */
  reason: "limit" | "manual" | "pr";
};

const STORAGE_KEY = "kode.scheduled-prompts";
/** Send a little after the reset so the provider has rolled over. */
export const RESET_BUFFER_MS = 60_000;

const EMPTY: ScheduledPrompt[] = [];
let items: ScheduledPrompt[] = load();
const listeners = new Set<() => void>();

function load(): ScheduledPrompt[] {
  try {
    const raw = deviceStore.getItem(STORAGE_KEY);
    const parsed = raw ? (JSON.parse(raw) as ScheduledPrompt[]) : [];
    return Array.isArray(parsed) && parsed.length ? parsed : EMPTY;
  } catch {
    return EMPTY;
  }
}

function show(next: ScheduledPrompt[]) {
  items = next.length ? [...next].sort((a, b) => a.fireAt - b.fireAt) : EMPTY;
  for (const listener of listeners) listener();
}

type Change = { op: "add"; prompts: ScheduledPrompt[] } | { op: "move"; id: string; fireAt: number } | { op: "remove"; id: string };

/** Changes on their way: a queue from before them would bring back a prompt that was just sent. */
let pending = 0;
let sending: Promise<unknown> = Promise.resolve();

/** Shown at once, then as Rust has it. */
function commit(next: ScheduledPrompt[], change: Change) {
  show(next);
  pending += 1;
  sending = sending
    .then(() => invoke<ScheduledPrompt[]>("schedule_change", { change }))
    .catch((error) => console.error("Could not save the queue", error))
    .then((queue) => {
      pending -= 1;
      if (queue && pending === 0) show(queue);
    });
}

onDeviceChange(STORAGE_KEY, () => {
  if (pending === 0) show(load());
});

/** Mount once: look at the queue again the moment a prompt is due. */
export function useDuePrompts() {
  useEffect(() => {
    const due = listen("schedule-due", () => show(items));
    return () => void due.then((stop) => stop());
  }, []);
}

export function useScheduledPrompts(): ScheduledPrompt[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => items,
  );
}

export function getScheduledPrompts(): ScheduledPrompt[] {
  return items;
}

/** Watch the queue outside React (kode-continuity.ts mirrors it). */
export function subscribeScheduledPrompts(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Add prompts another computer queued (kept ids, no attachments). */
export function mergeScheduledPrompts(incoming: ScheduledPrompt[]) {
  const known = new Set(items.map((item) => item.id));
  const fresh = incoming.filter((item) => !known.has(item.id));
  if (fresh.length) commit([...items, ...fresh], { op: "add", prompts: fresh });
}

export function schedulePrompt(input: Omit<ScheduledPrompt, "id" | "createdAt">) {
  const id = `sched-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
  const prompt = { ...input, id, createdAt: Date.now() };
  commit([...items, prompt], { op: "add", prompts: [prompt] });
}

export function reschedulePrompt(id: string, fireAt: number) {
  commit(items.map((item) => (item.id === id ? { ...item, fireAt } : item)), { op: "move", id, fireAt });
}

export function removeScheduledPrompt(id: string) {
  if (items.some((item) => item.id === id)) commit(items.filter((item) => item.id !== id), { op: "remove", id });
}

// Last keyboard / pointer activity, for "has the user stepped away?".
let lastActivity = Date.now();
if (typeof window !== "undefined") {
  const mark = () => {
    lastActivity = Date.now();
  };
  for (const type of ["keydown", "pointerdown", "wheel"]) {
    window.addEventListener(type, mark, { passive: true, capture: true });
  }
}

/** Milliseconds since the user last typed, clicked or scrolled. */
export function idleFor(now = Date.now()): number {
  return now - lastActivity;
}
