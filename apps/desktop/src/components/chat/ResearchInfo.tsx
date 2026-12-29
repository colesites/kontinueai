// How an answer was researched: its sources, and a report still on its way.

import { RESEARCH_KIND_LABEL, type ResearchKind, sourceHost, type WebSource } from "@repo/core/web-research";
import { useMutation } from "convex/react";
import { ChevronDown, Globe, Loader2, Telescope } from "lucide-react";
import { useEffect, useState } from "react";
import { openExternal, PillButton } from "@/components/settings/settings-ui";
import { formatElapsed } from "@/lib/kode-attention";
import { cn } from "@/lib/utils";
import { type ResearchRun, webResearchApi } from "@/lib/web-research";

const SHOWN = 6;

export function ResearchSources({ kind, sources }: { kind: ResearchKind; sources: WebSource[] }) {
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState(false);
  const Icon = kind === "search" ? Globe : Telescope;
  if (!sources.length) return null;
  return (
    <div className="mt-3 border-t border-edge pt-2 text-label">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-6 items-center gap-2 text-muted-foreground transition-colors hover:text-foreground">
        <Icon size={13} strokeWidth={1.6} className="shrink-0" />
        <span className="font-medium">{RESEARCH_KIND_LABEL[kind]}</span>
        <span className="tnum">
          {sources.length} {sources.length === 1 ? "source" : "sources"}
        </span>
        <ChevronDown size={12} className={cn("shrink-0 transition-transform", open && "rotate-180")} />
      </button>
      {open ? (
        <ol className="mt-1.5">
          {(all ? sources : sources.slice(0, SHOWN)).map((source, index) => (
            <li key={source.url}>
              <button type="button" title={source.url} onClick={() => openExternal(source.url)} className="-mx-2 flex w-[calc(100%+1rem)] gap-2.5 rounded-lg px-2 py-1.5 text-left row-hover">
                <span className="tnum w-4 shrink-0 text-right text-faint">{index + 1}</span>
                <span className="min-w-0">
                  <span className="block truncate font-medium text-foreground">{source.title}</span>
                  <span className="block truncate text-muted-foreground">{sourceHost(source.url)}</span>
                  {source.snippet ? <span className="mt-0.5 line-clamp-2 leading-relaxed text-muted-foreground">{source.snippet}</span> : null}
                </span>
              </button>
            </li>
          ))}
          {sources.length > SHOWN && !all ? (
            <li>
              <button type="button" onClick={() => setAll(true)} className="py-1 pl-6.5 text-muted-foreground hover:text-foreground">
                Show all {sources.length}
              </button>
            </li>
          ) : null}
        </ol>
      ) : null}
    </div>
  );
}

/** A deep research report on its way, or one that didn't make it. */
export function ResearchRunCard({ run, onRetry }: { run: ResearchRun; onRetry: () => Promise<void> }) {
  const cancel = useMutation(webResearchApi.webResearchRuns.cancel);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [, tick] = useState(0);
  const active = run.status === "queued" || run.status === "running";
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => tick((count) => count + 1), 1000);
    return () => clearInterval(timer);
  }, [active]);

  const act = async () => {
    setBusy(true);
    setError(null);
    try {
      if (active) await cancel({ runId: run._id });
      else await onRetry();
    } catch (cause) {
      setError(active ? "Couldn't stop the research. Try again." : cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div role="status" className="flex items-center gap-3 rounded-2xl border border-edge px-4 py-3">
      {active ? <Loader2 size={15} className="shrink-0 animate-spin text-muted-foreground" /> : <Telescope size={15} strokeWidth={1.6} className="shrink-0 text-muted-foreground" />}
      <div className="min-w-0 flex-1">
        <p className="text-body font-medium">{active ? "Researching" : run.status === "cancelled" ? "Research stopped" : "Research didn't finish"}</p>
        <p className="tnum text-label text-muted-foreground">
          {error ??
            (active
              ? `${formatElapsed(Math.max(1000, Date.now() - run.createdAt))}${run.searches ? `, ${run.searches} searches` : ""}. You can leave this chat.`
              : run.status === "cancelled"
                ? "The report still counts towards this month."
                : "It wasn't counted towards this month.")}
        </p>
      </div>
      <PillButton disabled={busy} onClick={() => void act()}>
        {active ? "Stop" : "Try again"}
      </PillButton>
    </div>
  );
}
