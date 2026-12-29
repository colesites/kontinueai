// One review finding: what is wrong, why it matters, and what to do about it.

import { ChevronRight } from "lucide-react";
import { useState } from "react";
import { InlineCode } from "@/components/ui/inline-code";
import { composeThread } from "@/lib/kode-compose";
import { openDiff } from "@/lib/kode-panel";
import { applyFix, type Finding, fixPrompt, questionPrompt, SEVERITY, setFindingState, type Severity } from "@/lib/kode-review";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { errorText } from "./panel-api";

export const SEVERITY_TONE: Record<Severity, string> = { critical: "bg-danger", high: "bg-warning", medium: "bg-caution", low: "bg-faint" };

/** The open thread of this project, or a new one: with the agent that is already there. */
function useThreadOf() {
  const { projects, chats, activeChatId, newChat, setActiveTab } = useKodeWorkspace();
  return (root: string, text: string, send: boolean) => {
    const project = projects.find((item) => item.path === root);
    const here = !!activeChatId && !!project && chats.find((chat) => chat.id === activeChatId)?.projectId === project.id;
    if (!here) newChat(project?.id ?? null);
    setActiveTab("kode");
    composeThread(text, { send, here });
  };
}

/** Sends findings to an agent. It edits the way its thread is set: asking first, or not. */
export function useFixFindings() {
  const compose = useThreadOf();
  return (root: string, findings: Finding[]) => {
    if (findings.length === 0) return;
    compose(root, fixPrompt(findings), true);
    setFindingState(
      root,
      findings.map((finding) => finding.id),
      "sent",
    );
  };
}

const action = "h-7 rounded-lg px-2.5 text-label text-muted-foreground transition-colors row-hover hover:text-foreground disabled:opacity-50";
const prose = "text-label leading-relaxed whitespace-pre-wrap text-muted-foreground select-text [overflow-wrap:anywhere]";

/** The fix as a diff, and the button that puts it in the file. */
function SmallFix({ finding, root }: { finding: Finding; root: string }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const lines = (code: string | undefined) => (code ?? "").replace(/^\n+|\n+$/g, "").split("\n");
  return (
    <div className="mt-2 overflow-hidden rounded-lg border border-edge">
      <pre className="overflow-x-auto py-1.5 font-mono text-label leading-relaxed select-text">
        {[...lines(finding.original).map((code) => ["-", code]), ...(finding.replacement?.trim() ? lines(finding.replacement).map((code) => ["+", code]) : [])].map(([mark, code], index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed lines of one text
          <span key={index} className={cn("block w-max min-w-full px-2.5", mark === "-" ? "bg-danger/10" : "bg-success/10")}>
            <span className="mr-2 text-faint select-none">{mark}</span>
            {code}
          </span>
        ))}
      </pre>
      {finding.state === "open" ? (
        <div className="flex items-center gap-2 border-t border-edge px-1.5 py-1">
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              setError(null);
              try {
                await applyFix(root, finding);
              } catch (caught) {
                setError(errorText(caught));
              } finally {
                setBusy(false);
              }
            }}
            className={cn(action, "text-foreground")}
          >
            Apply fix
          </button>
          {error ? <p className="min-w-0 flex-1 text-label text-danger">{error}</p> : null}
        </div>
      ) : null}
    </div>
  );
}

export function FindingCard({ finding, root, open: startOpen = false, linked = false, onDisk = true }: { finding: Finding; root: string; open?: boolean; /** The line number opens the diff. */ linked?: boolean; /** The reviewed files are the ones in the project folder. */ onDisk?: boolean }) {
  const [open, setOpen] = useState(startOpen);
  const fix = useFixFindings();
  const compose = useThreadOf();
  const done = finding.state !== "open";
  return (
    <article className={cn("px-3 py-2.5", done && "opacity-55")}>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-full items-start gap-2 text-left">
        <span title={SEVERITY[finding.severity].label} className={cn("mt-[7px] size-1.5 shrink-0 rounded-full", SEVERITY_TONE[finding.severity])} />
        <span className="min-w-0 flex-1 text-body leading-relaxed [overflow-wrap:anywhere]">
          <span className="sr-only">{SEVERITY[finding.severity].label}: </span>
          <InlineCode>{finding.title}</InlineCode>
        </span>
        <ChevronRight size={13} className={cn("mt-1 shrink-0 text-faint transition-transform", open && "rotate-90")} />
      </button>
      {open ? (
        <div className="mt-1 space-y-1.5 pl-3.5">
          {finding.note ? <p className="text-label leading-relaxed text-caution">{finding.note}</p> : null}
          {finding.body ? (
            <p className={prose}>
              <InlineCode>{finding.body}</InlineCode>
            </p>
          ) : null}
          {finding.why ? (
            <p className={prose}>
              <span className="text-foreground">Why it matters: </span>
              <InlineCode>{finding.why}</InlineCode>
            </p>
          ) : null}
          {finding.fix ? (
            <p className={prose}>
              <span className="text-foreground">Fix: </span>
              <InlineCode>{finding.fix}</InlineCode>
            </p>
          ) : null}
          {finding.original !== undefined && onDisk ? <SmallFix finding={finding} root={root} /> : null}
          <div className="-ml-2.5 flex flex-wrap items-center gap-0.5">
            {finding.state === "sent" ? (
              <span className="px-2.5 text-label text-muted-foreground">Being fixed</span>
            ) : finding.state === "fixed" ? (
              <span className="px-2.5 text-label text-success">Fixed</span>
            ) : finding.state === "dismissed" ? (
              <button type="button" onClick={() => setFindingState(root, [finding.id], "open")} className={action}>
                Restore
              </button>
            ) : (
              <>
                <button type="button" onClick={() => fix(root, [finding])} className={cn(action, "text-foreground")}>
                  Fix with agent
                </button>
                <button type="button" onClick={() => compose(root, questionPrompt(finding), false)} className={action}>
                  Ask
                </button>
                <button type="button" onClick={() => setFindingState(root, [finding.id], "dismissed")} className={action}>
                  Dismiss
                </button>
              </>
            )}
            {linked ? (
              <button type="button" onClick={() => openDiff(finding.file)} className={action}>
                {finding.line ? `Show line ${finding.line}` : "Show file"}
              </button>
            ) : null}
          </div>
        </div>
      ) : null}
    </article>
  );
}
