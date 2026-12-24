// AI review: pick what to read and who reads it, then go through what it found.

import { Loader2, RotateCcw, Square, X } from "lucide-react";
import { useState } from "react";
import { ModelPickerPopover } from "@/components/chat/ModelPickerPopover";
import { toPlan, useKodePickerModels } from "@/components/settings/GeneralSection";
import { Select } from "@/components/settings/settings-ui";
import { InlineCode } from "@/components/ui/inline-code";
import { usePlanTier } from "@/hooks/use-plan-tier";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { formatElapsed, useClock } from "@/lib/kode-attention";
import { openDiff } from "@/lib/kode-panel";
import { getReview, type Review, type ReviewScope, reviewComment, SEVERITY, type Severity, setFindingState, startReview, stopReview, useReview } from "@/lib/kode-review";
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

export function ReviewTab({ projectPath, status }: { projectPath: string; status: GitStatus | null }) {
  const review = useReview(projectPath);
  const { models, modelId } = useReviewModel();
  const { openSettings } = useKodeWorkspace();
  const plan = toPlan(usePlanTier());
  const fix = useFixFindings(projectPath);
  const [scope, setScope] = useState<"uncommitted" | "branch">("uncommitted");
  const [show, setShow] = useState<Severity | null>(null);
  const changes = status?.files.length ?? 0;
  const running = review?.state === "running";
  const run = (next: ReviewScope) => void startReview({ root: projectPath, scope: next, modelId });

  const open = review?.findings.filter((finding) => finding.state === "open") ?? [];
  const visible = review?.findings.filter((finding) => !show || finding.severity === show) ?? [];
  const byFile = new Map<string, typeof visible>();
  for (const finding of visible) byFile.set(finding.file, [...(byFile.get(finding.file) ?? []), finding]);

  if (status && !status.isRepo) return <p className="m-auto px-8 text-center text-body text-muted-foreground">Reviews compare your work with git. This folder isn't a git repository.</p>;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 space-y-2 border-b border-edge p-3">
        <div className="flex items-center justify-between gap-2">
          <Select
            value={scope}
            options={[
              { value: "uncommitted", label: "Uncommitted" },
              { value: "branch", label: "Whole branch" },
            ]}
            onChange={setScope}
            minWidth={0}
          />
          <div className="min-w-0 overflow-hidden">
            <ModelPickerPopover models={models} selectedModelId={modelId} onSelectModel={(model) => updateSettings({ reviewModelId: model.id })} onOpenSettings={() => openSettings("providers")} kodePlan={plan} align="end" />
          </div>
        </div>
        {running ? (
          <button type="button" onClick={() => stopReview(projectPath)} className="btn-quiet flex h-8 w-full items-center justify-center gap-2 rounded-lg text-label font-medium">
            <Square size={9} fill="currentColor" />
            Stop
          </button>
        ) : (
          <button
            type="button"
            disabled={scope === "uncommitted" && status !== null && changes === 0}
            onClick={() => run({ kind: scope })}
            className="btn-primary flex h-8 w-full items-center justify-center rounded-lg text-label font-medium disabled:opacity-40"
          >
            {scope === "uncommitted" && status !== null && changes === 0 ? "Nothing to review" : "Review"}
          </button>
        )}
      </div>
      {review && running ? <Running review={review} /> : null}

      <div className="min-h-0 flex-1 overflow-y-auto">
        {!review ? (
          <p className="mx-auto max-w-64 px-4 pt-16 text-center text-body leading-relaxed text-muted-foreground">An agent reads your changes and the code around them, and lists what could go wrong. It doesn't edit anything.</p>
        ) : (
          <>
            <div className="border-b border-edge px-3 py-3">
              <div className="flex items-center gap-2 text-label text-muted-foreground">
                <span className="min-w-0 flex-1 truncate">
                  {review.scope.kind === "pr" ? `#${review.scope.number} ${review.scope.title}` : review.files ? `${review.files} file${review.files === 1 ? "" : "s"} since ${review.against}` : "Review"}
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
              {review.findings.length ? (
                <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                  {(Object.keys(SEVERITY) as Severity[]).map((severity) => {
                    const count = review.findings.filter((finding) => finding.severity === severity).length;
                    return count ? (
                      <button
                        key={severity}
                        type="button"
                        aria-pressed={show === severity}
                        onClick={() => setShow(show === severity ? null : severity)}
                        className="flex h-6 items-center gap-1.5 rounded-md px-2 text-label text-muted-foreground row-hover aria-pressed:bg-selected aria-pressed:text-foreground"
                      >
                        <span className={cn("size-1.5 rounded-full", SEVERITY_TONE[severity])} />
                        {count} {SEVERITY[severity].label.toLowerCase()}
                        {count === 1 || severity === "nit" ? "" : "s"}
                      </button>
                    ) : null;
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
                    <FindingCard key={finding.id} finding={finding} root={projectPath} linked />
                  ))}
                </section>
              );
            })}
          </>
        )}
      </div>

      {review && !running && (open.length > 0 || review.scope.kind === "pr") ? (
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
          {open.length ? (
            <button type="button" onClick={() => fix(getReview(projectPath)?.findings.filter((finding) => finding.state === "open") ?? [])} className="btn-primary h-7 rounded-lg px-3 text-label font-medium">
              {open.length === 1 ? "Fix it" : `Fix all ${open.length}`}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
