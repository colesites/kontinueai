// The foot of the sidebar: older threads, out of the way until you open the list.

import { projectNameOf } from "@/lib/kode-worktree-home";
import { ChevronDown } from "lucide-react";
import { useState } from "react";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { useAttention } from "@/lib/kode-attention";
import { useBots } from "@/lib/kode-bots";
import { isSettled } from "@/lib/kode-settled";
import { useSubagentLinks } from "@/lib/kode-subagent-links";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { formatWhen } from "./SidebarChatRow";

const PAGE = 30;

export function SettledThreads() {
  const { kodeChats, folders, activeChatId, selectChat } = useKodeWorkspace();
  const { settledOpen } = useAppSettings();
  const attention = useAttention();
  const subagents = useSubagentLinks();
  const botChats = new Set(useBots().map((bot) => bot.chatId));
  const [limit, setLimit] = useState(PAGE);
  const now = Date.now();
  const settled = kodeChats
    .filter((chat) => !subagents[chat.id] && !botChats.has(chat.id) && isSettled(chat, { now, attention: attention(chat.id), activeChatId }))
    .sort((a, b) => b.updatedAt - a.updatedAt);
  if (settled.length === 0) return null;
  return (
    <section aria-label="Settled threads" className="shrink-0 border-t border-edge px-2 py-1.5">
      <button
        type="button"
        aria-expanded={settledOpen}
        onClick={() => updateSettings({ settledOpen: !settledOpen })}
        className="flex h-7 w-full items-center gap-2 rounded-lg px-2.5 text-left text-label text-muted-foreground transition-colors row-hover hover:text-foreground"
      >
        <span className="flex-1">Settled</span>
        <span className="tnum">{settled.length}</span>
        <ChevronDown size={13} strokeWidth={1.7} className={cn("transition-transform", !settledOpen && "rotate-180")} />
      </button>
      {settledOpen ? (
        <div className="max-h-[32vh] overflow-y-auto">
          {settled.slice(0, limit).map((chat) => (
            <button
              key={chat.id}
              type="button"
              onClick={() => selectChat(chat.id)}
              title={projectNameOf(chat.projectId, folders) ?? undefined}
              className="flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-body text-muted-foreground transition-colors row-hover hover:text-foreground"
            >
              <span className="min-w-0 flex-1 truncate">{chat.title}</span>
              <span className="tnum shrink-0 text-caption text-faint">{formatWhen(chat.updatedAt)}</span>
            </button>
          ))}
          {settled.length > limit ? (
            <button type="button" onClick={() => setLimit(limit + PAGE)} className="h-7 px-2.5 text-label text-faint hover:text-foreground">
              {settled.length - limit} more
            </button>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
