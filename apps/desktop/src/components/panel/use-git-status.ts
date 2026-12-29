import { useCallback, useEffect, useSyncExternalStore } from "react";
import { onProjectChanged } from "@/lib/project-watch";
import { errorText, gitStatus, type GitStatus } from "./panel-api";

const POLL_MS = 4000;

type Snapshot = { status: GitStatus | null; error: string | null; loading: boolean };
type Entry = { snapshot: Snapshot; listeners: Set<() => void>; watchers: number; timer: number | null; sequence: number };

const EMPTY: Snapshot = { status: null, error: null, loading: false };

// One poll per folder, however many places show it (panel, status bar, PR bar).
const entries = new Map<string, Entry>();

function entryFor(root: string): Entry {
  let entry = entries.get(root);
  if (!entry) {
    entry = { snapshot: EMPTY, listeners: new Set(), watchers: 0, timer: null, sequence: 0 };
    entries.set(root, entry);
  }
  return entry;
}

function publish(entry: Entry, patch: Partial<Snapshot>) {
  const next = { ...entry.snapshot, ...patch };
  // Most polls find nothing new; keep the same object so nothing re-renders.
  if (patch.status && JSON.stringify(patch.status) === JSON.stringify(entry.snapshot.status)) next.status = entry.snapshot.status;
  const { status, error, loading } = entry.snapshot;
  if (next.status === status && next.error === error && next.loading === loading) return;
  entry.snapshot = next;
  for (const listener of entry.listeners) listener();
}

async function read(root: string) {
  const entry = entryFor(root);
  const current = ++entry.sequence;
  // "Loading" is only for the first read; a poll shouldn't blink the UI.
  if (!entry.snapshot.status) publish(entry, { loading: true });
  try {
    const status = await gitStatus(root);
    if (current === entry.sequence) publish(entry, { status, error: null, loading: false });
  } catch (error) {
    if (current === entry.sequence) publish(entry, { error: errorText(error), loading: false });
  }
}

// A checkout shows at once instead of at the next poll.
onProjectChanged((change) => {
  if (change.head && entries.get(change.root)?.watchers) void read(change.root);
});

/** Git status for `root`, refreshed while `active` and the window is visible. */
export function useGitStatus(root: string | null, active: boolean) {
  const snapshot = useSyncExternalStore(
    useCallback(
      (listener) => {
        if (!root) return () => {};
        const entry = entryFor(root);
        entry.listeners.add(listener);
        return () => {
          entry.listeners.delete(listener);
        };
      },
      [root],
    ),
    () => (root ? entryFor(root).snapshot : EMPTY),
  );

  const refresh = useCallback(async () => {
    if (root) await read(root);
  }, [root]);

  useEffect(() => {
    if (!root || !active) return;
    const entry = entryFor(root);
    entry.watchers += 1;
    void read(root);
    entry.timer ??= window.setInterval(() => {
      if (document.visibilityState === "visible") void read(root);
    }, POLL_MS);
    return () => {
      entry.watchers -= 1;
      if (entry.watchers === 0 && entry.timer !== null) {
        window.clearInterval(entry.timer);
        entry.timer = null;
      }
    };
  }, [root, active]);

  return { ...snapshot, refresh };
}
