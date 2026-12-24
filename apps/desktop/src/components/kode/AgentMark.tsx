// Which agent a thread runs on, and what it is doing: the agent's logo with a
// turning blue ring while it works, an amber dot when it needs you, and a
// green dot when it finished out of sight.

import { KODE_MODELS } from "@repo/ai/lib/kode";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { useAppSettings } from "@/lib/app-settings";
import type { Attention } from "@/lib/kode-attention";
import { useChatPrefs } from "@/lib/kode-chat-prefs";
import { useBotOfChat } from "@/lib/kode-bots";
import { getProvider, parseCliModelId, providerLogo } from "@/lib/kode-cli";
import { BotFace } from "./BotFace";
import { cn } from "@/lib/utils";

const STATE_LABEL = { needs: "Needs you", working: "Working", done: "Finished" } as const;

/** Logo key for whatever model a thread is set to. */
function useThreadLogo(chatId: string): string {
  const { modelId } = useChatPrefs(chatId);
  const settings = useAppSettings();
  const id = modelId ?? settings.defaultKodeModel;
  const cli = parseCliModelId(id);
  if (cli) {
    const instance = getProvider(cli.instanceId, settings);
    return instance ? providerLogo(instance) : "kontinue";
  }
  return KODE_MODELS.find((model) => model.id === id)?.provider ?? "kontinue";
}

export function AgentMark({ logo, attention = null, className }: { logo: string; attention?: Attention; className?: string }) {
  return (
    <span
      role={attention ? "img" : undefined}
      aria-label={attention ? STATE_LABEL[attention] : undefined}
      className={cn("relative grid size-[18px] shrink-0 place-items-center", className)}
    >
      <ModelSelectorLogo provider={logo} className={attention === "working" ? "size-2.5" : "size-3.5"} />
      {attention === "working" ? (
        <svg viewBox="0 0 18 18" className="live-ring absolute inset-0 text-live" aria-hidden="true">
          <circle cx="9" cy="9" r="8" fill="none" stroke="currentColor" strokeOpacity="0.22" strokeWidth="1.5" />
          <circle cx="9" cy="9" r="8" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeDasharray="14 60" />
        </svg>
      ) : attention ? (
        <span
          className={cn(
            "absolute -right-0.5 -bottom-0.5 size-2 rounded-full ring-2 ring-chrome",
            attention === "needs" ? "bg-caution" : "bg-success",
          )}
        />
      ) : null}
    </span>
  );
}

/** A thread's mark: its agent, or the face of the bot it belongs to. */
export function ThreadMark({ chatId, attention, className }: { chatId: string; attention?: Attention; className?: string }) {
  const bot = useBotOfChat(chatId);
  const logo = useThreadLogo(chatId);
  return bot ? <BotFace face={bot.face} attention={attention} className={className} /> : <AgentMark logo={logo} attention={attention} className={className} />;
}
