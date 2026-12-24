// While a tab is dragged: drop it on a pane's edge to split there, or in the
// middle to move it in.

import { useState } from "react";
import type { SplitDirection } from "@/lib/kode-panes";
import { cn } from "@/lib/utils";
import { TAB_DRAG_TYPE } from "./PaneTabs";

type Zone = "left" | "right" | "top" | "bottom" | "middle";
const EDGE = 0.25;

function zoneAt(event: React.DragEvent): Zone {
  const box = event.currentTarget.getBoundingClientRect();
  const x = (event.clientX - box.left) / box.width;
  const y = (event.clientY - box.top) / box.height;
  const nearest = Math.min(x, 1 - x, y, 1 - y);
  if (nearest > EDGE) return "middle";
  return nearest === x ? "left" : nearest === 1 - x ? "right" : nearest === y ? "top" : "bottom";
}

const AREA: Record<Zone, string> = {
  left: "inset-y-0 left-0 w-1/2",
  right: "inset-y-0 right-0 w-1/2",
  top: "inset-x-0 top-0 h-1/2",
  bottom: "inset-x-0 bottom-0 h-1/2",
  middle: "inset-0",
};

export function PaneDrop({ onMove, onSplit }: { onMove: (tab: string) => void; onSplit: (tab: string, dir: SplitDirection, before: boolean) => void }) {
  const [zone, setZone] = useState<Zone | null>(null);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: a drop target; tabs also split and move from their menu
    <div
      onDragOver={(event) => {
        if (!event.dataTransfer.types.includes(TAB_DRAG_TYPE)) return;
        event.preventDefault();
        setZone(zoneAt(event));
      }}
      onDragLeave={() => setZone(null)}
      onDrop={(event) => {
        const tab = event.dataTransfer.getData(TAB_DRAG_TYPE);
        const at = zoneAt(event);
        setZone(null);
        if (!tab) return;
        event.preventDefault();
        if (at === "middle") onMove(tab);
        else onSplit(tab, at === "left" || at === "right" ? "row" : "column", at === "left" || at === "top");
      }}
      className="absolute inset-0 z-40"
    >
      {zone ? <div className={cn("pointer-events-none absolute m-1.5 rounded-xl border border-edge-strong bg-hover transition-all duration-100", AREA[zone], zone === "left" || zone === "right" ? "w-[calc(50%-12px)]" : zone === "top" || zone === "bottom" ? "h-[calc(50%-12px)]" : null)} /> : null}
    </div>
  );
}
