import { describe, expect, test } from "bun:test";
import { addRun, type Ledger, spentFrom } from "./agent-ledger";
import { spentLong, spentShort } from "./agent-spent";

const at = (day: number, hour = 12) => new Date(2026, 11, day, hour).getTime();

describe("agent ledger", () => {
  test("adds up today, a week and a month, and forgets older days", () => {
    let ledger: Ledger = {};
    for (const [day, tokens] of [[1, 9], [18, 100], [23, 20], [24, 3]] as const) ledger = addRun(ledger, "antigravity", tokens, at(day));
    ledger = addRun(ledger, "antigravity", 0, at(24, 23));
    expect(spentFrom(ledger, "antigravity", at(24))).toEqual([
      { days: 0, messages: 2, tokens: 3, cost: 0 },
      { days: 7, messages: 4, tokens: 123, cost: 0 },
      { days: 30, messages: 5, tokens: 132, cost: 0 },
    ]);
    ledger = addRun(ledger, "antigravity", 1, new Date(2027, 1, 20).getTime());
    expect(ledger.antigravity?.days).toHaveLength(1);
    expect(spentFrom(ledger, "gemini", at(24))).toEqual([]);
  });

  test("shows money first, then tokens, then messages", () => {
    const week = (cost: number, tokens: number, messages: number) => [{ days: 7, cost, tokens, messages }];
    expect(spentShort(week(0.558, 9, 9))).toBe("$0.56");
    expect(spentShort(week(0.001, 1_240_000, 9))).toBe("1.2M tokens");
    expect(spentShort(week(0, 0, 1))).toBe("1 message");
    expect(spentShort(week(0, 0, 0))).toBeNull();
    expect(spentLong({ days: 7, cost: 0.558, tokens: 43_800, messages: 12 })).toBe("$0.56, 44K tokens");
    expect(spentLong({ days: 0, cost: 0, tokens: 0, messages: 0 })).toBe("Nothing");
  });
});
