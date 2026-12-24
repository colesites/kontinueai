// The agent's plan, right above the composer while it works through it.

import { ChevronDown, X } from "lucide-react";
import { useEffect, useState } from "react";
import type { KodeTodo } from "@/lib/kode-tools";
import { cn } from "@/lib/utils";
import { TodoList, TodoMark } from "./TodoList";

export function TodoDock({ todos, running, planKey, compact = false }: { todos: KodeTodo[]; running: boolean; planKey: string; /** A question or approval is waiting: stay on one line. */ compact?: boolean }) {
  const done = todos.filter((todo) => todo.status === "completed").length;
  const left = todos.some((todo) => todo.status === "in_progress" || todo.status === "pending");
  const current = todos.find((todo) => todo.status === "in_progress") ?? todos.find((todo) => todo.status === "pending");
  const [open, setOpen] = useState(running);
  const [hidden, setHidden] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new plan shows again
  useEffect(() => setHidden(false), [planKey]);
  useEffect(() => setOpen(running), [running]);
  // A finished plan is history; the reply says how it went.
  if (!current || !left || hidden) return null;
  const expanded = open && !compact;
  return (
    <div className="pointer-events-auto mb-2 w-full overflow-hidden rounded-2xl border border-edge bg-raised">
      <div className="flex h-9 items-center gap-2 pr-2 pl-3.5 text-body">
        <button type="button" aria-expanded={expanded} onClick={() => setOpen(!open)} className="flex min-w-0 flex-1 items-center gap-2 text-left">
          <TodoMark status={current.status} active={running} />
          <span className="min-w-0 truncate">{expanded ? "Plan" : current.title}</span>
          <span className="tnum shrink-0 text-label text-faint">
            {done} of {todos.length}
          </span>
          <ChevronDown size={13} className={cn("ml-auto shrink-0 text-faint transition-transform", !expanded && "rotate-180")} />
        </button>
        {!running ? (
          <button type="button" onClick={() => setHidden(true)} aria-label="Hide plan" title="Hide plan" className="grid size-6 shrink-0 place-items-center rounded-md text-faint row-hover hover:text-foreground">
            <X size={12} />
          </button>
        ) : null}
      </div>
      {expanded ? (
        <div className="max-h-52 overflow-y-auto border-t border-edge px-3.5 py-2.5">
          <TodoList todos={todos} running={running} />
        </div>
      ) : null}
    </div>
  );
}
