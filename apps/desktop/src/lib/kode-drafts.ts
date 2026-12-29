// Composer drafts per thread. The chat input stays mounted when you switch
// threads, so its text used to follow you into every thread. Each thread (and
// each project's "new thread" composer) now keeps its own draft: the text is
// kept across restarts, attachments for this session only (they can be big).

import { deviceStore } from "@/lib/device-store";

const STORAGE_KEY = "kode.drafts";
const MAX_SAVED = 100;
const MAX_TEXT = 50_000;

type Saved = Record<string, { text: string; at: number }>;

let saved: Saved = load();
const attachmentsByKey = new Map<string, unknown[]>();
const chipsByKey = new Map<string, unknown[]>();
let writeTimer: ReturnType<typeof setTimeout> | null = null;

function load(): Saved {
  try {
    const raw = deviceStore.getItem(STORAGE_KEY);
    const parsed = raw ? (JSON.parse(raw) as Saved) : {};
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function persist() {
  if (writeTimer) return;
  writeTimer = setTimeout(() => {
    writeTimer = null;
    // Keep the newest drafts only.
    const entries = Object.entries(saved).sort((a, b) => b[1].at - a[1].at).slice(0, MAX_SAVED);
    saved = Object.fromEntries(entries);
    try {
      if (entries.length) deviceStore.setItem(STORAGE_KEY, JSON.stringify(saved));
      else deviceStore.removeItem(STORAGE_KEY);
    } catch {
      // Storage full or blocked: drafts still work for this session.
    }
  }, 400);
}

export function getDraft<T>(key: string): { text: string; attachments: T[] } {
  return {
    text: saved[key]?.text ?? "",
    attachments: (attachmentsByKey.get(key) as T[] | undefined) ?? [],
  };
}

export function setDraft<T>(key: string, text: string, attachments: T[]) {
  if (attachments.length) attachmentsByKey.set(key, attachments);
  else attachmentsByKey.delete(key);
  const trimmed = text.slice(0, MAX_TEXT);
  if (trimmed.trim()) {
    if (saved[key]?.text === trimmed) return;
    saved = { ...saved, [key]: { text: trimmed, at: Date.now() } };
  } else {
    if (!(key in saved)) return;
    const { [key]: _gone, ...rest } = saved;
    saved = rest;
  }
  persist();
}

const replacedListeners = new Set<(key: string) => void>();

/** Puts text in one thread's composer from outside it: a rewound message, a
 *  review, a design. An open composer shows it at once; another reads it later. */
export function replaceDraft(key: string, text: string) {
  setDraft(key, text, getDraft(key).attachments);
  for (const listener of replacedListeners) listener(key);
}

export function onDraftReplaced(listener: (key: string) => void) {
  replacedListeners.add(listener);
  return () => {
    replacedListeners.delete(listener);
  };
}

/** Picked command / skill / connector chips, per thread (this session only). */
export function getDraftChips<T>(key: string): T[] {
  return (chipsByKey.get(key) as T[] | undefined) ?? [];
}

export function setDraftChips<T>(key: string, chips: T[]) {
  if (chips.length) chipsByKey.set(key, chips);
  else chipsByKey.delete(key);
}
