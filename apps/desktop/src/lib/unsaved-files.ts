// File tabs with edits that aren't on disk yet: the dot on the tab, and a
// question before the tab goes.

import { useSyncExternalStore } from "react";

let unsaved: ReadonlySet<string> = new Set();
const listeners = new Set<() => void>();

export const isUnsaved = (tab: string) => unsaved.has(tab);

export function setUnsaved(tab: string, dirty: boolean) {
  if (unsaved.has(tab) === dirty) return;
  const next = new Set(unsaved);
  if (dirty) next.add(tab);
  else next.delete(tab);
  unsaved = next;
  for (const listener of listeners) listener();
}

export function useUnsaved(): ReadonlySet<string> {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => unsaved,
  );
}
