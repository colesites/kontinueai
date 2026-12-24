// One question to one agent outside a thread: AI review, Design. It works with
// any model in the picker, reads the project if there is one, and never edits,
// runs commands or asks: anything that would need a person is declined.

import { homeDir } from "@tauri-apps/api/path";
import { runKodeAgent } from "./kode-agent";
import { cliToolStep, getProvider, parseCliModelId, runCliTurn } from "./kode-cli";

export type RunOnce = {
  modelId: string;
  /** Project folder, or null to answer without files. */
  root: string | null;
  prompt: string;
  /** How to answer; kept apart from what the user wrote. */
  system: string;
  onText?: (text: string) => void;
  /** What it is doing now ("Read src/app.ts"). */
  onActivity?: (label: string) => void;
  signal?: AbortSignal;
};

/** The full reply. Throws with a readable message, or "Stopped." when aborted. */
export async function runOnce({ modelId, root, prompt, system, onText, onActivity, signal }: RunOnce): Promise<string> {
  let text = "";
  const add = (delta: string) => {
    text += delta;
    onText?.(text);
  };
  const cli = parseCliModelId(modelId);
  if (cli) {
    const instance = getProvider(cli.instanceId);
    if (!instance) throw new Error("That agent was removed in Settings. Pick another one.");
    const result = await runCliTurn({
      instance,
      root: root ?? (await homeDir()),
      prompt: `${system}\n\nThis is one read-only answer: change no files, run no commands that change anything, ask no questions, and make no plan or checklist.\n\n${prompt}`,
      sessionId: null,
      model: cli.model,
      // Supervised, not Plan: Plan mode answers with a plan. Edits and commands
      // are refused either way, because nobody is there to approve them.
      mode: "supervised",
      signal,
      onEvent: (event) => {
        if (event.type === "text") add(event.delta);
        if (event.type === "toolStart") onActivity?.(cliToolStep(event, undefined).description);
      },
    });
    if (result.stopped || signal?.aborted) throw new Error("Stopped.");
    if (result.error) throw new Error(result.error);
    return result.text || text;
  }
  const result = await runKodeAgent({
    modelId,
    history: [],
    userText: prompt,
    mode: "plan",
    projectRoot: root,
    extraSystemContext: system,
    answerOnly: true,
    onText: add,
    onReasoning: () => {},
    onToolStep: (step) => {
      if (step.state === "running") onActivity?.(step.description || step.name);
    },
    requestApproval: async () => false,
    requestOptions: async () => [],
    signal,
  });
  if (result.stopped || signal?.aborted) throw new Error("Stopped.");
  return result.content || text;
}
