// Typed wrappers around the Rust panel commands (src-tauri/src/panel.rs) and
// the existing project file commands.
import { Channel, invoke } from "@tauri-apps/api/core";

// While the workspace panel is dragged, heavy content (terminal refits, the
// native browser view) waits for the release instead of resizing every frame.
const PANEL_RESIZE_EVENT = "kontinue:panel-resize";
let panelResizing = false;

export const isPanelResizing = () => panelResizing;

export function setPanelResizing(resizing: boolean) {
  panelResizing = resizing;
  window.dispatchEvent(new CustomEvent(PANEL_RESIZE_EVENT, { detail: resizing }));
}

/** Calls `listener(resizing)` when a panel drag starts or ends. */
export function onPanelResize(listener: (resizing: boolean) => void): () => void {
  const handler = (event: Event) => listener((event as CustomEvent<boolean>).detail);
  window.addEventListener(PANEL_RESIZE_EVENT, handler);
  return () => window.removeEventListener(PANEL_RESIZE_EVENT, handler);
}

export type GitFileStatus =
  | "modified"
  | "added"
  | "deleted"
  | "renamed"
  | "untracked";

export type GitFileChange = {
  path: string;
  status: GitFileStatus;
  additions: number;
  deletions: number;
  /** In the index, in the working tree, or (partly staged) both. */
  staged: boolean;
  unstaged: boolean;
  /** Where a renamed file was. */
  oldPath?: string;
};

/** The letter and color a changed file carries. */
export const GIT_MARK: Record<GitFileStatus, { letter: string; tone: string }> = {
  modified: { letter: "M", tone: "text-caution" },
  added: { letter: "A", tone: "text-success" },
  untracked: { letter: "U", tone: "text-success" },
  deleted: { letter: "D", tone: "text-danger" },
  renamed: { letter: "R", tone: "text-live" },
};

export type GitStatus = {
  isRepo: boolean;
  branch: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  files: GitFileChange[];
  additions: number;
  deletions: number;
  remoteUrl: string | null;
};

/** https://github.com/owner/repo for a GitHub remote (ssh or https), else null. */
export function githubWebUrl(remote: string | null): string | null {
  if (!remote) return null;
  const match = remote.trim().match(/github\.com[:/]([^/]+)\/(.+?)(\.git)?$/i);
  return match ? `https://github.com/${match[1]}/${match[2]}` : null;
}

export type FileEntry = { name: string; path: string; is_dir: boolean };

export function gitPush(root: string): Promise<void> {
  return invoke<void>("panel_git_push", { root });
}

export const gitPull = (root: string) => invoke<void>("panel_git_pull", { root });

export const gitStage = (root: string, paths: string[], staged: boolean) => invoke<void>("panel_git_stage", { root, paths, staged });

/** Back to the last commit. The thrown-away version goes to the Trash. */
export const gitDiscard = (root: string, file: GitFileChange) => invoke<void>("panel_git_discard", { root, path: file.path, oldPath: file.oldPath ?? null });

export function gitStatus(root: string): Promise<GitStatus> {
  return invoke<GitStatus>("panel_git_status", { root });
}

export function gitDiff(
  root: string,
  path: string,
  untracked: boolean,
  ignoreWhitespace = false,
): Promise<string> {
  return invoke<string>("panel_git_diff", { root, path, untracked, ignoreWhitespace });
}

export function listDir(root: string, path: string): Promise<FileEntry[]> {
  return invoke<FileEntry[]>("kode_list_dir", { root, path });
}

export function readFile(root: string, path: string): Promise<string> {
  return invoke<string>("kode_read_file", { root, path });
}

export function writeFile(
  root: string,
  path: string,
  content: string,
): Promise<void> {
  return invoke<void>("kode_write_file", { root, path, content });
}

type PtyEvent = { kind: "data"; data: string } | { kind: "exit" };

export async function spawnTerminal(options: {
  cwd: string | null;
  env?: Record<string, string>;
  cols: number;
  rows: number;
  onData: (data: string) => void;
  onExit: () => void;
}): Promise<number> {
  const channel = new Channel<PtyEvent>();
  channel.onmessage = (event) => {
    if (event.kind === "data") options.onData(event.data);
    else options.onExit();
  };
  return invoke<number>("pty_spawn", {
    cwd: options.cwd,
    env: options.env ?? null,
    cols: options.cols,
    rows: options.rows,
    onEvent: channel,
  });
}

export const writeTerminal = (id: number, data: string) =>
  invoke<void>("pty_write", { id, data });

export const resizeTerminal = (id: number, cols: number, rows: number) =>
  invoke<void>("pty_resize", { id, cols, rows });

export const killTerminal = (id: number) => invoke<void>("pty_kill", { id });

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Something went wrong.";
}
