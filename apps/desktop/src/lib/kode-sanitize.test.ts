import { describe, expect, test } from "bun:test";
import { stripLeftoverToolMarkup } from "./kode-sanitize";

describe("stripLeftoverToolMarkup", () => {
  test("removes markup lines from old saved replies and keeps the prose", () => {
    const saved = "Implementing all five.\n\n<｜DSML｜function_calls>\n\n</｜DSML｜function_calls>\n\nDone with step one.";
    expect(stripLeftoverToolMarkup(saved)).toBe("Implementing all five.\n\nDone with step one.");
    expect(stripLeftoverToolMarkup("< | DSML |  calls>")).toBe("");
  });

  test("leaves normal text alone", () => {
    const text = "Use `a < b` here.\n\n\n\nKeep spacing.";
    expect(stripLeftoverToolMarkup(text)).toBe(text);
  });
});
