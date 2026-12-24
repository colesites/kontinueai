import { useAttention } from "@/lib/kode-attention";
import { cn } from "@/lib/utils";

/** A dot beside a collapsed project when one of its threads is working or needs you. */
export function ProjectStatusRollup({ chatIds }: { chatIds: string[] }) {
  const attention = useAttention();
  const states = chatIds.map(attention);
  const state = states.includes("needs") ? "needs" : states.includes("done") ? "done" : states.includes("working") ? "working" : null;
  if (!state) return null;
  const count = states.filter((item) => item === state).length;
  const label = state === "needs" ? `${count} waiting for your answer` : state === "done" ? `${count} finished` : `${count} working`;
  return (
    <span
      role="img"
      title={label}
      aria-label={label}
      className={cn("size-1.5 shrink-0 rounded-full", state === "needs" ? "bg-caution" : state === "done" ? "bg-success" : "bg-live")}
    />
  );
}
