// Automations: prompts that run on a schedule, each time in a new thread of
// their project, or in the thread of the bot they belong to. Rust keeps them,
// works out when each runs and queues it (src-tauri/src/automations.rs).

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { deviceStore, onDeviceChange } from "@/lib/device-store";
import { forgetBot } from "./kode-bots";
import { notifyRunEvent } from "./kode-notify";
import type { KodeAgentMode } from "./kode-tools";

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

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

export function describeSchedule({ repeat, time, day }: Pick<Automation, "repeat" | "time" | "day">): string {
  const [hours, minutes] = time.split(":").map(Number);
  const at = new Date(2000, 0, 1, hours, minutes).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (repeat === "hourly") return minutes === 0 ? "Every hour" : `Every hour at :${String(minutes).padStart(2, "0")}`;
  if (repeat === "daily") return `Every day at ${at}`;
  if (repeat === "weekdays") return `Weekdays at ${at}`;
  return `${DAYS[day]}s at ${at}`;
}

const KEY = "kontinue.automations";

function load(): Automation[] {
  try {
    const saved = JSON.parse(deviceStore.getItem(KEY) ?? "[]") as Automation[];
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
}

let items = load();
const listeners = new Set<() => void>();
onDeviceChange(KEY, () => {
  items = load();
  for (const listener of listeners) listener();
});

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

type Change =
  | { op: "save"; id: string | null; input: AutomationInput }
  | { op: "enable"; id: string; enabled: boolean }
  | { op: "remove"; id: string }
  | { op: "removeBot"; botId: string };

const change = (change: Change) =>
  void invoke("automations_change", { change }).catch((error) => console.error("Could not save the automation", error));

export const saveAutomation = (input: AutomationInput, id?: string) => change({ op: "save", id: id ?? null, input });
export const setAutomationEnabled = (id: string, enabled: boolean) => change({ op: "enable", id, enabled });
export const removeAutomation = (id: string) => change({ op: "remove", id });

/** A bot goes, and its schedules with it. */
export function removeBot(id: string) {
  change({ op: "removeBot", botId: id });
  forgetBot(id);
}

/** Runs it now, whatever its schedule. Answers with the thread it runs in, or null when it couldn't start. */
export const runAutomation = ({ id }: Automation) =>
  invoke<string>("automation_run", { id }).catch((error) => {
    notifyRunEvent({ chatId: null, kind: "failed", detail: String(error) });
    return null;
  });
