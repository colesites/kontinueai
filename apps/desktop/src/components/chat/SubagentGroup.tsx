// Several agents working for one turn, as one line: "3 agents, 2 working".
// Each has its own line with its status and steps, shown while they work and
// folded away once they are done. Used for Kode's sub-agents and for the ones
// a CLI agent runs inside its turn.

import { ArrowUpRight, Bot, ChevronRight, Square } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { cn } from "@/lib/utils";

export type SubagentStatus = "queued" | "working" | "done" | "error" | "stopped";

export type SubagentItem = {
  key: string;
  label: string;
  /** Model logo; a generic agent icon when absent. */
  icon?: ReactNode;
  status: SubagentStatus;
  /** Latest output or error, one line. */
  detail?: string;
  /** "+12 −3" style change summary. */
  meta?: string;
  onOpen?: () => void;
  onStop?: () => void;
  /** The agent's own steps, shown when its row is expanded. */
  children?: ReactNode;
};

const STATUS_LABEL: Record<SubagentStatus, string> = {
  queued: "Waiting",
  working: "Working",
  done: "Done",
  error: "Failed",
  stopped: "Stopped",
};

const STATUS_TONE: Record<SubagentStatus, string> = {
  queued: "text-faint",
  working: "text-live",
  done: "text-success",
  error: "text-danger",
  stopped: "text-faint",
};

const MAX_STACKED = 3;

function formatElapsed(ms: number) {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes}m ${String(seconds % 60).padStart(2, "0")}s`;
}

/** "3 working, 1 done", or nothing once they all finished well. */
function summary(items: SubagentItem[]) {
  const count = (status: SubagentStatus) => items.filter((item) => item.status === status).length;
  const parts = [
    [count("working"), "working"],
    [count("queued"), "waiting"],
    [count("error"), "failed"],
  ] as const;
  return parts.flatMap(([n, word]) => (n ? [`${n} ${word}`] : [])).join(", ");
}

export function SubagentGroup({ items, startedAt }: { items: SubagentItem[]; startedAt?: number }) {
  const [chosen, setChosen] = useState<boolean | null>(null);
  const running = items.some((item) => item.status === "working" || item.status === "queued");
  const open = chosen ?? running;
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running]);

  if (items.length === 0) return null;
  const detail = summary(items);

  return (
    <div>
      <button type="button" onClick={() => setChosen(!open)} aria-expanded={open} className="flex min-h-6 max-w-full items-center gap-2 text-left text-body text-muted-foreground transition-colors hover:text-foreground">
        <span className="flex shrink-0 items-center gap-1">
          {items.slice(0, MAX_STACKED).map((item) => (
            <span key={item.key} className="grid size-3.5 place-items-center">
              {item.icon ?? <Bot size={14} strokeWidth={1.7} />}
            </span>
          ))}
        </span>
        <span className="truncate">
          {items.length} agent{items.length === 1 ? "" : "s"}
          {detail ? <span className={cn(running && "text-live")}>, {detail}</span> : null}
        </span>
        {startedAt && running ? <span className="tnum shrink-0 text-label text-faint">{formatElapsed(now - startedAt)}</span> : null}
        <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />
      </button>
      {open ? (
        <div className="mt-1.5 overflow-hidden rounded-xl border border-edge">
          {items.map((item) => (
            <SubagentRow key={item.key} item={item} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function SubagentRow({ item }: { item: SubagentItem }) {
  const [open, setOpen] = useState(false);
  const expandable = Boolean(item.children);
  const going = item.status === "working" || item.status === "queued";
  return (
    <div className="border-t border-edge first:border-t-0">
      <div className="flex h-9 min-w-0 items-center gap-1 pr-1.5 pl-3">
        <button type="button" disabled={!expandable} aria-expanded={expandable ? open : undefined} onClick={() => setOpen((value) => !value)} className="flex h-full min-w-0 flex-1 items-center gap-2.5 text-left text-body">
          <span className="grid size-4 shrink-0 place-items-center">{item.icon ?? <Bot size={13} strokeWidth={1.7} className="text-muted-foreground" />}</span>
          <span className="max-w-[70%] shrink-0 truncate">{item.label}</span>
          <span className="min-w-0 flex-1 truncate text-label text-faint">{item.detail}</span>
          {item.meta ? <span className="tnum shrink-0 text-label text-muted-foreground">{item.meta}</span> : null}
          <span className={cn("shrink-0 text-label", STATUS_TONE[item.status])}>{STATUS_LABEL[item.status]}</span>
          {expandable ? <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} /> : null}
        </button>
        {item.onStop && going ? (
          <button type="button" title="Stop" aria-label={`Stop ${item.label}`} onClick={item.onStop} className="grid size-6 shrink-0 place-items-center rounded-md text-faint row-hover hover:text-foreground">
            <Square size={10} />
          </button>
        ) : null}
        {item.onOpen ? (
          <button type="button" title="Open its thread" aria-label={`Open ${item.label}'s thread`} onClick={item.onOpen} className="grid size-6 shrink-0 place-items-center rounded-md text-faint row-hover hover:text-foreground">
            <ArrowUpRight size={13} strokeWidth={1.7} />
          </button>
        ) : null}
      </div>
      {open && item.children ? <div className="border-t border-edge px-3 py-2.5">{item.children}</div> : null}
    </div>
  );
}
