import { Minus, Plus } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { formatBytes } from "@/components/settings/settings-ui";

const STEPS = [0.1, 0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4, 6, 8];
const CHECKS = "repeating-conic-gradient(color-mix(in oklab, currentColor 7%, transparent) 0% 25%, transparent 0% 50%) 0 0 / 16px 16px";

/** A picture on a checkerboard. It starts fitted; the buttons and ⌘ scroll zoom. */
export function Picture({ url, size, name }: { url: string; size?: number; name: string }) {
  const [natural, setNatural] = useState<{ width: number; height: number } | null>(null);
  const [zoom, setZoom] = useState<number | "fit">("fit");
  const image = useRef<HTMLImageElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const shown = () => (zoom === "fit" ? (image.current && natural ? image.current.clientWidth / natural.width : 1) : zoom);
  const step = (by: 1 | -1) => {
    const now = shown();
    setZoom((by > 0 ? STEPS.find((value) => value > now + 0.01) : STEPS.findLast((value) => value < now - 0.01)) ?? now);
  };
  const latest = useRef(step);
  latest.current = step;
  useEffect(() => {
    const node = stage.current;
    if (!node) return;
    let pulled = 0;
    const onWheel = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      pulled += event.deltaY;
      if (Math.abs(pulled) < 24) return;
      latest.current(pulled < 0 ? 1 : -1);
      pulled = 0;
    };
    node.addEventListener("wheel", onWheel, { passive: false });
    return () => node.removeEventListener("wheel", onWheel);
  }, []);
  const button = "grid size-7 place-items-center rounded-lg text-muted-foreground transition-colors row-hover hover:text-foreground";
  return (
    <>
      <div className="flex h-8 shrink-0 items-center gap-1 px-2">
        <span className="tnum min-w-0 flex-1 truncate px-1 text-label text-faint">
          {natural ? `${natural.width} × ${natural.height}` : ""}
          {size ? `${natural ? ", " : ""}${formatBytes(size)}` : ""}
        </span>
        <button type="button" title="Zoom out" aria-label="Zoom out" onClick={() => step(-1)} className={button}>
          <Minus size={13} strokeWidth={1.7} />
        </button>
        <button type="button" onClick={() => setZoom(zoom === "fit" ? 1 : "fit")} title={zoom === "fit" ? "Actual size" : "Fit"} className="tnum h-7 min-w-12 rounded-lg px-1.5 text-label text-muted-foreground transition-colors row-hover hover:text-foreground">
          {zoom === "fit" ? "Fit" : `${Math.round(zoom * 100)}%`}
        </button>
        <button type="button" title="Zoom in" aria-label="Zoom in" onClick={() => step(1)} className={button}>
          <Plus size={13} strokeWidth={1.7} />
        </button>
      </div>
      <div ref={stage} className="grid min-h-0 flex-1 place-items-center overflow-auto p-6">
        <img
          ref={image}
          src={url}
          alt={name}
          draggable={false}
          onLoad={(event) => setNatural({ width: event.currentTarget.naturalWidth, height: event.currentTarget.naturalHeight })}
          className={zoom === "fit" ? "max-h-full max-w-full object-contain" : "max-w-none"}
          style={{ background: CHECKS, ...(zoom === "fit" ? null : { width: (natural?.width ?? 0) * zoom, imageRendering: zoom >= 3 ? "pixelated" : undefined }) }}
        />
      </div>
    </>
  );
}
