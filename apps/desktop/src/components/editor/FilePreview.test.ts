import { expect, test } from "bun:test";
import { resolvePath } from "./FilePreview";

test("links in a Markdown file point at files of the project", () => {
  expect(resolvePath("docs/guide.md", "./flow.png")).toBe("docs/flow.png");
  expect(resolvePath("docs/guide.md", "../src/lib/a%20b.ts#L3")).toBe("src/lib/a b.ts");
  expect(resolvePath("docs/guide.md", "/README.md")).toBe("README.md");
  expect(resolvePath("README.md", "../secret")).toBeNull();
});
