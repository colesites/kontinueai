// The strip along the top of the Kode and Chat screens, level with the traffic
// lights. Empty space drags the window, and it makes room for the window
// controls when the sidebar is closed.

import type { ReactNode } from "react";
import { useSidebar } from "@/components/ui/sidebar";
import { useCornerIsFree } from "@/hooks/use-is-fullscreen";
import { cn } from "@/lib/utils";

export function ViewHeader({ children, className, corner = true }: { children?: ReactNode; className?: string; /** It sits in the window's top left corner. */ corner?: boolean }) {
  const { state } = useSidebar();
  const cornerIsFree = useCornerIsFree();
  return (
    <header
      data-tauri-drag-region
      className={cn(
        "flex h-10 w-full shrink-0 items-center gap-1 border-b border-edge pr-1.5 transition-[padding] duration-(--motion-slow) ease-(--ease-out)",
        corner && state === "collapsed" ? (cornerIsFree ? "pl-[132px]" : "pl-[204px]") : "pl-1.5",
        className,
      )}
    >
      {children}
    </header>
  );
}

/** A screen without tabs or sidebar: one row with its name and controls, then
 *  the content. `tabs` is a second row under it. */
export function Page({
  title,
  count,
  controls,
  actions,
  tabs,
  children,
  className,
}: {
  title: string;
  count?: number;
  /** Beside the title: source switches, project pickers. */
  controls?: ReactNode;
  /** At the right edge. */
  actions?: ReactNode;
  tabs?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-2.5 border-b border-edge px-5">
        <h1 className="text-lead font-semibold">{title}</h1>
        {count !== undefined ? (
          <span className="tnum grid h-5 min-w-5 place-items-center rounded-full bg-selected px-1.5 text-caption text-muted-foreground">{count}</span>
        ) : null}
        {controls}
        <div className="min-w-2 flex-1" />
        {actions}
      </header>
      {tabs ? <div className="flex h-11 shrink-0 items-center gap-4 border-b border-edge px-5">{tabs}</div> : null}
      <div className={cn("min-h-0 flex-1 overflow-y-auto", className)}>{children}</div>
    </div>
  );
}

/** Underlined tabs for a page's second row. */
export function PageTab({ active, onClick, children, count }: { active: boolean; onClick: () => void; children: ReactNode; count?: number }) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={active}
      onClick={onClick}
      className={cn(
        "relative flex h-full items-center gap-1.5 text-body transition-colors",
        active ? "text-foreground after:absolute after:inset-x-0 after:bottom-0 after:h-px after:bg-foreground" : "text-muted-foreground hover:text-foreground",
      )}
    >
      {children}
      {count ? <span className="tnum text-label text-faint">{count}</span> : null}
    </button>
  );
}
