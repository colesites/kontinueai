// Settings, Agents: whether an agent opens as a chat or in its own terminal
// interface, shown as the two of them side by side.

import { ArrowUp, Check, Eye, Plus, X } from "lucide-react";
import type { ReactNode } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { cn } from "@/lib/utils";

function Window({ tab, children }: { tab: string; children: ReactNode }) {
  return (
    <div aria-hidden="true" className="flex h-44 flex-col overflow-hidden rounded-lg border border-edge bg-pane text-left">
      <div className="flex h-7 shrink-0 items-center gap-1 border-b border-edge px-1.5">
        <span className="flex h-5 items-center gap-1.5 rounded-md bg-selected px-1.5 text-micro">
          <ModelSelectorLogo provider="anthropic" className="size-2.5" />
          {tab}
          <X size={9} className="text-faint" />
        </span>
        <Plus size={11} className="ml-1 text-faint" />
      </div>
      {children}
    </div>
  );
}

const ChatPreview = () => (
  <Window tab="Explain login">
    <div className="flex min-h-0 flex-1 flex-col gap-1.5 p-2.5 text-micro">
      <span className="user-bubble self-end rounded-lg px-2 py-1">Map out how login works</span>
      <span className="flex items-center gap-1.5 text-muted-foreground">
        <Eye size={10} /> Read auth.ts
      </span>
      <span className="leading-[1.5]">The browser posts to /login. The server checks the password, creates a session and sends you to the app.</span>
      <span className="mt-auto flex items-center justify-between rounded-lg border border-edge bg-raised py-1 pr-1 pl-2 text-faint">
        Ask anything
        <span className="grid size-4 place-items-center rounded-full bg-foreground text-background">
          <ArrowUp size={9} />
        </span>
      </span>
    </div>
  </Window>
);

const TerminalPreview = () => (
  <Window tab="Claude Code">
    <div className="flex min-h-0 flex-1 flex-col gap-1 p-2.5 font-mono text-micro leading-[1.5]">
      <span className="text-faint">&gt; Map out how login works</span>
      <span>
        <span className="text-success">●</span> Read(src/auth.ts)
      </span>
      <span className="pl-3 text-faint">Read 84 lines</span>
      <span>
        ● The browser posts to /login. The server checks
        <br />
        &nbsp;&nbsp;the password and creates a session.
      </span>
      <span className="mt-auto border-t border-edge pt-1.5">
        &gt; <span className="inline-block h-3 w-1.5 translate-y-0.5 bg-foreground" />
      </span>
    </div>
  </Window>
);

const CHOICES = [
  { id: "chat", name: "Chat", about: "Rich messages, diffs and images.", preview: ChatPreview },
  { id: "terminal", name: "Terminal", about: "Each agent's own interface.", preview: TerminalPreview },
] as const;

/** The two pictures; also the first question of a first run. */
export function ChatOrTerminal({ className }: { className?: string }) {
  const { openAgentsAs } = useAppSettings();
  return (
    <div role="radiogroup" aria-label="Open agents as" className={cn("grid grid-cols-2 gap-3", className)}>
      {CHOICES.map(({ id, name, about, preview: Preview }) => {
        const chosen = openAgentsAs === id;
        return (
          // biome-ignore lint/a11y/useSemanticElements: the whole picture is the choice
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={chosen}
            onClick={() => updateSettings({ openAgentsAs: id })}
            className={cn("rounded-2xl border p-2.5 text-left transition-colors", chosen ? "border-foreground" : "border-edge hover:border-edge-strong")}
          >
            <Preview />
            <span className="mt-3 flex items-center gap-2 px-1 text-body font-medium">
              <span className={cn("grid size-4 place-items-center rounded-full border", chosen ? "border-foreground bg-foreground text-background" : "border-edge-strong")}>{chosen ? <Check size={10} strokeWidth={3} /> : null}</span>
              {name}
            </span>
            <span className="mt-0.5 block px-1 pb-1 pl-7 text-label text-muted-foreground">{about}</span>
          </button>
        );
      })}
    </div>
  );
}

export function OpenAgentsAs() {
  return (
    <section className="mb-10">
      <h2 className="mb-3 text-lead font-semibold">Open agents as</h2>
      <ChatOrTerminal className="settings-card p-4 before:hidden *:before:hidden" />
    </section>
  );
}
