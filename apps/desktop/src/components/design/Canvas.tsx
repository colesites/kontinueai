// The canvas: pan, zoom, pick, move, resize and draw. Screens are real frames
// scaled with the canvas; the outlines and handles are drawn over them at
// screen size, so they stay crisp at any zoom.

import { type PointerEvent as ReactPointerEvent, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { nextSpot, type Screen } from "@/lib/kode-designs";
import { cn } from "@/lib/utils";
import { dropAt, isFree, isText, pathOf, pick, pickInside, type Rect, samePath, type Selection } from "./dom";
import { Frame } from "./Frame";
import type { DesignEditor } from "./use-design-editor";

export type Tool = "select" | "hand" | "screen" | "box" | "text";
export type View = { x: number; y: number; z: number };

const MIN = 0.05;
const MAX = 8;
/** A press turns into a drag after this many pixels. */
const SLOP = 4;

export function fitView(rects: Rect[], width: number, height: number, max = 1): View {
  if (rects.length === 0 || !width || !height) return { x: width / 2 - 195, y: 80, z: 0.75 };
  const left = Math.min(...rects.map((rect) => rect.x));
  const top = Math.min(...rects.map((rect) => rect.y));
  const right = Math.max(...rects.map((rect) => rect.x + rect.width));
  const bottom = Math.max(...rects.map((rect) => rect.y + rect.height));
  const z = Math.max(MIN, Math.min(max, (width - 96) / (right - left), (height - 128) / (bottom - top)));
  return { z, x: (width - (right - left) * z) / 2 - left * z, y: (height - (bottom - top) * z) / 2 - top * z + 12 };
}

type Gesture =
  | { kind: "pan"; x: number; y: number; view: View }
  | { kind: "press"; x: number; y: number; target: Exclude<Selection, null> }
  | { kind: "screen"; id: string; x: number; y: number; from: { x: number; y: number } }
  | { kind: "layer"; id: string; element: HTMLElement; x: number; y: number; left: number; top: number }
  | { kind: "resize"; id: string; element: HTMLElement | null; edge: "e" | "s" | "se"; x: number; y: number; width: number; height: number }
  | { kind: "draw"; x: number; y: number };

export function Canvas({
  editor,
  view,
  setView,
  tool,
  setTool,
  drawing,
}: {
  editor: DesignEditor;
  view: View;
  setView: (view: View | ((view: View) => View)) => void;
  tool: Tool;
  setTool: (tool: Tool) => void;
  /** Name of the screen an agent is drawing now. */
  drawing: string | null;
}) {
  const host = useRef<HTMLDivElement>(null);
  const gesture = useRef<Gesture | null>(null);
  const [hover, setHover] = useState<Selection>(null);
  const [line, setLine] = useState<Rect | null>(null);
  const [draft, setDraft] = useState<Rect | null>(null);
  const [typing, setTyping] = useState<Exclude<Selection, null> | null>(null);
  const [panning, setPanning] = useState(false);
  const space = useRef(false);
  const viewRef = useRef(view);
  viewRef.current = view;
  const { design, frames, selection, setSelection } = editor;

  const local = (event: { clientX: number; clientY: number }) => {
    const box = host.current!.getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  };
  const toWorld = (point: { x: number; y: number }) => ({ x: (point.x - viewRef.current.x) / viewRef.current.z, y: (point.y - viewRef.current.y) / viewRef.current.z });

  const screenAt = useCallback(
    (point: { x: number; y: number }): Screen | null =>
      [...design.screens].reverse().find((screen) => {
        const height = frames.current.get(screen.id)?.height ?? screen.height;
        return point.x >= screen.x && point.x <= screen.x + screen.width && point.y >= screen.y && point.y <= screen.y + height;
      }) ?? null,
    [design.screens, frames],
  );

  /** What is under the pointer: a layer, or a screen's own background. */
  const hit = (event: { clientX: number; clientY: number; metaKey: boolean; ctrlKey: boolean }): Exclude<Selection, null> | null => {
    const world = toWorld(local(event));
    const screen = screenAt(world);
    const frame = screen && frames.current.get(screen.id);
    if (!screen || !frame) return null;
    const under = frame.document.elementFromPoint(world.x - screen.x, world.y - screen.y);
    const selected = selection?.screen === screen.id ? editor.elementOf(selection) : null;
    const layer = pick(under, frame.body, selected, event.metaKey || event.ctrlKey);
    return { screen: screen.id, path: layer ? pathOf(layer) : null };
  };

  // Wheel and trackpad: two fingers pan, pinch or ⌘ zooms at the pointer.
  // React's wheel listener is passive, and this has to stop the page scrolling.
  useEffect(() => {
    const node = host.current;
    if (!node) return;
    const zoomAt = (point: { x: number; y: number }, factor: number) =>
      setView((from) => {
        const z = Math.max(MIN, Math.min(MAX, from.z * factor));
        return { z, x: point.x - ((point.x - from.x) / from.z) * z, y: point.y - ((point.y - from.y) / from.z) * z };
      });
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      if (event.ctrlKey || event.metaKey) zoomAt(local(event), Math.exp(-event.deltaY * (event.deltaMode ? 0.05 : 0.008)));
      else setView((from) => ({ ...from, x: from.x - event.deltaX, y: from.y - event.deltaY }));
    };
    // WebKit reports a trackpad pinch as gesture events instead of ctrl+wheel.
    let scale = 1;
    const gestureStart = (event: Event) => {
      event.preventDefault();
      scale = 1;
    };
    const gestureChange = (event: Event) => {
      event.preventDefault();
      const next = (event as Event & { scale: number }).scale;
      zoomAt(local(event as unknown as MouseEvent), next / scale);
      scale = next;
    };
    node.addEventListener("wheel", wheel, { passive: false });
    node.addEventListener("gesturestart", gestureStart, { passive: false });
    node.addEventListener("gesturechange", gestureChange, { passive: false });
    return () => {
      node.removeEventListener("wheel", wheel);
      node.removeEventListener("gesturestart", gestureStart);
      node.removeEventListener("gesturechange", gestureChange);
    };
  }, [setView]);

  useEffect(() => {
    const isTyping = (target: EventTarget | null) => target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));
    const down = (event: KeyboardEvent) => {
      if (event.code !== "Space" || isTyping(event.target)) return;
      event.preventDefault();
      space.current = true;
      setPanning(true);
    };
    const up = (event: KeyboardEvent) => {
      if (event.code !== "Space") return;
      space.current = false;
      setPanning(false);
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
    };
  }, []);

  // --- text ---------------------------------------------------------------
  const startTyping = useCallback(
    (target: Exclude<Selection, null>) => {
      const element = editor.elementOf(target);
      if (!element) return;
      setSelection(target);
      setTyping(target);
      const { ownerDocument } = element;
      const frame = ownerDocument.defaultView!.frameElement as HTMLIFrameElement;
      frame.style.pointerEvents = "auto";
      element.contentEditable = "true";
      element.spellcheck = false;
      element.style.outline = "none";
      ownerDocument.defaultView!.focus();
      element.focus();
      const range = ownerDocument.createRange();
      range.selectNodeContents(element);
      const chosen = ownerDocument.getSelection();
      chosen?.removeAllRanges();
      chosen?.addRange(range);
      const finish = () => {
        element.removeEventListener("blur", finish);
        element.removeEventListener("keydown", key);
        element.contentEditable = "inherit";
        element.removeAttribute("contenteditable");
        element.removeAttribute("spellcheck");
        element.style.removeProperty("outline");
        frame.style.pointerEvents = "none";
        ownerDocument.getSelection()?.removeAllRanges();
        editor.editScreen(target.screen, () => undefined);
        setTyping(null);
      };
      const key = (event: KeyboardEvent) => {
        event.stopPropagation();
        if (event.key === "Escape" || (event.key === "Enter" && !event.shiftKey)) {
          event.preventDefault();
          finish();
          window.focus();
        }
      };
      element.addEventListener("blur", finish);
      element.addEventListener("keydown", key);
    },
    [editor, setSelection],
  );

  // --- pointer ------------------------------------------------------------
  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button === 2) return;
    (document.activeElement as HTMLElement | null)?.blur?.();
    event.currentTarget.setPointerCapture(event.pointerId);
    const point = { x: event.clientX, y: event.clientY };
    if (event.button === 1 || space.current || tool === "hand") {
      gesture.current = { kind: "pan", ...point, view: viewRef.current };
      setPanning(true);
      return;
    }
    if (tool !== "select") {
      gesture.current = { kind: "draw", ...point };
      return;
    }
    const target = hit(event);
    if (!target) {
      setSelection(null);
      gesture.current = { kind: "pan", ...point, view: viewRef.current };
      return;
    }
    // A press inside the selected layer keeps it, so it can be dragged.
    const selected = selection?.screen === target.screen ? editor.element : null;
    const keep = selected && !(event.metaKey || event.ctrlKey) && inside(selected, event);
    const next = keep ? selection! : target;
    setSelection(next);
    gesture.current = { kind: "press", ...point, target: next };
  };

  const inside = (element: HTMLElement, event: { clientX: number; clientY: number }) => {
    const screen = design.screens.find((item) => item.id === selection?.screen);
    if (!screen) return false;
    const world = toWorld(local(event));
    const box = element.getBoundingClientRect();
    return world.x - screen.x >= box.left && world.x - screen.x <= box.right && world.y - screen.y >= box.top && world.y - screen.y <= box.bottom;
  };

  const startResize = (edge: "e" | "s" | "se") => (event: ReactPointerEvent<HTMLElement>) => {
    event.stopPropagation();
    if (!selection || !editor.screen) return;
    host.current?.setPointerCapture(event.pointerId);
    const box = editor.element?.getBoundingClientRect() ?? editor.screen;
    gesture.current = { kind: "resize", id: selection.screen, element: editor.element, edge, x: event.clientX, y: event.clientY, width: box.width, height: box.height };
  };

  const startScreenMove = (screen: Screen) => (event: ReactPointerEvent<HTMLElement>) => {
    event.stopPropagation();
    host.current?.setPointerCapture(event.pointerId);
    setSelection({ screen: screen.id, path: null });
    gesture.current = { kind: "screen", id: screen.id, x: event.clientX, y: event.clientY, from: { x: screen.x, y: screen.y } };
  };

  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const now = gesture.current;
    if (!now) {
      if (tool === "select" && !space.current) {
        const target = hit(event);
        setHover((previous) => (previous?.screen === target?.screen && samePath(previous?.path, target?.path) ? previous : target));
      }
      return;
    }
    const dx = event.clientX - now.x;
    const dy = event.clientY - now.y;
    const { z } = viewRef.current;
    if (now.kind === "pan") {
      setView({ ...now.view, x: now.view.x + dx, y: now.view.y + dy });
    } else if (now.kind === "press") {
      if (Math.hypot(dx, dy) < SLOP) return;
      const element = editor.elementOf(now.target);
      const screen = design.screens.find((item) => item.id === now.target.screen);
      if (element && screen) gesture.current = { kind: "layer", id: screen.id, element, x: now.x, y: now.y, left: element.offsetLeft, top: element.offsetTop };
      // Dragging a screen's background moves the canvas, like empty space.
      else gesture.current = { kind: "pan", x: now.x, y: now.y, view: viewRef.current };
    } else if (now.kind === "screen") {
      const x = Math.round(now.from.x + dx / z);
      const y = Math.round(now.from.y + dy / z);
      editor.change((screens) => screens.map((screen) => (screen.id === now.id ? { ...screen, x, y } : screen)), `move:${now.id}`);
    } else if (now.kind === "layer") {
      if (isFree(now.element)) {
        editor.editScreen(now.id, () => {
          now.element.style.left = `${Math.round(now.left + dx / z)}px`;
          now.element.style.top = `${Math.round(now.top + dy / z)}px`;
        }, `move:${now.id}`);
        return;
      }
      const screen = design.screens.find((item) => item.id === now.id);
      const frame = frames.current.get(now.id);
      if (!screen || !frame) return;
      const world = toWorld(local(event));
      const spot = dropAt(frame.document, world.x - screen.x, world.y - screen.y, now.element);
      now.element.style.opacity = "0.4";
      setLine(spot ? { ...spot.line, x: spot.line.x + screen.x, y: spot.line.y + screen.y } : null);
    } else if (now.kind === "resize") {
      const width = Math.max(1, Math.round(now.width + dx / z));
      const height = Math.max(1, Math.round(now.height + dy / z));
      const wide = now.edge !== "s";
      const tall = now.edge !== "e";
      const { element } = now;
      if (element) {
        editor.editScreen(now.id, () => {
          if (wide) element.style.width = `${width}px`;
          if (tall) element.style.height = `${height}px`;
          if (wide) element.style.flexShrink = "0";
        }, `resize:${now.id}`);
      } else {
        editor.change((screens) => screens.map((screen) => (screen.id === now.id ? { ...screen, width: wide ? Math.max(40, width) : screen.width, height: tall ? Math.max(40, height) : screen.height } : screen)), `resize:${now.id}`);
      }
    } else if (now.kind === "draw") {
      const from = toWorld(local({ clientX: now.x, clientY: now.y }));
      const to = toWorld(local(event));
      setDraft({ x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(to.x - from.x), height: Math.abs(to.y - from.y) });
    }
  };

  const onPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    const now = gesture.current;
    gesture.current = null;
    setPanning(space.current);
    setLine(null);
    setDraft(null);
    if (!now) return;
    if (now.kind === "layer" && !isFree(now.element)) {
      const screen = design.screens.find((item) => item.id === now.id);
      const world = toWorld(local(event));
      editor.editScreen(now.id, ({ document }) => {
        const spot = screen ? dropAt(document, world.x - screen.x, world.y - screen.y, now.element) : null;
        now.element.style.removeProperty("opacity");
        if (spot) spot.parent.insertBefore(now.element, spot.before);
        return now.element;
      });
    } else if (now.kind === "draw") {
      finishDrawing(now, event);
    }
  };

  const finishDrawing = (from: { x: number; y: number }, event: { clientX: number; clientY: number }) => {
    const a = toWorld(local({ clientX: from.x, clientY: from.y }));
    const b = toWorld(local(event));
    const dragged = Math.hypot(event.clientX - from.x, event.clientY - from.y) > SLOP;
    const size = { width: Math.round(Math.abs(b.x - a.x)), height: Math.round(Math.abs(b.y - a.y)) };
    const drawnWith = tool;
    setTool("select");
    if (drawnWith === "screen") {
      const spot = dragged ? { x: Math.round(Math.min(a.x, b.x)), y: Math.round(Math.min(a.y, b.y)) } : screenAt(a) ? nextSpot(design.screens) : { x: Math.round(a.x), y: Math.round(a.y) };
      const id = crypto.randomUUID();
      const number = design.screens.length + 1;
      editor.change((screens) => [
        ...screens,
        { id, name: `Screen ${number}`, ...spot, width: dragged ? Math.max(40, size.width) : 390, height: dragged ? Math.max(40, size.height) : 844, html: '<main class="page" style="display:flex;flex-direction:column;gap:16px;padding:24px;background:#ffffff;color:#171717"></main>' },
      ]);
      setSelection({ screen: id, path: null });
      return;
    }
    const screen = screenAt(a);
    if (!screen) return;
    let added: number[] | null = null;
    editor.editScreen(screen.id, ({ document }) => {
      const spot = dropAt(document, a.x - screen.x, a.y - screen.y, null);
      if (!spot) return undefined;
      const element = document.createElement(drawnWith === "text" ? "p" : "div");
      if (drawnWith === "text") {
        element.textContent = "Text";
        element.style.cssText = `margin:0;font-size:16px;line-height:1.5${dragged ? `;width:${size.width}px` : ""}`;
      } else {
        element.style.cssText = `width:${dragged ? Math.max(4, size.width) : 120}px;height:${dragged ? Math.max(4, size.height) : 80}px;background:#e5e5e5;border-radius:10px;flex-shrink:0`;
      }
      spot.parent.insertBefore(element, spot.before);
      added = pathOf(element);
      return element;
    });
    if (drawnWith === "text" && added) startTyping({ screen: screen.id, path: added });
  };

  const onDoubleClick = (event: { clientX: number; clientY: number; metaKey: boolean; ctrlKey: boolean }) => {
    if (tool !== "select") return;
    const screen = editor.screen;
    const frame = screen && frames.current.get(screen.id);
    if (!screen || !frame) return;
    const world = toWorld(local(event));
    const under = frame.document.elementFromPoint(world.x - screen.x, world.y - screen.y);
    const { element } = editor;
    if (element && isText(element)) return startTyping({ screen: screen.id, path: pathOf(element) });
    const inner = element ? pickInside(under, element) : null;
    if (inner) setSelection({ screen: screen.id, path: pathOf(inner) });
  };

  const cursor = panning || tool === "hand" ? (gesture.current?.kind === "pan" ? "cursor-grabbing" : "cursor-grab") : tool === "select" ? "cursor-default" : "cursor-crosshair";

  return (
    <div
      ref={host}
      data-canvas
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onPointerLeave={() => setHover(null)}
      onDoubleClick={onDoubleClick}
      className={cn("relative min-h-0 flex-1 touch-none overflow-hidden bg-[#f1f1f1] select-none dark:bg-[#0a0a0a]", cursor)}
    >
      <div className="absolute top-0 left-0 origin-top-left" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.z})` }}>
        {design.screens.map((screen) => (
          <div key={screen.id} className="absolute" style={{ left: screen.x, top: screen.y }}>
            <Frame screen={screen} onReady={editor.onReady} />
          </div>
        ))}
      </div>

      {design.screens.map((screen) => (
        <button
          key={screen.id}
          type="button"
          onPointerDown={startScreenMove(screen)}
          style={{ left: screen.x * view.z + view.x, top: screen.y * view.z + view.y - 24, maxWidth: Math.max(48, screen.width * view.z) }}
          className={cn("absolute flex h-5 items-center gap-1.5 truncate text-label", selection?.screen === screen.id ? "text-live" : "text-muted-foreground hover:text-foreground")}
        >
          <span className="truncate">{screen.name}</span>
          {drawing === screen.name ? <span className="text-live">drawing</span> : null}
        </button>
      ))}

      <Outline editor={editor} view={view} target={hover} tone="hover" />
      {typing ? null : <Outline editor={editor} view={view} target={selection} tone="selected" onResize={startResize} />}
      {line ? (
        <span
          className="pointer-events-none absolute z-10 rounded-full bg-live"
          style={{ left: line.x * view.z + view.x - 1, top: line.y * view.z + view.y - 1, width: Math.max(2, line.width * view.z), height: Math.max(2, line.height * view.z) }}
        />
      ) : null}
      {draft ? (
        <span
          className="pointer-events-none absolute z-10 border border-live bg-live/10"
          style={{ left: draft.x * view.z + view.x, top: draft.y * view.z + view.y, width: draft.width * view.z, height: draft.height * view.z }}
        />
      ) : null}
    </div>
  );
}

function Outline({
  editor,
  view,
  target,
  tone,
  onResize,
}: {
  editor: DesignEditor;
  view: View;
  target: Selection;
  tone: "hover" | "selected";
  onResize?: (edge: "e" | "s" | "se") => (event: ReactPointerEvent<HTMLElement>) => void;
}) {
  const [box, setBox] = useState<Rect | null>(null);
  // Measured after every render: any edit can move it.
  useLayoutEffect(() => {
    const screen = target && editor.design.screens.find((item) => item.id === target.screen);
    const element = editor.elementOf(target);
    let next: Rect | null = null;
    if (screen) {
      const inner = element?.getBoundingClientRect();
      next = inner
        ? { x: screen.x + inner.left, y: screen.y + inner.top, width: inner.width, height: inner.height }
        : { x: screen.x, y: screen.y, width: screen.width, height: editor.frames.current.get(screen.id)?.height ?? screen.height };
    }
    setBox((now) => (now && next && now.x === next.x && now.y === next.y && now.width === next.width && now.height === next.height ? now : next));
  });
  if (!box) return null;
  const style = { left: box.x * view.z + view.x, top: box.y * view.z + view.y, width: box.width * view.z, height: box.height * view.z };
  const handle = "pointer-events-auto absolute size-2 rounded-[2px] border border-live bg-white";
  return (
    <span className={cn("pointer-events-none absolute border border-live", tone === "hover" && "opacity-70")} style={style}>
      {onResize ? (
        <>
          <span aria-hidden="true" onPointerDown={onResize("e")} className={cn(handle, "top-1/2 -right-1 -translate-y-1/2 cursor-ew-resize")} />
          <span aria-hidden="true" onPointerDown={onResize("s")} className={cn(handle, "-bottom-1 left-1/2 -translate-x-1/2 cursor-ns-resize")} />
          <span aria-hidden="true" onPointerDown={onResize("se")} className={cn(handle, "-right-1 -bottom-1 cursor-nwse-resize")} />
          <span className="tnum absolute top-full left-1/2 mt-2 -translate-x-1/2 rounded-md bg-live px-1.5 py-0.5 text-micro whitespace-nowrap text-white dark:text-black">
            {Math.round(box.width)} × {Math.round(box.height)}
          </span>
        </>
      ) : null}
    </span>
  );
}
