// Pull requests in the workspace panel: GitHub CLI data (src-tauri/src/panel.rs),
// a merge-readiness score for sorting, and which Kode chat opened each PR
// (src-tauri/src/prs/links.rs).

import { deviceStore, onDeviceChange } from "@/lib/device-store";
import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

type Check =
  | { __typename: "CheckRun"; name?: string; status?: string; conclusion?: string }
  | { __typename: "StatusContext"; context?: string; state?: string };

export type PullRequest = {
  number: number;
  title: string;
  url: string;
  state: "OPEN" | "CLOSED" | "MERGED";
  isDraft: boolean;
  author?: { login?: string } | null;
  headRefName: string;
  baseRefName: string;
  updatedAt: string;
  reviewDecision: "" | "APPROVED" | "CHANGES_REQUESTED" | "REVIEW_REQUIRED" | null;
  mergeable: "MERGEABLE" | "CONFLICTING" | "UNKNOWN";
  mergeStateStatus: string;
  statusCheckRollup?: Check[] | null;
  additions: number;
  deletions: number;
  latestReviews?: { author?: { login?: string } | null; state?: string }[] | null;
  reviewRequests?: { login?: string; name?: string }[] | null;
  labels?: Label[] | null;
};

export type Label = { name: string; color?: string };

export type Issue = {
  number: number;
  title: string;
  url: string;
  state: "OPEN" | "CLOSED";
  author?: { login?: string } | null;
  assignees?: { login: string }[] | null;
  labels?: Label[] | null;
  updatedAt: string;
  comments?: unknown[] | null;
  body?: string;
};

export type ChecksSummary = { passed: number; failed: number; pending: number; total: number };

export function summarizeChecks(checks: Check[] | null | undefined): ChecksSummary {
  const summary = { passed: 0, failed: 0, pending: 0, total: 0 };
  for (const check of checks ?? []) {
    summary.total++;
    if (check.__typename === "CheckRun") {
      if (check.status !== "COMPLETED") summary.pending++;
      else if (["SUCCESS", "NEUTRAL", "SKIPPED"].includes(check.conclusion ?? "")) summary.passed++;
      else summary.failed++;
    } else {
      const state = check.state ?? "";
      if (state === "SUCCESS") summary.passed++;
      else if (state === "PENDING" || state === "EXPECTED") summary.pending++;
      else summary.failed++;
    }
  }
  return summary;
}

export type Readiness = {
  /** Lower sorts first. */
  rank: number;
  label: string;
  tone: "good" | "wait" | "bad" | "muted";
};

/** How close a PR is to mergeable, for sorting and the status badge. */
export function prReadiness(pr: PullRequest): Readiness {
  if (pr.state === "MERGED") return { rank: 8, label: "Merged", tone: "muted" };
  if (pr.state === "CLOSED") return { rank: 9, label: "Closed", tone: "muted" };
  if (pr.isDraft) return { rank: 7, label: "Draft", tone: "muted" };
  const checks = summarizeChecks(pr.statusCheckRollup);
  if (pr.mergeable === "CONFLICTING") return { rank: 6, label: "Conflicts", tone: "bad" };
  if (checks.failed > 0) return { rank: 5, label: "Checks failing", tone: "bad" };
  if (pr.reviewDecision === "CHANGES_REQUESTED") return { rank: 4, label: "Changes requested", tone: "bad" };
  if (checks.pending > 0) return { rank: 2, label: "Checks running", tone: "wait" };
  if (pr.reviewDecision === "REVIEW_REQUIRED") return { rank: 3, label: "Needs review", tone: "wait" };
  if (pr.mergeStateStatus === "BLOCKED") return { rank: 3, label: "Blocked", tone: "wait" };
  return { rank: 0, label: "Ready to merge", tone: "good" };
}

export function sortByReadiness(prs: PullRequest[]): PullRequest[] {
  return [...prs].sort(
    (a, b) => prReadiness(a).rank - prReadiness(b).rank || Date.parse(b.updatedAt) - Date.parse(a.updatedAt),
  );
}

export const listPullRequests = (root: string, state: "open" | "all") =>
  invoke<PullRequest[]>("panel_pr_list", { root, state });

export const listIssues = (root: string, state: "open" | "all") => invoke<Issue[]>("panel_issue_list", { root, state });

export const createIssue = (root: string, title: string, body: string) => invoke<string>("panel_issue_create", { root, title, body });

/** Who has reviewed and who was asked to, once each. */
export function reviewersOf(pr: PullRequest): { login: string; state: "APPROVED" | "CHANGES_REQUESTED" | "COMMENTED" | "REQUESTED" }[] {
  const seen = new Map<string, "APPROVED" | "CHANGES_REQUESTED" | "COMMENTED" | "REQUESTED">();
  for (const review of pr.latestReviews ?? []) {
    const login = review.author?.login;
    if (login) seen.set(login, review.state === "APPROVED" || review.state === "CHANGES_REQUESTED" ? review.state : "COMMENTED");
  }
  for (const request of pr.reviewRequests ?? []) {
    const login = request.login || request.name;
    if (login) seen.set(login, "REQUESTED");
  }
  return [...seen].map(([login, state]) => ({ login, state }));
}

export const mergePullRequest = (root: string, number: number, method: "squash" | "merge" | "rebase") =>
  invoke<void>("panel_pr_merge", { root, number, method });

export type PrComment = {
  id: string;
  kind: "comment" | "review" | "inline";
  author: string;
  body: string;
  path: string | null;
  line: number | null;
  createdAt: string;
  url: string | null;
};

/** Conversation, review and inline comments (GitHub; empty on other hosts). */
export const listPrComments = (root: string, number: number) =>
  invoke<PrComment[]>("panel_pr_comments", { root, number });

export type MergedCleanup = { done: string[]; kept: string[] };

/** Back to the base branch after a merge; never discards uncommitted or unpushed work. */
export const cleanupMergedPr = (root: string, branch: string, base: string) =>
  invoke<MergedCleanup>("panel_pr_cleanup_merged", { root, branch, base });

/** Names of the checks that finished and failed. */
export function failingCheckNames(checks: Check[] | null | undefined): string[] {
  const names: string[] = [];
  for (const check of checks ?? []) {
    if (check.__typename === "CheckRun") {
      if (check.status === "COMPLETED" && !["SUCCESS", "NEUTRAL", "SKIPPED"].includes(check.conclusion ?? "")) {
        names.push(check.name || "check");
      }
    } else if (!["SUCCESS", "PENDING", "EXPECTED"].includes(check.state ?? "")) {
      names.push(check.context || "status");
    }
  }
  return [...new Set(names)].sort();
}

export const reviewPullRequest = (
  root: string,
  number: number,
  action: "approve" | "request_changes" | "comment",
  body?: string,
) => invoke<void>("panel_pr_review", { root, number, action, body: body ?? null });

// ---------------------------------------------------------------------------
// Which chat opened which PR
// ---------------------------------------------------------------------------

export type PrThread = { chatId: string; chatTitle: string };

const LINKS_KEY = "kode.pr-threads";

function loadLinks(): Record<string, PrThread> {
  try {
    return JSON.parse(deviceStore.getItem(LINKS_KEY) ?? "{}") as Record<string, PrThread>;
  } catch {
    return {};
  }
}

let links = loadLinks();
const listeners = new Set<() => void>();
onDeviceChange(LINKS_KEY, () => {
  links = loadLinks();
  for (const listener of listeners) listener();
});

type TurnStep = { args?: unknown; result?: string; description?: string };

/** Link the PRs a turn opened or pushed to, whichever agent ran it (src-tauri/src/prs/links.rs). */
export function linkTurnPrs(chatId: string, chatTitle: string, root: string | null, steps: TurnStep[], reply = "") {
  if (!root || steps.length === 0) return;
  const turn = steps.map(({ args, result, description }) => ({ args: args && typeof args === "object" ? args : {}, result, description }));
  void invoke("pr_link_turn", { link: { chatId, chatTitle }, root, steps: turn, reply }).catch(() => {
    // No git remote, no GitHub CLI or not signed in: nothing to link.
  });
}

/** "Not this chat's PR": forget the link (the PR bar's ×). */
export const unlinkPr = (url: string) => void invoke("pr_unlink", { url }).catch((error) => console.error("Could not unlink", error));

export function usePrThreads(): Record<string, PrThread> {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => links,
  );
}

export const prThreadFor = (threads: Record<string, PrThread>, url: string) =>
  threads[url.toLowerCase()] ?? null;
