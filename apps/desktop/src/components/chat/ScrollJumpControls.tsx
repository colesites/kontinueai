import { ArrowDown, ArrowUp } from "lucide-react";
import type { CSSProperties } from "react";
import { cn } from "@/lib/utils";

type ScrollJumpControlsProps = {
  showTop: boolean;
  showLatest: boolean;
  onTop: () => void;
  onLatest: () => void;
  className?: string;
  style?: CSSProperties;
};

const pill = "btn-quiet jump-pill pointer-events-auto h-7 text-label animate-in fade-in zoom-in-95 duration-150";

/** Above the composer while you read further up: to the newest message, or the first. */
export function ScrollJumpControls({ showTop, showLatest, onTop, onLatest, className, style }: ScrollJumpControlsProps) {
  if (!showLatest) return null;
  return (
    <div className={cn("pointer-events-none absolute left-1/2 z-30 flex -translate-x-1/2 items-center gap-1.5", className)} style={style}>
      <button type="button" onClick={onLatest} className={cn(pill, "flex items-center gap-1.5 rounded-lg pr-2.5 pl-2")}>
        <ArrowDown size={13} strokeWidth={1.8} />
        Latest
      </button>
      {showTop ? (
        <button type="button" onClick={onTop} title="Back to the start" aria-label="Back to the start" className={cn(pill, "grid w-7 place-items-center rounded-lg")}>
          <ArrowUp size={13} strokeWidth={1.8} />
        </button>
      ) : null}
    </div>
  );
}
