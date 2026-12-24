// A project's setup command runs in every new worktree, so the agent starts
// with dependencies installed. The first thread there waits for it and shows
// it as a step.

import { invoke } from "@tauri-apps/api/core";
import type { KodeToolStep } from "./kode-agent";
import { envVarsFor, getEnvironment, hasEnvironment, saveEnvironment } from "./kode-environments";

type Task = { id: string; status: string; exitCode: number | null };
type Outcome = { ok: boolean; output: string };
type Setup = { command: string; result: Promise<Outcome>; stop: () => void };

const LIMIT_MS = 15 * 60_000;
const POLL_MS = 600;
const waiting = new Map<string, Setup>();

function run(root: string, command: string, project: string): Setup {
  let stopped = false;
  let taskId: string | null = null;
  const stop = () => {
    stopped = true;
    if (taskId) void invoke("kode_bg_stop", { id: taskId }).catch(() => {});
  };
  const result = (async (): Promise<Outcome> => {
    try {
      const task = await invoke<Task>("kode_bg_start", { root, command, name: "Worktree setup", chatId: null, env: { ...envVarsFor(root), KONTINUE_PROJECT: project } });
      taskId = task.id;
      if (stopped) stop();
      const until = Date.now() + LIMIT_MS;
      let now: Task | undefined = task;
      while (now?.status === "running" && Date.now() < until && !stopped) {
        await new Promise((resolve) => setTimeout(resolve, POLL_MS));
        now = (await invoke<Task[]>("kode_bg_list", { chatId: null })).find((item) => item.id === task.id);
      }
      const output = await invoke<string>("kode_bg_output", { id: task.id, maxChars: 4_000 }).catch(() => "");
      if (now?.status === "running") {
        stop();
        return { ok: false, output: `${output}\nStopped after 15 minutes.`.trim() };
      }
      return { ok: now?.status === "exited", output };
    } catch (error) {
      return { ok: false, output: String(error) };
    }
  })();
  return { command, result, stop };
}

/** A new worktree gets the project's variables and scripts, and starts its setup. */
export function prepareWorktree(project: string, worktree: string) {
  if (worktree === project || hasEnvironment(worktree) || !hasEnvironment(project)) return;
  const environment = getEnvironment(project);
  saveEnvironment(worktree, { ...environment, name: undefined });
  const command = environment.setup?.trim();
  if (command) waiting.set(worktree, run(worktree, command, project));
}

/**
 * Wait for the setup of this folder, if one is running. Reports it as a step
 * and returns what the agent should know: nothing, or how it failed.
 */
export async function finishSetup(root: string | null, onStep: (step: KodeToolStep) => void, signal?: AbortSignal): Promise<string> {
  const setup = root ? waiting.get(root) : undefined;
  if (!root || !setup) return "";
  waiting.delete(root);
  const step: KodeToolStep = { id: `setup-${Date.now()}`, name: "run_command", args: { command: setup.command }, description: setup.command, state: "running" };
  onStep(step);
  signal?.addEventListener("abort", setup.stop, { once: true });
  const { ok, output } = await setup.result;
  signal?.removeEventListener("abort", setup.stop);
  onStep({ ...step, state: ok ? "done" : "error", result: output || (ok ? "Done" : "Failed") });
  return ok ? "" : `[This is a new worktree and its setup command failed. Fix that first if you need it.\n$ ${setup.command}\n${output.slice(-1_500)}]\n\n`;
}
