// Editor view preferences shared by every open editor (kept per device).

import { deviceStore } from "@/lib/device-store";
import { useSyncExternalStore } from "react";

export type EditorPrefs = {
  fontSize: number;
  wordWrap: boolean;
  minimap: boolean;
  whitespace: boolean;
  problems: boolean;
  formatOnSave: boolean;
  autoCloseTags: boolean;
  /** Markdown and SVG open as they look. */
  preview: boolean;
};

const KEY = "kontinue.editor.prefs";
const DEFAULTS: EditorPrefs = { fontSize: 12.5, wordWrap: false, minimap: true, whitespace: false, problems: false, formatOnSave: false, autoCloseTags: true, preview: false };

function load(): EditorPrefs {
  try {
    const raw = deviceStore.getItem(KEY);
    return raw ? { ...DEFAULTS, ...(JSON.parse(raw) as Partial<EditorPrefs>) } : DEFAULTS;
  } catch {
    return DEFAULTS;
  }
}

let prefs = load();
const listeners = new Set<() => void>();

export function getEditorPrefs() {
  return prefs;
}

export function setEditorPref<K extends keyof EditorPrefs>(key: K, value: EditorPrefs[K]) {
  if (prefs[key] === value) return;
  prefs = { ...prefs, [key]: value };
  try {
    deviceStore.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Applies for this session only.
  }
  for (const listener of listeners) listener();
}

export function useEditorPrefs(): EditorPrefs {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => prefs,
  );
}
