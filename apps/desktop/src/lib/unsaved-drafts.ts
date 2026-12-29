// Edits you haven't saved, kept on this computer so they are still there after
// the app quits, restarts for an update, or crashes.

import { deviceStore } from "@/lib/device-store";

/** The file as it was on disk when you started changing it. */
export type Base = { mtime_ms: number; size: number };
export type Draft = { text: string; base: Base | null };

const PREFIX = "kontinue.editor.draft:";
/** The browser keeps about 5 MB for the whole app. */
const MAX_LENGTH = 400_000;

const keyOf = (root: string, path: string) => `${PREFIX}${root}/${path}`;

export function keepDraft(root: string, path: string, draft: Draft) {
  if (draft.text.length > MAX_LENGTH) return forgetDraft(root, path);
  try {
    deviceStore.setItem(keyOf(root, path), JSON.stringify(draft));
  } catch {
    // Storage is full: this file's edits last as long as the app is open.
  }
}

export function forgetDraft(root: string, path: string) {
  try {
    deviceStore.removeItem(keyOf(root, path));
  } catch {
    // Nothing was kept.
  }
}

export function readDraft(root: string, path: string): Draft | null {
  try {
    const draft = JSON.parse(deviceStore.getItem(keyOf(root, path)) ?? "null") as Draft | null;
    return typeof draft?.text === "string" ? draft : null;
  } catch {
    return null;
  }
}
