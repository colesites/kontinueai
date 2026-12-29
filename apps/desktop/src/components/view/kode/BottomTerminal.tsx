// The terminal along the bottom of the window. Every project keeps its own
// shells, and they keep running while it is hidden.

import { deviceStore } from "@/lib/device-store";
import { PanelBottomClose } from "lucide-react";
import { useRef, useState } from "react";
import { setPanelResizing } from "@/components/panel/panel-api";
import { TerminalTab } from "@/components/panel/TerminalTab";
import type { TerminalRun } from "@/lib/kode-panel";
import { cn } from "@/lib/utils";

const HEIGHT_KEY = "kontinue.terminal.height";
const MIN = 120;
const DEFAULT = 260;

function savedHeight() {
  const height = Number(deviceStore.getItem(HEIGHT_KEY));
  return height >= MIN ? height : DEFAULT;
}

export function BottomTerminal({ open, visible, root, run, onClose }: { /** The last command something asked to run, and where. */ run?: TerminalRun & { nonce: number; root: string | null }; open: boolean; /** On screen, not behind another page. */ visible: boolean; root: string | null; onClose: () => void }) {
  const [height, setHeight] = useState(savedHeight);
  const box = useRef<HTMLElement>(null);
  // Mounted from the first time it is opened there.
  const [roots, setRoots] = useState<(string | null)[]>([]);
  if (open && !roots.includes(root)) setRoots([...roots, root]);

  const save = (next: number) => {
    const limit = Math.max(MIN, (box.current?.parentElement?.clientHeight ?? 800) - 160);
    const value = Math.min(limit, Math.max(MIN, next));
    setHeight(value);
    deviceStore.setItem(HEIGHT_KEY, String(Math.round(value)));
  };
  const drag = (event: React.PointerEvent<HTMLHRElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const grip = event.currentTarget;
    const from = event.clientY;
    grip.setPointerCapture(event.pointerId);
    setPanelResizing(true);
    grip.onpointermove = (move) => save(height + from - move.clientY);
    grip.onpointerup = grip.onpointercancel = () => {
      grip.onpointermove = grip.onpointerup = grip.onpointercancel = null;
      setPanelResizing(false);
    };
  };

  return (
    <section ref={box} aria-label="Terminal" inert={!open} className={cn("relative shrink-0 overflow-hidden", open && "border-t border-edge")} style={{ height: open ? height : 0, maxHeight: "calc(100% - 160px)" }}>
      <hr
        aria-label="Resize the terminal"
        aria-orientation="horizontal"
        aria-valuemin={MIN}
        aria-valuenow={Math.round(height)}
        tabIndex={open ? 0 : -1}
        onPointerDown={drag}
        onDoubleClick={() => save(DEFAULT)}
        onKeyDown={(event) => {
          if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
          event.preventDefault();
          save(height + (event.key === "ArrowUp" ? 16 : -16));
        }}
        className="absolute inset-x-0 top-0 z-10 m-0 h-1.5 cursor-row-resize border-0 bg-transparent outline-none focus-visible:bg-ring/40"
      />
      {roots.map((item) => (
        <div key={item ?? ""} className={cn("absolute inset-0 flex flex-col", item !== root && "invisible")}>
          <TerminalTab
            projectPath={item}
            visible={open && visible && item === root}
            run={run?.root === item ? run : undefined}
            onEmpty={onClose}
            actions={
              <button type="button" title="Hide terminal" aria-label="Hide terminal" onClick={onClose} className="grid size-6 shrink-0 place-items-center rounded-md text-faint row-hover hover:text-foreground">
                <PanelBottomClose size={14} strokeWidth={1.6} />
              </button>
            }
          />
        </div>
      ))}
    </section>
  );
}
