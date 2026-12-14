// "Rewind chat and code": a snapshot of the project's files at the start of
// each Kode turn (Rust checkpoint.rs, a git tree), kept by the id of the
// message that started the turn. Rewinding to that message can put the files
// back as they were before it, whichever agent changed them.
import { invoke } from "@tauri-apps/api/core";

type Checkpoint = { root: string; tree: string; at: number };

export type RestorePlan = { restored: string[]; removed: string[] };

const STORAGE_KEY = "kontinue.kode.checkpoints.v1";
const MAX_ENTRIES = 600;

let byMessage: Record<string, Checkpoint> = (() => {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Record<string, Checkpoint>;
  } catch {
    return {};
  }
})();

function persist() {
  const entries = Object.entries(byMessage).sort((a, b) => a[1].at - b[1].at);
  if (entries.length > MAX_ENTRIES) byMessage = Object.fromEntries(entries.slice(-MAX_ENTRIES));
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(byMessage));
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
  let changed = false;
  for (const id of messageIds) {
    if (byMessage[id]) {
      delete byMessage[id];
      changed = true;
    }
  }
  if (changed) persist();
}
