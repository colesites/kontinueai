import { afterAll, beforeEach, expect, test } from "bun:test";
import { getEnvironment, saveEnvironment } from "./kode-environments";
import { finishSetup, prepareWorktree } from "./kode-worktree-setup";

let tasks: { id: string; status: string; root: string; command: string; env: Record<string, string> }[] = [];
let ends = "exited";
// Tauri's invoke() goes through this object; only this file sees the stand-in.
const scope = globalThis as unknown as { window?: Record<string, unknown> };
const before = scope.window;
scope.window = { ...before, __TAURI_INTERNALS__: {
  invoke: async (name: string, args: Record<string, unknown>) => {
    if (name === "kode_bg_start") {
      const task = { id: `t${tasks.length}`, status: "running", root: args.root as string, command: args.command as string, env: args.env as Record<string, string> };
      tasks.push(task);
      return { ...task };
    }
    if (name === "kode_bg_list") return tasks.map((task) => ({ ...task, status: (task.status = ends) }));
    if (name === "kode_bg_output") return "added 12 packages";
    return null;
  },
} };
afterAll(() => {
  scope.window = before;
});

beforeEach(() => {
  tasks = [];
  ends = "exited";
});

test("a new worktree gets the variables and runs setup once", async () => {
  saveEnvironment("/app", { name: "App", variables: [{ name: "PORT", value: "4000" }], setup: "bun install" });
  prepareWorktree("/app", "/trees/one");
  prepareWorktree("/app", "/trees/one");
  expect(getEnvironment("/trees/one").variables).toEqual([{ name: "PORT", value: "4000" }]);
  expect(getEnvironment("/trees/one").name).toBeUndefined();

  const states: string[] = [];
  expect(await finishSetup("/trees/one", (step) => states.push(step.state))).toBe("");
  expect(states).toEqual(["running", "done"]);
  expect(tasks).toHaveLength(1);
  expect(tasks[0]).toMatchObject({ root: "/trees/one", command: "bun install", env: { PORT: "4000", KONTINUE_PROJECT: "/app" } });
  expect(await finishSetup("/trees/one", () => states.push("again"))).toBe("");
  expect(states).toHaveLength(2);
});

test("a failed setup is told to the agent", async () => {
  ends = "failed";
  saveEnvironment("/web", { variables: [], setup: "make deps" });
  prepareWorktree("/web", "/trees/two");
  const states: string[] = [];
  const note = await finishSetup("/trees/two", (step) => states.push(step.state));
  expect(states).toEqual(["running", "error"]);
  expect(note).toContain("$ make deps\nadded 12 packages");
});

test("no setup command, nothing to wait for", async () => {
  prepareWorktree("/plain", "/trees/three");
  expect(await finishSetup("/trees/three", () => expect.unreachable())).toBe("");
  expect(tasks).toHaveLength(0);
});
