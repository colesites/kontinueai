// "Rewind chat and code": a snapshot of the project's files at the start of
// each Kode turn (Rust checkpoint.rs, a git tree), kept by the id of the
// message that started the turn. Rewinding to that message can put the files
// back as they were before it, whichever agent changed them.
import { deviceStore } from "@/lib/device-store";
import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

export type TurnChange = { path: string; additions: number; deletions: number };
type Checkpoint = { root: string; tree: string; at: number; /** What the turn changed, once it ended. */ changes?: TurnChange[] };

export type RestorePlan = { restored: string[]; removed: string[] };

const STORAGE_KEY = "kontinue.kode.checkpoints.v1";
const MAX_ENTRIES = 600;

let byMessage: Record<string, Checkpoint> = (() => {
  try {
    return JSON.parse(deviceStore.getItem(STORAGE_KEY) ?? "{}") as Record<string, Checkpoint>;
  } catch {
    return {};
  }
})();

const listeners = new Set<() => void>();
const MAX_CHANGES = 200;

function persist() {
  for (const listener of listeners) listener();
  const entries = Object.entries(byMessage).sort((a, b) => a[1].at - b[1].at);
  if (entries.length > MAX_ENTRIES) byMessage = Object.fromEntries(entries.slice(-MAX_ENTRIES));
  try {
    deviceStore.setItem(STORAGE_KEY, JSON.stringify(byMessage));
  } catch {
    // Kept for this session only.
  }
}

/** Snapshot `root` now and keep it for the turn `messageId` starts. Never throws. */
export async function recordTurnCheckpoint(messageId: string | null, root: string | null): Promise<void> {
  if (!messageId || !root) return;
  try {
    const tree = await invoke<string | null>("kode_checkpoint_create", { root });
    if (!tree) return;
    byMessage = { ...byMessage, [messageId]: { root, tree, at: Date.now() } };
    persist();
  } catch {
    // Not a git repo, or git missing: rewind stays chat-only.
  }
}

const finished = new Set<(root: string) => void>();

/** Called with the project whenever a turn that changed files ends. */
export function onTurnChanged(listener: (root: string) => void): () => void {
  finished.add(listener);
  return () => {
    finished.delete(listener);
  };
}

/** Keep what changed since `messageId` was sent, now that its turn is over. Never throws. */
export async function recordTurnChanges(messageId: string | null): Promise<void> {
  const checkpoint = messageId ? byMessage[messageId] : undefined;
  if (!messageId || !checkpoint) return;
  try {
    const changes = await invoke<TurnChange[]>("kode_checkpoint_changes", { root: checkpoint.root, tree: checkpoint.tree });
    if (!changes.length || !byMessage[messageId]) return;
    byMessage = { ...byMessage, [messageId]: { ...checkpoint, changes: changes.slice(0, MAX_CHANGES) } };
    persist();
    for (const listener of finished) listener(checkpoint.root);
  } catch {
    // The card under the reply just doesn't show.
  }
}

/** Every kept checkpoint by the message that started its turn. */
export function useCheckpoints(): Record<string, Checkpoint> {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => byMessage,
  );
}

export function hasCheckpoint(messageId: string): boolean {
  return Boolean(byMessage[messageId]);
}

/** What rewinding the code to before `messageId` would change. */
export async function previewRestore(messageId: string): Promise<RestorePlan | null> {
  const checkpoint = byMessage[messageId];
  if (!checkpoint) return null;
  return invoke<RestorePlan>("kode_checkpoint_restore", { root: checkpoint.root, tree: checkpoint.tree, dryRun: true });
}

export async function restoreCheckpoint(messageId: string): Promise<RestorePlan> {
  const checkpoint = byMessage[messageId];
  if (!checkpoint) throw new Error("No checkpoint for this message.");
  return invoke<RestorePlan>("kode_checkpoint_restore", { root: checkpoint.root, tree: checkpoint.tree, dryRun: false });
}

export function forgetCheckpoints(messageIds: string[]) {
  const kept = Object.entries(byMessage).filter(([id]) => !messageIds.includes(id));
  if (kept.length === Object.keys(byMessage).length) return;
  byMessage = Object.fromEntries(kept);
  persist();
}
