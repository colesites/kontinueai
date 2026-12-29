// Bots: teammates with a name, a job and one thread of their own that stays
// open, so earlier work is what they remember. A bot works when you write to
// it, on a schedule (kode-automations.ts) and when a webhook you gave it fires
// (kode-webhooks.ts). Kept on this computer, like automations.

import { deviceStore } from "@/lib/device-store";
import { useRef, useSyncExternalStore } from "react";
import type { Attention } from "./kode-attention";
import { setChatPrefs } from "./kode-chat-prefs";
import { schedulePrompt } from "./kode-schedule";
import type { KodeAgentMode } from "./kode-tools";
import { useKodeWorkspace } from "./kode-workspace";

export type Bot = {
  id: string;
  name: string;
  /** Which face it wears (components/kode/BotFace.tsx). */
  face: number;
  /** What it is for, in your words. Goes with every message in its thread. */
  job: string;
  /** The project's folder path; null works without files. */
  projectPath: string | null;
  modelId: string;
  mode: KodeAgentMode;
  /** Names of the webhooks it answers. */
  webhooks: string[];
  /** Its thread, once it has one. */
  chatId: string | null;
  createdAt: number;
};
export type BotInput = Omit<Bot, "id" | "chatId" | "createdAt">;

const KEY = "kontinue.bots";
let bots: Bot[] = (() => {
  try {
    const saved = JSON.parse(deviceStore.getItem(KEY) ?? "[]") as Bot[];
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
})();
const listeners = new Set<() => void>();
function commit(next: Bot[]) {
  bots = next;
  try {
    deviceStore.setItem(KEY, JSON.stringify(bots));
  } catch {
    // Kept for this session.
  }
  for (const listener of listeners) listener();
}

export const getBots = () => bots;
export const getBot = (id: string | null | undefined) => bots.find((bot) => bot.id === id);
export const botOfChat = (chatId: string | null | undefined) => (chatId ? bots.find((bot) => bot.chatId === chatId) : undefined);

export function useBots(): Bot[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => bots,
  );
}
export const useBotOfChat = (chatId: string | null | undefined) => {
  const all = useBots();
  return chatId ? all.find((bot) => bot.chatId === chatId) : undefined;
};

const applyPrefs = (bot: Bot) => {
  if (bot.chatId) setChatPrefs(bot.chatId, { modelId: bot.modelId, mode: bot.mode });
};

export function saveBot(input: BotInput, id?: string): Bot {
  const current = getBot(id);
  const bot: Bot = current ? { ...current, ...input } : { ...input, id: crypto.randomUUID(), chatId: null, createdAt: Date.now() };
  commit(current ? bots.map((item) => (item.id === bot.id ? bot : item)) : [...bots, bot]);
  applyPrefs(bot);
  return bot;
}

/** Forgets the bot; its thread stays with your other threads. */
export const forgetBot = (id: string) => commit(bots.filter((bot) => bot.id !== id));

/** The part of a bot's prompt that tells the model who it is. */
export function botPrompt(chatId: string | null | undefined): string {
  const bot = botOfChat(chatId);
  if (!bot) return "";
  return [
    `YOU ARE ${bot.name.toUpperCase()}: a bot the user keeps for standing work. This thread is yours and stays open; what you did in it before is what you remember.`,
    bot.job.trim() ? `Your job: ${bot.job.trim()}` : "",
    "Work also reaches you on a schedule or from a webhook, when nobody is watching. Do it without asking for things you can find out yourself, and open your reply with the result in one plain sentence.",
  ]
    .filter(Boolean)
    .join("\n");
}

export type BotState = { attention: Attention; activity: string; /** Schedules, with the last and next time each runs. */ work: { name: string; lastRunAt: number | null; nextRunAt: number; enabled: boolean }[] };

/** The line under a bot's name: what it is doing, has for you, or does next. */
export function botLine(bot: Pick<Bot, "job">, { attention, activity, work }: BotState, when: (at: number) => string): string {
  if (attention === "needs") return "Needs you";
  if (attention === "working") return activity;
  if (attention === "done") {
    const last = work.filter((item) => item.lastRunAt).sort((a, b) => (b.lastRunAt ?? 0) - (a.lastRunAt ?? 0))[0];
    return last ? `${last.name} is ready` : "Has an answer for you";
  }
  const next = work.filter((item) => item.enabled).sort((a, b) => a.nextRunAt - b.nextRunAt)[0];
  if (next) return `${next.name} ${when(next.nextRunAt)}`;
  return bot.job.trim().split(/(?<=[.!?])\s|\n/)[0] || "Ready for work";
}

/** Opens a bot's thread, or gives it work. */
export function useBotThreads() {
  const { folders, kodeChats, createKodeChatRecord } = useKodeWorkspace();
  const latest = useRef({ folders, kodeChats, createKodeChatRecord });
  latest.current = { folders, kodeChats, createKodeChatRecord };
  const making = useRef<Record<string, Promise<string>>>({});

  /** Its thread; made the first time, and again if you deleted it. */
  const thread = useRef((id: string): Promise<string> => {
    const bot = getBot(id);
    if (!bot) return Promise.reject(new Error("This bot is gone."));
    const { kodeChats: chats, folders: all, createKodeChatRecord: create } = latest.current;
    if (bot.chatId && (chats.length === 0 || chats.some((chat) => chat.id === bot.chatId))) return Promise.resolve(bot.chatId);
    making.current[id] ??= create({ title: bot.name, projectId: all.find((folder) => folder.path === bot.projectPath)?.id ?? null })
      .then((chatId) => {
        commit(bots.map((item) => (item.id === id ? { ...item, chatId } : item)));
        const made = getBot(id);
        if (made) applyPrefs(made);
        return chatId;
      })
      // The list takes a moment to show a new thread.
      .finally(() => window.setTimeout(() => delete making.current[id], 10_000));
    return making.current[id];
  });

  /** Queues work for a bot; it runs in the background once the bot is free. */
  const assign = useRef(async (id: string, text: string): Promise<string> => {
    const chatId = await thread.current(id);
    const bot = getBot(id);
    if (!bot) throw new Error("This bot is gone.");
    schedulePrompt({ chatId, chatTitle: bot.name, text, modelId: bot.modelId, mode: bot.mode, fireAt: Date.now(), reason: "manual" });
    return chatId;
  });
  return { thread: thread.current, assign: assign.current };
}
