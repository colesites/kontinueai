import { expect, test } from "bun:test";
import { parseDiff, splitFiles, toSplitRows } from "./diff";
import { batches, fixPrompt, numbered, parseReview } from "./kode-review";

const DIFF = `diff --git a/src/a.ts b/src/a.ts
index 1..2 100644
--- a/src/a.ts
+++ b/src/a.ts
@@ -10,3 +10,4 @@ export function pay() {
 const a = 1;
-const b = 2;
+const b = 3;
+const c = 4;
 return a;
diff --git a/old name.ts b/new name.ts
similarity index 100%
rename from old name.ts
rename to new name.ts
diff --git a/gone.ts b/gone.ts
deleted file mode 100644
--- a/gone.ts
+++ /dev/null
@@ -1 +0,0 @@
-diff --git is just text here
diff --git a/logo.png b/logo.png
Binary files a/logo.png and b/logo.png differ
`;

test("splits a diff into files with their counts", () => {
  expect(splitFiles(DIFF).map(({ path, additions, deletions }) => [path, additions, deletions])).toEqual([
    ["src/a.ts", 2, 1],
    ["new name.ts", 0, 0],
    ["gone.ts", 0, 1],
    ["logo.png", 0, 0],
  ]);
});

test("numbers lines the way the new file has them", () => {
  const [file] = splitFiles(DIFF);
  expect(numbered(file).split("\n").slice(1)).toEqual([
    "@@ line 10 export function pay() {",
    "   10   const a = 1;",
    "      - const b = 2;",
    "   11 + const b = 3;",
    "   12 + const c = 4;",
    "   13   return a;",
  ]);
  expect(toSplitRows(parseDiff(file.diff).lines).filter((row) => row.kind === "pair")).toHaveLength(4);
});

test("only sends files with text, and says what it left out", () => {
  const files = splitFiles(DIFF);
  expect(batches(files)).toMatchObject({ groups: [{ files: ["src/a.ts", "gone.ts"] }], skipped: [] });
  const huge = { path: "big.ts", additions: 1, deletions: 0, diff: `diff --git a/big.ts b/big.ts\n--- a/big.ts\n+++ b/big.ts\n@@ -0,0 +1 @@\n+${"x".repeat(70_000)}` };
  expect(batches([huge])).toEqual({ groups: [], skipped: ["big.ts"] });
});

test("reads a review with words and a fence around it, and checks its lines", () => {
  const files = splitFiles(DIFF);
  const reply = `Here you go {not json}:\n\`\`\`json\n${JSON.stringify({
    summary: "Changes b.",
    findings: [
      { file: "./src/a.ts", line: 11, severity: "bug", title: "b is wrong {really}.", body: "It was 2." },
      { file: "a.ts", line: 400, severity: "huge", title: "c is unused", body: "" },
      { file: "elsewhere.ts", line: 1, severity: "bug", title: "Not in the change", body: "" },
    ],
  })}\n\`\`\``;
  expect(parseReview(reply, files)).toEqual({
    summary: "Changes b.",
    findings: [
      { file: "src/a.ts", line: 11, severity: "bug", title: "b is wrong {really}", body: "It was 2." },
      { file: "src/a.ts", line: null, severity: "risk", title: "c is unused", body: "" },
    ],
  });
  expect(parseReview("Looks good to me!", files)).toBeNull();
});

test("asks for one fix or several", () => {
  const finding = { id: "1", file: "a.ts", line: 3, severity: "bug" as const, title: "Off by one", body: "Loops too far.", state: "open" as const };
  expect(fixPrompt([finding])).toContain("this problem");
  expect(fixPrompt([finding, { ...finding, id: "2", line: null }])).toContain("2. Off by one (a.ts)");
});
