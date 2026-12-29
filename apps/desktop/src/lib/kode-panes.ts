// The Kode screen's panes: a window can be split right and down, and every
// pane has its own tabs (threads, files, browsers, terminals, diffs). A thread
// or file you only looked at is a preview the next one replaces; sending a
// message, editing, or double-clicking its tab keeps it.
//
// Everything here is plain data. KodeView keeps the pane in focus and the
// app's open thread (kode-workspace) pointing at the same place.

import { deviceStore } from "@/lib/device-store";
import { useSyncExternalStore } from "react";

export type TabInfo =
  | { kind: "thread"; chatId: string; kept: boolean }
  | { kind: "draft"; projectId: string | null }
  | { kind: "file"; root: string; path: string; kept: boolean }
  | { kind: "diff"; path: string | null }
  | { kind: "browser"; initialUrl: string | null; url: string | null }
  | { kind: "terminal"; root: string | null; name: string; /** Typed into the shell once it starts. */ command?: string; /** Logo, for an agent's own terminal. */ logo?: string };

export type SplitDirection = "row" | "column";
/** A pane id, or two halves with the divider `at` a share of the space. */
export type Layout = string | { id: string; dir: SplitDirection; at: number; a: Layout; b: Layout };
export type Pane = { tabs: string[]; active: string | null; /** The thread (or draft) its chat view holds, even behind another tab. */ chat: string | null };
export type Panes = { layout: Layout; panes: Record<string, Pane>; focused: string; tabs: Record<string, TabInfo>; closed: { id: string; info: TabInfo }[] };

export const DRAFT = "draft";
export const threadTab = (chatId: string) => `thread:${chatId}`;
export const fileTab = (root: string, path: string) => `file:${root}/${path}`;
const isChat = (id: string | null): id is string => !!id && (id === DRAFT || id.startsWith("thread:"));
const MAX_THREADS = 16;
const MAX_CLOSED = 20;
const MIN_SHARE = 0.15;

let made = 0;
export const newTabId = (kind: string) => `${kind}-${Date.now().toString(36)}-${++made}`;

/* ---- Layout -------------------------------------------------------------- */

export type Rect = { x: number; y: number; w: number; h: number };
export type Divider = { id: string; dir: SplitDirection; at: number; box: Rect };

/** How many panes sit next to each other along one direction. */
const across = (layout: Layout, dir: SplitDirection): number => {
  if (typeof layout === "string") return 1;
  const [a, b] = [across(layout.a, dir), across(layout.b, dir)];
  return layout.dir === dir ? a + b : Math.max(a, b);
};

/**
 * Where each pane and divider goes, as shares of the whole. `min` is the
 * smallest share a pane can be used at: a window that got narrower takes the
 * space from the bigger side, and the split you chose comes back with it.
 */
export function place(layout: Layout, box: Rect = { x: 0, y: 0, w: 1, h: 1 }, min = { w: 0, h: 0 }): { panes: Record<string, Rect>; dividers: Divider[] } {
  if (typeof layout === "string") return { panes: { [layout]: box }, dividers: [] };
  const row = layout.dir === "row";
  const size = row ? box.w : box.h;
  const needA = (across(layout.a, layout.dir) * (row ? min.w : min.h)) / size;
  const needB = (across(layout.b, layout.dir) * (row ? min.w : min.h)) / size;
  const at = needA + needB >= 1 ? needA / (needA + needB) : Math.min(1 - needB, Math.max(needA, layout.at));
  const first = place(layout.a, row ? { ...box, w: box.w * at } : { ...box, h: box.h * at }, min);
  const second = place(layout.b, row ? { ...box, x: box.x + box.w * at, w: box.w * (1 - at) } : { ...box, y: box.y + box.h * at, h: box.h * (1 - at) }, min);
  return { panes: { ...first.panes, ...second.panes }, dividers: [{ id: layout.id, dir: layout.dir, at, box }, ...first.dividers, ...second.dividers] };
}

const leaves = (layout: Layout): string[] => (typeof layout === "string" ? [layout] : [...leaves(layout.a), ...leaves(layout.b)]);

function without(layout: Layout, pane: string): Layout | null {
  if (typeof layout === "string") return layout === pane ? null : layout;
  const a = without(layout.a, pane);
  const b = without(layout.b, pane);
  if (a === null) return b;
  if (b === null) return a;
  return a === layout.a && b === layout.b ? layout : { ...layout, a, b };
}

function splitAt(layout: Layout, pane: string, dir: SplitDirection, added: string, before: boolean): Layout {
  if (typeof layout === "string") return layout === pane ? { id: newTabId("split"), dir, at: 0.5, a: before ? added : pane, b: before ? pane : added } : layout;
  return { ...layout, a: splitAt(layout.a, pane, dir, added, before), b: splitAt(layout.b, pane, dir, added, before) };
}

function resizeAt(layout: Layout, id: string, at: number): Layout {
  if (typeof layout === "string") return layout;
  if (layout.id === id) return { ...layout, at: Math.min(1 - MIN_SHARE, Math.max(MIN_SHARE, at)) };
  return { ...layout, a: resizeAt(layout.a, id, at), b: resizeAt(layout.b, id, at) };
}

/* ---- Tabs ---------------------------------------------------------------- */

export const emptyPanes = (): Panes => ({
  layout: "main",
  panes: { main: { tabs: [DRAFT], active: DRAFT, chat: DRAFT } },
  focused: "main",
  tabs: { [DRAFT]: { kind: "draft", projectId: null } },
  closed: [],
});

export const paneOf = (state: Panes, tab: string): string | null => Object.keys(state.panes).find((id) => state.panes[id].tabs.includes(tab)) ?? null;

const setPane = (state: Panes, id: string, pane: Pane): Panes => ({ ...state, panes: { ...state.panes, [id]: pane } });

/** Bring a tab to the front of its pane and focus that pane. */
export function activate(state: Panes, tab: string): Panes {
  const id = paneOf(state, tab);
  if (!id) return state;
  const pane = state.panes[id];
  const chat = isChat(tab) ? tab : pane.chat;
  if (pane.active === tab && pane.chat === chat && state.focused === id) return state;
  return { ...setPane(state, id, { ...pane, active: tab, chat }), focused: id };
}

/** Take a tab out of its pane, moving on to its neighbour. The pane itself stays. */
function takeOut(state: Panes, tab: string): Panes {
  const id = paneOf(state, tab);
  if (!id) return state;
  const pane = state.panes[id];
  const index = pane.tabs.indexOf(tab);
  const tabs = pane.tabs.filter((item) => item !== tab);
  const active = pane.active === tab ? (tabs[index] ?? tabs[index - 1] ?? null) : pane.active;
  // Behind a file or terminal, the chat view falls back to another open thread.
  const chat = pane.chat === tab ? (isChat(active) ? active : (tabs.findLast(isChat) ?? null)) : isChat(active) ? active : pane.chat;
  return setPane(state, id, { tabs, active, chat });
}

/** Panes with nothing left close; the last one shows a new thread. */
function tidy(state: Panes): Panes {
  let next = state;
  for (const id of leaves(state.layout)) {
    if (next.panes[id].tabs.length > 0) continue;
    const layout = without(next.layout, id);
    if (layout === null) {
      next = { ...setPane(next, id, { tabs: [DRAFT], active: DRAFT, chat: DRAFT }), tabs: { ...next.tabs, [DRAFT]: next.tabs[DRAFT] ?? { kind: "draft", projectId: null } } };
      continue;
    }
    const { [id]: _, ...panes } = next.panes;
    next = { ...next, layout, panes, focused: next.focused === id ? leaves(layout)[0] : next.focused };
  }
  return next;
}

/** Add a tab at the end of a pane (the focused one), or show it if it is open. */
export function show(state: Panes, id: string, info: TabInfo, pane = state.focused): Panes {
  const next = { ...state, tabs: { ...state.tabs, [id]: info } };
  if (paneOf(next, id)) return activate(next, id);
  const target = next.panes[pane] ? pane : next.focused;
  return activate(setPane(next, target, { ...next.panes[target], tabs: [...next.panes[target].tabs, id] }), id);
}

/** Open a thread: where it already is, else in the focused pane in place of its preview or draft. */
export function showThread(state: Panes, chatId: string, busy: (chatId: string) => boolean = () => false): Panes {
  const id = threadTab(chatId);
  if (paneOf(state, id)) return activate(state, id);
  const pane = state.panes[state.focused];
  const replace =
    pane.tabs.find((tab) => tab === DRAFT) ??
    pane.tabs.find((tab) => {
      const info = state.tabs[tab];
      return info?.kind === "thread" && !info.kept && !busy(info.chatId);
    });
  const info: TabInfo = { kind: "thread", chatId, kept: false };
  if (replace) {
    const { [replace]: _, ...tabs } = state.tabs;
    return activate(setPane({ ...state, tabs: { ...tabs, [id]: info } }, state.focused, { ...pane, tabs: pane.tabs.map((tab) => (tab === replace ? id : tab)), chat: pane.chat === replace ? id : pane.chat }), id);
  }
  const next = show(state, id, info);
  const threads = next.panes[next.focused].tabs.filter((tab) => tab.startsWith("thread:"));
  if (threads.length <= MAX_THREADS) return next;
  const oldest = threads.find((tab) => tab !== id && !busy(tab.slice(7)));
  return oldest ? close(next, oldest, false) : next;
}

/** Open a file: where it already is, else in the focused pane in place of the file you only looked at. */
export function showFile(state: Panes, root: string, path: string, kept = false): Panes {
  const id = fileTab(root, path);
  if (paneOf(state, id)) return kept ? keep(activate(state, id), id) : activate(state, id);
  const pane = state.panes[state.focused];
  const info: TabInfo = { kind: "file", root, path, kept };
  const preview = pane.tabs.find((tab) => {
    const at = state.tabs[tab];
    return at?.kind === "file" && !at.kept;
  });
  if (!preview) return show(state, id, info);
  const { [preview]: _, ...tabs } = state.tabs;
  return activate(setPane({ ...state, tabs: { ...tabs, [id]: info } }, state.focused, { ...pane, tabs: pane.tabs.map((tab) => (tab === preview ? id : tab)) }), id);
}

const under = (path: string, base: string) => path === base || path.startsWith(`${base}/`);

/** Open files at `path`, or inside it when it is a folder. */
export const filesUnder = (state: Panes, root: string, path: string): string[] =>
  Object.entries(state.tabs).flatMap(([id, info]) => (info.kind === "file" && info.root === root && under(info.path, path) ? [id] : []));

/** A file or folder was renamed: its open tabs follow. */
export function renameFiles(state: Panes, root: string, from: string, to: string): Panes {
  const moved = new Map(
    filesUnder(state, root, from).map((id) => {
      const info = state.tabs[id] as Extract<TabInfo, { kind: "file" }>;
      const path = to + info.path.slice(from.length);
      return [id, { id: fileTab(root, path), info: { ...info, path } }] as const;
    }),
  );
  if (moved.size === 0) return state;
  const swap = (id: string) => moved.get(id)?.id ?? id;
  return {
    ...state,
    tabs: Object.fromEntries(Object.entries(state.tabs).map(([id, info]) => [swap(id), moved.get(id)?.info ?? info])),
    panes: Object.fromEntries(Object.entries(state.panes).map(([id, pane]) => [id, { ...pane, tabs: pane.tabs.map(swap), active: pane.active && swap(pane.active) }])),
  };
}

/** The new thread was sent and is now a real one: same tab, same pane, focus left alone. */
export function adopt(state: Panes, chatId: string): Panes {
  const pane = paneOf(state, DRAFT);
  const id = threadTab(chatId);
  if (!pane || state.tabs[id]) return state;
  const { [DRAFT]: _, ...tabs } = state.tabs;
  const { tabs: order, active, chat } = state.panes[pane];
  const swap = (tab: string | null) => (tab === DRAFT ? id : tab);
  return { ...setPane(state, pane, { tabs: order.map((tab) => (tab === DRAFT ? id : tab)), active: swap(active), chat: swap(chat) }), tabs: { ...tabs, [id]: { kind: "thread", chatId, kept: true } } };
}

/** Open a thread or file next to what the focused pane shows. */
export function showBeside(state: Panes, id: string, info: TabInfo): Panes {
  const from = state.focused;
  if (paneOf(state, id) && paneOf(state, id) !== from) return activate(state, id);
  return splitWith(show(state, id, info), from, "row", id);
}

/** The one unsent thread: where it is, else in the focused pane. */
export function showDraft(state: Panes, projectId: string | null): Panes {
  return show(state, DRAFT, { kind: "draft", projectId });
}

/** `projectId` is where a new thread starts when the last tab goes. */
export function close(state: Panes, tab: string, remember = true, projectId: string | null = null): Panes {
  const info = state.tabs[tab];
  if (!info || !paneOf(state, tab)) return state;
  const { [tab]: _, ...tabs } = state.tabs;
  const closed = remember && info.kind !== "draft" ? [...state.closed, { id: tab, info }].slice(-MAX_CLOSED) : state.closed;
  const next = tidy({ ...takeOut(state, tab), tabs, closed });
  return next.tabs[DRAFT] && !tabs[DRAFT] ? { ...next, tabs: { ...next.tabs, [DRAFT]: { kind: "draft", projectId } } } : next;
}

export const focusPane = (state: Panes, pane: string): Panes => (state.focused === pane || !state.panes[pane] ? state : { ...state, focused: pane });

/** Bring back the last closed tab. `usable` leaves out threads that were deleted. */
export function reopen(state: Panes, usable: (info: TabInfo) => boolean = () => true): Panes {
  const at = state.closed.findLastIndex(({ id, info }) => !state.tabs[id] && usable(info));
  if (at < 0) return state;
  const { id, info } = state.closed[at];
  return show({ ...state, closed: state.closed.slice(0, at) }, id, info.kind === "thread" || info.kind === "file" ? { ...info, kept: true } : info);
}

/** Move a tab into a pane, before `target` when there is one. */
export function move(state: Panes, tab: string, pane: string, target?: string): Panes {
  if (!state.panes[pane] || !state.tabs[tab] || tab === target) return state;
  const out = takeOut(state, tab);
  const tabs = [...out.panes[pane].tabs];
  const at = target ? tabs.indexOf(target) : -1;
  // Dragging right past a neighbour in the same pane lands after it.
  const from = state.panes[pane].tabs.indexOf(tab);
  const after = from >= 0 && target && from < state.panes[pane].tabs.indexOf(target) ? 1 : 0;
  tabs.splice(at < 0 ? tabs.length : at + after, 0, tab);
  return tidy(activate(setPane(out, pane, { ...out.panes[pane], tabs }), tab));
}

/** Split a pane and put `tab` in the new half. */
export function splitWith(state: Panes, pane: string, dir: SplitDirection, tab: string, before = false): Panes {
  const from = paneOf(state, tab);
  if (!state.panes[pane] || !from || (from === pane && state.panes[pane].tabs.length < 2)) return state;
  const id = newTabId("pane");
  const out = takeOut(state, tab);
  const next = { ...out, layout: splitAt(out.layout, pane, dir, id, before), panes: { ...out.panes, [id]: { tabs: [tab], active: null, chat: null } } };
  return tidy(activate(next, tab));
}

/** Split from a button: the tab in front moves over; a tab on its own gets `other` beside it. */
export function split(state: Panes, pane: string, dir: SplitDirection, other: { id: string; info: TabInfo }): Panes {
  const current = state.panes[pane];
  if (!current?.active) return state;
  if (current.tabs.length > 1) return splitWith(state, pane, dir, current.active);
  return splitWith(show(state, other.id, other.info, pane), pane, dir, other.id);
}

/** A preview that stays: a thread you wrote in, a file you edited, a tab you double-clicked. */
export const keep = (state: Panes, tab: string): Panes => {
  const info = state.tabs[tab];
  return (info?.kind === "thread" || info?.kind === "file") && !info.kept ? { ...state, tabs: { ...state.tabs, [tab]: { ...info, kept: true } } } : state;
};

/** Threads you can see right now, one per pane at most. */
export const threadsOnScreen = (state: Panes): string[] =>
  Object.values(state.panes).flatMap(({ active }) => {
    const info = active ? state.tabs[active] : null;
    return info?.kind === "thread" ? [info.chatId] : [];
  });

/* ---- Store --------------------------------------------------------------- */

const STORAGE_KEY = "kontinue.kode.panes";
const KINDS = new Set<string>(["thread", "draft", "file", "diff"] satisfies TabInfo["kind"][]);

/** Only what makes sense after a restart: shells and pages are gone by then. */
export function forDisk(state: Panes): Panes {
  let next: Panes = { ...state, closed: [] };
  for (const [id, info] of Object.entries(state.tabs)) if (info.kind === "terminal" || info.kind === "browser") next = close(next, id, false);
  return next;
}

export function fromDisk(raw: unknown): Panes {
  const state = raw as Panes | null;
  if (!state?.layout || !state.panes || !state.tabs) return emptyPanes();
  try {
    const ids = leaves(state.layout);
    const whole = ids.length > 0 && ids.every((id) => state.panes[id]?.tabs.length && state.panes[id].tabs.every((tab) => state.tabs[tab]));
    if (!whole) return emptyPanes();
    const sound: Panes = { ...state, closed: [], focused: ids.includes(state.focused) ? state.focused : ids[0] };
    // Tabs a different version of the app wrote.
    return Object.entries(sound.tabs).reduce<Panes>((now, [id, info]) => (KINDS.has(info.kind) ? now : close(now, id, false)), sound);
  } catch {
    return emptyPanes();
  }
}

let state: Panes = (() => {
  try {
    return fromDisk(JSON.parse(deviceStore.getItem(STORAGE_KEY) ?? "null"));
  } catch {
    return emptyPanes();
  }
})();
const listeners = new Set<() => void>();
let saving: ReturnType<typeof setTimeout> | null = null;

export const getPanes = () => state;

export function updatePanes(change: (state: Panes) => Panes) {
  const next = change(state);
  if (next === state) return;
  state = next;
  saving ??= setTimeout(() => {
    saving = null;
    try {
      deviceStore.setItem(STORAGE_KEY, JSON.stringify(forDisk(state)));
    } catch {
      // Kept for this session only.
    }
  }, 300);
  for (const listener of listeners) listener();
}

export function usePanes(): Panes {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => state,
  );
}

export const resizeSplit = (id: string, at: number) => updatePanes((current) => ({ ...current, layout: resizeAt(current.layout, id, at) }));
export const keepTab = (tab: string) => updatePanes((current) => keep(current, tab));
export const keepThread = (chatId: string) => keepTab(threadTab(chatId));
export const openTab = (kind: "browser" | "terminal", info: TabInfo, pane?: string) => {
  const id = newTabId(kind);
  updatePanes((current) => show(current, id, info, pane));
  return id;
};
export const patchTab = <K extends TabInfo["kind"]>(id: string, patch: Partial<Extract<TabInfo, { kind: K }>>) =>
  updatePanes((current) => {
    const tab = current.tabs[id] as Record<string, unknown> | undefined;
    if (!tab) return current;
    // An unchanged patch keeps the same state, so listeners don't re-render
    // (a new object here looped with BrowserTab's onUrlChange: React #185).
    if (Object.entries(patch).every(([key, value]) => tab[key] === value)) return current;
    return { ...current, tabs: { ...current.tabs, [id]: { ...tab, ...patch } as TabInfo } };
  });
