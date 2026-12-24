// How hard the model thinks: one stop per level it offers.

import { type KeyboardEvent, type PointerEvent, useRef } from "react";
import { cn } from "@/lib/utils";

const PAD = 9;

export function EffortSlider<T extends string>({ stops, value, onChange, className }: { stops: { value: T; label: string }[]; value: T | null; onChange: (value: T) => void; className?: string }) {
  const track = useRef<HTMLDivElement>(null);
  const at = Math.max(0, stops.findIndex((stop) => stop.value === value));
  const place = (index: number) => `calc(${PAD}px + (100% - ${PAD * 2}px) * ${stops.length > 1 ? index / (stops.length - 1) : 0})`;
  const go = (index: number) => {
    const next = stops[Math.max(0, Math.min(stops.length - 1, index))];
    if (next && next.value !== value) onChange(next.value);
  };
  const follow = (event: PointerEvent) => {
    const box = track.current?.getBoundingClientRect();
    if (box) go(Math.round(((event.clientX - box.left - PAD) / (box.width - PAD * 2)) * (stops.length - 1)));
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, Home: -stops.length, End: stops.length }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    go(at + step);
  };
  return (
    <div
      ref={track}
      role="slider"
      tabIndex={0}
      aria-label="Reasoning"
      aria-valuemin={0}
      aria-valuemax={stops.length - 1}
      aria-valuenow={at}
      aria-valuetext={stops[at]?.label}
      onKeyDown={onKeyDown}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        follow(event);
      }}
      onPointerMove={(event) => event.currentTarget.hasPointerCapture(event.pointerId) && follow(event)}
      className={cn("relative h-[18px] touch-none rounded-full bg-selected outline-none focus-visible:ring-2 focus-visible:ring-ring", className)}
    >
      <span className="absolute inset-y-0 left-0 rounded-full bg-foreground transition-[width] duration-(--motion-base) ease-(--ease-out)" style={{ width: `calc(${place(at)} + ${PAD}px)` }} />
      {stops.map((stop, index) => (
        <span key={stop.value} title={stop.label} className={cn("absolute top-1/2 size-[3px] -translate-1/2 rounded-full", index < at ? "bg-background/60" : "bg-foreground/45")} style={{ left: place(index) }} />
      ))}
      <span className="absolute top-1/2 size-[18px] -translate-1/2 rounded-full border-2 border-foreground bg-popover transition-[left] duration-(--motion-base) ease-(--ease-out)" style={{ left: place(at) }} />
    </div>
  );
}
