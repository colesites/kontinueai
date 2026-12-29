// Plugin hooks at the start and end of a turn. Rust picks, runs and reads them
// (src-tauri/src/plugin_hooks.rs), and runs the ones around each tool itself.

import { invoke } from "@tauri-apps/api/core";

export type HookOutcome = { blocked: string | null; context: string[] };

export const runHooks = (event: "SessionStart" | "UserPromptSubmit" | "Stop", cwd: string, sessionId: string, prompt?: string) =>
  invoke<HookOutcome>("plugin_hooks_run", { event, cwd, sessionId, prompt }).catch((error): HookOutcome => {
    console.error("Could not run plugin hooks", error);
    return { blocked: null, context: [] };
  });
