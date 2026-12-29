import { expect, test } from "bun:test";
import { fixPrompt } from "./kode-review";

test("asks for one fix or several", () => {
  const finding = { id: "1", file: "a.ts", line: 3, severity: "high" as const, category: "bug" as const, title: "Off by one", body: "Loops too far.", state: "open" as const };
  expect(fixPrompt([finding])).toContain("this problem");
  expect(fixPrompt([finding, { ...finding, id: "2", line: null }])).toContain("2. Off by one (a.ts)");
});
