// Why a turn ended early, under what it had written so far.

import { CircleAlert } from "lucide-react";

export function TurnStopped({ reason, onContinue }: { reason: string; /** Only on the newest reply. */ onContinue?: () => void }) {
  return (
    <div role="alert" className="flex items-start gap-2 text-body">
      <CircleAlert size={14} strokeWidth={1.7} className="mt-[5px] shrink-0 text-danger" />
      <p className="min-w-0 leading-6 [overflow-wrap:anywhere]">
        <span className="text-danger">Stopped early.</span> <span className="text-muted-foreground">{reason}</span>
        {onContinue ? (
          <button type="button" onClick={onContinue} className="ml-2 font-medium underline-offset-3 hover:underline">
            Continue
          </button>
        ) : null}
      </p>
    </div>
  );
}
