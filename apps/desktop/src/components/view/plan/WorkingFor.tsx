// The first line of a reply that is still being worked on.

import { Shimmer } from "@/components/ai-elements/shimmer";
import { formatElapsed, useClock } from "@/lib/kode-attention";

export function WorkingFor({ since }: { since?: number }) {
  const now = useClock();
  const elapsed = since ? now - since : 0;
  if (elapsed < 1000) return <Shimmer className="min-h-6 text-body">Working</Shimmer>;
  return (
    <p className="tnum flex min-h-6 items-center text-body text-muted-foreground">
      Working for {formatElapsed(elapsed)}
    </p>
  );
}
