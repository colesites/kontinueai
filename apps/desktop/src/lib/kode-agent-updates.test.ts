import { expect, test } from "bun:test";
import { isNewer } from "./kode-agent-updates";

test("compares versions by number, not by text", () => {
  expect(isNewer("2.1.310", "2.1.99")).toBe(true);
  expect(isNewer("2.1.99", "2.1.310")).toBe(false);
  expect(isNewer("1.0", "1.0.0")).toBe(false);
  expect(isNewer("1.0.1", "1.0")).toBe(true);
});
