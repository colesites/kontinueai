// Drag-to-resize for the panes beside the main one. The width is written
// straight to the elements once per frame, so nothing re-renders until the
// pointer is released, and it is remembered between launches.

import { deviceStore } from "@/lib/device-store";
import { useCallback, useRef, useState } from "react";
import { setPanelResizing } from "@/components/panel/panel-api";

type Options = { key: string; initial: number; min: number; max: number; /** Which side of the pane the handle is on. */ handle: "left" | "right" };

export function usePaneWidth({ key, initial, min, max, handle }: Options) {
  const clamp = useCallback((value: number) => Math.min(max, Math.max(min, value)), [min, max]);
  const [width, setWidth] = useState(() => {
    try {
      const saved = Number(deviceStore.getItem(key));
      return saved > 0 ? clamp(saved) : initial;
    } catch {
      return initial;
    }
  });
  const outer = useRef<HTMLElement | null>(null);
  const inner = useRef<HTMLDivElement | null>(null);

  const save = (value: number) => {
    setWidth(value);
    try {
      deviceStore.setItem(key, String(value));
    } catch {
      // The width still applies for this session.
    }
  };

  const onPointerDown = (event: React.PointerEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const grip = event.currentTarget;
    const { pointerId, clientX: startX } = event;
    const startWidth = width;
    let next = startWidth;
    let frame: number | null = null;
    const apply = () => {
      frame = null;
      if (outer.current) outer.current.style.width = `${next}px`;
      if (inner.current) inner.current.style.width = `${next}px`;
    };
    grip.setPointerCapture(pointerId);
    if (outer.current) outer.current.style.transition = "none";
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
    setPanelResizing(true);
    const onMove = (move: PointerEvent) => {
      const delta = move.clientX - startX;
      next = clamp(startWidth + (handle === "right" ? delta : -delta));
      frame ??= requestAnimationFrame(apply);
    };
    const onUp = () => {
      if (frame !== null) cancelAnimationFrame(frame);
      apply();
      if (outer.current) outer.current.style.transition = "";
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
      if (grip.hasPointerCapture(pointerId)) grip.releasePointerCapture(pointerId);
      grip.removeEventListener("pointermove", onMove);
      grip.removeEventListener("pointerup", onUp);
      grip.removeEventListener("pointercancel", onUp);
      setPanelResizing(false);
      save(next);
    };
    grip.addEventListener("pointermove", onMove);
    grip.addEventListener("pointerup", onUp);
    grip.addEventListener("pointercancel", onUp);
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const grows = (event.key === "ArrowRight") === (handle === "right");
    save(clamp(width + (grows ? 16 : -16)));
  };

  return {
    width,
    outer,
    inner,
    grip: {
      onPointerDown,
      onKeyDown,
      onDoubleClick: () => save(initial),
      tabIndex: 0,
      "aria-orientation": "vertical" as const,
      "aria-valuemin": min,
      "aria-valuemax": max,
      "aria-valuenow": width,
    },
  };
}
