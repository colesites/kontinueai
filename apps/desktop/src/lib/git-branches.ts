// The branch each folder is on, and its other branches. One copy per folder,
// shared by every place that shows it, so they can't disagree. It is read again
// whenever git moves to another branch: here, by an agent, or in a terminal.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useSyncExternalStore } from "react";
import { onProjectChanged } from "./project-watch";

export type Branches = {
  isRepo: boolean;
  current: string | null;
  branches: string[];
  uncommitted: number;
  /** Branches open in another worktree (a separate folder). */
  worktrees: { branch: string; path: string }[];
};

type Snapshot = { branches: Branches | null; error: string | null };
type Entry = { snapshot: Snapshot; listeners: Set<() => void>; sequence: number };

const EMPTY: Snapshot = { branches: null, error: null };
const entries = new Map<string, Entry>();

function entryFor(root: string): Entry {
  let entry = entries.get(root);
  if (!entry) entries.set(root, (entry = { snapshot: EMPTY, listeners: new Set(), sequence: 0 }));
  return entry;
}

async function read(root: string) {
  const entry = entryFor(root);
  // A slow answer from before a checkout must not replace a newer one.
  const turn = ++entry.sequence;
  let next: Snapshot;
  try {
    next = { branches: await invoke<Branches>("panel_git_branches", { root }), error: null };
  } catch (error) {
    next = { branches: entry.snapshot.branches, error: typeof error === "string" ? error : error instanceof Error ? error.message : "Something went wrong." };
  }
  if (turn !== entry.sequence || JSON.stringify(next) === JSON.stringify(entry.snapshot)) return;
  entry.snapshot = next;
  for (const listener of entry.listeners) listener();
}

function readShown() {
  for (const [root, entry] of entries) if (entry.listeners.size) void read(root);
}

onProjectChanged((change) => {
  if (change.head && entryFor(change.root).listeners.size) void read(change.root);
});
// Folders that aren't being watched catch up when you come back to the app.
if (typeof window !== "undefined") window.addEventListener("focus", readShown);

export function useBranches(root: string | null) {
  const snapshot = useSyncExternalStore(
    useCallback(
      (listener) => {
        if (!root) return () => {};
        const { listeners } = entryFor(root);
        listeners.add(listener);
        return () => {
          listeners.delete(listener);
        };
      },
      [root],
    ),
    () => (root ? entryFor(root).snapshot : EMPTY),
  );
  const reload = useCallback(async () => {
    if (root) await read(root);
  }, [root]);
  useEffect(() => void reload(), [reload]);
  return { ...snapshot, reload };
}
