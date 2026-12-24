// The Getting started window and first-run questions: whether they are open.

import { useSyncExternalStore } from "react";

let open = false;
const listeners = new Set<() => void>();
const set = (next: boolean) => {
  open = next;
  for (const listener of listeners) listener();
};

export const openGettingStarted = () => set(true);
export const closeGettingStarted = () => set(false);

export function useGettingStartedOpen(): boolean {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => open,
  );
}
