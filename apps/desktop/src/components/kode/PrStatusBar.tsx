// The PR(s) this chat opened, docked above the chat input next to the plan: live status, Merge
// (asked for, then confirmed), checking out the PR branch, the Auto-fix
// switch, and getting back onto the base branch once the PR merges.

import { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, GitBranch, GitMerge, GitPullRequest, Loader2, X } from "lucide-react";
import { useGitStatus } from "@/components/panel/use-git-status";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";
import { Switch } from "@/components/ui/switch";
import { useAppSettings } from "@/lib/app-settings";
import { cleanupMergedPr, type MergedCleanup, mergePullRequest, unlinkPr, usePrThreads } from "@/lib/kode-prs";
import {
  pickChatPr,
  type PrStanding,
  prStanding,
  type PrWatch,
  setPrAutoFix,
  updatePrWatch,
  usePrWatches,
} from "@/lib/kode-pr-watch";

const TONE: Record<PrStanding["tone"], string> = {
  good: "text-success",
  wait: "text-caution",
  bad: "text-danger",
  muted: "text-muted-foreground",
  merged: "text-muted-foreground",
};

const METHODS: { value: MergeMethod; label: string }[] = [
  { value: "squash", label: "Squash and merge" },
  { value: "merge", label: "Merge commit" },
  { value: "rebase", label: "Rebase and merge" },
];
type MergeMethod = "squash" | "merge" | "rebase";

const quietButton =
  "flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-muted-foreground row-hover hover:text-foreground disabled:opacity-50";

/** PR URLs this chat shows a bar for: open ones, and merged ones not yet answered. */
export function useVisiblePrUrls(chatId: string | null): string[] {
  const threads = usePrThreads();
  const watches = usePrWatches();
  return useMemo(
    () =>
      chatId
        ? Object.entries(threads)
            .filter(([url, t]) => {
              if (t.chatId !== chatId) return false;
              const w = watches[url];
              if (w?.state === "CLOSED") return false;
              if (w?.state === "MERGED") return !w.mergeHandled;
              return true;
            })
            .map(([url]) => url)
        : [],
    [threads, watches, chatId],
  );
}

export function PrStatusBar({
  chatId,
  projectRoot,
  className,
}: {
  chatId: string;
  projectRoot: string | null;
  className?: string;
}) {
  const watches = usePrWatches();
  const visible = useVisiblePrUrls(chatId);
  if (visible.length === 0) return null;

  return (
    <div className={cn("pointer-events-auto mx-auto mb-2 w-full space-y-2", className)}>
      {visible.map((url) => (
        <PrRow key={url} url={url} chatId={chatId} watch={watches[url]} projectRoot={projectRoot} />
      ))}
    </div>
  );
}

function PrRow({
  url,
  chatId,
  watch,
  projectRoot,
}: {
  url: string;
  chatId: string;
  watch: PrWatch | undefined;
  projectRoot: string | null;
}) {
  const { prMergeMethod } = useAppSettings();
  const { status: git, refresh: refreshGit } = useGitStatus(projectRoot, true);
  const [busy, setBusy] = useState<"merge" | "checkout" | "cleanup" | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [method, setMethod] = useState<MergeMethod>(prMergeMethod);
  const [result, setResult] = useState<MergedCleanup | null>(null);
  const [error, setError] = useState<string | null>(null);

  const standing = prStanding(watch);
  const merged = standing.stage === "merged";
  const label = watch?.number ? `#${watch.number}` : "PR";
  const onBranch = !!watch?.head && git?.branch === watch.head;

  const act = async (kind: NonNullable<typeof busy>, action: () => Promise<void>) => {
    setBusy(kind);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const merge = () =>
    act("merge", async () => {
      if (!projectRoot || !watch?.number) return;
      await mergePullRequest(projectRoot, watch.number, method);
      setConfirming(false);
      // Show the merged state now; the background check confirms it later.
      updatePrWatch(url, chatId, { state: "MERGED", mergedAt: Date.now(), mergeHandled: false });
    });

  const checkOut = () =>
    act("checkout", async () => {
      if (!projectRoot || !watch?.head) return;
      await invoke("panel_git_switch", { root: projectRoot, branch: watch.head, create: false });
      await refreshGit();
    });

  const cleanUp = () =>
    act("cleanup", async () => {
      if (!projectRoot || !watch?.head || !watch.base) return;
      setResult(await cleanupMergedPr(projectRoot, watch.head, watch.base));
      await refreshGit();
    });

  const dismiss = () => updatePrWatch(url, chatId, { mergeHandled: true });

  return (
    <div className="rounded-2xl border border-edge bg-raised py-1.5 pr-1.5 pl-4 text-label">
      <div className="flex min-h-7 items-center gap-2">
        {merged ? (
          <GitMerge size={14} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
        ) : (
          <GitPullRequest size={14} strokeWidth={1.7} className={cn("shrink-0", TONE[standing.tone])} />
        )}
        <button
          type="button"
          onClick={() => void openUrl(url).catch(() => window.open(url, "_blank"))}
          className="min-w-0 truncate text-left text-body hover:underline"
          title={`Open ${watch?.title ?? "the pull request"} on GitHub`}
        >
          {label}
          {watch?.title ? <span className="text-muted-foreground"> {watch.title}</span> : null}
        </button>
        <span
          className={cn("shrink-0", TONE[standing.tone])}
          title={watch?.lastError && !watch.state ? watch.lastError : undefined}
        >
          {standing.label}
        </span>

        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          {!merged && !confirming ? (
            <button
              type="button"
              onClick={() => unlinkPr(url)}
              className={cn(quietButton, "px-1.5")}
              title="Not this chat's pull request: stop showing it here"
              aria-label="Remove this pull request from the chat"
            >
              <X size={13} />
            </button>
          ) : null}
          {merged ? (
            result ? (
              <button type="button" onClick={dismiss} className={quietButton}>
                Done
              </button>
            ) : (
              <>
                <button type="button" onClick={dismiss} className={quietButton}>
                  Dismiss
                </button>
                <button
                  type="button"
                  disabled={busy !== null || !projectRoot || !watch?.head}
                  onClick={() => void cleanUp()}
                  className="btn-primary flex h-7 items-center gap-1.5 rounded-lg px-2.5 font-medium disabled:opacity-50"
                  title={`Switch to ${watch?.base ?? "the base branch"}, pull, and delete the merged branch`}
                >
                  {busy === "cleanup" ? <Loader2 size={12} className="animate-spin" /> : null}
                  Go back to {watch?.base ?? "base"}
                </button>
              </>
            )
          ) : confirming ? (
            <>
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <button type="button" disabled={busy !== null} className={cn(quietButton, "btn-quiet text-foreground")}>
                    {METHODS.find((m) => m.value === method)?.label}
                    <ChevronDown size={11} />
                  </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-48">
                  {METHODS.map((m) => (
                    <DropdownMenuItem key={m.value} onSelect={() => setMethod(m.value)}>
                      <span className="flex-1">{m.label}</span>
                      {m.value === method ? <Check /> : null}
                    </DropdownMenuItem>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
              <button type="button" disabled={busy !== null} onClick={() => setConfirming(false)} className={quietButton}>
                Cancel
              </button>
              <button
                type="button"
                disabled={busy !== null}
                onClick={() => void merge()}
                className="btn-primary flex h-7 items-center gap-1.5 rounded-lg px-2.5 font-medium disabled:opacity-50"
              >
                {busy === "merge" ? <Loader2 size={12} className="animate-spin" /> : <GitMerge size={12} />}
                Merge now
              </button>
            </>
          ) : (
            <>
              <label
                className="flex h-7 items-center gap-2 px-1 text-muted-foreground"
                title="Send new CI failures, merge conflicts and review comments to this chat so Kode fixes them"
              >
                Auto-fix
                <Switch
                  checked={!!watch?.autoFix}
                  onCheckedChange={(on) => setPrAutoFix(url, chatId, on)}
                  aria-label="Auto-fix this pull request"
                />
              </label>
              {projectRoot && watch?.head && git?.isRepo && !onBranch ? (
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() => void checkOut()}
                  className={cn(quietButton, "btn-quiet text-foreground")}
                  title={`Switch this checkout to ${watch.head}`}
                >
                  {busy === "checkout" ? <Loader2 size={12} className="animate-spin" /> : <GitBranch size={12} />}
                  Check out
                </button>
              ) : null}
              {standing.canMerge && projectRoot && watch?.number ? (
                <button
                  type="button"
                  onClick={() => {
                    setMethod(prMergeMethod);
                    setError(null);
                    setConfirming(true);
                  }}
                  className={cn(
                    "flex h-7 items-center gap-1.5 rounded-lg px-2.5 font-medium",
                    standing.stage === "ready" || standing.stage === "open"
                      ? "btn-primary"
                      : "btn-quiet text-foreground",
                  )}
                >
                  <GitMerge size={12} />
                  Merge
                </button>
              ) : null}
            </>
          )}
        </div>
      </div>

      {confirming && !merged ? (
        <p className="mt-1 pl-6 text-muted-foreground">
          {standing.stage === "failing"
            ? `${standing.label}. Merging anyway only works if they are not required. `
            : standing.stage === "running"
              ? "Checks are still running. "
              : ""}
          Merges {watch?.head} into {watch?.base} on GitHub.
        </p>
      ) : null}
      {merged && !result && !error ? (
        <p className="mt-0.5 pb-0.5 pl-6 leading-relaxed text-muted-foreground">
          Merged into {watch?.base}. Going back to it pulls and deletes {watch?.head}. Uncommitted work stays.
        </p>
      ) : null}
      {error ? <p className="mt-1 pl-6 text-danger">{error}</p> : null}
      {result ? (
        <ul className="mt-1 space-y-0.5 pl-6">
          {result.done.map((line) => (
            <li key={line} className="flex items-start gap-1.5 text-muted-foreground">
              <Check size={12} className="mt-0.5 shrink-0 text-success" />
              {line}
            </li>
          ))}
          {result.kept.map((line) => (
            <li key={line} className="flex items-start gap-1.5 text-caution">
              <X size={12} className="mt-0.5 shrink-0" />
              {line}
            </li>
          ))}
        </ul>
      ) : null}
      {!merged && watch?.lastError ? (
        <p className="mt-1 pl-6 text-danger">Couldn't check it: {watch.lastError}</p>
      ) : null}
    </div>
  );
}

/** The PR a chat is tied to, as the chat's icon in the sidebar: open, needs
 *  work, ready to merge, or merged. Null when the chat has no PR to show. */
export function useChatPr(chatId: string): { watch: PrWatch | undefined; standing: PrStanding } | null {
  const watches = usePrWatches();
  const urls = useVisiblePrUrls(chatId);
  if (urls.length === 0) return null;
  const watch = pickChatPr(urls.map((url) => watches[url]));
  return { watch, standing: prStanding(watch) };
}

/** A thread's pull request in one line, for its sidebar card. */
export function ChatPrLine({ chatId }: { chatId: string }) {
  const pr = useChatPr(chatId);
  if (!pr) return null;
  const { watch, standing } = pr;
  const Icon = standing.stage === "merged" ? GitMerge : GitPullRequest;
  return (
    <span className="flex min-w-0 items-center gap-1" title={watch?.autoFix ? "Auto-fix is on" : undefined}>
      <Icon size={12} strokeWidth={1.75} className={cn("shrink-0", TONE[standing.tone])} />
      <span className="truncate">
        {watch?.number ? `#${watch.number} ` : ""}
        {standing.label}
      </span>
    </span>
  );
}
