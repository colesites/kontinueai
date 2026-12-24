// A chat that is still being brought in from a shared link.

import { Loader2 } from "lucide-react";

/** Shown in a chat while its import is still running. */
export function ImportProgress({ percent, stage }: { percent: number; stage: string }) {
  return (
    <div role="status" className="mx-auto mt-10 w-full max-w-md text-center">
      <Loader2 size={18} className="mx-auto mb-3 animate-spin text-brand" />
      <p className="text-body font-medium">Importing this chat</p>
      <p className="mt-1 text-label text-muted-foreground">{stage}</p>
      <div className="mt-3 h-1 overflow-hidden rounded-full bg-hover">
        <div className="h-full rounded-full bg-[var(--brand)] transition-[width] duration-500" style={{ width: `${Math.max(4, Math.min(100, percent))}%` }} />
      </div>
    </div>
  );
}
