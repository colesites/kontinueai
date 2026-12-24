// Install, update and sign in: runs the agent's own command and shows what it
// prints.

import { Check, ExternalLink, Loader2, X } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useMemo, useRef, useState } from "react";
import { type CliTask, type ProviderInstance, startCliTask } from "@/lib/kode-cli";

export type TaskState = { label: string; lines: string[]; running: boolean; result?: { ok: boolean; text: string }; cancel?: () => void };
export type RunTask = (instance: ProviderInstance, task: CliTask, label: string) => Promise<void>;

/** Tasks by agent id. A finished one tidies itself away, a failed one stays. */
export function useAgentTasks() {
  const [tasks, setTasks] = useState<Record<string, TaskState>>({});
  const dismiss = (id: string, onlyIfDone = false) =>
    setTasks((all) => {
      const task = all[id];
      if (!task || task.running || (onlyIfDone && !task.result?.ok)) return all;
      const { [id]: _gone, ...rest } = all;
      return rest;
    });
  const run: RunTask = async (instance, task, label) => {
    const { id } = instance;
    const handle = startCliTask(instance, task, (line) => setTasks((all) => (all[id] ? { ...all, [id]: { ...all[id], lines: [...all[id].lines, line].slice(-200) } } : all)));
    setTasks((all) => ({ ...all, [id]: { label, lines: [], running: true, cancel: handle.cancel } }));
    const result = await handle.done.then(
      (done) => ({ ok: done.success, text: done.stopped ? "Stopped" : done.success ? "Done" : "It didn't finish" }),
      (error: unknown) => ({ ok: false, text: error instanceof Error ? error.message : String(error) }),
    );
    setTasks((all) => ({ ...all, [id]: { ...all[id], running: false, result, cancel: undefined } }));
    if (result.ok) window.setTimeout(() => dismiss(id, true), 4000);
  };
  return { tasks, run, dismiss };
}

const URL_PATTERN = /https?:\/\/[^\s"'<>]+/;
const small = "h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground";

export function AgentTask({ task, onDismiss }: { task: TaskState; onDismiss: () => void }) {
  const output = useRef<HTMLPreElement>(null);
  const [open, setOpen] = useState(true);
  useEffect(() => {
    if (task.result) setOpen(!task.result.ok);
  }, [task.result]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follows new lines
  useEffect(() => {
    output.current?.scrollTo({ top: output.current.scrollHeight });
  }, [task.lines.length, open]);
  const link = useMemo(() => task.lines.map((line) => line.match(URL_PATTERN)?.[0]).findLast(Boolean), [task.lines]);
  return (
    <div className="rounded-xl border border-edge bg-pane">
      <div className="flex h-10 items-center gap-2.5 pr-1.5 pl-3 text-body">
        {task.running ? <Loader2 size={14} className="shrink-0 animate-spin text-live" /> : task.result?.ok ? <Check size={14} className="shrink-0 text-success" /> : <X size={14} className="shrink-0 text-danger" />}
        <span className="min-w-0 flex-1 truncate">
          {task.label}
          {task.result ? <span className="ml-2 text-label text-muted-foreground">{task.result.text}</span> : null}
        </span>
        {link && task.running ? (
          <button type="button" onClick={() => void openUrl(link)} className="btn-quiet flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label">
            Open link <ExternalLink size={11} />
          </button>
        ) : null}
        {task.running && task.cancel ? (
          <button type="button" onClick={task.cancel} className={small}>
            Stop
          </button>
        ) : null}
        {!task.running && task.lines.length ? (
          <button type="button" onClick={() => setOpen(!open)} className={small}>
            {open ? "Hide output" : "Show output"}
          </button>
        ) : null}
        {!task.running ? (
          <button type="button" aria-label="Close" onClick={onDismiss} className="grid size-7 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
            <X size={13} />
          </button>
        ) : null}
      </div>
      {open && task.lines.length ? (
        <pre ref={output} className="max-h-44 overflow-auto border-t border-edge px-3 py-2.5 font-mono text-caption leading-relaxed whitespace-pre-wrap text-muted-foreground select-text">
          {task.lines.join("\n")}
        </pre>
      ) : null}
    </div>
  );
}
