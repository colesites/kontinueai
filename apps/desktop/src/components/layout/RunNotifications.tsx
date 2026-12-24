// Turns Kode run status changes into notifications (lib/kode-notify.ts) and
// shows in-app toasts. Mounted once in ViewLayout.

import { useEffect, useRef } from "react";
import { AlarmClock, AlertCircle, CheckCircle2, HelpCircle, X } from "lucide-react";
import { useKodeAgentRuntime, type ChatRunStatus } from "@/lib/kode-agent-runtime";
import { dismissToast, notifyRunEvent, setNotifyContext, useToasts, type RunEventKind } from "@/lib/kode-notify";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

const ICON: Record<RunEventKind, typeof CheckCircle2> = {
  finished: CheckCircle2,
  failed: AlertCircle,
  limit: AlarmClock,
  awaiting: HelpCircle,
};

export function RunNotifications() {
  const { statusByChat } = useKodeAgentRuntime();
  const { kodeChats, activeChatId, activeTab, setActiveTab, selectChat } = useKodeWorkspace();
  const previous = useRef<Record<string, ChatRunStatus>>({});
  const toasts = useToasts();

  useEffect(() => {
    setNotifyContext(
      activeTab === "kode" ? activeChatId : null,
      Object.fromEntries(kodeChats.map((chat) => [chat.id, chat.title])),
    );
  }, [activeChatId, activeTab, kodeChats]);

  useEffect(() => {
    const before = previous.current;
    for (const [chatId, status] of Object.entries(statusByChat)) {
      const was = before[chatId];
      if (chatId === "draft" || was === status) continue;
      if (status === "awaiting") notifyRunEvent({ chatId, kind: "awaiting" });
      else if (status === "idle" && (was === "running" || was === "awaiting")) notifyRunEvent({ chatId, kind: "finished" });
    }
    previous.current = statusByChat;
  }, [statusByChat]);

  if (!toasts.length) return null;
  return (
    <div className="pointer-events-none fixed right-3 bottom-10 z-[60] flex w-80 flex-col gap-2">
      {toasts.map((toast) => {
        const Icon = ICON[toast.kind];
        return (
          <div key={toast.id} className="surface-overlay pointer-events-auto flex items-start gap-2.5 p-3 animate-in fade-in slide-in-from-bottom-2">
            <Icon size={14} strokeWidth={1.7} className={cn("mt-0.5 shrink-0", toast.kind === "finished" ? "text-success" : toast.kind === "failed" ? "text-danger" : "text-caution")} />
            <button
              type="button"
              className="min-w-0 flex-1 text-left"
              onClick={() => {
                if (toast.chatId) {
                  setActiveTab("kode");
                  selectChat(toast.chatId);
                }
                dismissToast(toast.id);
              }}
            >
              <p className="truncate text-body font-medium">{toast.title}</p>
              <p className="line-clamp-2 text-label text-muted-foreground">{toast.body}</p>
            </button>
            <button type="button" aria-label="Dismiss" onClick={() => dismissToast(toast.id)} className="grid size-5 place-items-center rounded-md text-faint row-hover hover:text-foreground">
              <X size={13} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
