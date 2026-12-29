// AI review: pick what to read and who reads it, then go through what it found.

import { Loader2, RotateCcw, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { ModelPickerPopover } from "@/components/chat/ModelPickerPopover";
import { toPlan, useKodePickerModels } from "@/components/settings/GeneralSection";
import { Select } from "@/components/settings/settings-ui";
import { InlineCode } from "@/components/ui/inline-code";
import { usePlanTier } from "@/hooks/use-plan-tier";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { formatElapsed, useClock } from "@/lib/kode-attention";
import { openDiff } from "@/lib/kode-panel";
import { invoke } from "@tauri-apps/api/core";
import { useBranches } from "@/lib/git-branches";
import { CATEGORY, type Category, getReview, isSerious, type Review, type ReviewScope, recheckFixes, reviewComment, scopeLabel, SEVERITY, type Severity, setFindingState, startReview, stopReview, useReview } from "@/lib/kode-review";
import { reviewPullRequest } from "@/lib/kode-prs";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { FindingCard, SEVERITY_TONE, useFixFindings } from "./FindingCard";
import { errorText, type GitStatus } from "./panel-api";

/** The model reviews use: the one picked for them, else the one new threads get. */
export function useReviewModel() {
  const { reviewModelId, defaultKodeModel } = useAppSettings();
  const models = useKodePickerModels();
  const wanted = reviewModelId || defaultKodeModel;
  return { models, modelId: wanted && models.some((model) => model.id === wanted) ? wanted : (models[0]?.id ?? wanted ?? "") };
}

function Running({ review }: { review: Review }) {
  const now = useClock();
  return (
    <div className="flex items-center gap-2 border-b border-edge px-3 py-2.5 text-label text-muted-foreground">
      <Loader2 size={13} className="shrink-0 animate-spin" />
      <span className="min-w-0 flex-1 truncate">{review.activity || "Reviewing"}</span>
      <span className="tnum shrink-0">{formatElapsed(now - review.startedAt)}</span>
    </div>
  );
}

function PostToGitHub({ review }: { review: Review }) {
  const [state, setState] = useState<"idle" | "asking" | "sending" | "sent">("idle");
  const [error, setError] = useState<string | null>(null);
  if (review.scope.kind !== "pr") return null;
  const { number } = review.scope;
  const post = async () => {
    setState("sending");
    setError(null);
    try {
      await reviewPullRequest(review.root, number, "comment", reviewComment(review));
      setState("sent");
    } catch (reason) {
      setError(errorText(reason));
      setState("idle");
    }
  };
  if (state === "sent") return <span className="px-2.5 text-label text-muted-foreground">Posted on #{number}</span>;
  return (
    <>
      <button
        type="button"
        disabled={state === "sending"}
        onClick={() => (state === "asking" ? void post() : setState("asking"))}
        onBlur={() => state === "asking" && setState("idle")}
        className="btn-quiet h-7 rounded-lg px-2.5 text-label disabled:opacity-50"
      >
        {state === "asking" ? `Post publicly on #${number}?` : state === "sending" ? "Posting" : "Comment"}
      </button>
      {error ? <p className="basis-full text-label text-danger">{error}</p> : null}
    </>
  );
}

type Kind = Exclude<ReviewScope["kind"], "pr">;
const KINDS: { value: Kind; label: string }[] = [
  { value: "uncommitted", label: "All changes" },
  { value: "staged", label: "Staged" },
  { value: "unstaged", label: "Unstaged" },
  { value: "branch", label: "Whole branch" },
  { value: "commit", label: "One commit" },
  { value: "file", label: "One file" },
];

type Commit = { sha: string; title: string };
function useCommits(root: string | null, status: GitStatus | null): Commit[] {
  const [commits, setCommits] = useState<Commit[]>([]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a commit shows up as a new status
  useEffect(() => {
    if (!root) return;
    let live = true;
    void invoke<Commit[]>("review_commits", { root }).then(
      (next) => live && setCommits(next),
      () => live && setCommits([]),
    );
    return () => {
      live = false;
    };
  }, [root, status]);
  return commits;
}

/** What the review looked for, which tools ran, and what it threw out. */
function HowItRead({ review }: { review: Review }) {
  const names = (review.skills ?? []).map((skill) => skill.replaceAll("-", " ")).join(", ");
  const tools = (review.tools ?? []).join(", ");
  return (
    <details className="mt-1.5 text-label text-muted-foreground">
      <summary className="w-fit hover:text-foreground">How it was reviewed</summary>
      <div className="mt-1 space-y-0.5 leading-relaxed">
        <p>Looked at: {names}.</p>
        {tools ? <p>Ran: {tools}.</p> : null}
        {review.toolErrors?.length ? <p className="text-caution">Couldn't run: {review.toolErrors.join("; ")}</p> : null}
        {review.rejected ? <p>{review.rejected} left out because the code didn't support {review.rejected === 1 ? "it" : "them"}.</p> : null}
      </div>
    </details>
  );
}

export function ReviewTab({ projectPath, status }: { projectPath: string; status: GitStatus | null }) {
  const review = useReview(projectPath);
  const { models, modelId } = useReviewModel();
  const { openSettings } = useKodeWorkspace();
  const plan = toPlan(usePlanTier());
  const fix = useFixFindings();
  const [kind, setKind] = useState<Kind>("uncommitted");
  const [picked, setPicked] = useState<{ base?: string; sha?: string; path?: string }>({});
  const [show, setShow] = useState<Category | null>(null);
  const { branches } = useBranches(kind === "branch" ? projectPath : null);
  const commits = useCommits(kind === "commit" ? projectPath : null, status);
  const paths = status?.files.map((file) => file.path) ?? [];
  const sha = commits.some((commit) => commit.sha === picked.sha) ? picked.sha : commits[0]?.sha;
  const path = picked.path && paths.includes(picked.path) ? picked.path : paths[0];
  const scope: ReviewScope | null =
    kind === "commit" ? (sha ? { kind, sha } : null) : kind === "file" ? (path ? { kind, path } : null) : kind === "branch" ? { kind, base: picked.base || undefined } : { kind };
  const changes = status?.files.length ?? 0;
  const running = review?.state === "running";
  const nothing = !scope || (["uncommitted", "staged", "unstaged", "file"].includes(kind) && status !== null && changes === 0);
  const run = (next: ReviewScope) => void startReview({ root: projectPath, scope: next, modelId });

  const open = review?.findings.filter((finding) => finding.state === "open") ?? [];
  const serious = open.filter(isSerious);
  const sent = review?.findings.some((finding) => finding.state === "sent") ?? false;
  const visible = review?.findings.filter((finding) => !show || finding.category === show) ?? [];
  const byFile = new Map<string, typeof visible>();
  for (const finding of visible) byFile.set(finding.file, [...(byFile.get(finding.file) ?? []), finding]);

  if (status && !status.isRepo) return <p className="m-auto px-8 text-center text-body text-muted-foreground">Reviews compare your work with git. This folder isn't a git repository.</p>;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 space-y-2 border-b border-edge p-3">
        <div className="flex items-center justify-between gap-2">
          <Select value={kind} options={KINDS} onChange={setKind} minWidth={0} />
          <div className="min-w-0 overflow-hidden">
            <ModelPickerPopover models={models} selectedModelId={modelId} onSelectModel={(model) => updateSettings({ reviewModelId: model.id })} onOpenSettings={() => openSettings("providers")} kodePlan={plan} align="end" />
          </div>
        </div>
        {kind === "branch" ? (
          <Select
            value={picked.base ?? ""}
            options={[{ value: "", label: "Compared with the default branch" }, ...(branches?.branches ?? []).filter((branch) => branch !== branches?.current).map((branch) => ({ value: branch, label: `Compared with ${branch}` }))]}
            onChange={(base) => setPicked((now) => ({ ...now, base }))}
            minWidth={0}
          />
        ) : kind === "commit" && sha ? (
          <Select value={sha} options={commits.map((commit) => ({ value: commit.sha, label: `${commit.sha.slice(0, 7)} ${commit.title}`.slice(0, 60) }))} onChange={(next) => setPicked((now) => ({ ...now, sha: next }))} minWidth={0} />
        ) : kind === "file" && path ? (
          <Select value={path} options={paths.map((item) => ({ value: item, label: item.length > 56 ? `…${item.slice(-55)}` : item }))} onChange={(next) => setPicked((now) => ({ ...now, path: next }))} minWidth={0} />
        ) : null}
        {running ? (
          <button type="button" onClick={() => stopReview(projectPath)} className="btn-quiet flex h-8 w-full items-center justify-center gap-2 rounded-lg text-label font-medium">
            <Square size={9} fill="currentColor" />
            Stop
          </button>
        ) : (
          <button
            type="button"
            disabled={nothing}
            onClick={() => scope && run(scope)}
            className="btn-primary flex h-8 w-full items-center justify-center rounded-lg text-label font-medium disabled:opacity-40"
          >
            {nothing ? "Nothing to review" : "Review changes"}
          </button>
        )}
      </div>
      {review && running ? <Running review={review} /> : null}

      <div className="min-h-0 flex-1 overflow-y-auto">
        {!review ? (
          <p className="mx-auto max-w-64 px-4 pt-16 text-center text-body leading-relaxed text-muted-foreground">Runs your project's own checks, then an agent reads the changes and the code that uses them. Each finding is checked before you see it. Nothing is edited until you say so.</p>
        ) : (
          <>
            <div className="border-b border-edge px-3 py-3">
              <div className="flex items-center gap-2 text-label text-muted-foreground">
                <span title={review.against ? `Compared with ${review.against}` : undefined} className="min-w-0 flex-1 truncate">
                  {review.scope.kind === "pr" ? `#${review.scope.number} ${review.scope.title}` : review.files ? `${scopeLabel(review.scope)}, ${review.files} file${review.files === 1 ? "" : "s"}` : scopeLabel(review.scope)}
                </span>
                {!running ? (
                  <button type="button" title="Review again" aria-label="Review again" onClick={() => run(review.scope)} className="grid size-6 place-items-center rounded-md row-hover hover:text-foreground">
                    <RotateCcw size={13} />
                  </button>
                ) : null}
              </div>
              {review.summary ? (
                <p className="mt-1.5 text-body leading-relaxed select-text [overflow-wrap:anywhere]">
                  <InlineCode>{review.summary}</InlineCode>
                </p>
              ) : null}
              {review.state === "stopped" ? <p className="mt-1.5 text-body text-muted-foreground">Stopped before it finished.</p> : null}
              {review.error ? <p className="mt-1.5 text-body text-danger select-text">{review.error}</p> : null}
              {review.skipped.length ? (
                <p title={review.skipped.join("\n")} className="mt-1.5 text-label text-muted-foreground">
                  Too large to review: {review.skipped.slice(0, 2).join(", ")}
                  {review.skipped.length > 2 ? ` and ${review.skipped.length - 2} more` : ""}
                </p>
              ) : null}
              {!running && review.skills?.length ? <HowItRead review={review} /> : null}
              {review.findings.length ? (
                <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                  {(Object.keys(CATEGORY) as Category[]).map((category) => {
                    const mine = review.findings.filter((finding) => finding.category === category);
                    if (!mine.length) return null;
                    const worst = (Object.keys(SEVERITY) as Severity[]).find((severity) => mine.some((finding) => finding.severity === severity)) ?? "low";
                    return (
                      <button
                        key={category}
                        type="button"
                        aria-pressed={show === category}
                        onClick={() => setShow(show === category ? null : category)}
                        className="flex h-6 items-center gap-1.5 rounded-md px-2 text-label text-muted-foreground row-hover aria-pressed:bg-selected aria-pressed:text-foreground"
                      >
                        <span className={cn("size-1.5 rounded-full", SEVERITY_TONE[worst])} />
                        {CATEGORY[category]} <span className="tnum text-faint">{mine.length}</span>
                      </button>
                    );
                  })}
                  {show ? (
                    <button type="button" aria-label="Show all" title="Show all" onClick={() => setShow(null)} className="grid size-6 place-items-center rounded-md text-faint row-hover hover:text-foreground">
                      <X size={12} />
                    </button>
                  ) : null}
                </div>
              ) : null}
            </div>
            {[...byFile].map(([file, findings]) => {
              const slash = file.lastIndexOf("/");
              return (
                <section key={file} className="border-b border-edge">
                  <button type="button" title={`Show ${file}`} onClick={() => openDiff(file)} className="flex h-8 w-full items-baseline gap-2 px-3 pt-2 text-left text-label hover:underline">
                    <span className="shrink-0">{file.slice(slash + 1)}</span>
                    <span className="truncate text-faint">{file.slice(0, Math.max(0, slash))}</span>
                  </button>
                  {findings.map((finding) => (
                    <FindingCard key={finding.id} finding={finding} root={projectPath} linked onDisk={review.scope.kind !== "pr" && review.scope.kind !== "commit"} />
                  ))}
                </section>
              );
            })}
          </>
        )}
      </div>

      {review && !running && (open.length > 0 || sent || review.scope.kind === "pr") ? (
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5 border-t border-edge p-2.5">
          <PostToGitHub key={review.id} review={review} />
          {open.length > 1 ? (
            <button
              type="button"
              onClick={() =>
                setFindingState(
                  projectPath,
                  open.map((finding) => finding.id),
                  "dismissed",
                )
              }
              className="h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground"
            >
              Dismiss all
            </button>
          ) : null}
          {sent ? (
            <button type="button" onClick={() => void recheckFixes(projectPath)} className="btn-quiet h-7 rounded-lg px-2.5 text-label">
              Check fixes
            </button>
          ) : null}
          {serious.length && serious.length < open.length ? (
            <button type="button" title="Critical and high severity" onClick={() => fix(projectPath, serious)} className="btn-quiet h-7 rounded-lg px-2.5 text-label">
              Fix {serious.length} serious
            </button>
          ) : null}
          {open.length ? (
            <button type="button" onClick={() => fix(projectPath, getReview(projectPath)?.findings.filter((finding) => finding.state === "open") ?? [])} className="btn-primary h-7 rounded-lg px-3 text-label font-medium">
              {open.length === 1 ? "Fix it" : `Fix all ${open.length}`}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
