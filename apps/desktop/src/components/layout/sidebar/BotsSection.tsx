// Bots at the top of the sidebar: who they are, and what they have for you.

import { ChevronRight, MoreHorizontal, Pencil, Play, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { openBot, useRetireBot } from "@/components/kode/BotDialog";
import { BotFace } from "@/components/kode/BotFace";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { useActivity, useAttention } from "@/lib/kode-attention";
import { useAutomations, useRunAutomation } from "@/lib/kode-automations";
import { type Bot, botLine, useBots, useBotThreads } from "@/lib/kode-bots";
import { formatResetTime } from "@/lib/kode-limits";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { formatWhen } from "./SidebarChatRow";

const iconButton = "grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground transition-colors row-hover hover:text-foreground";

function BotRow({ bot }: { bot: Bot }) {
  const { activeChatId, kodeChats, selectChat } = useKodeWorkspace();
  const { thread } = useBotThreads();
  const attention = useAttention()(bot.chatId ?? "");
  const activity = useActivity(bot.chatId ?? "");
  const work = useAutomations().filter((item) => item.botId === bot.id);
  const run = useRunAutomation();
  const [menuOpen, setMenuOpen] = useState(false);
  const retire = useRetireBot();
  const chat = kodeChats.find((item) => item.id === bot.chatId);
  const active = !!bot.chatId && activeChatId === bot.chatId;
  const line = botLine(bot, { attention, activity, work }, (at) => `at ${formatResetTime(at, Date.now())}`);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: right-click opens the same menu as the button
    <div
      onContextMenu={(event) => {
        event.preventDefault();
        setMenuOpen(true);
      }}
      className={cn("group/bot relative flex items-center rounded-lg transition-colors", active ? "bg-selected" : "row-hover")}
    >
      <button type="button" aria-current={active ? "page" : undefined} onClick={() => void thread(bot.id).then(selectChat)} className="flex min-w-0 flex-1 items-center gap-2.5 py-1.5 pr-2 pl-2.5 text-left">
        <BotFace face={bot.face} attention={attention} className="size-6" />
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2 text-body">
            <span className={cn("min-w-0 flex-1 truncate", attention === "done" && "font-semibold")}>{bot.name}</span>
            {chat ? <span className={cn("tnum shrink-0 text-caption text-faint", menuOpen ? "invisible" : "group-hover/bot:invisible")}>{formatWhen(chat.updatedAt)}</span> : null}
          </span>
          <span className={cn("block truncate text-label", attention === "needs" ? "text-caution" : "text-muted-foreground")}>{line}</span>
        </span>
        <ChevronRight size={13} strokeWidth={1.7} className="shrink-0 text-faint" />
      </button>
      <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
        <DropdownMenuTrigger asChild>
          <button type="button" aria-label={`Actions for ${bot.name}`} className={cn(iconButton, "absolute top-1 right-1.5 opacity-0 group-hover/bot:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100")}>
            <MoreHorizontal size={14} strokeWidth={1.6} />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" sideOffset={4} className="w-52">
          {work.map((item) => (
            <DropdownMenuItem key={item.id} onSelect={() => void run(item)}>
              <Play />
              <span className="truncate">Run {item.name} now</span>
            </DropdownMenuItem>
          ))}
          {work.length > 0 ? <DropdownMenuSeparator /> : null}
          <DropdownMenuItem onSelect={() => openBot(bot.id)}>
            <Pencil />
            Edit
          </DropdownMenuItem>
          <DropdownMenuItem variant="destructive" onSelect={() => void retire(bot)}>
            <Trash2 />
            Remove
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

export function BotsSection() {
  const bots = useBots();
  const { botsHidden } = useAppSettings();
  if (botsHidden && bots.length === 0) return null;
  return (
    <section aria-label="Bots">
      <div className="flex h-7 items-center justify-between pr-0.5 pl-2.5">
        <h2 className="text-label text-muted-foreground">Bots</h2>
        <button type="button" onClick={() => openBot("new")} title="New bot" aria-label="New bot" className={iconButton}>
          <Plus size={14} strokeWidth={1.6} />
        </button>
      </div>
      {bots.map((bot) => (
        <BotRow key={bot.id} bot={bot} />
      ))}
      {bots.length === 0 ? (
        <div className="group/none flex h-8 items-center rounded-lg text-muted-foreground transition-colors row-hover hover:text-foreground">
          <button type="button" onClick={() => openBot("new")} className="flex h-full min-w-0 flex-1 items-center gap-2.5 pl-2.5 text-left text-label">
            <BotFace face={0} className="opacity-70" />
            <span className="truncate">Give a bot a job and a schedule</span>
          </button>
          <button
            type="button"
            title="New bot stays in Automations"
            onClick={() => updateSettings({ botsHidden: true })}
            className="hidden shrink-0 px-2.5 text-label text-faint group-hover/none:block hover:text-foreground focus-visible:block"
          >
            Hide
          </button>
        </div>
      ) : null}
    </section>
  );
}
