// AI code review, as the window shows it. Rust runs it (src-tauri/src/review):
// it collects the change, runs the project's own tools, decides what the agents
// are asked and which findings hold up. This starts the agents it asks for and
// keeps the latest review of each project. A review never edits: fixing is a
// step you start.

import { deviceStore } from "@/lib/device-store";
import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { getSettings } from "./app-settings";
import { runOnce } from "./kode-run-once";
import { followRun } from "./rust-run";

export type ReviewScope =
  | { kind: "uncommitted" | "staged" | "unstaged" }
  | { kind: "branch"; base?: string }
  | { kind: "commit"; sha: string }
  | { kind: "file"; path: string }
  | { kind: "pr"; number: number; title: string };
export type Severity = "critical" | "high" | "medium" | "low";
export type Category = "bug" | "security" | "performance" | "quality" | "suggestion";
export type Finding = {
  id: string;
  file: string;
  /** In the new version of the file; null when it is about the whole file. */
  line: number | null;
  severity: Severity;
  category: Category;
  title: string;
  body: string;
  /** When it goes wrong and what happens then. */
  why?: string;
  /** How to fix it, in words. */
  fix?: string;
  /** A small complete fix: these lines, for those. */
  original?: string;
  replacement?: string;
  /** The project's own tool that reported it ("TypeScript"); none for the reviewer's. */
  tool?: string;
  /** "sent": an agent is fixing it. "fixed": fixed, and checked again. */
  state: "open" | "sent" | "fixed" | "dismissed";
  /** Why it was opened again after a fix. */
  note?: string;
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
  /** Checklists and tools this review used. */
  skills?: string[];
  tools?: string[];
  /** Tools that should have run and couldn't. */
  toolErrors?: string[];
  /** Findings thrown out because the code didn't support them. */
  rejected?: number;
};

export const SEVERITY: Record<Severity, { label: string; order: number }> = {
  critical: { label: "Critical", order: 0 },
  high: { label: "High", order: 1 },
  medium: { label: "Medium", order: 2 },
  low: { label: "Low", order: 3 },
};
export const CATEGORY: Record<Category, string> = { bug: "Bugs", security: "Security", performance: "Performance", quality: "Code quality", suggestion: "Suggestions" };
export const isSerious = (finding: Finding) => finding.severity === "critical" || finding.severity === "high";

export const scopeLabel = (scope: ReviewScope) => {
  switch (scope.kind) {
    case "uncommitted":
      return "Uncommitted changes";
    case "staged":
      return "Staged changes";
    case "unstaged":
      return "Unstaged changes";
    case "branch":
      return "Everything on this branch";
    case "commit":
      return `Commit ${scope.sha.slice(0, 7)}`;
    case "file":
      return scope.path;
    case "pr":
      return `#${scope.number} ${scope.title}`;
  }
};

/* ---- Store: the latest review of each project ---------------------------- */

const KEY = "kontinue.reviews";
let reviews: Record<string, Review> = (() => {
  try {
    const saved = JSON.parse(deviceStore.getItem(KEY) ?? "{}") as Record<string, Review>;
    // One that was running when the app closed is gone.
    // One from before severities had these names can't be shown.
    return Object.fromEntries(Object.entries(saved).filter(([, review]) => Array.isArray(review?.findings) && review.state !== "running" && review.findings.every((finding) => finding.severity in SEVERITY)));
  } catch {
    return {};
  }
})();
const listeners = new Set<() => void>();
const aborts = new Map<string, AbortController>();

function commit(root: string, review: Review) {
  const { [root]: _, ...rest } = reviews;
  reviews = { ...rest, [root]: review };
  if (review.state !== "running") {
    try {
      const recent = Object.entries(reviews).filter(([, item]) => item.state !== "running").slice(-20);
      deviceStore.setItem(KEY, JSON.stringify(Object.fromEntries(recent)));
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

export function setFindingState(root: string, ids: string[], state: Finding["state"]) {
  const review = reviews[root];
  if (review) commit(root, { ...review, findings: review.findings.map((finding) => (ids.includes(finding.id) ? { ...finding, state } : finding)) });
}

const bySeverity = (a: Finding, b: Finding) => SEVERITY[a.severity].order - SEVERITY[b.severity].order || a.file.localeCompare(b.file) || (a.line ?? 0) - (b.line ?? 0);

const place = (finding: { file: string; line: number | null }) => `${finding.file}${finding.line ? `:${finding.line}` : ""}`;

type Check = { fixed: boolean; note: string } | null;
type ReviewEvent =
  | { type: "update"; patch: Partial<Review> & { checks?: Check[] } }
  | { type: "found"; findings: Omit<Finding, "id" | "state">[] }
  | { type: "ask"; callId: number; second: boolean; system: string; prompt: string }
  | { type: "done" }
  | { type: "stopped" }
  | { type: "failed"; message: string };

/** Follow a review in Rust. Resolves with how it ended. */
async function follow(
  command: "review_run" | "review_recheck",
  args: (runId: string) => Record<string, unknown>,
  { root, modelId, controller, onEvent, onActivity }: {
    root: string;
    modelId: string;
    controller: AbortController;
    onEvent: (event: Extract<ReviewEvent, { type: "update" | "found" }>) => void;
    onActivity: (activity: string) => unknown;
  },
): Promise<{ state: "done" | "stopped" | "failed"; error: string | null }> {
  const { signal } = controller;
  let end: { state: "done" | "stopped" | "failed"; error: string | null } = { state: "stopped", error: null };
  try {
    await followRun<ReviewEvent>(command, args, {
      signal,
      answer: ({ second, system, prompt }) => runOnce({ modelId: (second && getSettings().reviewSecondModelId) || modelId, root, system, prompt, onActivity, signal }),
      onEvent: (event) => {
        if (event.type === "update" || event.type === "found") {
          onEvent(event);
          return;
        }
        end = { state: event.type, error: event.type === "failed" ? event.message : null };
        return true;
      },
    });
  } catch (error) {
    end = { state: "failed", error: error instanceof Error ? error.message : "The review didn't finish. Try again." };
  }
  // One part failing ends the others too, instead of leaving them running unseen.
  controller.abort();
  return end;
}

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
  const end = await follow("review_run", (runId) => ({ request: { runId, root, scope, doubleCheck: getSettings().reviewDoubleCheck } }), {
    root,
    modelId,
    controller,
    // An agent that is still ending may report once more.
    onActivity: (activity) => review.state === "running" && update({ activity }),
    onEvent: (event) => {
      if (event.type === "update") update(event.patch);
      else {
        const found = event.findings.map((finding) => ({ ...finding, id: crypto.randomUUID(), state: "open" as const }));
        update({ findings: [...(reviews[root]?.id === review.id ? reviews[root].findings : review.findings), ...found].sort(bySeverity) });
      }
    },
  });
  aborts.delete(root);
  update({ ...end, finishedAt: Date.now(), activity: "" });
  return review;
}

/** Put a finding's small fix in the file. The user has seen it by now. */
export async function applyFix(root: string, finding: Finding) {
  if (finding.original === undefined || finding.replacement === undefined) return;
  await invoke("review_apply", { root, path: finding.file, original: finding.original, replacement: finding.replacement });
  setFindingState(root, [finding.id], "sent");
  void recheckFixes(root);
}

/** Looks again at what an agent fixed, and only at that. */
export async function recheckFixes(root: string): Promise<void> {
  const review = reviews[root];
  if (!review || review.state === "running" || aborts.has(root)) return;
  const sent = review.findings.filter((finding) => finding.state === "sent");
  if (!sent.length) return;
  const controller = new AbortController();
  aborts.set(root, controller);
  const { startedAt } = review;
  const put = (patch: (now: Review) => Partial<Review>) => {
    const now = reviews[root];
    if (now?.id === review.id) commit(root, { ...now, ...patch(now) });
  };
  put(() => ({ state: "running", startedAt: Date.now(), activity: "Checking the fixes" }));
  let checks: Check[] = [];
  // When it fails they stay marked as sent; "Check fixes" tries again.
  await follow("review_recheck", (runId) => ({ runId, findings: sent }), {
    root,
    modelId: review.modelId,
    controller,
    onActivity: (activity) => put(() => ({ activity })),
    onEvent: (event) => {
      if (event.type === "update") checks = event.patch.checks ?? [];
    },
  });
  aborts.delete(root);
  put((now) => ({
    state: "done",
    startedAt,
    activity: "",
    findings: now.findings.map((finding) => {
      const check = checks[sent.findIndex((item) => item.id === finding.id)];
      if (!check || finding.state !== "sent") return finding;
      return check.fixed ? { ...finding, state: "fixed", note: undefined } : { ...finding, state: "open", note: check.note };
    }),
  }));
}

/** What the coding agent is asked when you press Fix. */
export function fixPrompt(findings: Finding[]): string {
  const list = findings.map((finding, index) => {
    const parts = [finding.body, finding.why, finding.fix ? `Suggested: ${finding.fix}` : "", finding.replacement !== undefined ? `\`\`\`\n${finding.replacement}\n\`\`\`` : "", finding.note ? `An earlier fix didn't work: ${finding.note}` : ""];
    return `${findings.length > 1 ? `${index + 1}. ` : ""}${finding.title} (${place(finding)})\n${parts.filter(Boolean).join("\n")}`;
  });
  return `A code review found ${findings.length === 1 ? "this problem" : `these ${findings.length} problems`}. Check ${findings.length === 1 ? "it" : "each one"} against the code first, and look at who else uses that code. Fix what is real with the smallest change that does it, run the tests that cover it, and tell me which you left alone and why.\n\n${list.join("\n\n")}`;
}

/** Starts a question about a finding, for the user to finish. */
export const questionPrompt = (finding: Finding) => `About this review finding: ${finding.title} (${place(finding)})\n${[finding.body, finding.why].filter(Boolean).join(" ")}\n\n`;

/** The review as a pull request comment. */
export function reviewComment(review: Review): string {
  const open = review.findings.filter((finding) => finding.state === "open" || finding.state === "sent");
  const items = open.map((finding) => `- **${SEVERITY[finding.severity].label}: ${finding.title}** (\`${place(finding)}\`)${finding.body ? `\n  ${[finding.body, finding.why].filter(Boolean).join(" ").replace(/\n+/g, " ")}` : ""}`);
  return [review.summary, items.length ? items.join("\n") : "No problems found."].filter(Boolean).join("\n\n");
}
