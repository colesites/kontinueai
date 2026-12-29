import { afterEach, beforeEach, expect, test } from "bun:test";
import { runKodeAgent, setDenialNote } from "./kode-agent";

// Stands in for Rust: Tauri's `invoke` and channels go through this object.
type Internals = { invoke: (command: string, args: Record<string, unknown>) => Promise<unknown>; transformCallback: (callback: (message: unknown) => void) => number };
type Message = Record<string, unknown>;

const scope = globalThis as unknown as { window?: { __TAURI_INTERNALS__?: Internals } };
const before = scope.window;
let calls: { command: string; args: Record<string, unknown> }[] = [];
let send: (event: Message) => void = () => {};
let onCall: (command: string, args: Record<string, unknown>) => void = () => {};

beforeEach(() => {
  calls = [];
  let index = 0;
  let deliver: (message: unknown) => void = () => {};
  send = (event) => deliver({ index: index++, message: event });
  const internals: Internals = {
    transformCallback: (callback) => {
      deliver = callback;
      return 1;
    },
    invoke: async (command, args) => {
      calls.push({ command, args });
      onCall(command, args);
    },
  };
  scope.window = Object.assign(Object.create(before ?? null), { __TAURI_INTERNALS__: internals });
});
afterEach(() => {
  scope.window = before;
  onCall = () => {};
});

const params = {
  modelId: "m",
  history: [],
  userText: "hi",
  mode: "auto" as const,
  projectRoot: "/p",
  onText: () => {},
  onReasoning: () => {},
  onToolStep: () => {},
  requestApproval: async () => false,
  requestOptions: async () => [],
};
const done = { type: "done", result: { content: "ok", usage: { input_tokens: 1, output_tokens: 2, reasoning_tokens: null, total_tokens: null }, tokensConsumed: 3, loadedSkills: [], stopped: false } };

test("passes on what happens and answers what is asked", async () => {
  let shown = "";
  const step = { id: "c1", name: "write_file", args: {}, description: "Write a", state: "pending-approval" };
  onCall = (command) => {
    if (command !== "agent_run") return;
    send({ type: "text", delta: "Hel" });
    send({ type: "text", delta: "lo" });
    setDenialNote("c1", "use b");
    send({ type: "ask", callId: 1, kind: "approval", payload: { step } });
    send({ type: "ask", callId: 2, kind: "state", payload: { take: true } });
    send({ type: "ask", callId: 3, kind: "tool", payload: { name: "remember", args: {} } });
    setTimeout(() => send(done), 5);
  };
  const result = await runKodeAgent({
    ...params,
    onText: (delta) => {
      shown += delta;
    },
    getMode: () => "plan",
    takeSteered: () => ["and this"],
    extraTools: [
      {
        definition: { type: "function", function: { name: "remember", description: "", parameters: {} } },
        describe: () => "Remember",
        run: async () => {
          throw new Error("full");
        },
      },
    ],
  });
  expect(shown).toBe("Hello");
  expect(result).toMatchObject({ content: "ok", tokensConsumed: 3, usage: { totalTokens: 3 } });
  const answers = calls.filter((call) => call.command === "run_answer").map(({ args: { callId, value, error } }) => ({ callId, value, error }));
  expect(answers).toHaveLength(3);
  expect(answers).toContainEqual({ callId: 1, value: { approved: false, note: "use b" }, error: null });
  expect(answers).toContainEqual({ callId: 2, value: { mode: "plan", sent: ["and this"], stopped: false }, error: null });
  expect(answers).toContainEqual({ callId: 3, value: null, error: "full" });
});

test("Stop reaches the run, and a failure is thrown with its message", async () => {
  const controller = new AbortController();
  onCall = (command) => {
    if (command === "agent_run") setTimeout(() => controller.abort(), 1);
    if (command === "run_stop") send({ type: "failed", message: "usage limit" });
  };
  await expect(runKodeAgent({ ...params, signal: controller.signal })).rejects.toThrow("usage limit");
  const [run, stop] = calls;
  expect(stop.args.runId).toBe((run.args.request as Message).runId);
});
