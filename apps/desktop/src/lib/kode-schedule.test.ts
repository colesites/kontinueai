import { afterAll, beforeAll, expect, test } from "bun:test";
import { getScheduledPrompts, removeScheduledPrompt, schedulePrompt } from "./kode-schedule";

let queue: { id: string; fireAt: number }[] = [];
const release: (() => void)[] = [];
// Tauri's invoke() goes through this object; only this file sees the stand-in.
const scope = globalThis as unknown as { window?: Record<string, unknown> };
const before = scope.window;
beforeAll(() => {
  scope.window = { ...before, __TAURI_INTERNALS__: {
    // Answers in order, each when the test lets it.
    invoke: async (_: string, { change }: { change: { op: string; id?: string; prompts?: typeof queue } }) => {
      await new Promise<void>((resolve) => release.push(resolve));
      queue = change.op === "add" ? [...queue, ...(change.prompts ?? [])] : queue.filter((item) => item.id !== change.id);
      return [...queue];
    },
  } };
});
afterAll(() => {
  scope.window = before;
});
const settle = () => new Promise((resolve) => setTimeout(resolve, 2));

test("a prompt that was just sent never comes back from an older answer", async () => {
  const input = { chatId: "c", chatTitle: null, text: "go", modelId: "m", mode: "auto" as const, reason: "manual" as const };
  schedulePrompt({ ...input, fireAt: 2 });
  schedulePrompt({ ...input, fireAt: 1 });
  expect(getScheduledPrompts().map((item) => item.fireAt)).toEqual([1, 2]);
  removeScheduledPrompt(getScheduledPrompts()[0].id);
  for (let i = 0; i < 3; i += 1) {
    await settle();
    expect(getScheduledPrompts().map((item) => item.fireAt)).toEqual([2]);
    release.shift()?.();
  }
  await settle();
  expect(getScheduledPrompts().map((item) => item.fireAt)).toEqual([2]);
  // Leave the queue empty for the other tests.
  removeScheduledPrompt(getScheduledPrompts()[0].id);
  await settle();
  release.shift()?.();
  await settle();
});
