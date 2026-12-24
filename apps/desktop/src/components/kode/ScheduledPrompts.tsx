import { AlarmClock, ChevronDown, Clock, X } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { formatCountdown, formatResetTime } from "@/lib/kode-limits";
import { RESET_BUFFER_MS, type ScheduledPrompt } from "@/lib/kode-schedule";

const HOUR = 3_600_000;

/** Preset send times when the reset time is unknown (or as alternatives). */
function presetTimes(now: number): { label: string; at: number }[] {
  const tomorrow9 = new Date(now);
  tomorrow9.setDate(tomorrow9.getDate() + 1);
  tomorrow9.setHours(9, 0, 0, 0);
  return [
    { label: "In 1 hour", at: now + HOUR },
    { label: "In 3 hours", at: now + 3 * HOUR },
    { label: "In 5 hours", at: now + 5 * HOUR },
    { label: "Tomorrow at 9 AM", at: tomorrow9.getTime() },
  ];
}

/** Shown under a turn that stopped on a usage limit. */
export function LimitCard({
  resetAt,
  now,
  canSchedule,
  onSchedule,
  onUseAnotherModel,
  switchTo = [],
}: {
  /** Other signed-in accounts of the same provider to retry on right away. */
  switchTo?: { id: string; label: string; onSwitch: () => void }[];
  resetAt: number | null;
  now: number;
  /** False for a chat that was never saved (nothing to send into later). */
  canSchedule: boolean;
  onSchedule: (fireAt: number) => void;
  onUseAnotherModel: () => void;
}) {
  const known = resetAt !== null && resetAt > now;
  return (
    <div className="mt-3 flex flex-wrap items-center gap-2.5 rounded-xl border border-edge py-2 pr-2 pl-3.5">
      <AlarmClock size={14} strokeWidth={1.7} className="shrink-0 text-caution" />
      <p className="min-w-48 flex-1 text-body">
        {known
          ? `You hit a limit. It resets at ${formatResetTime(resetAt, now)}, ${formatCountdown(resetAt, now)}.`
          : "You hit a usage limit."}
      </p>
      <div className="flex shrink-0 flex-wrap items-center gap-1.5">
        {switchTo.map((account) => (
          <button
            key={account.id}
            type="button"
            onClick={account.onSwitch}
            title={`Switch this chat to ${account.label} and send the prompt again`}
            className="btn-primary flex h-7 items-center rounded-lg px-2.5 text-label font-medium"
          >
            Switch to {account.label}
          </button>
        ))}
        <button
          type="button"
          onClick={onUseAnotherModel}
          className="btn-quiet flex h-7 items-center rounded-lg px-2.5 text-label"
        >
          Use another model
        </button>
        {canSchedule ? (
          <div className="flex items-center">
            {known ? (
              <button
                type="button"
                onClick={() => onSchedule(resetAt + RESET_BUFFER_MS)}
                className="btn-primary flex h-7 items-center rounded-l-lg pr-2 pl-2.5 text-label font-medium"
              >
                Send when it resets
              </button>
            ) : null}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <button
                  type="button"
                  aria-label="Pick a time to send"
                  className={
                    known
                      ? "btn-primary ml-px flex h-7 items-center rounded-r-lg px-1.5"
                      : "btn-primary flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label font-medium"
                  }
                >
                  {known ? null : (
                    "Send later"
                  )}
                  <ChevronDown size={12} />
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" side="top" sideOffset={8} className="w-52">
                {presetTimes(now).map((preset) => (
                  <DropdownMenuItem
                    key={preset.label}
                    onSelect={() => onSchedule(preset.at)}
                    className="justify-between"
                  >
                    {preset.label}
                    <span className="tnum text-label text-faint">
                      {formatResetTime(preset.at, now)}
                    </span>
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        ) : null}
      </div>
    </div>
  );
}

/** Prompts queued for this thread. */
export function ScheduledBar({
  items,
  now,
  modelName,
  onSendNow,
  onCancel,
}: {
  items: ScheduledPrompt[];
  now: number;
  modelName: (modelId: string) => string;
  onSendNow: (item: ScheduledPrompt) => void;
  onCancel: (item: ScheduledPrompt) => void;
}) {
  return (
    <div className="w-full min-w-0 space-y-1">
      {items.map((item) => (
        <div key={item.id} className="flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-label">
          <Clock size={13} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
          <span className="min-w-0 flex-1 truncate">
            {item.fireAt <= now ? "Sending now" : `Sends ${formatCountdown(item.fireAt, now)}`}
            <span className="text-muted-foreground">
              {item.fireAt <= now ? "" : ` at ${formatResetTime(item.fireAt, now)}`} with {modelName(item.modelId)}: {item.text}
            </span>
          </span>
          <button type="button" onClick={() => onSendNow(item)} className="h-6 shrink-0 rounded-md px-2 text-muted-foreground row-hover hover:text-foreground">
            Send now
          </button>
          <button
            type="button"
            aria-label="Cancel scheduled prompt"
            onClick={() => onCancel(item)}
            className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground row-hover hover:text-foreground"
          >
            <X size={12} />
          </button>
        </div>
      ))}
    </div>
  );
}
