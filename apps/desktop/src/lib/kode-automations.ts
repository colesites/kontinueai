// Automations: prompts that run on a schedule, each time in a new thread of
// their project, or in the thread of the bot they belong to. Kept on this computer, because that is where the agent and
// the files are. A run is queued like any scheduled prompt (kode-schedule.ts).

import { useEffect, useRef, useSyncExternalStore } from "react";
import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { getSettings } from "./app-settings";
import { forgetBot, getBot, useBotThreads } from "./kode-bots";
import { schedulePrompt } from "./kode-schedule";
import type { KodeAgentMode } from "./kode-tools";
import { useKodeWorkspace } from "./kode-workspace";

export type Repeat = "hourly" | "daily" | "weekdays" | "weekly";

export type Automation = {
  id: string;
  name: string;
  prompt: string;
  /** The project's folder path; null runs without files. */
  projectPath: string | null;
  modelId: string | null;
  mode: KodeAgentMode;
  /** The bot whose work this is. It brings its own project, model and mode. */
  botId?: string | null;
  repeat: Repeat;
  /** "HH:MM", local time. Hourly uses the minutes. */
  time: string;
  /** Weekly: 0 = Sunday. */
  day: number;
  enabled: boolean;
  createdAt: number;
  lastRunAt: number | null;
  lastChatId: string | null;
  nextRunAt: number;
};

const KEY = "kontinue.automations";
const CHECK_MS = 20_000;
/** A run missed by more than this (the computer was off) waits for the next one. */
export const LATE_MS = 6 * 3_600_000;

/** The next time after `from` that matches the schedule. */
export function nextRun({ repeat, time, day }: Pick<Automation, "repeat" | "time" | "day">, from: number): number {
  const [hours, minutes] = time.split(":").map(Number);
  const date = new Date(from);
  date.setSeconds(0, 0);
  if (repeat === "hourly") {
    date.setMinutes(minutes);
    if (date.getTime() <= from) date.setHours(date.getHours() + 1);
    return date.getTime();
  }
  date.setHours(hours, minutes);
  const fits = () =>
    date.getTime() > from &&
    (repeat === "daily" || (repeat === "weekly" ? date.getDay() === day : date.getDay() >= 1 && date.getDay() <= 5));
  for (let tries = 0; tries < 9 && !fits(); tries += 1) date.setDate(date.getDate() + 1);
  return date.getTime();
}

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

export function describeSchedule({ repeat, time, day }: Pick<Automation, "repeat" | "time" | "day">): string {
  const [hours, minutes] = time.split(":").map(Number);
  const at = new Date(2000, 0, 1, hours, minutes).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (repeat === "hourly") return minutes === 0 ? "Every hour" : `Every hour at :${String(minutes).padStart(2, "0")}`;
  if (repeat === "daily") return `Every day at ${at}`;
  if (repeat === "weekdays") return `Weekdays at ${at}`;
  return `${DAYS[day]}s at ${at}`;
}

let items: Automation[] = (() => {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "[]") as Automation[];
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
})();
const listeners = new Set<() => void>();
function commit(next: Automation[]) {
  items = next;
  try {
    localStorage.setItem(KEY, JSON.stringify(items));
  } catch {
    // Kept for this session.
  }
  for (const listener of listeners) listener();
}

export function useAutomations(): Automation[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => items,
  );
}

export type AutomationInput = Pick<Automation, "name" | "prompt" | "projectPath" | "modelId" | "mode" | "botId" | "repeat" | "time" | "day">;

export function saveAutomation(input: AutomationInput, id?: string) {
  const nextRunAt = nextRun(input, Date.now());
  if (id) commit(items.map((item) => (item.id === id ? { ...item, ...input, nextRunAt } : item)));
  else {
    commit([
      ...items,
      { ...input, id: crypto.randomUUID(), enabled: true, createdAt: Date.now(), lastRunAt: null, lastChatId: null, nextRunAt },
    ]);
  }
}

export function setAutomationEnabled(id: string, enabled: boolean) {
  commit(items.map((item) => (item.id === id ? { ...item, enabled, nextRunAt: nextRun(item, Date.now()) } : item)));
}

export function removeAutomation(id: string) {
  commit(items.filter((item) => item.id !== id));
}

/** A bot goes, and its schedules with it. */
export function removeBot(id: string) {
  commit(items.filter((item) => item.botId !== id));
  forgetBot(id);
}

/** Runs due automations and returns a way to run one now. */
export function useRunAutomation() {
  const { folders, createKodeChatRecord } = useKodeWorkspace();
  const latest = useRef({ folders, createKodeChatRecord });
  latest.current = { folders, createKodeChatRecord };
  const { assign } = useBotThreads();
  const run = useRef(async (automation: Automation) => {
    const ran = (chatId: string) => {
      commit(items.map((item) => (item.id === automation.id ? { ...item, lastRunAt: Date.now(), lastChatId: chatId } : item)));
      return chatId;
    };
    if (automation.botId && getBot(automation.botId)) return ran(await assign(automation.botId, automation.prompt));
    const folder = latest.current.folders.find((item) => item.path === automation.projectPath);
    const chatId = await latest.current.createKodeChatRecord({ title: automation.name, projectId: folder?.id ?? null });
    schedulePrompt({
      chatId,
      chatTitle: automation.name,
      text: automation.prompt,
      modelId: automation.modelId ?? getSettings().defaultKodeModel ?? KODE_MODEL_ID,
      mode: automation.mode,
      fireAt: Date.now(),
      reason: "manual",
    });
    return ran(chatId);
  });
  return run.current;
}

/** Mounted once (ViewLayout). */
export function useAutomationRunner() {
  const run = useRunAutomation();
  useEffect(() => {
    let busy = false;
    const tick = async () => {
      if (busy) return;
      busy = true;
      try {
        const now = Date.now();
        for (const automation of items.filter((item) => item.enabled && item.nextRunAt <= now)) {
          // Move on first, so a run that fails to start isn't tried every tick.
          commit(items.map((item) => (item.id === automation.id ? { ...item, nextRunAt: nextRun(item, now) } : item)));
          if (now - automation.nextRunAt <= LATE_MS) await run(automation).catch(() => {});
        }
      } finally {
        busy = false;
      }
    };
    void tick();
    const timer = window.setInterval(() => void tick(), CHECK_MS);
    return () => window.clearInterval(timer);
  }, [run]);
}
