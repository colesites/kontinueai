import { describe, expect, test } from "bun:test";
import { createDeltaBatcher, createRunSlot } from "./kode-run-state";

describe("createRunSlot", () => {
  test("keeps writes made after the view that started them is gone", () => {
    const slot = createRunSlot<Record<string, string[]>>({});
    // A running turn holds the setter; the component that rendered it unmounts.
    const setFromRun = slot.set;
    let seen = 0;
    const unsubscribe = slot.subscribe(() => {
      seen += 1;
    });
    unsubscribe();
    setFromRun((current) => ({ ...current, chat1: ["user", "assistant"] }));
    setFromRun((current) => ({ ...current, chat1: [...current.chat1, "step"] }));
    // A view mounted later reads the live value.
    expect(slot.get().chat1).toEqual(["user", "assistant", "step"]);
    expect(seen).toBe(0);
  });

  test("notifies subscribers and skips no-op updates", () => {
    const slot = createRunSlot({ a: false });
    let calls = 0;
    slot.subscribe(() => {
      calls += 1;
    });
    slot.set((current) => current);
    slot.set({ a: true });
    expect(calls).toBe(1);
  });
});

describe("createDeltaBatcher", () => {
  test("joins deltas per field and applies them once", async () => {
    const applied: [string, string][] = [];
    const batch = createDeltaBatcher<"content" | "reasoning">((key, text) => applied.push([key, text]), 10);
    batch.push("reasoning", "th");
    batch.push("content", "Hel");
    batch.push("content", "lo");
    batch.push("reasoning", "ink");
    expect(applied).toEqual([]);
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(applied).toEqual([
      ["reasoning", "think"],
      ["content", "Hello"],
    ]);
  });

  test("flush applies right away", () => {
    const applied: string[] = [];
    const batch = createDeltaBatcher<"content">((_, text) => applied.push(text), 1_000);
    batch.push("content", "now");
    batch.flush();
    expect(applied).toEqual(["now"]);
  });
});
