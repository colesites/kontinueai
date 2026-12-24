import { Check, ChevronRight, ListChecks, Loader2, Minus } from "lucide-react";
import { useState } from "react";
import type { KodeTodo } from "@/lib/kode-tools";
import { cn } from "@/lib/utils";

export function TodoMark({ status, active = false }: { status: KodeTodo["status"]; active?: boolean }) {
  const size = "size-3.5 shrink-0";
  if (status === "completed") return <Check className={cn(size, "text-success")} strokeWidth={2.4} />;
  if (status === "cancelled") return <Minus className={cn(size, "text-faint")} />;
  // The step being worked on spins while the agent runs.
  if (status === "in_progress") return active ? <Loader2 className={cn(size, "animate-spin text-live")} /> : <span className={cn(size, "rounded-full border-[3px] border-muted-foreground")} />;
  return <span className={cn(size, "rounded-full border border-edge-strong")} />;
}

export function TodoList({ todos, running = false }: { todos: KodeTodo[]; running?: boolean }) {
  return (
    <ul className="flex flex-col gap-1.5">
      {todos.map((todo, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: two steps can share a title
        <li key={`${index}:${todo.title}`} className="flex items-start gap-2.5 text-body leading-5">
          <span className="flex h-5 items-center">
            <TodoMark status={todo.status} active={running} />
          </span>
          <span className={cn("min-w-0", todo.status === "in_progress" ? "text-foreground" : todo.status === "pending" ? "text-muted-foreground" : "text-faint", todo.status === "cancelled" && "line-through")}>{todo.title}</span>
        </li>
      ))}
    </ul>
  );
}

/** One line inside a reply; the live plan is above the composer. */
export function TodoSummary({ todos }: { todos: KodeTodo[] }) {
  const [open, setOpen] = useState(false);
  if (todos.length === 0) return null;
  const done = todos.filter((todo) => todo.status === "completed").length;
  return (
    <div className="mb-1">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-h-6 items-center gap-2 text-body text-muted-foreground transition-colors hover:text-foreground">
        <ListChecks size={14} strokeWidth={1.6} className="shrink-0" />
        {done === todos.length ? `Finished all ${todos.length} steps of the plan` : `Finished ${done} of ${todos.length} steps of the plan`}
        <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />
      </button>
      {open ? (
        <div className="mt-1 mb-2 ml-[22px]">
          <TodoList todos={todos} />
        </div>
      ) : null}
    </div>
  );
}
