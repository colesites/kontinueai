// Prompts that come due for a thread no pane has open. Each runs in its own
// hidden thread view, so nothing you are looking at moves.

import { useEffect, useRef, useState } from "react";
import { ViewErrorBoundary } from "@/components/layout/ViewErrorBoundary";
import PlanView from "@/components/view/PlanView";
import { useKodeAgentRuntime } from "@/lib/kode-agent-runtime";
import { type Background, nextBackground } from "@/lib/kode-background";
import { threadTab, usePanes } from "@/lib/kode-panes";
import { getScheduledPrompts, useDuePrompts, useScheduledPrompts } from "@/lib/kode-schedule";
import { KodePaneScope, useKodeWorkspace } from "@/lib/kode-workspace";

const CHECK_MS = 5_000;
const stay = () => {};

export function BackgroundRuns() {
  const scheduled = useScheduledPrompts();
  useDuePrompts();
  const { kodeChats } = useKodeWorkspace();
  const { statusByChat } = useKodeAgentRuntime();
  const { panes } = usePanes();
  const [background, setBackground] = useState<Background>({});

  // A thread in a pane sends its own prompts.
  const open = new Set(Object.values(panes).map((pane) => pane.chat));
  const latest = useRef({ kodeChats, statusByChat, open });
  latest.current = { kodeChats, statusByChat, open };

  const waiting = scheduled.length > 0 || Object.keys(background).length > 0;
  useEffect(() => {
    if (!waiting) return;
    const check = () => {
      const { kodeChats: chats, statusByChat: status, open: inPanes } = latest.current;
      const now = Date.now();
      const due = getScheduledPrompts()
        .filter((item) => item.fireAt <= now && !inPanes.has(threadTab(item.chatId)) && chats.some((chat) => chat.id === item.chatId))
        .map((item) => item.chatId);
      const busy = (chatId: string) => (status[chatId] ?? "idle") !== "idle";
      setBackground((current) => nextBackground(current, { due: [...new Set(due)], busy, now }));
    };
    check();
    const timer = window.setInterval(check, CHECK_MS);
    return () => window.clearInterval(timer);
  }, [waiting, scheduled]);

  return Object.keys(background)
    .filter((chatId) => !open.has(threadTab(chatId)))
    .map((chatId) => (
      <div key={chatId} hidden inert>
        <KodePaneScope chatId={chatId} draftProjectId={null} inFront={false} onSelectChat={stay}>
          <ViewErrorBoundary name="kode" resetKey={chatId}>
            <PlanView />
          </ViewErrorBoundary>
        </KodePaneScope>
      </div>
    ));
}
