// The Import window: which side of it is open, so any screen can open it.

import { useSyncExternalStore } from "react";

/** "computer": sessions your agents left on this Mac. "link": a shared chat from the web. */
export type ImportFrom = "computer" | "link";

let from: ImportFrom | null = null;
const listeners = new Set<() => void>();
const set = (next: ImportFrom | null) => {
  from = next;
  for (const listener of listeners) listener();
};

export const openImport = (next: ImportFrom = "computer") => set(next);
export const closeImport = () => set(null);

export function useImportFrom(): ImportFrom | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => from,
  );
}
