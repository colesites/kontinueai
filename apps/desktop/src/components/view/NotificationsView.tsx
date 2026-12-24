// Notifications: what your threads reported, newest first.

import { projectNameOf } from "@/lib/kode-worktree-home";
import { Check, CircleAlert, CircleCheck, CircleHelp, Gauge, Settings2, Trash2 } from "lucide-react";
import { useState } from "react";
import { Page, PageTab } from "@/components/layout/ViewHeader";
import { formatWhen } from "@/components/layout/sidebar/SidebarChatRow";
import { PendingAnswer, pendingQuestion } from "@/components/layout/sidebar/PendingAnswer";
import { ThreadMark } from "@/components/kode/AgentMark";
import { useKodeAgentRuntime } from "@/lib/kode-agent-runtime";
import { useQueue } from "@/lib/kode-attention";
import { clearNotices, type Notice, readNotices, useNotices } from "@/lib/kode-notify";
import { type KodeChat, useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

const ICON = {
  finished: { icon: CircleCheck, tone: "text-success" },
  failed: { icon: CircleAlert, tone: "text-danger" },
  limit: { icon: Gauge, tone: "text-caution" },
  awaiting: { icon: CircleHelp, tone: "text-caution" },
} as const;

const iconButton = "grid size-8 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground disabled:opacity-40";

function Waiting({ chat, project }: { chat: KodeChat; project?: string }) {
  const { selectChat } = useKodeWorkspace();
  const { pendingByChat } = useKodeAgentRuntime();
  const step = pendingByChat[chat.id]?.[0];
  if (!step) return null;
  return (
    <div className="flex items-start gap-3 border-b border-edge px-5 py-3.5">
      <ThreadMark chatId={chat.id} attention="needs" className="mt-px" />
      <button type="button" onClick={() => selectChat(chat.id)} className="min-w-0 flex-1 text-left">
        <span className="flex items-baseline gap-2">
          <span className="truncate text-body font-semibold">{chat.title}</span>
          <span className="shrink-0 text-label text-faint">{project}</span>
        </span>
        <span className="mt-0.5 block text-body text-muted-foreground">{pendingQuestion(step)}</span>
      </button>
      <div className="w-44 shrink-0">
        <PendingAnswer step={step} onOpen={() => selectChat(chat.id)} />
      </div>
    </div>
  );
}

function NoticeRow({ notice, project, canOpen }: { notice: Notice; project?: string; canOpen: boolean }) {
  const { selectChat } = useKodeWorkspace();
  const { icon: Icon, tone } = ICON[notice.kind];
  const open = () => {
    readNotices({ id: notice.id });
    if (canOpen && notice.chatId) selectChat(notice.chatId);
  };
  return (
    <button type="button" onClick={open} className="flex w-full items-start gap-3 border-b border-edge px-5 py-3 text-left transition-colors row-hover">
      <span className="grid size-[18px] shrink-0 place-items-center pt-px">
        <Icon size={15} strokeWidth={1.7} className={tone} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex items-baseline gap-2">
          <span className={cn("truncate text-body", notice.read ? "text-muted-foreground" : "font-semibold")}>{notice.title}</span>
          <span className="shrink-0 text-label text-faint">{project}</span>
        </span>
        <span className="mt-0.5 line-clamp-2 block text-label text-muted-foreground">{notice.body}</span>
      </span>
      <span className="tnum shrink-0 text-caption text-faint">{formatWhen(notice.at)}</span>
      <span className={cn("mt-1.5 size-1.5 shrink-0 rounded-full", notice.read ? "bg-transparent" : "bg-live")} />
    </button>
  );
}

export default function NotificationsView() {
  const { kodeChats, folders, openSettings } = useKodeWorkspace();
  const notices = useNotices();
  const [tab, setTab] = useState<"all" | "unread">("all");
  const waiting = useQueue(kodeChats).filter((item) => item.attention === "needs");
  const unread = notices.filter((notice) => !notice.read);
  const shown = tab === "unread" ? unread : notices;
  const projectOf = (chatId: string | null) => {
    const chat = kodeChats.find((item) => item.id === chatId);
    return projectNameOf(chat?.projectId, folders);
  };
  return (
    <Page
      title="Notifications"
      actions={
        <>
          <button type="button" title="Mark all read" aria-label="Mark all read" disabled={unread.length === 0} onClick={() => readNotices()} className={iconButton}>
            <Check size={15} strokeWidth={1.7} />
          </button>
          <button type="button" title="Clear all" aria-label="Clear all" disabled={notices.length === 0} onClick={clearNotices} className={iconButton}>
            <Trash2 size={14} strokeWidth={1.7} />
          </button>
          <button type="button" title="Notification settings" aria-label="Notification settings" onClick={() => openSettings("notifications")} className={iconButton}>
            <Settings2 size={15} strokeWidth={1.7} />
          </button>
        </>
      }
      tabs={
        <>
          <PageTab active={tab === "all"} onClick={() => setTab("all")}>
            All
          </PageTab>
          <PageTab active={tab === "unread"} onClick={() => setTab("unread")} count={unread.length}>
            Unread
          </PageTab>
        </>
      }
    >
      {waiting.map(({ chat }) => (
        <Waiting key={chat.id} chat={chat} project={projectOf(chat.id)} />
      ))}
      {shown.map((notice) => (
        <NoticeRow key={notice.id} notice={notice} project={projectOf(notice.chatId)} canOpen={kodeChats.some((chat) => chat.id === notice.chatId)} />
      ))}
      {waiting.length + shown.length === 0 ? (
        <p className="grid place-items-center py-24 text-body text-muted-foreground">{tab === "unread" ? "You're all caught up." : "When a thread finishes or needs you, it shows here."}</p>
      ) : null}
    </Page>
  );
}
