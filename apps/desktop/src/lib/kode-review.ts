// AI code review: an agent reads what changed, looks around the project to
// check its suspicions, and reports problems by file and line. It never edits.
// Fixing is a separate step you start, in a thread.

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { type FileDiff, parseDiff, splitFiles } from "./diff";
import { runOnce } from "./kode-run-once";

export type ReviewScope = { kind: "uncommitted" } | { kind: "branch" } | { kind: "pr"; number: number; title: string };
export type Severity = "bug" | "risk" | "nit";
export type Finding = {
  id: string;
  file: string;
  /** In the new version of the file; null when it is about the whole file. */
  line: number | null;
  severity: Severity;
  title: string;
  body: string;
  /** The code to use instead, when it is a small change. */
  suggestion?: string;
  state: "open" | "sent" | "dismissed";
};
export type Review = {
  id: string;
  root: string;
  scope: ReviewScope;
  modelId: string;
  /** What it was compared with, for people: "main", "the last commit". */
  against: string;
  startedAt: number;
  finishedAt: number | null;
  state: "running" | "done" | "failed" | "stopped";
  activity: string;
  error: string | null;
  summary: string;
  files: number;
  /** Files too large to read, or past the limit. */
  skipped: string[];
  findings: Finding[];
};

export const SEVERITY: Record<Severity, { label: string; order: number }> = {
  bug: { label: "Bug", order: 0 },
  risk: { label: "Risk", order: 1 },
  nit: { label: "Small", order: 2 },
};

export const scopeLabel = (scope: ReviewScope) =>
  scope.kind === "uncommitted" ? "Uncommitted changes" : scope.kind === "branch" ? "Everything on this branch" : `#${scope.number} ${scope.title}`;

/* ---- Reading the change ------------------------------------------------- */

const BATCH_CHARS = 45_000;
const FILE_CHARS = 60_000;
const MAX_BATCHES = 8;
const AT_ONCE = 2;

/** The diff with the new file's line numbers written in, so findings can name them. */
export function numbered(file: FileDiff): string {
  const { lines, binary } = parseDiff(file.diff);
  if (binary || lines.length === 0) return "";
  const body = lines.map((line) => {
    if (line.kind === "hunk") return `@@ line ${line.start} ${line.text}`.trimEnd();
    if (line.kind === "del") return `      - ${line.text}`;
    return `${String(line.newNo).padStart(5)} ${line.kind === "add" ? "+" : " "} ${line.text}`;
  });
  return `=== ${file.path} (+${file.additions} -${file.deletions})\n${body.join("\n")}`;
}

/** Files grouped into requests small enough to be read closely. */
export function batches(files: FileDiff[]): { groups: { files: string[]; text: string }[]; skipped: string[] } {
  const groups: { files: string[]; text: string }[] = [];
  const skipped: string[] = [];
  for (const file of files) {
    const text = numbered(file);
    if (!text) continue;
    if (text.length > FILE_CHARS) {
      skipped.push(file.path);
      continue;
    }
    const last = groups[groups.length - 1];
    if (last && last.text.length + text.length <= BATCH_CHARS) {
      last.files.push(file.path);
      last.text += `\n\n${text}`;
    } else if (groups.length < MAX_BATCHES) groups.push({ files: [file.path], text });
    else skipped.push(file.path);
  }
  return { groups, skipped };
}

const SYSTEM = `You review a code change the way a careful senior engineer on the team would. Read the diff, then open the surrounding files and the callers to check each suspicion before you report it.

Report only problems this change introduces or makes worse:
- "bug": wrong behavior, a crash, lost data, a security hole, a broken caller.
- "risk": likely to go wrong under real use: a race, a missing error path, slow on real data, an untested important path.
- "nit": small but worth fixing: a misleading name, dead code, a duplicated helper. At most three of these.

Leave out: style a formatter handles, praise, guesses you could not confirm, and anything that was already there. An empty list is a good answer when the change is sound.

The number at the start of a line is its line in the new file. Use it for "line".

Answer with one JSON object and nothing else:
{"summary": "<two or three plain sentences: what the change does and whether it is safe to merge>", "findings": [{"file": "<path as shown>", "line": <number or null>, "severity": "bug" | "risk" | "nit", "title": "<the problem in one short sentence>", "body": "<when it happens, what goes wrong, and how to fix it>", "suggestion": "<replacement code for those lines, only when it is short and exact>"}]}`;

const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

/** The first complete JSON object in a reply that may have words or a code fence around it. */
function findObject(reply: string): Record<string, unknown> | null {
  for (let start = reply.indexOf("{"); start >= 0; start = reply.indexOf("{", start + 1)) {
    let depth = 0;
    let quoted = false;
    for (let i = start; i < reply.length; i += 1) {
      const char = reply[i];
      if (quoted) {
        if (char === "\\") i += 1;
        else if (char === '"') quoted = false;
      } else if (char === '"') quoted = true;
      else if (char === "{") depth += 1;
      else if (char === "}" && --depth === 0) {
        try {
          const value = JSON.parse(reply.slice(start, i + 1)) as Record<string, unknown>;
          if ("findings" in value || "summary" in value) return value;
        } catch {
          // Not the object; look further on.
        }
        break;
      }
    }
  }
  return null;
}

/** What the agent said, checked against the files that changed. Null when it isn't an answer. */
export function parseReview(reply: string, files: FileDiff[]): { summary: string; findings: Omit<Finding, "id" | "state">[] } | null {
  const raw = findObject(reply);
  if (!raw) return null;
  const findings: Omit<Finding, "id" | "state">[] = [];
  for (const item of Array.isArray(raw.findings) ? raw.findings : []) {
    if (!item || typeof item !== "object") continue;
    const entry = item as Record<string, unknown>;
    const title = text(entry.title);
    const named = text(entry.file).replace(/^(?:\.\/|[ab]\/)/, "");
    const file = files.find((candidate) => candidate.path === named) ?? files.find((candidate) => named && (candidate.path.endsWith(`/${named}`) || named.endsWith(`/${candidate.path}`)));
    if (!title || !file) continue;
    const line = Number(entry.line);
    // A line outside the change can't be shown in it; keep the finding on the file.
    const shown = parseDiff(file.diff).lines.some((candidate) => candidate.kind !== "hunk" && candidate.newNo === line);
    findings.push({
      file: file.path,
      line: Number.isInteger(line) && shown ? line : null,
      severity: entry.severity === "bug" || entry.severity === "nit" ? entry.severity : "risk",
      title: title.replace(/\.$/, ""),
      body: text(entry.body),
      ...(text(entry.suggestion) ? { suggestion: String(entry.suggestion).replace(/^```\w*\n|\n```$/g, "") } : {}),
    });
  }
  return { summary: text(raw.summary), findings };
}

/* ---- Store: the latest review of each project ---------------------------- */

const KEY = "kontinue.reviews";
let reviews: Record<string, Review> = (() => {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, Review>;
    // One that was running when the app closed is gone.
    return Object.fromEntries(Object.entries(saved).filter(([, review]) => Array.isArray(review?.findings) && review.state !== "running"));
  } catch {
    return {};
  }
})();
const listeners = new Set<() => void>();
const aborts = new Map<string, AbortController>();

function commit(root: string, review: Review | null) {
  const { [root]: _, ...rest } = reviews;
  reviews = review ? { ...rest, [root]: review } : rest;
  if (review?.state !== "running") {
    try {
      const recent = Object.entries(reviews).filter(([, item]) => item.state !== "running").slice(-20);
      localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(recent)));
    } catch {
      // Kept for this session.
    }
  }
  for (const listener of listeners) listener();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const useReview = (root: string | null): Review | null => useSyncExternalStore(subscribe, () => (root ? (reviews[root] ?? null) : null));
export const getReview = (root: string) => reviews[root] ?? null;
export const stopReview = (root: string) => aborts.get(root)?.abort();
export const clearReview = (root: string) => commit(root, null);

export function setFindingState(root: string, ids: string[], state: Finding["state"]) {
  const review = reviews[root];
  if (review) commit(root, { ...review, findings: review.findings.map((finding) => (ids.includes(finding.id) ? { ...finding, state } : finding)) });
}

async function readDiff(root: string, scope: ReviewScope): Promise<{ diff: string; against: string }> {
  if (scope.kind === "pr") return { diff: await invoke<string>("panel_pr_diff", { root, number: scope.number }), against: `pull request #${scope.number}` };
  const { diff, baseName } = await invoke<{ diff: string; baseName: string }>("panel_git_review_diff", { root, scope: scope.kind });
  return { diff, against: baseName };
}

const message = (error: unknown) => (typeof error === "string" ? error : error instanceof Error ? error.message : "The review didn't finish. Try again.");

/** Reviews in the background; the result lands in the store. Replaces the last one. */
export async function startReview({ root, scope, modelId }: { root: string; scope: ReviewScope; modelId: string }): Promise<Review | null> {
  if (reviews[root]?.state === "running") return null;
  const controller = new AbortController();
  aborts.set(root, controller);
  let review: Review = {
    id: crypto.randomUUID(),
    root,
    scope,
    modelId,
    against: "",
    startedAt: Date.now(),
    finishedAt: null,
    state: "running",
    activity: "Reading the changes",
    error: null,
    summary: "",
    files: 0,
    skipped: [],
    findings: [],
  };
  const update = (patch: Partial<Review>) => {
    // Something else may have changed a finding's state in the meantime.
    review = { ...review, findings: reviews[root]?.id === review.id ? reviews[root].findings : review.findings, ...patch };
    commit(root, review);
  };
  commit(root, review);
  try {
    const { diff, against } = await readDiff(root, scope);
    const files = splitFiles(diff);
    const { groups, skipped } = batches(files);
    update({ against, files: files.length, skipped });
    if (groups.length === 0) {
      update({ state: "done", finishedAt: Date.now(), summary: skipped.length ? "Everything that changed is too large to review." : "There is nothing to review." });
      return review;
    }
    const summaries: string[] = [];
    const queue = groups.map((group, index) => ({ ...group, index }));
    const work = async () => {
      for (let group = queue.shift(); group; group = queue.shift()) {
        const others = files.map((file) => file.path).filter((path) => !group?.files.includes(path));
        const reply = await runOnce({
          modelId,
          root,
          system: SYSTEM,
          prompt: `${scope.kind === "pr" ? `Pull request #${scope.number}: ${scope.title}. The project folder may be on another branch, so trust the diff over the files.\n\n` : ""}${
            others.length ? `Also changed, reviewed separately: ${others.slice(0, 80).join(", ")}\n\n` : ""
          }The change${against ? ` since ${against}` : ""}:\n\n${group.text}`,
          onActivity: (label) => update({ activity: label }),
          signal: controller.signal,
        });
        const parsed = parseReview(reply, files);
        if (!parsed) throw new Error("The agent answered in words instead of a review. Run it again, or pick another model.");
        if (parsed.summary) summaries[group.index] = parsed.summary;
        update({
          findings: [...review.findings, ...parsed.findings.map((finding) => ({ ...finding, id: crypto.randomUUID(), state: "open" as const }))].sort(
            (a, b) => SEVERITY[a.severity].order - SEVERITY[b.severity].order || a.file.localeCompare(b.file) || (a.line ?? 0) - (b.line ?? 0),
          ),
        });
      }
    };
    // One part failing ends the others too, instead of leaving them running unseen.
    await Promise.all(Array.from({ length: Math.min(AT_ONCE, groups.length) }, () => work().catch((error) => {
      queue.length = 0;
      controller.abort(error);
      throw error;
    })));
    update({ state: "done", finishedAt: Date.now(), activity: "", summary: summaries.filter(Boolean).join(" ") });
  } catch (error) {
    // Stop aborts without a reason; a part that failed passes its error along.
    const reason: unknown = controller.signal.aborted ? controller.signal.reason : error;
    const stopped = controller.signal.aborted && reason instanceof DOMException && reason.name === "AbortError";
    update({ state: stopped ? "stopped" : "failed", finishedAt: Date.now(), activity: "", error: stopped ? null : message(reason) });
  } finally {
    aborts.delete(root);
  }
  return review;
}

/** What the coding agent is asked when you press Fix. */
export function fixPrompt(findings: Finding[]): string {
  const list = findings.map((finding, index) => {
    const where = `${finding.file}${finding.line ? `:${finding.line}` : ""}`;
    return `${findings.length > 1 ? `${index + 1}. ` : ""}${finding.title} (${where})\n${finding.body}${finding.suggestion ? `\n\nSuggested:\n\`\`\`\n${finding.suggestion}\n\`\`\`` : ""}`;
  });
  return `A code review found ${findings.length === 1 ? "this problem" : `these ${findings.length} problems`}. Check ${findings.length === 1 ? "it" : "each one"} against the code first. Fix what is real, and tell me which you left alone and why.\n\n${list.join("\n\n")}`;
}

/** The review as a pull request comment. */
export function reviewComment(review: Review): string {
  const open = review.findings.filter((finding) => finding.state !== "dismissed");
  const items = open.map((finding) => `- **${finding.title}** (\`${finding.file}${finding.line ? `:${finding.line}` : ""}\`)${finding.body ? `\n  ${finding.body.replace(/\n+/g, " ")}` : ""}`);
  return [review.summary, items.length ? items.join("\n") : "No problems found."].filter(Boolean).join("\n\n");
}
