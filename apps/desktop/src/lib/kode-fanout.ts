// Sub-agents as the window shows them. They run in Rust
// (src-tauri/src/subagents), started by Kode's own agent or, over Kontinue's
// MCP server, by another one; this follows their progress.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import type { KodeToolStep } from "./kode-agent";
import type { KodeAgentMode } from "./kode-tools";

export type FanOutRunStatus = "queued" | "starting" | "running" | "done" | "error" | "stopped";

export type FanOutRun = {
  id: string;
  modelId: string;
  modelName: string;
  /** Logo key for the model's provider (ModelSelectorLogo). */
  provider: string | null;
  status: FanOutRunStatus;
  chatId: string | null;
  worktree: string | null;
  branch: string;
  /** Last bit of the reply, for status. */
  preview: string;
  /** End of the final reply, for the calling agent to compare. */
  reply: string;
  /** What it's doing: its tool steps, shown when its row is expanded. */
  steps: KodeToolStep[];
  error: string | null;
  files: number | null;
  additions: number;
  deletions: number;
  startedAt: number;
  finishedAt: number | null;
};

export type FanOut = {
  id: string;
  /** The chat whose agent started these sub-agents. */
  parentChatId: string | null;
  prompt: string;
  mode: KodeAgentMode;
  createdAt: number;
  runs: FanOutRun[];
};

export type FanOutChange =
  | { type: "group"; group: FanOut }
  | { type: "run"; groupId: string; run: Omit<FanOutRun, "steps">; step: KodeToolStep | null };

/** Steps kept per run, like in Rust. */
const MAX_RUN_STEPS = 60;

function withStep(steps: KodeToolStep[], step: KodeToolStep | null): KodeToolStep[] {
  if (!step) return steps;
  if (steps.some((known) => known.id === step.id)) return steps.map((known) => (known.id === step.id ? step : known));
  return [...steps, step].slice(-MAX_RUN_STEPS);
}

export function foldFanOut(groups: FanOut[], change: FanOutChange): FanOut[] {
  if (change.type === "group") return [change.group, ...groups.filter((group) => group.id !== change.group.id)];
  const { groupId, run, step } = change;
  return groups.map((group) =>
    group.id !== groupId
      ? group
      : { ...group, runs: group.runs.map((known) => (known.id === run.id ? { ...run, steps: withStep(known.steps, step) } : known)) },
  );
}

let fanOuts: FanOut[] = [];
const listeners = new Set<() => void>();
let following = false;

function follow() {
  if (following) return;
  following = true;
  // Changes that arrive before the first answer are already part of it.
  let early: FanOutChange[] | null = [];
  const show = (next: FanOut[]) => {
    fanOuts = next;
    for (const listener of listeners) listener();
  };
  void listen<FanOutChange>("subagents-changed", ({ payload }) => (early ? early.push(payload) : show(foldFanOut(fanOuts, payload))))
    .then(() => invoke<FanOut[]>("subagents_state"))
    .then((groups) => show((early ?? []).reduce(foldFanOut, groups)))
    .catch((error) => console.error("Could not follow sub-agents", error))
    .finally(() => {
      early = null;
    });
}

/** Every sub-agent group started this session, newest first. */
export function useFanOuts(): FanOut[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      follow();
      return () => listeners.delete(listener);
    },
    () => fanOuts,
    () => fanOuts,
  );
}

export function stopFanOutRun(runId: string) {
  void invoke("subagents_stop", { runId }).catch(() => {});
}

// Models that can run as sub-agents, published by the chat view (plan rules
// and the user's providers decide the list) for agents that ask over MCP.
export type SubagentModel = { id: string; name: string; provider?: string };
let publishedModels: SubagentModel[] = [];
const modelListeners = new Set<() => void>();

export function publishSubagentModels(models: SubagentModel[]) {
  const same =
    models.length === publishedModels.length &&
    models.every((m, i) => m.id === publishedModels[i]?.id && m.name === publishedModels[i]?.name);
  if (same) return;
  publishedModels = models;
  for (const listener of modelListeners) listener();
}

export function useSubagentModels(): SubagentModel[] {
  return useSyncExternalStore(
    (listener) => {
      modelListeners.add(listener);
      return () => modelListeners.delete(listener);
    },
    () => publishedModels,
    () => publishedModels,
  );
}
