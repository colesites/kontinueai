// Reading a unified diff: by file, by line, and side by side.

export type DiffLine =
  | { kind: "hunk"; text: string; start: number }
  | { kind: "add" | "del" | "ctx"; text: string; oldNo: number | null; newNo: number | null };
export type CodeLine = Exclude<DiffLine, { kind: "hunk" }>;

export function parseDiff(diff: string): { lines: DiffLine[]; binary: boolean } {
  const lines: DiffLine[] = [];
  let oldNo = 0;
  let newNo = 0;
  let inHunk = false;
  for (const raw of diff.split("\n")) {
    if (!inHunk && raw.startsWith("Binary files")) return { lines: [], binary: true };
    const hunk = raw.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@(.*)/);
    if (hunk) {
      oldNo = Number(hunk[1]);
      newNo = Number(hunk[2]);
      inHunk = true;
      lines.push({ kind: "hunk", text: hunk[3]?.trim() || "", start: newNo });
      continue;
    }
    if (!inHunk || raw.startsWith("\\")) continue;
    if (raw.startsWith("+")) lines.push({ kind: "add", text: raw.slice(1), oldNo: null, newNo: newNo++ });
    else if (raw.startsWith("-")) lines.push({ kind: "del", text: raw.slice(1), oldNo: oldNo++, newNo: null });
    else if (raw.startsWith(" ")) lines.push({ kind: "ctx", text: raw.slice(1), oldNo: oldNo++, newNo: newNo++ });
  }
  return { lines, binary: false };
}

export type SplitRow = Extract<DiffLine, { kind: "hunk" }> | { kind: "pair"; left: CodeLine | null; right: CodeLine | null };

/** Side by side: removed lines on the left, added on the right, paired up. */
export function toSplitRows(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = [];
  let dels: CodeLine[] = [];
  let adds: CodeLine[] = [];
  const flush = () => {
    for (let i = 0; i < Math.max(dels.length, adds.length); i += 1) rows.push({ kind: "pair", left: dels[i] ?? null, right: adds[i] ?? null });
    dels = [];
    adds = [];
  };
  for (const line of lines) {
    if (line.kind === "del") dels.push(line);
    else if (line.kind === "add") adds.push(line);
    else {
      flush();
      rows.push(line.kind === "hunk" ? line : { kind: "pair", left: line, right: line });
    }
  }
  flush();
  return rows;
}

export type FileDiff = { path: string; diff: string; additions: number; deletions: number };

const unquote = (path: string) => (path.startsWith('"') ? path.slice(1, -1).replace(/\\(["\\])/g, "$1") : path);

/** A `git diff` of many files, one entry per file (its new name; the old one if deleted). */
export function splitFiles(diff: string): FileDiff[] {
  const files: FileDiff[] = [];
  for (const part of diff.split(/^(?=diff --git )/m)) {
    if (!part.startsWith("diff --git ")) continue;
    const head = part.split(/^@@ /m, 1)[0];
    const name = (mark: string) => {
      const line = head.match(new RegExp(`^\\${mark}\\${mark}\\${mark} (.+?)\\t?$`, "m"))?.[1];
      return line && line !== "/dev/null" ? unquote(line).replace(/^[ab]\//, "") : null;
    };
    const path =
      name("+") ??
      name("-") ??
      head.match(/^rename to (.+)$/m)?.[1] ??
      head.match(/^diff --git (?:"?a\/.+?"?) "?b\/(.+?)"?$/m)?.[1];
    if (!path) continue;
    const { lines } = parseDiff(part);
    files.push({
      path: unquote(path),
      diff: part,
      additions: lines.filter((line) => line.kind === "add").length,
      deletions: lines.filter((line) => line.kind === "del").length,
    });
  }
  return files;
}
