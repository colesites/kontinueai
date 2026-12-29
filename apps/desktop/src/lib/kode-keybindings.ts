// Configurable keybindings.
//
// A binding is a string like "mod+shift+k" ("mod" = ⌘ on macOS, Ctrl
// elsewhere). Defaults live here; the user's overrides are kept in
// the device store. Components register a handler per command with
// `useKeybinding`, and one window listener dispatches to them.

import { deviceStore } from "@/lib/device-store";
import { useEffect, useRef, useSyncExternalStore } from "react";

export type KeybindingGroup = "App" | "Panes" | "Navigation" | "Threads" | "Kode" | "Composer" | "Usage" | "Appearance";
export const KEYBINDING_GROUPS: KeybindingGroup[] = ["App", "Panes", "Navigation", "Threads", "Kode", "Composer", "Usage", "Appearance"];

export type KeybindingCommand = {
  id: string;
  label: string;
  group: KeybindingGroup;
  defaultKeys: string;
  /** Where it works, shown in Settings. */
  when: string;
  /** Leave the keys to the code editor and terminal when they have focus. */
  notInEditor?: boolean;
  /** The code editor uses the default keys itself (⌘K ⌘C, ⌘⇧O symbols, …). */
  editorOwns?: boolean;
};

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

export const KEYBINDING_COMMANDS: KeybindingCommand[] = [
  { id: "app.commandPalette", label: "Command palette", group: "App", defaultKeys: "mod+k", when: "Not in the editor", editorOwns: true },
  { id: "file.goTo", label: "Go to file", group: "App", defaultKeys: "mod+p", when: "In a project" },
  { id: "app.settings", label: "Open or close settings", group: "App", defaultKeys: "mod+,", when: "Always" },
  { id: "app.sidebar", label: "Toggle the sidebar", group: "App", defaultKeys: "mod+b", when: "Always" },
  { id: "app.panel", label: "Toggle the workspace panel", group: "App", defaultKeys: "mod+j", when: "In Kode" },
  { id: "app.terminal", label: "Toggle the terminal", group: "App", defaultKeys: isMac ? "ctrl+`" : "mod+`", when: "In Kode" },
  { id: "pane.splitRight", label: "Split right", group: "Panes", defaultKeys: "mod+\\", when: "In Kode" },
  { id: "pane.splitDown", label: "Split down", group: "Panes", defaultKeys: "mod+shift+\\", when: "In Kode" },
  { id: "tab.next", label: "Next tab", group: "Panes", defaultKeys: isMac ? "ctrl+tab" : "mod+tab", when: "In Kode" },
  { id: "tab.previous", label: "Previous tab", group: "Panes", defaultKeys: isMac ? "ctrl+shift+tab" : "mod+shift+tab", when: "In Kode" },
  { id: "tab.back", label: "Back to where you were", group: "Panes", defaultKeys: isMac ? "ctrl+-" : "alt+left", when: "In Kode" },
  { id: "tab.forward", label: "Forward again", group: "Panes", defaultKeys: isMac ? "ctrl+shift+-" : "alt+right", when: "In Kode" },
  { id: "pane.next", label: "Focus the next pane", group: "Panes", defaultKeys: "mod+alt+right", when: "More than one pane" },
  { id: "pane.previous", label: "Focus the previous pane", group: "Panes", defaultKeys: "mod+alt+left", when: "More than one pane" },
  { id: "pane.terminal", label: "New terminal tab", group: "Panes", defaultKeys: isMac ? "ctrl+shift+`" : "mod+shift+`", when: "In Kode" },
  { id: "pane.browser", label: "New browser tab", group: "Panes", defaultKeys: "mod+shift+b", when: "In Kode" },
  { id: "kode.newChat", label: "New thread", group: "Kode", defaultKeys: "mod+shift+o", when: "In Kode, not in the editor", editorOwns: true },
  { id: "kode.importSession", label: "Import a session or chat", group: "Kode", defaultKeys: "mod+shift+i", when: "Always" },
  { id: "kode.snapshot", label: "Snapshot the screen into a new thread", group: "Kode", defaultKeys: "mod+shift+2", when: "In Kode, with Snapshots on" },
  { id: "kode.reopenTab", label: "Reopen closed tab", group: "Kode", defaultKeys: "mod+shift+t", when: "In Kode" },
  { id: "kode.closeTab", label: "Close file or tab", group: "Kode", defaultKeys: "mod+w", when: "A file or tab is open" },
  { id: "nav.back", label: "Back", group: "Navigation", defaultKeys: "mod+[", when: "Not in the editor or terminal", notInEditor: true },
  { id: "nav.forward", label: "Forward", group: "Navigation", defaultKeys: "mod+]", when: "Not in the editor or terminal", notInEditor: true },
  { id: "thread.next", label: "Next thread", group: "Threads", defaultKeys: "mod+shift+]", when: "Not in the editor", editorOwns: true },
  { id: "thread.previous", label: "Previous thread", group: "Threads", defaultKeys: "mod+shift+[", when: "Not in the editor", editorOwns: true },
  { id: "thread.pin", label: "Pin or unpin thread", group: "Threads", defaultKeys: "mod+shift+p", when: "A thread is open, not in the editor", editorOwns: true },
  ...Array.from({ length: 9 }, (_, i) => ({
    id: `thread.jump${i + 1}`,
    label: `Jump to thread ${i + 1}`,
    group: "Threads" as const,
    defaultKeys: `mod+${i + 1}`,
    when: "Always",
  })),
  { id: "composer.modelPicker", label: "Open the model picker", group: "Composer", defaultKeys: "mod+shift+m", when: "Composer visible, not in the editor", editorOwns: true },
  { id: "composer.dictate", label: "Dictate a message", group: "Composer", defaultKeys: "mod+shift+d", when: "Composer visible, not in the editor", editorOwns: true },
  { id: "usage.open", label: "Open usage", group: "Usage", defaultKeys: "mod+u", when: "Not in the editor", editorOwns: true },
  { id: "appearance.cycle", label: "Cycle theme (System, Light, Dark)", group: "Appearance", defaultKeys: "mod+alt+shift+a", when: "Always" },
];

const STORAGE_KEY = "kode.keybindings";
const MODIFIERS = ["mod", "ctrl", "alt", "shift"] as const;

/** Normalize "Shift+Mod+K" → "mod+shift+k". Returns null if it has no key. */
export function normalizeKeys(input: string): string | null {
  const parts = input
    .toLowerCase()
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => (part === "cmd" || part === "meta" || part === "⌘" ? "mod" : part === "option" || part === "⌥" ? "alt" : part === "control" ? "ctrl" : part));
  const key = parts.filter((part) => !(MODIFIERS as readonly string[]).includes(part));
  if (key.length !== 1) return null;
  const mods = MODIFIERS.filter((mod) => parts.includes(mod));
  return [...mods, key[0]].join("+");
}

// Punctuation keys by physical key, so Shift doesn't change them ("}" → "]").
const CODE_KEYS: Record<string, string> = {
  BracketLeft: "[",
  BracketRight: "]",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Minus: "-",
  Equal: "=",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  Backslash: "\\",
};

/** The binding string for a keyboard event (null for a lone modifier). */
export function eventToKeys(event: Pick<KeyboardEvent, "key" | "code" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">, mac = isMac): string | null {
  const key = event.key.toLowerCase();
  if (["meta", "control", "alt", "shift"].includes(key)) return null;
  // With Shift/Alt the produced character changes ("@" for 2); use the key code.
  let name = key;
  if (event.code?.startsWith("Digit")) name = event.code.slice(5);
  else if (event.code?.startsWith("Key")) name = event.code.slice(3).toLowerCase();
  else if (event.code && CODE_KEYS[event.code]) name = CODE_KEYS[event.code];
  else if (key === " ") name = "space";
  else if (key.startsWith("arrow")) name = key.slice(5);
  const parts: string[] = [];
  if (mac ? event.metaKey : event.ctrlKey) parts.push("mod");
  if (mac && event.ctrlKey) parts.push("ctrl");
  if (event.altKey) parts.push("alt");
  if (event.shiftKey) parts.push("shift");
  parts.push(name);
  return parts.join("+");
}

const ARROWS: Record<string, string> = { left: "←", right: "→", up: "↑", down: "↓" };

/** "mod+shift+k" → ["⌘", "⇧", "K"] (or Ctrl / Shift on other systems). */
export function formatKeys(keys: string, mac = isMac): string[] {
  return keys.split("+").map((part) => {
    if (part === "mod") return mac ? "⌘" : "Ctrl";
    if (part === "ctrl") return mac ? "⌃" : "Ctrl";
    if (part === "alt") return mac ? "⌥" : "Alt";
    if (part === "shift") return mac ? "⇧" : "Shift";
    if (part === "space") return "Space";
    if (ARROWS[part]) return ARROWS[part];
    return part.length === 1 ? part.toUpperCase() : part[0].toUpperCase() + part.slice(1);
  });
}

/** The same in one piece: "⌘⇧K" on a Mac, "Ctrl+Shift+K" elsewhere. */
export const keyLabel = (keys: string, mac = isMac): string => (keys ? formatKeys(keys, mac).join(mac ? "" : "+") : "");

const NAMES = [["⌘", "Ctrl"], ["⌃", "Ctrl"], ["⌥", "Alt"], ["⇧", "Shift"]] as const;

/** Keys written the Mac way, as this system names them: ["⇧", "⌘", "L"] → ["Ctrl", "Shift", "L"]. */
export function keyNames(keys: readonly string[], mac = isMac): string[] {
  if (mac) return [...keys];
  const held = NAMES.filter(([symbol]) => keys.includes(symbol)).map(([, name]) => name);
  return [...new Set(held), ...keys.filter((key) => !NAMES.some(([symbol]) => symbol === key))];
}

/** Key symbols inside a sentence: "Undo (⌘Z)" → "Undo (Ctrl+Z)". */
export function keyText(text: string, mac = isMac): string {
  if (mac) return text;
  return text.replace(/([⌘⌃⌥⇧]+)(?:\s?(Tab|Enter|Space)|([^\s⌘⌃⌥⇧]))?/g, (_, held: string, word?: string, char?: string) => {
    const key = word ?? char;
    return keyNames(key ? [...held, key] : [...held], false).join("+");
  });
}

type Overrides = Record<string, string>;

function load(): Overrides {
  try {
    const raw = deviceStore.getItem(STORAGE_KEY);
    return raw ? (JSON.parse(raw) as Overrides) : {};
  } catch {
    return {};
  }
}

let overrides: Overrides = load();
const listeners = new Set<() => void>();

function commit(next: Overrides) {
  overrides = next;
  try {
    deviceStore.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Keep in memory for this session.
  }
  for (const listener of listeners) listener();
}

/** command id → active keys ("" = unbound). */
export function resolveBindings(custom: Overrides = overrides): Record<string, string> {
  const out: Record<string, string> = {};
  for (const command of KEYBINDING_COMMANDS) out[command.id] = custom[command.id] ?? command.defaultKeys;
  return out;
}

/** Other commands already using `keys`. */
export function findConflicts(commandId: string, keys: string, bindings = resolveBindings()): string[] {
  if (!keys) return [];
  return Object.entries(bindings)
    .filter(([id, bound]) => id !== commandId && bound === keys)
    .map(([id]) => id);
}

export function setBinding(commandId: string, keys: string | null) {
  const next = { ...overrides };
  const command = KEYBINDING_COMMANDS.find((item) => item.id === commandId);
  if (keys === null || keys === command?.defaultKeys) delete next[commandId];
  else next[commandId] = keys;
  commit(next);
}

export function resetBindings() {
  commit({});
}

export function useBindings(): Record<string, string> {
  const snapshot = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => overrides,
  );
  return resolveBindings(snapshot);
}

// One listener dispatches to the registered handlers.
type Handler = () => unknown;
const handlers = new Map<string, Set<Handler>>();
let paused = 0;

/** When each command last ran from the keyboard (see `ranFromKeyboard`). */
const lastKeyRun = new Map<string, number>();
const pauseListeners = new Set<(paused: boolean) => void>();

/** While recording a new binding, shortcuts shouldn't fire. */
export function pauseKeybindings(pause: boolean) {
  const was = paused > 0;
  paused = Math.max(0, paused + (pause ? 1 : -1));
  if (was !== paused > 0) for (const listener of pauseListeners) listener(paused > 0);
}

/** The native menu drops its shortcuts while one is being recorded. */
export function onKeybindingsPaused(listener: (paused: boolean) => void) {
  pauseListeners.add(listener);
  return () => pauseListeners.delete(listener);
}

/** True when a shortcut just ran this command, so the matching menu event is the same key press. */
export function ranFromKeyboard(commandId: string) {
  return Date.now() - (lastKeyRun.get(commandId) ?? 0) < 400;
}

export function subscribeBindings(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

if (typeof window !== "undefined") {
  window.addEventListener(
    "keydown",
    (event) => {
      if (paused) return;
      const keys = eventToKeys(event);
      if (!keys || !keys.includes("+")) return; // single keys stay with inputs
      const bindings = resolveBindings();
      for (const [id, bound] of Object.entries(bindings)) {
        if (bound !== keys) continue;
        const set = handlers.get(id);
        if (!set?.size) continue;
        const command = KEYBINDING_COMMANDS.find((c) => c.id === id);
        if (command?.notInEditor && event.target instanceof Element && event.target.closest(".monaco-editor, .xterm")) return;
        if (command?.editorOwns && bound === command.defaultKeys && event.target instanceof Element && event.target.closest(".monaco-editor")) return;
        if (!run(set)) continue;
        event.preventDefault();
        lastKeyRun.set(id, Date.now());
        return;
      }
    },
    { capture: true },
  );
}

/**
 * Newest first. A handler that returns false had nothing to do; one that
 * returns true did it alone. False when none of them did anything.
 */
function run(set: Set<Handler>): boolean {
  let handled = false;
  for (const handler of [...set].reverse()) {
    const result = handler();
    if (result === true) return true;
    if (result !== false) handled = true;
  }
  return handled;
}

export function useKeybinding(commandId: string, handler: Handler) {
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    const call = () => ref.current();
    let set = handlers.get(commandId);
    if (!set) handlers.set(commandId, (set = new Set()));
    set.add(call);
    return () => {
      set.delete(call);
    };
  }, [commandId]);
}

/** Is anything listening for this command right now? (command palette) */
export function hasCommandHandler(commandId: string): boolean {
  return (handlers.get(commandId)?.size ?? 0) > 0;
}

/** Run a command as if its shortcut was pressed. False when nothing acted on it. */
export function runCommand(commandId: string): boolean {
  return run(handlers.get(commandId) ?? new Set());
}
