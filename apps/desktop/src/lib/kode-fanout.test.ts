import { expect, test } from "bun:test";
import { type FanOut, type FanOutChange, foldFanOut } from "./kode-fanout";

// As Rust sends them (src-tauri/src/subagents/mod.rs).
const run = { id: "g-0", modelId: "m", modelName: "M", provider: null, status: "queued" as const, chatId: null, worktree: null, branch: "b", preview: "", reply: "", error: null, files: null, additions: 0, deletions: 0, startedAt: 1, finishedAt: null };
const group: FanOut = { id: "g", parentChatId: "c", prompt: "p", mode: "auto_edits", createdAt: 1, runs: [{ ...run, steps: [] }] };
const step = (id: string, state: "running" | "done") => ({ id, name: "Read", args: {}, description: `Read ${id}`, state });

test("a run's changes keep its steps, and a step is replaced as it ends", () => {
  const changes: FanOutChange[] = [
    { type: "group", group },
    { type: "run", groupId: "g", run: { ...run, status: "running" }, step: step("a", "running") },
    { type: "run", groupId: "g", run: { ...run, status: "running", preview: "Hi" }, step: null },
    { type: "run", groupId: "g", run: { ...run, status: "running" }, step: step("a", "done") },
    { type: "run", groupId: "g", run: { ...run, status: "done", chatId: "x" }, step: step("b", "done") },
    { type: "run", groupId: "other", run, step: step("c", "done") },
  ];
  const [shown] = changes.reduce(foldFanOut, [] as FanOut[]);
  expect(shown.runs[0]).toMatchObject({ status: "done", chatId: "x" });
  expect(shown.runs[0].steps.map((item) => `${item.id} ${item.state}`)).toEqual(["a done", "b done"]);
});
