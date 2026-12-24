// The top left of the window: our logo and the sidebar button beside the
// traffic lights. Back / forward sit at the sidebar's right edge like a
// browser's, and move here when it is closed.

import { ArrowLeft, ArrowRight, PanelLeft } from "lucide-react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { useSidebar } from "@/components/ui/sidebar";
import { useCornerIsFree } from "@/hooks/use-is-fullscreen";
import { keyLabel, runCommand, useBindings } from "@/lib/kode-keybindings";
import { cn } from "@/lib/utils";

export const chromeButton =
  "grid size-6 shrink-0 place-items-center rounded-md text-faint transition-colors row-hover hover:text-foreground data-[state=open]:text-foreground";

export function BackForward({ className }: { className?: string }) {
  const bindings = useBindings();
  const hint = (id: string) => (bindings[id] ? ` (${keyLabel(bindings[id])})` : "");
  return (
    <div className={cn("flex items-center", className)}>
      <button type="button" onClick={() => runCommand("nav.back")} title={`Back${hint("nav.back")}`} aria-label="Back" className={chromeButton}>
        <ArrowLeft size={14} strokeWidth={1.7} />
      </button>
      <button type="button" onClick={() => runCommand("nav.forward")} title={`Forward${hint("nav.forward")}`} aria-label="Forward" className={chromeButton}>
        <ArrowRight size={14} strokeWidth={1.7} />
      </button>
    </div>
  );
}

/** Room the traffic lights and these buttons take when nothing sits under them. */
export const CONTROLS_WIDTH = 226;

export function WindowControls({ hasSidebar }: { hasSidebar: boolean }) {
  const { toggleSidebar, state } = useSidebar();
  const bindings = useBindings();
  const cornerIsFree = useCornerIsFree();
  const open = hasSidebar && state === "expanded";
  const label = state === "collapsed" ? "Show sidebar" : "Hide sidebar";
  return (
    <div className={cn("pointer-events-none absolute top-0 z-30 flex h-10 items-center gap-1.5 *:pointer-events-auto", cornerIsFree ? "left-4" : "left-[86px]")}>
      <span className="pointer-events-none! mr-1 grid size-6 place-items-center">
        <ModelSelectorLogo provider="kontinue" className="size-[18px]" />
      </span>
      {hasSidebar ? (
        <button type="button" onClick={toggleSidebar} title={`${label}${bindings["app.sidebar"] ? ` (${keyLabel(bindings["app.sidebar"])})` : ""}`} aria-label={label} className={chromeButton}>
          <PanelLeft size={15} strokeWidth={1.6} />
        </button>
      ) : null}
      {open ? null : <BackForward />}
    </div>
  );
}
