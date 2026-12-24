// One review finding: what is wrong, where, and Fix / Dismiss.

import { ChevronRight } from "lucide-react";
import { useState } from "react";
import { InlineCode } from "@/components/ui/inline-code";
import { composeThread } from "@/lib/kode-compose";
import { openDiff } from "@/lib/kode-panel";
import { type Finding, fixPrompt, setFindingState, type Severity } from "@/lib/kode-review";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

export const SEVERITY_TONE: Record<Severity, string> = { bug: "bg-danger", risk: "bg-caution", nit: "bg-faint" };

/** Sends findings to the open thread of this project, or starts one. */
export function useFixFindings(root: string) {
  const { projects, chats, activeChatId, newChat, setActiveTab } = useKodeWorkspace();
  return (findings: Finding[]) => {
    if (findings.length === 0) return;
    const project = projects.find((item) => item.path === root);
    const here = !!activeChatId && !!project && chats.find((chat) => chat.id === activeChatId)?.projectId === project.id;
    if (!here) newChat(project?.id ?? null);
    setActiveTab("kode");
    composeThread(fixPrompt(findings), { send: true, here });
    setFindingState(root, findings.map((finding) => finding.id), "sent");
  };
}

const action = "h-7 rounded-lg px-2.5 text-label text-muted-foreground transition-colors row-hover hover:text-foreground";

export function FindingCard({ finding, root, open: startOpen = false, linked = false }: { finding: Finding; root: string; open?: boolean; /** The line number opens the diff. */ linked?: boolean }) {
  const [open, setOpen] = useState(startOpen);
  const fix = useFixFindings(root);
  const done = finding.state !== "open";
  return (
    <article className={cn("px-3 py-2.5", done && "opacity-55")}>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-full items-start gap-2 text-left">
        <span className={cn("mt-[7px] size-1.5 shrink-0 rounded-full", SEVERITY_TONE[finding.severity])} />
        <span className="min-w-0 flex-1 text-body leading-relaxed [overflow-wrap:anywhere]">
          <InlineCode>{finding.title}</InlineCode>
        </span>
        <ChevronRight size={13} className={cn("mt-1 shrink-0 text-faint transition-transform", open && "rotate-90")} />
      </button>
      {open ? (
        <div className="mt-1 pl-3.5">
          {finding.body ? (
            <p className="text-label leading-relaxed whitespace-pre-wrap text-muted-foreground select-text [overflow-wrap:anywhere]">
              <InlineCode>{finding.body}</InlineCode>
            </p>
          ) : null}
          {finding.suggestion ? <pre className="mt-2 overflow-x-auto rounded-lg border border-edge bg-pane px-2.5 py-2 font-mono text-label leading-relaxed select-text">{finding.suggestion}</pre> : null}
          <div className="mt-2 -ml-2.5 flex items-center gap-0.5">
            {finding.state === "sent" ? (
              <span className="px-2.5 text-label text-muted-foreground">Sent to the agent</span>
            ) : finding.state === "dismissed" ? (
              <button type="button" onClick={() => setFindingState(root, [finding.id], "open")} className={action}>
                Restore
              </button>
            ) : (
              <>
                <button type="button" onClick={() => fix([finding])} className={cn(action, "text-foreground")}>
                  Fix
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
