// The context section of the composer's context popover.

import { UsageBar } from "@/components/usage/KodeUsageCard";
import { formatContextPercent } from "@/lib/kode-context-usage";

export function ChatContextSummary({ used, max }: { used: number; max: number }) {
  const pct = max > 0 ? Math.min(100, (used / max) * 100) : 0;
  const compact = new Intl.NumberFormat("en-US", { notation: "compact" });
  return (
    <>
      <div className="flex items-baseline justify-between text-body">
        <span>Context</span>
        <span className="tnum text-label text-muted-foreground">
          {compact.format(used)} of {compact.format(max)}, {formatContextPercent(used, max)}
        </span>
      </div>
      <UsageBar pct={pct} />
      <p className="text-label leading-relaxed text-muted-foreground">Older messages are shortened when it fills up.</p>
    </>
  );
}
