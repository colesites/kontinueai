// Changes on disk in the open projects, from the native watcher
// (src-tauri/src/project_watch.rs): agents, package installs, git, anything.

import { useEffect } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type ProjectChange = {
  root: string;
  /** Relative to the root. */
  paths: string[];
  /** Files or folders were added, removed or renamed. */
  structure: boolean;
  /** Packages were installed or removed. */
  packages: boolean;
  /** Too much changed to list; re-read everything. */
  overflow: boolean;
  /** Another branch (or commit) was checked out. */
  head: boolean;
  /** Something was committed. */
  commit: boolean;
};

type Listener = (change: ProjectChange) => void;

const listeners = new Set<Listener>();
let listening = false;

export function onProjectChanged(listener: Listener): () => void {
  if (!listening && isTauri()) {
    listening = true;
    void listen<ProjectChange>("project-changed", (event) => {
      for (const each of listeners) {
        try {
          each(event.payload);
        } catch (error) {
          console.error(error);
        }
      }
    }).catch(() => (listening = false));
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Watch `root` while the calling component is mounted. */
export function useProjectWatch(root: string | null | undefined) {
  useEffect(() => {
    if (!root || !isTauri()) return;
    const started = invoke("project_watch", { root }).catch((error) => console.warn("Project watch", error));
    return () => {
      void started.then(() => invoke("project_unwatch", { root })).catch(() => {});
    };
  }, [root]);
}
