// Threads waiting on you, from every project, at the top of the sidebar.
// Allow, deny or pick an option here without leaving what you are doing.

import { projectNameOf } from "@/lib/kode-worktree-home";
import { ThreadMark } from "@/components/kode/AgentMark";
import { useKodeAgentRuntime } from "@/lib/kode-agent-runtime";
import { formatElapsed, runStartedAt, useClock, useQueue } from "@/lib/kode-attention";
import { type KodeChat, useKodeWorkspace } from "@/lib/kode-workspace";
import { PendingAnswer, pendingQuestion } from "./PendingAnswer";

function QueueItem({ chat, project }: { chat: KodeChat; project: string | undefined }) {
  const { activeChatId, selectChat } = useKodeWorkspace();
  const { pendingByChat } = useKodeAgentRuntime();
  const now = useClock();
  const started = runStartedAt(chat.id);
  const step = pendingByChat[chat.id]?.[0];
  const open = () => selectChat(chat.id);
  return (
    <div className="rounded-lg border border-caution/30 bg-caution/[0.06]">
      <button type="button" onClick={open} aria-current={activeChatId === chat.id ? "page" : undefined} className="flex w-full items-start gap-2 px-2.5 pt-2 pb-1.5 text-left">
        <ThreadMark chatId={chat.id} attention="needs" className="mt-px" />
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2">
            <span className="min-w-0 flex-1 truncate text-body text-foreground">{chat.title}</span>
            {started ? <span className="tnum shrink-0 text-caption text-faint">{formatElapsed(now - started)}</span> : null}
          </span>
          <span className="mt-px line-clamp-2 text-label text-muted-foreground">{step ? pendingQuestion(step) : project}</span>
        </span>
      </button>
      {step ? (
        <div className="px-2.5 pb-2.5">
          <PendingAnswer step={step} onOpen={open} />
        </div>
      ) : null}
    </div>
  );
}

export function SidebarQueue() {
  const { kodeChats, folders } = useKodeWorkspace();
  const waiting = useQueue(kodeChats).filter((item) => item.attention === "needs");
  if (waiting.length === 0) return null;
  return (
    <section aria-label="Needs you" className="space-y-1">
      <h2 className="flex h-6 items-center gap-1.5 px-2.5 text-label text-caution">
        Needs you
        <span className="tnum">{waiting.length}</span>
      </h2>
      {waiting.map(({ chat }) => (
        <QueueItem key={chat.id} chat={chat} project={projectNameOf(chat.projectId, folders)} />
      ))}
    </section>
  );
}
