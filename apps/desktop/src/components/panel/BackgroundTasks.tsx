// Right panel: the dev servers and background commands the agent started in
// this chat (src-tauri/src/bg_tasks.rs), like Claude Code's Servers /
// Background tasks. Click one to see its latest output; ■ stops it. Servers
// that Claude Code, Codex or an ACP agent started themselves are found by port
// (any process listening from inside the project folder) and listed too.

import { Check, ChevronRight, Server, Square, SquareTerminal, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { cn } from "@/lib/utils";
import { Group, LineButton, SmallButton } from "./environment-ui";

export type BackgroundTask = {
  id: string;
  command: string;
  name: string | null;
  status: "running" | "exited" | "stopped" | "failed";
  port: number | null;
  exitCode: number | null;
  startedAt: number;
  endedAt: number | null;
};

/** "2h 47m", "5m", "12s". */
export function elapsed(from: number, to: number = Date.now()): string {
  const seconds = Math.max(0, Math.round((to - from) / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h ${minutes % 60}m`;
}

/** A server some other agent (or you) started in this project, found by its port. */
export type DetectedServer = { pid: number; port: number; command: string; /** Project folder it runs in. */ root: string };

/** Detected servers Kode isn't already tracking (same port = same server). */
export function untrackedServers(detected: DetectedServer[], tracked: BackgroundTask[]): DetectedServer[] {
  const ports = new Set(tracked.filter((t) => t.status === "running" && t.port).map((t) => t.port));
  return detected.filter((server) => !ports.has(server.port));
}

/** "node /…/node_modules/.bin/vite --port 3210" → "vite --port 3210". */
export function shortCommand(command: string): string {
  const parts = command.trim().split(/\s+/);
  const skip = /(^|\/)(node|bun|deno|python3?|ruby|sh|bash|zsh)$/;
  // Drop the runtime only in front of a script path ("node /…/vite"), not "bun run dev".
  const start = parts.length > 1 && skip.test(parts[0]) && parts[1].includes("/") && !parts[1].startsWith("-") ? 1 : 0;
  return parts
    .slice(start)
    .map((part, i) => (i === 0 ? part.replace(/^.*\//, "") : part))
    .join(" ")
    .slice(0, 80);
}

export function useDetectedServers(root: string | null, everyMs = 5_000) {
  const [servers, setServers] = useState<DetectedServer[]>([]);
  const refresh = useCallback(async () => {
    if (!root) return setServers([]);
    try {
      const next = await invoke<DetectedServer[]>("kode_detect_servers", { root });
      setServers((current) => (JSON.stringify(current) === JSON.stringify(next) ? current : next));
    } catch {
      setServers((current) => (current.length ? [] : current));
    }
  }, [root]);
  useEffect(() => {
    void refresh();
    // Scanning ports costs more than reading Kode's own list, so it is slower.
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, everyMs);
    return () => window.clearInterval(timer);
  }, [refresh, everyMs]);
  return { servers, refresh };
}

export function splitTasks(tasks: BackgroundTask[]) {
  const running = tasks.filter((task) => task.status === "running");
  return {
    servers: running.filter((task) => task.port),
    jobs: running.filter((task) => !task.port),
    finished: tasks.filter((task) => task.status !== "running"),
  };
}

export function useBackgroundTasks(chatId: string | null) {
  const [tasks, setTasks] = useState<BackgroundTask[]>([]);
  const refresh = useCallback(async () => {
    if (!chatId) return setTasks([]);
    try {
      const next = await invoke<BackgroundTask[]>("kode_bg_list", { chatId });
      // Polled every 2s: only re-render when something actually changed.
      setTasks((current) => (JSON.stringify(current) === JSON.stringify(next) ? current : next));
    } catch {
      setTasks((current) => (current.length ? [] : current));
    }
  }, [chatId]);
  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 2_000);
    return () => window.clearInterval(timer);
  }, [refresh]);
  return { tasks, refresh };
}

function Address({ port }: { port: number }) {
  return (
    <button type="button" onClick={() => void openUrl(`http://localhost:${port}`)} title="Open in your browser" className="tnum shrink-0 text-label text-muted-foreground hover:text-foreground hover:underline">
      :{port}
    </button>
  );
}

const row = "flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-body";

function TaskRow({ task, onStop, icon }: { task: BackgroundTask; onStop?: () => void; icon: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  const [output, setOutput] = useState("");
  useEffect(() => {
    if (!open) return;
    let active = true;
    const load = () =>
      void invoke<string>("kode_bg_output", { id: task.id, maxChars: 6_000 })
        .then((text) => active && setOutput(text))
        .catch(() => {});
    load();
    const timer = window.setInterval(load, 1_500);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [open, task.id]);
  const label = task.name ?? task.command;
  return (
    <div>
      <div className={cn(row, "row-hover")}>
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} title={task.command} className="flex min-w-0 flex-1 items-center gap-2.5 text-left">
          <span className="grid size-4 shrink-0 place-items-center text-muted-foreground">{icon}</span>
          <span className="min-w-0 flex-1 truncate">{label}</span>
        </button>
        {task.port ? (
          <Address port={task.port} />
        ) : (
          <span className="tnum shrink-0 text-label text-muted-foreground">{task.status === "running" ? elapsed(task.startedAt) : task.status === "exited" ? "done" : task.status}</span>
        )}
        {onStop ? (
          <SmallButton label={`Stop ${label}`} onClick={onStop} className="-mr-1">
            <Square size={9} fill="currentColor" />
          </SmallButton>
        ) : null}
      </div>
      {open ? (
        <pre className="mx-1 my-1 max-h-56 overflow-auto rounded-xl border border-edge bg-raised px-2.5 py-2 font-mono text-caption leading-[1.55] break-all whitespace-pre-wrap text-muted-foreground select-text">
          <span className="text-faint">$ {task.command}</span>
          {output ? `\n${output.trimEnd()}` : "\nNo output yet"}
        </pre>
      ) : null}
    </div>
  );
}

function DetectedServerRow({ server, onStop }: { server: DetectedServer; onStop: () => void }) {
  const label = shortCommand(server.command) || `Process ${server.pid}`;
  return (
    <div className={row}>
      <span className="grid size-4 shrink-0 place-items-center text-muted-foreground">
        <Server size={13} strokeWidth={1.7} />
      </span>
      <span title={server.command} className="min-w-0 flex-1 truncate">
        {label}
      </span>
      <Address port={server.port} />
      <SmallButton label={`Stop ${label}`} onClick={onStop} className="-mr-1">
        <Square size={9} fill="currentColor" />
      </SmallButton>
    </div>
  );
}

export function BackgroundTasksSections({ chatId, root = null }: { chatId: string | null; /** Project folder: also lists servers other agents started there. */ root?: string | null }) {
  const { tasks, refresh } = useBackgroundTasks(chatId);
  const detected = useDetectedServers(root);
  const [showFinished, setShowFinished] = useState(false);
  const { servers, jobs, finished } = splitTasks(tasks);
  const others = untrackedServers(detected.servers, tasks);
  const stop = (id: string) => void invoke("kode_bg_stop", { id }).then(refresh, refresh);
  const stopDetected = (pid: number) => void invoke("kode_stop_detected_server", { root, pid }).then(detected.refresh, detected.refresh);
  return (
    <>
      {servers.length || others.length ? (
        <Group title="Servers">
          {servers.map((task) => (
            <TaskRow key={task.id} task={task} icon={<Server size={13} strokeWidth={1.7} />} onStop={() => stop(task.id)} />
          ))}
          {others.map((server) => (
            <DetectedServerRow key={server.pid} server={server} onStop={() => stopDetected(server.pid)} />
          ))}
        </Group>
      ) : null}
      {jobs.length || finished.length ? (
        <Group title="Background tasks">
          {jobs.map((task) => (
            <TaskRow key={task.id} task={task} icon={<SquareTerminal size={14} strokeWidth={1.6} />} onStop={() => stop(task.id)} />
          ))}
          {finished.length ? (
            <LineButton icon={<Check size={14} />} aria-expanded={showFinished} onClick={() => setShowFinished(!showFinished)} end={<ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", showFinished && "rotate-90")} />}>
              {finished.length} finished
            </LineButton>
          ) : null}
          {showFinished ? finished.map((task) => <TaskRow key={task.id} task={task} icon={task.status === "failed" ? <X size={14} className="text-danger" /> : <SquareTerminal size={14} strokeWidth={1.6} />} />) : null}
        </Group>
      ) : null}
    </>
  );
}
