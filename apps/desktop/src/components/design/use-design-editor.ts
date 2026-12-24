// The editor's state: what is on the canvas, what is selected, and undo.

import { useCallback, useMemo, useRef, useState } from "react";
import { type Design, GAP, nextSpot, type Screen, updateDesign } from "@/lib/kode-designs";
import { elementAt, isFree, layersOf, pathOf, type Selection, serialize } from "./dom";
import type { FrameRef } from "./Frame";

const HISTORY = 100;
/** Steps with the same key this close together undo as one (typing, scrubbing). */
const JOIN_MS = 800;

let clipboard: { html: string } | { screen: Screen } | null = null;

export function useDesignEditor(design: Design) {
  const [selection, setSelection] = useState<Selection>(null);
  const [version, setVersion] = useState(0);
  const frames = useRef(new Map<string, FrameRef>());
  const past = useRef<Screen[][]>([]);
  const future = useRef<Screen[][]>([]);
  const last = useRef({ key: "", at: 0 });
  const latest = useRef(design);
  latest.current = design;

  const onReady = useCallback((id: string, frame: FrameRef | null) => {
    if (frame) frames.current.set(id, frame);
    else frames.current.delete(id);
    setVersion((value) => value + 1);
  }, []);

  const change = useCallback((next: Screen[] | ((screens: Screen[]) => Screen[]), key = "") => {
    const before = latest.current.screens;
    const screens = typeof next === "function" ? next(before) : next;
    if (screens === before) return;
    const now = Date.now();
    if (!key || key !== last.current.key || now - last.current.at > JOIN_MS) {
      past.current = [...past.current.slice(-HISTORY + 1), before];
      future.current = [];
    }
    last.current = { key, at: now };
    latest.current = { ...latest.current, screens };
    updateDesign(latest.current.id, { screens });
  }, []);

  const step = useCallback((from: typeof past, to: typeof past) => {
    const screens = from.current.pop();
    if (!screens) return;
    to.current.push(latest.current.screens);
    last.current = { key: "", at: 0 };
    latest.current = { ...latest.current, screens };
    updateDesign(latest.current.id, { screens });
  }, []);

  /** Change elements in a screen, then save what they became. */
  const editScreen = useCallback(
    (id: string, edit: (frame: FrameRef) => HTMLElement | null | undefined | void, key?: string) => {
      const frame = frames.current.get(id);
      if (!frame) return;
      const select = edit(frame);
      const html = serialize(frame.body);
      change((screens) => screens.map((screen) => (screen.id === id && screen.html !== html ? { ...screen, html } : screen)), key);
      if (select !== undefined) setSelection({ screen: id, path: select ? pathOf(select) : null });
    },
    [change],
  );

  const elementOf = useCallback((target: Selection) => (target ? elementAt(frames.current.get(target.screen)?.body, target.path) : null), []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `version` says the frames were redrawn
  const element = useMemo(() => elementOf(selection), [elementOf, selection, version, design.screens]);
  const screen = selection ? (design.screens.find((item) => item.id === selection.screen) ?? null) : null;

  const actions = useMemo(() => {
    const current = () => ({ selection: selectionRef.current, element: elementOf(selectionRef.current) });
    return {
      style(changes: Record<string, string | null>, key?: string) {
        const { selection: target, element: node } = current();
        if (!target || !node) return;
        editScreen(
          target.screen,
          () => {
            for (const [name, value] of Object.entries(changes)) {
              if (value === null || value === "") node.style.removeProperty(name);
              else node.style.setProperty(name, value);
            }
          },
          key ?? `style:${Object.keys(changes).join()}`,
        );
      },
      remove() {
        const { selection: target, element: node } = current();
        if (!target) return;
        if (!node) {
          change((screens) => screens.filter((item) => item.id !== target.screen));
          setSelection(null);
          return;
        }
        editScreen(target.screen, ({ body }) => {
          const parent = node.parentElement;
          const next = (node.nextElementSibling ?? node.previousElementSibling) as HTMLElement | null;
          node.remove();
          return next ?? (parent && parent !== body ? parent : null);
        });
      },
      duplicate() {
        const { selection: target, element: node } = current();
        if (!target) return;
        if (node) {
          editScreen(target.screen, () => {
            const copy = node.cloneNode(true) as HTMLElement;
            node.after(copy);
            return copy;
          });
          return;
        }
        const from = latest.current.screens.find((item) => item.id === target.screen);
        if (from) addScreen({ ...from, name: `${from.name} copy`, x: from.x + from.width + GAP });
      },
      copy() {
        const { selection: target, element: node } = current();
        if (!target) return false;
        const from = latest.current.screens.find((item) => item.id === target.screen);
        clipboard = node ? { html: node.outerHTML } : from ? { screen: from } : null;
        return !!clipboard;
      },
      paste() {
        if (!clipboard) return;
        if ("screen" in clipboard) {
          addScreen({ ...clipboard.screen, name: `${clipboard.screen.name} copy`, ...nextSpot(latest.current.screens) });
          return;
        }
        const { html } = clipboard;
        const { selection: target, element: node } = current();
        if (!target) return;
        editScreen(target.screen, ({ body, document }) => {
          const holder = document.createElement("div");
          holder.innerHTML = html;
          const copy = holder.firstElementChild as HTMLElement | null;
          if (!copy) return undefined;
          if (node) node.after(copy);
          else (layersOf(body)[0] ?? body).append(copy);
          return copy;
        });
      },
      nudge(dx: number, dy: number) {
        const { selection: target, element: node } = current();
        if (!target) return;
        if (!node) {
          change((screens) => screens.map((item) => (item.id === target.screen ? { ...item, x: item.x + dx, y: item.y + dy } : item)), "nudge");
          return;
        }
        editScreen(
          target.screen,
          () => {
            if (isFree(node)) {
              node.style.left = `${node.offsetLeft + dx}px`;
              node.style.top = `${node.offsetTop + dy}px`;
              return undefined;
            }
            // In a layout the arrows change the order, as in Figma.
            if (dx < 0 || dy < 0) node.previousElementSibling?.before(node);
            else node.nextElementSibling?.after(node);
            return node;
          },
          "nudge",
        );
      },
      parent() {
        const { selection: target, element: node } = current();
        if (!target) return;
        const up = node?.parentElement;
        if (!node) setSelection(null);
        else setSelection({ screen: target.screen, path: up && up.tagName !== "BODY" && up.parentElement?.tagName !== "BODY" ? pathOf(up) : null });
      },
      child() {
        const { selection: target, element: node } = current();
        if (!target) return;
        const body = frames.current.get(target.screen)?.body;
        const within = node ?? (body ? (layersOf(body)[0] ?? null) : null);
        const first = within ? layersOf(within)[0] : null;
        if (first) setSelection({ screen: target.screen, path: pathOf(first) });
      },
    };

    function addScreen(from: Omit<Screen, "id">) {
      const added = { ...from, id: crypto.randomUUID() };
      change((screens) => [...screens, added]);
      setSelection({ screen: added.id, path: null });
    }
  }, [change, editScreen, elementOf]);

  const selectionRef = useRef(selection);
  selectionRef.current = selection;

  return {
    /** Undo goes back to these screens for the next change. */
    setBase: (screens: Screen[]) => {
      latest.current = { ...latest.current, screens };
    },
    design,
    frames,
    version,
    selection,
    setSelection,
    element,
    screen,
    onReady,
    change,
    editScreen,
    elementOf,
    ...actions,
    undo: () => step(past, future),
    redo: () => step(future, past),
    canUndo: past.current.length > 0,
    canRedo: future.current.length > 0,
  };
}

export type DesignEditor = ReturnType<typeof useDesignEditor>;
