import { expect, test } from "bun:test";
import { parseDiff, splitFiles, toSplitRows } from "./diff";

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

test("lines up both sides", () => {
  const { lines } = parseDiff(splitFiles(DIFF)[0].diff);
  expect(lines[0]).toEqual({ kind: "hunk", text: "export function pay() {", start: 10 });
  expect(toSplitRows(lines).filter((row) => row.kind === "pair")).toHaveLength(4);
});
