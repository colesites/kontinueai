import { expect, test } from "bun:test";
import { isSelectAll } from "./text-fields";

const key = (over: Partial<Parameters<typeof isSelectAll>[0]>) => ({ key: "a", metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...over });

test("⌘A selects all on a Mac, Ctrl+A elsewhere", () => {
  expect(isSelectAll(key({ metaKey: true }), true)).toBe(true);
  // Ctrl+A moves to the start of the line on a Mac.
  expect(isSelectAll(key({ ctrlKey: true }), true)).toBe(false);
  expect(isSelectAll(key({ ctrlKey: true, key: "A" }), false)).toBe(true);
});

test("other shortcuts on A are left alone", () => {
  expect(isSelectAll(key({}), true)).toBe(false);
  expect(isSelectAll(key({ metaKey: true, altKey: true, shiftKey: true }), true)).toBe(false);
});
