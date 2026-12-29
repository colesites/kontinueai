// A project's setup command runs in every new worktree, so the agent starts
// with dependencies installed (src-tauri/src/worktrees.rs). The first thread
// there waits for it and shows it as a step.

import type { KodeToolStep } from "./kode-agent";
import { followRun } from "./rust-run";

type SetupEvent = { type: "step"; step: KodeToolStep } | { type: "done"; note: string };

/**
 * Wait for the setup of this folder, if one is running. Reports it as a step
 * and returns what the agent should know: nothing, or how it failed.
 */
export async function finishSetup(root: string | null, onStep: (step: KodeToolStep) => void, signal?: AbortSignal): Promise<string> {
  let note = "";
  if (!root) return note;
  await followRun<SetupEvent>("worktree_finish_setup", (runId) => ({ runId, root }), {
    signal,
    answer: async () => null,
    onEvent: (event) => {
      if (event.type === "step") {
        onStep(event.step);
        return;
      }
      note = event.note;
      return true;
    },
  });
  return note;
}
