// Puts text in the composer from anywhere (a pull request in Tasks, a review, a
// design), or sends it straight away.

import { useEffect, useRef, useSyncExternalStore } from "react";

type Compose = { text: string; send: boolean; /** For the open thread, not a new one. */ here: boolean };

let waiting: Compose | null = null;
const listeners = new Set<() => void>();
function set(next: Compose | null) {
  waiting = next;
  for (const listener of listeners) listener();
}

/** For a new thread, call after `newChat(projectId)`, which decides where it starts. */
export function composeThread(text: string, { send = false, here = false }: { send?: boolean; here?: boolean } = {}) {
  set({ text, send, here });
}

/** The composer picks the text up once: `showing` is what it is for right now. */
export function useCompose(showing: "new" | "thread" | null, take: (compose: Compose) => void) {
  const next = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => waiting,
  );
  const latest = useRef(take);
  latest.current = take;
  useEffect(() => {
    if (!next || showing !== (next.here ? "thread" : "new")) return;
    set(null);
    latest.current(next);
  }, [showing, next]);
}
