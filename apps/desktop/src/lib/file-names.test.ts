import { expect, test } from "bun:test";
import { freeName } from "./file-names";

test("names copies without overwriting", () => {
  expect(freeName("a.ts", [])).toBe("a.ts");
  expect(freeName("a.ts", ["A.ts"])).toBe("a copy.ts");
  expect(freeName("a copy.ts", ["a.ts", "a copy.ts"])).toBe("a copy 2.ts");
  expect(freeName(".env", [".env"])).toBe(".env copy");
});
