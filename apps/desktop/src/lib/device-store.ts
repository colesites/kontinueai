// What the app remembers on this computer, kept by Rust (src-tauri/src/device).
//
// Reads are instant: this is a copy, taken before the app loads. Changes apply
// to the copy at once and go to Rust in the order they were made. Sign-in
// tokens are the exception; they stay in the web view's own storage.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Opened = { entries: Record<string, string>; imported: boolean; settings: unknown };

/** Kept where they are: Clerk's session, a sign-in under way, and keys that belong in the keychain. */
const STAYS = ["__clerk", "clerk", "kontinueai.desktop-auth.", "kode-byok-"];

let copy: Map<string, string> | null = null;
let settings: unknown = null;
const unsent = new Map<string, string | null>();
let sending: Promise<void> | null = null;

const watching = new Map<string, Set<() => void>>();

/** Until it is open (tests, a plain browser) the web view's storage does the job. */
const web = (): Storage | null => {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
};

function webEntries(): Record<string, string> {
  const storage = web();
  const entries: Record<string, string> = {};
  for (let i = 0; i < (storage?.length ?? 0); i += 1) {
    const key = storage?.key(i);
    const value = key ? storage?.getItem(key) : null;
    if (key && value != null && !STAYS.some((prefix) => key.startsWith(prefix))) entries[key] = value;
  }
  return entries;
}

/** Take the copy. The first time, hand over what the web view kept until now. */
export async function openDeviceStore(): Promise<void> {
  try {
    // Before the copy is taken, so no change falls between the two.
    await listen<{ key: string; value: string | null }>("device-changed", ({ payload: { key, value } }) => {
      if (value === null) copy?.delete(key);
      else copy?.set(key, value);
      for (const changed of watching.get(key) ?? []) changed();
    });
    let opened = await invoke<Opened>("device_open");
    if (!opened.imported) opened = await invoke<Opened>("device_import", { entries: webEntries() });
    copy = new Map(Object.entries(opened.entries));
    settings = opened.settings;
    window.addEventListener("pagehide", sendNow);
  } catch (error) {
    console.error("[startup] Using the web view's storage", error);
  }
}

/** Told when Rust itself changed this entry. */
export function onDeviceChange(key: string, changed: () => void) {
  watching.set(key, (watching.get(key) ?? new Set()).add(changed));
}

/** The settings as Rust read them at start; null without it. */
export const openedSettings = () => settings;

function takeUnsent() {
  const changes = Object.fromEntries(unsent);
  unsent.clear();
  return changes;
}

/** The page is going away: nothing is left to wait for an answer. */
function sendNow() {
  if (unsent.size) void invoke("device_apply", { changes: takeUnsent() });
}

function send(key: string, value: string | null) {
  // Behind any earlier change to the same entry, so an old value never wins.
  unsent.set(key, value);
  sending ??= (async () => {
    await Promise.resolve();
    while (unsent.size) {
      const changes = takeUnsent();
      await invoke("device_apply", { changes }).catch((error) => console.error("Could not save", Object.keys(changes), error));
    }
    sending = null;
  })();
}

export const deviceStore = {
  getItem(key: string): string | null {
    return copy ? (copy.get(key) ?? null) : (web()?.getItem(key) ?? null);
  },
  setItem(key: string, value: string) {
    if (!copy) return web()?.setItem(key, value);
    if (copy.get(key) === value) return;
    copy.set(key, value);
    send(key, value);
  },
  removeItem(key: string) {
    if (!copy) return web()?.removeItem(key);
    if (copy.delete(key)) send(key, null);
  },
  /** Size of everything kept, in bytes (roughly). */
  size(): number {
    let total = 0;
    for (const [key, value] of copy ?? Object.entries(webEntries())) total += key.length + value.length;
    return total;
  },
};
