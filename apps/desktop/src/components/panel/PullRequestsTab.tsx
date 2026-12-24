// Pull requests (GitHub, GitLab or Bitbucket) of the project, the ones ready
// to merge first. Opening one shows its checks and comments, and what you can
// do about it: merge, have an agent review it, or have one fix it.

import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, ChevronRight, CircleDashed, ExternalLink, GitMerge, GitPullRequest, GitPullRequestClosed, GitPullRequestDraft, Loader2, MessageSquare, MoreHorizontal, RefreshCw, ScanSearch, X } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { Select } from "@/components/settings/settings-ui";
import { InlineCode } from "@/components/ui/inline-code";
import { DropdownMenu, DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { composeThread } from "@/lib/kode-compose";
import { openPanel } from "@/lib/kode-panel";
import { type PrEvent, prEventPrompt, setPrAutoFix, usePrWatches } from "@/lib/kode-pr-watch";
import { failingCheckNames, listPrComments, listPullRequests, mergePullRequest, type PrComment, prReadiness, prThreadFor, type PullRequest, reviewPullRequest, sortByReadiness, usePrThreads } from "@/lib/kode-prs";
import { startReview, useReview } from "@/lib/kode-review";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { errorText } from "./panel-api";
import { useReviewModel } from "./ReviewTab";
import { Counts } from "./SourceControlTab";
import { EmptyState } from "./WorkspacePanel";
import { isMac } from "@/lib/platform";

const TONE: Record<string, string> = { good: "text-success", wait: "text-caution", bad: "text-danger", muted: "text-faint" };
const METHODS = { squash: "Squash and merge", merge: "Create a merge commit", rebase: "Rebase and merge" } as const;
const quiet = "btn-quiet flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-label disabled:opacity-40";
type Method = keyof typeof METHODS;
type Written = { action: "request_changes" | "comment"; body: string };

function PrIcon({ pr }: { pr: PullRequest }) {
  const props = { size: 15, strokeWidth: 1.7 };
  if (pr.state === "MERGED") return <GitMerge {...props} className="text-muted-foreground" />;
  if (pr.state === "CLOSED") return <GitPullRequestClosed {...props} className="text-danger" />;
  return pr.isDraft ? <GitPullRequestDraft {...props} className="text-faint" /> : <GitPullRequest {...props} className="text-success" />;
}

function Checks({ pr }: { pr: PullRequest }) {
  const failing = new Set(failingCheckNames(pr.statusCheckRollup));
  const checks = (pr.statusCheckRollup ?? []).map((check) => {
    const name = (check.__typename === "CheckRun" ? check.name : check.context) || "check";
    const running = check.__typename === "CheckRun" ? check.status !== "COMPLETED" : check.state === "PENDING" || check.state === "EXPECTED";
    return { name, state: running ? "running" : failing.has(name) ? "failed" : "passed" };
  });
  if (checks.length === 0) return null;
  // What went wrong first.
  const order = { failed: 0, running: 1, passed: 2 } as Record<string, number>;
  return (
    <ul className="flex flex-wrap gap-x-3.5 gap-y-1">
      {checks
        .sort((a, b) => order[a.state] - order[b.state])
        .map((check, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: one name can run on several systems
          <li key={`${check.name}:${index}`} title={`${check.name}: ${check.state}`} className="flex max-w-full items-center gap-1.5 text-label text-muted-foreground">
            {check.state === "failed" ? <X size={12} className="shrink-0 text-danger" /> : check.state === "running" ? <CircleDashed size={12} className="shrink-0 text-caution" /> : <Check size={12} className="shrink-0 text-success" />}
            <span className="truncate">{check.name}</span>
          </li>
        ))}
    </ul>
  );
}

function Comments({ root, number }: { root: string; number: number }) {
  const [comments, setComments] = useState<PrComment[] | null>(null);
  useEffect(() => {
    let live = true;
    listPrComments(root, number).then(
      (next) => live && setComments(next.filter((comment) => comment.body.trim())),
      () => live && setComments([]),
    );
    return () => {
      live = false;
    };
  }, [root, number]);
  if (!comments?.length) return null;
  return (
    <ul className="max-h-72 space-y-2.5 overflow-y-auto">
      {comments.map((comment) => (
        <li key={comment.id} className="text-label">
          <p className="flex min-w-0 gap-1.5 text-faint">
            <span className="shrink-0 text-muted-foreground">{comment.author}</span>
            {comment.path ? (
              <span className="truncate">
                {comment.path}
                {comment.line ? `:${comment.line}` : ""}
              </span>
            ) : null}
          </p>
          <p className="mt-0.5 line-clamp-6 leading-relaxed whitespace-pre-wrap select-text [overflow-wrap:anywhere]"><InlineCode>{comment.body.trim()}</InlineCode></p>
        </li>
      ))}
    </ul>
  );
}

function WriteBox({ action, onSend, onClose }: { action: Written["action"]; onSend: (body: string) => void; onClose: () => void }) {
  const [body, setBody] = useState("");
  const verb = action === "request_changes" ? "Request changes" : "Comment";
  return (
    <form
      className="rounded-xl border border-edge-strong bg-raised p-2"
      onSubmit={(event) => {
        event.preventDefault();
        if (body.trim()) onSend(body.trim());
      }}
    >
      <textarea
        // biome-ignore lint/a11y/noAutofocus: opened by a click to write here
        autoFocus
        rows={3}
        value={body}
        onChange={(event) => setBody(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") onClose();
          if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) event.currentTarget.form?.requestSubmit();
        }}
        placeholder={action === "request_changes" ? "What needs to change" : "Leave a comment"}
        aria-label={verb}
        className="block w-full resize-none bg-transparent px-1.5 py-1 text-body leading-relaxed outline-none placeholder:text-faint"
      />
      <div className="mt-1 flex justify-end gap-1.5">
        <button type="button" onClick={onClose} className="h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
          Cancel
        </button>
        <button type="submit" disabled={!body.trim()} className="btn-primary h-7 rounded-lg px-2.5 text-label font-medium disabled:opacity-40">
          {verb}
        </button>
      </div>
    </form>
  );
}

function PrRow({ pr, root, open, onToggle, onChanged }: { pr: PullRequest; root: string; open: boolean; onToggle: () => void; onChanged: () => Promise<void> }) {
  const { projects, newChat, selectChat, setActiveTab } = useKodeWorkspace();
  const { prMergeMethod } = useAppSettings();
  const { modelId } = useReviewModel();
  const reviewing = useReview(root)?.state === "running";
  const thread = prThreadFor(usePrThreads(), pr.url);
  const watch = usePrWatches()[pr.url.toLowerCase()];
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [writing, setWriting] = useState<Written["action"] | null>(null);
  const [sure, setSure] = useState(false);
  const ready = prReadiness(pr);
  const live = pr.state === "OPEN";
  const failing = failingCheckNames(pr.statusCheckRollup);
  const needsWork = live && (failing.length > 0 || pr.mergeable === "CONFLICTING" || pr.reviewDecision === "CHANGES_REQUESTED");

  const run = async (what: string, task: () => Promise<unknown>) => {
    setBusy(what);
    setError(null);
    try {
      await task();
      await onChanged();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(null);
      setSure(false);
    }
  };
  const merge = (method: Method) => run("merge", () => mergePullRequest(root, pr.number, method));
  const fix = () =>
    run("fix", async () => {
      const events: PrEvent[] = [];
      if (failing.length) events.push({ kind: "ci_failed", checks: failing });
      if (pr.mergeable === "CONFLICTING") events.push({ kind: "conflict" });
      if (pr.reviewDecision === "CHANGES_REQUESTED") {
        const comments = (await listPrComments(root, pr.number)).filter((comment) => comment.body.trim());
        if (comments.length) events.push({ kind: "comments", comments });
      }
      const text = prEventPrompt(pr, events);
      if (!text) throw new Error("There is nothing on this pull request to fix right now.");
      setActiveTab("kode");
      if (thread) selectChat(thread.chatId);
      else newChat(projects.find((project) => project.path === root)?.id ?? null);
      composeThread(text, { send: true, here: !!thread });
    });

  return (
    <li className="border-b border-edge">
      <button type="button" aria-expanded={open} onClick={onToggle} className="flex w-full items-start gap-2.5 px-3 py-2.5 text-left row-hover">
        <span className="mt-0.5 shrink-0">
          <PrIcon pr={pr} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-body" title={pr.title}>
            {pr.title}
          </span>
          <span className="mt-0.5 flex min-w-0 items-center gap-2 text-label text-faint">
            <span className="tnum shrink-0">#{pr.number}</span>
            <span className={cn("shrink-0", TONE[ready.tone])}>{ready.label}</span>
            <span className="truncate">{pr.headRefName}</span>
          </span>
        </span>
        <span className="mt-0.5 shrink-0">
          <Counts additions={pr.additions} deletions={pr.deletions} />
        </span>
        <ChevronRight size={13} className={cn("mt-1 shrink-0 text-faint transition-transform", open && "rotate-90")} />
      </button>

      {open ? (
        <div className="space-y-3 pr-3 pb-3 pl-[38px]">
          <Checks pr={pr} />
          <Comments root={root} number={pr.number} />
          {writing ? (
            <WriteBox
              action={writing}
              onClose={() => setWriting(null)}
              onSend={(body) => {
                const action = writing;
                setWriting(null);
                void run(action, () => reviewPullRequest(root, pr.number, action, body));
              }}
            />
          ) : null}
          {error ? <p className="text-label text-danger select-text [overflow-wrap:anywhere]">{error}</p> : null}
          <div className="flex flex-wrap items-center gap-1.5">
            {live ? (
              <div className="flex">
                <button
                  type="button"
                  disabled={busy !== null || pr.isDraft}
                  title={pr.isDraft ? "A draft can't be merged" : METHODS[prMergeMethod]}
                  onClick={() => (sure ? void merge(prMergeMethod) : setSure(true))}
                  onBlur={() => setSure(false)}
                  className={cn("flex h-7 items-center gap-1.5 rounded-l-lg pr-2 pl-2.5 text-label font-medium disabled:opacity-40", ready.tone === "good" ? "btn-primary" : "btn-quiet")}
                >
                  {busy === "merge" ? <Loader2 size={12} className="animate-spin" /> : null}
                  {sure ? `Merge into ${pr.baseRefName}?` : "Merge"}
                </button>
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <button type="button" aria-label="How to merge" disabled={busy !== null || pr.isDraft} className={cn("grid h-7 w-6 place-items-center rounded-r-lg disabled:opacity-40", ready.tone === "good" ? "btn-primary border-l border-l-background/20" : "btn-quiet -ml-px")}>
                      <ChevronDown size={12} />
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="start" className="w-52">
                    {(Object.keys(METHODS) as Method[]).map((method) => (
                      <DropdownMenuItem key={method} onSelect={() => updateSettings({ prMergeMethod: method })}>
                        <span className="flex-1">{METHODS[method]}</span>
                        {method === prMergeMethod ? <Check size={13} /> : null}
                      </DropdownMenuItem>
                    ))}
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
            ) : null}
            {needsWork ? (
              <button type="button" disabled={busy !== null} onClick={() => void fix()} title="Send what is wrong to an agent, in the thread that opened this or a new one" className={quiet}>
                {busy === "fix" ? <Loader2 size={12} className="animate-spin" /> : null}
                Fix
              </button>
            ) : null}
            {live ? (
              <button
                type="button"
                disabled={reviewing}
                onClick={() => {
                  void startReview({ root, scope: { kind: "pr", number: pr.number, title: pr.title }, modelId });
                  openPanel("review");
                }}
                className={quiet}
              >
                <ScanSearch size={13} strokeWidth={1.7} />
                Review
              </button>
            ) : null}
            {thread ? (
              <button
                type="button"
                title={thread.chatTitle}
                onClick={() => {
                  setActiveTab("kode");
                  selectChat(thread.chatId);
                }}
                className={quiet}
              >
                <MessageSquare size={13} strokeWidth={1.7} />
                Thread
              </button>
            ) : null}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <button type="button" aria-label="More" title="More" className="grid size-7 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground data-[state=open]:bg-selected">
                  {busy && busy !== "merge" && busy !== "fix" ? <Loader2 size={13} className="animate-spin" /> : <MoreHorizontal size={14} />}
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-56">
                {live ? (
                  <>
                    <DropdownMenuItem onSelect={() => void run("approve", () => reviewPullRequest(root, pr.number, "approve"))}>Approve</DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => setWriting("request_changes")}>Request changes</DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => setWriting("comment")}>Comment</DropdownMenuItem>
                    {thread ? (
                      <DropdownMenuCheckboxItem checked={!!watch?.autoFix} onCheckedChange={(on) => setPrAutoFix(pr.url, thread.chatId, on)} title="Sends new failures, conflicts and comments to its thread">
                        Fix new problems by itself
                      </DropdownMenuCheckboxItem>
                    ) : null}
                    <DropdownMenuSeparator />
                  </>
                ) : null}
                <DropdownMenuItem onSelect={() => void openUrl(pr.url)}>
                  <ExternalLink size={14} strokeWidth={1.5} />
                  Open in the browser
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </div>
      ) : null}
    </li>
  );
}

export function PullRequestsTab({ projectPath, active }: { projectPath: string; active: boolean }) {
  const [state, setState] = useState<"open" | "all">("open");
  const [prs, setPrs] = useState<PullRequest[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [open, setOpen] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setPrs(sortByReadiness(await listPullRequests(projectPath, state)));
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [projectPath, state]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another list; the old one isn't it
  useEffect(() => setPrs(null), [projectPath, state]);
  // Every minute while it is on screen.
  useEffect(() => {
    if (!active) return;
    void load();
    const id = window.setInterval(() => void load(), 60_000);
    return () => window.clearInterval(id);
  }, [active, load]);

  const ask = error ? parseNeedsToken(error) : null;
  let body: ReactNode;
  if (ask) body = <HostTokenForm ask={ask} onSaved={() => void load()} />;
  else if (!prs)
    body = (
      <EmptyState>{error ?? <Loader2 size={15} className="animate-spin text-faint" />}</EmptyState>
    );
  else if (prs.length === 0) body = <EmptyState>{state === "open" ? "No open pull requests." : "No pull requests yet."}</EmptyState>;
  else
    body = (
      <ul>
        {prs.map((pr) => (
          <PrRow key={pr.url} pr={pr} root={projectPath} open={open === pr.url} onToggle={() => setOpen(open === pr.url ? null : pr.url)} onChanged={load} />
        ))}
      </ul>
    );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-10 shrink-0 items-center justify-between border-b border-edge pr-1.5 pl-2">
        <Select
          value={state}
          options={[
            { value: "open", label: "Open" },
            { value: "all", label: "Open and closed" },
          ]}
          onChange={setState}
          minWidth={0}
        />
        <button type="button" title="Refresh" aria-label="Refresh" onClick={() => void load()} className="grid size-7 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground">
          <RefreshCw size={13} className={cn(loading && "animate-spin")} />
        </button>
      </div>
      {error && prs && !ask ? <p className="border-b border-edge px-3 py-2 text-label text-danger">{error}</p> : null}
      <div className="min-h-0 flex-1 overflow-y-auto">{body}</div>
    </div>
  );
}

type TokenAsk = { kind: "gitlab" | "bitbucket"; host: string; message: string };

/** "[[needs-token:gitlab:gitlab.com]] message" → what to ask for. */
export function parseNeedsToken(error: string): TokenAsk | null {
  const match = error.match(/\[\[needs-token:(gitlab|bitbucket):([^\]]+)\]\]\s*(.*)/s);
  return match ? { kind: match[1] as TokenAsk["kind"], host: match[2], message: match[3] } : null;
}

function HostTokenForm({ ask, onSaved }: { ask: TokenAsk; onSaved: () => void }) {
  const [email, setEmail] = useState("");
  const [token, setToken] = useState("");
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const bitbucket = ask.kind === "bitbucket";
  const help = bitbucket
    ? "https://support.atlassian.com/bitbucket-cloud/docs/create-an-api-token/"
    : `https://${ask.host}/-/user_settings/personal_access_tokens?name=Kontinue&scopes=api`;
  const save = async () => {
    setSaving(true);
    setFailed(null);
    try {
      await invoke("kode_git_host_token_set", { host: ask.host, kind: ask.kind, token: bitbucket ? `${email.trim()}:${token.trim()}` : token.trim() });
      setToken("");
      onSaved();
    } catch (err) {
      setFailed(errorText(err));
    } finally {
      setSaving(false);
    }
  };
  const input = "h-8 w-full rounded-lg border border-edge bg-pane px-2.5 text-body outline-none placeholder:text-faint focus:border-ring";
  return (
    <div className="mx-auto mt-10 w-full max-w-sm space-y-2.5 px-4 text-body">
      <p className="font-medium text-foreground">{bitbucket ? "Connect Bitbucket" : `Connect GitLab (${ask.host})`}</p>
      <p className="text-muted-foreground">{ask.message} The token stays in {isMac ? "your Mac's keychain" : "this computer's secure store"}.</p>
      {bitbucket ? <input value={email} onChange={(e) => setEmail(e.target.value)} placeholder="Atlassian account email" className={input} /> : null}
      <input type="password" value={token} onChange={(e) => setToken(e.target.value)} placeholder={bitbucket ? "Bitbucket API token" : "Personal access token (api scope)"} className={input} />
      {failed ? <p className="text-danger">{failed}</p> : null}
      <div className="flex items-center gap-2">
        <button type="button" disabled={saving || !token.trim() || (bitbucket && !email.trim())} onClick={() => void save()} className="btn-primary h-7 rounded-lg px-2.5 text-label font-medium disabled:opacity-40">
          {saving ? "Saving" : "Save token"}
        </button>
        <button type="button" onClick={() => void openUrl(help)} className="h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
          Create a token
        </button>
      </div>
    </div>
  );
}
