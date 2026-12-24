// The pieces the Environment panel is made of: groups of icon rows between
// hairlines.

import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Group({ title, action, children }: { title?: ReactNode; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="border-b border-edge p-1.5 last:border-0">
      {title ? (
        <div className="flex h-7 items-center justify-between pr-1 pl-2.5">
          <h3 className="text-label text-faint">{title}</h3>
          {action}
        </div>
      ) : null}
      {children}
    </section>
  );
}

const line = "flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-body";

export function Line({ icon, end, className, children }: { icon: ReactNode; end?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <div className={cn(line, className)}>
      <span className="grid size-4 shrink-0 place-items-center text-muted-foreground">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {end}
    </div>
  );
}

/** A line that does something; menus put their trigger props on it. */
export function LineButton({ icon, end, className, children, ...props }: { icon: ReactNode; end?: ReactNode } & ComponentProps<"button">) {
  return (
    <button type="button" {...props} className={cn(line, "transition-colors row-hover disabled:opacity-45 data-[state=open]:bg-selected", className)}>
      <span className="grid size-4 shrink-0 place-items-center text-muted-foreground">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {end}
    </button>
  );
}

export function SmallButton({ label, className, children, ...props }: { label: string } & ComponentProps<"button">) {
  return (
    <button type="button" title={label} aria-label={label} {...props} className={cn("grid size-6 shrink-0 place-items-center rounded-md text-faint transition-colors row-hover hover:text-foreground", className)}>
      {children}
    </button>
  );
}
