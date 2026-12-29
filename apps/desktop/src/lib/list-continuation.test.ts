import { describe, expect, test } from "bun:test";
import { continueList } from "./list-continuation";

/** `|` is the caret. */
function press(marked: string): string | null {
  const at = marked.indexOf("|");
  const text = marked.replace("|", "");
  const edit = continueList(text, at, at);
  if (!edit) return null;
  const next = text.slice(0, edit.from) + edit.insert + text.slice(edit.to);
  return `${next.slice(0, edit.caret)}|${next.slice(edit.caret)}`;
}

describe("a new line in a list", () => {
  test("brings the next number", () => {
    expect(press("1. one|")).toBe("1. one\n2. |");
    expect(press("intro\n9) nine|")).toBe("intro\n9) nine\n10) |");
    expect(press("  3. deep|")).toBe("  3. deep\n  4. |");
  });
  test("repeats a bullet, and leaves a new box unticked", () => {
    expect(press("- one|")).toBe("- one\n- |");
    expect(press("- [x] done|")).toBe("- [x] done\n- [ ] |");
  });
  test("ends the list on an empty item", () => {
    expect(press("1. one\n2. |")).toBe("1. one\n|");
    expect(press("1. one\n2. |\nafter")).toBe("1. one\n|\nafter");
  });
  test("splits an item and counts on below it", () => {
    expect(press("1. one| more\n2. two\n3. three\n\n7. other")).toBe("1. one\n2. | more\n3. two\n4. three\n\n7. other");
    expect(press("1. a|\n2. b\n   detail\n3. c")).toBe("1. a\n2. |\n3. b\n   detail\n4. c");
  });
  test("is a plain line anywhere else", () => {
    expect(press("hello|")).toBeNull();
    expect(press("1.5 is a number|")).toBeNull();
    expect(press("|1. one")).toBeNull();
    expect(press("2024 was fine|")).toBeNull();
  });
});
