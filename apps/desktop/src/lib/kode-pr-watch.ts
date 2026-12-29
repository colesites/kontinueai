// Watching the PRs a Kode chat opened (links come from kode-prs.ts).
//
// Rust checks them in the background, notices merges and, with Auto-fix on for
// that PR, sends new failures, conflicts and review comments back into the
// chat (src-tauri/src/prs/watch.rs). This shows what it knows.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useSyncExternalStore } from "react";
import { deviceStore, onDeviceChange } from "@/lib/device-store";
import { type ChecksSummary, type PullRequest, usePrThreads } from "./kode-prs";

export type PrWatch = {
  /** Lower-cased PR URL (same key as the chat links). */
  url: string;
  chatId: string;
  autoFix: boolean;
  number?: number;
  title?: string;
  state?: PullRequest["state"];
  head?: string;
  base?: string;
  checks?: ChecksSummary;
  conflicting?: boolean;
  isDraft?: boolean;
  reviewDecision?: PullRequest["reviewDecision"];
  /** GitHub's own verdict ("CLEAN", "BLOCKED", "BEHIND", …). */
  mergeStateStatus?: string;
  mergedAt?: number;
  /** Merge banner answered (cleaned up or dismissed). */
  mergeHandled?: boolean;
  lastCheckedAt?: number;
  lastError?: string;
};

type Store = {
  watches: Record<string, PrWatch>;
  /** Model each chat last used, so relayed prompts run on the same one. */
  chatModels: Record<string, string>;
};

const STORAGE_KEY = "kode.pr-watch";

function load(): Store {
  try {
    const raw = deviceStore.getItem(STORAGE_KEY);
    const parsed = raw ? (JSON.parse(raw) as Partial<Store>) : {};
    return { watches: parsed.watches ?? {}, chatModels: parsed.chatModels ?? {} };
  } catch {
    return { watches: {}, chatModels: {} };
  }
}

let store = load();
const listeners = new Set<() => void>();
onDeviceChange(STORAGE_KEY, () => {
  store = load();
  for (const listener of listeners) listener();
});

export function usePrWatches(): Record<string, PrWatch> {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => store.watches,
  );
}

export const getChatModel = (chatId: string): string | undefined => store.chatModels[chatId];

type Patch = Partial<Pick<PrWatch, "autoFix" | "state" | "mergedAt" | "mergeHandled">>;
type Change = { op: "patch"; url: string; chatId: string; patch: Patch } | { op: "model"; chatId: string; modelId: string } | { op: "clearFinished" };

const change = (change: Change) =>
  void invoke("pr_watch_change", { change }).catch((error) => console.error("Could not save the pull request", error));

export const updatePrWatch = (url: string, chatId: string, patch: Patch) => change({ op: "patch", url, chatId, patch });
export const setPrAutoFix = (url: string, chatId: string, autoFix: boolean) => updatePrWatch(url, chatId, { autoFix });

/** Forget merged and closed PRs (Settings → Storage). */
export const clearFinishedPrWatches = () => change({ op: "clearFinished" });

export function rememberChatModel(chatId: string, modelId: string) {
  if (modelId && store.chatModels[chatId] !== modelId) change({ op: "model", chatId, modelId });
}

/** What to tell an agent so it fixes everything wrong with a PR now. Throws when nothing is. */
export const prFixPrompt = (root: string, pr: PullRequest) => invoke<string>("pr_fix_prompt", { root, pr });

const checkNow = () => void invoke("pr_watch_check").catch(() => {});

/** Mount once (ViewLayout): check at once when you come back, or a chat opens a PR. */
export function usePrWatcher() {
  useEffect(() => {
    checkNow();
    window.addEventListener("focus", checkNow);
    window.addEventListener("online", checkNow);
    return () => {
      window.removeEventListener("focus", checkNow);
      window.removeEventListener("online", checkNow);
    };
  }, []);
  const links = Object.keys(usePrThreads()).length;
  useEffect(() => {
    if (links > 0) checkNow();
  }, [links]);
}

// ---------------------------------------------------------------------------
// Where a watched PR stands (the bar above the chat and the sidebar icon)
// ---------------------------------------------------------------------------

export type PrStage =
  | "checking"
  | "ready"
  | "open"
  | "running"
  | "review"
  | "draft"
  | "failing"
  | "conflict"
  | "changes"
  | "merged"
  | "closed";

export type PrStanding = {
  stage: PrStage;
  label: string;
  tone: "good" | "wait" | "bad" | "muted" | "merged";
  /** Offer Merge. False when GitHub would refuse or there is nothing to merge. */
  canMerge: boolean;
};

export function prStanding(watch: PrWatch | undefined): PrStanding {
  const of = (stage: PrStage, label: string, tone: PrStanding["tone"], canMerge = false): PrStanding => ({
    stage,
    label,
    tone,
    canMerge,
  });
  if (!watch?.state) {
    // Never fetched: say why instead of "Checking" forever.
    return watch?.lastError ? of("checking", "Couldn't check", "bad") : of("checking", "Checking", "muted");
  }
  if (watch.state === "MERGED") return of("merged", "Merged", "merged");
  if (watch.state === "CLOSED") return of("closed", "Closed", "muted");
  if (watch.isDraft) return of("draft", "Draft", "muted");
  if (watch.conflicting) return of("conflict", "Merge conflict", "bad");
  const checks = watch.checks;
  // Failing checks can still be merged on purpose (they may not be required).
  if (checks?.failed) return of("failing", `${checks.failed} check${checks.failed === 1 ? "" : "s"} failing`, "bad", true);
  if (watch.reviewDecision === "CHANGES_REQUESTED") return of("changes", "Changes requested", "bad");
  if (checks?.pending) return of("running", "Checks running", "wait", true);
  if (watch.reviewDecision === "REVIEW_REQUIRED") return of("review", "Needs review", "wait");
  if (watch.mergeStateStatus === "BLOCKED") return of("review", "Blocked by branch rules", "wait");
  if (checks?.total) return of("ready", "Ready to merge", "good", true);
  return of("open", "Open", "good", true);
}

/** The PR a chat should show: one needing work first, then mergeable, open, merged. */
export function pickChatPr(watches: (PrWatch | undefined)[]): PrWatch | undefined {
  const rank = (watch: PrWatch | undefined) => {
    const { tone, stage } = prStanding(watch);
    if (tone === "bad") return 0;
    if (stage === "ready") return 1;
    if (tone === "wait" || tone === "good") return 2;
    if (stage === "merged") return 3;
    return 4;
  };
  return [...watches].sort((a, b) => rank(a) - rank(b))[0];
}
