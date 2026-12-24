// Opens a tab of the workspace panel from anywhere: the status bar, the file
// card under a reply, the + menu.

import type { PanelTab } from "@/components/panel/WorkspacePanel";

/** "terminal" is the one along the bottom of the window. */
export type PanelRequest = { tab: PanelTab | "terminal"; /** The address to open in the browser. */ path?: string };

const listeners = new Set<(request: PanelRequest) => void>();

export function openPanel(tab: PanelRequest["tab"], path?: string) {
  for (const listener of listeners) listener({ tab, path });
}

export function onOpenPanel(listener: (request: PanelRequest) => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** A project file or folder being dragged, by its path in the project. */
export const FILE_DRAG_TYPE = "application/x-kode-file";

// Hands a project file or folder to the message box in front.
const attachListeners = new Set<(path: string, isDir: boolean) => void>();

export function attachFile(path: string, isDir: boolean) {
  for (const listener of attachListeners) listener(path, isDir);
}

export function onAttachFile(listener: (path: string, isDir: boolean) => void): () => void {
  attachListeners.add(listener);
  return () => {
    attachListeners.delete(listener);
  };
}

// Opening or starting a thread puts the cursor in its message box, which may
// only appear a moment later.
const boxes = new Set<() => boolean>();
let boxWanted = 0;

function offerFocus() {
  if (Date.now() - boxWanted > 1500) return;
  for (const take of boxes) {
    if (!take()) continue;
    boxWanted = 0;
    return;
  }
}

export function focusMessageBox() {
  boxWanted = Date.now();
  // After a closing menu or dialog has handed focus back.
  window.setTimeout(offerFocus, 40);
}

/** `take` puts the cursor in this message box; false while it isn't on screen. */
export function onFocusMessageBox(take: () => boolean): () => void {
  boxes.add(take);
  offerFocus();
  return () => {
    boxes.delete(take);
  };
}

// Diffs open as a tab in the main area. No path shows every changed file.
const diffListeners = new Set<(path: string | null) => void>();

export function openDiff(path: string | null) {
  for (const listener of diffListeners) listener(path);
}

export function onOpenDiff(listener: (path: string | null) => void): () => void {
  diffListeners.add(listener);
  return () => {
    diffListeners.delete(listener);
  };
}

// Runs a command in a new shell of the terminal along the bottom.
export type TerminalRun = { name: string; command: string };
const runListeners = new Set<(run: TerminalRun) => void>();

export function runInTerminal(run: TerminalRun) {
  for (const listener of runListeners) listener(run);
}

export function onRunInTerminal(listener: (run: TerminalRun) => void): () => void {
  runListeners.add(listener);
  return () => {
    runListeners.delete(listener);
  };
}
