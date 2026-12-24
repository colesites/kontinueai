// A bot's thread before it has done anything: who it is and when it starts.

import { openBot } from "@/components/kode/BotDialog";
import { BotFace } from "@/components/kode/BotFace";
import { describeSchedule, useAutomations, useRunAutomation } from "@/lib/kode-automations";
import type { Bot } from "@/lib/kode-bots";

export function BotIntro({ bot }: { bot: Bot }) {
  const work = useAutomations().filter((item) => item.botId === bot.id);
  const run = useRunAutomation();
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto px-6 text-center">
      <BotFace face={bot.face} className="size-12" />
      <h1 className="mt-4 text-2xl font-semibold tracking-tight">{bot.name}</h1>
      <p className="mt-1.5 max-w-[440px] text-body text-pretty text-muted-foreground">{bot.job || "Say what it should do. It remembers this thread."}</p>
      <div className="mt-5 flex flex-col items-center gap-1">
        {work.map((item) => (
          <p key={item.id} className="flex items-center gap-1 text-label text-muted-foreground">
            {item.name}, {describeSchedule(item)}
            <button type="button" onClick={() => void run(item)} className="h-7 rounded-lg px-2 text-foreground row-hover">
              Run now
            </button>
          </p>
        ))}
        <button type="button" onClick={() => openBot(bot.id)} className="h-7 rounded-lg px-2 text-label text-muted-foreground row-hover hover:text-foreground">
          {work.length > 0 ? "Edit" : "Give it a schedule"}
        </button>
      </div>
    </div>
  );
}
