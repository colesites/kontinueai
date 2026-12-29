// Settings → Storage cleanup rules: remove worktrees Kode no longer needs and
// old saved attachments. Rust applies them, on its own and from "Delete now"
// (src-tauri/src/cleanup.rs).

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { deviceStore, onDeviceChange } from "@/lib/device-store";
import { getSettings, type AppSettings } from "./app-settings";

export type Worktree = {
  path: string;
  repo: string;
  branch: string;
  bytes: number;
  changes: number;
  modified: number;
  ahead: number | null;
  unpushed: number | null;
  defaultBranch: string | null;
};

export type CleanupEntry = { path: string; branch: string; reason: string; bytes: number };
export type CleanupRun = {
  at: number;
  removed: CleanupEntry[];
  kept: CleanupEntry[];
  attachments: { removed: number; bytes: number };
  errors: string[];
};

const LAST_RUN_KEY = "kode.cleanup.last-run";

export function cleanupEnabled(s: AppSettings): boolean {
  return s.cleanupDeletedThreads || s.cleanupInactiveDays > 0 || s.cleanupMerged || s.cleanupUnchanged || s.cleanupAttachmentsDays > 0;
}

function load(): CleanupRun | null {
  try {
    return JSON.parse(deviceStore.getItem(LAST_RUN_KEY) ?? "null") as CleanupRun | null;
  } catch {
    return null;
  }
}

// Last run, shown under "Delete now".
let lastRun = load();
const listeners = new Set<() => void>();
onDeviceChange(LAST_RUN_KEY, () => {
  lastRun = load();
  for (const listener of listeners) listener();
});

export function useLastCleanup(): CleanupRun | null {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => lastRun,
  );
}

export function listWorktrees(): Promise<Worktree[]> {
  return invoke<Worktree[]>("settings_list_worktrees", { location: getSettings().worktreeLocation.trim() || null });
}

export const runCleanup = () => invoke<CleanupRun>("cleanup_run");
