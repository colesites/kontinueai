import { expect, test } from "bun:test";
import { MAX_BACKGROUND, nextBackground } from "./kode-background";

const idle = () => false;

test("a due thread starts, and stays while it runs", () => {
  const started = nextBackground({}, { due: ["a"], busy: idle, now: 0 });
  expect(Object.keys(started)).toEqual(["a"]);
  // Its prompt left the queue; the turn hasn't shown as running yet.
  const between = nextBackground(started, { due: [], busy: idle, now: 5_000 });
  expect(Object.keys(between)).toEqual(["a"]);
  const running = nextBackground(between, { due: [], busy: (id) => id === "a", now: 300_000 });
  expect(running).toEqual({ a: 300_000 });
});

test("a finished thread goes away after a moment", () => {
  expect(nextBackground({ a: 0 }, { due: [], busy: idle, now: 31_000 })).toEqual({});
});

test("only a few run at once; the rest wait their turn", () => {
  const due = ["a", "b", "c", "d"];
  const first = nextBackground({}, { due, busy: idle, now: 0 });
  expect(Object.keys(first)).toHaveLength(MAX_BACKGROUND);
  const later = nextBackground(first, { due: ["d"], busy: (id) => id !== "a", now: 40_000 });
  expect(Object.keys(later).sort()).toEqual(["b", "c", "d"]);
});
