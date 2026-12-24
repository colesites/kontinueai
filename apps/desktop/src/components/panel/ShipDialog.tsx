// Commit, push or open a pull request without leaving Kontinue. On the default
// branch it branches off first (your changes come along), commits what you
// staged (or everything, with nothing staged), pushes, and opens the PR with the
// GitHub CLI. The PR then shows in the panel's Pull requests tab; GitHub only
// opens if you click its link.

import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Loader2, X } from "lucide-react";
import { Segmented } from "@/components/settings/settings-ui";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { gitPush } from "./panel-api";
import {
  changedFiles,
  createPullRequest,
  draftShip,
  fallbackDraft,
  gitCommit,
  isDefaultBranch,
  shipChanges,
  switchBranch,
  type ShipAction,
  type ShipDraft,
  type ShipInfo,
} from "@/lib/kode-ship";
import { cn } from "@/lib/utils";

type Step = { id: string; label: string; state: "todo" | "doing" | "done" | "failed" };

const ACTIONS: { id: ShipAction; label: string }[] = [
  { id: "commit", label: "Commit" },
  { id: "push", label: "Commit and push" },
  { id: "pr", label: "Create PR" },
];

const errorText = (error: unknown) =>
  error instanceof Error ? error.message : typeof error === "string" ? error : "Something went wrong.";

export function ShipDialog({
  open,
  onOpenChange,
  root,
  chatTitle,
  initialAction = "pr",
  onDone,
  onViewPullRequests,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  root: string;
  chatTitle: string | null;
  initialAction?: ShipAction;
  /** Refresh git status afterwards. */
  onDone: () => void;
  onViewPullRequests: () => void;
}) {
  const [action, setAction] = useState<ShipAction>(initialAction);
  const [info, setInfo] = useState<ShipInfo | null>(null);
  const [draft, setDraft] = useState<ShipDraft | null>(null);
  const [drafting, setDrafting] = useState(false);
  const [draftPr, setDraftPr] = useState(false);
  const [steps, setSteps] = useState<Step[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [prUrl, setPrUrl] = useState<string | null>(null);
  const running = !!steps && !error && !prUrl && steps.some((s) => s.state !== "done");
  const finished = !!steps && steps.every((s) => s.state === "done");
  const edited = useRef(false);
  const [everything, setEverything] = useState(false);
  const [stagedOnly, setStagedOnly] = useState(false);
  const [left, setLeft] = useState(0);

  useEffect(() => {
    if (!open) return;
    setAction(initialAction);
    setEverything(false);
    setInfo(null);
    setDraft(null);
    setSteps(null);
    setError(null);
    setPrUrl(null);
    edited.current = false;
  }, [open, initialAction]);

  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    const { signal } = controller;
    // What you typed stays, whatever the draft says.
    const suggest = (next: ShipDraft) => !signal.aborted && !edited.current && setDraft(next);
    void shipChanges(root, everything)
      .then(async (next) => {
        if (signal.aborted) return;
        setInfo(next.info);
        setStagedOnly(next.stagedOnly);
        setLeft(next.left);
        suggest(fallbackDraft(next.info, chatTitle));
        setDrafting(true);
        suggest(await draftShip(next.info, chatTitle, signal));
      })
      .catch((reason: unknown) => !signal.aborted && setError(errorText(reason)))
      .finally(() => !signal.aborted && setDrafting(false));
    return () => controller.abort();
  }, [open, root, chatTitle, everything]);

  const uncommitted = !!info?.status.trim();
  const onDefault = info ? isDefaultBranch(info.branch, info.defaultBranch) : false;
  // Pushing or opening a PR from the default branch would put work straight on
  // it; branch off first, like Claude Code and Codex do.
  const branchOff = onDefault && action !== "commit";
  const nothingToDo = !!info && !uncommitted && (action === "commit" || (!info.commits.trim() && !(info.unpushed ?? 0)));

  const set = (field: keyof ShipDraft, value: string) => {
    edited.current = true;
    setDraft((d) => (d ? { ...d, [field]: value } : d));
  };
  const files = info ? changedFiles(info.status).length : 0;

  const run = async () => {
    if (!info || !draft) return;
    const plan: Step[] = [
      ...(branchOff ? [{ id: "branch", label: `Create branch ${draft.branch}`, state: "todo" as const }] : []),
      ...(uncommitted ? [{ id: "commit", label: "Commit changes", state: "todo" as const }] : []),
      ...(action !== "commit" ? [{ id: "push", label: "Push to GitHub", state: "todo" as const }] : []),
      ...(action === "pr" ? [{ id: "pr", label: "Open pull request", state: "todo" as const }] : []),
    ];
    setSteps(plan);
    setError(null);
    const mark = (id: string, state: Step["state"]) =>
      setSteps((current) => current?.map((step) => (step.id === id ? { ...step, state } : step)) ?? current);
    let current = "";
    try {
      for (const step of plan) {
        current = step.id;
        mark(step.id, "doing");
        if (step.id === "branch") await switchBranch(root, draft.branch.trim(), true);
        if (step.id === "commit") await gitCommit(root, draft.commitMessage, stagedOnly);
        if (step.id === "push") await gitPush(root);
        if (step.id === "pr") {
          const url = await createPullRequest(root, {
            title: draft.title,
            body: draft.body,
            base: info.defaultBranch,
            draft: draftPr,
          });
          setPrUrl(url);
        }
        mark(step.id, "done");
      }
    } catch (reason) {
      mark(current, "failed");
      setError(errorText(reason));
    } finally {
      onDone();
    }
  };

  const buttonLabel = ACTIONS.find((a) => a.id === action)?.label ?? "Create PR";

  return (
    <Dialog open={open} onOpenChange={(next) => !running && onOpenChange(next)}>
      <DialogContent
        size="lg"
        title={prUrl ? "Pull request opened" : finished ? "Done" : buttonLabel}
        description={info?.branch ? `On ${info.branch}${info.defaultBranch && info.branch !== info.defaultBranch ? `, into ${info.defaultBranch}` : ""}` : undefined}
      >
        <DialogBody className="space-y-4">
          {!steps ? (
            <>
              <div className="flex min-h-7 items-center justify-between gap-3">
                <Segmented value={action} options={ACTIONS.map(({ id, label }) => ({ value: id, label }))} onChange={setAction} />
                {drafting ? (
                  <span className="flex items-center gap-1.5 text-label text-muted-foreground">
                    <Loader2 size={12} className="animate-spin" /> Writing it for you
                  </span>
                ) : null}
              </div>

              {!info ? (
                <p className="flex items-center gap-2 text-label text-muted-foreground">
                  <Loader2 size={13} className="animate-spin" /> Reading your changes
                </p>
              ) : draft ? (
                <>
                  {branchOff ? (
                    <Field label="New branch" hint={`You're on ${info.branch ?? "the default branch"}, so the work goes on a new branch.`}>
                      <input className={fieldClassName("h-9 font-mono text-label")} value={draft.branch} onChange={(e) => set("branch", e.target.value)} />
                    </Field>
                  ) : null}
                  {uncommitted ? (
                    <>
                      <Field label="Commit message" hint={left ? undefined : `Takes ${files === 1 ? "the 1 changed file" : `all ${files} changed files`}.`}>
                        <textarea className={fieldClassName("min-h-[72px] py-2")} value={draft.commitMessage} onChange={(e) => set("commitMessage", e.target.value)} />
                      </Field>
                      {left ? (
                        // biome-ignore lint/a11y/noLabelWithoutControl: the switch is the control
                        <label className="flex items-center gap-2.5 text-body">
                          <Switch checked={everything} onCheckedChange={setEverything} />
                          Include the {left === 1 ? "file that isn't" : `${left} files that aren't`} staged
                        </label>
                      ) : null}
                    </>
                  ) : (
                    <p className="text-label text-muted-foreground">No uncommitted changes{info.commits.trim() ? "; the branch's commits go up as they are." : "."}</p>
                  )}
                  {action === "pr" ? (
                    <>
                      <Field label="Pull request title">
                        <input className={fieldClassName("h-9")} value={draft.title} onChange={(e) => set("title", e.target.value)} />
                      </Field>
                      <Field label="Description">
                        <textarea className={fieldClassName("min-h-[120px] py-2 font-mono text-label")} value={draft.body} onChange={(e) => set("body", e.target.value)} />
                      </Field>
                      {/* biome-ignore lint/a11y/noLabelWithoutControl: the switch is the control */}
                      <label className="flex items-center gap-2.5 text-body">
                        <Switch checked={draftPr} onCheckedChange={setDraftPr} />
                        Open as a draft
                      </label>
                    </>
                  ) : null}
                </>
              ) : null}
              {error ? <ErrorLine text={error} /> : null}
            </>
          ) : (
            <div className="space-y-2">
              {steps.map((step) => (
                <div key={step.id} className="flex items-center gap-2.5 text-body">
                  {step.state === "done" ? (
                    <Check size={14} className="text-success" />
                  ) : step.state === "doing" ? (
                    <Loader2 size={14} className="animate-spin text-muted-foreground" />
                  ) : step.state === "failed" ? (
                    <X size={14} className="text-danger" />
                  ) : (
                    <span className="size-3.5 rounded-full border border-edge-strong" />
                  )}
                  <span className={cn("min-w-0 truncate", step.state === "todo" && "text-muted-foreground")}>{step.label}</span>
                </div>
              ))}
              {error ? <ErrorLine text={error} /> : null}
              {prUrl ? (
                <button
                  type="button"
                  onClick={() => void openUrl(prUrl).catch(() => window.open(prUrl, "_blank"))}
                  className="pt-1 text-label text-muted-foreground hover:text-foreground hover:underline"
                >
                  {prUrl.replace(/^https:\/\/github\.com\//, "")}
                </button>
              ) : null}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          {prUrl ? (
            <button
              type="button"
              onClick={() => {
                onOpenChange(false);
                onViewPullRequests();
              }}
              className="btn-primary h-8 rounded-lg px-3 text-body font-medium"
            >
              Show pull request
            </button>
          ) : finished || (steps && error) ? (
            <button type="button" onClick={() => onOpenChange(false)} className="btn-quiet h-8 rounded-lg px-3 text-body">
              Close
            </button>
          ) : (
            <>
              <button type="button" onClick={() => onOpenChange(false)} className="h-8 rounded-lg px-3 text-body text-muted-foreground row-hover hover:text-foreground">
                Cancel
              </button>
              <button
                type="button"
                disabled={!draft || running || nothingToDo}
                title={nothingToDo ? "Nothing to commit or push." : undefined}
                onClick={() => void run()}
                className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-body font-medium disabled:opacity-40"
              >
                {running ? <Loader2 size={13} className="animate-spin" /> : null}
                {buttonLabel}
              </button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <label className="block space-y-1.5">
      <span className="block text-label text-muted-foreground">{label}</span>
      {children}
      {hint ? <span className="block text-label text-faint">{hint}</span> : null}
    </label>
  );
}

function ErrorLine({ text }: { text: string }) {
  return (
    <p role="alert" className="text-label leading-relaxed text-danger select-text [overflow-wrap:anywhere]">
      {text}
    </p>
  );
}
