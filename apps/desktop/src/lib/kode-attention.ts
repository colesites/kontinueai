// What each thread wants from you, for the sidebar queue, the tabs, the rail
// badge and the status bar: it needs an answer, it is working, or it finished
// while you were looking at something else.

import { useEffect, useRef, useSyncExternalStore } from "react";
import { pendingSlot } from "@/components/view/plan/run-state";
import { type ChatRunStatus, useKodeAgentRuntime } from "./kode-agent-runtime";
import { useSubagentLinks } from "./kode-subagent-links";
import type { KodeChat } from "./kode-workspace";

export type Attention = "needs" | "working" | "done" | null;

let unseen: ReadonlySet<string> = new Set();
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};
function setUnseen(next: ReadonlySet<string>) {
  unseen = next;
  for (const listener of listeners) listener();
}

/** Mark threads that finish out of sight, and clear the mark once they are opened. Mounted once. */
export function useTrackUnseen(onScreen: string[]) {
  const key = onScreen.join(" ");
  const { statusByChat } = useKodeAgentRuntime();
  const before = useRef<Record<string, ChatRunStatus>>({});
  useEffect(() => {
    const open = key ? key.split(" ") : [];
    const next = new Set(unseen);
    for (const [chatId, status] of Object.entries(statusByChat)) {
      const was = before.current[chatId];
      if (status !== "idle") next.delete(chatId);
      else if (was && was !== "idle" && !open.includes(chatId) && chatId !== "draft") next.add(chatId);
    }
    before.current = statusByChat;
    for (const chatId of open) next.delete(chatId);
    if (next.size !== unseen.size || [...next].some((id) => !unseen.has(id))) setUnseen(next);
  }, [statusByChat, key]);
}

export function useAttention(): (chatId: string) => Attention {
  const { statusByChat } = useKodeAgentRuntime();
  const done = useSyncExternalStore(subscribe, () => unseen);
  return (chatId) => {
    const status = statusByChat[chatId];
    if (status === "awaiting") return "needs";
    if (status === "running") return "working";
    return done.has(chatId) ? "done" : null;
  };
}

const RANK: Record<Exclude<Attention, null>, number> = { needs: 0, done: 1, working: 2 };

/** Threads that want attention, most urgent first. */
export function useQueue(chats: KodeChat[]): { chat: KodeChat; attention: Exclude<Attention, null> }[] {
  const attention = useAttention();
  const subagents = useSubagentLinks();
  return chats
    .flatMap((chat) => {
      // A sub-agent's state shows in the thread that started it.
      const state = subagents[chat.id] ? null : attention(chat.id);
      return state ? [{ chat, attention: state }] : [];
    })
    .sort((a, b) => RANK[a.attention] - RANK[b.attention] || b.chat.updatedAt - a.chat.updatedAt);
}

const PATH = /(?:[\w@.()[\]-]+\/){1,}([\w@.()[\]-]+)/g;

function describe(chatId: string): string {
  const reply = [...(pendingSlot.get()[chatId] ?? [])].reverse().find((item) => item.role === "assistant" && !item.notice);
  if (!reply) return "Starting";
  const step = reply.toolSteps?.findLast((item) => item.state === "running");
  if (step) return step.description.replace(PATH, "$1").replace(/`/g, "");
  return reply.content.trim() ? "Writing the reply" : "Thinking";
}

/** What a running thread is doing right now ("Edited route.ts"). Re-renders only when that changes. */
export function useActivity(chatId: string): string {
  return useSyncExternalStore(pendingSlot.subscribe, () => describe(chatId));
}

/** When the running turn started (epoch ms). */
export function runStartedAt(chatId: string): number | null {
  const first = pendingSlot.get()[chatId]?.find((item) => item.role === "user" && item.createdAt);
  return first?.createdAt ?? null;
}

const TICK_MS = 1000;
let now = Date.now();
const tickers = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | null = null;

/** One shared clock, so ten running threads don't mean ten timers. */
export function useClock(active = true): number {
  return useSyncExternalStore(
    (listener) => {
      if (!active) return () => {};
      tickers.add(listener);
      timer ??= setInterval(() => {
        now = Date.now();
        for (const tick of tickers) tick();
      }, TICK_MS);
      return () => {
        tickers.delete(listener);
        if (tickers.size === 0 && timer) {
          clearInterval(timer);
          timer = null;
        }
      };
    },
    () => now,
  );
}

/** "8s", "2m 16s", "1h 04m". */
export function formatElapsed(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ${String(seconds % 60).padStart(2, "0")}s`;
  return `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, "0")}m`;
}
