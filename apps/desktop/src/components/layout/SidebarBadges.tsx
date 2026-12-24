// Counts shown on the rail: tasks due, assistant items, and threads that need you.

import { Component, type ReactNode, useMemo } from "react";
import { useConvexAuth, useQuery } from "convex/react";
import { assistantApi, tasksApi } from "@/lib/convex-api";
import { useQueue } from "@/lib/kode-attention";
import { useNotices } from "@/lib/kode-notify";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { bucketFor } from "@/lib/tasks";
import { cn } from "@/lib/utils";

/** A badge is never worth crashing the window over (for example a backend that
 * doesn't have the assistant yet): on error it just hides. */
export class QuietBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error: unknown) {
    console.warn("[rail] badge hidden after error", error);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

function Count({ count, label, urgent }: { count: number; label: string; urgent?: boolean }) {
  if (count === 0) return null;
  return (
    <span
      title={label}
      aria-label={label}
      className={cn(
        "tnum absolute top-0 -right-0.5 grid h-3.5 min-w-3.5 place-items-center rounded-full px-1 text-[9px] leading-none font-bold ring-2 ring-chrome",
        urgent ? "bg-caution text-pane" : "bg-foreground text-pane",
      )}
    >
      {count > 9 ? "9+" : count}
    </span>
  );
}

export function AssistantCount() {
  const { isAuthenticated } = useConvexAuth();
  const count = useQuery(assistantApi.assistant.attentionCount, isAuthenticated ? {} : "skip") ?? 0;
  return <Count count={count} label={`${count} new in Assistant`} />;
}

export function TaskCount() {
  const tasks = useQuery(tasksApi.tasks.listTasks, {});
  const { overdue, today } = useMemo(() => {
    let overdue = 0;
    let today = 0;
    for (const task of tasks ?? []) {
      const bucket = bucketFor(task);
      if (bucket === "overdue") overdue += 1;
      else if (bucket === "today") today += 1;
    }
    return { overdue, today };
  }, [tasks]);
  const label = overdue > 0 ? `${overdue} overdue${today ? `, ${today} due today` : ""}` : `${today} due today`;
  return <Count count={overdue + today} label={label} urgent={overdue > 0} />;
}

export function KodeCount() {
  const { kodeChats } = useKodeWorkspace();
  const queue = useQueue(kodeChats);
  const needs = queue.filter((item) => item.attention === "needs").length;
  if (needs > 0) return <Count count={needs} label={`${needs} waiting for your answer`} urgent />;
  if (queue.some((item) => item.attention === "working")) {
    return <span title="Agents are working" aria-label="Agents are working" className="absolute top-1 right-1 size-1.5 rounded-full bg-live ring-2 ring-chrome" />;
  }
  return null;
}

export function NoticeDot() {
  const unread = useNotices().filter((item) => !item.read).length;
  if (unread === 0) return null;
  return <span title={`${unread} new`} aria-label={`${unread} new`} className="absolute top-1 right-1 size-1.5 rounded-full bg-live ring-2 ring-chrome" />;
}
