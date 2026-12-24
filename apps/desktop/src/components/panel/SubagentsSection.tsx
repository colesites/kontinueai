// The sub-agents this thread started: logo, name, how it is going, how long.

import { Bot, Square } from "lucide-react";
import { fanOutItems } from "@/components/chat/FanOutGroup";
import { formatElapsed, useClock } from "@/lib/kode-attention";
import { stopFanOutRun, useFanOuts } from "@/lib/kode-fanout";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { Group, SmallButton } from "./environment-ui";

const STATUS = {
  queued: ["Queued", "text-muted-foreground"],
  working: ["Working", "text-live"],
  done: ["Done", "text-muted-foreground"],
  error: ["Failed", "text-danger"],
  stopped: ["Stopped", "text-muted-foreground"],
} as const;

export function SubagentsSection() {
  const { activeChatId, selectChat } = useKodeWorkspace();
  const fanOuts = useFanOuts().filter((fanOut) => fanOut.parentChatId && fanOut.parentChatId === activeChatId);
  const runs = fanOuts.flatMap((fanOut) => fanOut.runs);
  const working = runs.filter((run) => run.status === "running" || run.status === "starting" || run.status === "queued").length;
  const now = useClock(working > 0);
  if (runs.length === 0) return null;
  const items = fanOuts.flatMap((fanOut) => fanOutItems(fanOut, selectChat));
  return (
    <Group title={working ? `Sub-agents, ${working} working` : "Sub-agents"}>
      {items.map((item, index) => {
        const run = runs[index];
        const [label, tone] = STATUS[item.status];
        return (
          <div key={item.key} className="flex h-8 min-w-0 items-center gap-2.5 rounded-lg px-2.5 text-body row-hover">
            <button type="button" disabled={!item.onOpen} onClick={item.onOpen} title={item.onOpen ? "Open its thread" : undefined} className="flex min-w-0 flex-1 items-center gap-2.5 text-left disabled:cursor-default">
              <span className="grid size-4 shrink-0 place-items-center">{item.icon ?? <Bot size={14} strokeWidth={1.6} className="text-muted-foreground" />}</span>
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              <span className={cn("shrink-0 text-label", tone)}>{label}</span>
              {run.status === "queued" ? null : <span className="tnum shrink-0 text-label text-faint">{formatElapsed((run.finishedAt ?? now) - run.startedAt)}</span>}
            </button>
            {item.status === "working" || item.status === "queued" ? (
              <SmallButton label={`Stop ${item.label}`} onClick={() => stopFanOutRun(run.id)} className="-mr-1">
                <Square size={9} fill="currentColor" />
              </SmallButton>
            ) : null}
          </div>
        );
      })}
    </Group>
  );
}
